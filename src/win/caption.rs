//! 自己畫的標題列：開著背景圖（而且「標題列配合背景圖」開著）時，標題列併進用戶區，圖片才鋪得到視窗最頂端。
//! 其他時候是 Windows 原本的標題列，這裡什麼都不做。
//!
//! 只有上面併進來（`WM_NCCALCSIZE`），左右和下面的邊框照舊。高度和原本的標題列一樣，版面整個往下讓
//! （layout.rs 的 relayout），所以換來換去時下面的內容不會動。拖曳、連點放大、貼齊靠
//! `WM_NCHITTEST` 回傳對應的位置，由 Windows 處理；放大鈕回傳 `HTMAXBUTTON`，Windows 11 才會出現貼齊版面選單。

use super::app::{id, App};
use super::settings_dialog;
use super::sys::*;
use super::theme;
use super::util::*;

/// 按鈕寬、圖示大小（96 DPI），同 Windows 11
const BUTTON_W: i32 = 46;
const GLYPH: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Minimize,
    Maximize,
    Close,
}

impl Button {
    fn from_hit(hit: usize) -> Option<Button> {
        match hit as LRESULT {
            HTMINBUTTON => Some(Button::Minimize),
            HTMAXBUTTON => Some(Button::Maximize),
            HTCLOSE => Some(Button::Close),
            _ => None,
        }
    }

    fn hit(self) -> LRESULT {
        match self {
            Button::Minimize => HTMINBUTTON,
            Button::Maximize => HTMAXBUTTON,
            Button::Close => HTCLOSE,
        }
    }
}

#[derive(Default)]
pub struct Caption {
    /// 現在用自己畫的標題列
    on: bool,
    /// 標題列在用戶區裡的高度；沒有用時是 0
    pub(super) height: i32,
    hot: Option<Button>,
    pressed: Option<Button>,
    inactive: bool,
}

/// 上下邊框（可以拖曳改大小的那一圈）的厚度。用視窗現在的 DPI：移到縮放比例不同的螢幕時，主題的 DPI 比較晚才換
fn frame(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// 這個螢幕的某一邊有自動隱藏的工作列
unsafe fn auto_hide_taskbar(edge: u32, monitor: RECT) -> bool {
    let mut d: APPBARDATA = std::mem::zeroed();
    d.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
    d.uEdge = edge;
    d.rc = monitor;
    SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut d) != 0
}

impl App {
    /// 標題列的高度，不管現在是誰畫的：換過去之前就要知道圖片該多高
    pub(super) fn caption_room(&self) -> i32 {
        if self.caption.on {
            return self.caption.height;
        }
        unsafe {
            let (mut r, mut at) = (RECT::default(), POINT { x: 0, y: 0 });
            GetWindowRect(self.hwnd, &mut r);
            ClientToScreen(self.hwnd, &mut at);
            at.y - r.top - if IsZoomed(self.hwnd) != 0 || self.backdrop.maximizing() { frame(self.hwnd) } else { 0 }
        }
    }

    /// 背景圖要多大：換成（或換掉）自己畫的標題列之後的用戶區
    pub(super) fn backdrop_size(&self, title_bar: bool) -> (i32, i32) {
        let r = client_rect(self.hwnd);
        let extra = if title_bar == self.caption.on || r.height() <= 0 { 0 } else if title_bar { self.caption_room() } else { -self.caption.height };
        (r.width(), r.height() + extra)
    }

    pub(super) fn own_caption(&self) -> bool {
        self.caption.on
    }

    /// 換成自己畫的標題列，或換回 Windows 的。視窗的外框不變
    pub(super) fn use_own_caption(&mut self, on: bool) {
        if self.caption.on == on {
            return;
        }
        self.caption = Caption { on, inactive: unsafe { GetForegroundWindow() } != self.hwnd, ..Default::default() };
        unsafe {
            // 用戶區的大小跟著變：WM_SIZE 會重排版面
            SetWindowPos(self.hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }

    /// 由左到右的按鈕和位置（選擇器沒有最小化）
    fn caption_buttons(&self) -> Vec<(Button, RECT)> {
        let style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_STYLE) } as u32;
        let shown = [(Button::Minimize, WS_MINIMIZEBOX), (Button::Maximize, WS_MAXIMIZEBOX), (Button::Close, 0)].into_iter().filter(|(_, s)| style & s == *s);
        let shown: Vec<Button> = shown.map(|(b, _)| b).collect();
        let (w, right) = (self.s(BUTTON_W), client_rect(self.hwnd).right);
        let left = right - w * shown.len() as i32;
        shown.into_iter().enumerate().map(|(i, b)| (b, RECT::new(left + i as i32 * w, 0, w, self.caption.height))).collect()
    }

    fn redraw_caption(&self, whole: bool) {
        let mut r = RECT { left: 0, top: 0, right: client_rect(self.hwnd).right, bottom: self.caption.height };
        if !whole {
            r.left = self.caption_buttons().first().map_or(0, |(_, b)| b.left);
        }
        unsafe {
            InvalidateRect(self.hwnd, &r, 0);
        }
    }

    fn point_at(&mut self, hot: Option<Button>, pressed: Option<Button>) {
        if (self.caption.hot, self.caption.pressed) != (hot, pressed) {
            (self.caption.hot, self.caption.pressed) = (hot, pressed);
            self.redraw_caption(false);
        }
    }

    /// 主視窗的非用戶區訊息；None 是照原本的處理
    pub(super) unsafe fn caption_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if !self.caption.on {
            return None;
        }
        let hwnd = self.hwnd;
        match msg {
            WM_NCCALCSIZE if IsIconic(hwnd) == 0 => {
                // 兩種參數的開頭都是視窗的矩形，算完換成用戶區的
                let r = &mut *(lparam as *mut RECT);
                let window = *r;
                let result = DefWindowProcW(hwnd, msg, wparam, lparam);
                let native = r.top - window.top;
                // 最大化的視窗比螢幕大一圈邊框：上面那一圈在螢幕外
                let outside = if IsZoomed(hwnd) != 0 { frame(hwnd) } else { 0 };
                r.top = window.top + outside;
                self.caption.height = (native - outside).max(0);
                if outside > 0 {
                    // 蓋滿整個螢幕會被當成全螢幕，自動隱藏的工作列就叫不出來：在它那一邊留一點
                    let screen = super::app::monitor_info(MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST)).rcMonitor;
                    if auto_hide_taskbar(ABE_TOP, screen) {
                        r.top = r.top.max(screen.top + 2);
                    }
                    if auto_hide_taskbar(ABE_BOTTOM, screen) {
                        r.bottom = r.bottom.min(screen.bottom - 2);
                    }
                    if auto_hide_taskbar(ABE_LEFT, screen) {
                        r.left = r.left.max(screen.left + 2);
                    }
                    if auto_hide_taskbar(ABE_RIGHT, screen) {
                        r.right = r.right.min(screen.right - 2);
                    }
                }
                Some(result)
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(hwnd, msg, wparam, lparam);
                if hit != HTCLIENT {
                    return Some(hit);
                }
                let mut p = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                ScreenToClient(hwnd, &mut p);
                if p.y >= self.caption.height {
                    return Some(hit);
                }
                let button = self.caption_buttons().into_iter().find(|(_, r)| r.contains(p.x, p.y)).map(|(b, _)| b);
                // 最上緣拖曳改高度；按鈕上面留窄一點，比較好按
                let edge = if IsZoomed(hwnd) != 0 { 0 } else { frame(hwnd) / if button.is_some() { 2 } else { 1 } };
                // 左右兩端是角落，可以斜著拉
                let (corner, width) = (2 * frame(hwnd), client_rect(hwnd).width());
                let top = if p.x < corner { HTTOPLEFT } else if p.x >= width - corner { HTTOPRIGHT } else { HTTOP };
                Some(if p.y < edge { top } else { button.map_or(HTCAPTION, Button::hit) })
            }
            WM_NCMOUSEMOVE => {
                let hot = Button::from_hit(wparam);
                self.point_at(hot, self.caption.pressed.filter(|p| Some(*p) == hot));
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                hot.map(|_| 0)
            }
            WM_NCMOUSELEAVE => {
                self.point_at(None, None);
                None
            }
            // 按鈕上的按下不能交給 Windows：它會畫出舊樣式的按鈕
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                let b = Button::from_hit(wparam)?;
                self.point_at(Some(b), Some(b));
                Some(0)
            }
            WM_NCLBUTTONUP => {
                let b = Button::from_hit(wparam)?;
                let clicked = self.caption.pressed == Some(b);
                self.point_at(Some(b), None);
                if clicked {
                    let command = match b {
                        Button::Minimize => SC_MINIMIZE,
                        Button::Maximize if IsZoomed(hwnd) != 0 => SC_RESTORE,
                        Button::Maximize => SC_MAXIMIZE,
                        Button::Close => SC_CLOSE,
                    };
                    // 按鈕的位置馬上要變（或視窗不見）：先回到沒有滑過的樣子
                    self.point_at(None, None);
                    PostMessageW(hwnd, WM_SYSCOMMAND, command, lparam);
                }
                Some(0)
            }
            // 標題列右鍵：系統選單（還原、移動、關閉…）。標題列不是 Windows 畫的，它不會自己跳出來
            WM_NCRBUTTONDOWN if wparam as LRESULT == HTCAPTION => Some(0),
            WM_NCRBUTTONUP if wparam as LRESULT == HTCAPTION => {
                self.system_menu(get_x_lparam(lparam), get_y_lparam(lparam));
                Some(0)
            }
            WM_NCACTIVATE => {
                self.caption.inactive = wparam == 0;
                self.redraw_caption(true);
                // -1：不要重畫原本的標題列
                Some(DefWindowProcW(hwnd, msg, wparam, -1))
            }
            _ => None,
        }
    }

    unsafe fn system_menu(&self, x: i32, y: i32) {
        let hwnd = self.hwnd;
        let menu = GetSystemMenu(hwnd, 0);
        if menu == 0 {
            return;
        }
        let zoomed = IsZoomed(hwnd) != 0;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let items = [(SC_RESTORE, zoomed), (SC_MOVE, !zoomed), (SC_SIZE, !zoomed), (SC_MINIMIZE, style & WS_MINIMIZEBOX != 0), (SC_MAXIMIZE, !zoomed && style & WS_MAXIMIZEBOX != 0)];
        for (item, on) in items {
            EnableMenuItem(menu, item as u32, MF_BYCOMMAND | if on { 0 } else { MF_GRAYED });
        }
        SetMenuDefaultItem(menu, SC_CLOSE as u32, 0);
        // 這份選單是 Windows 的，用完要拿掉加上去的項目
        let page = settings_dialog::P_BACKGROUND;
        let link = id::SETTINGS_PAGE as usize + page;
        let text = wide(settings_dialog::link_text(page));
        let added = !self.picker_mode() && AppendMenuW(menu, MF_SEPARATOR, link + 1, std::ptr::null()) != 0 && AppendMenuW(menu, MF_STRING, link, text.as_ptr()) != 0;
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, hwnd, std::ptr::null());
        DeleteMenu(menu, link as u32, MF_BYCOMMAND);
        DeleteMenu(menu, link as u32 + 1, MF_BYCOMMAND);
        if added && command as usize == link {
            PostMessageW(hwnd, WM_COMMAND, link, 0);
        } else if command != 0 {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as WPARAM, 0);
        }
    }

    /// 畫在底色和背景圖上面
    pub(super) unsafe fn paint_caption(&self, dc: HDC) {
        if !self.caption.on || self.caption.height <= 0 {
            return;
        }
        let p = &self.theme.pal;
        let ink = if self.caption.inactive { p.muted } else { p.ink };
        let buttons = self.caption_buttons();
        let font = theme::icon_font_px(self.theme.fonts.icon_face, self.s(GLYPH));
        for (b, r) in &buttons {
            let (hot, pressed) = (self.caption.hot == Some(*b), self.caption.pressed == Some(*b));
            let mut color = ink;
            if hot && *b == Button::Close {
                theme::fill(dc, r, if pressed { rgb(179, 39, 28) } else { rgb(196, 43, 28) });
                color = rgb(255, 255, 255);
            } else if hot {
                theme::wash(dc, r, p.ink, if pressed { 16 } else { 26 });
                color = p.ink;
            }
            let glyph = match b {
                Button::Minimize => '\u{E921}',
                Button::Maximize if IsZoomed(self.hwnd) != 0 => '\u{E923}',
                Button::Maximize => '\u{E922}',
                Button::Close => '\u{E8BB}',
            };
            theme::draw_text(dc, &glyph.to_string(), r, font, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        DeleteObject(font);
        // 主視窗的左上角已經有名稱；選擇器要看得出是「開啟」還是「另存新檔」
        if let Some(pick) = self.picker.as_ref() {
            let r = RECT { left: self.s(16), top: 0, right: buttons.first().map_or(0, |(_, r)| r.left) - self.s(8), bottom: self.caption.height };
            theme::draw_text(dc, &pick.req.window_title(), &r, self.theme.fonts.ui, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
}
