//! 設定 › 右鍵選單：要顯示哪些項目的勾選清單（自己畫、可以捲動，設定視窗的子視窗）。
//!
//! 列是分段的標題、勾選項目或一行說明。點一下或空白鍵打勾、取消；方向鍵、Home、End、PageUp、PageDown 選列。
//! 打勾改了以 WM_COMMAND（通知碼 1）告訴設定視窗，按「儲存」才寫進設定。

use super::app;
use super::scrollbar::{Thin, TIMER_THIN};
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::scrollbar::Range;
use std::cell::Cell;

pub const CLASS: &str = "FeatherFiles.CheckList";

thread_local! {
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

pub struct Fonts {
    pub normal: HFONT,
    pub bold: HFONT,
    pub small: HFONT,
}

pub enum Row {
    Header(String),
    /// `keys`：這一列代表的代號和各自的預設（名稱相同的項目合成一列）
    Check { label: String, on: bool, keys: Vec<(String, bool)> },
    Note(String),
}

impl Row {
    fn checkable(&self) -> bool {
        matches!(self, Row::Check { .. })
    }
}

struct Data {
    id: u16,
    rows: Vec<Row>,
    fonts: Fonts,
    percent: u32,
    scroll: i32,
    hot: Option<usize>,
    focus: usize,
    tracking: bool,
    thin: Thin,
}

impl Data {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn row_h(&self) -> i32 {
        self.k(32).max(theme::line_height(self.fonts.normal) + self.k(10))
    }

    fn pad(&self) -> i32 {
        self.k(4)
    }

    fn total(&self) -> i32 {
        self.rows.len() as i32 * self.row_h() + 2 * self.pad()
    }

    fn row_rect(&self, client: &RECT, row: usize) -> RECT {
        let top = self.pad() + row as i32 * self.row_h() - self.scroll;
        RECT { left: self.k(4), top, right: client.right - app::theme().s(10), bottom: top + self.row_h() }
    }

    /// 從 `from` 往 `step` 的方向找下一個能打勾的列（沒有就留在原地）
    fn next(&self, from: usize, step: isize, count: usize) -> usize {
        let mut at = from;
        let mut i = from as isize;
        let mut left = count;
        while left > 0 {
            i += step;
            if i < 0 || i as usize >= self.rows.len() {
                break;
            }
            if self.rows[i as usize].checkable() {
                at = i as usize;
                left -= 1;
            }
        }
        at
    }
}

fn register(hinst: HINSTANCE) {
    if REGISTERED.with(|r| r.replace(true)) {
        return;
    }
    register_class(hinst, CLASS, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS, list_proc, IDC_ARROW);
}

/// 建立清單（字型由設定視窗擁有，這裡不刪）
pub fn create(parent: HWND, id: u16, name: &str, rect: RECT, fonts: Fonts, percent: u32) -> HWND {
    register(unsafe { GetModuleHandleW(std::ptr::null()) });
    let d = Box::new(Data { id, rows: Vec::new(), fonts, percent, scroll: 0, hot: None, focus: 0, tracking: false, thin: Thin::new().keep_visible() });
    let class = wide(CLASS);
    let name = wide(name);
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd == 0 {
            return 0;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(d) as isize);
        update_scroll(hwnd);
        hwnd
    }
}

unsafe fn data<'a>(hwnd: HWND) -> Option<&'a mut Data> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data).as_mut()
}

/// 換成這些列（捲動位置和選到的列盡量不動）
pub fn set(hwnd: HWND, rows: Vec<Row>) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.rows = rows;
            d.hot = None;
            if !d.rows.get(d.focus).is_some_and(Row::checkable) {
                d.focus = d.rows.iter().position(Row::checkable).unwrap_or(0);
            }
        }
        update_scroll(hwnd);
        invalidate(hwnd);
    }
}

/// 每個代號：（代號, 有沒有勾, 預設）
pub fn states(hwnd: HWND) -> Vec<(String, bool, bool)> {
    unsafe {
        data(hwnd)
            .map(|d| {
                d.rows
                    .iter()
                    .filter_map(|r| match r {
                        Row::Check { on, keys, .. } => Some(keys.iter().map(|(k, default)| (k.clone(), *on, *default))),
                        _ => None,
                    })
                    .flatten()
                    .collect()
            })
            .unwrap_or_default()
    }
}

unsafe fn toggle(hwnd: HWND, row: usize) {
    let Some(d) = data(hwnd) else { return };
    let Some(Row::Check { on, .. }) = d.rows.get_mut(row) else { return };
    *on = !*on;
    d.focus = row;
    let id = d.id as usize;
    invalidate(hwnd);
    SendMessageW(GetParent(hwnd), WM_COMMAND, id | (1 << 16), hwnd as LPARAM);
}

unsafe fn clamp_scroll(hwnd: HWND, d: &mut Data) -> Range {
    let view = client_rect(hwnd).height().max(1);
    let total = d.total();
    d.scroll = d.scroll.clamp(0, (total - view).max(0));
    Range { min: 0, max: total.max(1) - 1, page: view, pos: d.scroll }
}

unsafe fn update_scroll(hwnd: HWND) {
    let Some(d) = data(hwnd) else { return };
    let r = client_rect(hwnd);
    let t = app::theme();
    d.thin.place(r.right - t.s(3), t.s(6), r.bottom - t.s(6));
    let range = clamp_scroll(hwnd, d);
    d.thin.reset(hwnd, range);
}

unsafe fn scroll_to(hwnd: HWND, pos: i32) {
    let Some(d) = data(hwnd) else { return };
    d.scroll = pos;
    let range = clamp_scroll(hwnd, d);
    d.thin.scrolled(hwnd, range);
    invalidate(hwnd);
}

unsafe fn ensure_visible(hwnd: HWND, row: usize) {
    let Some(d) = data(hwnd) else { return };
    // 第一個項目上面的標題一起露出來
    let first = if row > 0 && matches!(d.rows.get(row - 1), Some(Row::Header(_))) { row - 1 } else { row };
    let top = d.pad() + first as i32 * d.row_h();
    let bottom = d.pad() + (row as i32 + 1) * d.row_h();
    let view = client_rect(hwnd).height();
    if top - d.pad() < d.scroll {
        scroll_to(hwnd, top - d.pad());
    } else if bottom + d.pad() > d.scroll + view {
        scroll_to(hwnd, bottom + d.pad() - view);
    }
}

unsafe fn hit(hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    let d = data(hwnd)?;
    let client = client_rect(hwnd);
    let row = (y + d.scroll - d.pad()).div_euclid(d.row_h().max(1));
    if row < 0 || !d.rows.get(row as usize).is_some_and(Row::checkable) {
        return None;
    }
    d.row_rect(&client, row as usize).contains(x, y).then_some(row as usize)
}

unsafe extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = data(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, d);
            return 0;
        }
        WM_SIZE => {
            update_scroll(hwnd);
            return 0;
        }
        WM_GETDLGCODE => return DLGC_WANTARROWS,
        WM_SETFOCUS | WM_KILLFOCUS => {
            invalidate(hwnd);
            return 0;
        }
        WM_VSCROLL => {
            let view = client_rect(hwnd).height();
            let line = d.row_h();
            let pos = match loword(wparam) as usize {
                SB_LINEUP => d.scroll - line,
                SB_LINEDOWN => d.scroll + line,
                SB_PAGEUP => d.scroll - (view - line).max(line),
                SB_PAGEDOWN => d.scroll + (view - line).max(line),
                SB_TOP => 0,
                SB_BOTTOM => i32::MAX / 2,
                _ => d.scroll,
            };
            scroll_to(hwnd, pos);
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            let pos = d.scroll - delta * d.row_h() * 2 / 120;
            scroll_to(hwnd, pos);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !d.tracking {
                track_mouse_leave(hwnd);
                d.tracking = true;
            }
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            if let Some(to) = d.thin.drag(y) {
                scroll_to(hwnd, to);
                return 0;
            }
            d.thin.hover(hwnd, Some((x, y)));
            let h = hit(hwnd, x, y);
            let Some(d) = data(hwnd) else { return 0 };
            if h != d.hot {
                d.hot = h;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            d.tracking = false;
            d.hot = None;
            d.thin.hover(hwnd, None);
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(hwnd);
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            let Some(d) = data(hwnd) else { return 0 };
            match d.thin.press(hwnd, x, y) {
                Some(Some(to)) => {
                    scroll_to(hwnd, to);
                    return 0;
                }
                Some(None) => {
                    SetCapture(hwnd);
                    return 0;
                }
                None => {}
            }
            if let Some(row) = hit(hwnd, x, y) {
                toggle(hwnd, row);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if d.thin.dragging() {
                ReleaseCapture();
                if let Some(d) = data(hwnd) {
                    d.thin.release(hwnd);
                }
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            d.thin.release(hwnd);
            invalidate(hwnd);
            return 0;
        }
        WM_TIMER if wparam == TIMER_THIN => {
            d.thin.timer(hwnd);
            return 0;
        }
        WM_KEYDOWN => {
            let page = (client_rect(hwnd).height() / d.row_h().max(1)).max(2) as usize - 1;
            let all = d.rows.len();
            let target = match wparam as u32 {
                VK_UP => Some(d.next(d.focus, -1, 1)),
                VK_DOWN => Some(d.next(d.focus, 1, 1)),
                VK_PRIOR => Some(d.next(d.focus, -1, page)),
                VK_NEXT => Some(d.next(d.focus, 1, page)),
                VK_HOME => Some(d.next(d.focus, -1, all)),
                VK_END => Some(d.next(d.focus, 1, all)),
                VK_SPACE => {
                    let row = d.focus;
                    ensure_visible(hwnd, row);
                    toggle(hwnd, row);
                    return 0;
                }
                _ => None,
            };
            if let Some(row) = target {
                d.focus = row;
                ensure_visible(hwnd, row);
                invalidate(hwnd);
                return 0;
            }
        }
        WM_CHAR => return 0,
        WM_NCDESTROY => {
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut Data;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn paint(hwnd: HWND, d: &Data) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = theme::Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let t = app::theme();
        let p = &t.pal;
        theme::fill(dc, &rect, p.surface);
        let focused = GetFocus() == hwnd;
        for (i, row) in d.rows.iter().enumerate() {
            let r = d.row_rect(&rect, i);
            if r.bottom < 0 || r.top > rect.bottom {
                continue;
            }
            let text = RECT { left: r.left + d.k(10), right: r.right - d.k(8), ..r };
            match row {
                Row::Header(title) => theme::draw_text(dc, title, &text, d.fonts.bold, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS),
                Row::Note(note) => theme::draw_text(dc, note, &text, d.fonts.small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS),
                Row::Check { label, on, .. } => {
                    let pill = RECT { left: r.left, top: r.top + d.k(1), right: r.right, bottom: r.bottom - d.k(1) };
                    let at_focus = focused && d.focus == i;
                    if d.hot == Some(i) || at_focus {
                        let border = at_focus.then_some(theme::blend(p.ink, p.surface, 0.25));
                        theme::round_rect(dc, &pill, d.k(8), Some(theme::blend(p.ink, p.surface, 0.05)), border);
                    }
                    let box_w = d.k(24);
                    let gr = RECT { left: r.left + d.k(10), top: r.top, right: r.left + d.k(10) + box_w, bottom: r.bottom };
                    let (mark, color) = if *on { (glyph::CHECKBOX_CHECKED, p.accent) } else { (glyph::CHECKBOX, theme::blend(p.ink, p.surface, 0.7)) };
                    theme::draw_text(dc, &mark.to_string(), &gr, t.fonts.icon, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    let tr = RECT { left: gr.right + d.k(6), ..text };
                    theme::draw_text(dc, label, &tr, d.fonts.normal, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                }
            }
        }
        d.thin.paint(hwnd, dc, p.muted, p.surface);
        theme::round_rect(dc, &rect, d.k(12), None, Some(p.line));
    }
    EndPaint(hwnd, &ps);
}
