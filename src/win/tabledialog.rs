//! 「批次重新命名」和「用裡面的檔名命名」兩個對照表視窗共用的零件：字型、標籤、文字框、按鈕、
//! 資料由自己給的清單（Windows 捲軸裁掉、右邊改畫細線），以及背景、外框與捲軸訊息的處理。

use super::app;
use super::controls::{self, Kind, Surface};
use super::scrollbar::{self, Thin, TIMER_THIN};
use super::sys::*;
use super::theme;
use super::util::*;

/// 清單通知對話方塊：滑鼠在清單上的位置（lparam，對話方塊座標；wparam 0 表示離開了）
const WM_TABLE_HOVER: u32 = WM_APP + 1;
/// 清單重畫了：看捲動位置有沒有變
const WM_TABLE_SCROLLED: u32 = WM_APP + 2;

pub(super) const CDRF_NEWFONT: LRESULT = 0x2;
/// 沒有宣告在 sys.rs 的常數（安裝程式也會引入 sys.rs，這裡另外寫避免重複定義）
const LVS_NOSORTHEADER: u32 = 0x8000;

/// 未縮放的版面（邏輯像素）乘上文字大小與 DPI
pub(super) fn px(v: i32, percent: u32) -> i32 {
    scale(v * percent as i32 / 100, app::theme().dpi)
}

pub(super) struct Fonts {
    pub(super) normal: HFONT,
    pub(super) bold: HFONT,
    pub(super) heading: HFONT,
}

impl Fonts {
    pub(super) fn new(percent: u32) -> Self {
        let dpi = app::theme().dpi;
        Fonts { normal: theme::ui_font(9, percent, false, dpi), bold: theme::ui_font(9, percent, true, dpi), heading: theme::ui_font(13, percent, true, dpi) }
    }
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

/// `id` 是 0 時文字垂直置中
pub(super) fn label(parent: HWND, text: &str, r: RECT, font: HFONT, id: u16) -> HWND {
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

/// 文字框：`frame` 是外框（由 [`paint`] 畫圓角框），文字框在裡面垂直置中、左右各留 `pad`
pub(super) fn edit(parent: HWND, id: u16, frame: RECT, pad: i32, font: HFONT, style: u32, cue: &str) -> HWND {
    let h_edit = theme::line_height(font) + app::theme().s(2);
    let r = RECT { left: frame.left + pad, top: frame.top + (frame.height() - h_edit) / 2, right: frame.right - pad, bottom: frame.top + (frame.height() - h_edit) / 2 + h_edit };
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
        SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(h, EM_LIMITTEXT, 255, 0);
        if !cue.is_empty() {
            let w = wide(cue);
            SendMessageW(h, EM_SETCUEBANNER, 1, w.as_ptr() as LPARAM);
        }
        h
    }
}

pub(super) fn button(parent: HWND, id: u16, kind: Kind, text: &str, r: RECT, fonts: &Fonts) -> HWND {
    let h = controls::create(parent, id, kind, text, Surface::Card, true);
    controls::set_fonts(h, fonts.normal, fonts.bold);
    move_window(h, r);
    h
}

/// 改名前後的對照表。`columns` 是（標題, 寬度百分比），最後一欄佔剩下的寬度。`r` 是看得到的範圍
pub(super) fn list(parent: HWND, id: u16, r: RECT, columns: &[(&str, i32)], font: HFONT, pad: i32, thin: &mut Thin) -> HWND {
    let t = app::theme();
    let class = wide("SysListView32");
    let name = wide(tr!("改名前後的對照", "Names before and after", "変更前と変更後の名前"));
    // Windows 捲軸放在看得到的範圍外面（裁掉），右邊改畫細線
    let (native, _) = scrollbar::native_size(t.dpi);
    let list = unsafe {
        let list = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER,
            r.left,
            r.top,
            r.width() + native,
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as LPARAM);
        SendMessageW(list, WM_SETFONT, font as WPARAM, 1);
        (comctl().set_window_subclass)(list, list_proc, 0, 0);
        SetWindowPos(list, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        scrollbar::clip(list, Some((r.width(), r.height())));
        let inner = r.width() - pad;
        let mut used = 0;
        for (i, (title, share)) in columns.iter().enumerate() {
            let cx = if i + 1 == columns.len() { inner - used } else { inner * share / 100 };
            used += cx;
            let mut text = wide(title);
            let col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                fmt: LVCFMT_LEFT,
                cx,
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
    };
    let header = client_rect(send(list, LVM_GETHEADER, 0, 0) as HWND).height();
    thin.place(r.right + t.s(10), r.top + header, r.bottom);
    list
}

/// 列數改了：重畫清單、細線跟著更新
pub(super) fn set_count(list: HWND, count: usize, thin: &mut Thin) {
    unsafe {
        SendMessageW(list, LVM_SETITEMCOUNT, count, LVSICF_NOSCROLL as LPARAM);
        InvalidateRect(list, std::ptr::null(), 0);
        thin.reset(GetParent(list), scrollbar::window_range(list, false).unwrap_or_default());
    }
}

/// 用戶區固定空出 Windows 捲軸的寬度；滑鼠移動、捲動通知對話方塊畫細線
unsafe extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let dlg = GetParent(hwnd);
    match msg {
        WM_NCCALCSIZE => {
            let window = *(lparam as *const RECT);
            let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
            scrollbar::reserve_right(lparam, window, scrollbar::native_size(app::theme().dpi).0);
            return result;
        }
        WM_MOUSEMOVE => {
            let mut pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
            ClientToScreen(hwnd, &mut pt);
            ScreenToClient(dlg, &mut pt);
            let at = ((pt.y as u16 as u32) << 16 | pt.x as u16 as u32) as LPARAM;
            SendMessageW(dlg, WM_TABLE_HOVER, 1, at);
            track_mouse_leave(hwnd);
        }
        WM_MOUSELEAVE => {
            SendMessageW(dlg, WM_TABLE_HOVER, 0, 0);
        }
        _ => {}
    }
    let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
    // 不管怎麼捲的（滾輪、鍵盤），重畫時看位置變了沒
    if msg == WM_PAINT {
        SendMessageW(dlg, WM_TABLE_SCROLLED, 0, 0);
    }
    result
}

/// 細線拖到的位置：清單的捲動單位是列
fn scroll_list(list: HWND, to: i32) {
    let Some(range) = scrollbar::window_range(list, false) else { return };
    let mut row = RECT { left: LVIR_BOUNDS, ..RECT::default() };
    send(list, LVM_GETITEMRECT, 0, &mut row as *mut RECT as LPARAM);
    let dy = (i64::from(to) - i64::from(range.pos)) * i64::from(row.height().max(1));
    send(list, LVM_SCROLL, 0, dy.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as isize);
    unsafe {
        UpdateWindow(list);
    }
}

/// 對照表右邊的細線捲軸：靠近變粗、可以拖、按在上下空白翻頁。對話方塊程序先交給這裡，回傳 Some 表示處理好了
pub(super) unsafe fn thin_message(dlg: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, thin: &mut Thin, list: HWND) -> Option<LRESULT> {
    let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
    match msg {
        WM_MOUSEMOVE => {
            if let Some(to) = thin.drag(y) {
                scroll_list(list, to);
            } else {
                thin.hover(dlg, Some((x, y)));
                track_mouse_leave(dlg);
            }
        }
        WM_MOUSELEAVE => thin.hover(dlg, None),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => match thin.press(dlg, x, y) {
            Some(Some(to)) => scroll_list(list, to),
            Some(None) => {
                SetCapture(dlg);
            }
            None => {}
        },
        WM_LBUTTONUP => {
            if thin.dragging() {
                ReleaseCapture();
                thin.release(dlg);
            }
        }
        WM_CAPTURECHANGED => thin.release(dlg),
        WM_TIMER if wparam == TIMER_THIN => thin.timer(dlg),
        WM_TABLE_HOVER => thin.hover(dlg, (wparam != 0).then_some((x, y))),
        WM_TABLE_SCROLLED => thin.scrolled(dlg, scrollbar::window_range(list, false).unwrap_or_default()),
        WM_SETTINGCHANGE => {
            thin.settings_changed(dlg);
            return None;
        }
        _ => return None,
    }
    Some(0)
}

/// 對話方塊的背景：標題、文字框的圓角框、對照表的外框與細線、底部按鈕列上面的線
pub(super) unsafe fn paint(dlg: HWND, heading: &str, fonts: &Fonts, percent: u32, frames: &[(RECT, HWND)], list_rect: RECT, thin: &Thin) {
    let t = app::theme();
    let k = |v: i32| px(v, percent);
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(dlg, &mut ps);
    let rect = client_rect(dlg);
    {
        let buf = theme::Buffered::new(hdc, rect);
        theme::fill(buf.hdc, &rect, t.pal.surface);
        let head = RECT { left: k(24), top: k(16), right: rect.right - k(24), bottom: k(54) };
        theme::draw_text(buf.hdc, heading, &head, fonts.heading, t.pal.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let focus = GetFocus();
        for (frame, edit) in frames {
            let border = if focus == *edit {
                t.pal.accent
            } else if IsWindowEnabled(*edit) == 0 {
                theme::blend(t.pal.line, t.pal.surface, 0.5)
            } else {
                t.pal.line
            };
            theme::round_rect(buf.hdc, frame, k(8), Some(t.pal.surface), Some(border));
        }
        let frame = RECT { left: list_rect.left - 1, top: list_rect.top - 1, right: list_rect.right + 1, bottom: list_rect.bottom + 1 };
        theme::fill(buf.hdc, &frame, t.pal.line);
        thin.paint(dlg, buf.hdc, t.pal.muted, t.pal.surface);
        let bar_top = rect.bottom - k(68);
        let line = RECT { left: 0, top: bar_top, right: rect.right, bottom: bar_top + 1 };
        theme::fill(buf.hdc, &line, t.pal.line);
    }
    EndPaint(dlg, &ps);
}

/// 文字框與標籤的顏色（`muted_id` 那個標籤用次要文字色）
pub(super) unsafe fn ctl_color(wparam: WPARAM, lparam: LPARAM, muted_id: u16) -> LRESULT {
    let t = app::theme();
    let hdc = wparam as HDC;
    let id = GetWindowLongPtrW(lparam as HWND, -12 /* GWLP_ID */) as u16;
    let disabled = IsWindowEnabled(lparam as HWND) == 0;
    SetTextColor(hdc, if id == muted_id || disabled { t.pal.muted } else { t.pal.ink });
    SetBkColor(hdc, t.pal.surface);
    t.brushes.surface
}
