//! Stillfeather 自己畫的選單視窗：下拉選單（menu.rs）與右鍵選單（shellmenu.rs）都用它，樣子跟著主題
//! （卡片底色、圓角的反白、重點色的勾號）。按鈕的下拉選單打開時從按鈕展開；右鍵選單直接完整出現。
//!
//! 不用 Windows 的 TrackPopupMenuEx：它的外框、動畫與別的程式加的項目都是 Windows 畫的，沒辦法照主題。
//! 這裡和它一樣是「顯示、等使用者選、回傳」：[`track`] 自己跑訊息迴圈，期間所有滑鼠與鍵盤訊息都由選單處理，
//! 其他訊息照常分派（背景工作、重畫、計時器）。
//!
//! - 選單視窗不搶焦點（擁有者視窗維持作用中，標題列不變灰）；以滑鼠擷取收到選單外面的點擊。
//!   切到別的程式、擷取被搶走、擁有者消失時關閉（每次 [`TICK`] 檢查）。
//! - 點選單外面：關閉，並把那一下補送給下面的視窗（同 Windows 的選單；點原本的按鈕只是收起來）。
//! - 滑鼠停在有子選單的項目上約 0.2 秒展開；往子選單斜著移動時不會馬上換掉。
//! - 鍵盤：方向鍵、Home、End、Enter、空白鍵、Esc，以及底線字母或第一個字。輸入法開著時取回原本的按鍵。
//! - 螢幕閱讀器：選單視窗的角色是選單項目，名稱是目前反白的項目，換項目時發出焦點事件（見 access.rs）。
//! - 列距：Windows 11 照它的寬鬆列距；Windows 10 用接近它原本選單的緊湊列距。放不下整個螢幕高度時自動
//!   再縮緊，還是放不下時可以用滾輪與方向鍵捲動。
//!
//! 每一層的項目建立後就不再變動，會變的（反白、捲動、展開到哪裡）放在 `Cell`：展開時 Windows 會直接呼叫
//! 視窗程序重畫，不會和迴圈搶同一份可變的資料。

use super::access;
use super::anim;
use super::app;
use super::sys::*;
use super::theme::{self, glyph, Buffered};
use super::util::*;
use feather_core::scrollbar::{self, Range};
use std::cell::Cell;

const CLASS: &str = "FeatherFiles.PopupMenu";
const TICK: usize = 1;
/// 展開、等著開子選單時的間隔；其他時候只要偶爾檢查視窗還在不在前景
const FAST_MS: u32 = 15;
const IDLE_MS: u32 = 100;
/// 展開的時間
const OPEN_MS: f64 = 160.0;
/// 滑鼠停多久展開（或換掉）子選單
const HOVER_DELAY_MS: f64 = 200.0;

/// 項目前面的標記
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    /// 一組中只會有一個（目前的檢視、排序欄位）：整列淡重點色
    Radio,
    /// 可以各自開關（副檔名、隱藏的項目）
    Check,
}

/// 項目的圖示：預乘 alpha 的 32 位元點陣圖（Windows 與其他程式加的項目）
pub struct Image {
    bitmap: HBITMAP,
    w: i32,
    h: i32,
}

impl Image {
    /// `pixels`：由上到下、預乘 alpha 的 BGRA
    pub fn new(pixels: &[u32], w: i32, h: i32) -> Option<Image> {
        if w <= 0 || h <= 0 || pixels.len() < (w * h) as usize {
            return None;
        }
        unsafe {
            let bi = BITMAPINFO::top_down_32(w, h);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(0, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, (w * h) as usize);
            Some(Image { bitmap, w, h })
        }
    }

    pub(super) unsafe fn draw(&self, hdc: HDC, x: i32, y: i32, alpha: u8) {
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, self.bitmap);
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 1 };
        GdiAlphaBlend(hdc, x, y, self.w, self.h, mem, 0, 0, self.w, self.h, blend);
        SelectObject(mem, old);
        DeleteDC(mem);
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}

/// 展開時才建立子選單的項目（Windows 的「新增 ▸」「傳送到 ▸」打開時才填入）
pub type Lazy = Box<dyn Fn() -> Vec<Entry>>;
/// 由別的程式自己畫的項目（沒有文字的 MFT_OWNERDRAW）：在 DC 的這個範圍畫，bool 是有沒有反白
pub type Painter = Box<dyn Fn(HDC, &RECT, bool)>;
/// 「載入中…」的項目：有結果時回傳整層的新項目
pub type Poll = Box<dyn Fn() -> Option<Vec<Entry>>>;

pub struct Entry {
    /// 0 是分隔線或只用來開子選單
    pub id: u32,
    pub text: String,
    /// 右邊的快速鍵
    pub accel: String,
    pub glyph: Option<char>,
    pub image: Option<Image>,
    pub mark: Mark,
    pub on: bool,
    pub enabled: bool,
    /// 預設項目（粗體）
    pub bold: bool,
    pub separator: bool,
    /// 底線字母（小寫），例如「重新整理(&E)」的 e
    pub mnemonic: Option<char>,
    pub submenu: Option<Lazy>,
    pub paint: Option<(i32, i32, Painter)>,
    /// 子選單裡還在等的項目（見 [`Poll`]）
    pub wait: Option<Poll>,
}

impl Entry {
    /// `text`：Tab 後面是快速鍵
    pub fn new(id: u32, text: &str) -> Entry {
        let (main, accel) = text.split_once('\t').unwrap_or((text, ""));
        Entry {
            id,
            text: main.to_string(),
            accel: accel.to_string(),
            glyph: None,
            image: None,
            mark: Mark::None,
            on: false,
            enabled: true,
            bold: false,
            separator: false,
            mnemonic: None,
            submenu: None,
            paint: None,
            wait: None,
        }
    }

    pub fn separator() -> Entry {
        Entry { separator: true, enabled: false, ..Entry::new(0, "") }
    }
}

/// 子選單是空的
pub fn empty() -> Entry {
    Entry { enabled: false, ..Entry::new(0, tr!("（沒有項目）", "(Empty)", "（空）")) }
}

/// 選單文字的「&」：回傳（顯示的文字, 底線字母）。「&&」是一個「&」
pub fn split_mnemonic(text: &str) -> (String, Option<char>) {
    let mut out = String::with_capacity(text.len());
    let mut key = None;
    let mut it = text.chars();
    while let Some(c) = it.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        if let Some(n) = it.next() {
            if n != '&' {
                key = n.to_lowercase().next();
            }
            out.push(n);
        }
    }
    (out, key)
}

/// 選單出現的位置（螢幕座標）
#[derive(Clone, Copy)]
pub enum Place {
    /// 按鈕的下方（放不下時在上方）；`fill`：至少和按鈕一樣寬
    Below { anchor: RECT, fill: bool },
    /// 滑鼠的位置
    At(POINT),
    /// 父選單的項目旁邊
    Beside(RECT),
}

/// 選單的大小（百分比）與那個大小的字型
struct Style {
    pct: u32,
    dpi: u32,
    text: HFONT,
    bold: HFONT,
    icon: HFONT,
    line: i32,
}

impl Style {
    fn new(pct: u32) -> Style {
        let t = app::theme();
        let text = theme::ui_font(9, pct, false, t.dpi);
        Style { pct, dpi: t.dpi, text, bold: theme::ui_font(9, pct, true, t.dpi), icon: theme::icon_font(t.fonts.icon_face, 10, pct, t.dpi), line: theme::line_height(text) }
    }

    fn m(&self, v: i32) -> i32 {
        px(v, self.pct, self.dpi)
    }

    /// 預覽、捲動用的一列高度（這個系統平常的列距）
    fn row(&self) -> i32 {
        self.line + self.m(densities()[0].row)
    }

    fn height(&self, e: &Entry, d: Density) -> i32 {
        if e.separator {
            return self.m(d.separator);
        }
        let row = self.line + self.m(d.row);
        e.paint.as_ref().map_or(row, |(_, h, _)| row.max(*h))
    }
}

/// 列距的鬆緊（都經 [`Style::m`] 換算）：一列在文字行高之外多高、分隔線、上下留白
#[derive(Clone, Copy)]
struct Density {
    row: i32,
    separator: i32,
    pad: i32,
}

const ROOMY: Density = Density { row: 14, separator: 9, pad: 6 };
/// Windows 10：接近它原本選單的列距
const COMPACT: Density = Density { row: 8, separator: 7, pad: 4 };
/// 還是放不下整個螢幕時再縮一點（之後才捲動）
const TIGHT: Density = Density { row: 4, separator: 5, pad: 3 };

/// 由鬆到緊：用第一個放得下的
fn densities() -> &'static [Density] {
    if windows_build() >= feather_core::winver::WINDOWS_11 {
        &[ROOMY, COMPACT, TIGHT]
    } else {
        &[COMPACT, TIGHT]
    }
}

impl Drop for Style {
    fn drop(&mut self) {
        unsafe {
            for f in [self.text, self.bold, self.icon] {
                DeleteObject(f);
            }
        }
    }
}

fn px(v: i32, pct: u32, dpi: u32) -> i32 {
    scale(v * pct as i32, dpi) / 100
}

/// 選單 `pct`% 時項目圖示的邊長（像素）
pub fn icon_px(pct: u32) -> i32 {
    px(16, pct, app::theme().dpi).max(8)
}

/// 在設定視窗畫一個項目的樣子（右鍵選單大小的預覽）：`r` 裡垂直置中的一列
pub unsafe fn paint_sample(hdc: HDC, r: &RECT, pct: u32, glyph: char, text: &str, accel: &str) {
    let t = app::theme();
    let s = Style::new(pct);
    let h = s.row();
    let row = RECT { left: r.left + t.s(6), right: r.right - t.s(6), top: r.top + (r.height() - h) / 2, bottom: r.top + (r.height() - h) / 2 + h };
    theme::round_rect(hdc, &row, t.s(8), Some(theme::blend(t.pal.ink, t.pal.surface, 0.08)), None);
    let x = row.left + s.m(10);
    theme::draw_text(hdc, &glyph.to_string(), &RECT { left: x, right: x + s.m(18), ..row }, s.icon, t.pal.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    let tr = RECT { left: x + s.m(28), right: row.right - s.m(12), ..row };
    theme::draw_text(hdc, accel, &tr, s.text, t.pal.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    let aw = theme::text_width(hdc, accel, s.text);
    theme::draw_text(hdc, text, &RECT { right: tr.right - aw - s.m(8), ..tr }, s.text, t.pal.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

struct Row {
    e: Entry,
    /// 在內容裡的位置（還沒捲動）
    y: i32,
    h: i32,
}

/// 開著的一層選單
struct Level {
    hwnd: HWND,
    rows: Vec<Row>,
    style: *const Style,
    /// 完全展開後的視窗範圍（螢幕座標）
    rect: RECT,
    /// 全部內容的高度（比視窗高時可以捲動）
    content: i32,
    /// 往上展開（在按鈕上方）
    up: bool,
    at: Place,
    /// 打開時播展開動畫（按鈕的下拉選單；右鍵選單不播）
    animate: bool,
    /// 父選單的第幾項
    parent: usize,
    has_mark: bool,
    has_icon: bool,
    /// 內容上下的留白（依列距）
    pad: i32,
    sel: Cell<Option<usize>>,
    scroll: Cell<i32>,
    opened: f64,
    settled: Cell<bool>,
    /// 細框要自己畫（Windows 10）
    framed: Cell<bool>,
}

/// 圓角與細框交給 Windows 11；回傳 Windows 有沒有接受（Windows 10 沒有，細框自己畫）
pub(super) fn round_corner(hwnd: HWND) -> bool {
    let t = app::theme();
    unsafe {
        let round: u32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const u32 as *const std::ffi::c_void, 4);
        let border = theme::blend(t.pal.ink, t.pal.surface, 0.14);
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const COLORREF as *const std::ffi::c_void, 4) >= 0
    }
}

/// `pt` 所在螢幕的工作區（不含工作列）：選單、快速預覽放在螢幕裡用
pub(super) fn work_area(pt: POINT) -> RECT {
    unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
        if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT { left: pt.x - 800, top: pt.y - 600, right: pt.x + 800, bottom: pt.y + 600 }
        }
    }
}

/// 選單（寬 `w`、內容高 `h`）放在螢幕的哪裡。回傳（範圍, 是不是往上展開）；太高時範圍比內容矮，可以捲動。
fn place(at: &Place, w: i32, h: i32, work: &RECT, gap: i32) -> (RECT, bool) {
    let w = w.min(work.width());
    let clamp_x = |x: i32| x.min(work.right - w).max(work.left);
    match at {
        Place::Below { anchor, .. } => {
            let below = work.bottom - gap - (anchor.bottom + gap);
            let above = anchor.top - gap - (work.top + gap);
            let x = clamp_x(anchor.left);
            if h <= below || below >= above {
                (RECT::new(x, anchor.bottom + gap, w, h.min(below.max(1))), false)
            } else {
                let h = h.min(above.max(1));
                (RECT::new(x, anchor.top - gap - h, w, h), true)
            }
        }
        Place::At(pt) => {
            let h = h.min(work.height());
            let x = if pt.x + w > work.right && pt.x - w >= work.left { pt.x - w } else { clamp_x(pt.x) };
            if pt.y + h <= work.bottom {
                (RECT::new(x, pt.y.max(work.top), w, h), false)
            } else if pt.y - h >= work.top {
                (RECT::new(x, pt.y - h, w, h), true)
            } else {
                // 上下都放不下：會和滑鼠同高，往旁邊讓開，才不會連按兩下就選到剛好在滑鼠下面的項目
                let x = if pt.x + gap + w <= work.right { pt.x + gap } else if pt.x - gap - w >= work.left { pt.x - gap - w } else { x };
                (RECT::new(x, work.bottom - h, w, h), false)
            }
        }
        Place::Beside(row) => {
            let h = h.min(work.height());
            let x = if row.right + w <= work.right || row.left - w < work.left { clamp_x(row.right) } else { row.left - w };
            (RECT::new(x, row.top.min(work.bottom - h).max(work.top), w, h), false)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Move {
    Up,
    Down,
    Home,
    End,
}

/// 方向鍵移動反白：略過分隔線（停用的項目照樣停，同 Windows 的選單），到頭繞回另一端。
/// 還沒反白時，往下（往上）從 `start`（目前勾選的項目）開始
fn step(sel: Option<usize>, start: Option<usize>, count: usize, how: Move, ok: impl Fn(usize) -> bool) -> Option<usize> {
    if count == 0 || !(0..count).any(&ok) {
        return None;
    }
    let (mut i, forward) = match (how, sel) {
        (Move::Home, _) => (0, true),
        (Move::End, _) => (count - 1, false),
        (_, None) if start.is_some_and(&ok) => return start,
        (Move::Down, None) => (0, true),
        (Move::Up, None) => (count - 1, false),
        (Move::Down, Some(s)) => ((s + 1) % count, true),
        (Move::Up, Some(s)) => ((s + count - 1) % count, false),
    };
    while !ok(i) {
        i = if forward { (i + 1) % count } else { (i + count - 1) % count };
    }
    Some(i)
}

/// 打字選項目：先看底線字母，沒有才看第一個字。回傳（第幾項, 是不是只有這一項有這個底線字母——直接執行）
fn find_key(keys: &[(Option<char>, Option<char>)], sel: Option<usize>, c: char) -> Option<(usize, bool)> {
    let n = keys.len();
    let start = sel.map_or(0, |s| s + 1);
    let next = |by: &dyn Fn(usize) -> bool| (0..n).map(|k| (start + k) % n).find(|&i| by(i));
    let marked = |i: usize| keys[i].0 == Some(c);
    if let Some(i) = next(&marked) {
        return Some((i, (0..n).filter(|&i| marked(i)).count() == 1));
    }
    next(&|i| keys[i].0.is_none() && keys[i].1 == Some(c)).map(|i| (i, false))
}

/// 項目文字的左緣
fn lead(s: &Style, mark: bool, icon: bool) -> i32 {
    s.m(12) + if mark { s.m(26) } else { 0 } + if icon { s.m(28) } else { 0 }
}

impl Level {
    fn style(&self) -> &Style {
        // Style 屬於 Popup，比每一層都活得久
        unsafe { &*self.style }
    }

    unsafe fn open(owner: HWND, style: &Style, entries: Vec<Entry>, at: Place, parent: usize, animate: bool) -> Option<Box<Level>> {
        if entries.is_empty() {
            return None;
        }
        let has_mark = entries.iter().any(|e| e.mark != Mark::None);
        let has_icon = entries.iter().any(|e| e.glyph.is_some() || e.image.is_some());
        let hdc = GetDC(0);
        let (mut text_w, mut accel_w, mut custom_w) = (0, 0, 0);
        let mut has_sub = false;
        for e in entries.iter().filter(|e| !e.separator) {
            if let Some((w, _, _)) = &e.paint {
                custom_w = custom_w.max(*w);
            } else {
                text_w = text_w.max(theme::text_width(hdc, &e.text, if e.bold { style.bold } else { style.text }));
                if !e.accel.is_empty() {
                    accel_w = accel_w.max(theme::text_width(hdc, &e.accel, style.text));
                }
            }
            has_sub |= e.submenu.is_some();
        }
        ReleaseDC(0, hdc);
        let near = match &at {
            Place::Below { anchor, .. } => POINT { x: anchor.left, y: anchor.bottom },
            Place::At(p) => POINT { x: p.x, y: p.y },
            Place::Beside(r) => POINT { x: r.left, y: r.top },
        };
        let work = work_area(near);
        let fits = |d: &Density| 2 * style.m(d.pad) + entries.iter().map(|e| style.height(e, *d)).sum::<i32>() <= work.height() - style.m(4);
        let density = densities().iter().copied().find(|d| fits(d)).unwrap_or(TIGHT);
        let pad = style.m(density.pad);
        let mut y = pad;
        let mut rows = Vec::with_capacity(entries.len());
        for e in entries {
            let h = style.height(&e, density);
            rows.push(Row { e, y, h });
            y += h;
        }
        let content = y + pad;
        let mut w = lead(style, has_mark, has_icon) + text_w + style.m(18);
        if accel_w > 0 {
            w += style.m(30) + accel_w;
        }
        if has_sub {
            w += style.m(20);
        }
        w = w.max(custom_w + 2 * pad).clamp(style.m(120), style.m(560));
        if let Place::Below { anchor, fill: true } = &at {
            w = w.max(anchor.width());
        }
        let (rect, up) = place(&at, w, content, &work, style.m(4));

        let class = wide(CLASS);
        let layered = if animate { WS_EX_LAYERED } else { 0 };
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | layered,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd == 0 {
            return None;
        }
        let level = Box::new(Level {
            hwnd,
            rows,
            style,
            rect,
            content,
            up,
            at,
            animate,
            parent,
            has_mark,
            has_icon,
            pad,
            sel: Cell::new(None),
            scroll: Cell::new(0),
            opened: anim::now(),
            settled: Cell::new(!animate),
            framed: Cell::new(false),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*level as *const Level as isize);
        access::set_role(hwnd, access::ROLE_MENUITEM);
        level.framed.set(!round_corner(hwnd));
        if !animate {
            // Windows 自己的淡入也關掉，按下去馬上就在
            let off: u32 = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const u32 as *const std::ffi::c_void, 4);
        }
        level.grow();
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        UpdateWindow(hwnd);
        Some(level)
    }

    /// 展開動畫的一格：視窗從一部分長到完整的高度，內容跟著滑出來，同時淡入
    unsafe fn grow(&self) {
        if self.settled.get() {
            return;
        }
        let p = if anim::enabled() { ((anim::now() - self.opened) / OPEN_MS).clamp(0.0, 1.0) } else { 1.0 };
        let ease = 1.0 - (1.0 - p).powi(3);
        let full = self.rect.height();
        let h = ((full as f64 * (0.4 + 0.6 * ease)).round() as i32).clamp(1, full);
        let top = if self.up { self.rect.bottom - h } else { self.rect.top };
        SetLayeredWindowAttributes(self.hwnd, 0, ((0.25 + 0.75 * (p * 1.6).min(1.0)) * 255.0) as u8, LWA_ALPHA);
        SetWindowPos(self.hwnd, 0, self.rect.left, top, self.rect.width(), h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOCOPYBITS);
        invalidate(self.hwnd);
        UpdateWindow(self.hwnd);
        self.settled.set(p >= 1.0);
    }

    fn selectable(&self, i: usize) -> bool {
        self.rows.get(i).is_some_and(|r| !r.e.separator)
    }

    /// 螢幕上的 y 是第幾項
    fn row_at(&self, y: i32) -> Option<usize> {
        let y = y - self.rect.top + self.scroll.get();
        self.rows.iter().position(|r| y >= r.y && y < r.y + r.h)
    }

    /// 第 i 項的螢幕範圍（子選單放在它旁邊）
    fn row_rect(&self, i: usize) -> RECT {
        let r = &self.rows[i];
        let top = self.rect.top + r.y - self.scroll.get();
        RECT { top, bottom: top + r.h, ..self.rect }
    }

    fn scroll_by(&self, d: i32) {
        let to = (self.scroll.get() + d).clamp(0, (self.content - self.rect.height()).max(0));
        if to != self.scroll.get() {
            self.scroll.set(to);
            invalidate(self.hwnd);
        }
    }

    fn select(&self, sel: Option<usize>, reveal: bool) {
        if self.sel.get() == sel {
            return;
        }
        self.sel.set(sel);
        if let Some(i) = sel {
            let r = &self.rows[i];
            if reveal {
                let pad = self.pad;
                let over = r.y + r.h + pad - (self.scroll.get() + self.rect.height());
                let under = r.y - pad - self.scroll.get();
                self.scroll_by(if under < 0 { under } else { over.max(0) });
            }
            access::set_name(self.hwnd, &r.e.text);
            unsafe {
                NotifyWinEvent(access::EVENT_OBJECT_FOCUS, self.hwnd, access::OBJID_CLIENT, 0);
            }
        }
        invalidate(self.hwnd);
    }

    unsafe fn paint(&self, hdc: HDC, size: &RECT) {
        let t = app::theme();
        let p = &t.pal;
        let s = self.style();
        theme::fill(hdc, size, p.surface);
        // 往下展開時內容貼著下緣滑出來；捲動
        let slide = if self.up { 0 } else { size.height() - self.rect.height() };
        let dy = slide - self.scroll.get();
        let inset = s.m(5);
        for (i, row) in self.rows.iter().enumerate() {
            let e = &row.e;
            let r = RECT { left: inset, right: size.right - inset, top: row.y + dy, bottom: row.y + dy + row.h };
            if r.bottom <= 0 || r.top >= size.bottom {
                continue;
            }
            if e.separator {
                let y = r.top + r.height() / 2;
                theme::fill(hdc, &RECT { left: r.left + s.m(7), right: r.right - s.m(7), top: y, bottom: y + 1 }, theme::blend(p.ink, p.surface, 0.13));
                continue;
            }
            let hot = self.sel.get() == Some(i);
            let card = RECT { top: r.top + 1, bottom: r.bottom - 1, ..r };
            let picked = e.on && e.mark == Mark::Radio;
            let base = if picked { p.selected_tint } else { p.surface };
            if picked || (hot && e.enabled) {
                let c = if hot { theme::blend(p.ink, base, if p.dark { 0.10 } else { 0.07 }) } else { base };
                theme::round_rect(hdc, &card, s.m(8), Some(c), None);
            } else if hot {
                theme::round_rect(hdc, &card, s.m(8), None, Some(p.line));
            }
            if let Some((_, _, paint)) = &e.paint {
                paint(hdc, &r, hot);
                continue;
            }
            let ink = if e.enabled { p.ink } else { theme::blend(p.ink, p.surface, 0.4) };
            let faint = if e.enabled { p.muted } else { theme::blend(p.muted, p.surface, 0.5) };
            let mid = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            let mut x = r.left + s.m(7);
            if self.has_mark {
                if e.on {
                    let c = if e.enabled { p.accent } else { ink };
                    theme::draw_text(hdc, &glyph::CHECK_MARK.to_string(), &RECT { left: x, right: x + s.m(18), ..r }, s.icon, c, mid);
                }
                x += s.m(26);
            }
            if self.has_icon {
                let ir = RECT { left: x, right: x + s.m(18), ..r };
                if let Some(im) = &e.image {
                    im.draw(hdc, ir.left + (ir.width() - im.w) / 2, ir.top + (ir.height() - im.h) / 2, if e.enabled { 255 } else { 100 });
                } else if let Some(g) = e.glyph {
                    theme::draw_text(hdc, &g.to_string(), &ir, s.icon, ink, mid);
                }
            }
            let mut right = r.right - s.m(10);
            if e.submenu.is_some() {
                theme::draw_text(hdc, &glyph::CHEVRON_RIGHT.to_string(), &RECT { left: right - s.m(14), right, ..r }, s.icon, faint, mid);
                right -= s.m(20);
            }
            if !e.accel.is_empty() {
                theme::draw_text(hdc, &e.accel, &RECT { left: x, right, ..r }, s.text, faint, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                right -= theme::text_width(hdc, &e.accel, s.text) + s.m(10);
            }
            let tr = RECT { left: lead(s, self.has_mark, self.has_icon), right, ..r };
            theme::draw_text(hdc, &e.text, &tr, if e.bold { s.bold } else { s.text }, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        if self.framed.get() {
            let c = theme::blend(p.ink, p.surface, 0.14);
            let (w, h) = (size.right, size.bottom);
            for r in [RECT::new(0, 0, w, 1), RECT::new(0, h - 1, w, 1), RECT::new(0, 0, 1, h), RECT::new(w - 1, 0, 1, h)] {
                theme::fill(hdc, &r, c);
            }
        }
        // 捲動位置：右邊一條細線（尺寸和清單的細線捲軸同一組，見 scrollbar.rs）
        let view = self.rect.height();
        if self.content > view {
            let range = Range { min: 0, max: self.content - 1, page: view, pos: self.scroll.get() };
            let inset = s.m(6);
            if let Some((y, len)) = scrollbar::thumb(range, view - 2 * inset, t.s(scrollbar::MIN_LENGTH)) {
                let (right, width) = (size.right - t.s(1), t.s(scrollbar::WIDTH));
                let bar = RECT { left: right - width, right, top: inset + y, bottom: inset + y + len };
                theme::round_rect(hdc, &bar, width, Some(theme::blend(p.muted, p.surface, scrollbar::MIX)), None);
            }
        }
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            access::clear(self.hwnd);
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(level) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Level).as_ref() {
                let rect = client_rect(hwnd);
                let buf = Buffered::new(hdc, rect);
                level.paint(buf.hdc, &rect);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn register() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if !DONE.with(|d| d.replace(true)) {
        register_class(unsafe { GetModuleHandleW(std::ptr::null()) }, CLASS, CS_DROPSHADOW, popup_proc, IDC_ARROW);
    }
}

/// 訊息處理的結果
enum Next {
    Go,
    Cancel,
    Pick(u32),
}

struct Popup {
    owner: HWND,
    // levels 要在 style 之前釋放（欄位照順序釋放）
    // Box：視窗記著 Level 的位址，Vec 搬動時不能變
    #[allow(clippy::vec_box)]
    levels: Vec<Box<Level>>,
    style: Box<Style>,
    /// 選單裡按下了滑鼠鍵（放開時才算選；打開選單的那一下放開不算）
    pressed: bool,
    /// 滑鼠上次的位置：沒有真的移動時不改反白（例如鍵盤捲動、視窗剛出現）
    last: POINT,
    /// 等著展開（或收起）子選單：第幾層、第幾項、什麼時候
    hover: Option<(usize, usize, f64)>,
    fast: bool,
}

impl Popup {
    fn root(&self) -> HWND {
        self.levels[0].hwnd
    }

    fn close_above(&mut self, level: usize) {
        while self.levels.len() > level + 1 {
            self.levels.pop();
        }
    }

    /// 展開第 `level` 層第 `row` 項的子選單
    fn open_sub(&mut self, level: usize, row: usize, select_first: bool) {
        self.hover = None;
        if self.levels.get(level + 1).is_none_or(|c| c.parent != row) {
            self.close_above(level);
            let l = &self.levels[level];
            let e = &l.rows[row].e;
            let Some(fill) = e.submenu.as_ref().filter(|_| e.enabled) else { return };
            let mut entries = fill();
            if entries.is_empty() {
                entries.push(empty());
            }
            let mut r = l.row_rect(row);
            let pad = l.pad;
            (r.left, r.right) = (r.left + pad / 2, r.right - pad / 2);
            r.top -= pad;
            if let Some(sub) = unsafe { Level::open(self.owner, &self.style, entries, Place::Beside(r), row, l.animate) } {
                self.levels.push(sub);
            }
        }
        if select_first {
            if let Some(sub) = self.levels.get(level + 1) {
                sub.select(step(None, None, sub.rows.len(), Move::Down, |i| sub.selectable(i)), true);
            }
        }
    }

    fn hit(&self, pt: POINT) -> Option<usize> {
        self.levels.iter().rposition(|l| l.rect.contains(pt.x, pt.y))
    }

    fn mouse_move(&mut self, pt: POINT) {
        if pt.x == self.last.x && pt.y == self.last.y {
            return;
        }
        self.last = POINT { x: pt.x, y: pt.y };
        let Some(k) = self.hit(pt) else {
            // 移到選單外：最上層的反白拿掉（展開中的子選單的父項目維持反白）
            if let Some(l) = self.levels.last() {
                l.select(None, false);
            }
            self.hover = None;
            return;
        };
        for i in 0..k {
            self.levels[i].select(Some(self.levels[i + 1].parent), false);
        }
        let row = self.levels[k].row_at(pt.y).filter(|&i| self.levels[k].selectable(i));
        let before = self.levels[k].sel.get();
        let child = self.levels.get(k + 1).map(|c| c.parent);
        if row.is_some() || child.is_none() {
            self.levels[k].select(row, false);
        }
        match row {
            Some(r) if child == Some(r) => self.hover = None,
            Some(r) if before != Some(r) || self.hover.is_none_or(|h| (h.0, h.1) != (k, r)) => {
                if child.is_some() || self.levels[k].rows[r].e.submenu.is_some() {
                    self.hover = Some((k, r, anim::now() + HOVER_DELAY_MS));
                }
            }
            Some(_) => {}
            None => self.hover = None,
        }
    }

    /// 選了一項：有子選單就展開，停用的不動
    fn activate(&mut self, level: usize, row: usize, keyboard: bool) -> Next {
        let e = &self.levels[level].rows[row].e;
        if !e.enabled || e.separator {
            return Next::Go;
        }
        if e.submenu.is_some() {
            self.open_sub(level, row, keyboard);
            return Next::Go;
        }
        if e.id == 0 {
            Next::Go
        } else {
            Next::Pick(e.id)
        }
    }

    fn key(&mut self, vk: u32) -> Next {
        // 鍵盤作用在最裡面有反白的那一層（滑鼠展開、還沒移進去的子選單不算）
        let k = self.levels.iter().rposition(|l| l.sel.get().is_some()).unwrap_or(0);
        let sel = self.levels[k].sel.get();
        let how = match vk {
            VK_ESCAPE => {
                if self.levels.len() > 1 {
                    self.close_above(self.levels.len() - 2);
                    self.hover = None;
                    return Next::Go;
                }
                return Next::Cancel;
            }
            VK_RETURN | VK_SPACE => return sel.map_or(Next::Go, |i| self.activate(k, i, true)),
            VK_RIGHT => {
                if let Some(i) = sel.filter(|&i| self.levels[k].rows[i].e.submenu.is_some()) {
                    self.open_sub(k, i, true);
                }
                return Next::Go;
            }
            VK_LEFT => {
                self.close_above(k.saturating_sub(1));
                self.hover = None;
                return Next::Go;
            }
            VK_TAB => return Next::Cancel,
            VK_UP => Move::Up,
            VK_DOWN => Move::Down,
            VK_HOME => Move::Home,
            VK_END => Move::End,
            0x30..=0x39 | 0x41..=0x5A => {
                let c = (vk as u8 as char).to_ascii_lowercase();
                let first = |s: &str| s.chars().next().and_then(|c| c.to_lowercase().next());
                let keys: Vec<_> = self.levels[k].rows.iter().map(|r| if r.e.separator || !r.e.enabled { (None, None) } else { (r.e.mnemonic, first(&r.e.text)) }).collect();
                let Some((i, only)) = find_key(&keys, sel, c) else { return Next::Go };
                self.close_above(k);
                self.hover = None;
                self.levels[k].select(Some(i), true);
                return if only { self.activate(k, i, true) } else { Next::Go };
            }
            _ => return Next::Go,
        };
        self.close_above(k);
        self.hover = None;
        let l = &self.levels[k];
        let start = l.rows.iter().position(|r| r.e.on && r.e.mark == Mark::Radio);
        l.select(step(sel, start, l.rows.len(), how, |i| l.selectable(i)), true);
        Next::Go
    }

    fn tick(&mut self) {
        for l in &self.levels {
            unsafe {
                l.grow();
            }
        }
        if let Some((k, r, when)) = self.hover {
            if anim::now() >= when {
                self.hover = None;
                if k < self.levels.len() {
                    self.close_above(k);
                    self.open_sub(k, r, false);
                }
            }
        }
        self.fill_waiting();
    }

    /// 子選單裡等的結果到了：用新的項目重開那一層（最上層的選單不會有「載入中…」）
    fn fill_waiting(&mut self) {
        for k in 1..self.levels.len() {
            let Some(entries) = self.levels[k].rows.iter().find_map(|r| r.e.wait.as_ref().and_then(|poll| poll())) else { continue };
            let old = &self.levels[k];
            let (at, parent, animate, selected) = (old.at, old.parent, old.animate, old.sel.get().is_some());
            if let Some(level) = unsafe { Level::open(self.owner, &self.style, entries, at, parent, animate) } {
                self.levels.truncate(k);
                self.levels.push(level);
                self.hover = None;
                if selected {
                    let l = &self.levels[k];
                    l.select(step(None, None, l.rows.len(), Move::Down, |i| l.selectable(i)), true);
                }
            }
            break;
        }
    }

    /// 有動畫、等著展開或等項目時計時器走快一點
    fn pace(&mut self) {
        let waiting = |l: &Level| l.rows.iter().any(|r| r.e.wait.is_some());
        let fast = self.hover.is_some() || self.levels.iter().any(|l| !l.settled.get() || waiting(l));
        if fast != self.fast {
            self.fast = fast;
            unsafe {
                SetTimer(self.root(), TICK, if fast { FAST_MS } else { IDLE_MS }, std::ptr::null());
            }
        }
    }
}

/// 點了選單外面：把那一下送給滑鼠下面的視窗（同 Windows 的選單）。只送給自己的、沒有停用的視窗
unsafe fn replay(message: u32, wparam: WPARAM, pt: POINT) {
    let target = WindowFromPoint(POINT { x: pt.x, y: pt.y });
    if target == 0 || GetWindowThreadProcessId(target, std::ptr::null_mut()) != GetCurrentThreadId() || IsWindowEnabled(target) == 0 {
        return;
    }
    let screen = ((pt.y as u16 as usize) << 16 | pt.x as u16 as usize) as LPARAM;
    let hit = send(target, WM_NCHITTEST, 0, screen);
    if hit == 1 {
        let mut p = pt;
        ScreenToClient(target, &mut p);
        PostMessageW(target, message, wparam, ((p.y as u16 as usize) << 16 | p.x as u16 as usize) as LPARAM);
    } else if hit > 0 {
        // WM_LBUTTONDOWN（0x201）→ WM_NCLBUTTONDOWN（0xA1），其他按鍵也差一樣多
        PostMessageW(target, message - 0x160, hit as usize, screen);
    }
}

/// 顯示選單並等使用者選（`pct`：大小的百分比）。回傳選到的命令，取消時是 None。
pub fn track(owner: HWND, entries: Vec<Entry>, at: Place, pct: u32) -> Option<u32> {
    register();
    let button = match &at {
        Place::Below { anchor, .. } => Some(*anchor),
        _ => None,
    };
    let style = Box::new(Style::new(pct));
    let animate = matches!(at, Place::Below { .. });
    let first = unsafe { Level::open(owner, &style, entries, at, 0, animate)? };
    let mut p = Popup { owner, levels: vec![first], style, pressed: false, last: cursor_pos(), hover: None, fast: true };
    let root = p.root();
    let mut outside: Option<(u32, WPARAM, POINT)> = None;
    let mut picked = None;
    unsafe {
        let front = GetForegroundWindow();
        // 選單開著時不顯示按鈕的提示文字（會蓋在選單上面）
        let tip = app::tooltip();
        if tip != 0 {
            send(tip, TTM_POP, 0, 0);
        }
        SetCapture(root);
        SetCursor(load_cursor(IDC_ARROW));
        SetTimer(root, TICK, FAST_MS, std::ptr::null());
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let got = GetMessageW(&mut msg, 0, 0, 0);
            if got == 0 {
                // 程式要結束了：把 WM_QUIT 還給外層的迴圈
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if got < 0 || IsWindow(root) == 0 || IsWindow(owner) == 0 {
                break;
            }
            let next = match msg.message {
                WM_TIMER if msg.hwnd == root && msg.wParam == TICK => {
                    if GetForegroundWindow() != front || GetCapture() != root {
                        Next::Cancel
                    } else {
                        p.tick();
                        Next::Go
                    }
                }
                WM_TIMER if tip != 0 && msg.hwnd == tip => Next::Go,
                WM_MOUSEMOVE | 0x00A0 => {
                    p.mouse_move(msg.pt);
                    Next::Go
                }
                WM_MOUSEWHEEL => {
                    if let Some(k) = p.hit(msg.pt) {
                        p.close_above(k);
                        p.hover = None;
                        let d = ((msg.wParam >> 16) & 0xFFFF) as u16 as i16 as i32;
                        p.levels[k].scroll_by(-d * p.style.row() * 3 / 120);
                    }
                    Next::Go
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | 0x0206 | 0x0209 | 0x020B | 0x020D => match p.hit(msg.pt) {
                    Some(k) => {
                        p.pressed = true;
                        match p.levels[k].row_at(msg.pt.y) {
                            Some(r) if p.levels[k].rows[r].e.submenu.is_some() => p.activate(k, r, false),
                            _ => Next::Go,
                        }
                    }
                    None => {
                        // 再點一次原本的按鈕：只是收起來
                        if !button.is_some_and(|b| b.contains(msg.pt.x, msg.pt.y)) {
                            outside = Some((msg.message, msg.wParam, msg.pt));
                        }
                        Next::Cancel
                    }
                },
                WM_LBUTTONUP | WM_RBUTTONUP => {
                    let down = std::mem::take(&mut p.pressed);
                    match p.hit(msg.pt) {
                        Some(k) if down => match p.levels[k].row_at(msg.pt.y) {
                            Some(r) if p.levels[k].rows[r].e.submenu.is_none() => p.activate(k, r, false),
                            _ => Next::Go,
                        },
                        _ => Next::Go,
                    }
                }
                // 其他滑鼠訊息（中鍵放開、橫向滾輪、標題列）不送出去
                0x00A1..=0x00AD | 0x0200..=0x020E => Next::Go,
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let mut vk = msg.wParam as u32;
                    if vk == VK_PROCESSKEY {
                        vk = ImmGetVirtualKey(msg.hwnd);
                    }
                    // Alt、F10、Alt 組合鍵：關閉選單
                    if msg.message == WM_SYSKEYDOWN || vk == VK_MENU as u32 {
                        Next::Cancel
                    } else {
                        p.key(vk)
                    }
                }
                // 按鍵放開、字元都吃掉，不要作用在後面的清單上
                0x0101..=0x0109 => Next::Go,
                _ => {
                    DispatchMessageW(&msg);
                    Next::Go
                }
            };
            match next {
                Next::Go => p.pace(),
                Next::Cancel => break,
                Next::Pick(id) => {
                    picked = Some(id);
                    break;
                }
            }
        }
        KillTimer(root, TICK);
        if GetCapture() == root {
            ReleaseCapture();
        }
        drop(p);
        if let Some((m, w, pt)) = outside {
            replay(m, w, pt);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonics() {
        assert_eq!(split_mnemonic("新增(&W)"), ("新增(W)".into(), Some('w')));
        assert_eq!(split_mnemonic("Open && close"), ("Open & close".into(), None));
        assert_eq!(split_mnemonic("&Git && &GUI"), ("Git & GUI".into(), Some('g')));
        assert_eq!(split_mnemonic("結尾&"), ("結尾".into(), None));
    }

    #[test]
    fn arrow_keys_skip_separators() {
        let ok = |i: usize| i != 2;
        assert_eq!(step(None, None, 5, Move::Down, ok), Some(0));
        assert_eq!(step(None, None, 5, Move::Up, ok), Some(4));
        assert_eq!(step(Some(1), None, 5, Move::Down, ok), Some(3));
        assert_eq!(step(Some(3), None, 5, Move::Up, ok), Some(1));
        assert_eq!(step(Some(4), None, 5, Move::Down, ok), Some(0));
        assert_eq!(step(Some(4), None, 5, Move::Home, ok), Some(0));
        assert_eq!(step(None, Some(3), 5, Move::Down, ok), Some(3));
        assert_eq!(step(None, None, 3, Move::Down, |_| false), None);
        assert_eq!(step(None, None, 0, Move::Down, ok), None);
    }

    #[test]
    fn typing_finds_items() {
        let k = |m: Option<char>, f: char| (m, Some(f));
        let keys = [k(Some('n'), '新'), k(None, 'o'), (None, None), k(None, 'o'), k(Some('g'), 'g')];
        assert_eq!(find_key(&keys, None, 'n'), Some((0, true)));
        assert_eq!(find_key(&keys, None, 'o'), Some((1, false)));
        assert_eq!(find_key(&keys, Some(1), 'o'), Some((3, false)));
        assert_eq!(find_key(&keys, None, 'z'), None);
        let twice = [k(Some('n'), 'a'), k(Some('n'), 'b')];
        assert_eq!(find_key(&twice, Some(0), 'n'), Some((1, false)));
    }

    #[test]
    fn stays_on_screen() {
        let work = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        let below = |a: RECT, h| place(&Place::Below { anchor: a, fill: true }, 200, h, &work, 4);
        assert_eq!(below(RECT::new(100, 100, 80, 30), 300), (RECT::new(100, 134, 200, 300), false));
        // 下面放不下、上面放得下：往上展開
        assert_eq!(below(RECT::new(900, 700, 80, 30), 300), (RECT::new(800, 396, 200, 300), true));
        // 兩邊都放不下：用比較大的一邊，內容可以捲動
        assert_eq!(below(RECT::new(0, 300, 80, 30), 2000).0, RECT::new(0, 334, 200, 462));
        let at = |x, y, h| place(&Place::At(POINT { x, y }), 200, h, &work, 4);
        assert_eq!(at(950, 100, 300), (RECT::new(750, 100, 200, 300), false));
        assert_eq!(at(10, 700, 300), (RECT::new(10, 400, 200, 300), true));
        assert_eq!(at(10, 400, 700).0, RECT::new(14, 100, 200, 700));
        assert_eq!(at(990, 400, 5000).0, RECT::new(786, 0, 200, 800));
        let beside = |r: RECT, h| place(&Place::Beside(r), 200, h, &work, 4).0;
        assert_eq!(beside(RECT::new(100, 100, 300, 30), 200), RECT::new(400, 100, 200, 200));
        assert_eq!(beside(RECT::new(650, 700, 300, 30), 200), RECT::new(450, 600, 200, 200));
    }
}
