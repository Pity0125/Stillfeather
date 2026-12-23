//! 路徑列下面的建議清單（Ctrl+P 快速前往、輸入路徑時的自動完成）：不搶焦點的小視窗，樣子跟著主題。
//! 鍵盤由路徑列的輸入框處理（見 app/suggest.rs），滑鼠點一下就前往。

use super::app;
use super::sys::*;
use super::theme::{self, Buffered};
use super::util::*;
use std::cell::{Cell, RefCell};

const CLASS: &str = "FeatherFiles.Suggest";

pub struct Item {
    /// 完整路徑
    pub path: String,
    /// 主要文字（資料夾名稱）
    pub name: String,
    /// 後面淡色的所在位置
    pub detail: String,
    pub glyph: char,
}

struct View {
    owner: HWND,
    /// 點了一列時送給 `owner` 的訊息（wparam＝第幾列）
    message: u32,
    items: RefCell<Vec<Item>>,
    selected: Cell<Option<usize>>,
    hover: Cell<Option<usize>>,
    /// 細框要自己畫（Windows 10）
    framed: Cell<bool>,
}

fn row_height() -> i32 {
    let t = app::theme();
    theme::line_height(t.fonts.body) + t.s(14)
}

fn padding() -> i32 {
    app::theme().s(6)
}

impl View {
    fn row_at(&self, y: i32) -> Option<usize> {
        let row = usize::try_from((y - padding()).div_euclid(row_height())).ok()?;
        (row < self.items.borrow().len()).then_some(row)
    }

    unsafe fn paint(&self, hdc: HDC, size: &RECT) {
        let t = app::theme();
        let p = &t.pal;
        theme::fill(hdc, size, p.surface);
        let h = row_height();
        for (i, item) in self.items.borrow().iter().enumerate() {
            let top = padding() + i as i32 * h;
            let r = RECT { left: padding(), right: size.right - padding(), top, bottom: top + h };
            let card = RECT { top: r.top + 1, bottom: r.bottom - 1, ..r };
            if self.selected.get() == Some(i) {
                theme::round_rect(hdc, &card, t.s(8), Some(p.selected_tint), None);
            } else if self.hover.get() == Some(i) {
                theme::round_rect(hdc, &card, t.s(8), Some(theme::blend(p.ink, p.surface, 0.06)), None);
            }
            let x = r.left + t.s(8);
            let icon = RECT { left: x, right: x + t.s(20), ..r };
            theme::draw_text(hdc, &item.glyph.to_string(), &icon, t.fonts.icon_small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let text_left = icon.right + t.s(10);
            let right = r.right - t.s(10);
            // 名稱最多占六成，剩下的給所在位置
            let name_w = theme::text_width(hdc, &item.name, t.fonts.body).min((right - text_left) * 3 / 5);
            let name = RECT { left: text_left, right: text_left + name_w, ..r };
            theme::draw_text(hdc, &item.name, &name, t.fonts.body, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            let detail = RECT { left: name.right + t.s(12), right, ..r };
            if detail.width() > t.s(24) {
                theme::draw_text(hdc, &item.detail, &detail, t.fonts.body_small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        if self.framed.get() {
            let c = theme::blend(p.ink, p.surface, 0.14);
            let (w, h) = (size.right, size.bottom);
            for r in [RECT::new(0, 0, w, 1), RECT::new(0, h - 1, w, 1), RECT::new(0, 0, 1, h), RECT::new(w - 1, 0, 1, h)] {
                theme::fill(hdc, &r, c);
            }
        }
    }
}

pub struct List {
    hwnd: HWND,
    // 視窗記著 View 的位址：放在 Box 裡，List 搬動時不變
    view: Box<View>,
}

impl List {
    pub fn new(owner: HWND, message: u32) -> Option<List> {
        register();
        let class = wide(CLASS);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                owner,
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if hwnd == 0 {
            return None;
        }
        let view = Box::new(View { owner, message, items: RefCell::new(Vec::new()), selected: Cell::new(None), hover: Cell::new(None), framed: Cell::new(false) });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*view as *const View as isize);
        }
        view.framed.set(!super::popup::round_corner(hwnd));
        Some(List { hwnd, view })
    }

    /// 在 `anchor`（螢幕座標）下面列出 `items`，反白第 `selected` 個；沒有項目時收起
    pub fn show(&self, anchor: RECT, mut items: Vec<Item>, selected: Option<usize>) {
        let t = app::theme();
        let top = anchor.bottom + t.s(6);
        // 超出螢幕下緣的部分不列
        let work = super::popup::work_area(POINT { x: anchor.left, y: anchor.bottom });
        let fit = ((work.bottom - top - 2 * padding()) / row_height()).max(1) as usize;
        items.truncate(fit);
        if items.is_empty() {
            self.hide();
            return;
        }
        let h = items.len() as i32 * row_height() + 2 * padding();
        let w = anchor.width().max(t.s(360)).min(work.width());
        let left = anchor.left.min(work.right - w).max(work.left);
        self.view.selected.set(selected.filter(|&i| i < items.len()));
        self.view.hover.set(None);
        *self.view.items.borrow_mut() = items;
        unsafe {
            SetWindowPos(self.hwnd, 0, left, top, w, h, SWP_NOACTIVATE);
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        invalidate(self.hwnd);
    }

    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        self.view.items.borrow_mut().clear();
        self.view.selected.set(None);
    }

    pub fn visible(&self) -> bool {
        !self.view.items.borrow().is_empty()
    }

    pub fn len(&self) -> usize {
        self.view.items.borrow().len()
    }

    pub fn selected(&self) -> Option<usize> {
        self.view.selected.get()
    }

    pub fn select(&self, i: Option<usize>) {
        self.view.selected.set(i);
        invalidate(self.hwnd);
    }

    pub fn path(&self, i: usize) -> Option<String> {
        self.view.items.borrow().get(i).map(|x| x.path.clone())
    }
}

impl Drop for List {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let view = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const View).as_ref();
    match msg {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(v) = view {
                let rect = client_rect(hwnd);
                let buf = Buffered::new(hdc, rect);
                v.paint(buf.hdc, &rect);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_MOUSEMOVE => {
            if let Some(v) = view {
                let row = v.row_at(get_y_lparam(lparam));
                if v.hover.get() != row {
                    v.hover.set(row);
                    track_mouse_leave(hwnd);
                    invalidate(hwnd);
                }
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            if let Some(v) = view {
                v.hover.set(None);
                invalidate(hwnd);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if let Some(v) = view {
                if let Some(row) = v.row_at(get_y_lparam(lparam)) {
                    PostMessageW(v.owner, v.message, row, 0);
                }
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn register() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if !DONE.with(|d| d.replace(true)) {
        register_class(unsafe { GetModuleHandleW(std::ptr::null()) }, CLASS, CS_DROPSHADOW, list_proc, IDC_ARROW);
    }
}
