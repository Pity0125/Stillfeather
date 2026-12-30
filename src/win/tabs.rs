//! 自繪分頁列：每欄一條，顯示資料夾名稱與關閉按鈕，右側有「＋」。
//! 分頁過多時縮小寬度，仍放不下就出現左右翻找箭頭（也可以用滾輪翻）：只翻著看、不切換分頁，翻不動的那一顆是灰的。
//! 切換到別的分頁、開關分頁或改了視窗寬度時，才把目前分頁翻回畫面。
//!
//! 樣子同 Chrome：選取的分頁是和下面清單卡片同色的分頁形狀（上緣圓角、底下兩側往外彎），和卡片連成一片；
//! 主視窗畫卡片時把分頁底下那一段上框擦掉（[`active_span`]）。其他分頁沒有底色，滑鼠停著時才有淡淡的圓角底色。
//! 每個分頁前面有圖示（資料夾、搜尋結果），夠寬時每個分頁都有關閉按鈕，分頁之間不畫分隔線。
//! 操作一律以 PostMessage 交給主視窗處理，避免在繪圖程序中重入。
//!
//! 拖曳分頁調整順序：按住分頁、移動超過系統的拖曳距離（SM_CXDRAG／SM_CYDRAG）才開始，滑鼠被這條分頁列
//! 抓住（SetCapture）。目標位置畫一條重點色的直線；雙欄時可以拖到另一欄的分頁列（一欄的最後一個分頁不能拖走）。
//! 放開時把「從哪一欄第幾個、到哪一欄第幾個縫」交給主視窗（[`Action::Move`]）；按 Esc（[`cancel_drag`]）、
//! 失去滑鼠（WM_CAPTURECHANGED）或在分頁列外面放開就取消。
//!
//! 拖到另一個 Stillfeather 視窗（主視窗或獨立視窗，各自是一個程序）的分頁列上：那個視窗畫插入線（[`peer_hover`]，
//! 由這邊 PostMessage [`WM_APP_TAB_PEER`] 通知），放開就把分頁移過去（[`Action::Merge`]，見 app/detach.rs）。
//! 主視窗唯一的分頁不能移走（拖它就是移動視窗）。
//!
//! 拖到這個視窗的分頁列外面時，游標旁跟著一張小卡片（[`show_ghost`]）：分頁的圖示與名稱，下面說明放開會怎樣
//! （開新視窗、移到另一個視窗、移動視窗），一看就知道手上拖的是分頁。

use super::anim;
use super::app;
use super::placeicons;
use super::sys::*;
use super::theme::{self, glyph, Buffered};
use super::util::*;
use feather_core::anim::Tween;
use feather_core::workspace::{strip_scroll, Side};

pub const TABS_CLASS: &str = "FeatherFiles.Tabs";
const GHOST_CLASS: &str = "FeatherFiles.TabGhost";
const HWND_TOPMOST: HWND = -1;
/// 拖曳卡片的不透明度（稍微透出底下，像拿在手上）
const GHOST_ALPHA: u8 = 238;
pub const WM_APP_TAB: u32 = WM_APP + 10;
/// 另一個 Stillfeather 視窗正把分頁拖到這個視窗的分頁列上：wParam 1 是在 lParam 的螢幕座標，0 是離開了（見 [`peer_hover`]）
pub const WM_APP_TAB_PEER: u32 = WM_APP + 22;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Select = 0,
    Close = 1,
    New = 2,
    Menu = 3,
    /// 拖曳分頁放開：index 是被拖的分頁；lparam 的 16～19 位元是目標欄、0～15 位元是目標的縫
    Move = 4,
    Detach = 5,
    /// 拖到另一個 Stillfeather 視窗的分頁列放開：lparam 是螢幕座標（見 [`peer_at`]）
    Merge = 6,
}

impl Action {
    pub fn from_bits(v: usize) -> Option<Action> {
        match v {
            0 => Some(Action::Select),
            1 => Some(Action::Close),
            2 => Some(Action::New),
            3 => Some(Action::Menu),
            4 => Some(Action::Move),
            5 => Some(Action::Detach),
            6 => Some(Action::Merge),
            _ => None,
        }
    }
}

/// 分頁標題前面的圖示
#[derive(Clone)]
pub struct TabIcon {
    pub glyph: char,
    /// Windows 樣式時的系統圖示（簡約樣式是 None；取不到時畫 `glyph`）
    pub system: Option<placeicons::Source>,
}

/// 畫分頁標題前面的圖示：`area` 是圖示那一格（靠左）
unsafe fn draw_tab_icon(dc: HDC, icon: Option<&TabIcon>, area: &RECT, color: COLORREF) {
    let t = app::theme();
    if let Some(source) = icon.and_then(|i| i.system.as_ref()) {
        let px = t.st(16);
        if placeicons::draw(dc, &RECT { right: area.left + px, ..*area }, source, px) {
            return;
        }
    }
    let glyph = icon.map_or(glyph::FOLDER, |i| i.glyph);
    theme::draw_text(dc, &glyph.to_string(), area, t.fonts.body_icon_small, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
}

/// 分頁列需要的資料（由 app 提供）。
pub struct Model {
    pub titles: Vec<String>,
    /// 鎖定的分頁：沒有關閉按鈕，那個位置畫鎖頭
    pub locked: Vec<bool>,
    /// 標題前面的圖示（資料夾、搜尋結果）
    pub icons: Vec<TabIcon>,
    pub selected: usize,
    /// 選取的分頁的外框顏色：和下面清單卡片的外框相同（雙欄時作用中的一欄是重點色）
    pub outline: COLORREF,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    None,
    Tab(usize),
    Close(usize),
    Plus,
    Prev,
    Next,
}

struct Data {
    side: Side,
    hot: Hit,
    pressed: Hit,
    tracking: bool,
    scroll: usize,
    /// 上次排版時的（目前分頁、分頁數、看得到幾個）：有變才把目前分頁翻進畫面，否則留在使用者翻到的位置
    seen: Option<(usize, usize, usize)>,
    /// 滾輪還沒湊滿一格的量（觸控板一次只給一點點）
    wheel: i32,
    /// 上次畫的選取分頁的左右範圍（含喇叭口）：換了位置時請主視窗重畫卡片上框被擦掉的那一段
    span: Option<(i32, i32)>,
    /// 各分頁的懸停底色
    hover: Vec<Tween>,
    /// 拖放時滑鼠下的分頁
    drop: Option<usize>,
    /// 按住分頁準備拖曳（或拖曳中）
    drag: Option<Drag>,
    /// 拖曳分頁時，這條分頁列上的插入位置（直線的 x）
    insert: Option<i32>,
}

#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    start: POINT,
    /// 已經移動超過拖曳距離
    active: bool,
}

/// 拖曳中的分頁列（按 Esc 時取消）
static DRAGGING: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 拖曳分頁時滑鼠下的另一個 Stillfeather 視窗（已經通知它畫插入線）
static PEER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 拖曳卡片的視窗（第一次用到時建立，之後只是顯示、隱藏）
static GHOST: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 拖曳卡片的細框要自己畫（Windows 10 沒有圓角外框）
static GHOST_FRAMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 拖曳卡片上的內容：圖示、分頁名稱、放開會怎樣
struct GhostText {
    icon: Option<TabIcon>,
    title: String,
    hint: String,
}

thread_local! {
    static GHOST_TEXT: std::cell::RefCell<Option<GhostText>> = const { std::cell::RefCell::new(None) };
}

struct Layout {
    tabs: Vec<(usize, RECT, RECT)>,
    plus: RECT,
    prev: Option<RECT>,
    next: Option<RECT>,
    can_prev: bool,
    can_next: bool,
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, TABS_CLASS, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS, tabs_proc, IDC_ARROW);
    register_class(hinst, GHOST_CLASS, CS_DROPSHADOW, ghost_proc, IDC_ARROW);
}

// ---------------------------------------------------------------- 拖曳卡片

/// 在游標右下方顯示拖曳卡片（不擋住游標下的視窗：滑鼠穿透，而且不在熱點上）
fn show_ghost(screen: POINT, icon: Option<TabIcon>, title: &str, hint: &str) {
    let t = app::theme();
    unsafe {
        let mut hwnd = GHOST.load(std::sync::atomic::Ordering::Relaxed);
        if hwnd == 0 || IsWindow(hwnd) == 0 {
            let class = wide(GHOST_CLASS);
            let name = wide(tr!("拖曳分頁", "Dragging a tab", "タブのドラッグ"));
            hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST,
                class.as_ptr(),
                name.as_ptr(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                app::main_hwnd(),
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if hwnd == 0 {
                return;
            }
            SetLayeredWindowAttributes(hwnd, 0, GHOST_ALPHA, LWA_ALPHA);
            let off: BOOL = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const BOOL as *const std::ffi::c_void, 4);
            let round: u32 = 2; // DWMWCP_ROUND
            let rounded = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const u32 as *const std::ffi::c_void, 4) >= 0;
            GHOST_FRAMED.store(!rounded, std::sync::atomic::Ordering::Relaxed);
            GHOST.store(hwnd, std::sync::atomic::Ordering::Relaxed);
        }
        let changed = GHOST_TEXT.with(|g| {
            let mut g = g.borrow_mut();
            let same = g.as_ref().is_some_and(|x| x.icon.as_ref().map(|i| (i.glyph, &i.system)) == icon.as_ref().map(|i| (i.glyph, &i.system)) && x.title == title && x.hint == hint);
            if !same {
                *g = Some(GhostText { icon, title: title.to_string(), hint: hint.to_string() });
            }
            !same
        });
        // 大小：圖示＋名稱一行、說明一行
        let hdc = GetDC(hwnd);
        let title_w = theme::text_width(hdc, title, t.fonts.body).min(t.st(260));
        let hint_w = theme::text_width(hdc, hint, t.fonts.body_small).min(t.st(300));
        ReleaseDC(hwnd, hdc);
        let pad = t.s(12);
        let w = pad + icon_width() + title_w.max(hint_w) + pad;
        let small_h = theme::line_height(t.fonts.body_small);
        let h = pad + t.fonts.body_height + t.s(3) + small_h + pad - t.s(2);
        // 放在游標右下方；靠近螢幕邊緣時換到另一邊
        let mut x = screen.x + t.s(16);
        let mut y = screen.y + t.s(20);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        if GetMonitorInfoW(MonitorFromPoint(screen, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            let work = mi.rcWork;
            if x + w > work.right {
                x = screen.x - t.s(8) - w;
            }
            if y + h > work.bottom {
                y = screen.y - t.s(8) - h;
            }
        }
        if changed {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

fn hide_ghost() {
    let hwnd = GHOST.load(std::sync::atomic::Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

unsafe extern "system" fn ghost_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => 3, // MA_NOACTIVATE
        WM_NCHITTEST => -1,    // HTTRANSPARENT：滑鼠穿過去
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rect = client_rect(hwnd);
            {
                let buf = Buffered::new(hdc, rect);
                let dc = buf.hdc;
                let t = app::theme();
                let p = &t.pal;
                theme::fill(dc, &rect, p.surface);
                GHOST_TEXT.with(|g| {
                    let Some(g) = g.borrow().as_ref().map(|g| (g.icon.clone(), g.title.clone(), g.hint.clone())) else { return };
                    let pad = t.s(12);
                    let line = RECT { left: pad, top: pad - t.s(1), right: rect.right - pad, bottom: pad - t.s(1) + t.fonts.body_height };
                    let ir = RECT { right: pad + icon_width(), ..line };
                    draw_tab_icon(dc, g.0.as_ref(), &ir, p.accent);
                    let tr = RECT { left: ir.right, ..line };
                    theme::draw_text(dc, &g.1, &tr, t.fonts.body, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                    let hr = RECT { left: pad, top: line.bottom + t.s(3), right: rect.right - pad, bottom: rect.bottom - pad + t.s(2) };
                    theme::draw_text(dc, &g.2, &hr, t.fonts.body_small, p.muted, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                });
                if GHOST_FRAMED.load(std::sync::atomic::Ordering::Relaxed) {
                    theme::round_rect(dc, &rect, 0, None, Some(theme::blend(p.ink, p.surface, 0.14)));
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn create(parent: HWND, side: Side) -> HWND {
    let data = Box::new(Data {
        side,
        hot: Hit::None,
        pressed: Hit::None,
        tracking: false,
        scroll: 0,
        seen: None,
        wheel: 0,
        span: None,
        hover: Vec::new(),
        drop: None,
        drag: None,
        insert: None,
    });
    let class = wide(TABS_CLASS);
    let name = wide(if side == Side::Left { tr!("左欄分頁", "Left pane tabs", "左ペインのタブ") } else { tr!("右欄分頁", "Right pane tabs", "右側のペインのタブ") });
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            10,
            10,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(data) as isize);
        hwnd
    }
}

unsafe fn data<'a>(hwnd: HWND) -> Option<&'a mut Data> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data).as_mut()
}

/// 分頁形狀的尺寸：上緣圓角的半徑、底下喇叭口的半徑、分頁頂端離分頁列上緣的距離
struct Shape {
    corner: i32,
    flare: i32,
    top: i32,
}

fn shape() -> Shape {
    let t = app::theme();
    Shape { corner: t.s(8), flare: t.s(7), top: t.s(5) }
}

fn layout(hwnd: HWND, d: &mut Data, model: &Model, hdc: HDC) -> Layout {
    let t = app::theme();
    let r = client_rect(hwnd);
    let top = shape().top;
    let bottom = r.bottom;
    // 第一個分頁的喇叭口要落在卡片上緣平直的地方（卡片的圓角半徑是 10），所以分頁從左邊縮進來一點
    let left = t.s(10) + shape().flare;
    let right = r.right - t.s(2);
    let plus_w = t.s(34);
    let arrow_w = t.s(26);
    // 分頁標題跟著「文字大小」放大（`body` 字型）：寬度也照同樣的比例
    let min_w = t.st(88);
    let max_w = t.st(220);
    let n = model.titles.len();
    let avail = (right - left - plus_w - t.s(4)).max(min_w);
    // 分頁少的時候短名稱（2025、2026…）也給寬一點，點得到分頁又不會誤按到 ×；分頁多了跟著縮回最窄
    let roomy = (avail / n.max(1) as i32).clamp(min_w, t.st(160));
    let natural: Vec<i32> = model
        .titles
        .iter()
        .map(|title| (theme::text_width(hdc, title, t.fonts.body) + t.st(12) + icon_width() + t.s(6 + 18 + 8)).clamp(min_w, max_w).max(roomy))
        .collect();
    let total: i32 = natural.iter().sum();
    let mut out = Layout { tabs: Vec::new(), plus: RECT::default(), prev: None, next: None, can_prev: false, can_next: false };
    if n == 0 {
        out.plus = RECT { left, top, right: left + plus_w, bottom };
        return out;
    }
    let shrink_w = (avail / n as i32).max(min_w);
    let (widths, first, count, scrolling) = if total <= avail {
        (natural, 0, n, false)
    } else if shrink_w * n as i32 <= avail {
        (natural.iter().map(|w| (*w).min(shrink_w)).collect(), 0, n, false)
    } else {
        let avail2 = avail - 2 * arrow_w;
        let visible = ((avail2 / min_w).max(1) as usize).min(n);
        let now = Some((model.selected, n, visible));
        d.scroll = strip_scroll(d.scroll, model.selected, n, visible, d.seen != now);
        d.seen = now;
        let w = (avail2 / visible as i32).max(min_w).min(max_w);
        (vec![w; n], d.scroll, visible, true)
    };
    if !scrolling {
        d.scroll = 0;
        d.seen = None;
    }
    let mut x = left;
    for (i, &width) in widths.iter().enumerate().skip(first).take(count) {
        let tab = RECT { left: x, top, right: x + width, bottom };
        // 鎖定的分頁按在鎖頭上就是按在分頁上：關閉按鈕的範圍是空的
        let close = if model.locked.get(i) == Some(&true) { RECT::default() } else { close_box(&tab) };
        out.tabs.push((i, tab, close));
        x += width;
    }
    if scrolling {
        let arrows_left = right - plus_w - 2 * arrow_w;
        out.prev = Some(RECT { left: arrows_left, top, right: arrows_left + arrow_w, bottom });
        out.next = Some(RECT { left: arrows_left + arrow_w, top, right: arrows_left + 2 * arrow_w, bottom });
        out.can_prev = first > 0;
        out.can_next = first + count < n;
        out.plus = RECT { left: right - plus_w, top, right, bottom };
    } else {
        out.plus = RECT { left: x + t.s(4), top, right: x + t.s(4) + plus_w, bottom };
    }
    out
}

/// 分頁右邊關閉按鈕（鎖定時是鎖頭）的位置
fn close_box(tab: &RECT) -> RECT {
    let t = app::theme();
    let size = t.s(18);
    let y = tab.top + (tab.height() - size) / 2 - t.s(1);
    RECT { left: tab.right - t.s(8) - size, top: y, right: tab.right - t.s(8), bottom: y + size }
}

/// 標題前面圖示佔的寬度（跟著文字大小）
fn icon_width() -> i32 {
    app::theme().st(22)
}

/// 選取的分頁（含兩側喇叭口）在分頁列上的左右範圍；看不到選取的分頁（捲到旁邊去）時是 None。
/// 主視窗畫清單卡片時把這一段的上框擦掉，分頁和卡片才連成一片。
pub fn active_span(hwnd: HWND) -> Option<(i32, i32)> {
    unsafe {
        let d = data(hwnd)?;
        with_layout(hwnd, d, |_, l, model| span_of(l, model))
    }
}

fn span_of(l: &Layout, model: &Model) -> Option<(i32, i32)> {
    let f = shape().flare;
    l.tabs.iter().find(|(i, _, _)| *i == model.selected).map(|(_, tab, _)| (tab.left - f, tab.right + f))
}

/// 請主視窗重畫分頁列正下方那一條（清單卡片的上框）
unsafe fn invalidate_card_edge(hwnd: HWND) {
    let parent = GetParent(hwnd);
    if parent == 0 {
        return;
    }
    let mut r = RECT::default();
    GetWindowRect(hwnd, &mut r);
    let mut tl = POINT { x: r.left, y: r.bottom };
    ScreenToClient(parent, &mut tl);
    let band = RECT { left: tl.x, top: tl.y - 1, right: tl.x + r.width(), bottom: tl.y + app::theme().s(3) };
    InvalidateRect(parent, &band, 0);
}

/// Chrome 那樣的分頁形狀：上緣兩個圓角，底下兩側往外彎成喇叭口，底邊開著（接到下面的卡片）。
/// 以 `fill` 填滿，沿著外形描 `outline`（底邊不描）。
fn tab_shape(dc: HDC, x0: i32, x1: i32, top: i32, bottom: i32, fill: COLORREF, outline: Option<COLORREF>) {
    let s = shape();
    let body = RECT { left: x0, top, right: x1, bottom };
    super::smooth::tab(dc, &body, s.corner, s.flare, fill, outline);
}

fn hit_test(l: &Layout, x: i32, y: i32) -> Hit {
    if l.plus.contains(x, y) {
        return Hit::Plus;
    }
    if l.prev.is_some_and(|r| r.contains(x, y)) {
        return Hit::Prev;
    }
    if l.next.is_some_and(|r| r.contains(x, y)) {
        return Hit::Next;
    }
    for (i, tab, close) in &l.tabs {
        if close.contains(x, y) {
            return Hit::Close(*i);
        }
        if tab.contains(x, y) {
            return Hit::Tab(*i);
        }
    }
    Hit::None
}

unsafe fn with_layout<R>(hwnd: HWND, d: &mut Data, f: impl FnOnce(&mut Data, &Layout, &Model) -> R) -> R {
    let model = app::tab_model(d.side);
    let hdc = GetDC(hwnd);
    let l = layout(hwnd, d, &model, hdc);
    ReleaseDC(hwnd, hdc);
    f(d, &l, &model)
}

/// 拖放用：螢幕座標下的分頁索引。
pub fn drop_hit(hwnd: HWND, screen: POINT) -> Option<usize> {
    let mut p = screen;
    unsafe {
        ScreenToClient(hwnd, &mut p);
        let d = data(hwnd)?;
        match with_layout(hwnd, d, |_, l, _| hit_test(l, p.x, p.y)) {
            Hit::Tab(i) | Hit::Close(i) => Some(i),
            _ => None,
        }
    }
}

/// 標示拖放中的分頁；None 清除。
pub fn set_drop(hwnd: HWND, index: Option<usize>) {
    unsafe {
        if let Some(d) = data(hwnd) {
            if d.drop != index {
                d.drop = index;
                invalidate(hwnd);
            }
        }
    }
}

/// 拖曳分頁中按了 Esc：取消拖曳。有在拖曳時回傳 true（按鍵不再做別的事）。
pub fn cancel_drag() -> bool {
    let hwnd = DRAGGING.load(std::sync::atomic::Ordering::Relaxed);
    if hwnd == 0 {
        return false;
    }
    unsafe {
        if let Some(d) = data(hwnd) {
            if d.drag.is_some_and(|g| g.active) {
                end_drag(hwnd, d);
                return true;
            }
        }
    }
    false
}

/// 設定分頁列 `strip` 的插入線。`strip` 就是正在處理訊息的這一條（`hwnd`）時直接改 `d`，不再取一次它的資料。
unsafe fn insert_on(hwnd: HWND, d: &mut Data, strip: HWND, x: Option<i32>) {
    if strip == hwnd {
        if d.insert != x {
            d.insert = x;
            invalidate(hwnd);
        }
    } else {
        set_insert(strip, x);
    }
}

/// 結束拖曳（放開、取消都走這裡）：清掉兩條分頁列上的插入線、放開滑鼠
unsafe fn end_drag(hwnd: HWND, d: &mut Data) {
    d.drag = None;
    DRAGGING.store(0, std::sync::atomic::Ordering::Relaxed);
    hover_peer(None, POINT::default());
    hide_ghost();
    for side in [Side::Left, Side::Right] {
        let strip = app::tab_strip(side);
        if strip != 0 {
            insert_on(hwnd, d, strip, None);
        }
    }
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
}

fn set_insert(hwnd: HWND, x: Option<i32>) {
    unsafe {
        if let Some(d) = data(hwnd) {
            if d.insert != x {
                d.insert = x;
                invalidate(hwnd);
            }
        }
    }
}

unsafe fn detach_at(strip: HWND, screen: POINT) -> bool {
    let main = app::main_hwnd();
    let mut bounds = RECT::default();
    if GetWindowRect(main, &mut bounds) != 0 && !bounds.contains(screen.x, screen.y) { return true; }
    // On a maximized single monitor there may be no reachable point outside the window.
    IsZoomed(main) != 0 && GetWindowRect(strip, &mut bounds) != 0 && screen.y > bounds.bottom + app::theme().s(48)
}

/// 螢幕座標 `screen` 在分頁列 `strip` 上（上下多留一點，拖的時候不必剛好在分頁列裡）時：第幾個縫、插入線的 x
unsafe fn gap_at(strip: HWND, d: &mut Data, screen: POINT) -> Option<(usize, i32)> {
    if IsWindowVisible(strip) == 0 {
        return None;
    }
    let mut p = screen;
    ScreenToClient(strip, &mut p);
    let r = client_rect(strip);
    let slack = app::theme().s(16);
    if p.x < r.left || p.x >= r.right || p.y < r.top - slack || p.y >= r.bottom + slack {
        return None;
    }
    Some(with_layout(strip, d, |_, l, _| {
        let mut x = 0;
        for (i, tab, _) in &l.tabs {
            if p.x < (tab.left + tab.right) / 2 {
                return (*i, tab.left);
            }
            x = tab.right;
        }
        (l.tabs.last().map_or(0, |(i, _, _)| i + 1), x)
    }))
}

/// 拖曳到 `screen` 時的目標：哪一條分頁列、第幾個縫、插入線的 x。同一欄放回原位（拖了等於沒動）、
/// 拖走一欄的最後一個分頁、不在分頁列上時回傳 None。
unsafe fn drag_target(hwnd: HWND, own: &mut Data, index: usize, screen: POINT) -> Option<(Side, usize, HWND, i32)> {
    let from = own.side;
    for side in [Side::Left, Side::Right] {
        let strip = app::tab_strip(side);
        if strip == 0 {
            continue;
        }
        // 這一條就是正在處理訊息的分頁列：用手上的資料，不再取一次
        let Some(d) = (if strip == hwnd { Some(&mut *own) } else { data(strip) }) else { continue };
        let Some((gap, x)) = gap_at(strip, d, screen) else { continue };
        if side == from {
            if gap == index || gap == index + 1 {
                return None;
            }
        } else if app::tab_model(from).titles.len() < 2 {
            // 那一欄只剩這個分頁：拖走就空了
            return None;
        }
        return Some((side, gap, strip, x));
    }
    None
}

// ---------------------------------------------------------------- 拖到另一個 Stillfeather 視窗

/// 螢幕座標 `screen` 底下是另一個 Stillfeather 視窗（主視窗或獨立視窗，不是自己、不是選擇器）的分頁列時，回傳那個視窗。
/// 這個視窗的分頁不能移走時（主視窗唯一的分頁）也是 None。
pub fn peer_at(screen: POINT) -> Option<HWND> {
    if !app::tab_can_leave() {
        return None;
    }
    unsafe {
        let child = WindowFromPoint(screen);
        let root = if child == 0 { 0 } else { GetAncestor(child, GA_ROOT) };
        if root == 0 || root == app::main_hwnd() || !is_stillfeather_window(root) {
            return None;
        }
        // 只在它的分頁列上（上下多留一點，同自己視窗裡的拖曳）；看不見的（單欄時的右欄）不算
        let class = wide(TABS_CLASS);
        let slack = app::theme().s(16);
        let mut strip = FindWindowExW(root, 0, class.as_ptr(), std::ptr::null());
        while strip != 0 {
            let mut r = RECT::default();
            if IsWindowVisible(strip) != 0
                && GetWindowRect(strip, &mut r) != 0
                && screen.x >= r.left
                && screen.x < r.right
                && screen.y >= r.top - slack
                && screen.y < r.bottom + slack
            {
                return Some(root);
            }
            strip = FindWindowExW(root, strip, class.as_ptr(), std::ptr::null());
        }
        None
    }
}

/// 主視窗或獨立視窗（視窗類別名稱含使用者名稱，見 instance::main_class）
unsafe fn is_stillfeather_window(hwnd: HWND) -> bool {
    let mut buf = [0u16; 256];
    let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if n <= 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buf[..n as usize]);
    let main = super::instance::main_class();
    class == main || class == format!("{main}.Detached")
}

/// 拖曳中：通知滑鼠下的另一個 Stillfeather 視窗畫插入線；換了視窗或離開時請原來那個清掉
fn hover_peer(peer: Option<HWND>, screen: POINT) {
    let now = peer.unwrap_or(0);
    let before = PEER.swap(now, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        if before != 0 && before != now {
            PostMessageW(before, WM_APP_TAB_PEER, 0, 0);
        }
        if now != 0 {
            PostMessageW(now, WM_APP_TAB_PEER, 1, point_lparam(screen));
        }
    }
}

fn point_lparam(p: POINT) -> LPARAM {
    ((p.x as u16 as u32) | ((p.y as u16 as u32) << 16)) as i32 as LPARAM
}

/// 另一個 Stillfeather 視窗正把分頁拖到這裡（[`WM_APP_TAB_PEER`]）：在螢幕座標 `screen` 底下的分頁列畫插入線；None 時清掉
pub fn peer_hover(screen: Option<POINT>) {
    let mut hit = false;
    for side in [Side::Left, Side::Right] {
        let strip = app::tab_strip(side);
        if strip == 0 {
            continue;
        }
        unsafe {
            let Some(d) = data(strip) else { continue };
            let x = if hit { None } else { screen.and_then(|p| gap_at(strip, d, p)).map(|(_, x)| x) };
            hit |= x.is_some();
            if d.insert != x {
                d.insert = x;
                invalidate(strip);
            }
        }
    }
}

/// 另一個 Stillfeather 視窗的分頁放在螢幕座標 `screen`：放進哪一欄的第幾個縫（不在分頁列上時是 None）
pub fn peer_drop_target(screen: POINT) -> Option<(Side, usize)> {
    for side in [Side::Left, Side::Right] {
        let strip = app::tab_strip(side);
        if strip == 0 {
            continue;
        }
        unsafe {
            let Some(d) = data(strip) else { continue };
            if let Some((gap, _)) = gap_at(strip, d, screen) {
                return Some((side, gap));
            }
        }
    }
    None
}

/// 請主視窗切換到某個分頁（拖放時停在分頁上）。
pub fn request_select(side: Side, index: usize) {
    post(side, Action::Select, index, 0);
}

fn post(side: Side, action: Action, index: usize, lparam: LPARAM) {
    let wparam = (side.index()) | ((action as usize) << 4) | (index << 8);
    unsafe {
        PostMessageW(app::main_hwnd(), WM_APP_TAB, wparam, lparam);
    }
}

fn screen_lparam(hwnd: HWND, x: i32, y: i32) -> LPARAM {
    let mut p = POINT { x, y };
    unsafe {
        ClientToScreen(hwnd, &mut p);
    }
    ((p.x as u16 as u32) | ((p.y as u16 as u32) << 16)) as i32 as LPARAM
}

/// 翻動分頁列（負的往左）；滑鼠底下換了分頁，懸停也跟著更新
unsafe fn scroll_by(hwnd: HWND, d: &mut Data, step: isize, at: POINT) {
    d.scroll = d.scroll.saturating_add_signed(step);
    d.hot = with_layout(hwnd, d, |_, l, _| hit_test(l, at.x, at.y));
    invalidate(hwnd);
}

unsafe extern "system" fn tabs_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = data(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, d);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !d.tracking {
                track_mouse_leave(hwnd);
                d.tracking = true;
            }
            if let Some(mut g) = d.drag {
                let moved = (x - g.start.x).abs() > GetSystemMetrics(SM_CXDRAG) || (y - g.start.y).abs() > GetSystemMetrics(SM_CYDRAG);
                if !g.active && moved {
                    g.active = true;
                    DRAGGING.store(hwnd, std::sync::atomic::Ordering::Relaxed);
                }
                if g.active {
                    let mut screen = POINT { x, y };
                    ClientToScreen(hwnd, &mut screen);
                    // 另一個 Stillfeather 視窗蓋在這裡、滑鼠在它的分頁列上：移到那個視窗
                    let peer = peer_at(screen);
                    let target = if peer.is_some() { None } else { drag_target(hwnd, d, g.index, screen) };
                    for side in [Side::Left, Side::Right] {
                        let strip = app::tab_strip(side);
                        if strip != 0 {
                            insert_on(hwnd, d, strip, target.filter(|t| t.2 == strip).map(|t| t.3));
                        }
                    }
                    hover_peer(peer, screen);
                    let outside = detach_at(hwnd, screen);
                    SetCursor(load_cursor(if target.is_some() || outside || peer.is_some() { IDC_ARROW } else { IDC_NO }));
                    // 不在自己的分頁列上：游標旁顯示拖著的分頁，說明放開會怎樣
                    if target.is_some() {
                        hide_ghost();
                    } else {
                        let model = app::tab_model(d.side);
                        let title = model.titles.get(g.index).map(String::as_str).unwrap_or("");
                        let icon = model.icons.get(g.index).cloned();
                        let hint = if peer.is_some() {
                            tr!("放開：移到這個視窗", "Release to move it to this window", "離すとこのウィンドウへ移動")
                        } else if outside && app::sole_tab() {
                            tr!("放開：把視窗移到這裡", "Release to move the window here", "離すとウィンドウをここへ移動")
                        } else if outside {
                            tr!("放開：在新視窗開啟", "Release to open it in a new window", "離すと新しいウィンドウで開く")
                        } else {
                            tr!("拖到分頁列調整順序，或拖出視窗開新視窗", "Drag onto the tabs to reorder, or out of the window for a new window", "タブ上にドラッグして並べ替えるか、ウィンドウの外にドラッグして新しいウィンドウで開きます")
                        };
                        show_ghost(screen, icon, title, hint);
                    }
                }
                d.drag = Some(g);
                if g.active {
                    return 0;
                }
            }
            let hit = with_layout(hwnd, d, |_, l, _| hit_test(l, x, y));
            if hit != d.hot {
                d.hot = hit;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            // 別的視窗拿走了滑鼠（例如跳出了對話方塊）：取消拖曳
            if d.drag.is_some() && lparam != hwnd {
                end_drag(hwnd, d);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            d.tracking = false;
            d.hot = Hit::None;
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN => {
            let hit = with_layout(hwnd, d, |_, l, _| hit_test(l, x, y));
            d.pressed = hit;
            match hit {
                Hit::Tab(i) => {
                    post(d.side, Action::Select, i, 0);
                    // 可能是要拖曳調整順序：移動超過拖曳距離才開始
                    d.drag = Some(Drag { index: i, start: POINT { x, y }, active: false });
                    SetCapture(hwnd);
                }
                Hit::Prev => scroll_by(hwnd, d, -1, POINT { x, y }),
                Hit::Next => scroll_by(hwnd, d, 1, POINT { x, y }),
                Hit::None => post(d.side, Action::Select, usize::MAX >> 8, 0),
                _ => {}
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if let Some(g) = d.drag {
                end_drag(hwnd, d);
                if g.active {
                    let mut point = POINT { x, y };
                    ClientToScreen(hwnd, &mut point);
                    if peer_at(point).is_some() {
                        post(d.side, Action::Merge, g.index, screen_lparam(hwnd, x, y));
                    } else if detach_at(hwnd, point) {
                        post(d.side, Action::Detach, g.index, screen_lparam(hwnd, x, y));
                    } else if let Some((to, gap, _, _)) = drag_target(hwnd, d, g.index, point) {
                        post(d.side, Action::Move, g.index, ((to.index() << 16) | gap.min(0xFFFF)) as LPARAM);
                    }
                    d.pressed = Hit::None;
                    return 0;
                }
            }
            let hit = with_layout(hwnd, d, |_, l, _| hit_test(l, x, y));
            if hit == d.pressed {
                match hit {
                    Hit::Close(i) => post(d.side, Action::Close, i, 0),
                    Hit::Plus => post(d.side, Action::New, 0, 0),
                    _ => {}
                }
            }
            d.pressed = Hit::None;
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            match with_layout(hwnd, d, |_, l, _| hit_test(l, x, y)) {
                Hit::None => post(d.side, Action::New, 0, 0),
                // 連按箭頭時第二下是這個訊息，不能漏掉
                Hit::Prev => scroll_by(hwnd, d, -1, POINT { x, y }),
                Hit::Next => scroll_by(hwnd, d, 1, POINT { x, y }),
                _ => {}
            }
            return 0;
        }
        WM_MBUTTONUP => {
            if let Hit::Tab(i) | Hit::Close(i) = with_layout(hwnd, d, |_, l, _| hit_test(l, x, y)) {
                post(d.side, Action::Close, i, 0);
            }
            return 0;
        }
        WM_RBUTTONUP => {
            let index = match with_layout(hwnd, d, |_, l, _| hit_test(l, x, y)) {
                Hit::Tab(i) | Hit::Close(i) => i,
                _ => usize::MAX >> 8,
            };
            post(d.side, Action::Menu, index, screen_lparam(hwnd, x, y));
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = (hiword(wparam) as i16) as i32;
            // 放不下時滾輪是翻著看（同兩顆箭頭）；全部看得到時照舊切換分頁
            if with_layout(hwnd, d, |_, l, _| l.prev.is_some()) {
                d.wheel += delta;
                let notches = d.wheel / 120;
                d.wheel -= notches * 120;
                if notches != 0 {
                    let mut at = POINT { x, y };
                    ScreenToClient(hwnd, &mut at);
                    scroll_by(hwnd, d, -(notches as isize), at);
                }
                return 0;
            }
            let model = app::tab_model(d.side);
            if !model.titles.is_empty() {
                let n = model.titles.len() as isize;
                let next = (model.selected as isize + if delta < 0 { 1 } else { -1 }).rem_euclid(n) as usize;
                post(d.side, Action::Select, next, 0);
            }
            return 0;
        }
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

/// Chrome 樣式的分頁列：選取的分頁是和清單卡片連成一片的分頁形狀，其他分頁只有圖示與標題（滑鼠停著時有淡底色）。
unsafe fn paint(hwnd: HWND, d: &mut Data) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let t = app::theme();
        let p = &t.pal;
        theme::fill(dc, &rect, p.background);
        let model = app::tab_model(d.side);
        let l = layout(hwnd, d, &model, dc);
        let mut busy = false;
        if d.hover.len() != model.titles.len() {
            d.hover.resize(model.titles.len(), Tween::new(0.0));
        }
        let sh = shape();
        let bottom = rect.bottom;
        // 先畫沒選取的分頁的底色：沒有底色，滑鼠停著時淡淡的圓角底色，拖放目標加上重點色外框
        let mut hover_of = vec![0.0f32; model.titles.len()];
        for (i, tab, _) in &l.tabs {
            let selected = *i == model.selected;
            let hot = matches!(d.hot, Hit::Tab(h) | Hit::Close(h) if h == *i);
            let hv = match d.hover.get_mut(*i) {
                Some(tw) => {
                    anim::to(tw, (hot && !selected) as u8 as f32, anim::HOVER_MS);
                    busy |= anim::running(tw);
                    anim::value(tw)
                }
                None => 0.0,
            };
            if let Some(v) = hover_of.get_mut(*i) {
                *v = hv;
            }
            let pill = RECT { left: tab.left + t.s(3), top: sh.top + t.s(1), right: tab.right - t.s(3), bottom: bottom - t.s(4) };
            if d.drop == Some(*i) {
                theme::round_rect(dc, &pill, t.s(14), Some(theme::blend(p.selected_tint, p.background, 0.7)), Some(p.accent));
            } else if hv > 0.001 {
                theme::round_rect(dc, &pill, t.s(14), Some(anim::mix(p.background, p.chip, hv)), None);
            }
        }
        // 選取的分頁：和下面清單卡片同色的分頁形狀（喇叭口伸進隔壁分頁的邊上，蓋過隔壁的懸停底色）
        if let Some((_, tab, _)) = l.tabs.iter().find(|(i, _, _)| *i == model.selected) {
            tab_shape(dc, tab.left, tab.right, sh.top, bottom, p.surface, Some(model.outline));
        }
        // 選取的分頁換了位置（換分頁、捲動、視窗縮放）：主視窗重畫卡片上框，擦掉的那一段跟著移動
        let span = span_of(&l, &model);
        if span != d.span {
            d.span = span;
            invalidate_card_edge(hwnd);
        }
        // 圖示、標題與關閉按鈕
        for (i, tab, close) in &l.tabs {
            let selected = *i == model.selected;
            let hot = matches!(d.hot, Hit::Tab(h) | Hit::Close(h) if h == *i);
            let hv = hover_of.get(*i).copied().unwrap_or(0.0);
            let dropping = d.drop == Some(*i);
            let title = model.titles.get(*i).map(String::as_str).unwrap_or("");
            // 夠寬時每個分頁都有關閉按鈕（同 Chrome）；窄的只有選取或滑鼠停著的才有
            let locked = model.locked.get(*i) == Some(&true);
            let show_close = !locked && (selected || hot || tab.width() >= t.st(120));
            let content = RECT { top: sh.top, bottom, ..*tab };
            let ink = if selected || dropping { p.ink } else { anim::mix(p.muted, p.ink, hv) };
            let ir = RECT { left: tab.left + t.st(12), right: tab.left + t.st(12) + icon_width(), ..content };
            draw_tab_icon(dc, model.icons.get(*i), &ir, ink);
            let text_right = if show_close || locked { close_box(tab).left - t.s(2) } else { tab.right - t.s(10) };
            let tr = RECT { left: ir.right, right: text_right, ..content };
            theme::draw_text(dc, title, &tr, t.fonts.body, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            if locked {
                theme::draw_text(dc, &glyph::LOCK.to_string(), &close_box(tab), t.fonts.icon_small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            if show_close {
                let close_hot = d.hot == Hit::Close(*i);
                if close_hot {
                    let under = if selected { p.surface } else { anim::mix(p.background, p.chip, hv) };
                    theme::circle(dc, close, Some(theme::blend(p.ink, under, 0.1)), None);
                }
                let c = if close_hot { p.ink } else { p.muted };
                theme::draw_text(dc, &glyph::CLOSE.to_string(), close, t.fonts.icon_small, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
        // 拖曳分頁時的插入位置：重點色直線
        if let Some(x) = d.insert {
            let w = t.s(3);
            let line = RECT { left: x - w / 2, top: t.s(5), right: x - w / 2 + w, bottom: rect.bottom - t.s(7) };
            theme::round_rect(dc, &line, w, Some(p.accent), None);
        }
        if busy {
            anim::request_frame(hwnd);
        }
        let draw_round = |r: &RECT, g: char, hot: bool, enabled: bool, filled: bool| {
            let size = t.s(26);
            let c = RECT::new(r.left + (r.width() - size) / 2, r.top + (r.height() - size) / 2 - t.s(3), size, size);
            let fill = if hot && enabled { theme::blend(p.ink, p.surface, 0.07) } else { p.surface };
            if filled || (hot && enabled) {
                theme::circle(dc, &c, Some(fill), Some(p.line));
            }
            let color = if enabled { p.ink } else { theme::blend(p.ink, p.background, 0.3) };
            theme::draw_text(dc, &g.to_string(), &c, t.fonts.icon_small, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        };
        if let Some(r) = l.prev {
            draw_round(&r, glyph::CHEVRON_LEFT, d.hot == Hit::Prev, l.can_prev, false);
        }
        if let Some(r) = l.next {
            draw_round(&r, glyph::CHEVRON_RIGHT, d.hot == Hit::Next, l.can_next, false);
        }
        draw_round(&l.plus, glyph::ADD, d.hot == Hit::Plus, true, true);
    }
    EndPaint(hwnd, &ps);
}
