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
    Key { key: String, chip: RECT, desc: String, text: RECT },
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
    let title = wide(tr!("Stillfeather 說明", "Stillfeather Help"));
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
                // 左欄的寬度：最寬的按鍵，但不超過內容的 45%（太長的以「…」省略）
                let key_w = (rows.iter().map(|(k, _)| theme::text_width(hdc, k, f.chip)).max().unwrap_or(0) + st.k(22)).min(width * 45 / 100);
                let desc_x = x0 + key_w + st.k(16);
                let desc_w = (x0 + width - desc_x).max(st.k(80));
                let chip_h = st.k(26).max(theme::line_height(f.chip) + st.k(8));
                for (key, desc) in rows {
                    let dh = theme::text_height(hdc, desc, f.body, desc_w, wrap).max(theme::line_height(f.body));
                    let row_h = (chip_h + st.k(8)).max(dh + st.k(12));
                    // 一行的說明和膠囊垂直置中；好幾行時膠囊對齊第一行
                    let chip_top = if dh <= theme::line_height(f.body) { y + (row_h - chip_h) / 2 } else { y + st.k(4) };
                    let text_top = if dh <= theme::line_height(f.body) { y + (row_h - dh) / 2 } else { y + st.k(4) + (chip_h - theme::line_height(f.body)) / 2 };
                    items.push(Item::Key { key: key.clone(), chip: RECT::new(x0, chip_top, key_w, chip_h), desc: desc.clone(), text: RECT::new(desc_x, text_top, desc_w, dh) });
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
                    let inner = RECT { left: chip.left + st.k(8), right: chip.right - st.k(8), ..chip };
                    theme::draw_text(dc, key, &inner, f.chip, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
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
    let heading = |v: &str| if v == current { trf!("{v}（這一版）", "{v} (this version)") } else { v.to_string() };
    let mut blocks = vec![Block::Text(s(tr!(
        "Stillfeather 最近幾版加了這些功能。完整的更新紀錄在 GitHub 的 CHANGELOG。",
        "Here's what's new in recent versions of Stillfeather. The full list is in the CHANGELOG on GitHub."
    )))];
    for release in feather_core::whatsnew::up_to(current) {
        blocks.push(Block::Section(heading(release.version)));
        blocks.push(Block::Bullets(release.items.iter().map(|(zh, en)| s(tr!(zh, en))).collect()));
    }
    Page { title: s(tr!("新功能", "What's new")), glyph: glyph::STAR, blocks }
}

pub fn pages(settings: &Settings, keymap: &Keymap) -> Vec<Page> {
    let s = |v: &str| v.to_string();
    let rows = |list: &[(&str, &str)]| list.iter().map(|(k, d)| (k.to_string(), d.to_string())).collect::<Vec<_>>();
    let mut pages = Vec::new();

    // ---- 快速鍵
    let mut blocks = vec![Block::Text(s(tr!(
        "在清單或側欄直接打字，可以跳到名稱開頭相符的項目。下面的快速鍵依目前的設定列出；在「設定 › 快速鍵」點一下命令、再直接按鍵盤就能改。",
        "Type in the list or the sidebar to jump to an item whose name starts with what you type. The shortcuts below reflect your current settings; to change one, click it in Settings › Shortcuts and press the new keys."
    )))];
    for (section, list) in keymap.help_sections() {
        blocks.push(Block::Section(s(section.title())));
        blocks.push(Block::Keys(list));
    }
    blocks.push(Block::Section(s(tr!("快速預覽", "Quick preview"))));
    // 預覽的按鍵照目前的快速鍵寫
    let preview_key = keymap.combos(feather_core::keymap::Cmd::Preview).into_iter().next();
    let menu_row = (s(tr!("右鍵 › 快速預覽", "Right-click › Quick preview")), match preview_key {
        Some(c) => trf!("預覽選取的項目並維持開著，{}或 Esc 關閉", "Preview the selected item and keep it open; {} or Esc closes it", c.inline_label().trim_start()),
        None => s(tr!("預覽選取的項目並維持開著，Esc 關閉", "Preview the selected item and keep it open; Esc closes it")),
    });
    let hover_row = (s(tr!("滑鼠停在項目上", "Hover over an item")), s(tr!("在旁邊預覽圖片、文字、程式碼、PDF 與影片，移開就關閉", "Preview images, text, code, PDFs and videos next to it; move away to close")));
    let preview_rows: Vec<(String, String)> = match preview_key {
        _ if !settings.preview => vec![menu_row],
        None if settings.space_preview => vec![menu_row],
        None => vec![hover_row, menu_row],
        Some(c) if settings.space_preview => vec![
            (trf!("滑鼠停在項目上＋按住{}", "Hover over an item + hold {}", c.inline_label().trim_end()), s(tr!("預覽滑鼠下的項目，放開就關閉；輕點一下讓預覽留著", "Preview the item under the mouse; release to close, or tap to keep it open"))),
            menu_row,
        ],
        Some(c) => {
            let k = c.inline_label();
            vec![
                hover_row,
                (trf!("按住{}", "Hold {}", k.trim_end()), s(tr!("放大預覽（懸停或選取的項目），放開就關閉；按住時方向鍵換下一個", "Enlarge the preview (the hovered or selected item); release to close. Arrow keys move to the next item while holding"))),
                (trf!("輕點{}", "Tap {}", k.trim_end()), trf!("放大預覽並留著，再按一次{}或 Esc 關閉", "Enlarge the preview and keep it open; press {} again or Esc to close", k)),
                menu_row,
            ]
        }
    };
    blocks.push(Block::Keys(preview_rows));
    blocks.push(Block::Section(s(tr!("滑鼠", "Mouse"))));
    blocks.push(Block::Keys(rows(&[
        (tr!("滑鼠側鍵", "Mouse side buttons"), tr!("上一頁／下一頁", "Back/forward")),
        (tr!("上一頁／下一頁按鈕按右鍵", "Right-click Back or Forward"), tr!("列出去過的資料夾，點了直接跳過去", "List the folders you've been to and jump straight to one")),
        (tr!("分頁上按中鍵", "Middle-click a tab"), tr!("關閉分頁", "Close the tab")),
        (tr!("資料夾上按中鍵", "Middle-click a folder"), tr!("在新分頁開啟並切過去（按住 Shift 時在背景開，不切過去）；清單、側欄與路徑列都可以", "Open it in a new tab and switch to it (hold Shift to open it in the background); works in the list, the sidebar and the path bar")),
        (tr!("拖曳側欄的標籤標題", "Drag a sidebar section heading"), tr!("調整「常用位置」「磁碟」與自訂標籤的順序", "Reorder Favorites, Drives and your own sections")),
        (tr!("拖曳分頁", "Drag a tab"), tr!("調整順序；雙欄時也可以拖到另一欄；拖到另一個 Stillfeather 視窗的分頁列就移過去（例如把獨立視窗的分頁拖回主視窗）；拖出視窗外放開就開新視窗。拖曳時游標旁的卡片說明放開會怎樣", "Reorder tabs; in dual-pane mode you can drag to the other pane; drop it on another Stillfeather window's tabs to move it there (for example, back from a separate window into the main window); drop it outside the window to open a new window. A card next to the pointer says what happens when you let go")),
        (tr!("拖曳空白處", "Drag in empty space"), tr!("框選多個項目（Ctrl 反轉、Shift 加入原本的選取）", "Select several items with a box (Ctrl inverts, Shift adds)")),
    ])));
    pages.push(Page { title: s(tr!("快速鍵", "Shortcuts")), glyph: glyph::KEYBOARD, blocks });

    // ---- 搜尋
    let syntax = feather_core::searchquery::syntax_rows().into_iter().map(|(k, d)| (k.to_string(), d.to_string())).collect();
    pages.push(Page {
        title: s(tr!("搜尋", "Search")),
        glyph: glyph::SEARCH,
        blocks: vec![
            Block::Text(s(tr!(
                "按 Ctrl+F 或右上角的放大鏡輸入檔名：打字時清單馬上只留下名稱符合的項目，按 Enter 才搜尋。搜尋框右邊的範圍按鈕（寫著目前的範圍，例如「含子資料夾 ▾」）決定搜尋哪裡：只搜這個資料夾、含子資料夾（預設），或整台電腦的本機與卸除式磁碟；已經有結果時換範圍會重新搜尋。只比對檔名，不讀取檔案內容；結果邊找邊出現，按 Esc 取消。看完結果要回到原本的資料夾：按搜尋框右邊的 ×、在搜尋框按 Esc，或清空搜尋框後按 Enter。搜尋結果多一欄「所在位置」，搜尋目前的資料夾時寫成從這個資料夾開始的相對位置，滑鼠停在格子上看完整路徑。",
                "Press Ctrl+F or the magnifier at the top right and type a file name: the list narrows to matching names as you type, and Enter starts a search. The scope button in the search box (it shows the current scope, such as “Subfolders ▾”) sets where to look: this folder only, including subfolders (the default), or every local and removable drive on the PC; changing it re-runs a search that's already showing. Only file names are matched, not contents. Results appear as they're found; press Esc to cancel. To go back to the folder afterwards, click the × in the search box, press Esc in the search box, or clear the box and press Enter. Search results get a Location column; when searching the current folder it shows the path from that folder, and hovering shows the full path."
            ))),
            Block::Section(s(tr!("最近搜尋", "Recent searches"))),
            Block::Text(s(tr!(
                "在搜尋框按 ↓ 列出最近 10 次搜尋，連篩選條件（類型、日期、大小）與範圍（整台電腦、含不含子資料夾）一起記；選一個就照樣再搜一次。最下面的「清除最近搜尋」可以清掉紀錄。搜尋框空著時的淡色提示會寫出這次搜尋的範圍，例如「在「下載」及子資料夾中搜尋…」。",
                "Press ↓ in the search box to list your last 10 searches, remembered with their filters (type, date, size) and scope (whole PC, with or without subfolders); pick one to run it again. “Clear recent searches” at the bottom clears the list. While the box is empty, its hint shows where the search will look, such as “Search “Downloads” and its subfolders…”."
            ))),
            Block::Section(s(tr!("篩選條件", "Filters"))),
            Block::Text(s(tr!(
                "篩選籤列可以只看資料夾、圖片、文件、影音或壓縮檔；後面的「日期」可選今天、昨天、本週、本月、今年或自訂範圍，「大小」可選小於 1 MB、1～100 MB、100 MB～1 GB、大於 1 GB 或自訂。選了的條件顯示在按鈕上，按 × 清除，底部狀態列的「清除篩選」一次清掉；篩選後沒有項目時，清單中間也有「清除篩選」按鈕。條件一改，現有的結果馬上跟著篩選，不必重新搜尋；有大小條件時不顯示資料夾。清單裡有標過狀態的項目時，「大小」後面多一個「狀態」。",
                "The filter row shows only folders, images, documents, media or archives. After it, “Date” offers today, yesterday, this week, this month, this year or a custom range, and “Size” offers under 1 MB, 1–100 MB, 100 MB–1 GB, over 1 GB or custom. A chosen condition shows on its button; click × to clear it, or “Clear filters” in the status bar to clear them all; when nothing matches, the empty list has a “Clear filters” button too. Changing a condition filters the current results right away, without searching again. Folders are hidden while a size condition is set. When something in the list has a status, a “Status” filter appears after “Size”."
            ))),
            Block::Text(s(tr!(
                "搜尋框空著也可以搜尋，只要選了篩選條件：例如在「下載」選「文件」「本週」後按 Enter，就列出這週的文件。只寫條件、不寫檔名也可以（例如 ext:pdf dm:thisweek）。",
                "You can search with an empty box as long as a filter is set: for example, in Downloads pick “Documents” and “This week”, then press Enter to list this week's documents. Conditions alone work too, with no name (for example ext:pdf dm:thisweek)."
            ))),
            Block::Section(s(tr!("搜尋語法", "Search syntax"))),
            Block::Text(s(tr!("在搜尋框輸入這些條件，可以和篩選籤一起用。冒號也可以用全形的「：」。", "Type these in the search box; they combine with the filters. A full-width colon works too."))),
            Block::Keys(syntax),
            Block::Section(s(tr!("排序", "Sorting"))),
            Block::Text(s(tr!(
                "搜尋結果預設依相關性排序：檔名（不算副檔名）完全相同的最前面，再來是開頭相同、在詞的開頭出現、中間有出現；同一級時路徑淺的、比較新的在前。結果邊找邊照順序插進去，選取和捲動位置不會跳。按欄位標題改依那一欄排序，「排序 › 相關性」換回來。",
                "Results are sorted by relevance: an exact name (ignoring the extension) first, then names that start with the word, have it at the start of a word, or contain it; within each group, shallower and newer items come first. New results slot into place as they arrive without moving your selection or scroll position. Click a column heading to sort by it; “Sort › Relevance” switches back."
            ))),
            Block::Section(s(tr!("限制", "Limits"))),
            Block::Bullets(vec![
                s(tr!("最多顯示 50,000 個結果。超過時會標示「未完整搜尋」，這時改篩選條件會帶著條件重新搜尋。", "Up to 50,000 results are shown. Beyond that the search is marked incomplete, and changing a filter searches again with the filter applied.")),
                s(tr!("不沿目錄連結（junction、符號連結）往下搜尋。", "Directory links (junctions, symbolic links) aren't followed.")),
                s(tr!("搜尋整台電腦時略過資源回收筒、System Volume Information 與 Windows\\WinSxS。", "Searching the whole PC skips the Recycle Bin, System Volume Information and Windows\\WinSxS.")),
                s(tr!("尚未提供索引搜尋：每次都直接掃描資料夾。", "There's no index yet: every search scans the folders directly.")),
            ]),
        ],
    });

    // ---- 快速預覽（按鍵照目前的快速鍵寫）
    let k = preview_key.map(|c| c.inline_label()).unwrap_or_default();
    let mode = if !settings.preview {
        s(tr!("快速預覽目前關閉（設定 › 預覽視窗）。右鍵選單的「快速預覽」照樣可以用。", "Quick preview is off (Settings › Preview). “Quick preview” in the right-click menu still works."))
    } else if settings.space_preview {
        match preview_key {
            Some(_) => trf!("目前是按鍵預覽：滑鼠停在項目上、按住{k}就預覽，放開就關閉。", "Preview with a key is on: hover over an item and hold {k} to preview it; release to close."),
            None => s(tr!("目前是按鍵預覽，但快速預覽沒有快速鍵：到 設定 › 快速鍵 設一個。", "Preview with a key is on, but quick preview has no key: set one in Settings › Shortcuts.")),
        }
    } else {
        match preview_key {
            Some(_) => trf!("目前是懸停預覽：滑鼠停在項目上約半秒，旁邊就出現預覽，移開就關閉；按住{k}放大到視窗中央，按住時方向鍵換下一個。", "Hover preview is on: rest the mouse on an item for about half a second to see a preview beside it; move away to close. Hold {k} to enlarge it to the middle of the window, and use the arrow keys to move to the next item while holding."),
            None => s(tr!("目前是懸停預覽：滑鼠停在項目上約半秒，旁邊就出現預覽，移開就關閉。", "Hover preview is on: rest the mouse on an item for about half a second to see a preview beside it; move away to close.")),
        }
    };
    let mut about = vec![Block::Text(mode)];
    about.push(Block::Text(match preview_key {
        Some(c) => trf!(
            "在設定 › 預覽視窗可以換成「按鍵預覽」（只有按住{k}才預覽），或取消「啟用快速預覽」。右鍵選單的「快速預覽」在畫面中間開啟並維持開著，按{}或 Esc 關閉。預覽的按鍵可以在 設定 › 快速鍵 改。",
            "In Settings › Preview you can switch to “Preview with a key” (preview only while holding {k}) or turn quick preview off. “Quick preview” in the right-click menu opens in the middle of the window and stays open until you press {} or Esc. Change the preview key in Settings › Shortcuts.",
            c.inline_label()
        ),
        None => s(tr!(
            "在設定 › 預覽視窗可以換成「按鍵預覽」，或取消「啟用快速預覽」。右鍵選單的「快速預覽」在畫面中間開啟並維持開著，按 Esc 關閉。預覽的按鍵可以在 設定 › 快速鍵 設定。",
            "In Settings › Preview you can switch to “Preview with a key” or turn quick preview off. “Quick preview” in the right-click menu opens in the middle of the window and stays open until you press Esc. Set the preview key in Settings › Shortcuts."
        )),
    }));
    // 預設上一層是雙擊空白鍵：和預覽同一個鍵，說明兩者怎麼分
    if keymap.lookup_double(feather_core::keymap::vk::SPACE, false, true) == Some(feather_core::keymap::Cmd::Up) {
        about.push(Block::Note(s(tr!(
            "快速連按兩下空白鍵是「上一層」：第一下照常開預覽，第二下關掉預覽、回上一層。改名、搜尋框與打字跳到項目時不會觸發；不想要的話在 設定 › 快速鍵 把「上一層」改掉。",
            "Pressing Space twice quickly goes up a level: the first press previews as usual, the second closes the preview and goes up. It doesn't happen while renaming, in the search box or while typing to jump to an item; to turn it off, change “Up one level” in Settings › Shortcuts."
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
                "Press the “Preview pane” button at the top right, or {k}, to keep the selected item's contents and details to the right of the list; in dual-pane mode it follows the active pane. Drag its left edge to resize it, and pick the details to show in Settings › Preview."
            )
        }
        None => s(tr!(
            "按右上角的「預覽窗格」按鈕，清單右邊就固定顯示選取項目的內容和資訊，雙欄時跟著作用中那一欄。拖左邊的分隔線調整寬度；要顯示哪些資訊在 設定 › 預覽視窗 勾選。",
            "Press the “Preview pane” button at the top right to keep the selected item's contents and details to the right of the list; in dual-pane mode it follows the active pane. Drag its left edge to resize it, and pick the details to show in Settings › Preview."
        )),
    };
    pages.push(Page {
        title: s(tr!("快速預覽", "Quick preview")),
        glyph: glyph::PREVIEW,
        blocks: about.into_iter().chain([
            Block::Section(s(tr!("預覽窗格", "Preview pane"))),
            Block::Text(pane_text),
            Block::Keys(rows(&[
                (tr!("Ctrl＋滾輪", "Ctrl + wheel"), tr!("放大、縮小內容（Ctrl＋Alt＋滾輪也可以）", "Zoom in and out (Ctrl + Alt + wheel works too)")),
                (tr!("拖曳", "Drag"), tr!("移動放大後的圖片", "Move around a zoomed image")),
                (tr!("Shift＋滾輪", "Shift + wheel"), tr!("左右捲動放大的文字和表格", "Scroll zoomed text and tables sideways")),
                (tr!("點兩下", "Double-click"), tr!("回到原本大小", "Back to the original size")),
            ])),
            Block::Note(s(tr!(
                "電腦上裝有 Windows 預覽元件時（例如 Office、內建的 PDF 元件），窗格裡的 PDF、Word、Excel、PowerPoint 等照原本版面顯示，沒有時改用簡易預覽。從網路下載的檔案和檔案總管一樣只做簡易預覽：在檔案的「內容」勾「解除封鎖」，或到 設定 › 預覽視窗 開啟「網路下載的檔案也用完整預覽」。",
                "When Windows has a preview component for the file (from Office, or the built-in PDF one, for example), the pane shows PDF, Word, Excel, PowerPoint and similar files with their real layout; otherwise it shows the simple preview. As in File Explorer, files downloaded from the internet get the simple preview: tick Unblock in the file's Properties, or turn on “Full preview for downloaded files” in Settings › Preview."
            ))),
            Block::Section(s(tr!("可以預覽的檔案", "What can be previewed"))),
            Block::Keys(rows(&[
                (tr!("圖片", "Images"), tr!("常見格式都可以；WebP、HEIC 等只要系統裝有解碼器也可以", "Common formats; WebP, HEIC and others when Windows has the codec")),
                (tr!("影片", "Video"), tr!("縮圖、解析度與長度", "Thumbnail, resolution and length")),
                ("PDF", tr!("快速預覽顯示第一頁與總頁數；預覽窗格可以整份翻閱", "Quick preview shows the first page and page count; the preview pane pages through the whole file")),
                (tr!("文字與程式碼", "Text and code"), tr!("自動判斷 UTF-8、UTF-16 或 Big5，附行號，二十多種語言有語法上色", "Detects UTF-8, UTF-16 or Big5, with line numbers and syntax highlighting for 20+ languages")),
                (tr!("Office 文件", "Office files"), tr!("Word、Excel、PowerPoint、OpenDocument：不需要安裝 Office，直接讀出段落、標題、清單、投影片與表格", "Word, Excel, PowerPoint, OpenDocument: no Office needed; paragraphs, headings, lists, slides and tables are read directly")),
                ("CSV／TSV", tr!("以表格顯示", "Shown as a table")),
            ])),
            Block::Note(s(tr!(
                "簡易預覽只讀取文字與表格，不會執行巨集或任何內嵌內容。雲端尚未下載的檔案不會因為預覽而被下載。",
                "The simple preview only reads text and tables; macros and embedded content are never run. Cloud files that aren't downloaded yet won't be downloaded just to preview them."
            ))),
        ]).collect(),
    });

    // ---- 檔案與資料夾
    pages.push(Page {
        title: s(tr!("檔案與資料夾", "Files and folders")),
        glyph: glyph::FOLDER,
        blocks: vec![
            Block::Section(s(tr!("拖放", "Drag and drop"))),
            Block::Text(s(tr!(
                "檔案與資料夾可以直接拖到資料夾、另一欄、側欄的資料夾或磁碟。規則和檔案總管一樣：同一個磁碟移動、不同磁碟複製；按住 Ctrl 複製、Shift 移動、Alt 建立捷徑，用右鍵拖曳，放開時出現選單：複製、移動、建立捷徑，以及 7-Zip、WinRAR 等壓縮程式的解壓縮選項（拖到原本資料夾的空白處也可以）。拖到分頁上停一下就切換到那個分頁。拖到資料夾的捷徑上，就放進它指向的資料夾。把資料夾拖到側欄的「常用位置」或自訂標籤的標題，就會釘選在那個標籤裡。",
                "Drag files and folders onto a folder, the other pane, or a folder or drive in the sidebar. The rules match File Explorer: the same drive moves, another drive copies; hold Ctrl to copy, Shift to move or Alt to create a shortcut, or drag with the right button for a menu to copy, move or create shortcuts, plus the extract commands of 7-Zip, WinRAR and other archivers (it works in the same folder's empty space too). Pause over a tab to switch to it. Dropping onto a shortcut to a folder puts the files in that folder. Drag a folder onto the sidebar's “Favorites” heading, or one of your own section headings, to pin it there."
            ))),
            Block::Section(s(tr!("側欄的標籤", "Sidebar sections"))),
            Block::Bullets(vec![
                s(tr!("在側欄的空白處或標籤的標題按右鍵，選「新增標籤…」，就多一個和「常用位置」「磁碟」同一層的標籤（例如「工作」「照片」）。", "Right-click empty space in the sidebar or a section heading and choose “New section…” to add a section alongside Favorites and Drives (for example Work or Photos).")),
                s(tr!("把資料夾拖到標籤的標題上就放進那個標籤；已經釘選的資料夾按右鍵「移到其他標籤…」可以換位置。", "Drag a folder onto a section heading to add it there; right-click a pinned folder and choose “Move to another section…” to move it.")),
                s(tr!("在側欄裡直接拖曳：釘選的資料夾拖到同一個標籤的其他位置就換順序，拖到別的標籤就移過去；沒釘選的資料夾（子資料夾、磁碟）拖到標籤裡就釘選在那裡。放開的位置有一條線標示；按 Esc 取消。在側欄裡只改釘選，不會搬動資料夾；拖出側欄就和在清單裡拖曳一樣，可以把資料夾複製或移動到清單、檔案總管、桌面或其他程式，拖回側欄又變回調整釘選。", "Drag within the sidebar: drag a pinned folder to another spot in its section to reorder it, or into another section to move it; drag any other folder (a subfolder or drive) into a section to pin it there. A line shows where it will go; press Esc to cancel. Within the sidebar only the pins change; no folder is moved. Drag outside the sidebar and it works like dragging from the file list: copy or move the folder into the list, File Explorer, the desktop or another program. Drag back into the sidebar to go back to arranging pins.")),
                s(tr!("把一個釘選的資料夾拖到另一個釘選的正中間（那一列出現框線和「＋組成標籤」），放開後取個名字，兩個就放進一個新標籤。", "Drag a pinned folder onto the middle of another pin (the row is outlined and shows “+ New section”), let go and name it: both move into a new section.")),
                s(tr!("使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive 預設釘選在「常用位置」，和自己釘選的一樣可以排序、移走或取消釘選。", "User, Desktop, Documents, Downloads, Pictures, Music, Videos and OneDrive are pinned to Favorites by default; you can reorder, move or unpin them like your own pins.")),
                s(tr!("點標籤的標題收起或展開（下次開啟時照樣）；收起來時標題後面有「›」。", "Click a section heading to collapse or expand it (it stays that way next time); a collapsed section shows “›” after its name.")),
                s(tr!("按住標籤的標題上下拖曳可以調整順序（常用位置與磁碟也可以），也可以在標題按右鍵選「往上移」「往下移」。", "Drag a section heading up or down to reorder it (Favorites and Drives too), or right-click it and choose “Move up” or “Move down”.")),
                s(tr!("自訂標籤可以重新命名、刪除；刪除時裡面的資料夾移回「常用位置」，資料夾本身不會刪除。", "Your own sections can be renamed or deleted; deleting one moves its folders back to Favorites, and the folders themselves aren't deleted.")),
                s(tr!("「常用位置」最前面的「最近使用的檔案」列出 Windows 記下的、任何程式最近開過的檔案（由新到舊，最多 150 個；刪掉、搬走的不列出）。", "“Recent files” at the top of Favorites lists the files any program opened lately, as Windows records them (newest first, up to 150; deleted or moved files are left out).")),
                s(tr!("磁碟下面的細條是用量，右邊寫剩多少空間，剩不到一成時變紅色。選取一個資料夾時，狀態列顯示它的大小；打開「檢視 › 顯示 › 資料夾大小」，詳細資料檢視的「大小」欄也會寫。", "The thin bar under each drive shows how full it is, with the free space beside it; it turns red below 10%. Select a folder to see its size in the status bar, or turn on View › Show › Folder sizes to list sizes in the Size column of Details view.")),
            ]),
            Block::Section(s(tr!("備註", "Notes"))),
            Block::Text(s(tr!(
                "在檔案或資料夾上按右鍵「新增備註…」寫一段自己看的說明（路徑只能用英文的檔案，也可以用中文寫它是什麼）；已經有的按「編輯備註…」，清空就拿掉，選多個時寫同一則。備註顯示在「備註」欄、並排與內容檢視的名稱下面和狀態列。它只記在 Stillfeather 裡，不改檔名和檔案內容；在 Stillfeather 裡改名、搬移、複製、刪除再復原時跟著走，用其他程式改的就跟不上（同時標了狀態的項目例外）。",
                "Right-click a file or folder and choose “Add note…” to write a note for yourself (handy when a path has to be in English). “Edit note…” changes it, clearing it removes it, and with several items selected they all get the same note. Notes show in the Notes column, under names in Tiles and Content views and in the status bar. They're kept only in Stillfeather, without touching the file's name or contents, and follow the file when you rename, move, copy, or delete and undo it in Stillfeather; changes made by other programs aren't followed (unless the item also has a status)."
            ))),
            Block::Section(s(tr!("狀態與到期日", "Status and due dates"))),
            Block::Text(s(tr!(
                "在檔案或資料夾上按右鍵「狀態」，標成進行中、等待中、未開始或完成；「到期日…」另外設一個日期（還沒標過的會一起標成進行中），「清除狀態」兩個都拿掉，可以一次選多個。清單裡有標過的項目時，詳細資料檢視才多出「狀態」「到期」兩欄（設定 › 清單欄位 可以關），到期寫日期、「今天」「明天」或紅字「逾期 3 天」（完成的不算逾期）。可以依狀態、到期日排序（沒有的排最後），或用清單上方的「狀態」只看未完成、逾期或某一種狀態；並排、內容檢視寫在名稱下面，狀態列和預覽窗格也看得到，圖示檢視不顯示。它只記在 Stillfeather 裡，不改檔名和檔案內容；在 Stillfeather 裡改名、搬移、刪除再復原時跟著走（複製出來的沒有）。本機 NTFS、ReFS 磁碟上，用其他程式改名或搬到同一顆磁碟的別處也找得回來；搬到別的磁碟、FAT／exFAT 或網路位置就跟不上。",
                "Right-click a file or folder and choose “Status” to mark it In progress, Waiting, Not started or Done. “Due date…” adds a date (anything not marked yet becomes In progress) and “Clear status” removes both; they work on several items at once. Lists with something marked get Status and Due columns in Details view (turn them off in Settings › List columns). Due shows the date, Today, Tomorrow or, in red, “3 days overdue” (Done items are never overdue). Sort by status or due date (items without come last), or use “Status” above the list to show what's not done, overdue or in one state. Tiles and Content views show it under names, as do the status bar and preview pane; icon views don't. It's kept only in Stillfeather, without touching the file's name or contents, and follows the file when you rename, move, or delete and undo it in Stillfeather (copies don't get it). On local NTFS and ReFS drives it also follows renames and moves made by other programs, as long as the file stays on the same drive; not to other drives, FAT/exFAT or network places."
            ))),
            Block::Section(s(tr!("批次重新命名", "Renaming several items"))),
            Block::Bullets(vec![
                s(tr!("一次改一個時，打好名稱按 Tab 直接改下一個（Shift+Tab 改上一個）。", "When renaming one by one, press Tab to go on to the next item (Shift+Tab for the previous one).")),
                s(tr!("選多個項目按 F2（或右鍵「批次重新命名…」）：可以尋找取代（區分大小寫、連副檔名一起改），也可以在名稱前面或後面加上編號（起始數字、位數、分隔字）。", "Select several items and press F2 (or right-click › Rename all…): find and replace text (optionally matching case or including the extension), and add numbers before or after the name (start, digits, separator).")),
                s(tr!("尋找留空、「取代為」有寫時，整個名稱（不含副檔名）換成那段文字，通常再加上編號，例如「旅行_01.jpg」「旅行_02.jpg」。", "Leave Find empty and fill in Replace with to replace the whole name (not the extension), usually with numbers added, such as Trip_01.jpg, Trip_02.jpg.")),
                s(tr!("下面即時列出改名前後的對照；名稱無效、互相重複或和資料夾裡其他項目同名的以橘色標出，不會改名。編號照清單上的順序。", "The list below shows the names before and after as you type; names that are invalid, repeated or already used in the folder are shown in orange and won't be renamed. Numbers follow the order in the list.")),
                s(tr!("按一次 Ctrl+Z 就全部改回來。", "Press Ctrl+Z once to undo the whole batch.")),
            ]),
            Block::Section(s(tr!("用裡面的檔名命名", "Naming folders from their files"))),
            Block::Text(s(tr!(
                "選的都是資料夾時，按右鍵「用裡面的檔名命名」：用裡面檔案名稱的共同部分當資料夾名稱，例如「春日咖啡_菜單.ai」「春日咖啡_報價.xlsx」得到「春日咖啡」。版本、複製記號和相機、截圖自動取的名稱不算；一個檔案都沒有時看子資料夾。選一個資料夾直接進入改名、名稱先填好，按 Enter 或點別的地方就改好，按 Esc 不改；選多個先看對照表，新名稱可以改（F2 或點兩下），按一次 Ctrl+Z 全部改回來。只看名稱、不打開檔案。",
                "With only folders selected, right-click › Name from files inside names each folder after what the file names in it have in common: SpringCafe_menu.ai and SpringCafe_quote.xlsx give SpringCafe. Version and copy markers and camera or screenshot names don't count, and subfolders are used when there are no files. With one folder the name is filled in: press Enter or click elsewhere to apply it, or Esc to keep the old name. With several you get a table first where new names can be edited (F2 or double-click), and one Ctrl+Z undoes it all. Only names are read; files aren't opened."
            ))),
            Block::Section(s(tr!("刪除與復原", "Delete and undo"))),
            Block::Bullets(vec![
                s(tr!("Delete 送到資源回收筒；要不要先確認照 Windows 資源回收筒「內容」裡的設定。", "Delete sends items to the Recycle Bin; whether it asks first follows the Recycle Bin's own setting in Windows.")),
                s(tr!("Shift+Delete 永久刪除，一定先確認，無法復原。", "Shift+Delete deletes permanently; it always asks first and can't be undone.")),
                s(tr!("側欄的「資源回收筒」列出刪除的項目：按右鍵（或在預覽視窗）按「還原」放回原處，原位置已經有同名項目時不覆蓋；右鍵也可以開啟原始位置。", "Recycle Bin in the sidebar lists deleted items: right-click (or use the preview) and choose Restore to put them back; an existing item of the same name is never overwritten. The menu can also open the original location.")),
                s(tr!("回收筒裡按 Delete 永久刪除選取的項目；「清空回收筒」（或在側欄按右鍵）全部刪掉。兩個都一定先確認。", "In the Recycle Bin, Delete removes the selected items for good; Empty bin (or right-click it in the sidebar) removes everything. Both always ask first.")),
                s(tr!("Ctrl+Z 復原最近 30 個操作：重新命名、移動、刪除，以及剛新增的資料夾和檔案（還沒動過的直接刪掉）；原位置已經有同名檔案時不會覆蓋它。", "Ctrl+Z undoes your last 30 operations: renames, moves, deletes and newly created folders and files (removed only if still untouched); it never overwrites a file of the same name.")),
                s(tr!("右鍵「移到新資料夾…」把選取的項目搬進一個新資料夾並直接改名（檔名有共同部分時先幫你填好）；按一次 Ctrl+Z 全部搬回原處、刪掉那個資料夾。", "Right-click › Move to new folder… puts the selected items in a new folder and lets you name it (filled in from what their names have in common); one Ctrl+Z moves them all back and removes the folder.")),
            ]),
            Block::Section(s(tr!("正在使用中的檔案", "Files in use"))),
            Block::Text(s(tr!(
                "刪除、搬移或重新命名時，要是有檔案被其他程式開著、擋住了，Stillfeather 會列出是哪些程式（用 Windows 內建的 Restart Manager 查）。勾選要結束的程式按「結束勾選的程式」（會先再問一次，像登出時一樣請程式自己關，還沒存的內容程式可能先問你），或在程式裡關掉檔案後按「重試」；只有一個程式時可以「切換到」它。處理好幾個項目時可以按「略過」：被佔用的項目都不處理，其他照常。選到資料夾時會檢查裡面的檔案（最多 600 個）。Stillfeather 自己的快速預覽開著那個檔案時，會先關掉預覽再試。桌面上刪除、搬移時 Windows 跳出的「檔案使用中」，Stillfeather 也會在上面列出是哪些程式（設定 › Windows 整合可以關掉）。",
                "When a delete, move or rename is blocked because another program has a file open, Stillfeather lists the programs (using Windows' built-in Restart Manager). Tick the ones to close and choose “Close ticked programs” (you're asked first; each is asked to close as at sign-out, so it may offer to save), or close the files yourself and choose Try again; with a single program you can switch to it. With several items, Skip leaves every item in use alone and handles the rest. For folders, the files inside are checked (up to 600). If Stillfeather's own quick preview has the file open, the preview closes first. When Windows shows its own “File In Use” for a delete or move on the desktop, Stillfeather lists the programs on top of it too (turn this off in Settings › Windows integration)."
            ))),
            Block::Section(s(tr!("把剪貼簿貼成檔案", "Pasting the clipboard as a file"))),
            Block::Text(s(tr!(
                "剪貼簿裡沒有檔案、但有圖片或文字時，按 Ctrl+V（或「貼上」）直接存成檔案，存好就進入改名：圖片存成「螢幕擷取畫面 2026-12-06 160212.png」（用 Win+Shift+S 截圖後直接貼進資料夾），一個網址存成網際網路捷徑（.url，雙擊用瀏覽器開啟），其他文字存成 .txt（UTF-8）。Word、Excel 複製的文字會附一張圖，這時存成文字。",
                "When the clipboard has a picture or text instead of files, Ctrl+V (or Paste) saves it as a file and lets you name it: a picture becomes “Screenshot 2026-12-06 160212.png” (take one with Win+Shift+S and paste it right into a folder), a single web address becomes an internet shortcut (.url, opens in your browser), and other text becomes a .txt file (UTF-8). Text copied from Word or Excel also carries a picture; it's saved as text."
            ))),
            Block::Section(s(tr!("路徑與網路位置", "Paths and network locations"))),
            Block::Text(s(tr!(
                "按路徑列的任何一層直接前往，按每一層右邊的箭頭列出那一層的子資料夾，按右鍵可以複製那一層的路徑（分頁按右鍵也有「複製路徑」）。Ctrl+E 改成輸入框，可以輸入完整路徑、相對路徑（..、子資料夾名稱）或檔案路徑（開啟所在資料夾並選取它）。輸入 \\\\電腦名稱 列出那台電腦或 NAS 分享的資料夾，需要帳號密碼時會跳出 Windows 的登入視窗。",
                "Click any part of the path bar to go there, or the arrow beside it to list its subfolders. Right-click a part to copy its path (tabs have “Copy path” in their right-click menu too). Ctrl+E turns it into a text box for a full path, a relative path (.., a subfolder name) or a file path (opens its folder and selects it). Type \\\\computer-name to list what that PC or NAS shares; Windows asks for a user name and password when needed."
            ))),
            Block::Text(s(tr!(
                "按 Ctrl+P 快速前往：打幾個字就列出最近去過或釘選的資料夾，↑↓ 選、Enter 前往（Ctrl+Enter 開在新分頁）。在路徑框打路徑時，下面列出符合的子資料夾，Tab 補上；~ 代表使用者資料夾。",
                "Ctrl+P is Quick go: type a few letters to list recent and pinned folders, pick with ↑↓ and press Enter (Ctrl+Enter opens a new tab). While typing a path, matching subfolders are listed below and Tab completes; ~ means your user folder."
            ))),
            Block::Text(s(tr!(
                "按 Shift+Enter 只開啟所在的資料夾並選取那個項目，不執行：貼上程式、捷徑的路徑只是想找到它時用。",
                "Press Shift+Enter to only open the containing folder and select the item without running it: handy when you paste the path of a program or shortcut just to find it."
            ))),
            Block::Text(s(tr!(
                "路徑列也可以像 Win+R 一樣執行：程式、批次檔、捷徑（.exe、.bat、.cmd、.lnk…）直接執行；不含路徑的指令（cmd、notepad、cmd /k dir）和網址交給 Windows 執行，工作資料夾是目前的資料夾（在這裡輸入 cmd 就在這裡開命令提示字元）。shell:startup、shell:downloads 這類位置會解析後開啟，控制台等不在檔案系統裡的位置交給 Windows 開。",
                "The path bar can also run things like Win+R: programs, batch files and shortcuts (.exe, .bat, .cmd, .lnk…) run directly; commands without a path (cmd, notepad, cmd /k dir) and web addresses are handed to Windows, starting in the current folder (type cmd to open a command prompt right here). Locations such as shell:startup or shell:downloads are resolved and opened; ones outside the file system, such as Control Panel, open in Windows."
            ))),
            Block::Section(s(tr!("右鍵選單", "Right-click menu"))),
            Block::Text(s(tr!(
                "除了 Stillfeather 自己的命令，也有已安裝程式加入的項目（在終端中開啟、7-Zip、Git、傳送到…），預設全部直接列出。資料夾、空白處或側欄按右鍵可以在那裡開啟 PowerShell 視窗。",
                "Besides Stillfeather's own commands, the menu includes items added by installed programs (Open in Terminal, 7-Zip, Git, Send to…), all listed right away by default. Right-click a folder, empty space or the sidebar to open a PowerShell window there."
            ))),
            Block::Text(s(tr!(
                "想要短一點的選單：在 設定 › 右鍵選單 打開「使用精簡右鍵選單」，只顯示勾選的項目（常用的先勾好，其他程式加的項目也能勾），最下面的「顯示其他選項」打開完整選單；按住 Shift 再按右鍵直接開完整的。",
                "For a shorter menu, turn on “Use the compact right-click menu” in Settings › Right-click menu: it shows only the items you check (common ones are checked to start with, and items from other programs can be checked too), “Show more options” at the bottom opens the full menu, and Shift + right-click opens the full menu directly."
            ))),
            Block::Section(s(tr!("換電腦與從檔案總管搬過來", "Moving to another PC or from File Explorer"))),
            Block::Bullets(vec![
                s(tr!("設定 › 匯入與匯出 的「匯出設定…」把設定、側欄的釘選和標籤、資料夾的檢視方式、備註、狀態、側欄圖片存成一個檔案；在另一台電腦「匯入設定…」就照樣能用，桌面、文件、下載這些位置會自動換成那台電腦的。匯入前的設定另外存成 before-import.json。「Windows 整合」的選項要在那台電腦自己開。", "Settings › Import & export › Export settings… saves your settings, sidebar pins and sections, folder views, notes, statuses and sidebar picture to one file; Import settings… on another PC brings them back, with Desktop, Documents, Downloads and similar folders matched to that PC. Your settings from before the import are kept in before-import.json. Turn on the Windows integration options there yourself.")),
                s(tr!("同一頁的「複製檔案總管的釘選資料夾」把檔案總管側欄釘選的資料夾加進「常用位置」，已經有的略過；檔案總管不會改變。", "“Copy File Explorer's pins” on the same page adds the folders pinned in File Explorer to Favorites, skipping ones you already have; File Explorer isn't changed.")),
            ]),
        ],
    });

    // ---- 檢視與版面
    let collapse = match keymap.combos(feather_core::keymap::Cmd::ToggleSidebar).first() {
        Some(key) => trf!("按側欄右緣的小箭頭（或 {}）把側欄收成只剩圖示的窄欄，再按一次展開。", "The small arrow on the sidebar's right edge (or {}) collapses the sidebar to a narrow column of icons, and expands it again.", key.display_label()),
        None => tr!("按側欄右緣的小箭頭把側欄收成只剩圖示的窄欄，再按一次展開。", "The small arrow on the sidebar's right edge collapses the sidebar to a narrow column of icons, and expands it again.").to_string(),
    };
    pages.push(Page {
        title: s(tr!("檢視與版面", "View and layout")),
        glyph: glyph::VIEW_DETAILS,
        blocks: vec![
            Block::Text(s(tr!(
                "標題右側的「排序」「檢視」可以換排序方式與檢視模式。兩者都記在各個資料夾（「下載」預設最新的在最上面），「檢視 › 套用到所有資料夾」可以把檢視統一。詳細資料的名稱欄可以拉寬，「檢視 › 名稱欄回到自動寬度」改回來；要顯示哪些欄在 設定 › 清單欄位 選。顯示隱藏的項目、副檔名與精簡檢視在「檢視 › 顯示」，是整體設定，會一直記住。加密軟體、OneDrive 等加在圖示上的小標記和檔案總管一樣顯示，Windows 加密（EFS）的檔案右上角有鎖頭；設定 › 檔案瀏覽 的「顯示加密等圖示標記」可以關掉。",
                "Use “Sort” and “View” to the right of the title to change the sort order and view. Each folder remembers both (Downloads starts with the newest on top); “View › Apply to all folders” makes the views all the same. Drag the Name column wider in Details view; “View › Reset name column width” undoes it, and Settings › List columns chooses which columns show. Hidden items, file name extensions and compact view are under “View › Show”; they apply everywhere and are always remembered. Marks that encryption software, OneDrive and others put on icons show as in File Explorer, and Windows-encrypted (EFS) files get a lock at the top right; “Lock & sync marks” in Settings › Browsing turns this off."
            ))),
            Block::Text(s(tr!(
                "「檢視 › 文字大小」（或設定 › 文字與語言）可以把檔名、欄位、側欄、分頁、路徑列、篩選籤、選單與對話方塊的字放大到 150%。檔案清單上方那一排按鈕（新增資料夾、剪下、複製…排序、檢視）的圖示另外在 設定 › 檔案瀏覽 的「工具列圖示大小」放大到 175%；檔案、資料夾、分頁與側欄的右鍵選單在 設定 › 右鍵選單 的「右鍵選單大小」放大到 150%。",
                "“View › Text size” (or Settings › Text & language) enlarges file names, columns, the sidebar, tabs, the path bar, filters, menus and dialogs up to 150%. The row of buttons above the file list (New folder, Cut, Copy… Sort, View) has its own “Toolbar icon size” in Settings › Browsing, up to 175%, and right-click menus have “Right-click menu size” in Settings › Right-click menu, up to 150%."
            ))),
            Block::Text(s(tr!(
                "設定裡點選主題、文字大小等，主視窗會先換成那個樣子給你看，按「儲存」才記下來，按「取消」改回去。設定 › 個人化 › 主題與顏色 的「圖示樣式」可以把側欄、分頁和「本機」頁的資料夾與磁碟圖示換成 Windows 的。「自訂顏色（進階）」按「選色…」用色盤挑顏色：焦點在色盤或色相條上時方向鍵一次動一格（按住 Shift 一次 10 格），也可以直接打色碼或 R G B、H S V。設定 › 個人化 › 左上角圖示 可以把左上角的圖示換成自己的圖片、調整大小或稍微移動位置，只拿掉「Stillfeather」字樣，或連名稱一起不顯示（資料夾樹往上補滿，說明按鈕移到右上角）。",
                "Settings show their effect in the main window as you click (themes, text size and more); Save keeps them and Cancel puts things back. Settings › Personalization › Theme & colors › Icon style switches the folder and drive icons in the sidebar, tabs and This PC to Windows’ own. Under Custom colors on the same page, press “Pick…” to choose from a color area: with the area or hue bar focused, arrow keys move one step (hold Shift for 10), or type a hex code or R G B / H S V values. Settings › Personalization › Top-left logo replaces the logo at the top left with your own picture, resizes or nudges it, hides just the “Stillfeather” name, or hides the logo and name (the folder tree moves up and Help moves to the top right)."
            ))),
            Block::Text(s(tr!(
                "清單和側欄的捲軸平常不顯示：捲動時，或滑鼠移到右緣時，才出現一條細線，按著可以拖。Windows 打開「一律顯示捲軸」時一直顯示。",
                "The list and sidebar scrollbars stay out of the way: a thin line appears while you scroll or point at the right edge, and you can drag it. It stays visible if Windows is set to always show scrollbars."
            ))),
            Block::Section(s(tr!("拍攝日期、尺寸、長度", "Date taken, dimensions and length"))),
            Block::Text(s(tr!(
                "相片資料夾（圖片與影片佔一半以上）的詳細資料多出「拍攝日期」「尺寸」，有影片或音樂時還有「長度」，資料跟 Windows 要（和檔案總管的同名欄位相同），在背景慢慢補上。手機或相機匯入的相片，修改日期常常不準，「排序 › 拍攝日期」或按欄位標題就能依拍攝的時間排；其他資料夾也可以在「排序 › 更多選項」選。影片沒有拍攝日期時用「媒體建立日期」。搜尋可以加 taken: 條件，例如 taken:2024-07。",
                "In photo folders (at least half images and videos), Details view adds Date taken and Dimensions, plus Length when there are videos or music. The values come from Windows (the same as File Explorer's columns) and fill in gradually in the background. Photos imported from phones and cameras often have the wrong modified date, so use Sort › Date taken (or click the column heading) to sort by when they were taken; other folders have it under Sort › More options. Videos without a date taken use their media created date. Searches can use taken:, such as taken:2024-07."
            ))),
            Block::Section(s(tr!("收合功能列", "Collapsing the toolbar"))),
            Block::Text(s(tr!(
                "檔案清單上方那一排（篩選籤和新增資料夾、剪下、複製…排序、檢視）下緣中間有個小箭頭，按一下收起來、清單多出一些空間，再按一次展開；下次開啟時照舊。收起來時用到的篩選仍寫在底部狀態列，可以在那裡清除。",
                "The small arrow under the row above the file list (filters, New folder, Cut, Copy… Sort, View) hides it to give the list more room; press it again to bring it back. Stillfeather remembers it. Filters that are still applied stay listed in the status bar, where you can clear them."
            ))),
            Block::Section(s(tr!("收合側欄", "Collapsing the sidebar"))),
            Block::Text(collapse),
            Block::Text(s(tr!(
                "收合時滑鼠停在圖示上看名稱（磁碟還有剩餘空間），點選、右鍵與拖放照舊。圖示大小在 設定 › 側欄 調整；下次開啟時照上次收合或展開。",
                "While collapsed, hover an icon to see its name (and the free space of a drive); clicking, right-clicking and drag-and-drop work as before. Change the icon size in Settings › Sidebar; Stillfeather opens the sidebar the way you left it."
            ))),
            Block::Text(s(tr!(
                "側欄變窄時磁碟名稱優先，剩餘空間放不下就先省掉「剩」，再窄就只留名稱和用量條。不想看容量，可以在 設定 › 側欄 關掉「側欄顯示磁碟容量」，磁碟照樣列出。覺得箭頭和縮排太佔位置，在同一頁打開「側欄緊湊排列」。",
                "In a narrow sidebar the drive name comes first: the free space is shortened, then left out, keeping the usage bar. To hide the free space and the bar, turn off “Show drive space in the sidebar” in Settings › Sidebar; the drives stay listed. If the arrows and indents take too much room, turn on “Compact sidebar” on the same page."
            ))),
            Block::Section(s(tr!("「本機」：所有磁碟", "This PC: all drives"))),
            Block::Text(s(tr!(
                "側欄的磁碟和手機排在「本機」底下，按它前面的箭頭收起或展開，下次開啟時照舊。「本機」頁列出所有磁碟和剩餘空間：點兩下（或按 Enter）開啟，按中鍵開在新分頁，按右鍵有內容等命令。在磁碟根目錄按往上一層、或在路徑框輸入「本機」也會到這裡。設定 › 起始畫面 的起始資料夾也可以選「本機」。",
                "In the sidebar, drives and phones sit under “This PC”; its arrow hides or shows them, and Stillfeather remembers which. The This PC page lists every drive with its free space: double-click (or press Enter) to open one, middle-click to open it in a new tab, right-click for Properties and more. Going up from a drive's root or typing “This PC” in the path box also gets you there, and it can be your start folder (Settings › On startup)."
            ))),
            Block::Section(s(tr!("手機與相機", "Phones and cameras"))),
            Block::Text(s(tr!(
                "用 USB 接上手機（解鎖後在手機上把 USB 用途選「傳輸檔案」），它會出現在側欄「磁碟」和「本機」頁，可以像一般資料夾一樣瀏覽、拖放、複製貼上、改名、刪除和新增資料夾。打開手機裡的檔案會先複製到電腦；手機裡不能搜尋子資料夾、預覽、寫備註、標狀態或釘選，刪除的檔案不會進資源回收筒。",
                "Plug in a phone with USB (unlock it and set USB to “File transfer” on the phone) and it appears under Drives in the sidebar and on This PC, where you can browse, drag and drop, copy and paste, rename, delete and make folders as usual. Opening a file on it copies it to your PC first; folder search, previews, notes, statuses and pinning aren't available on it, and deleted files don't go to the Recycle Bin."
            ))),
            Block::Section(s(tr!("「網路」：電腦和裝置", "Network: computers and devices"))),
            Block::Text(s(tr!(
                "側欄「磁碟」下面的「網路」和檔案總管的「網路」是同一份清單。電腦點兩下列出它分享的資料夾（需要帳號密碼時跳出 Windows 的登入視窗），其他裝置交給 Windows 開。在電腦上按右鍵可以開在新分頁、釘選、複製路徑、看內容；在清單空白處或側欄的「網路」按右鍵可以對應、中斷網路磁碟機，或打開進階共用設定。Windows 沒開「網路探索」時清單是空的。",
                "Network, under Drives in the sidebar, is the same list as File Explorer's Network. Double-click a computer to see its shared folders (Windows' sign-in window appears if a password is needed); other devices are opened by Windows. Right-click a computer to open it in a new tab, pin it, copy its path or see its properties; right-click empty space or Network in the sidebar to map or disconnect a network drive, or open advanced sharing settings. The list is empty while Windows' network discovery is off."
            ))),
            Block::Section(s(tr!("狀態列的檢視按鈕", "View buttons in the status bar"))),
            Block::Text(s(tr!(
                "視窗右下角的按鈕直接換目前資料夾的檢視方式，預設是大圖示、清單、詳細資料。要放哪幾個（最多 4 個）在 設定 › 檔案瀏覽 選；都不勾就不顯示。",
                "The buttons at the bottom right switch the current folder's view with one click: Large icons, List and Details by default. Choose which ones (up to 4) in Settings › Browsing, or leave all off to hide them."
            ))),
            Block::Section(s(tr!("分頁與雙欄", "Tabs and panes"))),
            Block::Text(s(tr!(
                "視窗的大小、位置和最大化會記住。開啟時要開什麼在 設定 › 起始畫面 選：起始資料夾（按 Win+E 也開它）、上次關閉時的分頁（預設），或指定的幾個資料夾。左右兩欄各自有分頁和上一頁／下一頁紀錄，按上一頁回到剛才的資料夾時，原本選取的項目與捲動位置都還原；Ctrl+\\ 切換單欄或雙欄，打開雙欄時第二欄開在哪裡在 設定 › 檔案瀏覽 選（沿用上次、和左欄相同、起始資料夾、本機或指定的資料夾）。檔案可以直接在兩欄之間拖放，或用「複製到另一欄」。繼續上次的分頁時，拖出去的獨立視窗裡的分頁也會開回來，併在主視窗的左欄。",
                "The window's size, position and maximized state are remembered. Choose what opens at launch in Settings › On startup: the start folder (also used by Win+E), last time's tabs (the default), or a set of folders you pick. Each pane has its own tabs and back/forward history, and going back to a folder restores the items you had selected and where you had scrolled; Ctrl+\\ toggles dual-pane mode, and Settings › Browsing chooses where the second pane opens (where it was last, the same folder as the left pane, the start folder, This PC or a folder you pick). Drag files between panes or use “Copy to the other pane”. When last time's tabs come back, tabs from separate windows you dragged out come back too, added to the main window's left pane."
            ))),
        ],
    });

    // ---- 新功能（頁的位置要和 Topic::WhatsNew 一致）
    debug_assert_eq!(pages.len(), Topic::WhatsNew as usize);
    pages.push(whats_new_page());

    // ---- 關於
    pages.push(Page {
        title: s(tr!("關於", "About")),
        glyph: glyph::HELP_CIRCLE,
        blocks: vec![
            Block::Text(format!("Stillfeather {} · {}", env!("STILLFEATHER_VERSION"), tr!("Rust／原生 Win32 版", "Rust / native Win32"))),
            Block::Text(s(tr!(
                "輕巧、安靜的 Windows 檔案總管：分頁與雙欄、快速預覽、檔名搜尋，和檔案總管一樣的右鍵選單與拖放。",
                "A light, quiet file manager for Windows: tabs and dual panes, quick preview, file name search, and the same right-click menu and drag-and-drop rules as File Explorer."
            ))),
            Block::Note(s(tr!("以 GPL-3.0 授權發佈。原始碼：github.com/Pity0125/Stillfeather", "Released under the GPL-3.0 license. Source: github.com/Pity0125/Stillfeather"))),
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
