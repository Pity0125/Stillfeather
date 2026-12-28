//! 篩選籤列（參考圖的「All 15 · Pop 3 · Lo-fi 5…」）：依類型篩選目前清單
//! （全部／資料夾／圖片／文件／影音／壓縮檔／其他，附數量與色點），和動作按鈕放在同一列（見 App::relayout）。
//! 類型篩選籤之後是「日期 ▾」「大小 ▾」兩個下拉按鈕（選單由主視窗開，見 App::date_menu）：選了條件時按鈕
//! 顯示條件（「本週 ×」），按 × 清除。搜尋範圍（這個資料夾／含子資料夾／整台電腦）集中在搜尋框裡的「範圍」選單，
//! 原本搜尋時右側的「含子資料夾」已併過去。
//! 排序原本也在這裡（A–Z／最新／大小），和「排序」選單重複，已併入選單。
//! 操作以 PostMessage 交給主視窗處理。

use super::anim;
use super::app;
use super::sys::*;
use super::theme::{self, glyph, Buffered};
use super::util::*;
use feather_core::anim::Tween;
use feather_core::category::{self, Category};

pub const CHIPS_CLASS: &str = "FeatherFiles.Chips";
pub const WM_APP_CHIP: u32 = WM_APP + 11;

pub const ACTION_FILTER: usize = 0;
/// 開啟「日期」「大小」或「狀態」選單（value 是 [`Which`]）
pub const ACTION_MENU: usize = 3;
/// 按了下拉按鈕上的 ×
pub const ACTION_CLEAR: usize = 4;

/// 下拉按鈕：日期、大小或狀態
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Date = 0,
    Size = 1,
    Status = 2,
}

impl Which {
    pub fn from_index(i: usize) -> Option<Which> {
        match i {
            0 => Some(Which::Date),
            1 => Some(Which::Size),
            2 => Some(Which::Status),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Which::Date => tr!("日期", "Date", "日付"),
            Which::Size => tr!("大小", "Size", "サイズ"),
            Which::Status => tr!("狀態", "Status", "状態"),
        }
    }
}

pub struct Model {
    pub counts: [usize; category::COUNT],
    pub filter: Category,
    /// 「日期」「大小」「狀態」按鈕目前的條件（「本週」「> 1 GB」「逾期」）；None 是不限
    pub conditions: [Option<String>; 3],
    /// 清單裡有設了狀態的項目，或正在用狀態篩選：顯示「狀態」按鈕
    pub status: bool,
}

impl Model {
    /// 要顯示的下拉按鈕
    fn drops(&self) -> &'static [Which] {
        if self.status {
            &[Which::Date, Which::Size, Which::Status]
        } else {
            &[Which::Date, Which::Size]
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    None,
    Filter(Category),
    Menu(Which),
    Clear(Which),
}

struct Data {
    hot: Hit,
    tracking: bool,
    /// 第一次繪製時直接套用目前狀態，不播放動畫。
    ready: bool,
    /// 各類型篩選籤的「作用中」與懸停程度
    active: [Tween; category::COUNT],
    hover: [Tween; category::COUNT],
    /// 「日期」「大小」「狀態」按鈕：有條件（實心）、懸停
    drop_active: [Tween; 3],
    drop_hover: [Tween; 3],
    /// 哪個按鈕的選單正開著（按鈕維持按下的樣子）
    menu_open: Option<Which>,
}

struct Layout {
    filters: Vec<(Category, RECT)>,
    /// 「日期」「大小」按鈕，與有條件時的 ×
    drops: Vec<(Which, RECT, Option<RECT>)>,
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CHIPS_CLASS, CS_HREDRAW | CS_VREDRAW, chips_proc, IDC_HAND);
}

pub fn create(parent: HWND) -> HWND {
    let data = Box::new(Data {
        hot: Hit::None,
        tracking: false,
        ready: false,
        active: [Tween::new(0.0); category::COUNT],
        hover: [Tween::new(0.0); category::COUNT],
        drop_active: [Tween::new(0.0); 3],
        drop_hover: [Tween::new(0.0); 3],
        menu_open: None,
    });
    let class = wide(CHIPS_CLASS);
    let name = wide(tr!("類型篩選", "Type filters", "種類フィルター"));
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

fn chip_text(c: Category, count: usize) -> (String, String) {
    (c.label().to_string(), feather_core::format::group_digits(count as u64))
}

/// 要顯示的篩選籤與各自的寬度
fn chip_widths(model: &Model, hdc: HDC) -> Vec<(Category, i32)> {
    let t = app::theme();
    category::ALL
        .into_iter()
        .filter(|c| *c == Category::All || model.counts[c.index()] > 0 || model.filter == *c)
        .map(|c| {
            let (label, num) = chip_text(c, model.counts[c.index()]);
            let dot = if c == Category::All { 0 } else { t.s(14) };
            (c, t.s(14) + dot + theme::text_width(hdc, &label, t.fonts.body) + t.s(7) + theme::text_width(hdc, &num, t.fonts.body_small_bold) + t.s(14))
        })
        .collect()
}

/// 下拉按鈕的文字：有條件時是條件，否則是「日期」「大小」
fn drop_text(model: &Model, w: Which) -> &str {
    model.conditions[w as usize].as_deref().unwrap_or(w.label())
}

/// 下拉按鈕右邊的箭頭或 × 的寬度
fn drop_glyph_width() -> i32 {
    let t = app::theme();
    t.s(10).max(t.fonts.body_height * 3 / 4)
}

fn drop_width(model: &Model, w: Which, hdc: HDC) -> i32 {
    let t = app::theme();
    let font = if model.conditions[w as usize].is_some() { t.fonts.body_bold } else { t.fonts.body };
    t.s(14) + theme::text_width(hdc, drop_text(model, w), font) + t.s(6) + drop_glyph_width() + t.s(12)
}

/// 全部篩選籤不必省略時需要的寬度：主視窗用來決定同一列的動作按鈕要不要只顯示圖示
pub fn natural_width(hwnd: HWND, model: &Model) -> i32 {
    let t = app::theme();
    unsafe {
        let hdc = GetDC(hwnd);
        let chips: i32 = chip_widths(model, hdc).iter().map(|(_, w)| w + t.s(8)).sum();
        let drops: i32 = model.drops().iter().map(|w| drop_width(model, *w, hdc) + t.s(8)).sum();
        ReleaseDC(hwnd, hdc);
        chips + drops
    }
}

fn layout(hwnd: HWND, model: &Model, hdc: HDC) -> Layout {
    let t = app::theme();
    let r = client_rect(hwnd);
    // 文字大小放大時籤也跟著加高
    let h = t.s(32).max(t.fonts.body_height + t.s(10)).min(r.height());
    let y = (r.height() - h) / 2;
    // 類型篩選籤，放不下的省略；後面一定留下拉按鈕的位置
    let limit = r.right;
    let drop_ws: Vec<(Which, i32)> = model.drops().iter().map(|&w| (w, drop_width(model, w, hdc))).collect();
    let drops_total: i32 = drop_ws.iter().map(|(_, w)| w + t.s(8)).sum();
    let mut filters = Vec::new();
    let mut x = 0;
    let widths = chip_widths(model, hdc);
    let too_wide = |x: i32, w: i32| x + w + t.s(8) + drops_total > limit + t.s(8);
    for &(c, w) in &widths {
        if too_wide(x, w) {
            break;
        }
        filters.push((c, RECT { left: x, top: y, right: x + w, bottom: y + h }));
        x += w + t.s(8);
    }
    // 多了「狀態」籤才放不下的：正在用的類型籤不能跟著不見，改收它前面的
    if model.status && !filters.iter().any(|(c, _)| *c == model.filter) {
        if let Some(&(c, w)) = widths.iter().find(|(c, _)| *c == model.filter) {
            while filters.len() > 1 && too_wide(x, w) {
                if let Some((_, gone)) = filters.pop() {
                    x = gone.left;
                }
            }
            filters.push((c, RECT { left: x, top: y, right: x + w, bottom: y + h }));
            x += w + t.s(8);
        }
    }
    let mut drops = Vec::new();
    for (which, w) in drop_ws {
        let rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
        let clear = model.conditions[which as usize].is_some().then(|| {
            let g = drop_glyph_width() + t.s(10);
            RECT { left: rect.right - t.s(6) - g, right: rect.right - t.s(4), ..rect }
        });
        drops.push((which, rect, clear));
        x += w + t.s(8);
    }
    Layout { filters, drops }
}

/// 「日期」「大小」按鈕在螢幕上的位置（選單開在它下面）
pub fn anchor(hwnd: HWND, which: Which) -> Option<RECT> {
    unsafe {
        let model = app::chip_model();
        let hdc = GetDC(hwnd);
        let l = layout(hwnd, &model, hdc);
        ReleaseDC(hwnd, hdc);
        let r = l.drops.iter().find(|(w, _, _)| *w == which)?.1;
        let mut tl = POINT { x: r.left, y: r.top };
        ClientToScreen(hwnd, &mut tl);
        Some(RECT { left: tl.x, top: tl.y, right: tl.x + r.width(), bottom: tl.y + r.height() })
    }
}

/// 選單開著時讓按鈕維持按下的樣子（None：關了）
pub fn set_menu_open(hwnd: HWND, which: Option<Which>) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.menu_open = which;
            if which.is_none() {
                // 選單開著時收不到滑鼠離開的通知：先當作離開，滑鼠還在上面時下一次移動會再亮起
                d.hot = Hit::None;
                d.tracking = false;
            }
        }
    }
    invalidate(hwnd);
}

fn hit_test(l: &Layout, x: i32, y: i32) -> Hit {
    for (c, r) in &l.filters {
        if r.contains(x, y) {
            return Hit::Filter(*c);
        }
    }
    for (w, r, clear) in &l.drops {
        if clear.is_some_and(|c| c.contains(x, y)) {
            return Hit::Clear(*w);
        }
        if r.contains(x, y) {
            return Hit::Menu(*w);
        }
    }
    Hit::None
}

fn post(action: usize, value: usize) {
    unsafe {
        PostMessageW(app::main_hwnd(), WM_APP_CHIP, action | (value << 8), 0);
    }
}

unsafe fn current_hit(hwnd: HWND, x: i32, y: i32) -> Hit {
    let model = app::chip_model();
    let hdc = GetDC(hwnd);
    let l = layout(hwnd, &model, hdc);
    ReleaseDC(hwnd, hdc);
    hit_test(&l, x, y)
}

unsafe extern "system" fn chips_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = data(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, d);
            return 0;
        }
        WM_SETCURSOR => {
            let mut p = cursor_pos();
            ScreenToClient(hwnd, &mut p);
            let cursor = if current_hit(hwnd, p.x, p.y) == Hit::None { IDC_ARROW } else { IDC_HAND };
            SetCursor(load_cursor(cursor));
            return 1;
        }
        WM_MOUSEMOVE => {
            if !d.tracking {
                track_mouse_leave(hwnd);
                d.tracking = true;
            }
            let hit = current_hit(hwnd, x, y);
            if hit != d.hot {
                d.hot = hit;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            d.tracking = false;
            d.hot = Hit::None;
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONUP => {
            match current_hit(hwnd, x, y) {
                Hit::Filter(c) => post(ACTION_FILTER, c.index()),
                Hit::Menu(w) => post(ACTION_MENU, w as usize),
                Hit::Clear(w) => post(ACTION_CLEAR, w as usize),
                Hit::None => {}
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

pub fn category_from_index(i: usize) -> Option<Category> {
    category::ALL.get(i).copied()
}

/// 移動補間；第一次繪製時直接跳到目標。回傳目前值，並記錄是否仍在播放。
fn step(tw: &mut Tween, target: f32, ms: f64, first: bool, busy: &mut bool) -> f32 {
    if first {
        tw.snap(target);
    } else {
        anim::to(tw, target, ms);
    }
    *busy |= anim::running(tw);
    anim::value(tw)
}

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
        let model = app::chip_model();
        let l = layout(hwnd, &model, dc);
        let first = !d.ready;
        d.ready = true;
        let mut busy = false;

        // 類型篩選籤：作用中的籤以深色實心淡入
        for c in category::ALL {
            let i = c.index();
            let shown = l.filters.iter().any(|(fc, _)| *fc == c);
            let a = step(&mut d.active[i], (model.filter == c) as u8 as f32, anim::TOGGLE_MS, first || !shown, &mut busy);
            let h = step(&mut d.hover[i], (d.hot == Hit::Filter(c) && model.filter != c) as u8 as f32, anim::HOVER_MS, first || !shown, &mut busy);
            let Some((_, r)) = l.filters.iter().find(|(fc, _)| *fc == c) else { continue };
            let resting = anim::mix(p.surface, theme::blend(p.ink, p.surface, 0.06), h);
            let fill = anim::mix(resting, p.chip_active, a);
            let border = if a < 0.999 { Some(anim::mix(p.line, fill, a)) } else { None };
            let ink = anim::mix(p.ink, p.chip_active_ink, a);
            let count_ink = anim::mix(p.muted, theme::blend(p.chip_active_ink, p.chip_active, 0.65), a);
            theme::round_rect(dc, r, r.height(), Some(fill), border);
            let mut x = r.left + t.s(14);
            if c != Category::All {
                let size = t.s(8);
                let dot = RECT::new(x, r.top + (r.height() - size) / 2, size, size);
                theme::circle(dc, &dot, Some(p.category_dot(c)), None);
                x += t.s(14);
            }
            let (label, num) = chip_text(c, model.counts[i]);
            let lw = theme::text_width(dc, &label, t.fonts.body);
            theme::draw_text(dc, &label, &RECT { left: x, right: x + lw + 1, ..*r }, t.fonts.body, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            x += lw + t.s(7);
            theme::draw_text(dc, &num, &RECT { left: x, right: r.right, ..*r }, t.fonts.body_small_bold, count_ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }

        // 下拉按鈕：沒有條件時是淡框的「日期 ⌄」；有條件時實心顯示條件與 ×
        for (which, r, clear) in &l.drops {
            let i = *which as usize;
            let on = model.conditions[i].is_some();
            let a = step(&mut d.drop_active[i], on as u8 as f32, anim::TOGGLE_MS, first, &mut busy);
            let pressed = d.menu_open == Some(*which);
            let hot = pressed || matches!(d.hot, Hit::Menu(w) | Hit::Clear(w) if w == *which);
            let h = step(&mut d.drop_hover[i], hot as u8 as f32, anim::HOVER_MS, first, &mut busy);
            let resting = anim::mix(p.surface, theme::blend(p.ink, p.surface, 0.06), h);
            let active = anim::mix(p.chip_active, theme::blend(p.chip_active_ink, p.chip_active, 0.12), h);
            let fill = anim::mix(resting, active, a);
            let border = if a < 0.999 { Some(anim::mix(if pressed { p.accent } else { p.line }, fill, a)) } else { None };
            let ink = anim::mix(p.ink, p.chip_active_ink, a);
            theme::round_rect(dc, r, r.height(), Some(fill), border);
            let font = if on { t.fonts.body_bold } else { t.fonts.body };
            let text = drop_text(&model, *which);
            let tw = theme::text_width(dc, text, font);
            let x = r.left + t.s(14);
            theme::draw_text(dc, text, &RECT { left: x, right: x + tw + 1, ..*r }, font, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            let gx = x + tw + t.s(6);
            let gr = RECT { left: gx, right: gx + drop_glyph_width(), ..*r };
            match clear {
                Some(c) => {
                    // × 懸停時墊一個小圓
                    if d.hot == Hit::Clear(*which) {
                        let dd = c.height().min(c.width()) - t.s(8);
                        let cc = RECT::new(gr.left + gr.width() / 2 - dd / 2, r.top + (r.height() - dd) / 2, dd, dd);
                        theme::circle(dc, &cc, Some(theme::blend(p.chip_active_ink, p.chip_active, 0.22)), None);
                    }
                    theme::draw_text(dc, &glyph::CLOSE.to_string(), &gr, t.fonts.body_icon_small, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                None => {
                    theme::draw_text(dc, &glyph::CHEVRON_DOWN_SMALL.to_string(), &gr, t.fonts.body_icon_small, anim::mix(p.muted, ink, a), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
            }
        }

        if busy {
            anim::request_frame(hwnd);
        }
    }
    EndPaint(hwnd, &ps);
}
