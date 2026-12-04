//! 批次重新命名的對話方塊：選多個項目按 F2 開啟。上面是尋找、取代為與編號，下面即時列出改名前後的對照
//! （有問題的列以重點色標出、不會改名），按「重新命名」後回傳要改的（來源, 目的地）。
//! 規則與檢查在 `feather_core::batchrename`；實際改名與復原見 fileops::rename_all、undo.rs。

use super::app;
use super::controls::{self, Kind, Surface};
use super::sys::*;
use super::theme;
use super::util::*;
use feather_core::batchrename::{self, Item, NumberAt, Planned, Rule};
use feather_core::paths;
use std::collections::{HashMap, HashSet};

const CLASS: &str = "FeatherFiles.BatchRename";

// 未縮放的版面（邏輯像素，再乘上文字大小與 DPI）
const BASE_W: i32 = 660;
const BASE_H: i32 = 660;
const MARGIN: i32 = 24;
const LABEL_W: i32 = 78;
const ROW_H: i32 = 34;

const ID_FIND: u16 = 300;
const ID_REPLACE: u16 = 301;
const ID_CASE: u16 = 302;
const ID_EXT: u16 = 303;
const ID_NUM_FIRST: u16 = 310;
const ID_START: u16 = 320;
const ID_DIGITS: u16 = 321;
const ID_SEP: u16 = 322;
const ID_LIST: u16 = 330;
const ID_SUMMARY: u16 = 331;
/// 說明文字（次要文字色）
const ID_NOTE: u16 = 332;

/// 沒有宣告在 sys.rs 的常數（安裝程式也會引入 sys.rs，這裡另外寫避免重複定義）
const LVS_NOSORTHEADER: u32 = 0x8000;
const ES_NUMBER: u32 = 0x2000;
const CDRF_NEWFONT: LRESULT = 0x2;

const NUMBER_AT: [NumberAt; 3] = [NumberAt::None, NumberAt::Before, NumberAt::After];

struct Fonts {
    normal: HFONT,
    bold: HFONT,
    heading: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.normal);
            DeleteObject(self.bold);
            DeleteObject(self.heading);
        }
    }
}

struct State {
    items: Vec<Item>,
    /// 資料夾（name_key）裡已知的名稱（name_key）：清單上看得到的項目
    known: HashMap<String, HashSet<String>>,
    plan: Vec<Planned>,
    percent: u32,
    fonts: Fonts,
    heading: String,
    find: HWND,
    replace: HWND,
    case: HWND,
    ext: HWND,
    number: [HWND; 3],
    start: HWND,
    digits: HWND,
    sep: HWND,
    list: HWND,
    summary: HWND,
    ok: HWND,
    /// 編輯框的外框（自己畫的圓角框）
    frames: Vec<(RECT, HWND)>,
    done: bool,
    accepted: bool,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn rule(&self) -> Rule {
        let number = NUMBER_AT[self.number.iter().position(|h| controls::is_checked(*h)).unwrap_or(0)];
        let start = window_text(self.start).trim().parse().unwrap_or(1);
        let digits = window_text(self.digits).trim().parse().unwrap_or_else(|_| batchrename::default_digits(start, self.items.len()));
        Rule {
            find: window_text(self.find),
            replace: window_text(self.replace),
            match_case: controls::is_checked(self.case),
            include_ext: controls::is_checked(self.ext),
            number,
            start,
            digits,
            separator: window_text(self.sep),
        }
    }

    /// 規則改了：重算對照表、更新清單與摘要
    fn update(&mut self) {
        let rule = self.rule();
        let known = &self.known;
        self.plan = batchrename::plan(&self.items, &rule, |dir, key| known.get(&batchrename::name_key(dir)).is_some_and(|s| s.contains(key)));
        let changes = self.plan.iter().filter(|p| p.will_rename()).count();
        let problems = self.plan.iter().filter(|p| p.problem.is_some()).count();
        let mut text = if changes == 0 && problems == 0 {
            tr!("還沒有要改的名稱：在上面輸入要尋找與取代的文字，或加上編號。", "Nothing to rename yet: type what to find and replace above, or add numbers.").to_string()
        } else {
            trf!("會改名 {} 個項目。", "{} items will be renamed.", changes)
        };
        if problems > 0 {
            text.push_str(&trf!(" {} 個有問題（標成橘色），不會改名。", " {} have problems (in orange) and won't be renamed.", problems));
        }
        set_window_text(self.summary, &text);
        controls::set_enabled(self.ok, changes > 0);
        unsafe {
            SendMessageW(self.list, LVM_SETITEMCOUNT, self.items.len(), LVSICF_NOSCROLL as LPARAM);
            InvalidateRect(self.list, std::ptr::null(), 0);
        }
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 顯示對話方塊（強制回應）。`items` 依清單上的順序（編號照這個順序），`known` 是各資料夾裡看得到的名稱
/// （判斷新名稱是不是和不在這批裡的項目同名）。按「重新命名」時回傳要改的（來源, 目的地）完整路徑。
pub fn show(owner: HWND, items: Vec<Item>, known: HashMap<String, HashSet<String>>) -> Option<Vec<(String, String)>> {
    let t = app::theme();
    let work = unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
        mi.rcWork
    };
    // 跟著文字大小放大；放不進螢幕的工作區時縮小（最小 100%）
    let px = |v: i32, pct: u32| scale(v * pct as i32 / 100, t.dpi);
    let mut percent = t.text_size.max(100);
    while percent > 100 && (px(BASE_W, percent) > work.width() * 96 / 100 || px(BASE_H, percent) > work.height() * 92 / 100) {
        percent -= 5;
    }
    let fonts = Fonts {
        normal: theme::ui_font(9, percent, false, t.dpi),
        bold: theme::ui_font(9, percent, true, t.dpi),
        heading: theme::ui_font(13, percent, true, t.dpi),
    };
    let heading = trf!("重新命名 {} 個項目", "Rename {} items", items.len());
    let (cw, ch) = (px(BASE_W, percent), px(BASE_H, percent));
    let class = wide(CLASS);
    let title = wide(tr!("重新命名", "Rename"));
    let dlg = unsafe {
        let mut or = RECT::default();
        GetWindowRect(owner, &mut or);
        let x = (or.left + (or.width() - cw) / 2).clamp(work.left, (work.right - cw).max(work.left));
        let y = (or.top + (or.height() - ch) / 2).clamp(work.top, (work.bottom - ch).max(work.top));
        CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            x,
            y,
            cw,
            ch,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    };
    if dlg == 0 {
        return None;
    }
    unsafe {
        // 依框線補足視窗大小，使內容區正好是 cw×ch
        let mut wr = RECT::default();
        GetWindowRect(dlg, &mut wr);
        let cr = client_rect(dlg);
        let (fw, fh) = (wr.width() - cr.width(), wr.height() - cr.height());
        let top = wr.top.min((work.bottom - ch - fh).max(work.top));
        SetWindowPos(dlg, 0, wr.left, top, cw + fw, ch + fh, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);
    let count = items.len();
    let mut st = Box::new(State {
        items,
        known,
        plan: Vec::new(),
        percent,
        fonts,
        heading,
        find: 0,
        replace: 0,
        case: 0,
        ext: 0,
        number: [0; 3],
        start: 0,
        digits: 0,
        sep: 0,
        list: 0,
        summary: 0,
        ok: 0,
        frames: Vec::new(),
        done: false,
        accepted: false,
    });
    let k = |v: i32| px(v, percent);
    let x0 = k(MARGIN);
    let right = cw - k(MARGIN);
    let field_x = x0 + k(LABEL_W);
    // 尋找、取代為
    let mut y = k(64);
    label(dlg, tr!("尋找", "Find"), RECT::new(x0, y, k(LABEL_W), k(ROW_H)), st.fonts.normal, 0);
    st.find = edit(dlg, ID_FIND, RECT::new(field_x, y, right - field_x, k(ROW_H)), &mut st, ES_AUTOHSCROLL, tr!("要找的文字（留空：整個名稱換掉）", "Text to find (leave empty to replace the whole name)"));
    y += k(ROW_H) + k(10);
    label(dlg, tr!("取代為", "Replace with"), RECT::new(x0, y, k(LABEL_W), k(ROW_H)), st.fonts.normal, 0);
    st.replace = edit(dlg, ID_REPLACE, RECT::new(field_x, y, right - field_x, k(ROW_H)), &mut st, ES_AUTOHSCROLL, tr!("新的文字（留空：刪掉找到的文字）", "New text (leave empty to remove what's found)"));
    y += k(ROW_H) + k(10);
    let toggle_w = k(170);
    st.case = button(dlg, ID_CASE, Kind::Toggle, tr!("區分大小寫", "Match case"), RECT::new(field_x, y, toggle_w, k(30)), &st.fonts);
    st.ext = button(dlg, ID_EXT, Kind::Toggle, tr!("連副檔名一起改", "Include extension"), RECT::new(field_x + toggle_w + k(12), y, k(200), k(30)), &st.fonts);
    // 編號
    y += k(30) + k(18);
    label(dlg, tr!("編號", "Numbers"), RECT::new(x0, y, k(LABEL_W), k(30)), st.fonts.normal, 0);
    let seg_labels = [tr!("不加", "None"), tr!("加在前面", "Before"), tr!("加在後面", "After")];
    let seg_w = k(104);
    for (i, text) in seg_labels.iter().enumerate() {
        st.number[i] = button(dlg, ID_NUM_FIRST + i as u16, Kind::Segment, text, RECT::new(field_x + i as i32 * (seg_w + k(6)), y, seg_w, k(30)), &st.fonts);
    }
    controls::set_checked(st.number[0], true);
    y += k(30) + k(10);
    let small = k(64);
    let mut x = field_x;
    label(dlg, tr!("從", "Start at"), RECT::new(x, y, k(58), k(ROW_H)), st.fonts.normal, 0);
    x += k(58);
    st.start = edit(dlg, ID_START, RECT::new(x, y, small, k(ROW_H)), &mut st, ES_NUMBER, "");
    x += small + k(18);
    label(dlg, tr!("位數", "Digits"), RECT::new(x, y, k(52), k(ROW_H)), st.fonts.normal, 0);
    x += k(52);
    st.digits = edit(dlg, ID_DIGITS, RECT::new(x, y, small, k(ROW_H)), &mut st, ES_NUMBER, "");
    x += small + k(18);
    label(dlg, tr!("分隔", "Separator"), RECT::new(x, y, k(70), k(ROW_H)), st.fonts.normal, 0);
    x += k(70);
    st.sep = edit(dlg, ID_SEP, RECT::new(x, y, small, k(ROW_H)), &mut st, ES_AUTOHSCROLL, "");
    set_window_text(st.start, "1");
    set_window_text(st.digits, &batchrename::default_digits(1, count).to_string());
    set_window_text(st.sep, "_");
    for h in [st.start, st.digits, st.sep] {
        set_enabled_edit(h, false);
    }
    // 對照表
    y += k(ROW_H) + k(18);
    let bar_top = ch - k(68);
    let note_h = k(44);
    let list_rect = RECT::new(x0, y, right - x0, (bar_top - k(14) - note_h - k(8)) - y);
    st.list = create_list(dlg, list_rect, &st);
    st.summary = label(dlg, "", RECT::new(x0, list_rect.bottom + k(8), right - x0, note_h), st.fonts.normal, ID_SUMMARY);
    // 底部：重新命名、取消
    let by = bar_top + (k(68) - k(36)) / 2;
    let cancel = button(dlg, IDCANCEL as u16, Kind::Text, tr!("取消", "Cancel"), RECT::new(right - k(96), by, k(96), k(36)), &st.fonts);
    st.ok = button(dlg, IDOK as u16, Kind::Text, tr!("重新命名", "Rename"), RECT::new(right - k(96) - k(10) - k(120), by, k(120), k(36)), &st.fonts);
    controls::set_primary(st.ok);
    let _ = cancel;
    label(
        dlg,
        tr!("按一次 Ctrl+Z 就全部改回來。", "Press Ctrl+Z once to undo all of it."),
        RECT::new(x0, by, right - k(96) - k(10) - k(120) - k(12) - x0, k(36)),
        st.fonts.normal,
        ID_NOTE,
    );
    st.update();

    let raw = Box::into_raw(st);
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        super::access::set_role(dlg, super::access::ROLE_DIALOG);
        super::access::set_name(dlg, &(*raw).heading);
        let owner_enabled = IsWindowEnabled(owner) != 0;
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus((*raw).find);
        let mut msg: MSG = std::mem::zeroed();
        let mut quit = None;
        while !std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)) {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                quit = Some(msg.wParam as i32);
                break;
            }
            let ours = msg.hwnd == dlg || IsChild(dlg, msg.hwnd) != 0;
            // 對話方塊管理員在按到沒有對應的字母時會發出提示音：只有文字框需要字元
            if ours && (msg.message == WM_CHAR || msg.message == WM_SYSCHAR) {
                let is_edit = class_name(msg.hwnd).eq_ignore_ascii_case("Edit");
                if msg.message == WM_SYSCHAR || !is_edit {
                    continue;
                }
            }
            if IsDialogMessageW(dlg, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if owner_enabled {
            EnableWindow(owner, 1);
        }
        SetForegroundWindow(owner);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        super::access::clear(dlg);
        DestroyWindow(dlg);
        // 控制項都銷毀了才刪字型（State 的 Fonts 在這裡 Drop）
        let st = Box::from_raw(raw);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        if !st.accepted {
            return None;
        }
        let pairs: Vec<(String, String)> =
            st.items.iter().zip(&st.plan).filter(|(_, p)| p.will_rename()).map(|(it, p)| (paths::join(&it.dir, &it.name), paths::join(&it.dir, &p.new_name))).collect();
        (!pairs.is_empty()).then_some(pairs)
    }
}

fn label(parent: HWND, text: &str, r: RECT, font: HFONT, id: u16) -> HWND {
    let class = wide("Static");
    let t = wide(text);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | if id == 0 { 0x0200 /* SS_CENTERIMAGE */ } else { 0 },
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        h
    }
}

/// 文字框：`frame` 是外框（自己畫圓角框），文字框在裡面垂直置中
fn edit(parent: HWND, id: u16, frame: RECT, st: &mut State, style: u32, cue: &str) -> HWND {
    let h_edit = theme::line_height(st.fonts.normal) + app::theme().s(2);
    let r = RECT {
        left: frame.left + st.k(8),
        top: frame.top + (frame.height() - h_edit) / 2,
        right: frame.right - st.k(8),
        bottom: frame.top + (frame.height() - h_edit) / 2 + h_edit,
    };
    let class = wide("Edit");
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, st.fonts.normal as WPARAM, 1);
        SendMessageW(h, EM_LIMITTEXT, 255, 0);
        if !cue.is_empty() {
            let w = wide(cue);
            SendMessageW(h, EM_SETCUEBANNER, 1, w.as_ptr() as LPARAM);
        }
        st.frames.push((frame, h));
        h
    }
}

fn set_enabled_edit(h: HWND, on: bool) {
    unsafe {
        EnableWindow(h, on as BOOL);
        InvalidateRect(GetParent(h), std::ptr::null(), 0);
    }
}

fn button(parent: HWND, id: u16, kind: Kind, text: &str, r: RECT, fonts: &Fonts) -> HWND {
    let h = controls::create(parent, id, kind, text, Surface::Card, true);
    controls::set_fonts(h, fonts.normal, fonts.bold);
    move_window(h, r);
    h
}

fn create_list(parent: HWND, r: RECT, st: &State) -> HWND {
    let t = app::theme();
    let class = wide("SysListView32");
    let name = wide(tr!("改名前後的對照", "Names before and after"));
    unsafe {
        let list = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            ID_LIST as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as LPARAM);
        SendMessageW(list, WM_SETFONT, st.fonts.normal as WPARAM, 1);
        let inner = r.width() - GetSystemMetrics(SM_CXVSCROLL) - st.k(4);
        let widths = [inner * 36 / 100, inner * 36 / 100, inner - 2 * (inner * 36 / 100)];
        let titles = [tr!("原本的名稱", "Current name"), tr!("新名稱", "New name"), tr!("說明", "Note")];
        for (i, (title, w)) in titles.iter().zip(widths).enumerate() {
            let mut text = wide(title);
            let col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                fmt: LVCFMT_LEFT,
                cx: w,
                pszText: text.as_mut_ptr(),
                cchTextMax: 0,
                iSubItem: i as i32,
                iImage: 0,
                iOrder: 0,
                cxMin: 0,
                cxDefault: 0,
                cxIdeal: 0,
            };
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const LVCOLUMNW as LPARAM);
        }
        let p = &t.pal;
        theme::apply_explorer_theme(list, p.dark);
        theme::apply_header_theme(SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND, p.dark);
        SendMessageW(list, LVM_SETBKCOLOR, 0, p.background as LPARAM);
        SendMessageW(list, LVM_SETTEXTBKCOLOR, 0, 0xFFFF_FFFFu32 as LPARAM); // CLR_NONE
        SendMessageW(list, LVM_SETTEXTCOLOR, 0, p.ink as LPARAM);
        list
    }
}

unsafe fn on_notify(st: &mut State, lparam: LPARAM) -> Option<LRESULT> {
    let hdr = &*(lparam as *const NMHDR);
    if hdr.hwndFrom != st.list {
        return None;
    }
    match hdr.code {
        LVN_GETDISPINFOW => {
            let info = &mut *(lparam as *mut NMLVDISPINFOW);
            if info.item.mask & LVIF_TEXT == 0 {
                return Some(0);
            }
            let i = info.item.iItem.max(0) as usize;
            let (Some(it), Some(p)) = (st.items.get(i), st.plan.get(i)) else { return Some(0) };
            let text = match info.item.iSubItem {
                0 => it.name.clone(),
                1 if p.unchanged => tr!("（不變）", "(unchanged)").to_string(),
                1 => p.new_name.clone(),
                2 => p.problem.map(|x| x.label().to_string()).unwrap_or_default(),
                _ => String::new(),
            };
            copy_to_buffer(&text, info.item.pszText, info.item.cchTextMax);
            Some(0)
        }
        NM_CUSTOMDRAW => {
            let cd = &mut *(lparam as *mut NMLVCUSTOMDRAW);
            match cd.nmcd.dwDrawStage {
                CDDS_PREPAINT => Some(CDRF_NOTIFYITEMDRAW),
                CDDS_ITEMPREPAINT => {
                    let p = &app::theme().pal;
                    let plan = st.plan.get(cd.nmcd.dwItemSpec);
                    cd.clrText = match plan {
                        Some(x) if x.problem.is_some() => p.accent,
                        Some(x) if x.unchanged => p.muted,
                        _ => p.ink,
                    };
                    Some(CDRF_NEWFONT)
                }
                _ => Some(0),
            }
        }
        _ => None,
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let t = app::theme();
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rect = client_rect(hwnd);
            {
                let buf = theme::Buffered::new(hdc, rect);
                theme::fill(buf.hdc, &rect, t.pal.surface);
                let head = RECT { left: st.k(MARGIN), top: st.k(16), right: rect.right - st.k(MARGIN), bottom: st.k(54) };
                theme::draw_text(buf.hdc, &st.heading, &head, st.fonts.heading, t.pal.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                let focus = GetFocus();
                for (frame, edit) in &st.frames {
                    let border = if focus == *edit {
                        t.pal.accent
                    } else if IsWindowEnabled(*edit) == 0 {
                        theme::blend(t.pal.line, t.pal.surface, 0.5)
                    } else {
                        t.pal.line
                    };
                    theme::round_rect(buf.hdc, frame, st.k(8), Some(t.pal.surface), Some(border));
                }
                // 對照表的外框
                let mut lr = RECT::default();
                GetWindowRect(st.list, &mut lr);
                let mut tl = POINT { x: lr.left, y: lr.top };
                ScreenToClient(hwnd, &mut tl);
                let frame = RECT { left: tl.x - 1, top: tl.y - 1, right: tl.x + lr.width() + 1, bottom: tl.y + lr.height() + 1 };
                theme::fill(buf.hdc, &frame, t.pal.line);
                let bar_top = rect.bottom - st.k(68);
                let line = RECT { left: 0, top: bar_top, right: rect.right, bottom: bar_top + 1 };
                theme::fill(buf.hdc, &line, t.pal.line);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let id = GetWindowLongPtrW(lparam as HWND, -12 /* GWLP_ID */) as u16;
            let disabled = IsWindowEnabled(lparam as HWND) == 0;
            SetTextColor(hdc, if id == ID_NOTE || disabled { t.pal.muted } else { t.pal.ink });
            SetBkColor(hdc, t.pal.surface);
            return t.brushes.surface;
        }
        WM_NOTIFY => {
            if let Some(r) = on_notify(st, lparam) {
                return r;
            }
        }
        WM_COMMAND => {
            let id = loword(wparam);
            let code = hiword(wparam) as u32;
            match id {
                ID_FIND | ID_REPLACE | ID_START | ID_DIGITS | ID_SEP => {
                    if code == EN_SETFOCUS || code == EN_KILLFOCUS {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    } else if code == EN_CHANGE {
                        st.update();
                    }
                }
                ID_CASE | ID_EXT => st.update(),
                c if (ID_NUM_FIRST..ID_NUM_FIRST + 3).contains(&c) => {
                    let pick = (c - ID_NUM_FIRST) as usize;
                    for (i, h) in st.number.iter().enumerate() {
                        controls::set_checked(*h, i == pick);
                    }
                    for h in [st.start, st.digits, st.sep] {
                        set_enabled_edit(h, pick != 0);
                    }
                    st.update();
                }
                c if c == IDOK as u16 => {
                    // Enter（對話方塊管理員送來的 IDOK）也會到這裡：沒有要改的就不關
                    if st.plan.iter().any(Planned::will_rename) {
                        st.accepted = true;
                        st.done = true;
                    }
                }
                c if c == IDCANCEL as u16 => st.done = true,
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
