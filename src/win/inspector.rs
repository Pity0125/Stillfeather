//! 右側的預覽窗格（像檔案總管的「預覽窗格」加「詳細資料」）：上面是內容預覽（圖片、影片、PDF、文字、程式碼、
//! Office 文件，和快速預覽同一套載入與繪製，見 preview.rs），下面是名稱和設定裡勾選的資訊。
//!
//! 它是主視窗裡的子視窗：不搶焦點，方向鍵和快速鍵照舊操作清單；滑鼠停在上面時滾輪捲動內容，Ctrl+滾輪縮放。
//! PDF、Office 和其他有登錄 Windows 預覽元件的檔案，用那個元件顯示（見 previewhandler.rs），失敗時退回內建的。
//! 要顯示什麼由主視窗決定（見 app/inspect.rs），這裡只管版面、繪製和背景載入。

use super::app;
use super::fs;
use super::media;
use super::preview::{self, Shape, Target};
use super::previewhandler::{self, Host, Item, Look};
use super::sys::*;
use super::theme::{self, glyph, Buffered};
use super::util::*;
use feather_core::{paths, quicklook};
use std::time::{Duration, Instant};

pub const CLASS: &str = "FeatherFiles.Inspector";
/// 選取改變後稍等一下再載入內容（按住方向鍵時不會每一項都解碼）；隔一陣子才選下一個時馬上載入
const TIMER_LOAD: usize = 1;
const LOAD_DELAY_MS: u32 = 90;
const QUICK_DELAY_MS: u32 = 10;
/// 預覽元件顯示後，有些會晚一點才搶走焦點：再檢查幾次
const TIMER_FOCUS: usize = 2;
/// 檔案作業中、有對話框時，預覽元件等這麼久再試
const BUSY_DELAY_MS: u32 = 300;
/// 背景讀到建立日期了（lParam 是 `Box<(String, u64)>`）
const WM_APP_CREATED: u32 = WM_APP + 43;

/// 卡片裡的留白
const PAD: i32 = 14;
/// 卡片的陰影畫在卡片外面：窗格視窗兩側和下面多留這麼多
pub const SHADOW_SIDE: i32 = 2;
pub const SHADOW_BOTTOM: i32 = 6;

/// 窗格裡的一列資訊
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    /// 太長時換行（位置、備註）；其他的列放不下就用「…」
    pub wrap: bool,
}

/// 目前要顯示的文字
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// 沒有選取
    #[default]
    Empty,
    /// 選了好幾個，或「本機」頁上的磁碟：只有標題和一行說明
    Summary { mark: char, title: String, detail: String },
    Item { name: String, rows: Vec<Row> },
}

/// 內容區放什麼
pub enum Source {
    /// 什麼都不放（沒有選取、選了好幾個）
    None,
    /// 內容預覽；`stamp` 是大小和修改時間（檔案改過就重新載入）
    Preview { target: Target, stamp: (u64, u64) },
    /// 只放大圖示（設定裡關掉「內容預覽」，或沒有內容可以看）。`path` 是空的時只畫字形
    Icon { path: String, is_dir: bool },
}

/// Windows 預覽元件的狀態
#[derive(Clone, Copy, PartialEq, Eq)]
enum Native {
    Off,
    Loading,
    Shown,
}

#[derive(Clone, PartialEq, Eq)]
enum Key {
    None,
    Preview(String, u64, u64),
    Icon(String, bool),
}

pub struct Inspector {
    pub hwnd: HWND,
    view: View,
    /// 內容預覽（和快速預覽同一套）
    state: preview::State,
    key: Key,
    pending: Option<Target>,
    /// 等著載入的檔案大小
    pending_size: u64,
    /// 上一次換內容的時間
    last_change: Option<Instant>,
    host: Host,
    native: Native,
    native_target: Option<Target>,
    native_generation: u64,
    /// 沒用預覽元件的原因（顯示在內容下面）
    notice: Option<&'static str>,
    /// 載入預覽元件前焦點在哪裡、滑鼠在哪裡
    focus_before: HWND,
    cursor_before: (i32, i32),
    focus_checks: u8,
    /// 只放圖示時的系統圖示（沒有時畫 `glyph`）
    icon: HICON,
    glyph: char,
    /// 內容區（窗格用戶區座標），畫的時候算好；滾輪用
    body: RECT,
    /// 載入影像時用的邊長：窗格拉大超過它就重新載入
    edge: i32,
    /// 圖片、影片、音樂的尺寸和長度（和清單的屬性欄分開讀，不會打斷清單的佇列）
    pub media: media::Loader,
    /// 讀到的建立日期（路徑, FILETIME；0 是讀不到）
    created: Option<(String, u64)>,
    /// 正在背景讀建立日期的路徑
    asking: Option<String>,
}

fn s(v: i32) -> i32 {
    app::theme().s(v)
}

impl Inspector {
    pub fn new() -> Inspector {
        let mut state = preview::State::new();
        state.set_cache_first();
        Inspector {
            hwnd: 0,
            view: View::Empty,
            state,
            key: Key::None,
            pending: None,
            pending_size: 0,
            last_change: None,
            host: Host::default(),
            native: Native::Off,
            native_target: None,
            native_generation: 0,
            notice: None,
            focus_before: 0,
            cursor_before: (0, 0),
            focus_checks: 0,
            icon: 0,
            glyph: glyph::DOCUMENT,
            body: RECT::default(),
            edge: 0,
            media: media::Loader::default(),
            created: None,
            asking: None,
        }
    }

    /// 換上要顯示的東西（選取改了、資料更新了）。內容和上次一樣時只更新文字，不重新載入
    pub fn show(&mut self, view: View, source: Source) {
        let key = match &source {
            Source::None => Key::None,
            Source::Preview { target, stamp } => Key::Preview(target.path.clone(), stamp.0, stamp.1),
            Source::Icon { path, is_dir } => Key::Icon(path.clone(), *is_dir),
        };
        if key != self.key {
            self.key = key;
            self.apply(source);
            invalidate(self.hwnd);
        }
        if view != self.view {
            self.view = view;
            invalidate(self.hwnd);
        }
    }

    fn apply(&mut self, source: Source) {
        unsafe {
            KillTimer(self.hwnd, TIMER_LOAD);
        }
        self.pending = None;
        self.drop_icon();
        self.notice = None;
        match source {
            Source::None => {
                self.hide_native();
                preview::clear(&mut self.state);
            }
            // 舊的內容留著，稍後換上新的：按住方向鍵時不會每一項都閃一下
            Source::Preview { target, stamp } => {
                self.pending = Some(target);
                self.pending_size = stamp.0;
                let quick = self.last_change.replace(Instant::now()).is_none_or(|t| t.elapsed() > Duration::from_millis(250));
                unsafe {
                    SetTimer(self.hwnd, TIMER_LOAD, if quick { QUICK_DELAY_MS } else { LOAD_DELAY_MS }, std::ptr::null());
                }
            }
            Source::Icon { path, is_dir } => {
                self.hide_native();
                preview::clear(&mut self.state);
                self.glyph = if is_dir { glyph::FOLDER } else { glyph::DOCUMENT };
                // 網路上的檔案取圖示要連線，可能卡住介面：只畫字形
                if fs::on_local_drive(&path) {
                    self.icon = preview::file_icon(&path, is_dir);
                }
            }
        }
    }

    fn drop_icon(&mut self) {
        if self.icon != 0 {
            unsafe {
                DestroyIcon(self.icon);
            }
            self.icon = 0;
        }
    }

    /// `downloaded`：網路下載的檔案也給預覽元件；`busy`：正在做檔案作業或有對話框
    fn load_pending(&mut self, downloaded: bool, busy: bool) {
        unsafe {
            KillTimer(self.hwnd, TIMER_LOAD);
        }
        let Some(target) = self.pending.take() else { return };
        let item = self.handler_item(&target, downloaded);
        // 預覽元件會開著檔案：作業做完再載入
        if busy && item.is_some() {
            self.pending = Some(target);
            unsafe {
                SetTimer(self.hwnd, TIMER_LOAD, BUSY_DELAY_MS, std::ptr::null());
            }
            return;
        }
        let r = client_rect(self.hwnd);
        self.edge = r.width().max(r.height() / 2).max(s(240));
        match item {
            Some(item) => self.show_native(target, item),
            None => {
                self.hide_native();
                preview::load_into(&mut self.state, target, self.edge);
            }
        }
        invalidate(self.hwnd);
    }

    /// 這個檔案能交給哪個 Windows 預覽元件（沒有、或用內建的比較好是 None）
    fn handler_item(&self, target: &Target, downloaded: bool) -> Option<Item> {
        if target.is_dir || target.restore || self.pending_size == 0 || paths::is_device_path(&target.path) {
            return None;
        }
        if !quicklook::uses_preview_handler(quicklook::classify(&target.name)) {
            return None;
        }
        let clsid = previewhandler::handler_for(&paths::extension_lower(&target.name))?;
        Some(Item { path: target.path.clone(), clsid, allow_downloaded: downloaded })
    }

    fn show_native(&mut self, target: Target, item: Item) {
        preview::clear(&mut self.state);
        self.native_target = Some(target);
        self.native = Native::Loading;
        let focus = unsafe { GetFocus() };
        if focus != 0 && !self.inside(focus) {
            self.focus_before = focus;
        }
        let pt = cursor_pos();
        self.cursor_before = (pt.x, pt.y);
        let rect = self.native_rect();
        let t = app::theme();
        let mut font: LOGFONTW = unsafe { std::mem::zeroed() };
        unsafe {
            GetObjectW(t.fonts.ui, std::mem::size_of::<LOGFONTW>() as i32, &mut font as *mut LOGFONTW as *mut std::ffi::c_void);
        }
        let look = Look { background: t.pal.surface, ink: t.pal.ink, font };
        self.native_generation = self.host.show(self.hwnd, item, rect, look);
    }

    fn hide_native(&mut self) {
        if self.native == Native::Off {
            return;
        }
        self.take_focus_back();
        self.native = Native::Off;
        self.native_target = None;
        self.host.hide();
        unsafe {
            KillTimer(self.hwnd, TIMER_FOCUS);
        }
    }

    /// 要改名、刪除、搬移檔案之前：預覽元件放開檔案，作業做完再載入
    pub fn release_file(&mut self) {
        if self.native == Native::Off {
            return;
        }
        self.take_focus_back();
        self.host.release();
        self.native = Native::Off;
        self.pending = self.native_target.take();
        unsafe {
            KillTimer(self.hwnd, TIMER_FOCUS);
            SetTimer(self.hwnd, TIMER_LOAD, BUSY_DELAY_MS, std::ptr::null());
        }
        invalidate(self.hwnd);
    }

    /// 程式要結束
    pub fn shutdown(&mut self) {
        self.native = Native::Off;
        self.host.shutdown();
    }

    fn inside(&self, hwnd: HWND) -> bool {
        unsafe { IsChild(self.hwnd, hwnd) != 0 }
    }

    /// 焦點在預覽元件裡時還給原本的地方
    fn take_focus_back(&self) {
        unsafe {
            let focus = GetFocus();
            if focus != 0 && self.inside(focus) && IsWindow(self.focus_before) != 0 {
                SetFocus(self.focus_before);
            }
        }
    }

    /// 元件自己搶走焦點時拿回來（使用者把滑鼠移過去點它的不算）
    fn guard_focus(&self) {
        let pt = cursor_pos();
        if (pt.x, pt.y) == self.cursor_before || !self.contains(pt) {
            self.take_focus_back();
        }
    }

    /// 預覽元件的結果
    pub fn on_handler(&mut self, generation: u64, code: isize) {
        if generation != self.native_generation || self.native == Native::Off {
            return;
        }
        if code == 0 {
            self.native = Native::Shown;
            self.guard_focus();
            self.focus_checks = 0;
            unsafe {
                SetTimer(self.hwnd, TIMER_FOCUS, 300, std::ptr::null());
            }
        } else {
            // 改用內建的預覽
            self.native = Native::Off;
            self.notice = (code == previewhandler::DOWNLOADED)
                .then(|| tr!("網路下載的檔案只做簡易預覽（和檔案總管一樣）。要看原本版面：右鍵 › 內容 › 解除封鎖，或在設定裡開啟。", "Downloaded files get the simple preview, as in File Explorer. For the real layout: right-click › Properties › Unblock, or turn it on in Settings.", "ダウンロードしたファイルは、エクスプローラーと同じく簡易プレビューになります。元のレイアウトで表示するには、右クリック › プロパティ で「許可する」にチェックを入れるか、設定でオンにしてください。"));
            if let Some(target) = self.native_target.take() {
                preview::load_into(&mut self.state, target, self.edge);
            }
        }
        invalidate(self.hwnd);
    }

    /// 焦點在預覽元件裡時按了 Esc、Tab 等；回傳 true 表示要開關窗格（Alt+P）
    pub fn on_handler_key(&mut self, vk: u32) -> bool {
        if vk == u32::from(b'P') {
            return true;
        }
        self.take_focus_back();
        false
    }

    /// 預覽元件要放的範圍（照目前的版面算）
    fn native_rect(&self) -> RECT {
        let View::Item { name, rows } = &self.view else { return RECT::default() };
        let inner = inner_rect(&card_rect(&client_rect(self.hwnd)));
        unsafe {
            let dc = GetDC(self.hwnd);
            let layout = layout(dc, &inner, name, rows, Shape::Text, false, 0, self.notice);
            ReleaseDC(self.hwnd, dc);
            layout.body
        }
    }

    /// 背景載好的內容是窗格在等的就換上（`true`：這個結果是窗格的）
    pub fn on_loaded(&mut self, generation: u64, path: &str, result: &mut Option<Result<preview::Loaded, fs::FsError>>) -> bool {
        if !preview::wants(&self.state, generation) {
            return false;
        }
        if let Some(result) = result.take() {
            if preview::apply_result(&mut self.state, generation, path, result) {
                invalidate(self.hwnd);
            }
        }
        true
    }

    /// 主題、縮放改了：影像是疊在卡片底色上產生的，下一次 [`Self::show`] 重新載入
    pub fn reload(&mut self) {
        self.key = Key::None;
        self.hide_native();
        preview::clear(&mut self.state);
        self.drop_icon();
        invalidate(self.hwnd);
    }

    /// 窗格拉寬超過載入影像時的大小：下一次 [`Self::show`] 重新載入清楚一點的
    pub fn resized(&mut self) {
        let width = client_rect(self.hwnd).width();
        if matches!(preview::shape(&self.state), Shape::Image(w, h) if width > self.edge + s(40) && w.max(h) >= self.edge - s(2)) {
            self.key = Key::None;
        }
    }

    /// 建立日期：本機的直接讀；其他位置在背景讀，讀到後窗格收到 [`WM_APP_CREATED`]
    pub fn created(&mut self, path: &str) -> Option<u64> {
        if let Some((p, t)) = &self.created {
            if p == path {
                return (*t != 0).then_some(*t);
            }
        }
        if paths::is_device_path(path) {
            return None;
        }
        if fs::on_local_drive(path) {
            let t = fs::creation_time(path).unwrap_or(0);
            self.created = Some((path.to_string(), t));
            return (t != 0).then_some(t);
        }
        if self.asking.as_deref() != Some(path) {
            self.asking = Some(path.to_string());
            let (hwnd, path) = (self.hwnd, path.to_string());
            std::thread::spawn(move || {
                let t = fs::creation_time(&path).unwrap_or(0);
                let done = Box::into_raw(Box::new((path, t)));
                if unsafe { PostMessageW(hwnd, WM_APP_CREATED, 0, done as LPARAM) } == 0 {
                    drop(unsafe { Box::from_raw(done) });
                }
            });
        }
        None
    }

    /// 滑鼠在窗格上（螢幕座標）
    pub fn contains(&self, pt: POINT) -> bool {
        if unsafe { IsWindowVisible(self.hwnd) } == 0 {
            return false;
        }
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r);
        }
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    }

    pub fn wheel(&mut self, delta: i32, horizontal: bool) {
        if self.body.height() <= 0 {
            return;
        }
        if horizontal {
            preview::hwheel_in(&mut self.state, self.hwnd, &self.body, delta);
        } else if unsafe { GetKeyState(VK_CONTROL) } < 0 {
            let pt = cursor_in(self.hwnd);
            preview::zoom_wheel(&mut self.state, self.hwnd, &self.body, delta, pt);
        } else {
            preview::wheel_in(&mut self.state, self.hwnd, &self.body, delta);
        }
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, CS_DBLCLKS, proc, IDC_ARROW);
}

pub fn create(owner: HWND) -> HWND {
    let class = wide(CLASS);
    let name = wide(tr!("預覽窗格", "Preview pane", "プレビューウィンドウ"));
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            10,
            10,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(a) = app::app_opt() {
                let buf = Buffered::new(hdc, client_rect(hwnd));
                paint(&mut a.inspector, hwnd, buf.hdc);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_TIMER if wparam == TIMER_LOAD => {
            if let Some(a) = app::app_opt() {
                let busy = a.op_busy || unsafe { IsWindowEnabled(a.hwnd) } == 0;
                a.inspector.load_pending(a.settings.preview_downloaded, busy);
            }
            return 0;
        }
        WM_TIMER if wparam == TIMER_FOCUS => {
            if let Some(a) = app::app_opt() {
                let i = &mut a.inspector;
                i.guard_focus();
                i.focus_checks += 1;
                if i.focus_checks >= 2 {
                    KillTimer(hwnd, TIMER_FOCUS);
                } else {
                    SetTimer(hwnd, TIMER_FOCUS, 700, std::ptr::null());
                }
            }
            return 0;
        }
        WM_TIMER if wparam == preview::ANIM_TIMER => {
            if let Some(a) = app::app_opt() {
                preview::animate(&mut a.inspector.state, hwnd);
            }
            return 0;
        }
        previewhandler::WM_APP_HANDLER => {
            if let Some(a) = app::app_opt() {
                a.inspector.on_handler(wparam as u64, lparam);
            }
            return 0;
        }
        previewhandler::WM_APP_HANDLER_KEY => {
            if let Some(a) = app::app_opt() {
                if a.inspector.on_handler_key(wparam as u32) {
                    a.inspector.take_focus_back();
                    a.toggle_preview_pane();
                }
            }
            return 0;
        }
        // 放大的圖片：拖曳移動、點兩下回到原本大小
        WM_LBUTTONDOWN => {
            if let Some(a) = app::app_opt() {
                let i = &mut a.inspector;
                if preview::drag_start(&mut i.state, &i.body, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }) {
                    SetCapture(hwnd);
                }
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            if let Some(a) = app::app_opt() {
                preview::drag_move(&mut a.inspector.state, hwnd, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) });
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if let Some(a) = app::app_opt() {
                preview::drag_end(&mut a.inspector.state);
                ReleaseCapture();
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            if let Some(a) = app::app_opt() {
                preview::drag_end(&mut a.inspector.state);
            }
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            if let Some(a) = app::app_opt() {
                let i = &mut a.inspector;
                preview::zoom_reset(&mut i.state, hwnd, &i.body);
            }
            return 0;
        }
        WM_TIMER if wparam == media::TIMER_MERGE => {
            if let Some(a) = app::app_opt() {
                a.inspector.media.merge_due(hwnd);
                a.sync_inspector();
            }
            return 0;
        }
        media::WM_APP_MEDIA => {
            if let (Some(done), Some(a)) = (media::take_done(lparam), app::app_opt()) {
                a.inspector.media.on_result(hwnd, *done);
            }
            return 0;
        }
        WM_APP_CREATED => {
            if lparam != 0 {
                let done = Box::from_raw(lparam as *mut (String, u64));
                if let Some(a) = app::app_opt() {
                    if a.inspector.asking.as_ref() == Some(&done.0) {
                        a.inspector.asking = None;
                    }
                    a.inspector.created = Some(*done);
                    a.sync_inspector();
                }
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// 卡片在窗格裡的位置
fn card_rect(rect: &RECT) -> RECT {
    RECT { left: rect.left + s(SHADOW_SIDE), top: rect.top, right: rect.right - s(SHADOW_SIDE), bottom: rect.bottom - s(SHADOW_BOTTOM) }
}

fn inner_rect(card: &RECT) -> RECT {
    RECT { left: card.left + s(PAD), top: card.top + s(PAD), right: card.right - s(PAD), bottom: card.bottom - s(PAD) }
}

fn paint(i: &mut Inspector, hwnd: HWND, dc: HDC) {
    let t = app::theme();
    let p = &t.pal;
    let rect = client_rect(hwnd);
    theme::fill(dc, &rect, p.background);
    let card = card_rect(&rect);
    theme::card(dc, &card, s(20), p.surface, Some(theme::blend(p.ink, p.surface, 0.05)), p, t.dpi);
    let inner = inner_rect(&card);
    let Inspector { view, state, body, icon, glyph: g, pending, native, notice, host, .. } = i;
    match view {
        View::Empty => {
            *body = RECT::default();
            placeholder(dc, &inner, glyph::PREVIEW_PANE, "", tr!("選取一個項目即可預覽", "Select an item to preview it", "項目を選択するとプレビューできます"));
        }
        View::Summary { mark, title, detail } => {
            *body = RECT::default();
            placeholder(dc, &inner, *mark, title, detail);
        }
        View::Item { name, rows } => {
            item(hwnd, dc, &inner, name, rows, state, body, (*icon, *g), pending.is_some(), *native, *notice);
            // 窗格大小、資訊列變了：預覽元件跟著搬
            if *native != Native::Off {
                host.set_rect(*body);
            }
        }
    }
}

/// 沒有內容可看時放在中間：圓底圖示、標題和一行說明
fn placeholder(dc: HDC, r: &RECT, g: char, title: &str, text: &str) {
    let t = app::theme();
    let p = &t.pal;
    let f = &t.fonts;
    let d = s(56);
    let top = (r.top + r.height() * 2 / 5 - d).max(r.top);
    let circle = RECT::new(r.left + (r.width() - d) / 2, top, d, d);
    theme::round_rect(dc, &circle, d, Some(theme::blend(p.ink, p.surface, 0.06)), None);
    theme::draw_text(dc, &g.to_string(), &circle, f.icon, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    let mut y = circle.bottom + s(14);
    if !title.is_empty() {
        let lh = theme::line_height(f.body_bold);
        theme::draw_text(dc, title, &RECT { left: r.left, top: y, right: r.right, bottom: y + lh }, f.body_bold, p.ink, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += lh + s(6);
    }
    let rest = RECT { left: r.left, top: y, right: r.right, bottom: r.bottom };
    theme::draw_text(dc, text, &rest, f.body_small, p.muted, DT_CENTER | DT_WORDBREAK);
}

/// 項目版面的各部分大小
struct Layout {
    body: RECT,
    caption_h: i32,
    notice_h: i32,
    name_h: i32,
    label_w: i32,
    heights: Vec<i32>,
}

#[allow(clippy::too_many_arguments)]
fn layout(dc: HDC, inner: &RECT, name: &str, rows: &[Row], shape: Shape, captioned: bool, previous_h: i32, notice: Option<&str>) -> Layout {
    let t = app::theme();
    let f = &t.fonts;
    let w = inner.width();
    let wrapped = DT_WORDBREAK | DT_EDITCONTROL;
    let name_lh = theme::line_height(f.body_bold);
    let lh = theme::line_height(f.body_small);
    let name_h = theme::text_height(dc, name, f.body_bold, w, wrapped).clamp(name_lh, name_lh * 2);
    let label_w = (rows.iter().map(|r| theme::text_width(dc, r.label, f.body_small)).max().unwrap_or(0) + s(14)).min(w * 45 / 100);
    let value_w = (w - label_w).max(1);
    let heights: Vec<i32> = rows
        .iter()
        .map(|r| if r.wrap { theme::text_height(dc, &r.value, f.body_small, value_w, wrapped).clamp(lh, lh * 3) } else { lh })
        .collect();
    let rows_h: i32 = heights.iter().map(|h| h + s(6)).sum();
    let info_h = name_h + if rows.is_empty() { 0 } else { s(18) + rows_h };
    let caption_h = if captioned { lh + s(6) } else { 0 };
    let notice_h = notice.map_or(0, |text| theme::text_height(dc, text, f.body_small, w, wrapped) + s(8));
    let gap = s(12);
    // 內容至少留一小塊；資訊太多時下面的列被裁掉
    let avail = (inner.height() - info_h - gap - caption_h - notice_h).max(s(96).min(inner.height()));
    let content_h = match shape {
        Shape::Image(iw, ih) => {
            let shown = if iw > w { (ih as i64 * w as i64 / iw.max(1) as i64) as i32 } else { ih };
            (shown + s(8)).clamp(s(96).min(avail), avail)
        }
        Shape::Text => avail,
        Shape::Message => s(170).min(avail),
        // 載入中保持原來的高度，名稱和資訊不上下跳
        Shape::Loading if previous_h > 0 => previous_h.min(avail),
        Shape::Loading => s(200).min(avail),
        Shape::Empty => s(96).min(avail),
    };
    let body = RECT { left: inner.left, top: inner.top, right: inner.right, bottom: inner.top + content_h };
    Layout { body, caption_h, notice_h, name_h, label_w, heights }
}

/// 一個項目：內容（或大圖示）、名稱、資訊列
#[allow(clippy::too_many_arguments)]
fn item(hwnd: HWND, dc: HDC, inner: &RECT, name: &str, rows: &[Row], state: &mut preview::State, body: &mut RECT, (icon, g): (HICON, char), loading: bool, native: Native, notice: Option<&str>) {
    let t = app::theme();
    let p = &t.pal;
    let f = &t.fonts;
    let wrapped = DT_WORDBREAK | DT_EDITCONTROL;
    let lh = theme::line_height(f.body_small);
    // 預覽元件用整個內容區（沒有說明行）
    let shape = if native == Native::Off { preview::shape(state) } else { Shape::Text };
    let captioned = native == Native::Off && matches!(shape, Shape::Text);
    let Layout { body: area, caption_h, notice_h, name_h, label_w, heights } = layout(dc, inner, name, rows, shape, captioned, body.height(), notice);
    *body = area;
    let mut y = body.bottom;
    unsafe {
        SaveDC(dc);
        IntersectClipRect(dc, inner.left, inner.top, inner.right, inner.bottom);
    }
    if native != Native::Off {
        // 顯示好的元件蓋在上面
        if native == Native::Loading {
            theme::draw_text(dc, tr!("正在載入預覽…", "Loading preview…", "プレビューを読み込んでいます…"), body, f.ui, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    } else if matches!(shape, Shape::Empty) {
        // 要載入的內容還沒開始時先空著
        if !loading {
            if icon != 0 {
                let d = s(48);
                unsafe {
                    DrawIconEx(dc, body.left + (body.width() - d) / 2, body.top + (body.height() - d) / 2, icon, d, d, 0, 0, DI_NORMAL);
                }
            } else {
                theme::draw_text(dc, &g.to_string(), body, f.icon, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
    } else {
        let caption = preview::paint_content(state, hwnd, dc, &area);
        if caption_h > 0 {
            let r = RECT { left: inner.left, top: y + s(4), right: inner.right, bottom: y + caption_h };
            theme::draw_text(dc, &caption, &r, f.body_small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            y += caption_h;
        }
    }
    if let Some(text) = notice {
        let r = RECT { left: inner.left, top: y + s(6), right: inner.right, bottom: y + notice_h };
        theme::draw_text(dc, text, &r, f.body_small, p.muted, wrapped);
        y += notice_h;
    }
    y += s(12);
    let r = RECT { left: inner.left, top: y, right: inner.right, bottom: y + name_h };
    theme::draw_text(dc, name, &r, f.body_bold, p.ink, wrapped | DT_END_ELLIPSIS);
    y += name_h;
    if !rows.is_empty() {
        y += s(8);
        theme::fill(dc, &RECT { left: inner.left, top: y, right: inner.right, bottom: y + 1 }, theme::blend(p.ink, p.surface, 0.08));
        y += s(10);
        for (row, h) in rows.iter().zip(heights) {
            if y >= inner.bottom {
                break;
            }
            let label = RECT { left: inner.left, top: y, right: inner.left + label_w - s(8), bottom: y + lh };
            theme::draw_text(dc, row.label, &label, f.body_small, p.muted, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            let value = RECT { left: inner.left + label_w, top: y, right: inner.right, bottom: y + h };
            let format = if row.wrap { wrapped | DT_END_ELLIPSIS } else { DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS };
            theme::draw_text(dc, &row.value, &value, f.body_small, p.ink, format);
            y += h + s(6);
        }
    }
    unsafe {
        RestoreDC(dc, -1);
    }
}
