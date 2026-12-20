//! 自己畫的對話方塊（設定、批次重新命名、選色）與說明視窗共用的部分：
//! 螢幕的工作區、版面縮放比例、建立置中的對話方塊視窗，以及強制回應的訊息迴圈。

use super::sys::*;
use super::util::*;

/// `owner` 所在螢幕的工作區（扣掉工作列）
pub fn work_area(owner: HWND) -> RECT {
    unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
        mi.rcWork
    }
}

/// 版面縮放比例：跟著文字大小，但 `base_w` × `base_h`（100% 時的邏輯像素）的視窗要放得進螢幕的工作區
/// （放不下就縮小，最小 100%）
pub fn layout_percent(text_size: u32, work: &RECT, dpi: u32, base_w: i32, base_h: i32) -> u32 {
    // 不呼叫 Win32（單元測試在其他平台也能跑）：邏輯像素 × 百分比 × DPI ÷ 96
    let px = |v: i32, pct: u32| (v as i64 * pct as i64 * dpi as i64 / (100 * 96)) as i32;
    let mut pct = text_size.max(100);
    while pct > 100 && (px(base_w, pct) > work.width() * 96 / 100 || px(base_h, pct) > work.height() * 92 / 100) {
        pct -= 5;
    }
    pct.max(100)
}

/// `cw` × `ch` 的視窗置中在 `owner` 上、但不超出工作區時的左上角
pub fn center_on(owner: HWND, cw: i32, ch: i32, work: &RECT) -> (i32, i32) {
    let mut or = RECT::default();
    unsafe {
        GetWindowRect(owner, &mut or);
    }
    let x = (or.left + (or.width() - cw) / 2).clamp(work.left, (work.right - cw).max(work.left));
    let y = (or.top + (or.height() - ch) / 2).clamp(work.top, (work.bottom - ch).max(work.top));
    (x, y)
}

/// 建立強制回應對話方塊的視窗（還沒顯示）：置中在 `owner` 上、不超出工作區，再依框線補足大小，
/// 讓內容區正好是 `cw` × `ch`。失敗時回傳 0。
pub fn create(owner: HWND, class: &str, title: &str, cw: i32, ch: i32, work: &RECT) -> HWND {
    let class = wide(class);
    let title = wide(title);
    let (x, y) = center_on(owner, cw, ch, work);
    unsafe {
        let dlg = CreateWindowExW(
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
        );
        if dlg != 0 {
            let mut wr = RECT::default();
            GetWindowRect(dlg, &mut wr);
            let cr = client_rect(dlg);
            let (fw, fh) = (wr.width() - cr.width(), wr.height() - cr.height());
            let top = wr.top.min((work.bottom - ch - fh).max(work.top));
            SetWindowPos(dlg, 0, wr.left, top, cw + fw, ch + fh, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        dlg
    }
}

/// 強制回應對話方塊的訊息迴圈，`done()` 變成 true 時結束。`key` 先看送到對話方塊（或其中控制項）的
/// WM_KEYDOWN，回傳 true 表示已處理。收到 WM_QUIT 時提早結束並回傳它的結束代碼：
/// 呼叫的一方收拾好對話方塊之後要再 `PostQuitMessage`，主視窗的迴圈才會結束。
pub unsafe fn run(dlg: HWND, done: impl Fn() -> bool, mut key: impl FnMut(&MSG) -> bool) -> Option<i32> {
    let mut msg: MSG = std::mem::zeroed();
    while !done() {
        if GetMessageW(&mut msg, 0, 0, 0) <= 0 {
            return Some(msg.wParam as i32);
        }
        let is_char = msg.message == WM_CHAR || msg.message == WM_SYSCHAR;
        if (is_char || msg.message == WM_KEYDOWN) && (msg.hwnd == dlg || IsChild(dlg, msg.hwnd) != 0) {
            if is_char {
                // 對話方塊管理員在按到沒有對應的字母或 Alt＋字母時會發出提示音；
                // 只有文字框需要字元，其他控制項的字元訊息直接略過。
                if msg.message == WM_SYSCHAR || !class_name(msg.hwnd).eq_ignore_ascii_case("Edit") {
                    continue;
                }
            } else if key(&msg) {
                continue;
            }
        }
        if IsDialogMessageW(dlg, &mut msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    None
}

