//! 自訂背景圖（Windows 這一邊）：存檔、讀圖，以及鋪在主視窗與開檔視窗後面。設定值與計算見 feather_core::background。
//!
//! 整個視窗用同一個不透明度：主視窗自己畫的卡片畫好後，把圖片以「255 − 不透明度」疊上去（見 app/paint.rs），
//! 直屬的子視窗設成半透明（`WS_EX_LAYERED`，要有 app.manifest 宣告的 Windows 版本才有作用），由 DWM 和它們底下的
//! 原圖混合。所以子視窗底下要留沒蓋底色的原圖：這時主視窗不用 `WS_CLIPCHILDREN`，子視窗搬動、顯示或隱藏時
//! 原來和後來的位置都重畫（見 [`child_proc`]）。
//!
//! 圖片在背景執行緒讀取、縮成視窗的大小，好了才換上：視窗先用純色顯示，不拖慢開啟。改變視窗大小時先拉伸手上這張，
//! 停下來再重讀。只留視窗大小的那一張，不留原圖。沒有開背景圖時這些都不做。

use super::app::{self, App, WorkerMsg};
use super::sys::*;
use super::theme;
use super::util::*;
use super::wic;
use feather_core::background::{self as core, Align, Look};
use feather_core::pastefile::Pixels;
use feather_core::paths;
use std::time::SystemTime;

/// 視窗大小停下來後重讀圖片
pub const TIMER_RESIZED: usize = 29;
const RESIZED_MS: u32 = 120;

/// 存下來的背景圖（在設定檔旁邊）
pub fn path() -> Result<String, String> {
    let settings = app::settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, core::FILE_NAME))
}

/// 存著的背景圖檔（沒有、太大或格式不對時是 None）
pub fn saved() -> Option<Vec<u8>> {
    read(&path().ok()?)
}

fn read(path: &str) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > core::MAX_BYTES as u64 {
        return None;
    }
    std::fs::read(path).ok().filter(|b| core::jpeg_size(b).is_some())
}

/// 真的能解碼（匯入時檢查）
pub fn decodable(bytes: &[u8]) -> bool {
    core::jpeg_size(bytes).is_some() && render(bytes, (64, 64), &Look::default(), 0, &mut [0; 64 * 64]).is_ok()
}

/// 設定視窗按「儲存」後，存著的圖片要怎麼處理
pub enum Change {
    Keep,
    Remove,
    New(Draft),
}

impl Change {
    /// 寫入或刪除。要在設定確定存好之後才做：設定沒存成時，原本的圖片還在
    pub fn apply(&self) -> Result<(), String> {
        match self {
            Change::Keep => {}
            Change::Remove => {
                let _ = std::fs::remove_file(path()?);
            }
            Change::New(d) => app::write_atomic_bytes(&path()?, &d.bytes().ok_or_else(unusable)?)?,
        }
        Ok(())
    }
}

/// 設定視窗裡選好、還沒儲存的圖片：放在暫存資料夾，用完刪掉
pub struct Draft {
    path: String,
}

impl Draft {
    pub fn from_picture(source: &str) -> Result<Draft, String> {
        let bytes = prepare(source)?;
        let name = format!("Stillfeather-background-{}-{}-new.jpg", std::process::id(), unsafe { GetTickCount64() });
        let draft = Draft { path: std::env::temp_dir().join(name).to_string_lossy().into_owned() };
        std::fs::write(&draft.path, bytes).map_err(|e| e.to_string())?;
        Ok(draft)
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        read(&self.path)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn unusable() -> String {
    tr!("無法儲存這張圖片。", "Couldn't save this picture.", "この画像を保存できませんでした。").to_string()
}

/// 解碼並照設定裁成 `size` 大小的像素（0xFFRRGGBB，由上而下）放進 `out`。`title`：標題列在圖上佔的高度（沒有鋪上去時是 0）。
/// 要在有初始化 COM 的執行緒上呼叫
fn render(bytes: &[u8], size: (u32, u32), look: &Look, title: u32, out: &mut [u32]) -> Result<(), String> {
    whole(bytes, size, look, out)?;
    if let Some(percent) = look.title_blur.filter(|b| title > 0 && *b != look.blur) {
        // 標題列下面再一樣高的一段給過渡用
        let band = top_band(bytes, size, look.align, percent, (title * 2).min(size.1))?;
        core::mix_top(out, &band, size.0 as usize, title as usize);
    }
    Ok(())
}

/// 整張圖最上面 `rows` 列，用另一個模糊程度。只解碼、模糊需要的部分
fn top_band(bytes: &[u8], size: (u32, u32), align: Align, percent: u32, rows: u32) -> Result<Vec<u32>, String> {
    let part = |full: (u32, u32), rows: u32| -> Result<Vec<u32>, String> {
        let mut pixels = vec![0; full.0 as usize * rows as usize];
        cover_part(bytes, full, rows, align, &mut pixels)?;
        Ok(pixels)
    };
    let Some(blur) = core::blur(percent, size.0.max(size.1)) else { return part(size, rows) };
    let small = (size.0.div_ceil(blur.scale), size.1.div_ceil(blur.scale));
    // 三次移動平均各往外看一個半徑：多取這些列，結果才和整張一起模糊時一樣
    let small_rows = (rows.div_ceil(blur.scale) + 3 * blur.radius + 1).min(small.1);
    let mut pixels = part(small, small_rows)?;
    let (w, sw, sh) = (size.0 as usize, small.0 as usize, small_rows as usize);
    core::box_blur(&mut pixels, sw, sh, blur.radius);
    let mut band = vec![0; w * sh * blur.scale as usize];
    core::enlarge(&pixels, (sw, sh), &mut band, (w, sh * blur.scale as usize));
    band.truncate(w * rows as usize);
    Ok(band)
}

fn whole(bytes: &[u8], size: (u32, u32), look: &Look, out: &mut [u32]) -> Result<(), String> {
    let Some(blur) = core::blur(look.blur, size.0.max(size.1)) else { return cover(bytes, size, look.align, out) };
    // 模糊的圖不需要細節：解碼成小張的再模糊、放大，大視窗也很快
    let small = (size.0.div_ceil(blur.scale), size.1.div_ceil(blur.scale));
    let (sw, sh) = (small.0 as usize, small.1 as usize);
    let mut pixels = vec![0; sw * sh];
    cover(bytes, small, look.align, &mut pixels)?;
    core::box_blur(&mut pixels, sw, sh, blur.radius);
    core::enlarge(&pixels, (sw, sh), out, (size.0 as usize, size.1 as usize));
    Ok(())
}

fn cover(bytes: &[u8], size: (u32, u32), align: Align, out: &mut [u32]) -> Result<(), String> {
    cover_part(bytes, size, size.1, align, out)
}

/// 同 [`cover`]，只要最上面 `rows` 列
fn cover_part(bytes: &[u8], size: (u32, u32), rows: u32, align: Align, out: &mut [u32]) -> Result<(), String> {
    wic::decode_region(bytes, (size.0, rows), out, |w, h| {
        let c = core::cover((w, h), size, align)?;
        Some(wic::Region { scaled: (c.width, c.height), at: (c.x, c.y) })
    })
}

/// 可以直接貼的點陣圖
pub struct Picture {
    bitmap: HBITMAP,
    size: (i32, i32),
    /// 上緣的顏色，標題列用（只有讀進來的圖才算）
    top: Option<COLORREF>,
}

impl Picture {
    /// 新的點陣圖，內容由 `fill` 寫（由上而下的 0x??RRGGBB）
    fn new((w, h): (i32, i32), fill: impl FnOnce(&mut [u32]) -> Result<(), String>) -> Result<Picture, String> {
        if w <= 0 || h <= 0 {
            return Err("CreateDIBSection".into());
        }
        let info = BITMAPINFO::top_down_32(w, h);
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(0, &info, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                return Err("CreateDIBSection".into());
            }
            let picture = Picture { bitmap, size: (w, h), top: None };
            fill(std::slice::from_raw_parts_mut(bits as *mut u32, w as usize * h as usize))?;
            Ok(picture)
        }
    }

    /// 選進一個記憶體 DC 使用
    unsafe fn with_dc<R>(&self, target: HDC, draw: impl FnOnce(HDC) -> R) -> R {
        let dc = CreateCompatibleDC(target);
        let old = SelectObject(dc, self.bitmap);
        let r = draw(dc);
        SelectObject(dc, old);
        DeleteDC(dc);
        r
    }

    /// 拉伸成另一個大小（等比填滿、照對齊的位置裁切）：拖曳視窗邊框途中先用這張
    fn stretched(&self, size: (i32, i32), align: Align) -> Option<Picture> {
        let c = core::cover((self.size.0 as u32, self.size.1 as u32), (size.0.max(0) as u32, size.1.max(0) as u32), align)?;
        let picture = Picture::new(size, |_| Ok(())).ok()?;
        unsafe {
            self.with_dc(0, |src| {
                picture.with_dc(0, |dc| {
                    SetStretchBltMode(dc, COLORONCOLOR);
                    StretchBlt(dc, -(c.x as i32), -(c.y as i32), c.width as i32, c.height as i32, src, 0, 0, self.size.0, self.size.1, SRCCOPY);
                })
            });
        }
        Some(picture)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}

/// 背景執行緒讀好的圖
pub struct Loaded {
    source: u64,
    result: Result<Picture, String>,
}

/// 主視窗的背景圖狀態
#[derive(Default)]
pub struct Backdrop {
    /// 顯示中的設定；沒有開（或高對比模式）時 `enabled` 是 false
    look: Look,
    /// 還沒存檔的圖片（設定視窗的預覽）；None 是存著的那一張
    draft: Option<String>,
    /// 用哪一張圖：換圖片時加一，還在讀的舊圖就不換上
    source: u64,
    /// 換了圖片（`draft` 變了），下次 sync_backdrop 要重讀
    changed: bool,
    /// 讀進來時圖檔的修改時間（別的視窗換了圖片時重讀）
    stamp: Option<SystemTime>,
    /// 讀好的圖；還沒讀好、讀不到時是 None（用純色）
    picture: Option<Picture>,
    /// 視窗大小變了、新的還沒讀好時，拉伸 `picture` 成現在的大小
    stretched: Option<Picture>,
    loading: bool,
    /// 啟動時視窗還沒最大化：先照最大化後的大小讀
    expected: Option<(i32, i32)>,
    /// 讀的途中設定或大小又變了：讀完再讀一次
    again: bool,
    /// 子視窗目前的不透明度；0 是沒有設成半透明
    alpha: u8,
    /// 正在改視窗大小（見 [`set_layer`]）
    sizing: bool,
    /// Windows 不讓子視窗半透明：維持純色，不再讀圖（關掉再打開才重試）
    refused: bool,
}

impl Backdrop {
    /// 現在有圖可以鋪
    pub(super) fn shown(&self) -> bool {
        self.alpha != 0
    }

    pub(super) fn loading(&self) -> bool {
        self.loading
    }

    /// 啟動時正照著最大化後的大小讀
    pub(super) fn maximizing(&self) -> bool {
        self.expected.is_some()
    }

    pub(super) fn sizing(&self) -> bool {
        self.sizing
    }

    /// 畫的時候用的圖（視窗用戶區的大小）
    fn current(&self) -> Option<&Picture> {
        self.stretched.as_ref().or(self.picture.as_ref())
    }

    /// 確定手上的圖和視窗一樣大（剛改變大小時先拉伸）
    pub(super) fn fit(&mut self, size: (i32, i32)) {
        if !self.shown() || self.current().is_some_and(|p| p.size == size) {
            return;
        }
        self.stretched = self.picture.as_ref().filter(|p| p.size != size).and_then(|p| p.stretched(size, self.look.align));
    }

    /// 把圖片疊在已經畫好的底色與卡片上
    pub(super) unsafe fn blend(&self, dc: HDC, dirty: &RECT) {
        let (true, Some(p)) = (self.shown(), self.current()) else { return };
        if self.alpha == 255 {
            return;
        }
        let mix = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255 - self.alpha, AlphaFormat: 0 };
        let r = clipped(dirty, p.size);
        if r.width() > 0 && r.height() > 0 {
            p.with_dc(dc, |src| GdiAlphaBlend(dc, r.left, r.top, r.width(), r.height(), src, r.left, r.top, r.width(), r.height(), mix));
        }
    }

    /// 看得到的子視窗底下換成原圖（由 DWM 和半透明的子視窗混合）
    pub(super) unsafe fn under_children(&self, hwnd: HWND, dc: HDC, dirty: &RECT) {
        let (true, Some(p)) = (self.shown(), self.current()) else { return };
        let dirty = clipped(dirty, p.size);
        p.with_dc(dc, |src| {
            for child in children(hwnd) {
                if IsWindowVisible(child) == 0 {
                    continue;
                }
                let r = visible_rect(hwnd, child);
                let r = RECT { left: r.left.max(dirty.left), top: r.top.max(dirty.top), right: r.right.min(dirty.right), bottom: r.bottom.min(dirty.bottom) };
                if r.width() > 0 && r.height() > 0 {
                    BitBlt(dc, r.left, r.top, r.width(), r.height(), src, r.left, r.top, SRCCOPY);
                }
            }
        });
    }
}

fn clipped(r: &RECT, size: (i32, i32)) -> RECT {
    RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(size.0), bottom: r.bottom.min(size.1) }
}

fn children(parent: HWND) -> impl Iterator<Item = HWND> {
    let mut next = unsafe { GetWindow(parent, GW_CHILD) };
    std::iter::from_fn(move || {
        let child = next;
        if child == 0 {
            return None;
        }
        next = unsafe { GetWindow(child, GW_HWNDNEXT) };
        Some(child)
    })
}

/// 子視窗看得到的範圍（主視窗用戶區座標）：清單與側欄的視窗比較寬，多出來的捲軸用區域裁掉（見 scrollbar.rs）
unsafe fn visible_rect(parent: HWND, child: HWND) -> RECT {
    let mut r = RECT::default();
    GetWindowRect(child, &mut r);
    let mut at = POINT { x: r.left, y: r.top };
    ScreenToClient(parent, &mut at);
    let mut region = RECT::default();
    // 0 是沒有設區域
    if GetWindowRgnBox(child, &mut region) == 0 {
        region = RECT { left: 0, top: 0, right: r.width(), bottom: r.height() };
    }
    RECT { left: at.x + region.left, top: at.y + region.top, right: at.x + region.right, bottom: at.y + region.bottom }
}

/// 只重畫主視窗自己：沒有 `WS_CLIPCHILDREN` 時一般的 InvalidateRect 會連子視窗一起重畫
unsafe fn redraw_parent(hwnd: HWND, r: *const RECT) {
    RedrawWindow(hwnd, r, 0, RDW_INVALIDATE | RDW_NOCHILDREN);
}

/// 子視窗搬動、改大小、顯示或隱藏：底下要留的原圖跟著換位置
unsafe extern "system" fn child_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED {
        const STILL: u32 = SWP_NOMOVE | SWP_NOSIZE;
        let flags = (*(lparam as *const WINDOWPOS)).flags;
        let moved = flags & STILL != STILL || flags & (SWP_SHOWWINDOW | SWP_HIDEWINDOW | SWP_FRAMECHANGED) != 0;
        if moved && app::app_opt().is_some_and(|a| a.backdrop.shown()) {
            let before = (msg == WM_WINDOWPOSCHANGING).then(|| visible_rect(GetParent(hwnd), hwnd));
            let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
            let r = before.unwrap_or_else(|| visible_rect(GetParent(hwnd), hwnd));
            redraw_parent(GetParent(hwnd), &r);
            return result;
        }
    }
    (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam)
}

/// `sizing`：正在改視窗大小。分層的子視窗變大時，多出來的地方在畫好之前是全黑的；這時把全黑當成透明，
/// 露出後面的背景，拖邊框才不會閃黑塊
/// 回傳有沒有成功：執行檔沒有資訊清單時，Windows 不讓子視窗半透明
unsafe fn set_layer(child: HWND, alpha: u8, sizing: bool) -> bool {
    let ex = GetWindowLongPtrW(child, GWL_EXSTYLE) as u32;
    if alpha == 0 {
        if ex & WS_EX_LAYERED != 0 {
            SetWindowLongPtrW(child, GWL_EXSTYLE, (ex & !WS_EX_LAYERED) as isize);
        }
        return true;
    }
    if ex & WS_EX_LAYERED == 0 {
        // 重複登記同一個程序沒有作用，所以關掉再打開也只有一份；關著時它只是照樣往下傳
        (comctl().set_window_subclass)(child, child_proc, 0xB6, 0);
        SetWindowLongPtrW(child, GWL_EXSTYLE, (ex | WS_EX_LAYERED) as isize);
    }
    SetLayeredWindowAttributes(child, 0, alpha, if sizing { LWA_ALPHA | LWA_COLORKEY } else { LWA_ALPHA }) != 0
}

fn high_contrast() -> bool {
    unsafe {
        let mut hc: HIGHCONTRASTW = std::mem::zeroed();
        hc.cbSize = std::mem::size_of::<HIGHCONTRASTW>() as u32;
        // SPI_GETHIGHCONTRAST、HCF_HIGHCONTRASTON
        SystemParametersInfoW(0x0042, hc.cbSize, &mut hc as *mut _ as *mut std::ffi::c_void, 0) != 0 && hc.dwFlags & 1 != 0
    }
}

fn modified(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

impl App {
    /// 背景圖跟上設定（開啟程式、改了設定、切換高對比時）。沒開而且本來就沒開時什麼都不做
    pub(super) fn sync_backdrop(&mut self) {
        let mut look = self.settings.background;
        look.enabled = look.enabled && !high_contrast();
        let b = &mut self.backdrop;
        if !look.enabled {
            b.refused = false;
            if b.look.enabled {
                b.look = look;
                b.source += 1;
                self.show_backdrop(None);
            }
            return;
        }
        let file = b.draft.clone().or_else(|| path().ok());
        let stamp = file.as_deref().and_then(modified);
        let new_picture = std::mem::take(&mut b.changed) || !b.look.enabled || b.stamp != stamp;
        if new_picture {
            b.source += 1;
            b.stamp = stamp;
        }
        let render_again = new_picture || (b.look.blur, b.look.align, b.look.title_blur) != (look.blur, look.align, look.title_blur);
        let alpha = look.alpha();
        b.look = look;
        if b.shown() && b.alpha != alpha {
            self.layer_children(alpha);
        }
        if render_again {
            self.load_backdrop();
        }
        self.sync_caption();
    }

    /// 啟動、視窗還沒顯示時先開始讀。`maximized`：等一下會最大化，那時用戶區就是工作區
    pub(super) fn start_backdrop(&mut self, maximized: bool) {
        if maximized {
            let work = app::monitor_info(unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) }).rcWork;
            self.backdrop.expected = Some((work.width(), work.height()));
            if !self.settings.background.title_bar {
                self.backdrop.expected = Some((work.width(), work.height() - self.caption_room()));
            }
        }
        self.sync_backdrop();
        self.backdrop.expected = None;
    }

    /// 主視窗標題列的顏色：頁面底色；有背景圖時和視窗最上緣一樣，混上圖片的顏色
    pub(super) fn caption_color(&self) -> COLORREF {
        let (b, plain) = (&self.backdrop, self.theme.pal.background);
        match b.picture.as_ref().and_then(|p| p.top) {
            Some(top) if b.shown() && b.look.title_bar => theme::blend(top, plain, (255 - b.alpha) as f32 / 255.0),
            _ => plain,
        }
    }

    /// 標題列跟上背景圖：有圖而且開關開著就自己畫（圖片鋪上去），不然是 Windows 的
    fn sync_caption(&mut self) {
        self.use_own_caption(self.backdrop.shown() && self.backdrop.look.title_bar);
        theme::caption_colors(self.hwnd, &self.theme.pal, self.caption_color());
    }

    /// 設定視窗的預覽：用還沒存檔的圖片（None 是存著的那一張）。下次 sync_backdrop 才換上
    pub(super) fn draft_backdrop(&mut self, draft: Option<String>) {
        if self.backdrop.draft != draft {
            self.backdrop.draft = draft;
            self.backdrop.changed = true;
        }
    }

    /// 設定視窗只改了背景圖：主視窗立刻看效果，其他都不動（取消時由 open_settings 改回去）
    pub(super) fn preview_backdrop(&mut self, look: Look, draft: Option<String>) {
        if self.settings_backup.is_none() {
            self.settings_backup = Some(self.settings.clone());
        }
        self.settings.background = look;
        self.draft_backdrop(draft);
        self.sync_backdrop();
    }

    /// 視窗大小變了：先拉伸手上的圖（畫的時候做），停下來再重讀
    pub(super) fn backdrop_resized(&mut self) {
        if self.backdrop.look.enabled {
            unsafe {
                SetTimer(self.hwnd, TIMER_RESIZED, RESIZED_MS, std::ptr::null());
            }
        }
    }

    /// 視窗大小開始變（重排子視窗之前）、停下來了
    pub(super) fn backdrop_sizing(&mut self, sizing: bool) {
        if self.backdrop.shown() && self.backdrop.sizing != sizing {
            self.backdrop.sizing = sizing;
            for child in children(self.hwnd) {
                unsafe { set_layer(child, self.backdrop.alpha, sizing) };
            }
        }
    }

    pub(super) fn on_backdrop_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_RESIZED);
        }
        self.backdrop_sizing(false);
        let r = client_rect(self.hwnd);
        if self.backdrop.look.enabled && (self.backdrop.again || self.backdrop.picture.as_ref().is_none_or(|p| p.size != (r.width(), r.height()))) {
            self.load_backdrop();
        }
    }

    fn load_backdrop(&mut self) {
        if self.backdrop.refused {
            return;
        }
        // 圖片換上時標題列才跟著換：先算好那時的大小，不必馬上再讀一次
        let size = self.backdrop.expected.unwrap_or_else(|| self.backdrop_size(self.backdrop.look.title_bar));
        // 縮到最小時沒有大小：還原時會收到 WM_SIZE，那時再讀（on_backdrop_timer）
        if size.0 <= 0 || size.1 <= 0 {
            self.backdrop.again = true;
            return;
        }
        let title = if self.backdrop.look.title_bar { self.caption_room().max(0) as u32 } else { 0 };
        let b = &mut self.backdrop;
        if b.loading {
            b.again = true;
            return;
        }
        b.again = false;
        let Some(file) = b.draft.clone().or_else(|| path().ok()) else { return };
        let (look, source) = (b.look, b.source);
        b.loading = true;
        b.again = false;
        std::thread::spawn(move || {
            let result = read(&file).ok_or_else(String::new).and_then(|bytes| unsafe {
                CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
                let mut top = None;
                let r = Picture::new(size, |out| {
                    render(&bytes, (size.0 as u32, size.1 as u32), &look, title, out)?;
                    top = core::top_color(out, size.0 as usize).map(|(r, g, b)| rgb(r, g, b));
                    Ok(())
                })
                .map(|mut p| {
                    p.top = top;
                    p
                });
                CoUninitialize();
                r
            });
            app::post(WorkerMsg::Backdrop(Loaded { source, result }));
        });
    }

    pub(super) fn on_backdrop(&mut self, loaded: Loaded) {
        let b = &mut self.backdrop;
        b.loading = false;
        if b.look.enabled && loaded.source == b.source {
            // 讀不到或壞掉：用純色，不跳錯誤
            self.show_backdrop(loaded.result.ok());
        }
        // 讀的途中設定改了，或視窗大小又變了（最大化後馬上還原）：再讀一次
        let r = client_rect(self.hwnd);
        let other_size = self.backdrop.picture.as_ref().is_some_and(|p| p.size != (r.width(), r.height()));
        if self.backdrop.look.enabled && (std::mem::take(&mut self.backdrop.again) || other_size) {
            self.load_backdrop();
        }
    }

    /// 換上讀好的圖；None 是改回純色
    fn show_backdrop(&mut self, picture: Option<Picture>) {
        let b = &mut self.backdrop;
        let on = picture.is_some();
        if !on && !b.shown() {
            b.picture = None;
            return;
        }
        b.picture = picture;
        b.stretched = None;
        let alpha = if on { b.look.alpha() } else { 0 };
        let title_bar = on && b.look.title_bar;
        self.use_own_caption(title_bar);
        if self.backdrop.alpha != alpha {
            self.layer_children(alpha);
        } else {
            unsafe { redraw_parent(self.hwnd, std::ptr::null()) };
        }
        self.sync_caption();
    }

    /// 所有直屬子視窗換成這個不透明度（0：取消半透明，恢復原本的畫法），整個視窗重畫
    fn layer_children(&mut self, alpha: u8) {
        let was = std::mem::replace(&mut self.backdrop.alpha, alpha);
        self.backdrop.sizing &= alpha != 0;
        unsafe {
            let sizing = self.backdrop.sizing;
            let done = children(self.hwnd).into_iter().fold(true, |done, child| set_layer(child, alpha, sizing) && done);
            if !done && was == 0 {
                // 做不到半透明：維持純色，不然圖片會蓋在清單和按鈕上面
                for child in children(self.hwnd) {
                    set_layer(child, 0, false);
                }
                self.backdrop.refused = true;
                self.backdrop.alpha = 0;
                self.backdrop.picture = None;
                return;
            }
            if (was == 0) != (alpha == 0) {
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32;
                let style = if alpha == 0 { style | WS_CLIPCHILDREN } else { style & !WS_CLIPCHILDREN };
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style as isize);
            }
            if (was == 0) != (alpha == 0) {
                // 啟動時還藏著：reveal 會一次畫好
                let now = if cloaked(self.hwnd) { 0 } else { RDW_UPDATENOW };
                RedrawWindow(self.hwnd, std::ptr::null(), 0, RDW_INVALIDATE | RDW_ALLCHILDREN | now);
            } else {
                redraw_parent(self.hwnd, std::ptr::null());
            }
        }
    }

    /// 開著背景圖時建立的子視窗
    pub(super) fn backdrop_child_created(&self, child: HWND) {
        // 子視窗裡面的子視窗（「本機」頁的卡片、重新命名的輸入框）也會通知到這裡，它們跟著上一層就好
        if self.backdrop.shown() && unsafe { GetParent(child) } == self.hwnd {
            unsafe { set_layer(child, self.backdrop.alpha, self.backdrop.sizing) };
        }
    }
}

/// 使用者選的圖片變成要存的 JPEG：在另一個程序解碼（第三方的解碼器出錯也不影響），縮到長邊 `MAX_EDGE` 以內。
/// GIF 只有第 1 幀。要在有初始化 COM 的執行緒上呼叫
fn prepare(source: &str) -> Result<Vec<u8>, String> {
    let img = super::preview::decode_image(source, core::MAX_EDGE as i32)?;
    let (mut w, mut h, mut pixels) = (img.width as usize, img.height as usize, img.pixels);
    core::flatten(&mut pixels);
    let tmp = std::env::temp_dir().join(format!("Stillfeather-background-{}-{}.jpg", std::process::id(), unsafe { GetTickCount64() }));
    let tmp = tmp.to_string_lossy();
    // 解碼出來比要求的大，或很雜的圖存起來太大：長寬減半再試
    let result = (0..4).find_map(|_| {
        if w.max(h) <= core::MAX_EDGE as usize {
            let bgra = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            if let Err(e) = wic::save_jpeg(&tmp, &Pixels { width: w as u32, height: h as u32, bgra, alpha: false }) {
                return Some(Err(e));
            }
            if let Some(bytes) = read(&tmp) {
                return Some(Ok(bytes));
            }
        }
        (pixels, w, h) = core::halve(&pixels, w, h);
        None
    });
    let _ = std::fs::remove_file(&*tmp);
    result.unwrap_or_else(|| Err(unusable()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_round_trip() {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
        }
        // 左半紅、右半藍
        let (w, h) = (64u32, 32u32);
        let bgra = (0..w * h).flat_map(|i| if i % w < w / 2 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect();
        let file = std::env::temp_dir().join(format!("stillfeather-background-test-{}.jpg", std::process::id()));
        let file = file.to_string_lossy();
        wic::save_jpeg(&file, &Pixels { width: w, height: h, bgra, alpha: false }).unwrap();
        let bytes = read(&file).unwrap();
        std::fs::remove_file(&*file).unwrap();
        assert_eq!(core::jpeg_size(&bytes), Some((w, h)));
        assert!(decodable(&bytes));
        assert!(!decodable(&bytes[..bytes.len() / 8]) && !decodable(b"nope"));
        // 標題列另外模糊：上面那一條和整張都用那個程度時相同，過渡之後和原本相同
        let at_blur = |blur, title_blur| {
            let mut out = vec![0; 64 * 32];
            render(&bytes, (64, 32), &Look { blur, title_blur, ..Look::default() }, 8, &mut out).unwrap();
            out
        };
        let (sharp, soft, mixed) = (at_blur(0, None), at_blur(100, None), at_blur(0, Some(100)));
        assert_ne!(sharp, soft);
        assert_eq!(mixed[64 * 16..], sharp[64 * 16..]);
        assert!(mixed[..64 * 8].iter().zip(&soft).all(|(a, b)| (0..3).all(|c| (a >> (c * 8) & 0xFF).abs_diff(b >> (c * 8) & 0xFF) <= 6)));
        // 正方形的視窗：靠左看到紅的、靠右看到藍的
        let at = |x| {
            let mut out = [0; 64];
            cover(&bytes, (8, 8), Align { x, y: 1 }, &mut out).unwrap();
            out[8 * 4 + 4]
        };
        let (left, right) = (at(0), at(2));
        assert!(left & 0xFF < 60 && (left >> 16) & 0xFF > 200, "{left:x}");
        assert!(right & 0xFF > 200 && (right >> 16) & 0xFF < 60, "{right:x}");
    }
}
