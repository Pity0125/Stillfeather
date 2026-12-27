//! 設定 › 起始畫面：「開啟指定的資料夾」的清單（自己畫、可以捲動，設定視窗的子視窗）。
//!
//! 每一列是圖示、名稱與完整位置（兩行），右邊的「⋮」開選單：上移、下移、更換資料夾…、移除。
//! 方向鍵選列，Enter、空白鍵、選單鍵或右鍵開選單，Delete 移除，Alt+↑／↓ 移動。
//! 改的是這份清單自己的複本，按設定視窗的「儲存」才寫進設定（`Settings::startup_folders`）。
//! 內容改了以 WM_COMMAND（通知碼 1）告訴設定視窗。

use super::app;
use super::fs;
use super::menu;
use super::placeicons;
use super::scrollbar::{Thin, TIMER_THIN};
use super::sys::*;
use super::theme::{self, glyph};
use super::tree::{self, Place};
use super::util::*;
use feather_core::paths::{self, DriveKind};
use feather_core::scrollbar::Range;
use feather_core::settings::{clean_startup_folders, MAX_STARTUP_FOLDERS};
use std::cell::Cell;

pub const CLASS: &str = "FeatherFiles.StartList";

const CMD_UP: u16 = 1;
const CMD_DOWN: u16 = 2;
const CMD_CHANGE: u16 = 3;
const CMD_REMOVE: u16 = 4;

thread_local! {
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

pub struct Fonts {
    pub normal: HFONT,
    pub small: HFONT,
}

struct Row {
    path: String,
    name: String,
    detail: String,
    /// 本機硬碟上已經不在了（開啟時會略過）
    missing: bool,
    glyph: char,
    /// 「Windows 預設」圖示樣式時畫的系統圖示
    system: Option<placeicons::Source>,
}

impl Row {
    fn new(path: &str) -> Row {
        let windows = app::theme().windows_icons;
        let (name, detail, icon, place) = if path == paths::DRIVES_PAGE {
            (paths::drives_page_title().to_string(), tr!("列出所有磁碟和剩餘空間", "All drives and their free space", "すべてのドライブと空き容量").to_string(), glyph::THIS_PC, Some(Place::ThisPc))
        } else if path == paths::NETWORK_PAGE {
            (paths::network_page_title().to_string(), tr!("網路上的電腦和裝置", "Computers and devices on your network", "ネットワーク上のコンピューターとデバイス").to_string(), glyph::NETWORK, Some(Place::Network))
        } else {
            let name = app::app_opt().map_or_else(|| paths::tab_title(path), |a| a.location_title(path));
            let (icon, place) = if paths::is_device_path(path) {
                (glyph::PHONE, Some(Place::Phone))
            } else if paths::unc_server(path).is_some() {
                (glyph::MONITOR, Some(Place::Computer))
            } else {
                (glyph::FOLDER, Some(tree::folder_place(path)))
            };
            (name, paths::friendly(path), icon, place)
        };
        let missing = paths::drive_root(path).is_some_and(|r| matches!(fs::drive_kind(&r), DriveKind::Fixed)) && !fs::is_dir(path);
        let system = place.filter(|_| windows && !missing).map(|p| placeicons::source(p, path, false));
        Row { path: path.to_string(), name, detail, missing, glyph: icon, system }
    }
}

/// 滑鼠下的東西：哪一列，是不是在「⋮」上
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Hot {
    row: usize,
    more: bool,
}

struct Data {
    /// 控制項代號（通知設定視窗時用）
    id: u16,
    rows: Vec<Row>,
    fonts: Fonts,
    percent: u32,
    scroll: i32,
    hot: Option<Hot>,
    /// 在「⋮」上按下滑鼠的那一列（放開時還在同一列才開選單）
    pressed: Option<usize>,
    /// 鍵盤選到的列
    focus: usize,
    tracking: bool,
    /// 右緣的細線捲軸（和主視窗同一套，但放不下時一直看得到）
    thin: Thin,
}

impl Data {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    fn row_h(&self) -> i32 {
        let text = theme::line_height(self.fonts.normal) + theme::line_height(self.fonts.small);
        self.k(46).max(text + self.k(8))
    }

    /// 第一列上面、最後一列下面留的空白
    fn pad(&self) -> i32 {
        self.k(4)
    }

    fn total(&self) -> i32 {
        self.rows.len() as i32 * self.row_h() + 2 * self.pad()
    }

    /// 第 `row` 列在客戶區的位置
    fn row_rect(&self, client: &RECT, row: usize) -> RECT {
        let top = self.pad() + row as i32 * self.row_h() - self.scroll;
        RECT { left: self.k(4), top, right: client.right - app::theme().s(10), bottom: top + self.row_h() }
    }

    /// 「⋮」按鈕的位置
    fn more_rect(&self, row: &RECT) -> RECT {
        let s = self.k(30);
        RECT::new(row.right - self.k(6) - s, row.top + (row.height() - s) / 2, s, s)
    }

    fn contains(&self, path: &str) -> Option<usize> {
        self.rows.iter().position(|r| paths::same_path(&r.path, path))
    }
}

/// 內容改了：告訴設定視窗
unsafe fn notify(hwnd: HWND) {
    let Some(id) = data(hwnd).map(|d| d.id as usize) else { return };
    SendMessageW(GetParent(hwnd), WM_COMMAND, id | (1 << 16), hwnd as LPARAM);
}

fn register(hinst: HINSTANCE) {
    if REGISTERED.with(|r| r.replace(true)) {
        return;
    }
    register_class(hinst, CLASS, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS, list_proc, IDC_ARROW);
}

/// 建立清單（字型由設定視窗擁有，這裡不刪）
pub fn create(parent: HWND, id: u16, rect: RECT, fonts: Fonts, percent: u32) -> HWND {
    register(unsafe { GetModuleHandleW(std::ptr::null()) });
    let d = Box::new(Data { id, rows: Vec::new(), fonts, percent, scroll: 0, hot: None, pressed: None, focus: 0, tracking: false, thin: Thin::new().keep_visible() });
    let class = wide(CLASS);
    let name = wide(tr!("指定的資料夾", "Startup folders", "起動時に開くフォルダー"));
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd == 0 {
            return 0;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(d) as isize);
        update_scroll(hwnd);
        hwnd
    }
}

unsafe fn data<'a>(hwnd: HWND) -> Option<&'a mut Data> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data).as_mut()
}

/// 目前的資料夾（儲存設定時讀）
pub fn folders(hwnd: HWND) -> Vec<String> {
    unsafe { data(hwnd).map(|d| d.rows.iter().map(|r| r.path.clone()).collect()).unwrap_or_default() }
}

/// 還能不能再加
pub fn full(hwnd: HWND) -> bool {
    unsafe { data(hwnd).is_some_and(|d| d.rows.len() >= MAX_STARTUP_FOLDERS) }
}

/// 換成另一份清單
pub fn set(hwnd: HWND, folders: Vec<String>) {
    unsafe {
        if let Some(d) = data(hwnd) {
            d.rows = clean_startup_folders(folders).iter().map(|p| Row::new(p)).collect();
            d.focus = 0;
            d.scroll = 0;
            d.hot = None;
            d.pressed = None;
        }
        update_scroll(hwnd);
        invalidate(hwnd);
    }
}

/// 加到最後面（已經在清單裡就只選到它）
pub fn add(hwnd: HWND, path: String) {
    unsafe {
        let Some(d) = data(hwnd) else { return };
        if let Some(at) = d.contains(&path) {
            d.focus = at;
        } else if d.rows.len() < MAX_STARTUP_FOLDERS {
            d.rows.push(Row::new(&path));
            d.focus = d.rows.len() - 1;
        }
        let at = d.focus;
        update_scroll(hwnd);
        ensure_visible(hwnd, at);
        invalidate(hwnd);
        notify(hwnd);
    }
}

unsafe fn remove(hwnd: HWND, row: usize) {
    let Some(d) = data(hwnd) else { return };
    if row >= d.rows.len() {
        return;
    }
    d.rows.remove(row);
    d.focus = d.focus.min(d.rows.len().saturating_sub(1));
    d.hot = None;
    update_scroll(hwnd);
    invalidate(hwnd);
    notify(hwnd);
}

/// 把第 `row` 列往上（-1）或往下（+1）移一格
unsafe fn move_row(hwnd: HWND, row: usize, delta: isize) {
    let Some(d) = data(hwnd) else { return };
    let to = row as isize + delta;
    if row >= d.rows.len() || to < 0 || to as usize >= d.rows.len() {
        return;
    }
    d.rows.swap(row, to as usize);
    d.focus = to as usize;
    d.hot = None;
    ensure_visible(hwnd, to as usize);
    invalidate(hwnd);
    notify(hwnd);
}

/// 「更換資料夾…」：用 Stillfeather 的選擇器換掉這一列
unsafe fn change(hwnd: HWND, row: usize) {
    let Some(current) = data(hwnd).and_then(|d| d.rows.get(row).map(|r| r.path.clone())) else { return };
    let start = if current.starts_with("::") { fs::profile_dir() } else { current.clone() };
    let owner = GetAncestor(hwnd, GA_ROOT);
    let chosen = super::picker::choose_folder(owner, tr!("更換起始資料夾", "Change startup folder", "起動時のフォルダーを変更"), tr!("使用這個資料夾", "Use this folder", "このフォルダーを使う"), &start);
    let Some(path) = chosen else { return };
    let Some(d) = data(hwnd) else { return };
    let Some(slot) = d.rows.get_mut(row).filter(|r| r.path == current) else { return };
    *slot = Row::new(&path);
    // 換成清單裡已經有的資料夾：留下剛換的這一列
    let mut i = 0;
    d.rows.retain(|r| {
        let keep = i == row || !paths::same_path(&r.path, &path);
        i += 1;
        keep
    });
    d.focus = d.contains(&path).unwrap_or(0);
    let at = d.focus;
    update_scroll(hwnd);
    ensure_visible(hwnd, at);
    invalidate(hwnd);
    notify(hwnd);
}

/// 第 `row` 列的選單；`at` 是滑鼠右鍵的位置（螢幕座標），None 時接在「⋮」下面
unsafe fn open_menu(hwnd: HWND, row: usize, at: Option<POINT>) {
    let Some(d) = data(hwnd) else { return };
    if row >= d.rows.len() {
        return;
    }
    d.focus = row;
    ensure_visible(hwnd, row);
    invalidate(hwnd);
    let Some(d) = data(hwnd) else { return };
    let count = d.rows.len();
    let more = d.more_rect(&d.row_rect(&client_rect(hwnd), row));
    let item = |id: u16, text: &'static str, enabled: bool| menu::Item::Command { id, text, glyph: None, mark: menu::Mark::None, on: false, enabled };
    let items = [
        item(CMD_UP, tr!("上移", "Move up", "上へ移動"), row > 0),
        item(CMD_DOWN, tr!("下移", "Move down", "下へ移動"), row + 1 < count),
        item(CMD_CHANGE, tr!("更換資料夾…", "Change folder…", "フォルダーを変更…"), true),
        menu::Item::Separator,
        item(CMD_REMOVE, tr!("移除", "Remove", "取り除く"), true),
    ];
    let owner = GetAncestor(hwnd, GA_ROOT);
    let chosen = match at {
        Some(pt) => menu::popup_at(owner, pt, &items),
        None => {
            let mut a = POINT { x: more.left, y: more.top };
            let mut b = POINT { x: more.right, y: more.bottom };
            ClientToScreen(hwnd, &mut a);
            ClientToScreen(hwnd, &mut b);
            menu::drop_down_at(owner, RECT { left: a.x, top: a.y, right: b.x, bottom: b.y }, &items)
        }
    };
    match chosen {
        Some(CMD_UP) => move_row(hwnd, row, -1),
        Some(CMD_DOWN) => move_row(hwnd, row, 1),
        Some(CMD_CHANGE) => change(hwnd, row),
        Some(CMD_REMOVE) => remove(hwnd, row),
        _ => {}
    }
}

/// 把捲動位置限制在範圍內，回傳目前的捲動範圍
unsafe fn clamp_scroll(hwnd: HWND, d: &mut Data) -> Range {
    let view = client_rect(hwnd).height().max(1);
    let total = d.total();
    d.scroll = d.scroll.clamp(0, (total - view).max(0));
    Range { min: 0, max: total.max(1) - 1, page: view, pos: d.scroll }
}

/// 大小或內容換了：細線跟著重排，不閃出來
unsafe fn update_scroll(hwnd: HWND) {
    let Some(d) = data(hwnd) else { return };
    let r = client_rect(hwnd);
    let t = app::theme();
    d.thin.place(r.right - t.s(3), t.s(6), r.bottom - t.s(6));
    let range = clamp_scroll(hwnd, d);
    d.thin.reset(hwnd, range);
}

unsafe fn scroll_to(hwnd: HWND, pos: i32) {
    let Some(d) = data(hwnd) else { return };
    d.scroll = pos;
    let range = clamp_scroll(hwnd, d);
    d.thin.scrolled(hwnd, range);
    invalidate(hwnd);
}

/// 讓第 `row` 列整個看得到
unsafe fn ensure_visible(hwnd: HWND, row: usize) {
    let Some(d) = data(hwnd) else { return };
    if row >= d.rows.len() {
        return;
    }
    let top = d.pad() + row as i32 * d.row_h();
    let bottom = top + d.row_h();
    let view = client_rect(hwnd).height();
    if top - d.pad() < d.scroll {
        scroll_to(hwnd, top - d.pad());
    } else if bottom + d.pad() > d.scroll + view {
        scroll_to(hwnd, bottom + d.pad() - view);
    }
}

unsafe fn hit(hwnd: HWND, x: i32, y: i32) -> Option<Hot> {
    let d = data(hwnd)?;
    let client = client_rect(hwnd);
    let row = (y + d.scroll - d.pad()).div_euclid(d.row_h().max(1));
    if row < 0 || row as usize >= d.rows.len() {
        return None;
    }
    let r = d.row_rect(&client, row as usize);
    r.contains(x, y).then(|| Hot { row: row as usize, more: d.more_rect(&r).contains(x, y) })
}

unsafe extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(d) = data(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, d);
            return 0;
        }
        WM_SIZE => {
            update_scroll(hwnd);
            return 0;
        }
        WM_GETDLGCODE => {
            // Enter 開這一列的選單（不是按下對話方塊的預設按鈕）
            let m = lparam as *const MSG;
            if !m.is_null() && (*m).message == WM_KEYDOWN && (*m).wParam as u32 == VK_RETURN && !d.rows.is_empty() {
                return DLGC_WANTARROWS | DLGC_WANTALLKEYS;
            }
            return DLGC_WANTARROWS;
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            invalidate(hwnd);
            return 0;
        }
        WM_VSCROLL => {
            let view = client_rect(hwnd).height();
            let line = d.row_h();
            let pos = match loword(wparam) as usize {
                SB_LINEUP => d.scroll - line,
                SB_LINEDOWN => d.scroll + line,
                SB_PAGEUP => d.scroll - (view - line).max(line),
                SB_PAGEDOWN => d.scroll + (view - line).max(line),
                SB_TOP => 0,
                SB_BOTTOM => i32::MAX / 2,
                _ => d.scroll,
            };
            scroll_to(hwnd, pos);
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            let pos = d.scroll - delta * d.row_h() / 120;
            scroll_to(hwnd, pos);
            return 0;
        }
        WM_MOUSEMOVE => {
            if !d.tracking {
                track_mouse_leave(hwnd);
                d.tracking = true;
            }
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            if let Some(to) = d.thin.drag(y) {
                scroll_to(hwnd, to);
                return 0;
            }
            d.thin.hover(hwnd, Some((x, y)));
            let h = hit(hwnd, x, y);
            let Some(d) = data(hwnd) else { return 0 };
            if h != d.hot {
                d.hot = h;
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            d.tracking = false;
            d.hot = None;
            d.thin.hover(hwnd, None);
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(hwnd);
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            let Some(d) = data(hwnd) else { return 0 };
            match d.thin.press(hwnd, x, y) {
                Some(Some(to)) => {
                    scroll_to(hwnd, to);
                    return 0;
                }
                Some(None) => {
                    SetCapture(hwnd);
                    return 0;
                }
                None => {}
            }
            if let Some(h) = hit(hwnd, x, y) {
                let Some(d) = data(hwnd) else { return 0 };
                d.focus = h.row;
                if h.more {
                    d.pressed = Some(h.row);
                    SetCapture(hwnd);
                }
                invalidate(hwnd);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if d.thin.dragging() {
                ReleaseCapture();
                if let Some(d) = data(hwnd) {
                    d.thin.release(hwnd);
                }
                return 0;
            }
            let pressed = d.pressed.take();
            if let Some(row) = pressed {
                ReleaseCapture();
                let h = hit(hwnd, get_x_lparam(lparam), get_y_lparam(lparam));
                if h == Some(Hot { row, more: true }) {
                    open_menu(hwnd, row, None);
                }
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            d.thin.release(hwnd);
            d.pressed = None;
            invalidate(hwnd);
            return 0;
        }
        WM_TIMER if wparam == TIMER_THIN => {
            d.thin.timer(hwnd);
            return 0;
        }
        WM_CONTEXTMENU => {
            // 右鍵：滑鼠下的那一列；選單鍵（座標是 -1）：鍵盤選到的那一列
            if lparam as i32 == -1 {
                let row = d.focus;
                open_menu(hwnd, row, None);
            } else {
                let at = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                let mut p = at;
                ScreenToClient(hwnd, &mut p);
                if let Some(h) = hit(hwnd, p.x, p.y) {
                    open_menu(hwnd, h.row, Some(at));
                }
            }
            return 0;
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            let n = d.rows.len();
            let last = n.saturating_sub(1);
            let step = |from: usize, delta: isize| -> usize { (from as isize + delta).clamp(0, last as isize) as usize };
            let target = match vk {
                VK_UP => Some(step(d.focus, -1)),
                VK_DOWN => Some(step(d.focus, 1)),
                VK_HOME => Some(0),
                VK_END => Some(last),
                VK_DELETE => {
                    let row = d.focus;
                    remove(hwnd, row);
                    return 0;
                }
                VK_RETURN | VK_SPACE => {
                    let row = d.focus;
                    open_menu(hwnd, row, None);
                    return 0;
                }
                _ => None,
            };
            if let Some(row) = target {
                if n > 0 {
                    d.focus = row;
                    ensure_visible(hwnd, row);
                    invalidate(hwnd);
                }
                return 0;
            }
        }
        // Alt+↑／↓ 移動這一列；其他系統鍵（Shift+F10 等）照常處理
        WM_SYSKEYDOWN if matches!(wparam as u32, VK_UP | VK_DOWN) && key_down(VK_MENU) => {
            let row = d.focus;
            move_row(hwnd, row, if wparam as u32 == VK_UP { -1 } else { 1 });
            return 0;
        }
        WM_CHAR => return 0,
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

unsafe fn paint(hwnd: HWND, d: &Data) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = theme::Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let t = app::theme();
        let p = &t.pal;
        theme::fill(dc, &rect, p.surface);
        let focused = GetFocus() == hwnd;
        let warn = if p.dark { rgb(236, 176, 92) } else { rgb(176, 112, 20) };
        if d.rows.is_empty() {
            let text = tr!("還沒有指定資料夾。開啟時會顯示起始資料夾。", "No folders yet. The start folder is shown until you add one.", "フォルダーがまだありません。追加するまでは起動時のフォルダーが表示されます。");
            let r = RECT { left: rect.left + d.k(16), right: rect.right - d.k(16), ..rect };
            theme::draw_text(dc, text, &r, d.fonts.small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        let lh_n = theme::line_height(d.fonts.normal);
        let lh_s = theme::line_height(d.fonts.small);
        for (i, row) in d.rows.iter().enumerate() {
            let r = d.row_rect(&rect, i);
            if r.bottom < 0 || r.top > rect.bottom {
                continue;
            }
            let hot = d.hot.is_some_and(|h| h.row == i);
            let pill = RECT { left: r.left, top: r.top + d.k(2), right: r.right, bottom: r.bottom - d.k(2) };
            if hot || (focused && d.focus == i) {
                let border = (focused && d.focus == i).then_some(theme::blend(p.ink, p.surface, 0.25));
                theme::round_rect(dc, &pill, d.k(10), Some(theme::blend(p.ink, p.surface, 0.05)), border);
            }
            let icon = d.k(20);
            let ir = RECT::new(r.left + d.k(12), r.top + (r.height() - icon) / 2, icon, icon);
            let drawn = row.system.as_ref().is_some_and(|s| placeicons::draw(dc, &ir, s, t.s(16)));
            if !drawn {
                let color = if row.missing { p.muted } else { p.accent };
                theme::draw_text(dc, &row.glyph.to_string(), &ir, t.fonts.icon, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            let more = d.more_rect(&r);
            let x = ir.right + d.k(12);
            let right = more.left - d.k(8);
            let top = r.top + (r.height() - lh_n - lh_s) / 2;
            let name = RECT { left: x, top, right, bottom: top + lh_n };
            let ink = if row.missing { p.muted } else { p.ink };
            theme::draw_text(dc, &row.name, &name, d.fonts.normal, ink, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            let detail = RECT { left: x, top: top + lh_n, right, bottom: top + lh_n + lh_s };
            if row.missing {
                let text = trf!("找不到：{}", "Not found: {}", "見つかりません：{}", row.detail);
                theme::draw_text(dc, &text, &detail, d.fonts.small, warn, DT_LEFT | DT_SINGLELINE | DT_PATH_ELLIPSIS);
            } else {
                theme::draw_text(dc, &row.detail, &detail, d.fonts.small, p.muted, DT_LEFT | DT_SINGLELINE | DT_PATH_ELLIPSIS);
            }
            // 「⋮」：三個圓點
            let more_hot = d.hot == Some(Hot { row: i, more: true }) || d.pressed == Some(i);
            if more_hot {
                theme::circle(dc, &more, Some(theme::blend(p.ink, p.surface, 0.10)), None);
            }
            let dot = d.k(3).max(3);
            let cx = more.left + (more.width() - dot) / 2;
            let cy = more.top + (more.height() - dot) / 2;
            let color = if more_hot { p.ink } else { p.muted };
            for j in -1..=1 {
                theme::circle(dc, &RECT::new(cx, cy + j * d.k(6), dot, dot), Some(color), None);
            }
        }
        d.thin.paint(hwnd, dc, p.muted, p.surface);
        // 外框（最後畫，捲到一半的列不會蓋住它）
        theme::round_rect(dc, &rect, d.k(12), None, Some(p.line));
    }
    EndPaint(hwnd, &ps);
}
