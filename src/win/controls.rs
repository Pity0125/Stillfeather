//! 自繪的扁平按鈕：平時沒有外框，懸停與按下以低調底色回應，停用時淡化，
//! 鍵盤焦點以重點色細框表示。也用作勾選方塊（Toggle）、分段選項（Segment）與主題選項（Swatch）。
//! 懸停、按下與勾選狀態都以短動畫淡入淡出。

use super::access;
use super::anim;
use super::app;
use feather_core::anim::Tween;
use super::sys::*;
use super::theme::{self, Buffered};
use super::util::*;

pub const BUTTON_CLASS: &str = "FeatherFiles.Button";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// 只有圖示字形，平時透明，懸停時出現圓形底色；視窗文字作為提示與螢幕閱讀器名稱。
    Icon(char),
    /// 圓形按鈕：卡片色底與細框（右上角的雙欄、設定）。
    Round(char),
    /// 膠囊形文字按鈕；設為 primary 時以重點色實心顯示。
    Text,
    /// 膠囊形按鈕，前面帶圖示字形。
    Pill(char),
    /// 下拉選單按鈕：圖示字形＋文字＋向下箭頭；選單開著時以勾選狀態顯示（淡重點色底）。
    Menu(char),
    /// 勾選方塊：字形 + 文字。
    Toggle,
    /// 單選項目：圓圈 + 文字（同一組只有一個是選取的，由父視窗負責）。
    Radio,
    /// 分段選項：選取時以淡重點色底與重點色框顯示。
    Segment,
    /// 側邊導覽的項目（設定視窗的分類）：圖示字形＋靠左的文字，選取時以側欄的選取膠囊顯示。
    Nav(char),
    /// 主題選項：上面是那個主題的小視窗預覽（側欄、底色、卡片、重點色，以 [`set_swatch`] 設定），
    /// 下面是名稱；選取時以重點色外框顯示。
    Swatch,
    /// 九宮格的一格（背景圖對齊的位置）：小方塊中間一個點；視窗文字是螢幕閱讀器名稱。
    Place,
    /// 側欄邊緣收合、展開的小箭頭：平時只有箭頭，懸停時出現窄膠囊底（視窗是直的細長形，比較好點）。
    Edge(char),
}

/// 按鈕所在區域的底色。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// 頁面底（米白／近黑）
    Page,
    /// 卡片、對話方塊、搜尋框內
    Card,
    /// 側欄卡片
    Sidebar,
}

struct Data {
    kind: Kind,
    surface: Surface,
    checked: bool,
    hot: bool,
    pressed: bool,
    tracking: bool,
    focus_on_click: bool,
    primary: bool,
    /// 低調的圖示按鈕：平時用次要文字色，懸停才轉成主要文字色
    subtle: bool,
    /// 工具列（動作列）的按鈕：圖示與圖示的位置跟著「工具列圖示大小」放大（見 [`set_toolbar`]）
    toolbar: bool,
    /// 設定裡的下拉選單：圖示與文字靠左、箭頭靠右（見 [`set_combo`]）
    combo: bool,
    /// 文字用的字型（一般、粗體）；None 用介面字型（`Fonts::ui`）。設定視窗跟著文字大小放大時設定
    fonts: Option<(HFONT, HFONT)>,
    /// 主題選項的顏色：底色、側欄、卡片、重點色
    swatch: [COLORREF; 4],
    /// 動畫中的懸停、按下與勾選程度（0～1）
    hover_fx: Tween,
    press_fx: Tween,
    check_fx: Tween,
    /// 藏起來過，還沒重新畫：下次出現時直接是目前的狀態，不接著播藏起來之前的動畫
    was_hidden: bool,
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, BUTTON_CLASS, CS_HREDRAW | CS_VREDRAW, button_proc, IDC_ARROW);
}

/// 建立按鈕。`text` 同時是可及性名稱；圖示按鈕的提示文字也用它。
pub fn create(parent: HWND, id: u16, kind: Kind, text: &str, surface: Surface, focus_on_click: bool) -> HWND {
    let data = Box::new(Data {
        kind,
        surface,
        checked: false,
        hot: false,
        pressed: false,
        tracking: false,
        focus_on_click,
        primary: false,
        subtle: false,
        toolbar: false,
        combo: false,
        fonts: None,
        swatch: [0; 4],
        hover_fx: Tween::new(0.0),
        press_fx: Tween::new(0.0),
        check_fx: Tween::new(0.0),
        was_hidden: false,
    });
    let class = wide(BUTTON_CLASS);
    let name = wide(text);
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            0,
            0,
            10,
            10,
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(data) as isize);
        // 螢幕閱讀器：系統只把這個類別當成一般的窗格，補上角色（名稱就是視窗文字）
        match kind {
            Kind::Toggle | Kind::Radio | Kind::Segment | Kind::Nav(_) | Kind::Swatch | Kind::Place => {
                access::set_role(hwnd, if kind == Kind::Toggle { access::ROLE_CHECKBUTTON } else { access::ROLE_RADIOBUTTON });
                access::set_check_state(hwnd, false, false);
            }
            _ => access::set_role(hwnd, access::ROLE_PUSHBUTTON),
        }
        hwnd
    }
}

/// 換掉下拉選單按鈕前面的圖示（搜尋框的「範圍」跟著目前的範圍換圖示）
pub fn set_menu_glyph(hwnd: HWND, glyph: char) {
    if let Some(d) = unsafe { data(hwnd) } {
        if matches!(d.kind, Kind::Menu(g) if g != glyph) {
            d.kind = Kind::Menu(glyph);
            invalidate(hwnd);
        }
    }
}

/// 換掉邊緣小箭頭的方向（側欄收合、展開）
pub fn set_edge_glyph(hwnd: HWND, glyph: char) {
    if let Some(d) = unsafe { data(hwnd) } {
        if matches!(d.kind, Kind::Edge(g) if g != glyph) {
            d.kind = Kind::Edge(glyph);
            invalidate(hwnd);
        }
    }
}

/// 有勾選狀態的按鈕（核取方塊、單選項目、分段選項）
fn checkable(d: &Data) -> bool {
    matches!(d.kind, Kind::Toggle | Kind::Radio | Kind::Segment | Kind::Nav(_) | Kind::Swatch | Kind::Place)
}

/// 主題選項要畫的顏色：底色、側欄、卡片、重點色（見 `theme::preset_swatch`）
pub fn set_swatch(hwnd: HWND, colors: [COLORREF; 4]) {
    unsafe {
        if let Some(d) = data(hwnd) {
            if d.swatch != colors {
                d.swatch = colors;
                invalidate(hwnd);
            }
        }
    }
}

unsafe fn data<'a>(hwnd: HWND) -> Option<&'a mut Data> {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data;
    p.as_mut()
}

pub fn set_checked(hwnd: HWND, checked: bool) {
    unsafe {
        if let Some(d) = data(hwnd) {
            if d.checked != checked {
                d.checked = checked;
                // 還沒顯示的按鈕（例如對話方塊剛建立時）直接套用，不播放動畫。
                if IsWindowVisible(hwnd) != 0 {
                    anim::to(&mut d.check_fx, checked as u8 as f32, anim::TOGGLE_MS);
                } else {
                    d.check_fx.snap(checked as u8 as f32);
                }
                if checkable(d) {
                    access::set_check_state(hwnd, checked, true);
                }
                invalidate(hwnd);
            }
        }
    }
}

pub fn is_checked(hwnd: HWND) -> bool {
    unsafe { data(hwnd).map(|d| d.checked).unwrap_or(false) }
}

/// 對話方塊的主要按鈕（儲存）以重點色顯示。
pub fn set_primary(hwnd: HWND) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.primary = true;
        }
    }
}

/// 變回一般按鈕
pub fn clear_primary(hwnd: HWND) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.primary = false;
        }
    }
}

/// 圖示按鈕改成低調樣式（例如側欄標頭的說明按鈕），平時不搶程式名稱的視線。
pub fn set_subtle(hwnd: HWND) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.subtle = true;
            invalidate(hwnd);
        }
    }
}

/// 下拉選單按鈕畫成選擇框的樣子：圖示與目前的選項靠左、箭頭靠右（設定裡同一欄的選單才對得齊）
pub fn set_combo(hwnd: HWND) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.combo = true;
            invalidate(hwnd);
        }
    }
}

/// 標成工具列的按鈕：圖示用 `Fonts::bar_icon`（跟著設定的「工具列圖示大小」），膠囊與下拉選單裡
/// 圖示佔的寬度也一起放大。字型每次畫的時候才向主題拿，換大小時不必再設定一次
pub fn set_toolbar(hwnd: HWND) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.toolbar = true;
            invalidate(hwnd);
        }
    }
}

/// 文字改用指定的字型（一般、粗體；由呼叫端建立與刪除，按鈕存在期間要保持有效）。
pub fn set_fonts(hwnd: HWND, normal: HFONT, bold: HFONT) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.fonts = Some((normal, bold));
            invalidate(hwnd);
        }
    }
}

pub fn set_enabled(hwnd: HWND, enabled: bool) {
    unsafe {
        if (IsWindowEnabled(hwnd) != 0) != enabled {
            EnableWindow(hwnd, enabled as BOOL);
            invalidate(hwnd);
        }
    }
}

fn click(hwnd: HWND, d: &mut Data) {
    if matches!(d.kind, Kind::Toggle) {
        d.checked = !d.checked;
        anim::to(&mut d.check_fx, d.checked as u8 as f32, anim::TOGGLE_MS);
        access::set_check_state(hwnd, d.checked, true);
    }
    invalidate(hwnd);
    unsafe {
        let id = GetWindowLongPtrW(hwnd, -12 /* GWLP_ID */) as usize & 0xFFFF;
        PostMessageW(GetParent(hwnd), WM_COMMAND, id, hwnd);
    }
}

unsafe extern "system" fn button_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = data(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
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
            let r = client_rect(hwnd);
            let inside = r.contains(get_x_lparam(lparam), get_y_lparam(lparam));
            if inside != d.hot {
                d.hot = inside;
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
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if d.focus_on_click {
                SetFocus(hwnd);
            }
            d.pressed = true;
            d.hot = true;
            SetCapture(hwnd);
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONUP => {
            let was = d.pressed;
            d.pressed = false;
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            let r = client_rect(hwnd);
            if was && r.contains(get_x_lparam(lparam), get_y_lparam(lparam)) {
                click(hwnd, d);
            }
            invalidate(hwnd);
            return 0;
        }
        // 按了就藏起來的按鈕（例如搜尋）：收不到之後的重畫，懸停的底色會停在藏起來那一刻，
        // 重新出現時才淡出，看起來閃一下
        WM_WINDOWPOSCHANGED if (*(lparam as *const WINDOWPOS)).flags & SWP_HIDEWINDOW != 0 => {
            d.hot = false;
            d.pressed = false;
            d.was_hidden = true;
        }
        WM_CAPTURECHANGED => {
            d.pressed = false;
            invalidate(hwnd);
            return 0;
        }
        WM_KEYDOWN => {
            if wparam as u32 == VK_SPACE || wparam as u32 == VK_RETURN {
                click(hwnd, d);
                return 0;
            }
        }
        WM_GETDLGCODE => {
            let m = lparam as *const MSG;
            if !m.is_null() && (*m).message == WM_KEYDOWN && (*m).wParam as u32 == VK_RETURN {
                return DLGC_WANTALLKEYS;
            }
            return DLGC_BUTTON;
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_SETTEXT => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            // 覆寫了狀態的按鈕：焦點與啟用要自己更新（啟用改變時通知）
            if checkable(d) && msg != WM_SETTEXT {
                access::set_check_state(hwnd, d.checked, msg == WM_ENABLE);
            }
            invalidate(hwnd);
            return r;
        }
        WM_NCDESTROY => {
            access::clear(hwnd);
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut Data;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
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
        let base = match d.surface {
            Surface::Page => p.background,
            Surface::Card => p.surface,
            Surface::Sidebar => p.sidebar,
        };
        theme::fill(dc, &rect, base);
        let enabled = IsWindowEnabled(hwnd) != 0;
        let focused = GetFocus() == hwnd;
        let inner = rect.inflate(-1, -1);
        let pill = inner.height(); // 圓角半徑等於高度 → 膠囊形

        if std::mem::take(&mut d.was_hidden) {
            d.hover_fx.snap((enabled && d.hot) as u8 as f32);
            d.press_fx.snap(0.0);
            d.check_fx.snap(d.checked as u8 as f32);
        }
        // 依狀態更新動畫目標，再取目前的值
        anim::to(&mut d.hover_fx, (enabled && d.hot) as u8 as f32, anim::HOVER_MS);
        anim::to(&mut d.press_fx, (enabled && d.pressed && d.hot) as u8 as f32, anim::PRESS_MS);
        if (d.check_fx.target() > 0.5) != d.checked {
            anim::to(&mut d.check_fx, d.checked as u8 as f32, anim::TOGGLE_MS);
        }
        let h = anim::value(&d.hover_fx);
        let pr = anim::value(&d.press_fx);
        let ck = anim::value(&d.check_fx).clamp(0.0, 1.0);
        if anim::running(&d.hover_fx) || anim::running(&d.press_fx) || anim::running(&d.check_fx) {
            anim::request_frame(hwnd);
        }

        let normal_ink = if enabled { p.ink } else { theme::blend(p.ink, base, 0.35) };
        let (font_ui, font_bold) = d.fonts.unwrap_or((t.fonts.ui, t.fonts.ui_bold));
        // 懸停時在底色上疊一層淡淡的文字色，按下時再深一點
        let hover_on = |c: COLORREF| theme::blend(p.ink, c, (0.07 + 0.05 * pr) * h);
        let text = window_text(hwnd);
        // 圖示的字型與佔的寬度：工具列的按鈕跟著「工具列圖示大小」，其他照原本的大小
        let (icon_font, icon_small) = if d.toolbar { (t.fonts.bar_icon, t.fonts.bar_icon_small) } else { (t.fonts.icon, t.fonts.icon_small) };
        let gs = |v: i32| if d.toolbar { t.si(v) } else { t.s(v) };

        match d.kind {
            Kind::Icon(g) => {
                let checked_fill = anim::mix(base, p.selected_tint, ck);
                let fill = hover_on(checked_fill);
                if fill != base {
                    theme::circle(dc, &inner, Some(fill), None);
                }
                // 低調樣式：平時是次要文字色，懸停時淡入主要文字色
                let resting = if d.subtle && enabled { anim::mix(theme::blend(normal_ink, base, 0.6), normal_ink, h) } else { normal_ink };
                let ink = if enabled { anim::mix(resting, p.accent, ck) } else { normal_ink };
                theme::draw_text(dc, &g.to_string(), &rect, icon_font, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            Kind::Edge(g) => {
                let fill = hover_on(base);
                if fill != base {
                    // 直的（側欄）和橫的（功能列）都是膠囊
                    theme::round_rect(dc, &inner, inner.width().min(inner.height()), Some(fill), None);
                }
                let ink = anim::mix(theme::blend(normal_ink, base, 0.55), normal_ink, h);
                theme::draw_text(dc, &g.to_string(), &rect, t.fonts.icon_small, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            Kind::Place => {
                let fill = hover_on(anim::mix(p.surface, p.selected_tint, ck));
                theme::round_rect(dc, &inner, t.s(6), Some(fill), Some(anim::mix(p.line, if enabled { p.accent } else { p.line }, ck)));
                let r = t.s(3) + if ck > 0.5 { t.s(1) } else { 0 };
                let (cx, cy) = (rect.width() / 2, rect.height() / 2);
                let ink = if enabled { anim::mix(p.muted, p.accent, ck) } else { theme::blend(p.ink, base, 0.25) };
                theme::circle(dc, &RECT::new(cx - r, cy - r, 2 * r, 2 * r), Some(ink), None);
            }
            Kind::Round(g) => {
                let fill = hover_on(anim::mix(p.surface, p.selected_tint, ck));
                let border = anim::mix(p.line, p.accent, ck);
                theme::circle(dc, &inner, Some(fill), Some(border));
                let ink = if enabled { anim::mix(normal_ink, p.accent, ck) } else { normal_ink };
                theme::draw_text(dc, &g.to_string(), &rect, icon_font, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            Kind::Text | Kind::Pill(_) | Kind::Menu(_) | Kind::Segment => {
                let is_segment = matches!(d.kind, Kind::Segment);
                let is_menu = matches!(d.kind, Kind::Menu(_));
                let (fill, border, ink) = if d.primary && enabled {
                    let lifted = theme::blend(p.surface, p.accent, 0.12 * h);
                    (theme::blend(p.ink, lifted, 0.15 * pr), None, theme::contrast_text(p.accent))
                } else {
                    let resting = if d.surface == Surface::Card { p.surface } else { theme::blend(p.surface, base, 0.85) };
                    let sel = if is_segment || is_menu { ck } else { 0.0 };
                    let fill = anim::mix(hover_on(resting), p.selected_tint, sel);
                    (fill, Some(anim::mix(p.line, p.accent, sel)), normal_ink)
                };
                theme::round_rect(dc, &inner, pill, Some(fill), border);
                if let (Kind::Menu(g), true) = (d.kind, d.combo) {
                    let r = RECT { left: rect.left + t.s(14), right: rect.right - t.s(12), ..rect };
                    theme::draw_text(dc, &g.to_string(), &r, icon_small, anim::mix(ink, p.muted, 0.35), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    let cr = RECT { top: r.top + t.s(1), ..r };
                    theme::draw_text(dc, &theme::glyph::CHEVRON_DOWN_SMALL.to_string(), &cr, icon_small, anim::mix(ink, p.muted, 0.35), DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                    let tr = RECT { left: r.left + t.s(22), right: r.right - t.s(18), ..r };
                    theme::draw_text(dc, &text, &tr, font_ui, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                } else if let Kind::Menu(g) = d.kind {
                    // 圖示 + 文字 + 向下箭頭，整組置中
                    let gw = gs(22);
                    let cw = gs(18);
                    // 太窄時只畫圖示與箭頭（文字仍是提示與可及性名稱）
                    let full_tw = theme::text_width(dc, &text, font_ui);
                    let tw = if gw + full_tw + cw + t.s(20) <= rect.width() { full_tw } else { 0 };
                    let total = gw + tw + cw;
                    let x = rect.left + (rect.width() - total).max(0) / 2;
                    let gr = RECT { left: x, top: rect.top, right: x + gw, bottom: rect.bottom };
                    theme::draw_text(dc, &g.to_string(), &gr, icon_small, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    if tw > 0 {
                        let tr = RECT { left: x + gw, top: rect.top, right: x + gw + tw, bottom: rect.bottom };
                        theme::draw_text(dc, &text, &tr, font_ui, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    }
                    let cr = RECT { left: x + gw + tw, top: rect.top + t.s(1), right: x + total, bottom: rect.bottom };
                    theme::draw_text(dc, &theme::glyph::CHEVRON_DOWN_SMALL.to_string(), &cr, icon_small, anim::mix(ink, p.muted, 0.35), DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                } else if let Kind::Pill(g) = d.kind {
                    // 圖示 + 文字，整組置中；太窄時只畫圖示（文字仍是提示與可及性名稱）
                    let gw = gs(22);
                    let full_tw = theme::text_width(dc, &text, font_bold);
                    let tw = if gw + full_tw + t.s(20) <= rect.width() { full_tw } else { 0 };
                    let total = gw + tw;
                    let x = rect.left + (rect.width() - total).max(0) / 2;
                    if tw == 0 {
                        theme::draw_text(dc, &g.to_string(), &rect, icon_small, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    } else {
                        let gr = RECT { left: x, top: rect.top, right: x + gw, bottom: rect.bottom };
                        theme::draw_text(dc, &g.to_string(), &gr, icon_small, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                        let tr = RECT { left: x + gw, top: rect.top, right: rect.right, bottom: rect.bottom };
                        theme::draw_text(dc, &text, &tr, font_bold, ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    }
                } else {
                    let font = if d.primary || (is_segment && d.checked) { font_bold } else { font_ui };
                    theme::draw_text(dc, &text, &rect, font, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
            }
            Kind::Toggle => {
                let hover_fill = hover_on(base);
                if hover_fill != base {
                    theme::round_rect(dc, &inner, pill, Some(hover_fill), None);
                }
                let box_w = t.s(24);
                let gr = RECT { left: rect.left + t.s(6), top: rect.top, right: rect.left + t.s(6) + box_w, bottom: rect.bottom };
                // 空框與打勾交叉淡化
                let off = theme::blend(normal_ink, base, 0.7);
                let on = if enabled { p.accent } else { normal_ink };
                if ck < 1.0 {
                    theme::draw_text(dc, &theme::glyph::CHECKBOX.to_string(), &gr, t.fonts.icon, anim::mix(base, off, 1.0 - ck), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                if ck > 0.0 {
                    theme::draw_text(dc, &theme::glyph::CHECKBOX_CHECKED.to_string(), &gr, t.fonts.icon, anim::mix(base, on, ck), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                let tr = RECT { left: gr.right + t.s(4), top: rect.top, right: rect.right - t.s(4), bottom: rect.bottom };
                theme::draw_text(dc, &text, &tr, font_ui, normal_ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
            Kind::Radio => {
                let hover_fill = hover_on(base);
                if hover_fill != base {
                    theme::round_rect(dc, &inner, pill, Some(hover_fill), None);
                }
                // 圓圈和勾選方塊放在同一個位置，文字對齊
                let box_w = t.s(24);
                let d_out = t.s(17);
                let cx = rect.left + t.s(6) + (box_w - d_out) / 2;
                let cy = rect.top + (rect.height() - d_out) / 2;
                let ring = RECT::new(cx, cy, d_out, d_out);
                let on = if enabled { p.accent } else { normal_ink };
                let off = theme::blend(normal_ink, base, 0.6);
                // 沒選：細圓框；選取：重點色實心圓中間一個白點（跟著動畫淡入）
                theme::circle(dc, &ring, Some(anim::mix(base, on, ck)), Some(anim::mix(off, on, ck)));
                if ck > 0.0 {
                    let d_in = t.s(7);
                    let dot = RECT::new(cx + (d_out - d_in) / 2, cy + (d_out - d_in) / 2, d_in, d_in);
                    theme::circle(dc, &dot, Some(anim::mix(on, base, ck)), None);
                }
                let tr = RECT { left: rect.left + t.s(6) + box_w + t.s(4), top: rect.top, right: rect.right - t.s(4), bottom: rect.bottom };
                theme::draw_text(dc, &text, &tr, font_ui, normal_ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
            Kind::Swatch => {
                // 外框：選取時是重點色粗框，懸停時加深
                let [bg, side, card, accent] = d.swatch;
                let radius = t.s(12);
                let fill = anim::mix(hover_on(base), p.selected_tint, ck * 0.6);
                theme::round_rect(dc, &inner, radius, Some(fill), Some(anim::mix(theme::blend(p.ink, base, 0.18 + 0.12 * h), p.accent, ck)));
                if ck > 0.0 {
                    let ring = inner.inflate(-1, -1);
                    theme::round_rect(dc, &ring, radius - 1, None, Some(anim::mix(fill, p.accent, ck)));
                }
                // 名稱在下面
                let name_h = theme::line_height(font_ui) + t.s(6);
                let pad = t.s(6);
                let preview = RECT { left: inner.left + pad, top: inner.top + pad, right: inner.right - pad, bottom: inner.bottom - name_h };
                if preview.height() > t.s(8) && preview.width() > t.s(16) {
                    // 小視窗：左邊側欄、右邊底色上的卡片，卡片上有一條重點色底線和一個重點色圓點
                    let r = t.s(7);
                    theme::round_rect(dc, &preview, r, Some(bg), Some(theme::blend(p.ink, bg, 0.12)));
                    let side_w = preview.width() * 3 / 10;
                    let sr = RECT { left: preview.left + t.s(3), top: preview.top + t.s(3), right: preview.left + side_w, bottom: preview.bottom - t.s(3) };
                    theme::round_rect(dc, &sr, t.s(4), Some(side), None);
                    let cr = RECT { left: sr.right + t.s(4), top: preview.top + t.s(3), right: preview.right - t.s(3), bottom: preview.bottom - t.s(3) };
                    theme::round_rect(dc, &cr, t.s(4), Some(card), None);
                    let bar_w = (cr.width() * 2 / 5).max(t.s(6));
                    let bar = RECT { left: cr.left + t.s(5), top: cr.top + t.s(5), right: cr.left + t.s(5) + bar_w, bottom: cr.top + t.s(5) + t.s(3) };
                    theme::round_rect(dc, &bar, t.s(2), Some(accent), None);
                    let dot = t.s(9);
                    let dr = RECT::new(cr.right - t.s(5) - dot, cr.bottom - t.s(5) - dot, dot, dot);
                    if dr.top > bar.bottom {
                        theme::circle(dc, &dr, Some(accent), None);
                    }
                }
                let nr = RECT { left: inner.left + t.s(4), top: inner.bottom - name_h, right: inner.right - t.s(4), bottom: inner.bottom - t.s(2) };
                let font = if d.checked { font_bold } else { font_ui };
                theme::draw_text(dc, &text, &nr, font, normal_ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
            Kind::Nav(g) => {
                // 同側欄的樹狀圖：選取時是側欄的選取膠囊，懸停時淡淡的底色
                let fill = anim::mix(hover_on(base), p.sidebar_selected, ck);
                let pill_r = RECT { left: rect.left, top: rect.top + t.s(1), right: rect.right, bottom: rect.bottom - t.s(1) };
                if ck > 0.5 {
                    theme::card(dc, &pill_r, t.s(12), fill, None, p, t.dpi);
                } else if fill != base {
                    theme::round_rect(dc, &pill_r, t.s(12), Some(fill), None);
                }
                let gr = RECT { left: rect.left + t.s(10), top: rect.top, right: rect.left + t.s(34), bottom: rect.bottom };
                let glyph_ink = if enabled { anim::mix(p.sidebar_muted, p.accent, ck) } else { normal_ink };
                theme::draw_text(dc, &g.to_string(), &gr, t.fonts.icon_small, glyph_ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                let tr = RECT { left: gr.right + t.s(6), top: rect.top, right: rect.right - t.s(8), bottom: rect.bottom };
                let font = if d.checked { font_bold } else { font_ui };
                theme::draw_text(dc, &text, &tr, font, if enabled { p.sidebar_ink } else { normal_ink }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        if focused {
            match d.kind {
                Kind::Icon(_) | Kind::Round(_) => theme::circle(dc, &inner, None, Some(p.accent)),
                Kind::Edge(_) => theme::round_rect(dc, &inner, inner.width().min(inner.height()), None, Some(p.accent)),
                Kind::Nav(_) => theme::round_rect(dc, &inner, t.s(12), None, Some(p.accent)),
                Kind::Swatch => theme::round_rect(dc, &inner, t.s(12), None, Some(p.accent)),
                Kind::Place => theme::round_rect(dc, &inner, t.s(6), None, Some(p.accent)),
                _ => theme::round_rect(dc, &inner, pill, None, Some(p.accent)),
            }
        }
    }
    EndPaint(hwnd, &ps);
}
