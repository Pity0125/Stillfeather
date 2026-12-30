//! 「本機」頁：所有磁碟的卡片（名稱、用量條、剩餘空間）。每一欄一個容器蓋在清單的位置，每個磁碟是一個子視窗，
//! 螢幕閱讀器讀得到、Tab 與方向鍵可以走訪。版面與方向鍵的計算在 feather_core::drivepage。
//! 卡片上的動作（開啟、新分頁、右鍵選單…）一律貼訊息給主視窗處理（見 app/drivespage.rs）。

use super::access;
use super::app;
use super::placeicons;
use super::scrollbar;
use super::sys::*;
use super::theme::{self, Buffered};
use super::tree::Place;
use super::util::*;
use feather_core::drivepage::{self, Grid, Move};
use feather_core::paths::{self, DriveKind};
use feather_core::scrollbar::Range;
use feather_core::workspace::Side;

const PAGE_CLASS: &str = "FeatherFiles.Drives";
const CARD_CLASS: &str = "FeatherFiles.DriveCard";
/// wParam：欄（低 4 位）、動作（第 4～7 位）、第幾張卡片（第 8 位以上）；lParam：右鍵選單出現的螢幕座標
pub const WM_APP_DRIVES: u32 = WM_APP + 27;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Select,
    Open,
    NewTab,
    Menu,
    /// 在卡片上按 Backspace：上一頁（和清單一樣）
    Back,
    /// 空白處的右鍵選單（不看第幾張卡片）
    PageMenu,
}

impl Action {
    pub fn from_bits(v: usize) -> Option<Action> {
        [Action::Select, Action::Open, Action::NewTab, Action::Menu, Action::Back, Action::PageMenu].get(v).copied()
    }
}

/// 一張卡片要畫的內容
#[derive(Clone, PartialEq)]
pub(super) struct Drive {
    pub root: String,
    /// 「Windows (C:)」
    pub title: String,
    pub kind: DriveKind,
    pub place: Place,
    /// （剩餘, 總共）；讀不到（沒放光碟、斷線的網路磁碟）是 None
    pub space: Option<(u64, u64)>,
}

impl Drive {
    pub(super) fn kind_label(&self) -> &'static str {
        match self.kind {
            DriveKind::Fixed => tr!("本機磁碟", "Local Disk", "ローカル ディスク"),
            DriveKind::Removable => tr!("USB 磁碟機", "USB Drive", "USBドライブ"),
            DriveKind::Optical => tr!("DVD 光碟機", "DVD Drive", "DVDドライブ"),
            DriveKind::Network => tr!("網路磁碟機", "Network Drive", "ネットワーク ドライブ"),
            DriveKind::NetworkPlace => tr!("網路位置", "Network Location", "ネットワークの場所"),
            DriveKind::RamDisk => tr!("RAM 磁碟", "RAM Disk", "RAMディスク"),
            DriveKind::Device => tr!("行動裝置", "Portable Device", "ポータブルデバイス"),
        }
    }

    /// 列在「網路位置」那組
    pub(super) fn is_network(&self) -> bool {
        matches!(self.kind, DriveKind::Network | DriveKind::NetworkPlace)
    }

    fn detail(&self) -> String {
        match self.space {
            // 剩餘空間要連過去才知道：寫位置
            None if self.kind == DriveKind::NetworkPlace => self.root.clone(),
            Some((free, total)) => drivepage::space_text(free, total),
            None => self.kind_label().into(),
        }
    }

    /// 螢幕閱讀器念的文字
    fn describe(&self) -> String {
        format!("{}{}{}", self.title, tr!("，", ", ", "、"), self.detail())
    }
}

struct Page {
    side: Side,
    cards: Vec<HWND>,
    /// 網路磁碟機和網路位置從第幾張開始（排在最後面，見 `App::drive_list`）
    network: usize,
    selected: Option<usize>,
    scroll: i32,
}

struct Card {
    index: usize,
    drive: Drive,
    selected: bool,
    hot: bool,
    tracking: bool,
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, PAGE_CLASS, CS_HREDRAW | CS_VREDRAW, page_proc, IDC_ARROW);
    register_class(hinst, CARD_CLASS, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS, card_proc, IDC_ARROW);
}

pub fn create(parent: HWND, side: Side) -> HWND {
    let class = wide(PAGE_CLASS);
    let name = wide(paths::drives_page_title());
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_CLIPCHILDREN,
            0,
            0,
            10,
            10,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        let page = Box::new(Page { side, cards: Vec::new(), network: 0, selected: None, scroll: 0 });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(page) as isize);
        hwnd
    }
}

unsafe fn page<'a>(hwnd: HWND) -> Option<&'a mut Page> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Page).as_mut()
}

unsafe fn card<'a>(hwnd: HWND) -> Option<&'a mut Card> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Card).as_mut()
}

/// 換上磁碟清單與選取的磁碟（清單沒變時只更新內容、重排、重畫）
pub(super) fn set(view: HWND, drives: &[Drive], selected: Option<&str>) {
    unsafe {
        let Some(p) = page(view) else { return };
        let same = p.cards.len() == drives.len() && p.cards.iter().zip(drives).all(|(c, d)| card(*c).is_some_and(|c| c.drive.root == d.root));
        let mut old = Vec::new();
        if !same {
            old = std::mem::take(&mut p.cards);
            for (i, d) in drives.iter().enumerate() {
                p.cards.push(create_card(view, i, d.clone()));
            }
            p.scroll = 0;
        }
        p.network = drives.iter().take_while(|d| !d.is_network()).count();
        for (c, d) in p.cards.clone().into_iter().zip(drives) {
            if let Some(card) = card(c).filter(|card| card.drive != *d) {
                card.drive = d.clone();
                set_window_text(c, &d.describe());
                invalidate(c);
            }
        }
        let selected = selected.and_then(|s| drives.iter().position(|d| paths::same_path(&d.root, s)));
        mark_selected(view, selected);
        layout(view);
        // 新卡片做好、標好之後才拿掉舊的：焦點在舊卡片上時，Windows 交回容器，容器再交給選取的卡片
        for c in old {
            DestroyWindow(c);
        }
    }
}

unsafe fn create_card(view: HWND, index: usize, drive: Drive) -> HWND {
    let class = wide(CARD_CLASS);
    let name = wide(&drive.describe());
    let hwnd = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 10, 10, view, 0, GetModuleHandleW(std::ptr::null()), std::ptr::null());
    let data = Box::new(Card { index, drive, selected: false, hot: false, tracking: false });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(data) as isize);
    access::set_role(hwnd, access::ROLE_PUSHBUTTON);
    hwnd
}

/// 選取的卡片（沒有時 Tab 停在第一張）
unsafe fn mark_selected(view: HWND, selected: Option<usize>) {
    let Some(p) = page(view) else { return };
    p.selected = selected;
    let stop = selected.unwrap_or(0);
    for (i, c) in p.cards.clone().into_iter().enumerate() {
        if let Some(d) = card(c) {
            let on = selected == Some(i);
            if d.selected != on {
                d.selected = on;
                invalidate(c);
            }
        }
        let style = GetWindowLongPtrW(c, GWL_STYLE);
        let want = if i == stop { style | WS_TABSTOP as isize } else { style & !(WS_TABSTOP as isize) };
        if want != style {
            SetWindowLongPtrW(c, GWL_STYLE, want);
        }
    }
}

/// 重畫所有卡片（主題、深淺色或圖示樣式換了）
pub fn repaint(view: HWND) {
    unsafe {
        let Some(p) = page(view) else { return };
        for &c in &p.cards {
            invalidate(c);
        }
        invalidate(view);
    }
}

/// 第 `index` 張卡片的磁碟
pub fn root_at(view: HWND, index: usize) -> Option<String> {
    unsafe { page(view).and_then(|p| p.cards.get(index).copied()).and_then(|c| card(c)).map(|c| c.drive.root.clone()) }
}

/// `hwnd` 是這一欄的某張卡片時，那個磁碟
pub fn root_of(view: HWND, hwnd: HWND) -> Option<String> {
    unsafe {
        let p = page(view)?;
        p.cards.contains(&hwnd).then(|| card(hwnd).map(|c| c.drive.root.clone())).flatten()
    }
}

/// 焦點在這個頁面裡
pub fn contains(view: HWND, hwnd: HWND) -> bool {
    hwnd != 0 && (hwnd == view || unsafe { IsChild(view, hwnd) } != 0)
}

/// 把焦點放在選取的卡片（沒有選取時第一張）
pub fn focus(view: HWND) {
    unsafe {
        let Some(p) = page(view) else { return };
        let target = p.selected.and_then(|i| p.cards.get(i)).or_else(|| p.cards.first()).copied();
        if let Some(c) = target {
            SetFocus(c);
        }
    }
}

fn card_height() -> i32 {
    let t = app::theme();
    t.fonts.body_height * 2 + t.s(48)
}

/// 有網路位置又有其他磁碟時分成兩組，像檔案總管
fn grid(width: i32, p: &Page) -> Grid {
    let t = app::theme();
    Grid::new(width - 2 * t.s(8), p.cards.len(), t.s(250), t.s(360), card_height(), t.s(8)).grouped(p.network, t.fonts.body_height + t.s(14))
}

unsafe fn layout(view: HWND) {
    let Some(p) = page(view) else { return };
    let pad = app::theme().s(8);
    let rc = client_rect(view);
    let g = grid(rc.width(), p);
    p.scroll = p.scroll.min(g.height() + 2 * pad - rc.height()).max(0);
    let (scroll, cards) = (p.scroll, p.cards.clone());
    for (i, c) in cards.into_iter().enumerate() {
        let (x, y, w, h) = g.card(i);
        SetWindowPos(c, 0, pad + x, pad + y - scroll, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    invalidate(view);
}

/// 卡片放不下時的捲動範圍（主視窗在卡片邊緣畫細線，見 scrollbar.rs）
pub(super) fn scroll_range(view: HWND) -> Option<Range> {
    unsafe {
        let p = page(view)?;
        let rc = client_rect(view);
        let content = grid(rc.width(), p).height() + 2 * app::theme().s(8);
        let r = Range { min: 0, max: content - 1, page: rc.height(), pos: p.scroll };
        (rc.height() > 0 && r.scrollable()).then_some(r)
    }
}

/// 拖曳細線、翻頁
pub(super) fn scroll_to(view: HWND, pos: i32) {
    unsafe {
        if let Some(p) = page(view) {
            p.scroll = pos.max(0);
            layout(view);
            UpdateWindow(view);
        }
    }
}

/// 捲動後讓主視窗更新細線
unsafe fn scrolled(view: HWND) {
    let (Some(p), Some(a)) = (page(view), app::app_opt()) else { return };
    a.bar_observe(scrollbar::list_bar(p.side, false));
}

/// 捲動到看得到第 `index` 張卡片
unsafe fn reveal(view: HWND, index: usize) {
    let Some(p) = page(view) else { return };
    let pad = app::theme().s(8);
    let rc = client_rect(view);
    let g = grid(rc.width(), p);
    let (_, y, _, h) = g.card(index);
    let top = g.reveal_top(index).min(p.scroll);
    let scroll = if y + h + 2 * pad > p.scroll + rc.height() { y + h + 2 * pad - rc.height() } else { top };
    if scroll != p.scroll {
        p.scroll = scroll;
        layout(view);
        scrolled(view);
    }
}

unsafe fn post(card_hwnd: HWND, action: Action, lparam: LPARAM) {
    let view = GetParent(card_hwnd);
    let (Some(p), Some(c)) = (page(view), card(card_hwnd)) else { return };
    let wparam = p.side.index() | ((action as usize) << 4) | (c.index << 8);
    PostMessageW(app::main_hwnd(), WM_APP_DRIVES, wparam, lparam);
}

unsafe extern "system" fn page_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_page(hwnd);
            // 畫出來時記下位置，第一次捲動才看得出位置變了
            scrolled(hwnd);
            return 0;
        }
        WM_SIZE => {
            layout(hwnd);
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            if let Some(p) = page(hwnd) {
                p.scroll -= delta * card_height() / 240;
                layout(hwnd);
                scrolled(hwnd);
            }
            return 0;
        }
        WM_CONTEXTMENU => {
            if let Some(p) = page(hwnd) {
                // 用鍵盤開的沒有座標：開在頁面左上角
                let at = if lparam == -1 {
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut r);
                    ((r.left & 0xFFFF) | (r.top << 16)) as LPARAM
                } else {
                    lparam
                };
                PostMessageW(app::main_hwnd(), WM_APP_DRIVES, p.side.index() | ((Action::PageMenu as usize) << 4), at);
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            if let Some(a) = app::app_opt() {
                a.bar_pointer_from(hwnd, lparam);
            }
        }
        WM_MOUSELEAVE => {
            if let Some(a) = app::app_opt() {
                a.bar_pointer(None);
            }
        }
        WM_SETFOCUS => {
            focus(hwnd);
            return 0;
        }
        WM_NCDESTROY => {
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut Page;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// 底色和清單一樣；分組時加上兩列標題（樣式同清單的分組標題）
unsafe fn paint_page(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rc = client_rect(hwnd);
    let t = app::theme();
    let p = &t.pal;
    if let Some((page, headers)) = page(hwnd).and_then(|page| Some((&*page, grid(rc.width(), page).headers()?))) {
        let buf = Buffered::new(hdc, rc);
        theme::fill(buf.hdc, &rc, p.surface);
        let titles = [tr!("裝置和磁碟機", "Devices and drives", "デバイスとドライブ"), tr!("網路位置", "Network locations", "ネットワークの場所")];
        let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        for (title, (y, count)) in titles.into_iter().zip(headers) {
            let top = t.s(8) + y - page.scroll;
            let at = |left: i32| RECT { left, top, right: rc.right - t.s(12), bottom: top + t.fonts.body_height + t.s(8) };
            let mut x = t.s(12);
            theme::draw_text(buf.hdc, title, &at(x), t.fonts.body_bold, p.ink, flags);
            x += theme::text_width(buf.hdc, title, t.fonts.body_bold) + t.s(6);
            let count = format!("({count})");
            theme::draw_text(buf.hdc, &count, &at(x), t.fonts.body, p.muted, flags);
            x += theme::text_width(buf.hdc, &count, t.fonts.body) + t.s(10);
            let line = at(x);
            if line.right > x {
                let mid = (line.top + line.bottom) / 2;
                theme::fill(buf.hdc, &RECT { top: mid, bottom: mid + 1, ..line }, theme::blend(p.ink, p.surface, 0.14));
            }
        }
    } else {
        theme::fill(hdc, &rc, p.surface);
    }
    EndPaint(hwnd, &ps);
}

unsafe fn paint_card(hwnd: HWND, d: &Card) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let t = app::theme();
        let p = &t.pal;
        theme::fill(dc, &rect, p.surface);
        let focused = GetFocus() == hwnd;
        let fill = if d.selected {
            theme::blend(p.accent, p.surface, 0.10)
        } else if d.hot {
            theme::blend(p.ink, p.surface, 0.06)
        } else {
            theme::blend(p.ink, p.surface, 0.025)
        };
        let border = if focused || d.selected { p.accent } else { theme::blend(p.ink, p.surface, 0.08) };
        theme::round_rect(dc, &rect, t.s(14), Some(fill), Some(border));
        // 左邊：磁碟圖示（和側欄的磁碟同一套）
        let slot = t.s(40);
        let icon = RECT::new(t.s(14), (rect.height() - slot) / 2, slot, slot);
        // 自訂的圖片或系統的磁碟圖示，不加底色方塊；沒有時畫簡約的
        let drawn = placeicons::look(d.drive.place, &d.drive.root, false).is_some_and(|l| placeicons::draw(dc, &icon, &l, t.s(36)));
        if !drawn {
            let (glyph, base) = d.drive.place.style(p.accent);
            let color = if p.dark { theme::blend(rgb(255, 255, 255), base, 0.2) } else { base };
            theme::round_rect(dc, &icon, t.s(9), Some(theme::blend(color, fill, if p.dark { 0.26 } else { 0.18 })), None);
            theme::draw_text(dc, &glyph.to_string(), &icon, t.fonts.icon, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        // 右邊：名稱、用量條、剩餘空間
        let (left, right) = (icon.right + t.s(12), rect.right - t.s(14));
        if right <= left {
            return;
        }
        let line = t.fonts.body_height;
        let (bar_h, gap) = (t.s(6), t.s(7));
        let total_h = match d.drive.space {
            Some(_) => line * 2 + bar_h + gap * 2,
            None => line * 2 + gap,
        };
        let mut y = (rect.height() - total_h) / 2;
        let name = RECT { left, top: y, right, bottom: y + line };
        theme::draw_text(dc, &d.drive.title, &name, t.fonts.body_bold, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += line + gap;
        let mut detail_color = p.muted;
        if let Some((free, total)) = d.drive.space {
            let low = feather_core::format::low_space(free, total);
            let warn = theme::danger(p.dark);
            let bar = RECT { left, top: y, right, bottom: y + bar_h };
            theme::round_rect(dc, &bar, bar_h, Some(theme::blend(p.muted, fill, if p.dark { 0.28 } else { 0.22 })), None);
            let filled = ((bar.width() as f64 * drivepage::used_fraction(free, total)).round() as i32).clamp(0, bar.width());
            if filled > 0 {
                let used = RECT { right: bar.left + filled.max(bar_h), ..bar };
                theme::round_rect(dc, &used, bar_h, Some(if low { warn } else { p.accent }), None);
            }
            if low {
                detail_color = warn;
            }
            y += bar_h + gap;
        }
        let detail = RECT { left, top: y, right, bottom: y + line };
        theme::draw_text(dc, &d.drive.detail(), &detail, t.fonts.body_small, detail_color, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = card(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_card(hwnd, d);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !d.tracking {
                track_mouse_leave(hwnd);
                d.tracking = true;
                d.hot = true;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            d.tracking = false;
            d.hot = false;
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            SetFocus(hwnd);
            if msg == WM_LBUTTONDOWN {
                return 0;
            }
        }
        WM_LBUTTONDBLCLK => {
            post(hwnd, Action::Open, 0);
            return 0;
        }
        WM_MBUTTONUP => {
            post(hwnd, Action::NewTab, 0);
            return 0;
        }
        WM_CONTEXTMENU => {
            // 鍵盤（Shift+F10、選單鍵）開的：出現在卡片中間
            let pt = if lparam == -1 {
                let r = client_rect(hwnd);
                let mut p = POINT { x: r.width() / 2, y: r.height() / 2 };
                ClientToScreen(hwnd, &mut p);
                (p.x as u16 as usize | ((p.y as u16 as usize) << 16)) as LPARAM
            } else {
                lparam
            };
            SetFocus(hwnd);
            post(hwnd, Action::Menu, pt);
            return 0;
        }
        WM_SETFOCUS => {
            let view = GetParent(hwnd);
            let index = d.index;
            mark_selected(view, Some(index));
            reveal(view, index);
            post(hwnd, Action::Select, 0);
            invalidate(hwnd);
            return 0;
        }
        WM_KILLFOCUS => {
            invalidate(hwnd);
            return 0;
        }
        WM_KEYDOWN => {
            let to = match wparam as u32 {
                VK_LEFT => Some(Move::Left),
                VK_RIGHT => Some(Move::Right),
                VK_UP => Some(Move::Up),
                VK_DOWN => Some(Move::Down),
                VK_HOME => Some(Move::Home),
                VK_END => Some(Move::End),
                VK_RETURN => {
                    post(hwnd, Action::Open, 0);
                    return 0;
                }
                feather_core::keymap::vk::BACK => {
                    post(hwnd, Action::Back, 0);
                    return 0;
                }
                _ => None,
            };
            if let Some(to) = to {
                let view = GetParent(hwnd);
                if let Some(p) = page(view) {
                    let next = grid(client_rect(view).width(), p).step(d.index, to);
                    if let Some(&c) = p.cards.get(next) {
                        SetFocus(c);
                    }
                }
                return 0;
            }
        }
        // 打磁碟代號跳到那個磁碟；網路位置沒有代號，看名稱的第一個字
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam as u32).filter(char::is_ascii_alphabetic) {
                let view = GetParent(hwnd);
                if let Some(p) = page(view) {
                    let hit = p.cards.iter().copied().find(|h| card(*h).is_some_and(|k| (if k.drive.kind == DriveKind::NetworkPlace { &k.drive.title } else { &k.drive.root }).chars().next().is_some_and(|l| l.eq_ignore_ascii_case(&c))));
                    if let Some(h) = hit {
                        SetFocus(h);
                    }
                }
            }
            return 0;
        }
        WM_NCDESTROY => {
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut Card;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
