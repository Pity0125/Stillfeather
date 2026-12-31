//! 滑鼠停著出現的提示框：出現的時機、位置照舊交給 Windows 的提示控制項，外觀由這裡畫成和右鍵選單
//! 一樣（主題的底色、細框、文字色；Windows 11 有小圓角）。按鈕提示後面的快速鍵用次要文字色。
//!
//! 兩種提示都走這裡：按鈕的提示、清單被截斷的文字與收合側欄的名稱（程式自己控制位置的那個）。

use super::app;
use super::sys::*;
use super::theme;
use super::util::*;

const SUBCLASS: usize = 0x7101;
/// 按鈕提示：「名稱 · 快速鍵」的快速鍵畫成次要文字色
pub const KEY_HINT: usize = 1;
/// 名稱和快速鍵之間的分隔（見 `App::set_tooltip`）
pub const HINT_SEPARATOR: &str = " · ";

/// 建立提示視窗（屬於 `owner`）；`flags` 是 [`KEY_HINT`] 或 0
pub fn create(owner: HWND, flags: usize) -> HWND {
    let class = wide("tooltips_class32");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
            0,
            0,
            0,
            0,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    };
    attach(hwnd, flags);
    hwnd
}

/// 接手 `tip` 的外觀。可以重複呼叫（換主題、換縮放時重新套一次）。
pub fn attach(tip: HWND, flags: usize) {
    if tip == 0 {
        return;
    }
    let t = app::theme();
    unsafe {
        // 關掉 Windows 的視覺樣式：底色、外框、邊界才由我們決定
        let empty = [0u16; 1];
        SetWindowTheme(tip, empty.as_ptr(), empty.as_ptr());
        (comctl().set_window_subclass)(tip, tip_proc, SUBCLASS, flags);
        // 沒有非客戶區（傳統樣式的黑框）
        SetWindowPos(tip, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let margin = RECT { left: t.s(6), top: t.s(3), right: t.s(6), bottom: t.s(3) };
        send(tip, TTM_SETMARGIN, 0, &margin as *const RECT as LPARAM);
        // 圓角在第一次顯示之前就設好，不然第一個提示是方角
        frame(tip, theme::blend(t.pal.ink, t.pal.surface, 0.18));
        InvalidateRect(tip, std::ptr::null(), 1);
    }
}

/// 圓角與外框顏色（Windows 11）；回傳 Windows 有沒有接受，沒有的話外框自己畫
fn frame(hwnd: HWND, border: COLORREF) -> bool {
    unsafe {
        let round: u32 = 3; // DWMWCP_ROUNDSMALL
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const u32 as *const std::ffi::c_void, 4);
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const COLORREF as *const std::ffi::c_void, 4) >= 0
    }
}

unsafe fn paint(hwnd: HWND, hdc: HDC, flags: usize) {
    let t = app::theme();
    let p = &t.pal;
    let rect = client_rect(hwnd);
    let border = theme::blend(p.ink, p.surface, 0.18);
    theme::fill(hdc, &rect, p.surface);
    if !frame(hwnd, border) {
        for edge in [
            RECT { bottom: rect.top + 1, ..rect },
            RECT { top: rect.bottom - 1, ..rect },
            RECT { right: rect.left + 1, ..rect },
            RECT { left: rect.right - 1, ..rect },
        ] {
            theme::fill(hdc, &edge, border);
        }
    }
    let text = window_text(hwnd);
    if text.is_empty() {
        return;
    }
    let font = match send(hwnd, WM_GETFONT, 0, 0) as HFONT {
        0 => t.fonts.ui,
        f => f,
    };
    // 控制項照自己的字型與邊界決定大小：文字在裡面置中，四周留白就一樣
    let wrap = (rect.width() - t.s(8)).max(1);
    let format = DT_LEFT | DT_WORDBREAK | DT_EXPANDTABS;
    let height = theme::text_height(hdc, &text, font, wrap, format);
    let single = !text.contains('\n') && theme::text_width(hdc, &text, font) <= wrap;
    let width = if single { theme::text_width(hdc, &text, font) } else { wrap };
    let left = rect.left + (rect.width() - width).max(0) / 2;
    let top = rect.top + (rect.height() - height).max(0) / 2;
    let area = RECT { left, top, right: left + width, bottom: top + height };
    match text.rfind(HINT_SEPARATOR).filter(|_| flags == KEY_HINT && single) {
        Some(at) => {
            let (name, hint) = text.split_at(at);
            theme::draw_text(hdc, name, &area, font, p.ink, DT_LEFT | DT_SINGLELINE);
            let after = RECT { left: left + theme::text_width(hdc, name, font), ..area };
            theme::draw_text(hdc, hint, &after, font, p.muted, DT_LEFT | DT_SINGLELINE);
        }
        None => theme::draw_text(hdc, &text, &area, font, p.ink, if single { DT_LEFT | DT_SINGLELINE } else { format }),
    }
}

unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, flags: usize) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        // 整個視窗都是客戶區
        WM_NCCALCSIZE | WM_NCPAINT => return 0,
        WM_PAINT => {
            if wparam != 0 {
                paint(hwnd, wparam as HDC, flags);
                return 0;
            }
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hwnd, hdc, flags);
            EndPaint(hwnd, &ps);
            return 0;
        }
        // 淡入、淡出時 Windows 用這個把內容畫到記憶體
        WM_PRINTCLIENT => {
            paint(hwnd, wparam as HDC, flags);
            return 0;
        }
        _ => {}
    }
    (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam)
}
