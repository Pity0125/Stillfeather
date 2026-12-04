//! 選色視窗：取代 Windows 的「色彩」對話方塊，外觀和 Stillfeather 的其他對話方塊相同。
//!
//! - 左邊是色盤（橫軸飽和度、縱軸明度，每個像素一個值），旁邊是色相條；拖曳或點一下就換顏色。
//!   焦點在色盤或色相條上時，方向鍵一次只動一格（1/255、1 度），按住 Shift 一次 10 格；滑鼠滾輪也可以微調
//!   （色盤上是明度，按住 Shift 是飽和度）。
//! - 右邊是新、舊顏色的對照（點舊的改回原本的顏色）、放在這個顏色上的文字用深色還是淺色與對比，
//!   以及色碼、R G B、H S V 的文字框，打字就即時更新。
//! - 下面是主題調好的顏色與最近用過的顏色（這次執行期間），點一下就換。
//!
//! 換算與色碼的解析在 `feather_core::colorpick`（有單元測試）。

use super::app;
use super::controls::{self, Kind, Surface};
use super::sys::*;
use super::theme;
use super::util::*;
use feather_core::colorpick::{self as cp, hsv_to_rgb, rgb_to_hsv};
use feather_core::themes::{self, Rgb};
use std::sync::Mutex;

const CLASS: &str = "FeatherFiles.ColorPicker";
const AREA_CLASS: &str = "FeatherFiles.ColorArea";

// 未縮放的版面（邏輯像素，再乘上文字大小與 DPI）
const BASE_W: i32 = 620;
const BASE_H: i32 = 500;
const MARGIN: i32 = 24;
const SV_W: i32 = 316;
const AREA_H: i32 = 250;
const HUE_W: i32 = 26;
const SWATCH: i32 = 24;

const ID_SV: u16 = 400;
const ID_HUE: u16 = 401;
const ID_HEX: u16 = 410;
/// R、G、B 是 ID_RGB + 0～2，H、S、V 是 ID_HSV + 0～2
const ID_RGB: u16 = 420;
const ID_HSV: u16 = 430;
const ID_NOTE: u16 = 440;

const ES_NUMBER: u32 = 0x2000;
const IDC_CROSS: usize = 32515;
const DT_BOTTOM: u32 = 0x8;

/// 最近用過的顏色（這次執行期間）
static RECENT: Mutex<Vec<Rgb>> = Mutex::new(Vec::new());

struct Fonts {
    normal: HFONT,
    bold: HFONT,
    small: HFONT,
    heading: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in [self.normal, self.bold, self.small, self.heading] {
                DeleteObject(f);
            }
        }
    }
}

/// 畫好的色盤或色相條（點陣圖），大小或色相變了才重畫
struct Cached {
    key: (i32, i32, i32, u32),
    bitmap: HBITMAP,
}

impl Drop for Cached {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}

struct State {
    h: f32,
    s: f32,
    v: f32,
    original: Rgb,
    heading: String,
    percent: u32,
    fonts: Fonts,
    sv: HWND,
    hue: HWND,
    hex: HWND,
    rgb: [HWND; 3],
    hsv: [HWND; 3],
    /// 文字框的外框（自己畫的圓角框）
    frames: Vec<(RECT, HWND)>,
    /// 新顏色、原本的顏色
    new_rect: RECT,
    old_rect: RECT,
    /// 「這個顏色上的文字」說明
    contrast_rect: RECT,
    /// 主題的顏色、最近用過的顏色（標題的位置與每一格）
    preset_title: RECT,
    presets: Vec<(RECT, Rgb)>,
    recent_title: RECT,
    recents: Vec<(RECT, Rgb)>,
    /// 正在把值寫進文字框：文字框送來的 EN_CHANGE 不要再算回來
    syncing: bool,
    sv_cache: Option<Cached>,
    hue_cache: Option<Cached>,
    done: bool,
    accepted: bool,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn color(&self) -> Rgb {
        hsv_to_rgb(self.h, self.s, self.v)
    }

    /// 從 RGB 設定（灰色沒有色相：保留目前的色相，色盤不會跳回紅色）
    fn set_rgb(&mut self, c: Rgb) {
        let (h, s, v) = rgb_to_hsv(c);
        if s > 0.0 && v > 0.0 {
            self.h = h;
        }
        self.s = s;
        self.v = v;
    }

    /// 文字框換成目前的值（`skip` 是正在打字的那一個，不動它）
    fn sync_edits(&mut self, skip: HWND) {
        self.syncing = true;
        let c = self.color();
        let set = |h: HWND, text: &str| {
            if h != skip && window_text(h) != text {
                set_window_text(h, text);
            }
        };
        set(self.hex, &cp::to_hex(c));
        for (h, v) in self.rgb.iter().zip([c.0, c.1, c.2]) {
            set(*h, &v.to_string());
        }
        let hsv = [self.h.round() as i32 % 360, (self.s * 100.0).round() as i32, (self.v * 100.0).round() as i32];
        for (h, v) in self.hsv.iter().zip(hsv) {
            set(*h, &v.to_string());
        }
        self.syncing = false;
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
    register_class(hinst, AREA_CLASS, 0, area_proc, IDC_CROSS);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

fn to_colorref(c: Rgb) -> COLORREF {
    rgb(c.0, c.1, c.2)
}

fn from_colorref(c: COLORREF) -> Rgb {
    ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8)
}

/// 顯示選色視窗（強制回應）。`heading` 是標題（例如「重點色」），`presets` 是下面「主題的顏色」那一列。
/// 按「確定」時回傳選的顏色。
pub fn pick(owner: HWND, initial: COLORREF, heading: &str, presets: &[Rgb]) -> Option<COLORREF> {
    let t = app::theme();
    let work = unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
        mi.rcWork
    };
    let px = |v: i32, pct: u32| scale(v * pct as i32 / 100, t.dpi);
    let mut percent = t.text_size.max(100);
    while percent > 100 && (px(BASE_W, percent) > work.width() * 96 / 100 || px(BASE_H, percent) > work.height() * 92 / 100) {
        percent -= 5;
    }
    let fonts = Fonts {
        normal: theme::ui_font(9, percent, false, t.dpi),
        bold: theme::ui_font(9, percent, true, t.dpi),
        small: theme::ui_font(8, percent, false, t.dpi),
        heading: theme::ui_font(13, percent, true, t.dpi),
    };
    let (cw, ch) = (px(BASE_W, percent), px(BASE_H, percent));
    let class = wide(CLASS);
    let title = wide(tr!("選色", "Pick a color"));
    let dlg = unsafe {
        let mut or = RECT::default();
        GetWindowRect(owner, &mut or);
        let x = (or.left + (or.width() - cw) / 2).clamp(work.left, (work.right - cw).max(work.left));
        let y = (or.top + (or.height() - ch) / 2).clamp(work.top, (work.bottom - ch).max(work.top));
        CreateWindowExW(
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
        )
    };
    if dlg == 0 {
        return None;
    }
    unsafe {
        let mut wr = RECT::default();
        GetWindowRect(dlg, &mut wr);
        let cr = client_rect(dlg);
        let (fw, fh) = (wr.width() - cr.width(), wr.height() - cr.height());
        let top = wr.top.min((work.bottom - ch - fh).max(work.top));
        SetWindowPos(dlg, 0, wr.left, top, cw + fw, ch + fh, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);
    let original = from_colorref(initial);
    let (h, s, v) = rgb_to_hsv(original);
    let mut st = Box::new(State {
        h,
        s,
        v,
        original,
        heading: heading.to_string(),
        percent,
        fonts,
        sv: 0,
        hue: 0,
        hex: 0,
        rgb: [0; 3],
        hsv: [0; 3],
        frames: Vec::new(),
        new_rect: RECT::default(),
        old_rect: RECT::default(),
        contrast_rect: RECT::default(),
        preset_title: RECT::default(),
        presets: Vec::new(),
        recent_title: RECT::default(),
        recents: Vec::new(),
        syncing: false,
        sv_cache: None,
        hue_cache: None,
        done: false,
        accepted: false,
    });
    let k = |v: i32| px(v, percent);
    let x0 = k(MARGIN);
    let right = cw - k(MARGIN);
    let top = k(64);
    // 色盤與色相條
    st.sv = area(dlg, ID_SV, RECT::new(x0, top, k(SV_W), k(AREA_H)), tr!("色盤：橫的是飽和度、直的是明度", "Color area: saturation across, brightness down"));
    let hue_x = x0 + k(SV_W) + k(14);
    st.hue = area(dlg, ID_HUE, RECT::new(hue_x, top, k(HUE_W), k(AREA_H)), tr!("色相", "Hue"));
    // 右邊：新舊顏色、對比、色碼與數值
    let rx = hue_x + k(HUE_W) + k(22);
    let rw = right - rx;
    st.new_rect = RECT::new(rx, top, rw, k(52));
    st.old_rect = RECT::new(rx, top + k(52), rw, k(30));
    st.contrast_rect = RECT::new(rx, st.old_rect.bottom + k(6), rw, k(36));
    let mut y = st.contrast_rect.bottom + k(8);
    let row = k(32);
    let label_w = k(44);
    label(dlg, tr!("色碼", "Hex"), RECT::new(rx, y, label_w, row), st.fonts.normal, 0);
    st.hex = edit(dlg, ID_HEX, RECT::new(rx + label_w, y, rw - label_w, row), &mut st, 0);
    y += row + k(10);
    // R G B、H S V：三格一列
    let cell = (rw - k(8) * 2) / 3;
    let small_label = k(16);
    for (r, (names, first)) in [(["R", "G", "B"], ID_RGB), (["H", "S", "V"], ID_HSV)].into_iter().enumerate() {
        for (i, name) in names.iter().enumerate() {
            let cx = rx + i as i32 * (cell + k(8));
            label(dlg, name, RECT::new(cx, y, small_label, row), st.fonts.normal, 0);
            let h = edit(dlg, first + i as u16, RECT::new(cx + small_label, y, cell - small_label, row), &mut st, ES_NUMBER);
            if r == 0 {
                st.rgb[i] = h;
            } else {
                st.hsv[i] = h;
            }
        }
        y += row + k(10);
    }
    // 下面：主題的顏色、最近用過的顏色
    let sw = k(SWATCH);
    let gap = k(8);
    let per_row = ((right - x0 + gap) / (sw + gap)).max(1) as usize;
    let mut y = top + k(AREA_H) + k(16);
    let title_h = theme::line_height(st.fonts.small) + k(4);
    st.preset_title = RECT::new(x0, y, right - x0, title_h);
    y += title_h + k(4);
    st.presets = presets.iter().take(per_row).enumerate().map(|(i, c)| (RECT::new(x0 + i as i32 * (sw + gap), y, sw, sw), *c)).collect();
    y += sw + k(12);
    st.recent_title = RECT::new(x0, y, right - x0, title_h);
    y += title_h + k(4);
    let recent = RECENT.lock().map(|r| r.clone()).unwrap_or_default();
    st.recents = recent.iter().take(per_row).enumerate().map(|(i, c)| (RECT::new(x0 + i as i32 * (sw + gap), y, sw, sw), *c)).collect();
    // 底部：說明、確定、取消
    let bar_top = ch - k(64);
    let by = bar_top + (k(64) - k(36)) / 2;
    // 先建立「確定」：Tab 的順序是確定、取消
    let ok = button(dlg, IDOK as u16, tr!("確定", "OK"), RECT::new(right - k(96) * 2 - k(10), by, k(96), k(36)), &st.fonts);
    controls::set_primary(ok);
    button(dlg, IDCANCEL as u16, tr!("取消", "Cancel"), RECT::new(right - k(96), by, k(96), k(36)), &st.fonts);
    label(
        dlg,
        tr!("方向鍵微調一格，按住 Shift 一次 10 格", "Arrow keys move one step; hold Shift for 10"),
        RECT::new(x0, by, right - k(96) * 2 - k(10) - k(12) - x0, k(36)),
        st.fonts.small,
        ID_NOTE,
    );
    st.sync_edits(0);

    let raw = Box::into_raw(st);
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        super::access::set_role(dlg, super::access::ROLE_DIALOG);
        super::access::set_name(dlg, &format!("{} · {}", tr!("選色", "Pick a color"), heading));
        let owner_enabled = IsWindowEnabled(owner) != 0;
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus((*raw).sv);
        let mut msg: MSG = std::mem::zeroed();
        let mut quit = None;
        while !std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)) {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                quit = Some(msg.wParam as i32);
                break;
            }
            let ours = msg.hwnd == dlg || IsChild(dlg, msg.hwnd) != 0;
            // 對話方塊管理員在按到沒有對應的字母時會發出提示音：只有文字框需要字元
            if ours && (msg.message == WM_CHAR || msg.message == WM_SYSCHAR) {
                let is_edit = class_name(msg.hwnd).eq_ignore_ascii_case("Edit");
                if msg.message == WM_SYSCHAR || !is_edit {
                    continue;
                }
            }
            if IsDialogMessageW(dlg, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if owner_enabled {
            EnableWindow(owner, 1);
        }
        SetForegroundWindow(owner);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        super::access::clear(dlg);
        DestroyWindow(dlg);
        let st = Box::from_raw(raw);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        if !st.accepted {
            return None;
        }
        let c = st.color();
        if let Ok(mut r) = RECENT.lock() {
            cp::remember(&mut r, c);
        }
        Some(to_colorref(c))
    }
}

fn area(parent: HWND, id: u16, r: RECT, name: &str) -> HWND {
    let class = wide(AREA_CLASS);
    let n = wide(name);
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            n.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    }
}

fn label(parent: HWND, text: &str, r: RECT, font: HFONT, id: u16) -> HWND {
    let class = wide("Static");
    let t = wide(text);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | 0x0200, /* SS_CENTERIMAGE */
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        h
    }
}

/// 文字框：`frame` 是外框（自己畫圓角框），文字框在裡面垂直置中
fn edit(parent: HWND, id: u16, frame: RECT, st: &mut State, style: u32) -> HWND {
    let h_edit = theme::line_height(st.fonts.normal) + app::theme().s(2);
    let r = RECT {
        left: frame.left + st.k(7),
        top: frame.top + (frame.height() - h_edit) / 2,
        right: frame.right - st.k(6),
        bottom: frame.top + (frame.height() - h_edit) / 2 + h_edit,
    };
    let class = wide("Edit");
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL | style,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, st.fonts.normal as WPARAM, 1);
        SendMessageW(h, EM_LIMITTEXT, if id == ID_HEX { 7 } else { 3 }, 0);
        st.frames.push((frame, h));
        h
    }
}

fn button(parent: HWND, id: u16, text: &str, r: RECT, fonts: &Fonts) -> HWND {
    let h = controls::create(parent, id, Kind::Text, text, Surface::Card, true);
    controls::set_fonts(h, fonts.normal, fonts.bold);
    move_window(h, r);
    h
}

// ---------------------------------------------------------------- 換顏色

/// 顏色換了（`source` 是改的那個控制項）：文字框換成新的值，色盤、色相條與預覽重畫
unsafe fn changed(dlg: HWND, st: &mut State, source: HWND) {
    let focus = GetFocus();
    // 正在打字的文字框不動它（游標才不會跳）
    st.sync_edits(if focus == source { source } else { 0 });
    InvalidateRect(st.sv, std::ptr::null(), 0);
    InvalidateRect(st.hue, std::ptr::null(), 0);
    InvalidateRect(dlg, std::ptr::null(), 0);
}

/// 文字框的內容改了：讀得懂就換顏色
unsafe fn edit_changed(dlg: HWND, st: &mut State, id: u16, h: HWND) {
    if st.syncing {
        return;
    }
    let num = |h: HWND, max: i32| window_text(h).trim().parse::<i32>().ok().filter(|v| (0..=max).contains(v));
    match id {
        ID_HEX => {
            let Some(c) = cp::parse_hex(&window_text(h)) else { return };
            // 只寫了三位數（#fa0）時，打完六位數之前不改：#fa0 也是 #fa00ab 的開頭
            if window_text(h).trim().trim_start_matches('#').len() != 6 && GetFocus() == h {
                return;
            }
            st.set_rgb(c);
        }
        _ if (ID_RGB..ID_RGB + 3).contains(&id) => {
            let (Some(r), Some(g), Some(b)) = (num(st.rgb[0], 255), num(st.rgb[1], 255), num(st.rgb[2], 255)) else { return };
            st.set_rgb((r as u8, g as u8, b as u8));
        }
        _ if (ID_HSV..ID_HSV + 3).contains(&id) => {
            let (Some(hh), Some(s), Some(v)) = (num(st.hsv[0], 360), num(st.hsv[1], 100), num(st.hsv[2], 100)) else { return };
            st.h = (hh % 360) as f32;
            st.s = s as f32 / 100.0;
            st.v = v as f32 / 100.0;
        }
        _ => return,
    }
    changed(dlg, st, h);
}

// ---------------------------------------------------------------- 色盤與色相條

/// 圓角之外的部分和底色混合（邊緣反鋸齒）：回傳這個像素有多少在圓角裡面
fn corner_coverage(x: i32, y: i32, w: i32, h: i32, r: f32) -> f32 {
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let cx = if fx < r {
        r
    } else if fx > w as f32 - r {
        w as f32 - r
    } else {
        return 1.0;
    };
    let cy = if fy < r {
        r
    } else if fy > h as f32 - r {
        h as f32 - r
    } else {
        return 1.0;
    };
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    (r - d + 0.5).clamp(0.0, 1.0)
}

fn mix(c: Rgb, bg: Rgb, a: f32) -> u32 {
    let m = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u32;
    (m(c.0, bg.0) << 16) | (m(c.1, bg.1) << 8) | m(c.2, bg.2)
}

/// 色盤（色相固定）或色相條的像素（BGRA，由上而下）
fn area_pixels(hue_bar: bool, hue: f32, w: i32, h: i32, radius: f32, bg: Rgb) -> Vec<u32> {
    let mut px = Vec::with_capacity((w * h) as usize);
    let (wm, hm) = ((w - 1).max(1) as f32, (h - 1).max(1) as f32);
    for y in 0..h {
        for x in 0..w {
            let c = if hue_bar { hsv_to_rgb(y as f32 / hm * 360.0, 1.0, 1.0) } else { hsv_to_rgb(hue, x as f32 / wm, 1.0 - y as f32 / hm) };
            px.push(mix(c, bg, corner_coverage(x, y, w, h, radius)));
        }
    }
    px
}

unsafe fn make_bitmap(px: &[u32], w: i32, h: i32) -> HBITMAP {
    let bi = BITMAPINFO::top_down_32(w, h);
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let hdc = GetDC(0);
    let hbm = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
    ReleaseDC(0, hdc);
    if hbm != 0 && !bits.is_null() {
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
    }
    hbm
}

unsafe fn paint_area(hwnd: HWND, st: &mut State) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    let t = app::theme();
    let p = &t.pal;
    let is_hue = hwnd == st.hue;
    let (w, h) = (rect.width(), rect.height());
    let radius = st.k(if is_hue { 8 } else { 10 }) as f32;
    let bg = from_colorref(p.surface);
    // 色相取到 0.1 度：拖曳色相條時才不會每一點都重畫整個色盤
    let key = (if is_hue { -1 } else { (st.h * 10.0).round() as i32 }, w, h, p.surface);
    let cache = if is_hue { &mut st.hue_cache } else { &mut st.sv_cache };
    if cache.as_ref().is_none_or(|c| c.key != key) {
        let px = area_pixels(is_hue, st.h, w, h, radius, bg);
        let bitmap = make_bitmap(&px, w, h);
        *cache = (bitmap != 0).then_some(Cached { key, bitmap });
    }
    {
        let buf = theme::Buffered::new(hdc, rect);
        let dc = buf.hdc;
        theme::fill(dc, &rect, p.surface);
        if let Some(c) = if is_hue { &st.hue_cache } else { &st.sv_cache } {
            let mem = CreateCompatibleDC(dc);
            let old = SelectObject(mem, c.bitmap);
            BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteDC(mem);
        }
        let focused = GetFocus() == hwnd;
        let border = if focused { p.accent } else { theme::blend(p.ink, p.surface, 0.12) };
        theme::round_rect(dc, &rect, radius as i32 * 2, None, Some(border));
        if focused {
            theme::round_rect(dc, &rect.inflate(-1, -1), radius as i32 * 2 - 2, None, Some(border));
        }
        let white = rgb(255, 255, 255);
        let dark = rgb(32, 32, 32);
        if is_hue {
            // 目前的色相：橫跨色相條的小膠囊
            let y = (st.h / 360.0 * (h - 1) as f32).round() as i32;
            let half = st.k(4);
            let m = RECT { left: 1, top: (y - half).clamp(0, h - 2 * half), right: w - 1, bottom: (y - half).clamp(0, h - 2 * half) + 2 * half };
            theme::round_rect(dc, &m.inflate(1, 1), half * 2 + 2, None, Some(dark));
            theme::round_rect(dc, &m, half * 2, Some(to_colorref(hsv_to_rgb(st.h, 1.0, 1.0))), Some(white));
        } else {
            // 目前的位置：中間是目前的顏色，白框外面再一圈深色，任何底色上都看得到
            let x = (st.s * (w - 1) as f32).round() as i32;
            let y = ((1.0 - st.v) * (h - 1) as f32).round() as i32;
            let r = st.k(7);
            let c = RECT { left: x - r, top: y - r, right: x + r, bottom: y + r };
            theme::circle(dc, &c.inflate(1, 1), None, Some(dark));
            theme::circle(dc, &c, Some(to_colorref(st.color())), Some(white));
            theme::circle(dc, &c.inflate(-1, -1), None, Some(white));
        }
    }
    EndPaint(hwnd, &ps);
}

/// 滑鼠在色盤或色相條上的位置換成顏色
unsafe fn area_pick(hwnd: HWND, st: &mut State, x: i32, y: i32) {
    let rect = client_rect(hwnd);
    let fx = (x as f32 / (rect.width() - 1).max(1) as f32).clamp(0.0, 1.0);
    let fy = (y as f32 / (rect.height() - 1).max(1) as f32).clamp(0.0, 1.0);
    if hwnd == st.hue {
        st.h = (fy * 360.0).min(359.9);
    } else {
        st.s = fx;
        st.v = 1.0 - fy;
    }
    changed(GetParent(hwnd), st, hwnd);
}

unsafe extern "system" fn area_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let dlg = GetParent(hwnd);
    let Some(st) = state(dlg) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let is_hue = hwnd == st.hue;
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_area(hwnd, st);
            return 0;
        }
        WM_GETDLGCODE => return DLGC_WANTARROWS,
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            SetCapture(hwnd);
            area_pick(hwnd, st, get_x_lparam(lparam), get_y_lparam(lparam));
            return 0;
        }
        WM_MOUSEMOVE => {
            if GetCapture() == hwnd {
                area_pick(hwnd, st, get_x_lparam(lparam), get_y_lparam(lparam));
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            return 0;
        }
        WM_KEYDOWN => {
            let step = if key_down(VK_SHIFT) { 10 } else { 1 };
            let vk = wparam as u32;
            let handled = match (is_hue, vk) {
                (true, VK_UP) | (true, VK_LEFT) => {
                    st.h = cp::nudge_hue(st.h, -step);
                    true
                }
                (true, VK_DOWN) | (true, VK_RIGHT) => {
                    st.h = cp::nudge_hue(st.h, step);
                    true
                }
                (false, VK_LEFT) => {
                    st.s = cp::nudge(st.s, -step);
                    true
                }
                (false, VK_RIGHT) => {
                    st.s = cp::nudge(st.s, step);
                    true
                }
                (false, VK_UP) => {
                    st.v = cp::nudge(st.v, step);
                    true
                }
                (false, VK_DOWN) => {
                    st.v = cp::nudge(st.v, -step);
                    true
                }
                _ => false,
            };
            if handled {
                changed(dlg, st, hwnd);
                return 0;
            }
        }
        WM_MOUSEWHEEL => {
            // 往上滾一格：色相 -1 度、明度 +1 格（按住 Shift：10 格；色盤上按住 Shift 改的是飽和度）
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            let notches = if delta > 0 { 1 } else { -1 };
            let shift = (wparam & 0xFFFF) as u32 & MK_SHIFT != 0;
            if is_hue {
                st.h = cp::nudge_hue(st.h, -notches * if shift { 10 } else { 1 });
            } else if shift {
                st.s = cp::nudge(st.s, notches);
            } else {
                st.v = cp::nudge(st.v, notches);
            }
            changed(dlg, st, hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------- 對話方塊

unsafe fn paint(hwnd: HWND, st: &State) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    let t = app::theme();
    let p = &t.pal;
    {
        let buf = theme::Buffered::new(hdc, rect);
        let dc = buf.hdc;
        theme::fill(dc, &rect, p.surface);
        let head = RECT { left: st.k(MARGIN), top: st.k(14), right: rect.right - st.k(MARGIN), bottom: st.k(52) };
        theme::draw_text(dc, &st.heading, &head, st.fonts.heading, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        // 文字框的外框
        let focus = GetFocus();
        for (frame, edit) in &st.frames {
            let border = if focus == *edit { p.accent } else { p.line };
            theme::round_rect(dc, frame, st.k(8), Some(p.surface), Some(border));
        }
        // 新顏色（上）、原本的顏色（下，點一下改回來）
        let c = st.color();
        // 整塊先畫成原本的顏色（圓角與外框），上半部再蓋上新的顏色：新顏色的下緣是直的
        let both = RECT { top: st.new_rect.top, bottom: st.old_rect.bottom, ..st.new_rect };
        let radius = st.k(10);
        theme::round_rect(dc, &both, radius, Some(to_colorref(st.original)), Some(theme::blend(p.ink, p.surface, 0.12)));
        let top = RECT { bottom: st.new_rect.bottom + radius, ..st.new_rect };
        theme::round_rect(dc, &top.inflate(-1, -1), radius, Some(to_colorref(c)), None);
        let back = RECT { left: both.left + 1, right: both.right - 1, top: st.new_rect.bottom, bottom: st.new_rect.bottom + radius };
        theme::fill(dc, &back, to_colorref(st.original));
        let pad = st.k(10);
        let new_text = from_tuple(themes::text_on(c));
        theme::draw_text(dc, tr!("新的", "New"), &RECT { left: st.new_rect.left + pad, right: st.new_rect.right - pad, ..st.new_rect }, st.fonts.small, new_text, DT_LEFT | DT_TOP | DT_SINGLELINE);
        theme::draw_text(dc, &cp::to_hex(c), &RECT { left: st.new_rect.left + pad, right: st.new_rect.right - pad, top: st.new_rect.top, bottom: st.new_rect.bottom - st.k(6) }, st.fonts.bold, new_text, DT_RIGHT | DT_BOTTOM | DT_SINGLELINE);
        let old_text = from_tuple(themes::text_on(st.original));
        theme::draw_text(dc, tr!("原本的（點一下改回來）", "Original (click to restore)"), &RECT { left: st.old_rect.left + pad, right: st.old_rect.right - pad, ..st.old_rect }, st.fonts.small, old_text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        // 這個顏色上的文字用深色還是淺色、對比多少（WCAG；4.5 以上一般文字好讀）
        let on = themes::text_on(c);
        let ratio = themes::contrast(on, c);
        let which = if on == themes::DARK_TEXT { tr!("深色", "dark") } else { tr!("淺色", "light") };
        let note = trf!("這個顏色上的文字用{}，對比 {:.1}:1{}", "Text on this color: {}, contrast {:.1}:1{}", which, ratio, if ratio < 4.5 { tr!("（偏低）", " (low)") } else { "" });
        theme::draw_text(dc, &note, &st.contrast_rect, st.fonts.small, p.muted, DT_LEFT | DT_TOP | DT_WORDBREAK);
        // 主題的顏色、最近用過的顏色
        theme::draw_text(dc, tr!("主題調好的顏色", "Theme colors"), &st.preset_title, st.fonts.small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        theme::draw_text(
            dc,
            if st.recents.is_empty() { tr!("最近用過的顏色（選過之後會出現在這裡）", "Recent colors (they appear here after you pick one)") } else { tr!("最近用過的顏色", "Recent colors") },
            &st.recent_title,
            st.fonts.small,
            p.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        for (r, sc) in st.presets.iter().chain(&st.recents) {
            let selected = *sc == c;
            if selected {
                theme::round_rect(dc, &r.inflate(st.k(3), st.k(3)), st.k(10), None, Some(p.accent));
            }
            theme::round_rect(dc, r, st.k(8), Some(to_colorref(*sc)), Some(theme::blend(p.ink, p.surface, 0.15)));
        }
        let bar_top = rect.bottom - st.k(64);
        theme::fill(dc, &RECT { left: 0, top: bar_top, right: rect.right, bottom: bar_top + 1 }, p.line);
    }
    EndPaint(hwnd, &ps);
}

fn from_tuple(c: Rgb) -> COLORREF {
    to_colorref(c)
}

fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let t = app::theme();
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, st);
            return 0;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let id = GetWindowLongPtrW(lparam as HWND, -12 /* GWLP_ID */) as u16;
            SetTextColor(hdc, if id == ID_NOTE { t.pal.muted } else { t.pal.ink });
            SetBkColor(hdc, t.pal.surface);
            return t.brushes.surface;
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            let hit = st.presets.iter().chain(&st.recents).find(|(r, _)| contains(&r.inflate(st.k(2), st.k(2)), x, y)).map(|(_, c)| *c);
            let restore = contains(&st.old_rect, x, y).then_some(st.original);
            if let Some(c) = hit.or(restore) {
                st.set_rgb(c);
                changed(hwnd, st, 0);
            }
            return 0;
        }
        WM_SETCURSOR => {
            // 色票與「原本的」顏色可以點：手形游標
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(hwnd, &mut pt);
            let over = st.presets.iter().chain(&st.recents).any(|(r, _)| contains(r, pt.x, pt.y)) || contains(&st.old_rect, pt.x, pt.y);
            if wparam as HWND == hwnd && over {
                SetCursor(LoadCursorW(0, IDC_HAND as *const u16));
                return 1;
            }
        }
        WM_COMMAND => {
            let id = loword(wparam);
            let code = hiword(wparam) as u32;
            let ctl = lparam as HWND;
            match id {
                c if c == ID_HEX || (ID_RGB..ID_RGB + 3).contains(&c) || (ID_HSV..ID_HSV + 3).contains(&c) => {
                    if code == EN_CHANGE {
                        edit_changed(hwnd, st, id, ctl);
                    } else if code == EN_KILLFOCUS {
                        // 離開時換成整理好的值（例如 #fa0 → #FFAA00、超出範圍的數字）。三位數的色碼打字時還沒套用，這時才讀
                        if id == ID_HEX {
                            if let Some(c) = cp::parse_hex(&window_text(ctl)) {
                                st.set_rgb(c);
                                InvalidateRect(st.sv, std::ptr::null(), 0);
                                InvalidateRect(st.hue, std::ptr::null(), 0);
                            }
                        }
                        st.sync_edits(0);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    } else if code == EN_SETFOCUS {
                        SendMessageW(ctl, EM_SETSEL, 0, -1);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                c if c == IDOK as u16 => {
                    // 正在打的文字框還沒讀進來時（例如三位數的色碼）先讀
                    let focus = GetFocus();
                    if focus == st.hex {
                        if let Some(c) = cp::parse_hex(&window_text(st.hex)) {
                            st.set_rgb(c);
                        }
                    }
                    st.accepted = true;
                    st.done = true;
                }
                c if c == IDCANCEL as u16 => st.done = true,
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
