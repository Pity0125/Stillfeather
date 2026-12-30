//! 「選圖示…」：從內建圖示（`feather_core::iconart`）挑一個圖形和顏色，或改選自己的圖片。
//!
//! 上面一排顏色、下面一格一個圖形，是同一個控制項：方向鍵移動（第一列再往上就是顏色，左右鍵換顏色），
//! Enter、空白鍵或點一下就選好。

use super::app;
use super::controls::{self, Kind, Surface};
use super::icons;
use super::modal;
use super::sys::*;
use super::theme;
use super::util::*;
use feather_core::brand::Logo;
use feather_core::iconart::{self, COLORS, COUNT};

const CLASS: &str = "FeatherFiles.IconPalette";
const GRID_CLASS: &str = "FeatherFiles.IconPaletteGrid";

// 未縮放的版面（邏輯像素，再乘上文字大小與 DPI）
const MARGIN: i32 = 20;
const COLUMNS: usize = 7;
const CELL: i32 = 56;
const ICON: i32 = 40;
/// 顏色那一排的高度，下面接圖形
const COLOR_ROW: i32 = 48;
const DOT: i32 = 26;
const BAR: i32 = 64;
const ROWS: i32 = COUNT.div_ceil(COLUMNS) as i32;
const BASE_W: i32 = COLUMNS as i32 * CELL + 2 * MARGIN;
const BASE_H: i32 = 12 + COLOR_ROW + ROWS * CELL + BAR;

const ID_GRID: u16 = 100;
const ID_OWN: u16 = 101;

pub enum Choice {
    /// 內建的圖示，已經畫好可以存的大小
    BuiltIn(Logo),
    /// 要自己選一張圖片
    OwnPicture,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot {
    Color(usize),
    Art(usize),
}

struct State {
    percent: u32,
    color: usize,
    art: usize,
    /// 鍵盤停在顏色那一排
    on_colors: bool,
    hot: Option<Spot>,
    pressed: Option<Spot>,
    tracking: bool,
    /// 目前顏色的圖形
    icons: Vec<HICON>,
    grid: HWND,
    done: bool,
    choice: Option<Choice>,
}

impl State {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn rect(&self, spot: Spot) -> RECT {
        match spot {
            Spot::Color(i) => RECT::new(self.k(CELL) * i as i32 * (COLUMNS as i32) / COLORS.len() as i32, 0, self.k(CELL) * COLUMNS as i32 / COLORS.len() as i32, self.k(COLOR_ROW)),
            Spot::Art(i) => RECT::new((i % COLUMNS) as i32 * self.k(CELL), self.k(COLOR_ROW) + (i / COLUMNS) as i32 * self.k(CELL), self.k(CELL), self.k(CELL)),
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Spot> {
        (0..COLORS.len()).map(Spot::Color).chain((0..COUNT).map(Spot::Art)).find(|s| self.rect(*s).contains(x, y))
    }

    fn drop_icons(&mut self) {
        for icon in self.icons.drain(..) {
            unsafe {
                DestroyIcon(icon);
            }
        }
    }

    fn set_color(&mut self, color: usize) {
        self.color = color;
        self.drop_icons();
        let px = self.k(ICON);
        self.icons = (0..COUNT).map(|art| icons::logo_icon(&iconart::draw(art, color, px as u32), px, px)).collect();
    }

    /// 螢幕閱讀器念的：「資料夾，黃色」
    fn spoken(&self) -> String {
        let (art, color) = (iconart::name(self.art), iconart::color_name(self.color));
        if self.on_colors {
            trf!("顏色：{color}", "Color: {color}", "色：{color}")
        } else {
            trf!("{art}，{color}", "{art}, {color}", "{art}、{color}")
        }
    }

    fn moved(&self) {
        super::access::set_name(self.grid, &self.spoken());
        invalidate(self.grid);
    }

    /// Enter、空白鍵：停在顏色那一排時先回到圖形，不會選到沒標出來的
    fn confirm(&mut self) {
        if self.on_colors {
            self.on_colors = false;
            self.moved();
        } else {
            self.pick();
        }
    }

    fn pick(&mut self) {
        self.choice = Some(Choice::BuiltIn(iconart::draw(self.art, self.color, iconart::SAVED_EDGE)));
        self.done = true;
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
    register_class(hinst, GRID_CLASS, 0, grid_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 顯示視窗（強制回應）。一開始用最接近 `near` 的顏色。取消是 None
pub fn show(owner: HWND, title: &str, near: COLORREF) -> Option<Choice> {
    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let mut st = Box::new(State {
        percent,
        color: 0,
        art: 0,
        on_colors: false,
        hot: None,
        pressed: None,
        tracking: false,
        icons: Vec::new(),
        grid: 0,
        done: false,
        choice: None,
    });
    let k = |v: i32| scale(v * percent as i32 / 100, t.dpi);
    let (gw, gh) = (k(CELL) * COLUMNS as i32, k(COLOR_ROW) + k(CELL) * ROWS);
    let (cw, ch) = (gw + 2 * k(MARGIN), k(12) + gh + k(BAR));
    let dlg = modal::create(owner, CLASS, title, cw, ch, &work);
    if dlg == 0 {
        return None;
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);
    // COLORREF 是 0x00BBGGRR
    st.set_color(iconart::nearest_color(((near & 0xFF) << 16) | (near & 0xFF00) | ((near >> 16) & 0xFF)));
    let class = wide(GRID_CLASS);
    let fonts = [theme::ui_font(9, percent, false, t.dpi), theme::ui_font(9, percent, true, t.dpi)];
    let button = |id: u16, text: &str, r: RECT| {
        let h = controls::create(dlg, id, Kind::Text, text, Surface::Card, true);
        controls::set_fonts(h, fonts[0], fonts[1]);
        move_window(h, r);
    };
    unsafe {
        st.grid = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            k(MARGIN),
            k(12),
            gw,
            gh,
            dlg,
            ID_GRID as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        let y = ch - k(BAR) + (k(BAR) - k(36)) / 2;
        let own = tr!("用自己的圖片…", "Use my own picture…", "自分の画像を使う…");
        let hdc = GetDC(dlg);
        let own_w = theme::text_width(hdc, own, fonts[0]) + k(32);
        ReleaseDC(dlg, hdc);
        button(ID_OWN, own, RECT::new(k(MARGIN), y, own_w, k(36)));
        button(IDCANCEL as u16, tr!("取消", "Cancel", "キャンセル"), RECT::new(cw - k(MARGIN) - k(96), y, k(96), k(36)));

        let grid = st.grid;
        let raw = Box::into_raw(st);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        SetWindowLongPtrW(grid, GWLP_USERDATA, raw as isize);
        super::access::set_role(dlg, super::access::ROLE_DIALOG);
        super::access::set_name(dlg, title);
        (*raw).moved();
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus(grid);
        // 對話方塊程序透過同一個指標設定 done；以 volatile 讀取，明確表示它會在迴圈外被改變。
        // 焦點在圖形上時 Enter 是選這一個
        let quit = modal::run(dlg, || std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)), |msg| {
            let enter = msg.hwnd == grid && msg.wParam as u32 == VK_RETURN;
            if enter {
                (*raw).confirm();
            }
            enter
        });
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
        SetWindowLongPtrW(grid, GWLP_USERDATA, 0);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        super::access::clear(grid);
        super::access::clear(dlg);
        DestroyWindow(dlg);
        for f in fonts {
            DeleteObject(f);
        }
        let mut st = Box::from_raw(raw);
        st.drop_icons();
        if let Some(code) = quit {
            PostQuitMessage(code);
            return None;
        }
        st.choice
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_ERASEBKGND => {
            theme::fill(wparam as HDC, &client_rect(hwnd), app::theme().pal.surface);
            return 1;
        }
        WM_COMMAND => {
            match loword(wparam) {
                ID_OWN => {
                    st.choice = Some(Choice::OwnPicture);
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

unsafe extern "system" fn grid_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, st);
            return 0;
        }
        WM_GETDLGCODE => return DLGC_WANTARROWS,
        WM_SETFOCUS | WM_KILLFOCUS => {
            invalidate(hwnd);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !st.tracking {
                track_mouse_leave(hwnd);
                st.tracking = true;
            }
            let hot = st.hit(x, y);
            if hot != st.hot {
                st.hot = hot;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            st.tracking = false;
            st.hot = None;
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            st.pressed = st.hit(x, y);
            match st.pressed {
                Some(Spot::Color(i)) => {
                    st.on_colors = true;
                    st.set_color(i);
                }
                Some(Spot::Art(i)) => {
                    st.on_colors = false;
                    st.art = i;
                    SetCapture(hwnd);
                }
                None => {}
            }
            st.moved();
            return 0;
        }
        WM_LBUTTONUP => {
            // ReleaseCapture 會送 WM_CAPTURECHANGED 進來，先拿出按下的地方
            let pressed = st.pressed.take();
            ReleaseCapture();
            if matches!(pressed, Some(Spot::Art(_))) && st.hit(x, y) == pressed {
                st.pick();
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            st.pressed = None;
            return 0;
        }
        WM_KEYDOWN => {
            let last = COUNT - 1;
            match (wparam as u32, st.on_colors) {
                (VK_SPACE, _) => {
                    st.confirm();
                    return 0;
                }
                (VK_LEFT, true) => st.set_color(st.color.saturating_sub(1)),
                (VK_RIGHT, true) => st.set_color((st.color + 1).min(COLORS.len() - 1)),
                (VK_DOWN, true) => st.on_colors = false,
                (VK_LEFT, false) => st.art = st.art.saturating_sub(1),
                (VK_RIGHT, false) => st.art = (st.art + 1).min(last),
                (VK_UP, false) if st.art < COLUMNS => st.on_colors = true,
                (VK_UP, false) => st.art -= COLUMNS,
                (VK_DOWN, false) if st.art + COLUMNS <= last => st.art += COLUMNS,
                (VK_HOME, false) => st.art = 0,
                (VK_END, false) => st.art = last,
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            st.moved();
            return 0;
        }
        WM_CHAR => return 0,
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
        let p = &app::theme().pal;
        theme::fill(dc, &rect, p.surface);
        let focused = GetFocus() == hwnd;
        for (i, c) in COLORS.into_iter().enumerate() {
            let r = st.rect(Spot::Color(i));
            let dot = |size: i32| RECT::new(r.left + (r.width() - size) / 2, r.top + (r.height() - size) / 2, size, size);
            // 選到的顏色外面一圈；鍵盤停在這一排時用重點色
            if i == st.color || st.hot == Some(Spot::Color(i)) {
                let ring = if i != st.color { p.line } else if focused && st.on_colors { p.accent } else { p.muted };
                theme::circle(dc, &dot(st.k(DOT + 10)), Some(ring), None);
                theme::circle(dc, &dot(st.k(DOT + 6)), Some(p.surface), None);
            }
            theme::circle(dc, &dot(st.k(DOT)), Some(rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)), None);
        }
        let px = st.k(ICON);
        for (i, icon) in st.icons.iter().enumerate() {
            let r = st.rect(Spot::Art(i));
            let at_focus = focused && !st.on_colors && st.art == i;
            if at_focus || st.hot == Some(Spot::Art(i)) {
                let pill = RECT { left: r.left + st.k(2), top: r.top + st.k(2), right: r.right - st.k(2), bottom: r.bottom - st.k(2) };
                theme::round_rect(dc, &pill, st.k(16), Some(theme::blend(p.ink, p.surface, 0.07)), at_focus.then_some(p.accent));
            }
            DrawIconEx(dc, r.left + (r.width() - px) / 2, r.top + (r.height() - px) / 2, *icon, px, px, 0, 0, DI_NORMAL);
        }
    }
    EndPaint(hwnd, &ps);
}
