//! 設定視窗用的拉桿：Windows 內建的拉桿（滑鼠、方向鍵、螢幕閱讀器都照舊），外觀自己畫。
//! 拉動時父視窗收到 WM_HSCROLL（lParam 是拉桿）；父視窗把 WM_NOTIFY 交給 [`notify`] 畫。

use super::sys::*;
use super::theme::{self, Buffered};
use super::util::*;

const TRACKBAR_CLASS: &str = "msctls_trackbar32";
const TBM_GETPOS: u32 = WM_USER;
const TBM_SETPOS: u32 = WM_USER + 5;
const TBM_SETRANGEMIN: u32 = WM_USER + 7;
const TBM_SETRANGEMAX: u32 = WM_USER + 8;
const TBM_SETPAGESIZE: u32 = WM_USER + 21;
const TBM_SETLINESIZE: u32 = WM_USER + 23;
const TBM_GETTHUMBRECT: u32 = WM_USER + 25;
const TBM_GETCHANNELRECT: u32 = WM_USER + 26;
const TBM_SETTHUMBLENGTH: u32 = WM_USER + 27;
const TBS_NOTICKS: u32 = 0x0010;
const TBS_FIXEDLENGTH: u32 = 0x0040;

/// 建立一條 `min`～`max` 的拉桿（一格 1，PgUp／PgDn 或點軌道一次 5）。`name` 給螢幕閱讀器
pub fn create(parent: HWND, id: u16, name: &str, r: RECT, min: u32, max: u32) -> HWND {
    let class = wide(TRACKBAR_CLASS);
    let name = wide(name);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_NOTICKS | TBS_FIXEDLENGTH,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        (super::comctl().set_window_subclass)(h, repaint_proc, 1, 0);
        send(h, TBM_SETTHUMBLENGTH, (r.height() * 5 / 8).max(8) as usize, 0);
        send(h, TBM_SETRANGEMIN, 0, min as LPARAM);
        send(h, TBM_SETRANGEMAX, 0, max as LPARAM);
        send(h, TBM_SETLINESIZE, 0, 1);
        send(h, TBM_SETPAGESIZE, 0, 5);
        h
    }
}

/// 拉動時 Windows 只重畫鈕原本的那一小塊，但自己畫的圓鈕比較寬，邊緣會留下殘影：每次都整條重畫
unsafe extern "system" fn repaint_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // Windows 會先把底塗成淺色，深色模式剛顯示時會閃一下白；底色在 notify 裡一起畫
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    (super::comctl().def_subclass_proc)(hwnd, msg, wparam, lparam)
}

pub fn value(h: HWND) -> u32 {
    send(h, TBM_GETPOS, 0, 0).max(0) as u32
}

pub fn set_value(h: HWND, v: u32) {
    send(h, TBM_SETPOS, 1, v as LPARAM);
}

/// 父視窗的 WM_NOTIFY：是拉桿要畫時整條自己畫（細軌道、左邊重點色、圓形的鈕），回傳要給 Windows 的值
pub unsafe fn notify(lparam: LPARAM) -> Option<LRESULT> {
    let cd = &*(lparam as *const NMCUSTOMDRAW);
    if cd.hdr.code != NM_CUSTOMDRAW || class_name(cd.hdr.hwndFrom) != TRACKBAR_CLASS {
        return None;
    }
    if cd.dwDrawStage != CDDS_PREPAINT {
        return Some(CDRF_DODEFAULT);
    }
    let h = cd.hdr.hwndFrom;
    let t = super::app::theme();
    let p = &t.pal;
    let rect = client_rect(h);
    let (mut thumb, mut channel) = (RECT::default(), RECT::default());
    send(h, TBM_GETTHUMBRECT, 0, &mut thumb as *mut RECT as LPARAM);
    send(h, TBM_GETCHANNELRECT, 0, &mut channel as *mut RECT as LPARAM);
    let enabled = IsWindowEnabled(h) != 0;
    let accent = if enabled { p.accent } else { theme::blend(p.ink, p.surface, 0.25) };
    let buf = Buffered::new(cd.hdc, rect);
    theme::fill(buf.hdc, &rect, p.surface);
    // 鈕畫成圓的：直徑是鈕的高度，中心照 Windows 算的位置
    let d = thumb.height().min(rect.height() - 2);
    let (cx, cy) = ((thumb.left + thumb.right) / 2, rect.top + rect.height() / 2);
    let bar = t.s(4);
    let line = RECT { left: channel.left, right: channel.right, top: cy - bar / 2, bottom: cy - bar / 2 + bar };
    theme::round_rect(buf.hdc, &line, bar, Some(theme::blend(p.ink, p.surface, 0.18)), None);
    if cx > line.left {
        theme::round_rect(buf.hdc, &RECT { right: cx, ..line }, bar, Some(accent), None);
    }
    let left = (cx - d / 2).clamp(rect.left, (rect.right - d).max(rect.left));
    let knob = RECT::new(left, cy - d / 2, d, d);
    theme::circle(buf.hdc, &knob, Some(p.surface), Some(if GetFocus() == h { p.accent } else { theme::blend(p.ink, p.surface, 0.3) }));
    theme::circle(buf.hdc, &knob.inflate(-d / 4, -d / 4), Some(accent), None);
    Some(CDRF_SKIPDEFAULT)
}
