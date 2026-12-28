//! 批次重新命名的對話方塊：選多個項目按 F2 開啟。上面是尋找、取代為與編號，下面即時列出改名前後的對照
//! （有問題的列以重點色標出、不會改名），按「重新命名」後回傳要改的（來源, 目的地）。
//! 規則與檢查在 `feather_core::batchrename`；實際改名與復原見 fileops::rename_all、undo.rs。

use super::app;
use super::controls::{self, Kind};
use super::modal;
use super::scrollbar::Thin;
use super::sys::*;
use super::tabledialog::{self as table, Fonts};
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
const ES_NUMBER: u32 = 0x2000;

const NUMBER_AT: [NumberAt; 3] = [NumberAt::None, NumberAt::Before, NumberAt::After];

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
    /// 對照表看得到的範圍（清單視窗比它寬一條 Windows 捲軸，裁掉了）
    list_rect: RECT,
    /// 對照表右邊的細線捲軸（和主視窗同一套）
    thin: Thin,
    summary: HWND,
    ok: HWND,
    /// 編輯框的外框（自己畫的圓角框）
    frames: Vec<(RECT, HWND)>,
    done: bool,
    accepted: bool,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        table::px(v, self.percent)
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
            tr!("還沒有要改的名稱：在上面輸入要尋找與取代的文字，或加上編號。", "Nothing to rename yet: type what to find and replace above, or add numbers.", "名前を変更する対象がまだありません。上で検索と置換の文字列を入力するか、番号を追加してください。").to_string()
        } else {
            trf!("會改名 {} 個項目。", "{} items will be renamed.", "{} 件の名前が変更されます。", changes)
        };
        if problems > 0 {
            text.push_str(&trf!(" {} 個有問題（標成橘色），不會改名。", " {} have problems (in orange) and won't be renamed.", " {}件に問題があるため（オレンジ色で表示）、名前は変更されません。", problems));
        }
        set_window_text(self.summary, &text);
        controls::set_enabled(self.ok, changes > 0);
        table::set_count(self.list, self.items.len(), &mut self.thin);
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
    let work = modal::work_area(owner);
    // 跟著文字大小放大；放不進螢幕的工作區時縮小（最小 100%）
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let fonts = Fonts::new(percent);
    let heading = trf!("重新命名 {} 個項目", "Rename {} items", "{} 個の項目の名前を変更", items.len());
    let (cw, ch) = (table::px(BASE_W, percent), table::px(BASE_H, percent));
    let dlg = modal::create(owner, CLASS, tr!("重新命名", "Rename", "名前の変更"), cw, ch, &work);
    if dlg == 0 {
        return None;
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
        list_rect: RECT::default(),
        thin: Thin::new(),
        summary: 0,
        ok: 0,
        frames: Vec::new(),
        done: false,
        accepted: false,
    });
    let k = |v: i32| table::px(v, percent);
    let x0 = k(MARGIN);
    let right = cw - k(MARGIN);
    let field_x = x0 + k(LABEL_W);
    // 尋找、取代為
    let mut y = k(64);
    table::label(dlg, tr!("尋找", "Find", "検索"), RECT::new(x0, y, k(LABEL_W), k(ROW_H)), st.fonts.normal, 0);
    st.find = edit(dlg, ID_FIND, RECT::new(field_x, y, right - field_x, k(ROW_H)), &mut st, ES_AUTOHSCROLL, tr!("要找的文字（留空：整個名稱換掉）", "Text to find (leave empty to replace the whole name)", "検索するテキスト（空欄にすると名前全体を置換します）"));
    y += k(ROW_H) + k(10);
    table::label(dlg, tr!("取代為", "Replace with", "置換後"), RECT::new(x0, y, k(LABEL_W), k(ROW_H)), st.fonts.normal, 0);
    st.replace = edit(dlg, ID_REPLACE, RECT::new(field_x, y, right - field_x, k(ROW_H)), &mut st, ES_AUTOHSCROLL, tr!("新的文字（留空：刪掉找到的文字）", "New text (leave empty to remove what's found)", "新しい文字列（空欄にすると、見つかった文字列を削除します）"));
    y += k(ROW_H) + k(10);
    let toggle_w = k(tr!(170, 170, 190)); // 日文「大文字と小文字を区別する」比較長
    st.case = table::button(dlg, ID_CASE, Kind::Toggle, tr!("區分大小寫", "Match case", "大文字と小文字を区別する"), RECT::new(field_x, y, toggle_w, k(30)), &st.fonts);
    st.ext = table::button(dlg, ID_EXT, Kind::Toggle, tr!("連副檔名一起改", "Include extension", "拡張子も含める"), RECT::new(field_x + toggle_w + k(12), y, k(200), k(30)), &st.fonts);
    // 編號
    y += k(30) + k(18);
    table::label(dlg, tr!("編號", "Numbers", "番号"), RECT::new(x0, y, k(LABEL_W), k(30)), st.fonts.normal, 0);
    let seg_labels = [tr!("不加", "None", "なし"), tr!("加在前面", "Before", "前に追加"), tr!("加在後面", "After", "後ろに追加")];
    let seg_w = k(104);
    for (i, text) in seg_labels.iter().enumerate() {
        st.number[i] = table::button(dlg, ID_NUM_FIRST + i as u16, Kind::Segment, text, RECT::new(field_x + i as i32 * (seg_w + k(6)), y, seg_w, k(30)), &st.fonts);
    }
    controls::set_checked(st.number[0], true);
    y += k(30) + k(10);
    let small = k(64);
    let mut x = field_x;
    table::label(dlg, tr!("從", "Start at", "開始"), RECT::new(x, y, k(58), k(ROW_H)), st.fonts.normal, 0);
    x += k(58);
    st.start = edit(dlg, ID_START, RECT::new(x, y, small, k(ROW_H)), &mut st, ES_NUMBER, "");
    x += small + k(18);
    table::label(dlg, tr!("位數", "Digits", "桁数"), RECT::new(x, y, k(52), k(ROW_H)), st.fonts.normal, 0);
    x += k(52);
    st.digits = edit(dlg, ID_DIGITS, RECT::new(x, y, small, k(ROW_H)), &mut st, ES_NUMBER, "");
    x += small + k(18);
    table::label(dlg, tr!("分隔", "Separator", "区切り文字"), RECT::new(x, y, k(70), k(ROW_H)), st.fonts.normal, 0);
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
    st.list_rect = list_rect;
    let columns = [(tr!("原本的名稱", "Current name", "現在の名前"), 36), (tr!("新名稱", "New name", "新しい名前"), 36), (tr!("說明", "Note", "メモ"), 28)];
    st.list = table::list(dlg, ID_LIST, list_rect, &columns, st.fonts.normal, k(4), &mut st.thin);
    st.summary = table::label(dlg, "", RECT::new(x0, list_rect.bottom + k(8), right - x0, note_h), st.fonts.normal, ID_SUMMARY);
    // 底部：重新命名、取消
    let by = bar_top + (k(68) - k(36)) / 2;
    let cancel = table::button(dlg, IDCANCEL as u16, Kind::Text, tr!("取消", "Cancel", "キャンセル"), RECT::new(right - k(96), by, k(96), k(36)), &st.fonts);
    st.ok = table::button(dlg, IDOK as u16, Kind::Text, tr!("重新命名", "Rename", "名前の変更"), RECT::new(right - k(96) - k(10) - k(120), by, k(120), k(36)), &st.fonts);
    controls::set_primary(st.ok);
    let _ = cancel;
    table::label(
        dlg,
        tr!("按一次 Ctrl+Z 就全部改回來。", "Press Ctrl+Z once to undo all of it.", "Ctrl+Zを 1 回押すと、すべて元に戻ります。"),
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
        // 對話方塊程序透過同一個指標設定 done；以 volatile 讀取，明確表示它會在迴圈外被改變。
        let quit = modal::run(dlg, || std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)), |_| false);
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

/// 文字框和它的圓角外框
fn edit(parent: HWND, id: u16, frame: RECT, st: &mut State, style: u32, cue: &str) -> HWND {
    let h = table::edit(parent, id, frame, st.k(8), st.fonts.normal, style, cue);
    st.frames.push((frame, h));
    h
}

fn set_enabled_edit(h: HWND, on: bool) {
    unsafe {
        EnableWindow(h, on as BOOL);
        InvalidateRect(GetParent(h), std::ptr::null(), 0);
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
                1 if p.unchanged => tr!("（不變）", "(unchanged)", "（変更なし）").to_string(),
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
                    Some(table::CDRF_NEWFONT)
                }
                _ => Some(0),
            }
        }
        _ => None,
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    if let Some(r) = table::thin_message(hwnd, msg, wparam, lparam, &mut st.thin, st.list) {
        return r;
    }
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            table::paint(hwnd, &st.heading, &st.fonts, st.percent, &st.frames, st.list_rect, &st.thin);
            return 0;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => return table::ctl_color(wparam, lparam, ID_NOTE),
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
