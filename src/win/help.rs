//! 說明頁：獨立的視窗，不擋住主視窗（可以一邊看一邊操作），左邊是分類，右邊是可以捲動的內容。
//! 原本塞在一個對話方塊裡，快速鍵加上說明文字放不下，搜尋語法還要另外開一個。
//!
//! - 快速鍵：從快速鍵表（`feather_core::keymap::Keymap::help_sections`）產生，依分頁、檢視、移動與搜尋、檔案分段；
//!   快速預覽的按鍵依目前的設定（懸停預覽或按鍵預覽、快速鍵）；另有滑鼠的操作
//! - 搜尋：範圍、篩選條件、搜尋語法（`searchquery::syntax_rows`，和 README 的表相同）、相關性排序、限制
//! - 快速預覽、檔案與資料夾、檢視與版面
//! - 新功能：最近幾版加的功能（feather_core::whatsnew::RELEASES；更新後跳出的「已更新到 …」視窗按「看所有新功能」、
//!   或狀態列的「看看新功能」開在這一頁）
//! - 關於
//!
//! 只開一個：已經開著時換成新的內容（設定可能改了）並切到要看的分類。文字跟著「文字大小」放大（同設定視窗，
//! 放不進螢幕時縮小，最小 100%）；顏色跟著主題。按鍵：↑↓／PgUp／PgDn／Home／End 捲動，Ctrl+Tab／Ctrl+PgDn
//! 下一個分類，Ctrl+C 複製這一頁的文字，Esc 關閉。

use super::app;
use super::clipboard;
use super::controls::{self, Kind, Surface};
use super::icons;
use super::modal;
use super::scrollbar::{Thin, TIMER_THIN};
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::keymap::Keymap;
use feather_core::scrollbar::Range;
use feather_core::settings::Settings;
use std::sync::atomic::{AtomicIsize, Ordering};

pub const CLASS: &str = "FeatherFiles.Help";

/// 邏輯尺寸（跟著文字大小放大）
const BASE_W: i32 = 900;
const BASE_H: i32 = 660;
const NAV_W: i32 = 210;
const MARGIN: i32 = 36;
const NAV_FIRST: u16 = 100;

/// 內容的一段
pub enum Block {
    /// 小標題
    Section(String),
    Text(String),
    /// 兩欄表：左欄以小膠囊顯示（快速鍵、搜尋語法），右欄是說明
    Keys(Vec<(String, String)>),
    Bullets(Vec<String>),
    /// 淡色的小字
    Note(String),
}

pub struct Page {
    pub title: String,
    pub glyph: char,
    pub blocks: Vec<Block>,
}

/// 開啟時先看的分類
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    Shortcuts = 0,
    Search = 1,
    /// 新功能（在「關於」前面）
    WhatsNew = 5,
}

/// 開著的說明頁（只開一個）
static HELP: AtomicIsize = AtomicIsize::new(0);

struct Fonts {
    title: HFONT,
    section: HFONT,
    body: HFONT,
    small: HFONT,
    chip: HFONT,
    nav: HFONT,
    nav_bold: HFONT,
}

impl Fonts {
    fn new(percent: u32, dpi: u32) -> Fonts {
        Fonts {
            title: theme::ui_font_weight(15, percent, theme::FW_BOLD, dpi),
            section: theme::ui_font(11, percent, true, dpi),
            body: theme::ui_font(10, percent, false, dpi),
            small: theme::ui_font(9, percent, false, dpi),
            chip: theme::ui_font(9, percent, true, dpi),
            nav: theme::ui_font(9, percent, false, dpi),
            nav_bold: theme::ui_font(9, percent, true, dpi),
        }
    }

    fn destroy(&self) {
        for f in [self.title, self.section, self.body, self.small, self.chip, self.nav, self.nav_bold] {
            if f != 0 {
                unsafe {
                    DeleteObject(f);
                }
            }
        }
    }
}

/// 排好位置的內容（y 從內容的最上面算，畫的時候減去捲動的位置）
enum Item {
    Title(String, RECT),
    Section(String, RECT),
    Text(String, RECT),
    Note(String, RECT),
    Bullet(String, RECT),
    /// 按鍵（放不下一行時分成幾行）
    Key { key: Vec<String>, chip: RECT, desc: String, text: RECT },
}

struct State {
    pages: Vec<Page>,
    page: usize,
    nav: Vec<HWND>,
    fonts: Fonts,
    percent: u32,
    items: Vec<Item>,
    /// 內容的總高度與目前捲到的位置
    height: i32,
    scroll: i32,
    /// 右緣的細線捲軸（和主視窗同一套）
    thin: Thin,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, CS_HREDRAW | CS_VREDRAW, help_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 開啟說明頁（已經開著就換上新的內容、切到 `topic`，並帶到前面）
pub fn open(owner: HWND, pages: Vec<Page>, topic: Topic) {
    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let existing = HELP.load(Ordering::Relaxed);
    unsafe {
        if existing != 0 && IsWindow(existing) != 0 {
            match state(existing) {
                // 文字大小改了：關掉重開，字型與版面才會對
                Some(st) if st.percent == percent && st.pages.len() == pages.len() => {
                    st.pages = pages;
                    select(existing, st, topic as usize);
                    if IsIconic(existing) != 0 {
                        ShowWindow(existing, SW_RESTORE);
                    }
                    SetForegroundWindow(existing);
                    return;
                }
                _ => {
                    DestroyWindow(existing);
                }
            }
        }
    }
    let k = |v: i32| scale(v * percent as i32 / 100, t.dpi);
    let (cw, ch) = (k(BASE_W), k(BASE_H));
    let class = wide(CLASS);
    let title = wide(tr!("Stillfeather 說明", "Stillfeather Help", "Stillfeatherヘルプ"));
    let (x, y) = modal::center_on(owner, cw, ch, &work);
    unsafe {
        // 有擁有者（主視窗）：留在主視窗前面、不另佔工作列，主視窗關閉時一起關閉；不是強制回應，主視窗照常可以操作
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            (WS_OVERLAPPEDWINDOW & !WS_MINIMIZEBOX) | WS_CLIPCHILDREN,
            x,
            y,
            cw,
            ch,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd == 0 {
            return;
        }
        theme::style_caption(hwnd, &t.pal, t.pal.surface);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, icons::app_icon(scale(32, t.dpi)) as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icons::app_icon(scale(16, t.dpi)) as LPARAM);
        let fonts = Fonts::new(percent, t.dpi);
        let mut st = Box::new(State { pages, page: 0, nav: Vec::new(), fonts, percent, items: Vec::new(), height: 0, scroll: 0, thin: Thin::new() });
        create_nav(hwnd, &mut st);
        let raw = Box::into_raw(st);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        HELP.store(hwnd, Ordering::Relaxed);
        select(hwnd, &mut *raw, topic as usize);
        ShowWindow(hwnd, SW_SHOW);
        // 焦點留在說明頁本身（分類按鈕按了也不搶焦點），按鍵才會到這裡
        SetFocus(hwnd);
    }
}

unsafe fn create_nav(hwnd: HWND, st: &mut State) {
    for h in st.nav.drain(..) {
        DestroyWindow(h);
    }
    let nav_h = st.k(40);
    for (i, page) in st.pages.iter().enumerate() {
        let h = controls::create(hwnd, NAV_FIRST + i as u16, Kind::Nav(page.glyph), &page.title, Surface::Sidebar, false);
        controls::set_fonts(h, st.fonts.nav, st.fonts.nav_bold);
        move_window(h, RECT::new(st.k(12), st.k(16) + i as i32 * (nav_h + st.k(4)), st.k(NAV_W) - st.k(24), nav_h));
        st.nav.push(h);
    }
}

/// 切到第 `page` 個分類：回到最上面、重排內容
unsafe fn select(hwnd: HWND, st: &mut State, page: usize) {
    st.page = page.min(st.pages.len().saturating_sub(1));
    // 內容換了，分類的名稱也可能換了（語言、設定）
    for (i, h) in st.nav.iter().enumerate() {
        controls::set_checked(*h, i == st.page);
        if let Some(p) = st.pages.get(i) {
            set_window_text(*h, &p.title);
        }
    }
    st.scroll = 0;
    relayout(hwnd, st);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

/// 依視窗寬度排好這一頁的內容（換分類、縮放視窗時）
unsafe fn relayout(hwnd: HWND, st: &mut State) {
    let r = client_rect(hwnd);
    let x0 = st.k(NAV_W + MARGIN);
    let width = (r.right - st.k(MARGIN) - x0).max(st.k(240));
    let hdc = GetDC(hwnd);
    let mut items = Vec::new();
    let wrap = DT_WORDBREAK;
    let f = &st.fonts;
    let mut y = st.k(24);
    let Some(page) = st.pages.get(st.page) else {
        ReleaseDC(hwnd, hdc);
        return;
    };
    let h = theme::line_height(f.title);
    items.push(Item::Title(page.title.clone(), RECT::new(x0, y, width, h)));
    y += h + st.k(10);
    for block in &page.blocks {
        match block {
            Block::Section(text) => {
                y += st.k(18);
                let h = theme::text_height(hdc, text, f.section, width, wrap).max(theme::line_height(f.section));
                items.push(Item::Section(text.clone(), RECT::new(x0, y, width, h)));
                y += h + st.k(8);
            }
            Block::Text(text) => {
                let h = theme::text_height(hdc, text, f.body, width, wrap);
                items.push(Item::Text(text.clone(), RECT::new(x0, y, width, h)));
                y += h + st.k(10);
            }
            Block::Note(text) => {
                let h = theme::text_height(hdc, text, f.small, width, wrap);
                items.push(Item::Note(text.clone(), RECT::new(x0, y, width, h)));
                y += h + st.k(10);
            }
            Block::Bullets(list) => {
                let indent = st.k(18);
                for text in list {
                    let h = theme::text_height(hdc, text, f.body, width - indent, wrap);
                    items.push(Item::Bullet(text.clone(), RECT::new(x0 + indent, y, width - indent, h)));
                    y += h + st.k(6);
                }
                y += st.k(4);
            }
            Block::Keys(rows) => {
                // 左欄的寬度：最寬的按鍵，但不超過內容的 45%（放不下的從分隔的地方換行）
                let widest = width * tr!(45, 45, 56) / 100;
                let measure = |t: &str| theme::text_width(hdc, t, f.chip);
                let keys: Vec<Vec<String>> = rows.iter().map(|(k, _)| key_lines(k, widest - st.k(22), measure)).collect();
                let key_w = (keys.iter().flatten().map(|l| measure(l)).max().unwrap_or(0) + st.k(22)).min(widest);
                let desc_x = x0 + key_w + st.k(16);
                let desc_w = (x0 + width - desc_x).max(st.k(80));
                let one_line = st.k(26).max(theme::line_height(f.chip) + st.k(8));
                for (key, (_, desc)) in keys.into_iter().zip(rows) {
                    let chip_h = one_line + (key.len() as i32 - 1) * theme::line_height(f.chip);
                    let dh = theme::text_height(hdc, desc, f.body, desc_w, wrap).max(theme::line_height(f.body));
                    let row_h = (chip_h + st.k(8)).max(dh + st.k(12));
                    // 一行的說明和膠囊垂直置中；好幾行時膠囊對齊第一行
                    let chip_top = if dh <= theme::line_height(f.body) { y + (row_h - chip_h) / 2 } else { y + st.k(4) };
                    let text_top = if dh <= theme::line_height(f.body) { y + (row_h - dh) / 2 } else { y + st.k(4) + (one_line - theme::line_height(f.body)) / 2 };
                    items.push(Item::Key { key, chip: RECT::new(x0, chip_top, key_w, chip_h), desc: desc.clone(), text: RECT::new(desc_x, text_top, desc_w, dh) });
                    y += row_h;
                }
                y += st.k(10);
            }
        }
    }
    ReleaseDC(hwnd, hdc);
    st.items = items;
    st.height = y + st.k(30);
    let t = app::theme();
    st.thin.place(r.right - t.s(2), t.s(8), r.bottom - t.s(8));
    clamp_scroll(hwnd, st, st.scroll);
    let range = scroll_range(hwnd, st);
    st.thin.reset(hwnd, range);
}

/// 捲動範圍（給細線捲軸）
unsafe fn scroll_range(hwnd: HWND, st: &State) -> Range {
    let view = client_rect(hwnd).height().max(1);
    Range { min: 0, max: st.height.max(1) - 1, page: view, pos: st.scroll }
}

/// 把位置限制在範圍內，位置變了就重畫內容
unsafe fn clamp_scroll(hwnd: HWND, st: &mut State, pos: i32) {
    let view = client_rect(hwnd).height().max(1);
    let pos = pos.clamp(0, (st.height - view).max(0));
    if pos != st.scroll {
        st.scroll = pos;
        let r = client_rect(hwnd);
        let content = RECT { left: st.k(NAV_W), ..r };
        InvalidateRect(hwnd, &content, 0);
    }
}

/// 使用者捲到 `pos`
unsafe fn set_scroll(hwnd: HWND, st: &mut State, pos: i32) {
    clamp_scroll(hwnd, st, pos);
    let range = scroll_range(hwnd, st);
    st.thin.scrolled(hwnd, range);
}

/// 按鍵太長時從分隔的地方（「、」）換行，每行不超過 `width`
fn key_lines(key: &str, width: i32, measure: impl Fn(&str) -> i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in key.split_inclusive(feather_core::keymap::separator()) {
        match lines.last_mut() {
            Some(line) if measure(format!("{line}{part}").trim_end()) <= width => line.push_str(part),
            _ => lines.push(part.to_string()),
        }
    }
    lines
}

/// 這一頁的純文字（Ctrl+C）
fn page_text(page: &Page) -> String {
    let mut out = vec![page.title.clone()];
    for block in &page.blocks {
        match block {
            Block::Section(t) => out.push(format!("\r\n{t}")),
            Block::Text(t) | Block::Note(t) => out.push(t.clone()),
            Block::Bullets(list) => out.extend(list.iter().map(|t| format!("• {t}"))),
            Block::Keys(rows) => out.extend(rows.iter().map(|(k, d)| format!("{k}\t{d}"))),
        }
    }
    out.join("\r\n").replace('\n', "\r\n").replace("\r\r\n", "\r\n")
}

unsafe extern "system" fn help_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, st);
            return 0;
        }
        WM_SIZE => {
            relayout(hwnd, st);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            return 0;
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            mmi.ptMinTrackSize = POINT { x: st.k(NAV_W + 420), y: st.k(360) };
            return 0;
        }
        WM_COMMAND => {
            let id = loword(wparam);
            if (NAV_FIRST..NAV_FIRST + st.pages.len() as u16).contains(&id) {
                select(hwnd, st, (id - NAV_FIRST) as usize);
                SetFocus(hwnd);
            }
            return 0;
        }
        WM_VSCROLL => {
            let view = client_rect(hwnd).height();
            let line = st.k(40);
            let pos = match loword(wparam) as usize {
                SB_LINEUP => st.scroll - line,
                SB_LINEDOWN => st.scroll + line,
                SB_PAGEUP => st.scroll - (view - line).max(line),
                SB_PAGEDOWN => st.scroll + (view - line).max(line),
                SB_TOP => 0,
                SB_BOTTOM => st.height,
                _ => st.scroll,
            };
            set_scroll(hwnd, st, pos);
            return 0;
        }
        // 右緣的細線捲軸：靠近變粗、可以拖、按在上下空白翻頁
        WM_MOUSEMOVE => {
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            if let Some(to) = st.thin.drag(y) {
                set_scroll(hwnd, st, to);
            } else {
                st.thin.hover(hwnd, Some((x, y)));
                track_mouse_leave(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            st.thin.hover(hwnd, None);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(hwnd);
            match st.thin.press(hwnd, get_x_lparam(lparam), get_y_lparam(lparam)) {
                Some(Some(to)) => set_scroll(hwnd, st, to),
                Some(None) => {
                    SetCapture(hwnd);
                }
                None => {}
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if st.thin.dragging() {
                ReleaseCapture();
                st.thin.release(hwnd);
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            st.thin.release(hwnd);
            return 0;
        }
        WM_TIMER if wparam == TIMER_THIN => {
            st.thin.timer(hwnd);
            return 0;
        }
        WM_SETTINGCHANGE => st.thin.settings_changed(hwnd),
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            // 一格三行（同系統預設）
            set_scroll(hwnd, st, st.scroll - delta * st.k(20) * 3 / 120);
            return 0;
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            let ctrl = key_down(VK_CONTROL);
            let shift = key_down(VK_SHIFT);
            let view = client_rect(hwnd).height();
            let line = st.k(40);
            let n = st.pages.len().max(1);
            match vk {
                VK_ESCAPE => {
                    DestroyWindow(hwnd);
                }
                VK_TAB if ctrl => select(hwnd, st, (st.page + if shift { n - 1 } else { 1 }) % n),
                VK_NEXT if ctrl => select(hwnd, st, (st.page + 1) % n),
                VK_PRIOR if ctrl => select(hwnd, st, (st.page + n - 1) % n),
                VK_UP => set_scroll(hwnd, st, st.scroll - line),
                VK_DOWN => set_scroll(hwnd, st, st.scroll + line),
                VK_PRIOR => set_scroll(hwnd, st, st.scroll - (view - line).max(line)),
                VK_NEXT | VK_SPACE => set_scroll(hwnd, st, st.scroll + (view - line).max(line)),
                VK_HOME => set_scroll(hwnd, st, 0),
                VK_END => set_scroll(hwnd, st, st.height),
                _ if ctrl && vk == b'C' as u32 => {
                    if let Some(page) = st.pages.get(st.page) {
                        let _ = clipboard::set_text(hwnd, &page_text(page));
                    }
                }
                _ => {}
            }
            return 0;
        }
        // 字元訊息不處理（一般視窗不會發出提示音）
        WM_CHAR => return 0,
        WM_SETCURSOR => {
            if swallow_modal_click(hwnd, lparam) {
                return 1;
            }
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = HELP.compare_exchange(hwnd, 0, Ordering::Relaxed, Ordering::Relaxed);
            let st = Box::from_raw(st as *mut State);
            st.fonts.destroy();
        }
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
        let t = app::theme();
        let p = &t.pal;
        let f = &st.fonts;
        theme::fill(dc, &rect, p.surface);
        // 左邊的分類：側欄的底色（同設定視窗）
        let nav = RECT { right: st.k(NAV_W), ..rect };
        theme::fill(dc, &nav, p.sidebar);
        let body = theme::blend(p.ink, p.surface, 0.82);
        let dy = -st.scroll;
        let shift = |r: &RECT| RECT { top: r.top + dy, bottom: r.bottom + dy, ..*r };
        let visible = |r: &RECT| r.bottom + dy >= 0 && r.top + dy <= rect.bottom;
        let wrap = DT_LEFT | DT_WORDBREAK;
        for item in &st.items {
            match item {
                Item::Title(text, r) if visible(r) => theme::draw_text(dc, text, &shift(r), f.title, p.ink, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS),
                Item::Section(text, r) if visible(r) => theme::draw_text(dc, text, &shift(r), f.section, p.ink, wrap),
                Item::Text(text, r) if visible(r) => theme::draw_text(dc, text, &shift(r), f.body, body, wrap),
                Item::Note(text, r) if visible(r) => theme::draw_text(dc, text, &shift(r), f.small, p.muted, wrap),
                Item::Bullet(text, r) if visible(r) => {
                    let r = shift(r);
                    let d = st.k(5);
                    let line = theme::line_height(f.body);
                    let dot = RECT::new(r.left - st.k(14), r.top + (line - d) / 2, d, d);
                    theme::circle(dc, &dot, Some(p.accent), None);
                    theme::draw_text(dc, text, &r, f.body, body, wrap);
                }
                Item::Key { key, chip, desc, text } if visible(chip) || visible(text) => {
                    let chip = shift(chip);
                    theme::round_rect(dc, &chip, st.k(8), Some(p.chip), Some(p.line));
                    let lh = theme::line_height(f.chip);
                    let top = chip.top + (chip.height() - lh * key.len() as i32) / 2;
                    for (i, line) in key.iter().enumerate() {
                        let top = top + lh * i as i32;
                        let inner = RECT { left: chip.left + st.k(8), right: chip.right - st.k(8), top, bottom: top + lh };
                        theme::draw_text(dc, line, &inner, f.chip, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    }
                    theme::draw_text(dc, desc, &shift(text), f.body, p.ink, wrap);
                }
                _ => {}
            }
        }
        st.thin.paint(hwnd, dc, p.muted, p.surface);
    }
    EndPaint(hwnd, &ps);
}

// ---------------------------------------------------------------- 內容

/// 說明頁的內容（依目前的設定與快速鍵表）
/// 「新功能」：最近幾版加的功能，一版一段，最新的在上面（內容在 feather_core::whatsnew::RELEASES，更新後跳出的視窗也用它）
fn whats_new_page() -> Page {
    let s = |v: &str| v.to_string();
    let current = env!("STILLFEATHER_VERSION");
    let heading = |v: &str| if v == current { trf!("{v}（這一版）", "{v} (this version)", "{v}（このバージョン）") } else { v.to_string() };
    let mut blocks = vec![Block::Text(s(tr!(
        "Stillfeather 最近幾版加了這些功能。完整的更新紀錄在 GitHub 的 CHANGELOG。",
        "Here's what's new in recent versions of Stillfeather. The full list is in the CHANGELOG on GitHub.",
        "Stillfeatherの最近のバージョンの新機能を紹介します。完全な一覧はGitHubのCHANGELOGにあります。"
    )))];
    for release in feather_core::whatsnew::up_to(current) {
        blocks.push(Block::Section(heading(release.version)));
        blocks.push(Block::Bullets(release.items.iter().map(|(zh, en, ja)| s(tr!(zh, en, ja))).collect()));
    }
    Page { title: s(tr!("新功能", "What's new", "新機能")), glyph: glyph::STAR, blocks }
}

pub fn pages(settings: &Settings, keymap: &Keymap) -> Vec<Page> {
    let s = |v: &str| v.to_string();
    let rows = |list: &[(&str, &str)]| list.iter().map(|(k, d)| (k.to_string(), d.to_string())).collect::<Vec<_>>();
    let mut pages = Vec::new();

    // ---- 快速鍵
    let mut blocks = vec![Block::Text(s(tr!(
        "在清單或側欄直接打字，可以跳到名稱開頭相符的項目。下面的快速鍵依目前的設定列出；在「設定 › 快速鍵」點一下命令、再直接按鍵盤就能改。",
        "Type in the list or the sidebar to jump to an item whose name starts with what you type. The shortcuts below reflect your current settings; to change one, click it in Settings › Shortcuts and press the new keys.",
        "リストやサイドバーで入力すると、入力した文字で名前が始まる項目へ移動します。以下のショートカットは現在の設定です。変更するには「設定 › ショートカットキー」で項目をクリックし、新しいキーを押してください。"
    )))];
    for (section, list) in keymap.help_sections() {
        blocks.push(Block::Section(s(section.title())));
        blocks.push(Block::Keys(list));
    }
    blocks.push(Block::Section(s(tr!("快速預覽", "Quick preview", "クイックプレビュー"))));
    // 預覽的按鍵照目前的快速鍵寫
    let preview_key = keymap.combos(feather_core::keymap::Cmd::Preview).into_iter().next();
    let menu_row = (s(tr!("右鍵 › 快速預覽", "Right-click › Quick preview", "右クリック › クイックプレビュー")), match preview_key {
        Some(c) => trf!("預覽選取的項目並維持開著，{}或 Esc 關閉", "Preview the selected item and keep it open; {} or Esc closes it", "選択した項目をプレビューして開いたままにします。{} またはEscキーで閉じます", c.inline_label().trim_start()),
        None => s(tr!("預覽選取的項目並維持開著，Esc 關閉", "Preview the selected item and keep it open; Esc closes it", "選択した項目をプレビューして開いたままにします。Escキーで閉じます")),
    });
    let hover_row = (s(tr!("滑鼠停在項目上", "Hover over an item", "項目にマウスを合わせる")), s(tr!("在旁邊預覽圖片、文字、程式碼、PDF 與影片，移開就關閉", "Preview images, text, code, PDFs and videos next to it; move away to close", "画像、テキスト、コード、PDF、動画を横にプレビューします。離れると閉じます")));
    let preview_rows: Vec<(String, String)> = match preview_key {
        _ if !settings.preview => vec![menu_row],
        None if settings.space_preview => vec![menu_row],
        None => vec![hover_row, menu_row],
        Some(c) if settings.space_preview => vec![
            (trf!("滑鼠停在項目上＋按住{}", "Hover over an item + hold {}", "項目にマウスを合わせる + {}を押したままにする", c.inline_label().trim_end()), s(tr!("預覽滑鼠下的項目，放開就關閉；輕點一下讓預覽留著", "Preview the item under the mouse; release to close, or tap to keep it open", "マウスの下にある項目をプレビューします。離すと閉じ、軽く押すと開いたままになります"))),
            menu_row,
        ],
        Some(c) => {
            let k = c.inline_label();
            vec![
                hover_row,
                (trf!("按住{}", "Hold {}", "{}を押したままにする", k.trim_end()), s(tr!("放大預覽（懸停或選取的項目），放開就關閉；按住時方向鍵換下一個", "Enlarge the preview (the hovered or selected item); release to close. Arrow keys move to the next item while holding", "プレビュー（マウスを合わせた項目または選択した項目）を拡大します。離すと閉じます。押している間、方向キーで次の項目に移動できます"))),
                (trf!("輕點{}", "Tap {}", "{} をタップ", k.trim_end()), trf!("放大預覽並留著，再按一次{}或 Esc 關閉", "Enlarge the preview and keep it open; press {} again or Esc to close", "プレビューを拡大して開いたままにします。{}をもう一度押すか、Escキーで閉じます", k)),
                menu_row,
            ]
        }
    };
    blocks.push(Block::Keys(preview_rows));
    blocks.push(Block::Section(s(tr!("滑鼠", "Mouse", "マウス"))));
    let mut mouse = rows(&[
        (tr!("滑鼠側鍵", "Mouse side buttons", "マウスのサイドボタン"), tr!("上一頁／下一頁", "Back/forward", "戻る／進む")),
        (tr!("上一頁／下一頁按鈕按右鍵", "Right-click Back or Forward", "「戻る」または「進む」を右クリック"), tr!("列出去過的資料夾，點了直接跳過去", "List the folders you've been to and jump straight to one", "訪れたフォルダーを一覧表示し、直接移動します")),
        (tr!("分頁上按右鍵", "Right-click a tab", "タブを右クリック"), tr!("鎖定分頁（不會不小心關掉，下次開啟時還在）、複製路徑、調整順序", "Lock the tab (it can't be closed by accident and is still there next time), copy its path, or move it", "タブのロック（誤って閉じることがなく、次に開いたときも残ります）、パスのコピー、順序の変更")),
        (tr!("預覽、欄位標題、清單與側欄的空白處按右鍵", "Right-click the preview, column headings, or empty space in the list or sidebar", "プレビュー、列の見出し、一覧やサイドバーの空白部分を右クリック"), tr!("最下面的「…設定」直接打開那個地方的設定", "The settings item at the bottom opens the settings for that part", "いちばん下の「…の設定」で、その場所の設定を直接開きます")),
        (tr!("分頁上按中鍵", "Middle-click a tab", "タブを中クリック"), tr!("關閉分頁", "Close the tab", "タブを閉じる")),
        (tr!("資料夾上按中鍵", "Middle-click a folder", "フォルダーを中クリック"), tr!("在新分頁開啟並切過去（按住 Shift 時在背景開，不切過去）；清單、側欄與路徑列都可以", "Open it in a new tab and switch to it (hold Shift to open it in the background); works in the list, the sidebar and the path bar", "新しいタブで開いて切り替えます（Shiftキーを押しながらだと、切り替えずにバックグラウンドで開きます）。一覧、サイドバー、パスバーのいずれでも使えます")),
        (tr!("拖曳側欄的標籤標題", "Drag a sidebar section heading", "サイドバーのセクション見出しをドラッグ"), tr!("調整「常用位置」「磁碟」與自訂標籤的順序", "Reorder Favorites, Drives and your own sections", "お気に入り、ドライブ、自分のセクションの順序を変更")),
        (tr!("拖曳分頁", "Drag a tab", "タブをドラッグ"), tr!("調整順序；雙欄時也可以拖到另一欄；拖到另一個 Stillfeather 視窗的分頁列就移過去（例如把獨立視窗的分頁拖回主視窗）；拖出視窗外放開就開新視窗。拖曳時游標旁的卡片說明放開會怎樣", "Reorder tabs; in dual-pane mode you can drag to the other pane; drop it on another Stillfeather window's tabs to move it there (for example, back from a separate window into the main window); drop it outside the window to open a new window. A card next to the pointer says what happens when you let go", "タブの順序を変更します。2 ペインモードではもう一方のペインへドラッグできます。別のStillfeatherウィンドウのタブにドロップするとそこへ移動し（例: 別ウィンドウからメインウィンドウへ戻す）、ウィンドウの外にドロップすると新しいウィンドウが開きます。ポインターの横のカードに、離したときに何が起こるかが表示されます")),
        (tr!("拖曳空白處", "Drag in empty space", "空白部分をドラッグ"), tr!("框選多個項目（Ctrl 反轉、Shift 加入原本的選取）", "Select several items with a box (Ctrl inverts, Shift adds)", "ドラッグで複数の項目を選択します（Ctrlキーで反転、Shiftキーで追加）")),
    ]);
    if settings.double_click_up {
        mouse.push((s(tr!("在清單的空白處點兩下", "Double-click empty space in the list", "一覧の空白部分をダブルクリック")), s(tr!("上一層（設定 › 快速鍵 › 移動與搜尋，「上一層」旁邊可以關掉）", "Up one level (turn it off next to “Up one level” in Settings › Shortcuts › Getting around)", "1 つ上の階層へ（設定 › ショートカットキー › 移動と検索 の「1 つ上の階層へ」の横でオフにできます）"))));
    }
    blocks.push(Block::Keys(mouse));
    pages.push(Page { title: s(tr!("快速鍵", "Shortcuts", "ショートカットキー")), glyph: glyph::KEYBOARD, blocks });

    // ---- 搜尋
    let syntax = feather_core::searchquery::syntax_rows().into_iter().map(|(k, d)| (k.to_string(), d.to_string())).collect();
    pages.push(Page {
        title: s(tr!("搜尋", "Search", "検索")),
        glyph: glyph::SEARCH,
        blocks: vec![
            Block::Text(s(tr!(
                "按 Ctrl+F 或右上角的放大鏡輸入檔名：打字時清單馬上只留下名稱符合的項目，按 Enter 才搜尋。搜尋框右邊的範圍按鈕（寫著目前的範圍，例如「含子資料夾 ▾」）決定搜尋哪裡：只搜這個資料夾、含子資料夾（預設），或整台電腦的本機與卸除式磁碟；已經有結果時換範圍會重新搜尋。只比對檔名，不讀取檔案內容；結果邊找邊出現，按 Esc 取消。看完結果要回到原本的資料夾：按搜尋框右邊的 ×、在搜尋框按 Esc，或清空搜尋框後按 Enter。搜尋結果多一欄「所在位置」，搜尋目前的資料夾時寫成從這個資料夾開始的相對位置，滑鼠停在格子上看完整路徑。",
                "Press Ctrl+F or the magnifier at the top right and type a file name: the list narrows to matching names as you type, and Enter starts a search. The scope button in the search box (it shows the current scope, such as “Subfolders ▾”) sets where to look: this folder only, including subfolders (the default), or every local and removable drive on the PC; changing it re-runs a search that's already showing. Only file names are matched, not contents. Results appear as they're found; press Esc to cancel. To go back to the folder afterwards, click the × in the search box, press Esc in the search box, or clear the box and press Enter. Search results get a Location column; when searching the current folder it shows the path from that folder, and hovering shows the full path.",
                "Ctrl+Fを押すか、右上の虫眼鏡をクリックしてファイル名を入力します。入力に合わせて一覧が一致する名前だけに絞り込まれ、Enterキーで検索が始まります。検索ボックスの範囲ボタン（「サブフォルダー ▾」のように現在の範囲が表示されます）で検索場所を設定できます。このフォルダーのみ、サブフォルダーを含める（既定）、またはPC上のすべてのローカルドライブとリムーバブルドライブです。検索結果が表示されている状態で変更すると、検索が再実行されます。対象はファイル名のみで、内容は検索されません。結果は見つかり次第表示されます。Escキーでキャンセルできます。検索後にフォルダーに戻るには、検索ボックスの × をクリックするか、検索ボックスでEscキーを押すか、ボックスを空にしてEnterキーを押してください。検索結果には「場所」列が追加されます。現在のフォルダーを検索している場合はそのフォルダーからのパスが表示され、カーソルを合わせるとフルパスが表示されます。"
            ))),
            Block::Section(s(tr!("最近搜尋", "Recent searches", "最近の検索"))),
            Block::Text(s(tr!(
                "在搜尋框按 ↓ 列出最近 10 次搜尋，連篩選條件（類型、日期、大小）與範圍（整台電腦、含不含子資料夾）一起記；選一個就照樣再搜一次。最下面的「清除最近搜尋」可以清掉紀錄。搜尋框空著時的淡色提示會寫出這次搜尋的範圍，例如「在「下載」及子資料夾中搜尋…」。",
                "Press ↓ in the search box to list your last 10 searches, remembered with their filters (type, date, size) and scope (whole PC, with or without subfolders); pick one to run it again. “Clear recent searches” at the bottom clears the list. While the box is empty, its hint shows where the search will look, such as “Search “Downloads” and its subfolders…”.",
                "検索ボックスで ↓ を押すと、直近 10 件の検索が表示されます。フィルター（種類、日付、サイズ）と範囲（PC全体、サブフォルダーを含むかどうか）も一緒に記録され、選択すると再実行できます。下部にある「最近の検索をクリア」で一覧を消去できます。ボックスが空の間は、「「ダウンロード」とそのサブフォルダーを検索…」のように、検索場所を示すヒントが表示されます。"
            ))),
            Block::Section(s(tr!("篩選條件", "Filters", "フィルター"))),
            Block::Text(s(tr!(
                "篩選籤列可以只看資料夾、圖片、文件、影音或壓縮檔；後面的「日期」可選今天、昨天、本週、本月、今年或自訂範圍，「大小」可選小於 1 MB、1～100 MB、100 MB～1 GB、大於 1 GB 或自訂。選了的條件顯示在按鈕上，按 × 清除，底部狀態列的「清除篩選」一次清掉；篩選後沒有項目時，清單中間也有「清除篩選」按鈕。條件一改，現有的結果馬上跟著篩選，不必重新搜尋；有大小條件時不顯示資料夾。清單裡有標過狀態的項目時，「大小」後面多一個「狀態」。",
                "The filter row shows only folders, images, documents, media or archives. After it, “Date” offers today, yesterday, this week, this month, this year or a custom range, and “Size” offers under 1 MB, 1–100 MB, 100 MB–1 GB, over 1 GB or custom. A chosen condition shows on its button; click × to clear it, or “Clear filters” in the status bar to clear them all; when nothing matches, the empty list has a “Clear filters” button too. Changing a condition filters the current results right away, without searching again. Folders are hidden while a size condition is set. When something in the list has a status, a “Status” filter appears after “Size”.",
                "フィルター行では、フォルダー、画像、ドキュメント、メディア、アーカイブのみを表示できます。その後の「日付」では今日、昨日、今週、今月、今年、カスタム範囲を選択でき、「サイズ」では 1 MB未満、1～100 MB、100 MB～1 GB、1 GB超、カスタムを選択できます。選択した条件はボタンに表示されます。× をクリックするとその条件が解除され、ステータスバーの「フィルターをクリア」ですべて解除できます。一致する項目がない場合、空の一覧にも「フィルターをクリア」ボタンが表示されます。条件を変更すると、再検索しなくても現在の結果にすぐ反映されます。サイズ条件が設定されている間はフォルダーは表示されません。一覧に状態を設定した項目があるときは、「サイズ」の後に「状態」が追加されます。"
            ))),
            Block::Text(s(tr!(
                "搜尋框空著也可以搜尋，只要選了篩選條件：例如在「下載」選「文件」「本週」後按 Enter，就列出這週的文件。只寫條件、不寫檔名也可以（例如 ext:pdf dm:thisweek）。",
                "You can search with an empty box as long as a filter is set: for example, in Downloads pick “Documents” and “This week”, then press Enter to list this week's documents. Conditions alone work too, with no name (for example ext:pdf dm:thisweek).",
                "フィルターが設定されていれば、検索ボックスが空でも検索できます。たとえば「ダウンロード」で「ドキュメント」と「今週」を選んでEnterを押すと、今週のドキュメントが一覧表示されます。名前なしで条件だけでも検索できます（例：ext:pdf dm:thisweek）。"
            ))),
            Block::Section(s(tr!("搜尋語法", "Search syntax", "検索構文"))),
            Block::Text(s(tr!("在搜尋框輸入這些條件，可以和篩選籤一起用。冒號也可以用全形的「：」。", "Type these in the search box; they combine with the filters. A full-width colon works too.", "これらを検索ボックスに入力してください。フィルターと組み合わせられます。全角のコロンも使えます。"))),
            Block::Keys(syntax),
            Block::Section(s(tr!("排序", "Sorting", "並べ替え"))),
            Block::Text(s(tr!(
                "搜尋結果預設依相關性排序：檔名（不算副檔名）完全相同的最前面，再來是開頭相同、在詞的開頭出現、中間有出現；同一級時路徑淺的、比較新的在前。結果邊找邊照順序插進去，選取和捲動位置不會跳。按欄位標題改依那一欄排序，「排序 › 相關性」換回來。",
                "Results are sorted by relevance: an exact name (ignoring the extension) first, then names that start with the word, have it at the start of a word, or contain it; within each group, shallower and newer items come first. New results slot into place as they arrive without moving your selection or scroll position. Click a column heading to sort by it; “Sort › Relevance” switches back.",
                "結果は関連度順に並びます。名前（拡張子を除く）が完全に一致するものが最初で、次にその語で始まる名前、単語の先頭にその語がある名前、その語を含む名前の順です。各グループ内では、階層が浅いもの、新しいものが先に表示されます。新しい結果は到着した順に適切な位置へ挿入され、選択やスクロール位置は動きません。列見出しをクリックするとその列で並べ替えられ、「並べ替え › 関連度」で元に戻せます。"
            ))),
            Block::Section(s(tr!("限制", "Limits", "上限"))),
            Block::Bullets(vec![
                s(tr!("最多顯示 50,000 個結果。超過時會標示「未完整搜尋」，這時改篩選條件會帶著條件重新搜尋。", "Up to 50,000 results are shown. Beyond that the search is marked incomplete, and changing a filter searches again with the filter applied.", "結果は最大 50,000 件まで表示されます。それを超えると検索は不完全として表示され、フィルターを変更するとそのフィルターを適用して再検索します。")),
                s(tr!("不沿目錄連結（junction、符號連結）往下搜尋。", "Directory links (junctions, symbolic links) aren't followed.", "ディレクトリリンク（ジャンクション、シンボリックリンク）はたどりません。")),
                s(tr!("搜尋整台電腦時略過資源回收筒、System Volume Information 與 Windows\\WinSxS。", "Searching the whole PC skips the Recycle Bin, System Volume Information and Windows\\WinSxS.", "PC全体の検索では、ごみ箱、System Volume Information、Windows\\WinSxSをスキップします。")),
                s(tr!("尚未提供索引搜尋：每次都直接掃描資料夾。", "There's no index yet: every search scans the folders directly.", "インデックスはまだありません。検索のたびにフォルダーを直接スキャンします。")),
            ]),
        ],
    });

    // ---- 快速預覽（按鍵照目前的快速鍵寫）
    let k = preview_key.map(|c| c.inline_label()).unwrap_or_default();
    let mode = if !settings.preview {
        s(tr!("快速預覽目前關閉（設定 › 預覽視窗）。右鍵選單的「快速預覽」照樣可以用。", "Quick preview is off (Settings › Preview). “Quick preview” in the right-click menu still works.", "クイックプレビューはオフです（設定 › プレビュー）。右クリックメニューの「クイックプレビュー」は引き続き使えます。"))
    } else if settings.space_preview {
        match preview_key {
            Some(_) => trf!("目前是按鍵預覽：滑鼠停在項目上、按住{k}就預覽，放開就關閉。", "Preview with a key is on: hover over an item and hold {k} to preview it; release to close.", "キーでプレビューが有効です。項目にカーソルを合わせて {k} を押し続けるとプレビューし、離すと閉じます。"),
            None => s(tr!("目前是按鍵預覽，但快速預覽沒有快速鍵：到 設定 › 快速鍵 設一個。", "Preview with a key is on, but quick preview has no key: set one in Settings › Shortcuts.", "キーでプレビューが有効になっていますが、クイックプレビューにキーが割り当てられていません。設定 › ショートカットキー で設定してください。")),
        }
    } else {
        match preview_key {
            Some(_) => trf!("目前是懸停預覽：滑鼠停在項目上約半秒，旁邊就出現預覽，移開就關閉；按住{k}放大到視窗中央，按住時方向鍵換下一個。", "Hover preview is on: rest the mouse on an item for about half a second to see a preview beside it; move away to close. Hold {k} to enlarge it to the middle of the window, and use the arrow keys to move to the next item while holding.", "ホバープレビューがオンです。マウスを項目の上に約0.5秒置くと、横にプレビューが表示されます。離すと閉じます。{k}を押したままにするとウィンドウの中央に拡大され、押している間は方向キーで次の項目に移動できます。"),
            None => s(tr!("目前是懸停預覽：滑鼠停在項目上約半秒，旁邊就出現預覽，移開就關閉。", "Hover preview is on: rest the mouse on an item for about half a second to see a preview beside it; move away to close.", "ホバープレビューがオンです。マウスを項目の上に約0.5秒置くと、横にプレビューが表示されます。離すと閉じます。")),
        }
    };
    let mut about = vec![Block::Text(mode)];
    about.push(Block::Text(match preview_key {
        Some(c) => trf!(
            "在設定 › 預覽視窗可以換成「按鍵預覽」（只有按住{k}才預覽），或取消「啟用快速預覽」。右鍵選單的「快速預覽」在畫面中間開啟並維持開著，按{}或 Esc 關閉。預覽的按鍵可以在 設定 › 快速鍵 改。",
            "In Settings › Preview you can switch to “Preview with a key” (preview only while holding {k}) or turn quick preview off. “Quick preview” in the right-click menu opens in the middle of the window and stays open until you press {} or Esc. Change the preview key in Settings › Shortcuts.",
            "設定 › プレビューでは、「キーでプレビュー」（{k}を押している間だけプレビュー）に切り替えたり、クイックプレビューをオフにしたりできます。右クリックメニューの「クイックプレビュー」はウィンドウの中央に開き、{}またはEscキーを押すまで開いたままになります。プレビューキーは設定 › ショートカットキーで変更できます。",
            c.inline_label()
        ),
        None => s(tr!(
            "在設定 › 預覽視窗可以換成「按鍵預覽」，或取消「啟用快速預覽」。右鍵選單的「快速預覽」在畫面中間開啟並維持開著，按 Esc 關閉。預覽的按鍵可以在 設定 › 快速鍵 設定。",
            "In Settings › Preview you can switch to “Preview with a key” or turn quick preview off. “Quick preview” in the right-click menu opens in the middle of the window and stays open until you press Esc. Set the preview key in Settings › Shortcuts.",
            "設定 › プレビューでは、「キーでプレビュー」に切り替えたり、クイックプレビューをオフにしたりできます。右クリックメニューの「クイックプレビュー」はウィンドウの中央に開き、Escキーを押すまで開いたままになります。プレビューキーは設定 › ショートカットキーで設定できます。"
        )),
    }));
    // 使用者把上一層設成雙擊空白鍵時：和預覽同一個鍵，說明兩者怎麼分
    if keymap.lookup_double(feather_core::keymap::vk::SPACE, false, true) == Some(feather_core::keymap::Cmd::Up) {
        about.push(Block::Note(s(tr!(
            "快速連按兩下空白鍵是「上一層」：第一下照常開預覽，第二下關掉預覽、回上一層。改名、搜尋框與打字跳到項目時不會觸發；不想要的話在 設定 › 快速鍵 把「上一層」改掉。",
            "Pressing Space twice quickly goes up a level: the first press previews as usual, the second closes the preview and goes up. It doesn't happen while renaming, in the search box or while typing to jump to an item; to turn it off, change “Up one level” in Settings › Shortcuts.",
            "Spaceキーを素早く 2 回押すと、1 つ上の階層へ移動します。1 回目は通常どおりプレビューし、2 回目でプレビューを閉じて上へ移動します。名前の変更中、検索ボックス内、または入力して項目へジャンプしている間は動作しません。無効にするには、設定 › ショートカットキー で「1 つ上の階層へ」を変更してください。"
        ))));
    }
    // ---- 預覽窗格（按鍵照目前的快速鍵寫）
    let pane_text = match keymap.combos(feather_core::keymap::Cmd::PreviewPane).into_iter().next() {
        Some(c) => {
            // 後面接的是全形逗號，不留中英之間的空格
            let k = c.inline_label();
            let k = k.trim_end();
            trf!(
                "按右上角的「預覽窗格」按鈕或{k}，清單右邊就固定顯示選取項目的內容和資訊，雙欄時跟著作用中那一欄。拖左邊的分隔線調整寬度；要顯示哪些資訊在 設定 › 預覽視窗 勾選。",
                "Press the “Preview pane” button at the top right, or {k}, to keep the selected item's contents and details to the right of the list; in dual-pane mode it follows the active pane. Drag its left edge to resize it, and pick the details to show in Settings › Preview.",
                "右上の「プレビューウィンドウ」ボタン、または {k} を押すと、選択した項目の内容と詳細が一覧の右側に表示され続けます。2 ペインモードでは、アクティブなペインに追従します。左端をドラッグしてサイズを変更でき、表示する詳細は 設定 › プレビュー で選択できます。"
            )
        }
        None => s(tr!(
            "按右上角的「預覽窗格」按鈕，清單右邊就固定顯示選取項目的內容和資訊，雙欄時跟著作用中那一欄。拖左邊的分隔線調整寬度；要顯示哪些資訊在 設定 › 預覽視窗 勾選。",
            "Press the “Preview pane” button at the top right to keep the selected item's contents and details to the right of the list; in dual-pane mode it follows the active pane. Drag its left edge to resize it, and pick the details to show in Settings › Preview.",
            "右上の「プレビューウィンドウ」ボタンを押すと、選択した項目の内容と詳細が一覧の右側に表示され続けます。2 ペインモードでは、アクティブなペインに追従します。左端をドラッグしてサイズを変更でき、表示する詳細は 設定 › プレビュー で選択できます。"
        )),
    };
    pages.push(Page {
        title: s(tr!("快速預覽", "Quick preview", "クイックプレビュー")),
        glyph: glyph::PREVIEW,
        blocks: about.into_iter().chain([
            Block::Section(s(tr!("預覽窗格", "Preview pane", "プレビューウィンドウ"))),
            Block::Text(pane_text),
            Block::Keys(rows(&[
                (tr!("Ctrl＋滾輪", "Ctrl + wheel", "Ctrl + ホイール"), tr!("放大、縮小內容（Ctrl＋Alt＋滾輪也可以）", "Zoom in and out (Ctrl + Alt + wheel works too)", "内容を拡大・縮小します（Ctrl + Alt + ホイールでも操作できます）")),
                (tr!("拖曳", "Drag", "ドラッグ"), tr!("移動放大後的圖片", "Move around a zoomed image", "拡大した画像を移動します")),
                (tr!("Shift＋滾輪", "Shift + wheel", "Shift + ホイール"), tr!("左右捲動放大的文字和表格", "Scroll zoomed text and tables sideways", "拡大したテキストや表を左右にスクロールします")),
                (tr!("點兩下", "Double-click", "ダブルクリック"), tr!("回到原本大小", "Back to the original size", "元のサイズに戻します")),
            ])),
            Block::Note(s(tr!(
                "電腦上裝有 Windows 預覽元件時（例如 Office、內建的 PDF 元件），窗格裡的 PDF、Word、Excel、PowerPoint 等照原本版面顯示，沒有時改用簡易預覽。從網路下載的檔案和檔案總管一樣只做簡易預覽：在檔案的「內容」勾「解除封鎖」，或到 設定 › 預覽視窗 開啟「網路下載的檔案也用完整預覽」。",
                "When Windows has a preview component for the file (from Office, or the built-in PDF one, for example), the pane shows PDF, Word, Excel, PowerPoint and similar files with their real layout; otherwise it shows the simple preview. As in File Explorer, files downloaded from the internet get the simple preview: tick Unblock in the file's Properties, or turn on “Full preview for downloaded files” in Settings › Preview.",
                "Windowsのプレビュー コンポーネント（Officeや組み込みのPDFなど）がある場合、プレビューウィンドウではPDF、Word、Excel、PowerPointなどが元のレイアウトで表示されます。ない場合は簡易プレビューになります。インターネットからダウンロードしたファイルは、エクスプローラーと同じく簡易プレビューになります。ファイルの「プロパティ」で「許可する」にチェックを入れるか、設定 › プレビュー で「ダウンロードしたファイルも完全なプレビューで表示」をオンにしてください。"
            ))),
            Block::Section(s(tr!("可以預覽的檔案", "What can be previewed", "プレビューできるもの"))),
            Block::Keys(rows(&[
                (tr!("圖片", "Images", "画像"), tr!("常見格式都可以；WebP、HEIC 等只要系統裝有解碼器也可以", "Common formats; WebP, HEIC and others when Windows has the codec", "一般的な形式に対応しています。WebP、HEICなどは、Windowsにコーデックがある場合に対応します")),
                (tr!("影片", "Video", "ビデオ"), tr!("縮圖、解析度與長度", "Thumbnail, resolution and length", "サムネイル、解像度、長さ")),
                ("PDF", tr!("快速預覽顯示第一頁與總頁數；預覽窗格可以整份翻閱", "Quick preview shows the first page and page count; the preview pane pages through the whole file", "クイックプレビューには最初のページと総ページ数が表示されます。プレビューウィンドウではすべてのページを閲覧できます")),
                (tr!("文字與程式碼", "Text and code", "テキストとコード"), tr!("自動判斷 UTF-8、UTF-16 或 Big5，附行號，二十多種語言有語法上色", "Detects UTF-8, UTF-16 or Big5, with line numbers and syntax highlighting for 20+ languages", "UTF-8、UTF-16、Big5を自動判定し、行番号と20以上の言語のシンタックスハイライトに対応しています")),
                (tr!("Office 文件", "Office files", "Officeファイル"), tr!("Word、Excel、PowerPoint、OpenDocument：不需要安裝 Office，直接讀出段落、標題、清單、投影片與表格", "Word, Excel, PowerPoint, OpenDocument: no Office needed; paragraphs, headings, lists, slides and tables are read directly", "Word、Excel、PowerPoint、OpenDocument：Officeは不要です。段落、見出し、リスト、スライド、表を直接読み取ります")),
                ("CSV／TSV", tr!("以表格顯示", "Shown as a table", "表として表示します")),
            ])),
            Block::Note(s(tr!(
                "簡易預覽只讀取文字與表格，不會執行巨集或任何內嵌內容。雲端尚未下載的檔案不會因為預覽而被下載。",
                "The simple preview only reads text and tables; macros and embedded content are never run. Cloud files that aren't downloaded yet won't be downloaded just to preview them.",
                "簡易プレビューではテキストと表だけを読み取り、マクロや埋め込みコンテンツは実行されません。まだダウンロードされていないクラウドファイルが、プレビューだけのためにダウンロードされることはありません。"
            ))),
        ]).collect(),
    });

    // ---- 檔案與資料夾
    pages.push(Page {
        title: s(tr!("檔案與資料夾", "Files and folders", "ファイルとフォルダー")),
        glyph: glyph::FOLDER,
        blocks: vec![
            Block::Section(s(tr!("拖放", "Drag and drop", "ドラッグアンドドロップ"))),
            Block::Text(s(tr!(
                "檔案與資料夾可以直接拖到資料夾、另一欄、側欄的資料夾或磁碟。規則和檔案總管一樣：同一個磁碟移動、不同磁碟複製；按住 Ctrl 複製、Shift 移動、Alt 建立捷徑，用右鍵拖曳，放開時出現選單：複製、移動、建立捷徑，以及 7-Zip、WinRAR 等壓縮程式的解壓縮選項（拖到原本資料夾的空白處也可以）。拖到分頁上停一下就切換到那個分頁。拖到資料夾的捷徑上，就放進它指向的資料夾。把資料夾拖到側欄的「常用位置」或自訂標籤的標題，就會釘選在那個標籤裡。",
                "Drag files and folders onto a folder, the other pane, or a folder or drive in the sidebar. The rules match File Explorer: the same drive moves, another drive copies; hold Ctrl to copy, Shift to move or Alt to create a shortcut, or drag with the right button for a menu to copy, move or create shortcuts, plus the extract commands of 7-Zip, WinRAR and other archivers (it works in the same folder's empty space too). Pause over a tab to switch to it. Dropping onto a shortcut to a folder puts the files in that folder. Drag a folder onto the sidebar's “Favorites” heading, or one of your own section headings, to pin it there.",
                "ファイルとフォルダーを、フォルダー、もう一方のペイン、またはサイドバーのフォルダーやドライブにドラッグできます。ルールはエクスプローラーと同じです。同じドライブ内では移動、別のドライブへはコピーされます。Ctrlキーを押しながらドラッグするとコピー、Shiftキーでは移動、Altキーではショートカットの作成になります。右ボタンでドラッグすると、コピー、移動、ショートカットの作成に加え、7-ZipやWinRARなどのアーカイバーの解凍コマンドを含むメニューが表示されます（同じフォルダーの空きスペースでも機能します）。タブの上にしばらく置くと、そのタブに切り替わります。フォルダーへのショートカットにドロップすると、ファイルはそのフォルダーに入ります。フォルダーをサイドバーの「お気に入り」の見出し、または独自のセクション見出しにドラッグすると、そこにピン留めされます。"
            ))),
            Block::Section(s(tr!("側欄的標籤", "Sidebar sections", "サイドバーのセクション"))),
            Block::Bullets(vec![
                s(tr!("在側欄的空白處或標籤的標題按右鍵，選「新增標籤…」，就多一個和「常用位置」「磁碟」同一層的標籤（例如「工作」「照片」）。", "Right-click empty space in the sidebar or a section heading and choose “New section…” to add a section alongside Favorites and Drives (for example Work or Photos).", "サイドバーの空き領域またはセクション見出しを右クリックして「新しいセクション…」を選ぶと、お気に入りやドライブと並ぶセクションを追加できます（例: 仕事、写真）。")),
                s(tr!("把資料夾拖到標籤的標題上就放進那個標籤；已經釘選的資料夾按右鍵「移到其他標籤…」可以換位置。", "Drag a folder onto a section heading to add it there; right-click a pinned folder and choose “Move to another section…” to move it.", "フォルダーをセクションの見出しにドラッグするとそこに追加されます。ピン留めしたフォルダーを右クリックして「別のセクションへ移動…」を選択すると移動できます。")),
                s(tr!("在側欄裡直接拖曳：釘選的資料夾拖到同一個標籤的其他位置就換順序，拖到別的標籤就移過去；沒釘選的資料夾（子資料夾、磁碟）拖到標籤裡就釘選在那裡。放開的位置有一條線標示；按 Esc 取消。在側欄裡只改釘選，不會搬動資料夾；拖出側欄就和在清單裡拖曳一樣，可以把資料夾複製或移動到清單、檔案總管、桌面或其他程式，拖回側欄又變回調整釘選。", "Drag within the sidebar: drag a pinned folder to another spot in its section to reorder it, or into another section to move it; drag any other folder (a subfolder or drive) into a section to pin it there. A line shows where it will go; press Esc to cancel. Within the sidebar only the pins change; no folder is moved. Drag outside the sidebar and it works like dragging from the file list: copy or move the folder into the list, File Explorer, the desktop or another program. Drag back into the sidebar to go back to arranging pins.", "サイドバー内でのドラッグ: ピン留めしたフォルダーを同じセクション内の別の位置にドラッグすると並べ替え、別のセクションにドラッグすると移動できます。その他のフォルダー（サブフォルダーやドライブ）をセクションにドラッグすると、そこにピン留めされます。配置先は線で表示されます。Escキーでキャンセルできます。サイドバー内ではピン留めだけが変更され、フォルダー自体は移動しません。サイドバーの外にドラッグすると、ファイル一覧からドラッグした場合と同じように、フォルダーを一覧、エクスプローラー、デスクトップ、別のプログラムへコピーまたは移動できます。サイドバー内に戻すと、ピン留めの整理に戻ります。")),
                s(tr!("把一個釘選的資料夾拖到另一個釘選的正中間（那一列出現框線和「＋組成標籤」），放開後取個名字，兩個就放進一個新標籤。", "Drag a pinned folder onto the middle of another pin (the row is outlined and shows “+ New section”), let go and name it: both move into a new section.", "ピン留めしたフォルダーを別のピン留め項目の中央にドラッグし（行が枠で囲まれ「+ 新しいセクション」と表示されます）、離して名前を付けると、両方が新しいセクションに移動します。")),
                s(tr!("使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive、iCloud 雲碟預設釘選在「常用位置」，和自己釘選的一樣可以排序、移走或取消釘選。", "User, Desktop, Documents, Downloads, Pictures, Music, Videos, OneDrive and iCloud Drive are pinned to Favorites by default; you can reorder, move or unpin them like your own pins.", "ユーザー、デスクトップ、ドキュメント、ダウンロード、ピクチャ、ミュージック、ビデオ、OneDrive、iCloud Driveは既定でお気に入りにピン留めされています。自分でピン留めしたものと同じように、並べ替え、移動、ピン留めの解除ができます。")),
                s(tr!("點標籤的標題收起或展開（下次開啟時照樣）；收起來時標題後面有「›」。", "Click a section heading to collapse or expand it (it stays that way next time); a collapsed section shows “›” after its name.", "セクションの見出しをクリックすると折りたたみ／展開できます（次回もその状態が保持されます）。折りたたまれたセクションでは名前の後に「›」が表示されます。")),
                s(tr!("按住標籤的標題上下拖曳可以調整順序（常用位置與磁碟也可以），也可以在標題按右鍵選「往上移」「往下移」。", "Drag a section heading up or down to reorder it (Favorites and Drives too), or right-click it and choose “Move up” or “Move down”.", "セクションの見出しを上下にドラッグすると並べ替えられます（お気に入りとドライブも同様です）。右クリックして「上へ移動」または「下へ移動」を選択することもできます。")),
                s(tr!("自訂標籤可以重新命名、刪除；刪除時裡面的資料夾移回「常用位置」，資料夾本身不會刪除。", "Your own sections can be renamed or deleted; deleting one moves its folders back to Favorites, and the folders themselves aren't deleted.", "自分で作成したセクションは名前の変更や削除ができます。削除すると、その中のフォルダーは「お気に入り」に戻ります。フォルダー自体は削除されません。")),
                s(tr!("「常用位置」最前面的「最近使用的檔案」列出 Windows 記下的、任何程式最近開過的檔案（由新到舊，最多 150 個；刪掉、搬走的不列出）。", "“Recent files” at the top of Favorites lists the files any program opened lately, as Windows records them (newest first, up to 150; deleted or moved files are left out).", "「お気に入り」の先頭にある「最近使用したファイル」には、Windowsが記録した、すべてのプログラムで最近開いたファイルが表示されます（新しい順、最大 150 件。削除または移動されたファイルは除きます）。")),
                s(tr!("磁碟下面的細條是用量，右邊寫剩多少空間，剩不到一成時變紅色。選取一個資料夾時，狀態列顯示它的大小；打開「檢視 › 顯示 › 資料夾大小」，詳細資料檢視的「大小」欄也會寫。", "The thin bar under each drive shows how full it is, with the free space beside it; it turns red below 10%. Select a folder to see its size in the status bar, or turn on View › Show › Folder sizes to list sizes in the Size column of Details view.", "各ドライブの下にある細いバーは使用量を示し、その横に空き容量が表示されます。10%未満になると赤くなります。フォルダーを選択するとステータスバーにそのサイズが表示されます。または、「表示」 › 「表示」 › 「フォルダーのサイズ」をオンにすると、詳細表示の「サイズ」列にサイズが一覧表示されます。")),
            ]),
            Block::Section(s(tr!("備註", "Notes", "メモ"))),
            Block::Text(s(tr!(
                "在檔案或資料夾上按右鍵「新增備註…」寫一段自己看的說明（路徑只能用英文的檔案，也可以用中文寫它是什麼）；已經有的按「編輯備註…」，清空就拿掉，選多個時寫同一則。備註顯示在「備註」欄、並排與內容檢視的名稱下面和狀態列。它只記在 Stillfeather 裡，不改檔名和檔案內容；在 Stillfeather 裡改名、搬移、複製、刪除再復原時跟著走，用其他程式改的就跟不上（同時標了狀態的項目例外）。",
                "Right-click a file or folder and choose “Add note…” to write a note for yourself (handy when a path has to be in English). “Edit note…” changes it, clearing it removes it, and with several items selected they all get the same note. Notes show in the Notes column, under names in Tiles and Content views and in the status bar. They're kept only in Stillfeather, without touching the file's name or contents, and follow the file when you rename, move, copy, or delete and undo it in Stillfeather; changes made by other programs aren't followed (unless the item also has a status).",
                "ファイルやフォルダーを右クリックして「メモを追加…」を選ぶと、自分用のメモを書けます（パスを英語にする必要がある場合に便利です）。「メモを編集…」で変更でき、内容を消すとメモも削除されます。複数の項目を選択している場合は、すべてに同じメモが付きます。メモはメモ列、並べて表示とコンテンツ表示の名前の下、ステータスバーに表示されます。メモはStillfeather内にのみ保存され、ファイルの名前や内容には影響しません。Stillfeatherで名前の変更、移動、コピー、削除して元に戻す操作を行うとメモも追従しますが、他のプログラムによる変更には追従しません（状態も設定されている項目は除きます）。"
            ))),
            Block::Section(s(tr!("狀態與到期日", "Status and due dates", "状態と期限日"))),
            Block::Text(s(tr!(
                "在檔案或資料夾上按右鍵「狀態」，標成進行中、等待中、未開始或完成；「到期日…」另外設一個日期（還沒標過的會一起標成進行中），「清除狀態」兩個都拿掉，可以一次選多個。清單裡有標過的項目時，詳細資料檢視才多出「狀態」「到期」兩欄（設定 › 清單欄位 可以關），到期寫日期、「今天」「明天」或紅字「逾期 3 天」（完成的不算逾期）。可以依狀態、到期日排序（沒有的排最後），或用清單上方的「狀態」只看未完成、逾期或某一種狀態；並排、內容檢視寫在名稱下面，狀態列和預覽窗格也看得到，圖示檢視不顯示。它只記在 Stillfeather 裡，不改檔名和檔案內容；在 Stillfeather 裡改名、搬移、刪除再復原時跟著走（複製出來的沒有）。本機 NTFS、ReFS 磁碟上，用其他程式改名或搬到同一顆磁碟的別處也找得回來；搬到別的磁碟、FAT／exFAT 或網路位置就跟不上。",
                "Right-click a file or folder and choose “Status” to mark it In progress, Waiting, Not started or Done. “Due date…” adds a date (anything not marked yet becomes In progress) and “Clear status” removes both; they work on several items at once. Lists with something marked get Status and Due columns in Details view (turn them off in Settings › List columns). Due shows the date, Today, Tomorrow or, in red, “3 days overdue” (Done items are never overdue). Sort by status or due date (items without come last), or use “Status” above the list to show what's not done, overdue or in one state. Tiles and Content views show it under names, as do the status bar and preview pane; icon views don't. It's kept only in Stillfeather, without touching the file's name or contents, and follows the file when you rename, move, or delete and undo it in Stillfeather (copies don't get it). On local NTFS and ReFS drives it also follows renames and moves made by other programs, as long as the file stays on the same drive; not to other drives, FAT/exFAT or network places.",
                "ファイルやフォルダーを右クリックして「状態」を選ぶと、進行中、待機中、未開始、完了のいずれかを設定できます。「期限日…」では日付を設定します（状態がない項目は進行中になります）。「状態をクリア」は状態と期限日の両方を削除します。複数の項目をまとめて操作できます。一覧に状態のある項目があるときだけ、詳細表示に「状態」列と「期限」列が追加されます（設定 › 一覧の列 でオフにできます）。期限には日付、「今日」、「明日」、または赤字の「3日超過」が表示されます（完了した項目は期限切れになりません）。状態や期限日で並べ替えることができ（設定のない項目は最後になります）、一覧の上の「状態」で未完了、期限切れ、特定の状態の項目だけを表示できます。並べて表示とコンテンツ表示では名前の下に表示され、ステータスバーとプレビューウィンドウでも確認できます。アイコン表示には表示されません。状態はStillfeather内にのみ保存され、ファイルの名前や内容には影響しません。Stillfeatherで名前の変更、移動、削除して元に戻す操作を行っても追従します（コピーには引き継がれません）。ローカルのNTFS・ReFSドライブでは、他のプログラムで名前を変更したり同じドライブ内の別の場所へ移動したりしても引き継がれます。別のドライブ、FAT/exFAT、ネットワーク上の場所に移動すると引き継がれません。"
            ))),
            Block::Section(s(tr!("專案頁", "Projects page", "プロジェクトのページ"))),
            Block::Text(s(tr!(
                "有項目標了狀態時，側欄「最近使用的檔案」下面會出現「專案」。點它列出各磁碟上標了狀態的檔案和資料夾，預設依到期順序：逾期、快到期、沒有到期日，完成的在最下面；可以照樣排序和篩選（只看資料夾就按上面的「資料夾」）。雙擊資料夾打開，搜尋框的 × 回到原本的資料夾。淡色的是現在找不到的（磁碟沒接上、被刪掉或搬到別的磁碟），接回來按 F5；不要了就右鍵「從專案移除」，只拿掉紀錄、不動檔案。這頁不能新增、貼上或拖放進來。",
                "Once something has a status, “Projects” appears under Recent files in the sidebar. It lists the marked files and folders from every drive, in due order: overdue, due soon, undated, with Done at the bottom. Sort and filter as usual (use “Folders” above the list to see folders only). Double-click a folder to open it; the × in the search box takes you back. Dimmed items can't be found right now (drive unplugged, deleted, or moved to another drive): reconnect and press F5, or right-click › Remove from Projects, which only forgets the record and leaves files alone. You can't create, paste or drop files on this page.",
                "状態を付けた項目があると、サイドバーの「最近使ったファイル」の下に「プロジェクト」が表示されます。すべてのドライブの状態付きのファイルとフォルダーが、期限順（期限切れ、期限が近いもの、期限なし、完了は一番下）で一覧になります。並べ替えや絞り込みもできます（フォルダーだけを見るには一覧の上の「フォルダー」）。フォルダーはダブルクリックで開き、検索ボックスの × で元のフォルダーに戻ります。薄く表示される項目は現在見つからないもの（ドライブが未接続、削除、別のドライブへ移動）です。接続し直してF5キーを押すか、右クリック › プロジェクトから削除 で記録だけを消します（ファイルは変わりません）。このページでは新規作成、貼り付け、ドロップはできません。"
            ))),
            Block::Section(s(tr!("批次重新命名", "Renaming several items", "複数の項目の名前を変更"))),
            Block::Bullets(vec![
                s(tr!("一次改一個時，打好名稱按 Tab 直接改下一個（Shift+Tab 改上一個）。", "When renaming one by one, press Tab to go on to the next item (Shift+Tab for the previous one).", "1 つずつ名前を変更するときは、Tabキーで次の項目へ進めます（前の項目へはShift+Tab）。")),
                s(tr!("選多個項目按 F2（或右鍵「批次重新命名…」）：可以尋找取代（區分大小寫、連副檔名一起改），也可以在名稱前面或後面加上編號（起始數字、位數、分隔字）。", "Select several items and press F2 (or right-click › Rename all…): find and replace text (optionally matching case or including the extension), and add numbers before or after the name (start, digits, separator).", "複数の項目を選択してF2キーを押す（または右クリック › すべて名前を変更…）と、テキストの検索と置換（大文字と小文字の区別や拡張子を含めるかどうかも指定可能）や、名前の前後への番号の追加（開始番号、桁数、区切り文字）ができます。")),
                s(tr!("尋找留空、「取代為」有寫時，整個名稱（不含副檔名）換成那段文字，通常再加上編號，例如「旅行_01.jpg」「旅行_02.jpg」。", "Leave Find empty and fill in Replace with to replace the whole name (not the extension), usually with numbers added, such as Trip_01.jpg, Trip_02.jpg.", "「検索」を空欄にして「置換後」に入力すると、名前全体（拡張子を除く）がその文字列に置き換わります。通常はTrip_01.jpg、Trip_02.jpgのように番号を付けます。")),
                s(tr!("下面即時列出改名前後的對照；名稱無效、互相重複或和資料夾裡其他項目同名的以橘色標出，不會改名。編號照清單上的順序。", "The list below shows the names before and after as you type; names that are invalid, repeated or already used in the folder are shown in orange and won't be renamed. Numbers follow the order in the list.", "下の一覧には、入力に合わせて変更前と変更後の名前が表示されます。無効な名前、重複する名前、フォルダー内で既に使われている名前はオレンジ色で表示され、名前は変更されません。番号は一覧の順序に従います。")),
                s(tr!("按一次 Ctrl+Z 就全部改回來。", "Press Ctrl+Z once to undo the whole batch.", "Ctrl+Zを 1 回押すと、一括操作全体が元に戻ります。")),
            ]),
            Block::Section(s(tr!("用裡面的檔名命名", "Naming folders from their files", "中のファイル名からフォルダーに名前を付ける"))),
            Block::Text(s(tr!(
                "選的都是資料夾時，按右鍵「用裡面的檔名命名」：用裡面檔案名稱的共同部分當資料夾名稱，例如「春日咖啡_菜單.ai」「春日咖啡_報價.xlsx」得到「春日咖啡」。版本、複製記號和相機、截圖自動取的名稱不算；一個檔案都沒有時看子資料夾。選一個資料夾直接進入改名、名稱先填好，按 Enter 或點別的地方就改好，按 Esc 不改；選多個先看對照表，新名稱可以改（F2 或點兩下），按一次 Ctrl+Z 全部改回來。只看名稱、不打開檔案。",
                "With only folders selected, right-click › Name from files inside names each folder after what the file names in it have in common: SpringCafe_menu.ai and SpringCafe_quote.xlsx give SpringCafe. Version and copy markers and camera or screenshot names don't count, and subfolders are used when there are no files. With one folder the name is filled in: press Enter or click elsewhere to apply it, or Esc to keep the old name. With several you get a table first where new names can be edited (F2 or double-click), and one Ctrl+Z undoes it all. Only names are read; files aren't opened.",
                "フォルダーだけを選択して右クリック › 中のファイル名から名前を付ける を選ぶと、中のファイル名に共通する部分がフォルダー名になります。たとえば「春日カフェ_メニュー.ai」と「春日カフェ_見積書.xlsx」からは「春日カフェ」になります。版やコピーを示す記号、カメラやスクリーンショットが自動で付けた名前は対象外です。ファイルが 1 つもない場合はサブフォルダーを調べます。フォルダーを 1 つ選んだ場合は、名前が入力された状態で名前の変更が始まります。Enterキーを押すか別の場所をクリックすると確定し、Escキーで取り消します。複数選んだ場合は先に一覧が表示され、新しい名前は編集できます（F2キーまたはダブルクリック）。Ctrl+Zを 1 回押すと、すべて元の名前に戻ります。名前を読み取るだけで、ファイルは開きません。"
            ))),
            Block::Section(s(tr!("刪除與復原", "Delete and undo", "削除と元に戻す"))),
            Block::Bullets(vec![
                s(tr!("Delete 送到資源回收筒；要不要先確認照 Windows 資源回收筒「內容」裡的設定。", "Delete sends items to the Recycle Bin; whether it asks first follows the Recycle Bin's own setting in Windows.", "Deleteキーで項目はごみ箱に送られます。事前に確認するかどうかは、Windowsのごみ箱自体の設定に従います。")),
                s(tr!("Shift+Delete 永久刪除，一定先確認，無法復原。", "Shift+Delete deletes permanently; it always asks first and can't be undone.", "Shift+Deleteで完全に削除されます。常に事前に確認が表示され、元に戻すことはできません。")),
                s(tr!("側欄的「資源回收筒」列出刪除的項目：按右鍵（或在預覽視窗）按「還原」放回原處，原位置已經有同名項目時不覆蓋；右鍵也可以開啟原始位置。", "Recycle Bin in the sidebar lists deleted items: right-click (or use the preview) and choose Restore to put them back; an existing item of the same name is never overwritten. The menu can also open the original location.", "サイドバーの「ごみ箱」には削除された項目が一覧表示されます。右クリック（またはプレビュー）で「元に戻す」を選択すると元の場所に戻ります。同名の既存項目が上書きされることはありません。メニューから元の場所を開くこともできます。")),
                s(tr!("回收筒裡按 Delete 永久刪除選取的項目；「清空回收筒」（或在側欄按右鍵）全部刪掉。兩個都一定先確認。", "In the Recycle Bin, Delete removes the selected items for good; Empty bin (or right-click it in the sidebar) removes everything. Both always ask first.", "ごみ箱では、Deleteキーで選択した項目が完全に削除されます。ごみ箱を空にする（またはサイドバーで右クリック）ですべて削除されます。どちらも必ず事前に確認されます。")),
                s(tr!("Ctrl+Z 復原最近 30 個操作：重新命名、移動、刪除，以及剛新增的資料夾和檔案（還沒動過的直接刪掉）；原位置已經有同名檔案時不會覆蓋它。", "Ctrl+Z undoes your last 30 operations: renames, moves, deletes and newly created folders and files (removed only if still untouched); it never overwrites a file of the same name.", "Ctrl+Zで直近30件の操作を元に戻せます：名前の変更、移動、削除、新しく作成したフォルダーとファイル（未変更の場合のみ削除されます）。同名のファイルを上書きすることはありません。")),
                s(tr!("右鍵「移到新資料夾…」把選取的項目搬進一個新資料夾並直接改名（檔名有共同部分時先幫你填好）；按一次 Ctrl+Z 全部搬回原處、刪掉那個資料夾。", "Right-click › Move to new folder… puts the selected items in a new folder and lets you name it (filled in from what their names have in common); one Ctrl+Z moves them all back and removes the folder.", "右クリック › 新しいフォルダーへ移動… を選ぶと、選択した項目が新しいフォルダーに入り、その名前を変更できます（ファイル名に共通する部分があれば、あらかじめ入力されます）。Ctrl+Zを 1 回押すと、すべて元に戻ってフォルダーも削除されます。")),
            ]),
            Block::Section(s(tr!("正在使用中的檔案", "Files in use", "使用中のファイル"))),
            Block::Text(s(tr!(
                "刪除、搬移或重新命名時，要是有檔案被其他程式開著、擋住了，Stillfeather 會列出是哪些程式（用 Windows 內建的 Restart Manager 查）。勾選要結束的程式按「結束勾選的程式」（會先再問一次，像登出時一樣請程式自己關，還沒存的內容程式可能先問你），或在程式裡關掉檔案後按「重試」；只有一個程式時可以「切換到」它。處理好幾個項目時可以按「略過」：被佔用的項目都不處理，其他照常。選到資料夾時會檢查裡面的檔案（最多 600 個）。Stillfeather 自己的快速預覽開著那個檔案時，會先關掉預覽再試。桌面上刪除、搬移時 Windows 跳出的「檔案使用中」，Stillfeather 也會在上面列出是哪些程式（設定 › Windows 整合可以關掉）。",
                "When a delete, move or rename is blocked because another program has a file open, Stillfeather lists the programs (using Windows' built-in Restart Manager). Tick the ones to close and choose “Close ticked programs” (you're asked first; each is asked to close as at sign-out, so it may offer to save), or close the files yourself and choose Try again; with a single program you can switch to it. With several items, Skip leaves every item in use alone and handles the rest. For folders, the files inside are checked (up to 600). If Stillfeather's own quick preview has the file open, the preview closes first. When Windows shows its own “File In Use” for a delete or move on the desktop, Stillfeather lists the programs on top of it too (turn this off in Settings › Windows integration).",
                "別のプログラムがファイルを開いているために削除、移動、名前の変更ができない場合、Stillfeatherがそのプログラムを一覧表示します（Windows標準のRestart Managerを使用します）。閉じるプログラムにチェックを入れて「チェックしたプログラムを閉じる」を選ぶか（事前に確認が表示されます。サインアウト時と同じように終了が要求されるため、保存の確認が表示される場合があります）、自分でファイルを閉じて「再試行」を選んでください。プログラムが 1 つだけの場合は、そのプログラムに切り替えることもできます。複数の項目がある場合、「スキップ」を選ぶと使用中の項目はそのままにして、残りを処理します。フォルダーの場合は中のファイルを確認します（最大 600 個）。Stillfeather自身のクイックプレビューでファイルを開いている場合は、まずプレビューが閉じます。デスクトップでの削除や移動でWindowsが「使用中のファイル」を表示した場合も、Stillfeatherがその上にプログラムを一覧表示します（「設定 › Windowsとの統合」でオフにできます）。"
            ))),
            Block::Section(s(tr!("把剪貼簿貼成檔案", "Pasting the clipboard as a file", "クリップボードをファイルとして貼り付け"))),
            Block::Text(s(tr!(
                "剪貼簿裡沒有檔案、但有圖片或文字時，按 Ctrl+V（或「貼上」）直接存成檔案，存好就進入改名：圖片存成「螢幕擷取畫面 2026-12-06 160212.png」（用 Win+Shift+S 截圖後直接貼進資料夾），一個網址存成網際網路捷徑（.url，雙擊用瀏覽器開啟），其他文字存成 .txt（UTF-8）。Word、Excel 複製的文字會附一張圖，這時存成文字。",
                "When the clipboard has a picture or text instead of files, Ctrl+V (or Paste) saves it as a file and lets you name it: a picture becomes “Screenshot 2026-12-06 160212.png” (take one with Win+Shift+S and paste it right into a folder), a single web address becomes an internet shortcut (.url, opens in your browser), and other text becomes a .txt file (UTF-8). Text copied from Word or Excel also carries a picture; it's saved as text.",
                "クリップボードにファイルではなく画像やテキストがあるとき、Ctrl+V（または「貼り付け」）でファイルとして保存し、名前を付けられます。画像は「スクリーンショット 2026-12-06 160212.png」になります（Win+Shift+Sで撮影して、そのままフォルダーに貼り付けられます）。Webアドレスが 1 つだけの場合はインターネットショートカット（.url、ブラウザーで開きます）になり、その他のテキストは.txtファイル（UTF-8）になります。WordやExcelからコピーしたテキストには画像も含まれますが、テキストとして保存されます。"
            ))),
            Block::Section(s(tr!("路徑與網路位置", "Paths and network locations", "パスとネットワークの場所"))),
            Block::Text(s(tr!(
                "按路徑列的任何一層直接前往，按每一層右邊的箭頭列出那一層的子資料夾，按右鍵可以複製那一層的路徑（分頁按右鍵也有「複製路徑」）。Ctrl+E 改成輸入框，可以輸入完整路徑、相對路徑（..、子資料夾名稱）或檔案路徑（開啟所在資料夾並選取它）。輸入 \\\\電腦名稱 列出那台電腦或 NAS 分享的資料夾，需要帳號密碼時會跳出 Windows 的登入視窗。",
                "Click any part of the path bar to go there, or the arrow beside it to list its subfolders. Right-click a part to copy its path (tabs have “Copy path” in their right-click menu too). Ctrl+E turns it into a text box for a full path, a relative path (.., a subfolder name) or a file path (opens its folder and selects it). Type \\\\computer-name to list what that PC or NAS shares; Windows asks for a user name and password when needed.",
                "パスバーの各部分をクリックするとそこへ移動し、横の矢印をクリックするとサブフォルダーが一覧表示されます。部分を右クリックするとそのパスをコピーできます（タブの右クリックメニューにも「パスのコピー」があります）。Ctrl+Eを押すとテキストボックスになり、フルパス、相対パス（..、サブフォルダー名）、またはファイルパス（そのフォルダーを開いてファイルを選択します）を入力できます。\\\\computer-nameと入力すると、そのPCやNASの共有が一覧表示されます。必要な場合は、Windowsがユーザー名とパスワードの入力を求めます。"
            ))),
            Block::Text(s(tr!(
                "按 Ctrl+P 快速前往：打幾個字就列出最近去過或釘選的資料夾，↑↓ 選、Enter 前往（Ctrl+Enter 開在新分頁）。在路徑框打路徑時，下面列出符合的子資料夾，Tab 補上；~ 代表使用者資料夾。",
                "Ctrl+P is Quick go: type a few letters to list recent and pinned folders, pick with ↑↓ and press Enter (Ctrl+Enter opens a new tab). While typing a path, matching subfolders are listed below and Tab completes; ~ means your user folder.",
                "Ctrl+Pはクイック移動です。数文字入力すると最近使ったフォルダーとピン留めしたフォルダーが一覧表示され、↑↓で選択してEnterで移動します（Ctrl+Enterで新しいタブに開きます）。パスを入力している間は、一致するサブフォルダーが下に一覧表示され、Tabで補完できます。~はユーザーフォルダーを表します。"
            ))),
            Block::Text(s(tr!(
                "按 Shift+Enter 只開啟所在的資料夾並選取那個項目，不執行：貼上程式、捷徑的路徑只是想找到它時用。",
                "Press Shift+Enter to only open the containing folder and select the item without running it: handy when you paste the path of a program or shortcut just to find it.",
                "Shift+Enterを押すと、実行せずに、格納されているフォルダーを開いて項目を選択するだけになります。プログラムやショートカットのパスを貼り付けて、場所を確認したいだけの場合に便利です。"
            ))),
            Block::Text(s(tr!(
                "路徑列也可以像 Win+R 一樣執行：程式、批次檔、捷徑（.exe、.bat、.cmd、.lnk…）直接執行；不含路徑的指令（cmd、notepad、cmd /k dir）和網址交給 Windows 執行，工作資料夾是目前的資料夾（在這裡輸入 cmd 就在這裡開命令提示字元）。shell:startup、shell:downloads 這類位置會解析後開啟，控制台等不在檔案系統裡的位置交給 Windows 開。",
                "The path bar can also run things like Win+R: programs, batch files and shortcuts (.exe, .bat, .cmd, .lnk…) run directly; commands without a path (cmd, notepad, cmd /k dir) and web addresses are handed to Windows, starting in the current folder (type cmd to open a command prompt right here). Locations such as shell:startup or shell:downloads are resolved and opened; ones outside the file system, such as Control Panel, open in Windows.",
                "パスバーでは、Win+Rのように実行もできます。プログラム、バッチファイル、ショートカット（.exe、.bat、.cmd、.lnk…）は直接実行されます。パスを含まないコマンド（cmd、notepad、cmd /k dir）とWebアドレスはWindowsに渡され、現在のフォルダーを作業フォルダーとして開始されます（cmdと入力すると、ここでコマンドプロンプトが開きます）。shell:startupやshell:downloadsのような場所は解決されて開かれます。コントロールパネルのようなファイルシステム外の場所はWindowsで開かれます。"
            ))),
            Block::Section(s(tr!("右鍵選單", "Right-click menu", "右クリックメニュー"))),
            Block::Text(s(tr!(
                "除了 Stillfeather 自己的命令，也有已安裝程式加入的項目（在終端中開啟、7-Zip、Git、傳送到…），預設全部直接列出。資料夾、空白處或側欄按右鍵可以在那裡開啟 PowerShell 視窗。",
                "Besides Stillfeather's own commands, the menu includes items added by installed programs (Open in Terminal, 7-Zip, Git, Send to…), all listed right away by default. Right-click a folder, empty space or the sidebar to open a PowerShell window there.",
                "メニューにはStillfeather独自のコマンドに加え、インストール済みプログラムが追加した項目（ターミナルで開く、7-Zip、Git、送る…）も含まれ、既定ではすべてすぐに表示されます。フォルダー、空白部分、またはサイドバーを右クリックすると、その場所でPowerShellウィンドウを開けます。"
            ))),
            Block::Text(s(tr!(
                "想要短一點的選單：在 設定 › 右鍵選單 打開「使用精簡右鍵選單」，只顯示勾選的項目（常用的先勾好，其他程式加的項目也能勾），最下面的「顯示其他選項」打開完整選單；按住 Shift 再按右鍵直接開完整的。",
                "For a shorter menu, turn on “Use the compact right-click menu” in Settings › Right-click menu: it shows only the items you check (common ones are checked to start with, and items from other programs can be checked too), “Show more options” at the bottom opens the full menu, and Shift + right-click opens the full menu directly.",
                "メニューを短くするには、設定 › 右クリックメニューで「コンパクトな右クリックメニューを使う」をオンにしてください。チェックした項目だけが表示され（よく使う項目は最初からチェックされており、他のプログラムの項目もチェックできます）、下部の「その他のオプションを表示」で完全なメニューが開きます。Shiftキーを押しながら右クリックすると、完全なメニューを直接開けます。"
            ))),
            Block::Section(s(tr!("換電腦與從檔案總管搬過來", "Moving to another PC or from File Explorer", "別のPCへの移行と、エクスプローラーからの移行"))),
            Block::Bullets(vec![
                s(tr!("設定 › 匯入與匯出 的「匯出設定…」把設定、側欄的釘選和標籤、資料夾的檢視方式、備註、狀態、側欄圖片存成一個檔案；在另一台電腦「匯入設定…」就照樣能用，桌面、文件、下載這些位置會自動換成那台電腦的。匯入前的設定另外存成 before-import.json。「Windows 整合」的選項要在那台電腦自己開。", "Settings › Import & export › Export settings… saves your settings, sidebar pins and sections, folder views, notes, statuses and sidebar picture to one file; Import settings… on another PC brings them back, with Desktop, Documents, Downloads and similar folders matched to that PC. Your settings from before the import are kept in before-import.json. Turn on the Windows integration options there yourself.", "設定 › インポートとエクスポート › 設定をエクスポート… では、設定、サイドバーのピン留めとセクション、フォルダーの表示方法、メモ、状態、サイドバーの画像を 1 つのファイルに保存できます。別のPCで「設定をインポート…」を実行するとそれらが復元され、デスクトップ、ドキュメント、ダウンロードなどのフォルダーはそのPCに合わせて置き換えられます。インポート前の設定はbefore-import.jsonに保持されます。「Windowsとの統合」のオプションは、そのPCで自分でオンにしてください。")),
                s(tr!("同一頁的「複製檔案總管的釘選資料夾」把檔案總管側欄釘選的資料夾加進「常用位置」，已經有的略過；檔案總管不會改變。", "“Copy File Explorer's pins” on the same page adds the folders pinned in File Explorer to Favorites, skipping ones you already have; File Explorer isn't changed.", "同じページの「エクスプローラーのピン留めをコピー」を使うと、エクスプローラーでピン留めしたフォルダーが「お気に入り」に追加されます。既にあるものはスキップされ、エクスプローラーは変更されません。")),
            ]),
        ],
    });

    // ---- 檢視與版面
    let collapse = match keymap.combos(feather_core::keymap::Cmd::ToggleSidebar).first() {
        Some(key) => trf!("按側欄右緣的小箭頭（或 {}）把側欄收成只剩圖示的窄欄，再按一次展開。", "The small arrow on the sidebar's right edge (or {}) collapses the sidebar to a narrow column of icons, and expands it again.", "サイドバーの右端にある小さな矢印（または {}）で、サイドバーをアイコンだけの細い列に折りたたんだり、再度展開したりできます。", key.display_label()),
        None => tr!("按側欄右緣的小箭頭把側欄收成只剩圖示的窄欄，再按一次展開。", "The small arrow on the sidebar's right edge collapses the sidebar to a narrow column of icons, and expands it again.", "サイドバーの右端にある小さな矢印で、サイドバーをアイコンだけの細い列に折りたたんだり、再度展開したりできます。").to_string(),
    };
    pages.push(Page {
        title: s(tr!("檢視與版面", "View and layout", "表示とレイアウト")),
        glyph: glyph::VIEW_DETAILS,
        blocks: vec![
            Block::Text(s(tr!(
                "標題右側的「排序」「檢視」可以換排序方式與檢視模式。兩者都記在各個資料夾（「下載」預設最新的在最上面），「檢視 › 套用到所有資料夾」可以把檢視統一。「排序 › 分組方式」可以在詳細資料檢視依名稱、修改日期、類型、大小或建立日期分組，按標題左邊的箭頭或點兩下標題收合，點標題選整組，每個資料夾各自記住。依大小分組時，打開「檢視 › 顯示 › 資料夾大小」，資料夾也會依大小分組。詳細資料的每一欄都可以拉寬並記住，「檢視 › 欄寬回到自動」改回來；要顯示哪些欄在 設定 › 清單欄位 選。顯示隱藏的項目、副檔名與精簡檢視在「檢視 › 顯示」，是整體設定，會一直記住。加密軟體、OneDrive 等加在圖示上的小標記和檔案總管一樣顯示，Windows 加密（EFS）的檔案右上角有鎖頭；設定 › 檔案瀏覽 的「顯示加密等圖示標記」可以關掉。OneDrive、iCloud 雲碟資料夾裡的項目，圖示右下角另外標同步狀態（藍色雲朵＝只在雲端、綠框打勾＝在這台電腦上、綠底打勾＝永遠保留在此裝置上），用同一個開關。",
                "Use “Sort” and “View” to the right of the title to change the sort order and view. Each folder remembers both (Downloads starts with the newest on top); “View › Apply to all folders” makes the views all the same. “Sort › Group by” groups Details view by name, date modified, type, size or date created; click the arrow by a heading or double-click the heading to collapse it, click a heading to select its group. Each folder remembers its grouping. When grouping by size, turn on View › Show › Folder sizes to group folders by size too. Drag any column wider in Details view and it is remembered; “View › Reset column widths” undoes it, and Settings › List columns chooses which columns show. Hidden items, file name extensions and compact view are under “View › Show”; they apply everywhere and are always remembered. Marks that encryption software, OneDrive and others put on icons show as in File Explorer, and Windows-encrypted (EFS) files get a lock at the top right; “Lock & sync marks” in Settings › Browsing turns this off. Items in OneDrive and iCloud Drive folders also show their sync status at the bottom right of the icon (blue cloud = online only, green ring with a check = on this PC, solid green = always kept on this device); the same switch controls it.",
                "タイトルの右にある「並べ替え」と「表示」で、並べ替え順と表示方法を変更できます。どちらもフォルダーごとに記憶されます（「ダウンロード」は最初、最新のものが上に表示されます）。「表示 › すべてのフォルダーに適用」で表示をすべて同じにできます。「並べ替え › グループで表示」を使うと、詳細表示を名前、更新日時、種類、サイズ、作成日時でグループ化できます。見出し左の矢印か見出しのダブルクリックで折りたたみ、見出しのクリックでグループ全体を選択します。グループ化はフォルダーごとに記憶されます。サイズでグループ化するときは、「表示」 › 「表示」 › 「フォルダーのサイズ」をオンにすると、フォルダーもサイズで分けられます。詳細表示ではどの列もドラッグして広げられ、幅は記憶されます。「表示 › 列の幅をリセット」で元に戻り、表示する列は「設定 › 一覧の列」で選べます。隠し項目、ファイル名拡張子、コンパクト表示は「表示 › 表示」にあります。これらは全体に適用され、常に記憶されます。暗号化ソフトやOneDriveなどがアイコンに付ける小さなマークはエクスプローラーと同じように表示され、Windowsの暗号化（EFS）を使ったファイルは右上に鍵が付きます。設定 › 参照 の「暗号化などのアイコンマークを表示」でオフにできます。OneDrive と iCloud Drive のフォルダー内の項目は、アイコンの右下に同期状態も表示されます（青い雲＝オンラインのみ、緑の枠にチェック＝この PC 上、緑の塗りにチェック＝このデバイス上に常に保持）。同じスイッチでオフにできます。"
            ))),
            Block::Text(s(tr!(
                "「檢視 › 文字大小」（或設定 › 文字與語言）可以把檔名、欄位、側欄、分頁、路徑列、篩選籤、選單與對話方塊的字放大到 150%。檔案清單上方那一排按鈕（新增資料夾、剪下、複製…排序、檢視）的圖示另外在 設定 › 檔案瀏覽 的「工具列圖示大小」放大到 175%；檔案、資料夾、分頁與側欄的右鍵選單在 設定 › 右鍵選單 的「右鍵選單大小」放大到 150%。",
                "“View › Text size” (or Settings › Text & language) enlarges file names, columns, the sidebar, tabs, the path bar, filters, menus and dialogs up to 150%. The row of buttons above the file list (New folder, Cut, Copy… Sort, View) has its own “Toolbar icon size” in Settings › Browsing, up to 175%, and right-click menus have “Right-click menu size” in Settings › Right-click menu, up to 150%.",
                "「表示 › テキストサイズ」（または「設定 › テキストと言語」）では、ファイル名、列、サイドバー、タブ、パスバー、フィルター、メニュー、ダイアログを最大 150% まで拡大できます。ファイル一覧の上にあるボタンの列（新しいフォルダー、切り取り、コピー… 並べ替え、表示）には、「設定 › 参照」の「ツールバーのアイコンサイズ」があり、最大 175% まで拡大できます。右クリックメニューには「設定 › 右クリックメニュー」の「右クリックメニューのサイズ」があり、最大 150% まで拡大できます。"
            ))),
            Block::Text(s(tr!(
                "設定裡點選主題、文字大小等，主視窗會先換成那個樣子給你看，按「儲存」才記下來，按「取消」改回去。設定 › 個人化 › 主題與顏色 的「圖示樣式」可以把側欄、分頁和「本機」頁的資料夾與磁碟圖示換成 Windows 的；勾「自訂圖示」再按「選擇圖示…」，可以把桌面、下載、磁碟等各換成內建的圖示（圖形和顏色都能挑）或自己的圖片，沒換的照原本的樣式。「自訂顏色（進階）」按「選色…」用色盤挑顏色：焦點在色盤或色相條上時方向鍵一次動一格（按住 Shift 一次 10 格），也可以直接打色碼或 R G B、H S V。設定 › 個人化 › 左上角圖示 可以把左上角的圖示換成自己的圖片、調整大小或稍微移動位置，只拿掉「Stillfeather」字樣，或連名稱一起不顯示（資料夾樹往上補滿，說明按鈕移到右上角）。",
                "Settings show their effect in the main window as you click (themes, text size and more); Save keeps them and Cancel puts things back. Settings › Personalization › Theme & colors › Icon style switches the folder and drive icons in the sidebar, tabs and This PC to Windows’ own. Turn on Custom icons and press “Choose icons…” to give Desktop, Downloads, drives and more a built-in icon (pick the shape and color) or your own picture; the rest keep their style. Under Custom colors on the same page, press “Pick…” to choose from a color area: with the area or hue bar focused, arrow keys move one step (hold Shift for 10), or type a hex code or R G B / H S V values. Settings › Personalization › Top-left logo replaces the logo at the top left with your own picture, resizes or nudges it, hides just the “Stillfeather” name, or hides the logo and name (the folder tree moves up and Help moves to the top right).",
                "設定はクリックするとメインウィンドウにすぐに反映されます（テーマ、文字サイズなど）。「保存」で保持され、「キャンセル」で元に戻ります。設定 › 個人用設定 › テーマと色 › アイコンのスタイルでは、サイドバー、タブ、PCのフォルダーとドライブのアイコンをWindows標準のものに切り替えられます。「カスタムアイコン」をオンにして「アイコンを選択…」を押すと、デスクトップ、ダウンロード、ドライブなどを内蔵のアイコン（形と色を選べます）や自分の画像に変えられます。変えない場所は元のスタイルのままです。同じページの「カスタムカラー」では、「選択…」を押してカラーエリアから色を選べます。カラーエリアまたは色相バーにフォーカスがある状態で方向キーを押すと 1 段階ずつ移動し（Shiftキーを押しながらだと 10 段階）、16 進数コードやR G B / H S Vの値を入力することもできます。設定 › 個人用設定 › 左上のロゴでは、左上のロゴを自分の画像に置き換えたり、サイズを変更したり、位置を微調整したり、「Stillfeather」の名前だけを非表示にしたり、ロゴと名前の両方を非表示にしたりできます（フォルダーツリーが上に広がり、ヘルプは右上に移動します）。"
            ))),
            Block::Text(s(tr!(
                "清單和側欄的捲軸平常不顯示：捲動時，或滑鼠移到右緣時，才出現一條細線，按著可以拖。Windows 打開「一律顯示捲軸」時一直顯示。",
                "The list and sidebar scrollbars stay out of the way: a thin line appears while you scroll or point at the right edge, and you can drag it. It stays visible if Windows is set to always show scrollbars.",
                "一覧とサイドバーのスクロールバーは通常表示されません。スクロール中や右端にポインターを合わせたときに細い線が表示され、ドラッグできます。Windowsでスクロールバーを常に表示する設定になっている場合は、常に表示されます。"
            ))),
            Block::Section(s(tr!("拍攝日期、尺寸、長度", "Date taken, dimensions and length", "撮影日時、大きさ、長さ"))),
            Block::Text(s(tr!(
                "相片資料夾（圖片與影片佔一半以上）的詳細資料多出「拍攝日期」「尺寸」，有影片或音樂時還有「長度」，資料跟 Windows 要（和檔案總管的同名欄位相同），在背景慢慢補上。手機或相機匯入的相片，修改日期常常不準，「排序 › 拍攝日期」或按欄位標題就能依拍攝的時間排；其他資料夾也可以在「排序 › 更多選項」選。影片沒有拍攝日期時用「媒體建立日期」。搜尋可以加 taken: 條件，例如 taken:2024-07。",
                "In photo folders (at least half images and videos), Details view adds Date taken and Dimensions, plus Length when there are videos or music. The values come from Windows (the same as File Explorer's columns) and fill in gradually in the background. Photos imported from phones and cameras often have the wrong modified date, so use Sort › Date taken (or click the column heading) to sort by when they were taken; other folders have it under Sort › More options. Videos without a date taken use their media created date. Searches can use taken:, such as taken:2024-07.",
                "写真フォルダー（画像とビデオが半数以上）では、詳細表示に撮影日時と大きさが追加され、ビデオや音楽がある場合は長さも追加されます。値はWindowsから取得され（エクスプローラーの列と同じです）、バックグラウンドで少しずつ入力されます。スマートフォンやカメラからインポートした写真は更新日時が正しくないことが多いため、並べ替え › 撮影日時（または列見出しをクリック）を使って撮影順に並べ替えてください。他のフォルダーでは、並べ替え › その他のオプションにあります。撮影日時のないビデオでは、メディアの作成日時が使われます。検索ではtaken:を使用できます（例: taken:2024-07）。"
            ))),
            Block::Section(s(tr!("收合功能列", "Collapsing the toolbar", "ツールバーを折りたたむ"))),
            Block::Text(s(tr!(
                "檔案清單上方那一排（篩選籤和新增資料夾、剪下、複製…排序、檢視）下緣中間有個小箭頭，按一下收起來、清單多出一些空間，再按一次展開；下次開啟時照舊。收起來時用到的篩選仍寫在底部狀態列，可以在那裡清除。",
                "The small arrow under the row above the file list (filters, New folder, Cut, Copy… Sort, View) hides it to give the list more room; press it again to bring it back. Stillfeather remembers it. Filters that are still applied stay listed in the status bar, where you can clear them.",
                "ファイル一覧の上にある行（フィルター、新しいフォルダー、切り取り、コピー…並べ替え、表示）の下にある小さな矢印で、その行を非表示にして一覧の表示領域を広げられます。もう一度押すと戻ります。Stillfeatherはその状態を記憶します。適用中のフィルターはステータスバーに表示されたままになり、そこでクリアできます。"
            ))),
            Block::Section(s(tr!("收合側欄", "Collapsing the sidebar", "サイドバーを折りたたむ"))),
            Block::Text(collapse),
            Block::Text(s(tr!(
                "收合時滑鼠停在圖示上看名稱（磁碟還有剩餘空間），點選、右鍵與拖放照舊。展開、收合時的圖示大小在 設定 › 側欄 各自調整；下次開啟時照上次收合或展開。",
                "While collapsed, hover an icon to see its name (and the free space of a drive); clicking, right-clicking and drag-and-drop work as before. Settings › Sidebar has separate icon sizes for the open and collapsed sidebar; Stillfeather opens the sidebar the way you left it.",
                "折りたたんでいる間は、アイコンにマウスを合わせると名前が表示されます（ドライブの場合は空き容量も表示されます）。クリック、右クリック、ドラッグアンドドロップはこれまでどおり使えます。アイコンサイズは「設定 › サイドバー」で、展開時と折りたたみ時を別々に変更できます。Stillfeatherは前回閉じたときの状態でサイドバーを開きます。"
            ))),
            Block::Text(s(tr!(
                "側欄變窄時磁碟名稱優先，剩餘空間放不下就先省掉「剩」，再窄就只留名稱和用量條。不想看容量，可以在 設定 › 側欄 關掉「側欄顯示磁碟容量」，磁碟照樣列出。想一次看到更多項目，或覺得箭頭和縮排太佔位置，在同一頁打開「側欄緊湊排列」。",
                "In a narrow sidebar the drive name comes first: the free space is shortened, then left out, keeping the usage bar. To hide the free space and the bar, turn off “Show drive space in the sidebar” in Settings › Sidebar; the drives stay listed. To fit more items, or if the arrows and indents take too much room, turn on “Compact sidebar” on the same page.",
                "サイドバーが狭い場合、ドライブ名が優先されます。空き容量は短縮され、次に省略されますが、使用量バーは残ります。空き容量とバーを非表示にするには、設定 › サイドバーで「サイドバーにドライブの空き容量を表示」をオフにしてください。ドライブの一覧はそのまま表示されます。一度に多くの項目を表示したい場合や、矢印とインデントが場所を取りすぎる場合は、同じページで「コンパクトなサイドバー」をオンにしてください。"
            ))),
            Block::Section(s(tr!("「本機」：所有磁碟", "This PC: all drives", "「PC」：すべてのドライブ"))),
            Block::Text(s(tr!(
                "側欄的磁碟和手機排在「本機」底下，按它前面的箭頭收起或展開，下次開啟時照舊。「本機」頁列出所有磁碟和剩餘空間，網路磁碟機和在檔案總管「新增網路位置」加的位置另外排成一組：點兩下（或按 Enter）開啟，按中鍵開在新分頁，按右鍵有內容等命令；在空白處按右鍵可以新增網路位置、連線網路磁碟機。在磁碟根目錄按往上一層、或在路徑框輸入「本機」也會到這裡。設定 › 起始畫面 的起始資料夾也可以選「本機」。",
                "In the sidebar, drives and phones sit under “This PC”; its arrow hides or shows them, and Stillfeather remembers which. The This PC page lists every drive with its free space, with network drives, and network locations added in File Explorer, in a group of their own: double-click (or press Enter) to open one, middle-click to open it in a new tab, right-click for Properties and more, or right-click an empty area to add a network location or map a network drive. Going up from a drive's root or typing “This PC” in the path box also gets you there, and it can be your start folder (Settings › On startup).",
                "サイドバーでは、ドライブとスマートフォンは「PC」の下に表示されます。その矢印で表示/非表示を切り替えられ、Stillfeatherはその状態を記憶します。PCページには、すべてのドライブと空き容量が一覧表示され、ネットワークドライブと、エクスプローラーで追加したネットワークの場所は別のグループにまとまります。ダブルクリック（またはEnterキー）で開き、中クリックで新しいタブで開き、右クリックでプロパティなどが表示されます。空いている場所を右クリックすると、ネットワークの場所の追加やネットワークドライブの割り当てができます。ドライブのルートから上へ移動するか、パスボックスに「PC」と入力しても移動でき、開始フォルダーにすることもできます（設定 › 起動時）。"
            ))),
            Block::Section(s(tr!("手機與相機", "Phones and cameras", "スマートフォンとカメラ"))),
            Block::Text(s(tr!(
                "用 USB 接上手機（解鎖後在手機上把 USB 用途選「傳輸檔案」），它會出現在側欄「磁碟」和「本機」頁，可以像一般資料夾一樣瀏覽、拖放、複製貼上、改名、刪除和新增資料夾。打開手機裡的檔案會先複製到電腦；手機裡不能搜尋子資料夾、預覽、寫備註、標狀態或釘選，刪除的檔案不會進資源回收筒。",
                "Plug in a phone with USB (unlock it and set USB to “File transfer” on the phone) and it appears under Drives in the sidebar and on This PC, where you can browse, drag and drop, copy and paste, rename, delete and make folders as usual. Opening a file on it copies it to your PC first; folder search, previews, notes, statuses and pinning aren't available on it, and deleted files don't go to the Recycle Bin.",
                "スマートフォンをUSBで接続すると（スマートフォンのロックを解除し、USBを「ファイル転送」に設定）、サイドバーの「ドライブ」と「PC」に表示されます。通常どおり、参照、ドラッグ アンド ドロップ、コピーと貼り付け、名前の変更、削除、フォルダーの作成ができます。スマートフォン上のファイルを開くと、まずPCにコピーされます。スマートフォン上ではフォルダーの検索、プレビュー、メモ、状態の設定、ピン留めは利用できず、削除したファイルはごみ箱に入りません。"
            ))),
            Block::Section(s(tr!("「網路」：電腦和裝置", "Network: computers and devices", "「ネットワーク」：コンピューターとデバイス"))),
            Block::Text(s(tr!(
                "側欄「磁碟」下面的「網路」和檔案總管的「網路」是同一份清單。電腦點兩下列出它分享的資料夾（需要帳號密碼時跳出 Windows 的登入視窗），其他裝置交給 Windows 開。在電腦上按右鍵可以開在新分頁、釘選、複製路徑、看內容；在清單空白處或側欄的「網路」按右鍵可以對應、中斷網路磁碟機，或打開進階共用設定。Windows 沒開「網路探索」時清單是空的。",
                "Network, under Drives in the sidebar, is the same list as File Explorer's Network. Double-click a computer to see its shared folders (Windows' sign-in window appears if a password is needed); other devices are opened by Windows. Right-click a computer to open it in a new tab, pin it, copy its path or see its properties; right-click empty space or Network in the sidebar to map or disconnect a network drive, or open advanced sharing settings. The list is empty while Windows' network discovery is off.",
                "サイドバーの「ドライブ」の下にある「ネットワーク」は、エクスプローラーの「ネットワーク」と同じ一覧です。コンピューターをダブルクリックすると共有フォルダーが表示され（パスワードが必要な場合はWindowsのサインイン画面が表示されます）、その他のデバイスはWindowsで開かれます。コンピューターを右クリックすると、新しいタブで開く、ピン留めする、パスをコピーする、プロパティを表示する、といった操作ができます。一覧の空白部分やサイドバーの「ネットワーク」を右クリックすると、ネットワーク ドライブの割り当てや切断、共有の詳細設定を開くことができます。Windowsのネットワーク探索がオフの間、一覧は空になります。"
            ))),
            Block::Section(s(tr!("狀態列的檢視按鈕", "View buttons in the status bar", "ステータスバーの表示ボタン"))),
            Block::Text(s(tr!(
                "視窗右下角的按鈕直接換目前資料夾的檢視方式，預設是大圖示、清單、詳細資料。要放哪幾個（最多 4 個）在 設定 › 檔案瀏覽 選；都不勾就不顯示。",
                "The buttons at the bottom right switch the current folder's view with one click: Large icons, List and Details by default. Choose which ones (up to 4) in Settings › Browsing, or leave all off to hide them.",
                "右下のボタンで、現在のフォルダーの表示をワンクリックで切り替えられます。既定では大アイコン、一覧、詳細です。表示するボタン（最大 4 個）は「設定 › 参照」で選択してください。すべてオフにすると非表示になります。"
            ))),
            Block::Section(s(tr!("分頁與雙欄", "Tabs and panes", "タブとペイン"))),
            Block::Text(s(tr!(
                "視窗的大小、位置和最大化會記住。開啟時要開什麼在 設定 › 起始畫面 選：起始資料夾（按 Win+E 也開它）、上次關閉時的分頁（預設），或指定的幾個資料夾。左右兩欄各自有分頁和上一頁／下一頁紀錄，按上一頁回到剛才的資料夾時，原本選取的項目與捲動位置都還原；Ctrl+\\ 切換單欄或雙欄，打開雙欄時第二欄開在哪裡在 設定 › 檔案瀏覽 選（沿用上次、和左欄相同、起始資料夾、本機或指定的資料夾）。檔案可以直接在兩欄之間拖放，或用「複製到另一欄」。繼續上次的分頁時，拖出去的獨立視窗裡的分頁也會開回來，併在主視窗的左欄。",
                "The window's size, position and maximized state are remembered. Choose what opens at launch in Settings › On startup: the start folder (also used by Win+E), last time's tabs (the default), or a set of folders you pick. Each pane has its own tabs and back/forward history, and going back to a folder restores the items you had selected and where you had scrolled; Ctrl+\\ toggles dual-pane mode, and Settings › Browsing chooses where the second pane opens (where it was last, the same folder as the left pane, the start folder, This PC or a folder you pick). Drag files between panes or use “Copy to the other pane”. When last time's tabs come back, tabs from separate windows you dragged out come back too, added to the main window's left pane.",
                "ウィンドウのサイズ、位置、最大化の状態は記憶されます。起動時に開くものは、設定 › 起動時 で選択できます。スタートフォルダー（Win+Eでも使用されます）、前回のタブ（既定）、または選択したフォルダーのセットです。各ペインにはそれぞれのタブと戻る/進むの履歴があり、フォルダーに戻ると、選択していた項目とスクロール位置が復元されます。Ctrl+\\でデュアルペインモードを切り替え、設定 › 参照 で2つ目のペインを開く場所を選択できます（前回の場所、左ペインと同じフォルダー、スタートフォルダー、PC、または選択したフォルダー）。ペイン間でファイルをドラッグするか、「もう一方のペインにコピー」を使用してください。前回のタブが復元されるときは、ドラッグして分離した別ウィンドウのタブも復元され、メインウィンドウの左ペインに追加されます。"
            ))),
        ],
    });

    // ---- 新功能（頁的位置要和 Topic::WhatsNew 一致）
    debug_assert_eq!(pages.len(), Topic::WhatsNew as usize);
    pages.push(whats_new_page());

    // ---- 關於
    pages.push(Page {
        title: s(tr!("關於", "About", "バージョン情報")),
        glyph: glyph::HELP_CIRCLE,
        blocks: vec![
            Block::Text(format!("Stillfeather {} · {}", env!("STILLFEATHER_VERSION"), tr!("Rust／原生 Win32 版", "Rust / native Win32", "Rust / ネイティブWin32"))),
            Block::Text(s(tr!(
                "輕巧、安靜的 Windows 檔案總管：分頁與雙欄、快速預覽、檔名搜尋，和檔案總管一樣的右鍵選單與拖放。",
                "A light, quiet file manager for Windows: tabs and dual panes, quick preview, file name search, and the same right-click menu and drag-and-drop rules as File Explorer.",
                "Windows向けの軽量で静かなファイルマネージャーです。タブと2画面表示、クイックプレビュー、ファイル名検索に対応し、右クリックメニューやドラッグ＆ドロップの操作はエクスプローラーと同じです。"
            ))),
            Block::Note(s(tr!("以 GPL-3.0 授權發佈。原始碼：github.com/Pity0125/Stillfeather", "Released under the GPL-3.0 license. Source: github.com/Pity0125/Stillfeather", "GPL-3.0ライセンスで公開されています。ソース: github.com/Pity0125/Stillfeather"))),
        ],
    });
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 狀態列的「看看新功能」開在「新功能」那一頁：Topic::WhatsNew 要對得上頁的位置
    #[test]
    fn whats_new_topic_points_at_its_page() {
        let keymap = Keymap::with_overrides(&[]).0;
        let pages = pages(&Settings::default(), &keymap);
        assert_eq!(pages[Topic::WhatsNew as usize].glyph, glyph::STAR);
        assert_eq!(pages[Topic::Search as usize].glyph, glyph::SEARCH);
    }
}
