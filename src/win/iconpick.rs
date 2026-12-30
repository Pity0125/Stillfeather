//! 設定 › 主題與顏色 ›「選擇圖示…」：一種位置一列，各自換成內建圖示、自己的圖片或還原。
//!
//! 每一列是目前的圖示、名稱、「選圖示…」（見 iconpalette.rs）與「還原」（沒換過時是灰的）。方向鍵選列，Enter 或空白鍵選圖示，
//! Delete 還原。改的是一份草稿（[`customicons::Changes`]）：按「確定」交回設定視窗，按「取消」回到打開前的樣子，
//! 設定按「儲存」才寫進資料夾。

use super::app;
use super::controls::{self, Kind, Surface};
use super::customicons::{self, Changes};
use super::iconpalette::{self, Choice};
use super::modal;
use super::placeicons;
use super::scrollbar::{Thin, TIMER_THIN};
use super::sys::*;
use super::theme;
use super::tree::{self, Place};
use super::util::*;
use feather_core::scrollbar::Range;

const CLASS: &str = "FeatherFiles.IconPicker";
const LIST_CLASS: &str = "FeatherFiles.IconList";

// 未縮放的版面（邏輯像素，再乘上文字大小與 DPI）
const BASE_W: i32 = 540;
const BASE_H: i32 = 560;
const MARGIN: i32 = 24;

const ID_LIST: u16 = 100;
const ID_RESTORE_ALL: u16 = 101;

struct Fonts {
    normal: HFONT,
    small: HFONT,
    bold: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in [self.normal, self.small, self.bold] {
                DeleteObject(f);
            }
        }
    }
}

/// 一列上可以按的地方
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Row,
    Pick,
    Restore,
}

/// 視窗與裡面的清單共用
struct State {
    percent: u32,
    fonts: Fonts,
    /// 沒換的用 Windows 的圖示（設定裡目前選的底，還沒儲存的也算）
    windows: bool,
    changes: Changes,
    list: HWND,
    restore_all: HWND,
    /// 「選圖示…」「還原」按鈕的寬度（照文字）
    pick_w: i32,
    restore_w: i32,
    scroll: i32,
    focus: usize,
    hot: Option<(usize, Part)>,
    /// 按下滑鼠的地方（放開時還在同一個才算）
    pressed: Option<(usize, Part)>,
    tracking: bool,
    thin: Thin,
    done: bool,
    accepted: bool,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn row_h(&self) -> i32 {
        self.k(46).max(theme::line_height(self.fonts.normal) + self.k(18))
    }

    fn pad(&self) -> i32 {
        self.k(4)
    }

    fn row_rect(&self, client: &RECT, row: usize) -> RECT {
        let top = self.pad() + row as i32 * self.row_h() - self.scroll;
        RECT { left: self.k(4), top, right: client.right - app::theme().s(10), bottom: top + self.row_h() }
    }

    /// 這一列的「選圖示…」與「還原」
    fn buttons(&self, row: &RECT) -> (RECT, RECT) {
        let h = self.k(30).max(theme::line_height(self.fonts.normal) + self.k(8));
        let y = row.top + (row.height() - h) / 2;
        let restore = RECT::new(row.right - self.k(8) - self.restore_w, y, self.restore_w, h);
        (RECT::new(restore.left - self.k(8) - self.pick_w, y, self.pick_w, h), restore)
    }

    fn icon_px(&self) -> i32 {
        self.k(28)
    }

    fn changed(&self, row: usize) -> bool {
        customicons::has(placeicons::kind(Place::ALL[row]), self.icon_px())
    }

    /// 螢幕閱讀器念的：名稱與有沒有換過
    fn spoken(&self, row: usize) -> String {
        let name = place_name(Place::ALL[row]);
        if self.changed(row) {
            trf!("{name}，已換過", "{name}, changed", "{name}、変更済み")
        } else {
            trf!("{name}，沒有換過", "{name}, not changed", "{name}、変更なし")
        }
    }
}

/// 清單上的名稱
fn place_name(place: Place) -> &'static str {
    match place {
        Place::ThisPc => feather_core::paths::drives_page_title(),
        Place::Home => tr!("使用者", "User", "ユーザー"),
        Place::Desktop => tr!("桌面", "Desktop", "デスクトップ"),
        Place::Documents => tr!("文件", "Documents", "ドキュメント"),
        Place::Downloads => tr!("下載", "Downloads", "ダウンロード"),
        Place::Pictures => tr!("圖片", "Pictures", "ピクチャ"),
        Place::Music => tr!("音樂", "Music", "音楽"),
        Place::Videos => tr!("影片", "Videos", "ビデオ"),
        Place::Cloud => "OneDrive",
        Place::ICloud => tr!("iCloud 雲碟", "iCloud Drive", "iCloud Drive"),
        Place::Folder => tr!("一般資料夾", "Other folders", "その他のフォルダー"),
        Place::Recent => tr!("最近使用", "Recent", "最近"),
        Place::Projects => tr!("專案", "Projects", "プロジェクト"),
        Place::RecycleBin => tr!("資源回收筒", "Recycle Bin", "ごみ箱"),
        Place::SystemDrive => tr!("系統磁碟", "System drive", "システムドライブ"),
        Place::Drive => tr!("資料磁碟", "Other drives", "その他のドライブ"),
        Place::Removable => tr!("抽取式磁碟", "Removable drives", "リムーバブルドライブ"),
        Place::NetworkDrive => tr!("網路磁碟機", "Network drives", "ネットワークドライブ"),
        Place::Disc => tr!("光碟機", "Disc drives", "光学ドライブ"),
        Place::Phone => tr!("手機", "Phones", "スマートフォン"),
        Place::Network => tr!("網路", "Network", "ネットワーク"),
        Place::Computer => tr!("網路上的電腦", "Network computers", "ネットワーク上のコンピューター"),
    }
}

fn pick_text() -> &'static str {
    tr!("選圖示…", "Choose…", "選択…")
}

fn restore_text() -> &'static str {
    tr!("還原", "Restore", "元に戻す")
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
    register_class(hinst, LIST_CLASS, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS, list_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 顯示視窗（強制回應）。`changes` 是設定裡已經改了、還沒儲存的；按「確定」時回傳新的一份，取消是 None。
/// `windows`：沒換的用 Windows 的圖示
pub fn show(owner: HWND, windows: bool, changes: &Changes) -> Option<Changes> {
    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let k = |v: i32| scale(v * percent as i32 / 100, t.dpi);
    let fonts = Fonts { normal: theme::ui_font(9, percent, false, t.dpi), small: theme::ui_font(8, percent, false, t.dpi), bold: theme::ui_font(9, percent, true, t.dpi) };
    let (cw, ch) = (k(BASE_W), k(BASE_H));
    let title = tr!("自訂圖示", "Custom icons", "カスタムアイコン");
    let dlg = modal::create(owner, CLASS, title, cw, ch, &work);
    if dlg == 0 {
        return None;
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);
    let widths = unsafe {
        let hdc = GetDC(dlg);
        let w = [pick_text(), restore_text()].map(|s| theme::text_width(hdc, s, fonts.normal) + k(24));
        ReleaseDC(dlg, hdc);
        w
    };
    let (x0, right) = (k(MARGIN), cw - k(MARGIN));
    let bar_top = ch - k(64);
    let note_h = theme::line_height(fonts.small) * 2 + k(4);
    let list_top = k(12) + note_h + k(8);
    let list = child(dlg, LIST_CLASS, "", WS_TABSTOP, RECT { left: x0, top: list_top, right, bottom: bar_top }, ID_LIST);
    let note = child(
        dlg,
        "Static",
        tr!("可以選內建的圖示或自己的圖片（會另外存一份，原本的檔案可以搬走）。沒換的用圖示樣式的圖示。", "Pick a built-in icon or your own picture (it's copied, so you can move the original). The rest keep the current icon style.", "内蔵のアイコンか自分の画像を選べます（画像はコピーされるので、元のファイルは移動できます）。変更しない場所は現在のスタイルのままです。"),
        SS_NOPREFIX,
        RECT { left: x0, top: k(12), right, bottom: k(12) + note_h },
        0,
    );
    unsafe {
        SendMessageW(note, WM_SETFONT, fonts.small as WPARAM, 1);
    }
    let button = |id: u16, text: &str, r: RECT| {
        let h = controls::create(dlg, id, Kind::Text, text, Surface::Card, true);
        controls::set_fonts(h, fonts.normal, fonts.bold);
        move_window(h, r);
        h
    };
    let by = bar_top + (k(64) - k(36)) / 2;
    let restore_all = button(ID_RESTORE_ALL, tr!("全部還原", "Restore all", "すべて元に戻す"), RECT::new(x0, by, k(136), k(36)));
    let ok = button(IDOK as u16, tr!("確定", "OK", "OK"), RECT::new(right - k(96) * 2 - k(10), by, k(96), k(36)));
    controls::set_primary(ok);
    button(IDCANCEL as u16, tr!("取消", "Cancel", "キャンセル"), RECT::new(right - k(96), by, k(96), k(36)));

    let raw = Box::into_raw(Box::new(State {
        percent,
        fonts,
        windows,
        changes: changes.clone(),
        list,
        restore_all,
        pick_w: widths[0],
        restore_w: widths[1],
        scroll: 0,
        focus: 0,
        hot: None,
        pressed: None,
        tracking: false,
        thin: Thin::new().keep_visible(),
        done: false,
        accepted: false,
    }));
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        SetWindowLongPtrW(list, GWLP_USERDATA, raw as isize);
        super::access::set_role(dlg, super::access::ROLE_DIALOG);
        super::access::set_name(dlg, title);
        changed(&mut *raw);
        scroll_to(list, 0);
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus(list);
        // 對話方塊程序透過同一個指標設定 done；以 volatile 讀取，明確表示它會在迴圈外被改變。
        // Enter 平常是按「確定」：焦點在清單上時是選圖示
        let quit = modal::run(dlg, || std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)), |msg| {
            let pick_key = msg.hwnd == list && msg.wParam as u32 == VK_RETURN;
            if pick_key {
                pick(&mut *raw, (*raw).focus);
            }
            pick_key
        });
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
        SetWindowLongPtrW(list, GWLP_USERDATA, 0);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        super::access::clear(list);
        super::access::clear(dlg);
        DestroyWindow(dlg);
        let st = Box::from_raw(raw);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        if !st.accepted {
            customicons::set_draft(changes.clone());
            return None;
        }
        Some(st.changes)
    }
}

fn child(parent: HWND, class: &str, text: &str, style: u32, r: RECT, id: u16) -> HWND {
    let (class, text) = (wide(class), wide(text));
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    }
}

// ---------------------------------------------------------------- 換圖片

/// 草稿改了：換上新的草稿、重畫
unsafe fn changed(st: &mut State) {
    customicons::set_draft(st.changes.clone());
    controls::set_enabled(st.restore_all, (0..Place::ALL.len()).any(|row| st.changed(row)));
    super::access::set_name(st.list, &st.spoken(st.focus));
    invalidate(st.list);
}

unsafe fn pick(st: &mut State, row: usize) {
    let dlg = GetParent(st.list);
    let name = place_name(Place::ALL[row]);
    let title = trf!("選擇「{name}」的圖示", "Choose an icon for {name}", "「{name}」のアイコンを選択");
    let place = Place::ALL[row];
    let choice = iconpalette::show(dlg, &title, place.style(app::theme().pal.accent).1);
    // 視窗關掉後焦點回到清單，鍵盤才接得下去
    SetFocus(st.list);
    match choice {
        None => return,
        Some(Choice::BuiltIn(logo)) => {
            st.changes.insert(placeicons::kind(place), Some(logo));
            changed(st);
            return;
        }
        Some(Choice::OwnPicture) => {}
    }
    let Some(path) = super::settings_dialog::choose_picture(dlg, &title) else { return };
    let old = SetCursor(LoadCursorW(0, super::settings_dialog::IDC_WAIT as *const u16));
    let logo = customicons::from_picture(&path);
    SetCursor(old);
    match logo {
        Ok(logo) => {
            st.changes.insert(placeicons::kind(place), Some(logo));
            changed(st);
        }
        Err(e) => super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture", "この画像は使用できません"), &e),
    }
}

unsafe fn restore(st: &mut State, rows: std::ops::Range<usize>) {
    for row in rows {
        if st.changed(row) {
            st.changes.insert(placeicons::kind(Place::ALL[row]), None);
        }
    }
    changed(st);
}

// ---------------------------------------------------------------- 視窗

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let t = app::theme();
    match msg {
        WM_ERASEBKGND => {
            theme::fill(wparam as HDC, &client_rect(hwnd), t.pal.surface);
            return 1;
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, t.pal.muted);
            SetBkColor(hdc, t.pal.surface);
            return t.brushes.surface;
        }
        WM_COMMAND => {
            match loword(wparam) {
                ID_RESTORE_ALL => {
                    restore(st, 0..Place::ALL.len());
                    // 按鈕變灰了：焦點回到清單，鍵盤才接得下去
                    SetFocus(st.list);
                }
                c if c == IDOK as u16 => {
                    st.accepted = true;
                    st.done = true;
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

// ---------------------------------------------------------------- 清單

unsafe fn scroll_to(hwnd: HWND, pos: i32) {
    let Some(st) = state(hwnd) else { return };
    let r = client_rect(hwnd);
    let view = r.height().max(1);
    let total = Place::ALL.len() as i32 * st.row_h() + 2 * st.pad();
    st.scroll = pos.clamp(0, (total - view).max(0));
    let t = app::theme();
    st.thin.place(r.right - t.s(3), t.s(6), r.bottom - t.s(6));
    st.thin.scrolled(hwnd, Range { min: 0, max: total - 1, page: view, pos: st.scroll });
    invalidate(hwnd);
}

unsafe fn focus_row(hwnd: HWND, row: usize) {
    let Some(st) = state(hwnd) else { return };
    st.focus = row;
    super::access::set_name(hwnd, &st.spoken(row));
    let (top, view) = (row as i32 * st.row_h(), client_rect(hwnd).height());
    let bottom = top + st.row_h() + 2 * st.pad();
    let pos = if top < st.scroll { top } else { st.scroll.max(bottom - view) };
    scroll_to(hwnd, pos);
}

unsafe fn hit(hwnd: HWND, st: &State, x: i32, y: i32) -> Option<(usize, Part)> {
    let row = (y + st.scroll - st.pad()).div_euclid(st.row_h().max(1));
    let row = usize::try_from(row).ok().filter(|r| *r < Place::ALL.len())?;
    let r = st.row_rect(&client_rect(hwnd), row);
    let (pick, restore) = st.buttons(&r);
    if pick.contains(x, y) {
        Some((row, Part::Pick))
    } else if restore.contains(x, y) && st.changed(row) {
        Some((row, Part::Restore))
    } else {
        r.contains(x, y).then_some((row, Part::Row))
    }
}

unsafe extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, st);
            return 0;
        }
        WM_GETDLGCODE => return DLGC_WANTARROWS,
        WM_SETFOCUS | WM_KILLFOCUS => {
            invalidate(hwnd);
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            scroll_to(hwnd, st.scroll - delta * st.row_h() * 2 / 120);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !st.tracking {
                track_mouse_leave(hwnd);
                st.tracking = true;
            }
            if let Some(to) = st.thin.drag(y) {
                scroll_to(hwnd, to);
                return 0;
            }
            st.thin.hover(hwnd, Some((x, y)));
            let hot = hit(hwnd, st, x, y);
            if hot != st.hot {
                st.hot = hot;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            st.tracking = false;
            st.hot = None;
            st.thin.hover(hwnd, None);
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(hwnd);
            match st.thin.press(hwnd, x, y) {
                Some(Some(to)) => scroll_to(hwnd, to),
                Some(None) => {
                    SetCapture(hwnd);
                }
                None => {
                    st.pressed = hit(hwnd, st, x, y);
                    if let Some((row, _)) = st.pressed {
                        SetCapture(hwnd);
                        // 只露出一半的列放開後才捲進來：現在就捲的話，放開時滑鼠下面已經不是同一個按鈕
                        st.focus = row;
                        super::access::set_name(hwnd, &st.spoken(row));
                        invalidate(hwnd);
                    }
                }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            // ReleaseCapture 會送 WM_CAPTURECHANGED 進來，先拿出按下的地方
            let pressed = st.pressed.take();
            ReleaseCapture();
            let clicked = pressed.filter(|p| hit(hwnd, st, x, y) == Some(*p));
            if let Some((row, _)) = pressed {
                focus_row(hwnd, row);
            }
            match clicked {
                Some((row, Part::Pick)) => pick(st, row),
                Some((row, Part::Restore)) => restore(st, row..row + 1),
                _ => {}
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            st.pressed = None;
            st.thin.release(hwnd);
            invalidate(hwnd);
            return 0;
        }
        WM_TIMER if wparam == TIMER_THIN => {
            st.thin.timer(hwnd);
            return 0;
        }
        WM_KEYDOWN => {
            let last = Place::ALL.len() - 1;
            let page = (client_rect(hwnd).height() / st.row_h().max(1)).max(2) as usize - 1;
            let target = match wparam as u32 {
                VK_UP => st.focus.saturating_sub(1),
                VK_DOWN => (st.focus + 1).min(last),
                VK_PRIOR => st.focus.saturating_sub(page),
                VK_NEXT => (st.focus + page).min(last),
                VK_HOME => 0,
                VK_END => last,
                VK_SPACE => {
                    pick(st, st.focus);
                    return 0;
                }
                VK_DELETE => {
                    restore(st, st.focus..st.focus + 1);
                    return 0;
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            };
            focus_row(hwnd, target);
            return 0;
        }
        WM_CHAR => return 0,
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn paint(hwnd: HWND, st: &State) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = theme::Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let p = &app::theme().pal;
        theme::fill(dc, &rect, p.surface);
        let focused = GetFocus() == hwnd;
        for (row, place) in Place::ALL.into_iter().enumerate() {
            let r = st.row_rect(&rect, row);
            if r.bottom < 0 || r.top > rect.bottom {
                continue;
            }
            let at_focus = focused && st.focus == row;
            let mut back = p.surface;
            if at_focus || st.hot.is_some_and(|(hot, _)| hot == row) {
                back = theme::blend(p.ink, p.surface, 0.05);
                let pill = RECT { top: r.top + st.k(2), bottom: r.bottom - st.k(2), ..r };
                theme::round_rect(dc, &pill, st.k(10), Some(back), at_focus.then_some(theme::blend(p.ink, p.surface, 0.25)));
            }
            let px = st.icon_px();
            let icon = RECT::new(r.left + st.k(12), r.top + (r.height() - px) / 2, px, px);
            tree::paint_place_sample(dc, &icon, place, back, st.windows);
            let (pick, restore) = st.buttons(&r);
            let name = RECT { left: icon.right + st.k(12), right: pick.left - st.k(8), ..r };
            theme::draw_text(dc, place_name(place), &name, st.fonts.normal, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            for (area, part, text, enabled) in [(pick, Part::Pick, pick_text(), true), (restore, Part::Restore, restore_text(), st.changed(row))] {
                let hot = st.hot == Some((row, part));
                let down = hot && st.pressed == Some((row, part));
                let fill = theme::blend(p.ink, p.surface, if down { 0.14 } else if hot { 0.08 } else { 0.0 });
                let (ink, line) = if enabled { (p.ink, p.line) } else { (theme::blend(p.muted, back, 0.45), theme::blend(p.line, back, 0.6)) };
                theme::round_rect(dc, &area, area.height(), Some(if enabled { fill } else { back }), Some(line));
                theme::draw_text(dc, text, &area, st.fonts.normal, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }
        }
        st.thin.paint(hwnd, dc, p.muted, p.surface);
        theme::round_rect(dc, &rect, st.k(12), None, Some(p.line));
    }
    EndPaint(hwnd, &ps);
}
