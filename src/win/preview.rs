//! 快速預覽：圖片、文字、程式碼（語法上色）、PDF 第 1 頁、影片縮圖，以及 Word、Excel、PowerPoint 與 OpenDocument 文件。
//!
//! - 懸停（[`Mode::Hover`]）：滑鼠停在清單的項目上就在游標旁顯示小視窗，內容載好才出現；
//!   視窗不接收滑鼠（滑鼠穿透到清單），移到別的項目就跟著換，移開、點擊、捲動或按鍵就關閉。
//! - 按住空白鍵（[`Mode::Hold`]）：預覽選取的項目（懸停中則放大懸停的項目），置中顯示，放開就關閉；
//!   按住時的自動重複會被忽略，用方向鍵換選取，預覽會跟著換。
//! - 右鍵選單（[`Mode::Pinned`]）：置中並維持開著，直到按空白鍵、Esc 或 ×。
//! - 不搶走鍵盤焦點（清單仍可操作）；置中時文字與程式碼可用滾輪捲動。
//! - 圖片、影片與 PDF 在短命的子程序解碼（本程式以 `--preview-worker` 模式執行），
//!   透過 Windows Shell 的縮圖介面取得影像，並讀出原始尺寸與影片長度；程式本身不常駐解碼器。
//!   預覽窗格先拿系統縮圖快取裡現成的（[`Opts::cache_first`]），有的話不用等子程序。
//! - PDF 先試 Windows 的縮圖介面（裝了 PDF 縮圖處理程式時很快）；沒有時由系統內建的 Windows PowerShell 5.1 + Windows.Data.Pdf 輸出第 1 頁 PNG。
//! - 文字讀取前 1 MiB，在背景執行緒解碼（UTF-8／UTF-16／系統字碼頁）並上色；CSV、TSV 排成表格。
//! - Ctrl+滾輪縮放；放大的圖片可以拖曳移動，點兩下回到原本大小（[`zoom_wheel`]）。
//! - Office 文件在背景執行緒直接讀 ZIP 裡的 XML（[`office`]），不需要安裝 Office：文件與簡報排成段落、標題、
//!   清單與表格，試算表顯示成有欄名與列號的格線；簡報另外請 Windows 產生第 1 張投影片的縮圖當封面（有縮圖處理程式時）。
//! - 雲端尚未下載或離線的檔案不讀取（避免觸發下載）；子程序超過 8 秒會被終止。
//! - GIF 動畫用 [`gif`] 一次解一格，畫得到時才接著播（[`animate`]）。

use super::anim;
use super::crashlog::{crumb, mark};
use super::app::{self, WorkerMsg};
use super::fs::{self, FsError};
use super::icons::{archive_icon, own_archive_icon};
use super::popup::work_area;
use super::sys::*;
use super::theme::{self, Buffered};
use super::util::*;
use feather_core::gif;
use feather_core::keymap::Combo;
use feather_core::lru::ByteLru;
use feather_core::office::{self, Block, Document, Format, Office, Table, Workbook};
use feather_core::paths;
use feather_core::quicklook::{self, Decoded, Doc, Kind, Lang, Tok};
use feather_core::zip::Zip;
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const POPUP_CLASS: &str = "FeatherFiles.Preview";
/// 選取改變後稍等一下再載入（按住方向鍵時不會每一項都解碼）
pub const TIMER_ID: usize = 1;
const FOLLOW_DELAY_MS: u32 = 90;
/// 按住空白鍵預覽時，定期確認空白鍵還按著（放開的訊息被輸入法吃掉時也能關閉）
pub const HOLD_TIMER: usize = 6;
/// GIF 動畫換下一格（掛在畫出它的視窗上：快速預覽或預覽窗格）
pub const ANIM_TIMER: usize = 40;
const HOLD_POLL_MS: u32 = 60;
/// 懸停預覽載入較久（PDF、影片）時，過這麼久才先顯示「正在載入」
pub const SHOW_TIMER: usize = 7;
const SHOW_DELAY_MS: u32 = 350;
/// 懸停中換到別的項目：上一個的畫面最多留這麼久，新內容還沒好就改顯示「正在載入」
const SWITCH_LOADING_MS: u32 = 140;
/// 縮圖最長邊的上限（像素）
const MAX_EDGE: i32 = 1280;
const MAX_IMAGE_BYTES: u64 = 1024 * 1024 * 1024;
/// 超過這個大小的 GIF 只顯示第 1 幀（整個檔案要讀進記憶體）
const MAX_ANIM_BYTES: u64 = 64 * 1024 * 1024;
/// 放大圖片時最多要這麼大的邊長
const ZOOM_EDGE: i32 = 3000;
/// Ctrl+滾輪一格放大縮小的倍率
const ZOOM_STEP: f64 = 1.2;
/// 縮放範圍（百分比）：圖片可以放到 8 倍；文字、文件、試算表 50%～400%
const IMAGE_ZOOM: (u32, u32) = (100, 800);
const TEXT_ZOOM: (u32, u32) = (50, 400);
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
/// 簡報封面縮圖的最長邊
const COVER_EDGE: i32 = 960;
const TIMEOUT: Duration = Duration::from_secs(8);
const MAGIC: &[u8; 4] = b"FFP2";

/// 要預覽的項目（由清單的選取產生）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    /// 標題下方的說明：類型 · 大小 · 修改日期
    pub meta: String,
    /// 資源回收筒裡的項目：右上角是「還原」不是「開啟」，Enter 不開啟
    pub restore: bool,
}

/// 預覽的開法
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 滑鼠停在項目上：游標旁的小視窗，滑鼠穿透
    Hover,
    /// 按住空白鍵：置中，放開就關閉
    Hold,
    /// 右鍵選單：置中，維持開著
    Pinned,
}

/// 設定中的開關
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub images: bool,
    pub pdf: bool,
    /// 「按鍵預覽」：懸停的預覽是按住預覽鍵才出現的
    pub space: bool,
    /// 快速預覽的快速鍵（沒有設定時是 None）
    pub key: Option<Combo>,
    /// 圖片、影片先拿系統縮圖快取裡的（預覽窗格用；不顯示原始尺寸）
    pub cache_first: bool,
}

/// 背景載入的結果
#[derive(Clone)]
pub enum Loaded {
    Image(Image),
    Text { doc: Doc, caption: String },
    /// Office 文件；簡報可能附上第 1 張投影片的縮圖
    Office { office: Office, cover: Option<Image>, caption: String },
    /// GIF 動畫：第一格已經畫好，停 `delay` 毫秒
    Animation { player: Box<gif::Player>, delay: u32, caption: String },
    Message(String),
}

#[derive(Clone)]
pub struct Image {
    /// 系統快取裡的小縮圖，清楚的還在做：先放大填滿
    pub provisional: bool,
    pub width: i32,
    pub height: i32,
    /// BGRA，由上而下。
    pub pixels: Vec<u32>,
    pub caption: String,
}

enum Content {
    Loading,
    Image { bitmap: HBITMAP, w: i32, h: i32, caption: String, provisional: bool },
    Text { doc: Doc, caption: String },
    /// Word、PowerPoint 與 OpenDocument 文字／簡報：段落、標題、清單與表格（排版結果依寬度快取）
    Document { doc: Document, cover: Option<Cover>, caption: String, layout: DocLayout },
    /// Excel 與 OpenDocument 試算表：儲存格格線（欄寬依內容、建立時的 DPI）
    Sheet { book: Workbook, caption: String, cols: Vec<i32>, gutter: i32, dpi: u32, zoom: u32 },
    Message(String),
}

/// 簡報封面（第 1 張投影片的縮圖）
struct Cover {
    bitmap: HBITMAP,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hot {
    None,
    Open,
    Close,
}

struct Anim {
    player: Box<gif::Player>,
    delay: u32,
    /// 下一格的計時器已經設了
    armed: bool,
}

pub struct State {
    anim: Option<Anim>,
    pub popup: HWND,
    target: Option<Target>,
    /// 選取改變後等待載入的項目
    pending: Option<Target>,
    opts: Opts,
    /// 置中的範圍（Stillfeather 視窗，螢幕座標）
    area: RECT,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
    content: Content,
    /// 資訊卡用的大圖示
    icon: HICON,
    /// 文字：第一個可見行；文件：捲動的像素；試算表：第一個可見列
    scroll: usize,
    /// 試算表：第一個可見欄
    hscroll: usize,
    /// 等寬字型與建立時的 DPI×1000＋縮放
    mono: (HFONT, u32),
    /// 文件預覽的字型
    doc_fonts: Option<DocFonts>,
    hot: Hot,
    tracking: bool,
    mode: Mode,
    /// 懸停時的游標位置與所在螢幕的工作區（螢幕座標）
    cursor: POINT,
    work: RECT,
    /// 縮放百分比（100 = 原本的大小）
    zoom: u32,
    /// 放大的圖片移了多少（像素）
    pan: (i32, i32),
    /// 正在拖曳放大的圖片：上一次的滑鼠位置
    drag: Option<POINT>,
    /// 載入目前影像時要求的邊長；放大超過它時再載一次清楚的
    edge: i32,
    /// 正在載清楚一點的影像
    sharpening: bool,
    /// 放大試算表時用的字型：（百分比, DPI, 內容, 欄名）
    sheet_fonts: Option<(u32, u32, HFONT, HFONT)>,
    /// 名稱折成好幾行時，標題列多出來的高度（像素）
    title_extra: i32,
}

impl State {
    pub fn new() -> State {
        State {
            popup: 0,
            target: None,
            pending: None,
            opts: Opts { images: true, pdf: true, space: false, key: None, cache_first: false },
            area: RECT::default(),
            generation: 0,
            cancel: None,
            content: Content::Loading,
            anim: None,
            icon: 0,
            scroll: 0,
            hscroll: 0,
            mono: (0, 0),
            doc_fonts: None,
            hot: Hot::None,
            tracking: false,
            mode: Mode::Pinned,
            cursor: POINT::default(),
            work: RECT::default(),
            zoom: 100,
            pan: (0, 0),
            drag: None,
            edge: 0,
            sharpening: false,
            sheet_fonts: None,
            title_extra: 0,
        }
    }

    /// 預覽窗格：圖片先拿系統的縮圖快取
    pub(super) fn set_cache_first(&mut self) {
        self.opts.cache_first = true;
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, POPUP_CLASS, CS_DROPSHADOW | CS_DBLCLKS, popup_proc, IDC_ARROW);
}

pub fn create_popup(owner: HWND) -> HWND {
    let class = wide(POPUP_CLASS);
    let name = wide(tr!("快速預覽", "Quick preview", "クイックプレビュー"));
    unsafe {
        // 不搶焦點：鍵盤仍留在清單，方向鍵換項目、空白鍵或 Esc 關閉
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        // 顯示時由我們自己淡入，關掉系統的視窗開關動畫以免重複；Windows 11 上用圓角。
        let off: BOOL = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const BOOL as *const std::ffi::c_void, 4);
        let round: u32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const u32 as *const std::ffi::c_void, 4);
        hwnd
    }
}

pub fn is_open(state: &State) -> bool {
    state.target.is_some()
}

/// 是否是「按住空白鍵」的預覽（放開就關閉）。
pub fn is_holding(state: &State) -> bool {
    is_open(state) && state.mode == Mode::Hold
}

/// 開著時是哪一種預覽。
pub fn mode(state: &State) -> Option<Mode> {
    is_open(state).then_some(state.mode)
}

/// 正在預覽的項目。
pub fn target(state: &State) -> Option<&Target> {
    state.target.as_ref()
}

/// 預覽鍵實際上是否還按著。
pub fn key_held(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// 開啟（或換成另一個項目、換成另一種開法）。`area` 是 Stillfeather 視窗的螢幕範圍，置中時顯示在其中；
/// `cursor` 是懸停時的游標位置（螢幕座標），其他開法不使用。
pub fn open(state: &mut State, owner: HWND, target: Target, area: RECT, cursor: POINT, opts: Opts, mode: Mode) {
    crumb("預覽：開啟");
    let was_open = is_open(state);
    let visible = unsafe { IsWindowVisible(state.popup) } != 0;
    state.area = area;
    state.cursor = cursor;
    if mode == Mode::Hover {
        state.work = work_area(cursor);
    }
    state.opts = opts;
    state.pending = None;
    state.mode = mode;
    state.hot = Hot::None;
    unsafe {
        KillTimer(owner, TIMER_ID);
        KillTimer(owner, SHOW_TIMER);
        if mode == Mode::Hold {
            SetTimer(owner, HOLD_TIMER, HOLD_POLL_MS, std::ptr::null());
        } else {
            KillTimer(owner, HOLD_TIMER);
        }
    }
    set_click_through(state.popup, mode == Mode::Hover);
    // 同一個項目（例如懸停時按住空白鍵放大）：已載入或正在載入就不重新載入
    if !(was_open && state.target.as_ref() == Some(&target)) {
        start(state, target);
    }
    if mode == Mode::Hover && matches!(state.content, Content::Loading) {
        // 懸停：內容載好才出現，不閃「正在載入」；載入較久時才先顯示載入中。
        // 已經顯示著上一個項目（滑鼠換到下一個）時不先隱藏：隱藏再淡入每換一次就閃一下，用起來卡卡的。
        // 先留著上一個的畫面，新的內容載好就直接換上；載入比較久才換成這個項目的「正在載入」。
        let delay = if visible { SWITCH_LOADING_MS } else { SHOW_DELAY_MS };
        unsafe {
            SetTimer(owner, SHOW_TIMER, delay, std::ptr::null());
        }
        return;
    }
    reveal(state, visible);
}

/// 調整位置並顯示（原本沒顯示就淡入）。
fn reveal(state: &mut State, visible: bool) {
    mark("預覽：顯示");
    place(state);
    if !visible {
        anim::fade_in(state.popup, if state.mode == Mode::Hover { 110.0 } else { 140.0 });
    }
    unsafe {
        SetWindowPos(state.popup, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// 懸停預覽載入較久：先顯示「正在載入」。
pub fn on_show_timer(state: &mut State, owner: HWND) {
    unsafe {
        KillTimer(owner, SHOW_TIMER);
    }
    if !is_open(state) {
        return;
    }
    if unsafe { IsWindowVisible(state.popup) } == 0 {
        reveal(state, false);
    } else if matches!(state.content, Content::Loading) {
        // 還留著上一個項目的畫面：換成這個項目的「正在載入」，並移到游標旁
        place(state);
    }
}

/// 懸停時滑鼠要穿透預覽視窗，才不會擋住清單（移到預覽底下的項目也能換）。
fn set_click_through(hwnd: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let next = if on { ex | WS_EX_TRANSPARENT } else { ex & !WS_EX_TRANSPARENT };
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
        }
    }
}

/// 預覽開著時清單的選取改變：稍等一下再換（連續按方向鍵時只載入最後一個）。
pub fn follow(state: &mut State, owner: HWND, target: Option<Target>) {
    // 懸停的預覽跟著滑鼠，不跟著選取
    if !is_open(state) || state.mode == Mode::Hover {
        return;
    }
    let Some(t) = target else { return };
    if state.target.as_ref() == Some(&t) && state.pending.is_none() {
        return;
    }
    state.pending = Some(t);
    unsafe {
        SetTimer(owner, TIMER_ID, FOLLOW_DELAY_MS, std::ptr::null());
    }
}

pub fn on_timer(state: &mut State, owner: HWND) {
    unsafe {
        KillTimer(owner, TIMER_ID);
    }
    if let Some(t) = state.pending.take() {
        if is_open(state) {
            start(state, t);
            invalidate(state.popup);
        }
    }
}

pub fn close(state: &mut State, owner: HWND) {
    if !is_open(state) && state.cancel.is_none() {
        return;
    }
    crumb("預覽：關閉");
    unsafe {
        KillTimer(owner, TIMER_ID);
        KillTimer(owner, HOLD_TIMER);
        KillTimer(owner, SHOW_TIMER);
    }
    if let Some(c) = state.cancel.take() {
        c.store(true, Ordering::Relaxed);
    }
    state.target = None;
    state.pending = None;
    state.generation = next_generation();
    set_content(state, Content::Loading);
    if state.popup != 0 {
        show(state.popup, false);
    }
}

/// Stillfeather 視窗移動或改變大小：預覽跟著置中。
pub fn reposition(state: &mut State, area: RECT) {
    if is_open(state) && state.mode != Mode::Hover {
        state.area = area;
        place(state);
    }
}

/// 載入序號：快速預覽和右側的預覽窗格各有一個 [`State`]，共用同一個序號，結果才不會認錯
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn next_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::Relaxed) + 1
}

/// 這個結果是不是這一個在等的
pub(super) fn wants(state: &State, generation: u64) -> bool {
    state.generation == generation && state.target.is_some()
}

/// 內容區要畫的是什麼（預覽窗格排版用）
#[derive(Clone, Copy)]
pub(super) enum Shape {
    Empty,
    Loading,
    /// 影像與它的大小
    Image(i32, i32),
    /// 文字、文件、試算表：給它多高都用得上
    Text,
    Message,
}

pub(super) fn shape(state: &State) -> Shape {
    if state.target.is_none() {
        return Shape::Empty;
    }
    match &state.content {
        Content::Loading => Shape::Loading,
        // 放大的圖片用整個內容區
        Content::Image { .. } if state.zoom != 100 => Shape::Text,
        // 快取的小圖照要載入的大小排版，清楚的到了不會跳一下
        Content::Image { w, h, provisional: true, .. } => {
            let scale = state.edge as f32 / (*w).max(*h).max(1) as f32;
            Shape::Image((*w as f32 * scale) as i32, (*h as f32 * scale) as i32)
        }
        Content::Image { w, h, .. } => Shape::Image(*w, *h),
        Content::Text { .. } | Content::Document { .. } | Content::Sheet { .. } => Shape::Text,
        Content::Message(_) => Shape::Message,
    }
}

/// 不顯示了：停掉載入、放掉影像
pub(super) fn clear(state: &mut State) {
    if let Some(c) = state.cancel.take() {
        c.store(true, Ordering::Relaxed);
    }
    state.target = None;
    state.pending = None;
    state.generation = next_generation();
    reset_view(state);
    set_content(state, Content::Loading);
}

/// 換項目：縮放、平移回到原本的樣子
fn reset_view(state: &mut State) {
    state.zoom = 100;
    state.pan = (0, 0);
    state.drag = None;
    state.sharpening = false;
}

fn set_content(state: &mut State, content: Content) {
    state.anim = None;
    let old = std::mem::replace(&mut state.content, content);
    if let Content::Image { bitmap, .. } | Content::Document { cover: Some(Cover { bitmap, .. }), .. } = old {
        if bitmap != 0 {
            unsafe {
                DeleteObject(bitmap);
            }
        }
    }
    if state.icon != 0 {
        unsafe {
            DestroyIcon(state.icon);
        }
        state.icon = 0;
    }
    state.scroll = 0;
    state.hscroll = 0;
}

/// 開始載入某個項目（取消前一個）。
fn start(state: &mut State, target: Target) {
    // 依置中時的大小產生影像，懸停後按住空白鍵放大時不必重新載入
    let (cw, ch) = center_box(state);
    load_into(state, target, cw.max(ch).min(MAX_EDGE));
}

/// 在背景載入 `target`（影像邊長 `edge`），結果以 [`WorkerMsg::Preview`] 送回
pub(super) fn load_into(state: &mut State, target: Target, edge: i32) {
    if let Some(c) = state.cancel.take() {
        c.store(true, Ordering::Relaxed);
    }
    state.generation = next_generation();
    let generation = state.generation;
    reset_view(state);
    // 換項目時保留目前的視窗大小，內容載好再調整，避免閃動
    set_content(state, Content::Loading);
    state.target = Some(target.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancel = Some(cancel.clone());
    let edge = edge.min(MAX_EDGE);
    state.edge = edge;
    let opts = state.opts;
    mark("預覽：開始載入");
    std::thread::spawn(move || {
        mark("背景：載入開始");
        if let Some((img, sharp)) = opts.cache_first.then(|| cached_thumbnail(&target, edge, opts)).flatten() {
            if !cancel.load(Ordering::Relaxed) {
                app::post(WorkerMsg::Preview { generation, path: target.path.clone(), result: Ok(Loaded::Image(img)) });
            }
            // 快取裡只有小的時先顯示它，接著照常做清楚的；GIF 的快取縮圖只有第一格，接著還要載動畫
            if (sharp && paths::extension_lower(&target.path) != "gif") || cancel.load(Ordering::Relaxed) {
                return;
            }
        }
        let mut result = load(&target, edge, opts, &cancel);
        // 資源回收筒裡沒有內容可看的檔案：說明裡不提示按 Enter 開啟
        if target.restore && !target.is_dir && matches!(result, Ok(Loaded::Message(_))) {
            result = Ok(Loaded::Message(tr!("這個檔案沒有內容預覽。還原後就能開啟。", "There's no content preview for this file. Restore it to open it.", "このファイルのコンテンツプレビューはありません。開くには復元してください。").to_string()));
        }
        mark("背景：載入結束");
        if !cancel.load(Ordering::Relaxed) {
            app::post(WorkerMsg::Preview { generation, path: target.path, result });
        }
    });
}

pub fn on_result(state: &mut State, generation: u64, path: &str, result: Result<Loaded, FsError>) {
    let visible = unsafe { IsWindowVisible(state.popup) } != 0;
    if !apply_result(state, generation, path, result) {
        return;
    }
    if visible {
        place(state);
    } else {
        // 懸停的預覽在內容載好時才出現
        reveal(state, false);
    }
    mark("預覽：結果處理完成");
}

/// 背景載好的內容是這一個在等的就換上（`true`）
pub(super) fn apply_result(state: &mut State, generation: u64, path: &str, result: Result<Loaded, FsError>) -> bool {
    if generation != state.generation || state.target.as_ref().map(|t| t.path.as_str()) != Some(path) {
        return false;
    }
    crumb("預覽：收到結果");
    let t = app::theme();
    if std::mem::take(&mut state.sharpening) {
        // 放大後要的清楚版本：換掉影像，縮放和位置不動
        if let (Content::Image { bitmap, w, h, provisional, .. }, Ok(Loaded::Image(img))) = (&mut state.content, &result) {
            if img.width > *w {
                unsafe {
                    DeleteObject(*bitmap);
                }
                (*bitmap, *w, *h) = (make_bitmap(img, t.pal.surface), img.width, img.height);
                *provisional = false;
                return true;
            }
        }
        return false;
    }
    let mut anim = None;
    let content = match result {
        Err(FsError::Cancelled) => return false,
        Err(FsError::Message(m)) => Content::Message(m.text),
        Ok(Loaded::Message(m)) => Content::Message(m),
        Ok(Loaded::Image(img)) => Content::Image { bitmap: make_bitmap(&img, t.pal.surface), w: img.width, h: img.height, caption: img.caption, provisional: img.provisional },
        Ok(Loaded::Animation { player, delay, caption }) => {
            let (w, h) = player.size();
            let bitmap = frame_bitmap(&player, t.pal.surface);
            anim = Some(Anim { player, delay, armed: false });
            Content::Image { bitmap, w, h, caption, provisional: false }
        }
        Ok(Loaded::Text { doc, caption }) => Content::Text { doc, caption },
        Ok(Loaded::Office { office: Office::Document(doc), cover, caption }) => Content::Document {
            doc,
            cover: cover.filter(|c| c.width > 0 && c.height > 0).map(|c| Cover { bitmap: make_bitmap(&c, t.pal.surface), w: c.width, h: c.height }),
            caption,
            layout: DocLayout::default(),
        },
        Ok(Loaded::Office { office: Office::Workbook(book), caption, .. }) => sheet_content(book, caption),
    };
    set_content(state, content);
    state.anim = anim;
    if matches!(state.content, Content::Message(_)) {
        mark("預覽：取得圖示");
        state.icon = file_icon(path, state.target.as_ref().is_some_and(|t| t.is_dir));
    }
    true
}

// ---------------------------------------------------------------- 版面

/// 標題列的高度（名稱一行時；名稱折行時再加 [`State::title_extra`]）
const HEADER: i32 = 60;
/// 名稱最多幾行
const TITLE_LINES: i32 = 6;
/// 名稱照寬度折行（沒有空格的長檔名從字中間折）
const TITLE_FMT: u32 = DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX;
const FOOTER: i32 = 34;
const PAD: i32 = 14;

fn s(v: i32) -> i32 {
    app::theme().s(v)
}

/// 預覽視窗最大的寬高：懸停時是游標旁的小視窗（依螢幕大小），其他時候依 Stillfeather 視窗大小。
fn max_box(state: &State) -> (i32, i32) {
    if state.mode == Mode::Hover {
        let w = state.work;
        return ((w.width() * 40 / 100).clamp(s(320), s(560)), (w.height() * 55 / 100).clamp(s(240), s(500)));
    }
    center_box(state)
}

/// 置中時的最大寬高
fn center_box(state: &State) -> (i32, i32) {
    let a = state.area;
    let w = (a.width() * 72 / 100).clamp(s(440), s(1100)).min((a.width() - s(40)).max(s(320)));
    let h = (a.height() * 84 / 100).clamp(s(320), s(820)).min((a.height() - s(40)).max(s(240)));
    (w, h)
}

/// 名稱的範圍（視窗寬 `width`；高度是一行）
fn title_rect(state: &State, width: i32) -> RECT {
    let (open_r, _) = header_buttons(&RECT::new(0, 0, width, 0));
    let right = if state.mode == Mode::Hover { width - s(PAD) - s(4) } else { open_r.left - s(12) };
    RECT { left: s(PAD) + s(4), top: s(10), right, bottom: s(10) + app::theme().fonts.ui_height + s(4) }
}

/// 視窗寬 `width` 時，名稱折行後標題列要多高
fn title_extra(state: &State, width: i32) -> i32 {
    let Some(target) = &state.target else { return 0 };
    let font = app::theme().fonts.ui_bold;
    unsafe {
        let hdc = GetDC(state.popup);
        let h = theme::text_height(hdc, &target.name, font, title_rect(state, width).width(), TITLE_FMT);
        ReleaseDC(state.popup, hdc);
        let line = theme::line_height(font);
        (h - line).clamp(0, line * (TITLE_LINES - 1))
    }
}

/// 依內容決定視窗大小（不含名稱折行多出來的高度）：圖片貼合比例，文字用最大範圍，訊息用小卡片。
fn desired_size(state: &State) -> (i32, i32) {
    let (mw, mh) = max_box(state);
    match &state.content {
        Content::Image { w, h, .. } => {
            let bw = (mw - 2 * s(PAD)) as f32;
            let bh = (mh - s(HEADER) - s(FOOTER) - s(PAD)) as f32;
            let scale = (bw / *w as f32).min(bh / *h as f32).min(1.0);
            let iw = (*w as f32 * scale).round() as i32;
            let ih = (*h as f32 * scale).round() as i32;
            ((iw + 2 * s(PAD)).max(s(440)), ih + s(HEADER) + s(FOOTER) + s(PAD))
        }
        Content::Text { .. } | Content::Document { .. } => (mw, mh),
        // 試算表：小的表格用剛好的大小
        Content::Sheet { book, cols, gutter, .. } if !book.table.rows.is_empty() => {
            let rh = sheet_row_height(state.zoom);
            let w = 2 * s(PAD) + gutter + cols.iter().sum::<i32>() + s(4);
            let h = s(HEADER) + s(FOOTER) + s(SHEET_TOP) + rh * (book.table.rows.len() as i32 + 1) + s(10);
            (w.clamp(s(440).min(mw), mw), h.clamp(s(220).min(mh), mh))
        }
        Content::Sheet { .. } | Content::Message(_) => card_size(state, mw, mh),
        Content::Loading => {
            let r = window_rect(state.popup);
            if unsafe { IsWindowVisible(state.popup) } != 0 && r.width() > 0 {
                (r.width(), r.height() - state.title_extra)
            } else {
                card_size(state, mw, mh)
            }
        }
    }
}

/// 訊息與載入中的小卡片
fn card_size(state: &State, mw: i32, mh: i32) -> (i32, i32) {
    if state.mode == Mode::Hover {
        (s(400).min(mw), s(240).min(mh))
    } else {
        (s(480).min(mw), s(300).min(mh))
    }
}

fn place(state: &mut State) {
    let (w, h) = desired_size(state);
    state.title_extra = title_extra(state, w);
    // 名稱折行多出來的高度不能讓視窗超出畫面：放不下時內容讓位
    let room = if state.mode == Mode::Hover { state.work.height() } else { state.area.height() - s(40) };
    let h = (h + state.title_extra).min(room.max(h));
    let (x, y) = if state.mode == Mode::Hover {
        hover_origin(state, w, h)
    } else {
        let a = state.area;
        (a.left + (a.width() - w) / 2, a.top + (a.height() - h) / 2)
    };
    unsafe {
        SetWindowPos(state.popup, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    invalidate(state.popup);
}

/// 懸停：放在游標右邊（放不下就左邊），垂直方向略高於游標，並留在螢幕工作區內。
fn hover_origin(state: &State, w: i32, h: i32) -> (i32, i32) {
    let c = state.cursor;
    let wk = state.work;
    let gap = s(24);
    let x = if c.x + gap + w <= wk.right {
        c.x + gap
    } else if c.x - gap - w >= wk.left {
        c.x - gap - w
    } else {
        (wk.right - w).max(wk.left)
    };
    let y = (c.y - h / 3).clamp(wk.top, (wk.bottom - h).max(wk.top));
    (x, y)
}

fn header_buttons(rect: &RECT) -> (RECT, RECT) {
    let b = s(32);
    let top = (s(HEADER) - b) / 2;
    let close = RECT::new(rect.right - s(PAD) - b, top, b, b);
    let open = RECT::new(close.left - s(8) - s(72), top, s(72), b);
    (open, close)
}

fn body_rect(state: &State, rect: &RECT) -> RECT {
    RECT { left: rect.left + s(PAD), top: rect.top + s(HEADER) + state.title_extra, right: rect.right - s(PAD), bottom: rect.bottom - s(FOOTER) }
}

/// 圖片顯示的範圍（上面留一點空）
fn image_box(body: &RECT) -> RECT {
    RECT { top: body.top + s(PAD) / 2, ..*body }
}

/// 剛好放進框裡的倍率（小圖不放大；快取的小縮圖例外）
fn fit_scale(ib: &RECT, w: i32, h: i32, provisional: bool) -> f32 {
    let fit = (ib.width() as f32 / w.max(1) as f32).min(ib.height() as f32 / h.max(1) as f32);
    if provisional {
        fit
    } else {
        fit.min(1.0)
    }
}

fn window_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut r);
    }
    r
}

// ---------------------------------------------------------------- 繪製

/// 程式碼的顏色：關鍵字用重點色，其餘是不含綠色的柔和色系；深淺色各一組。
fn tok_color(tok: Tok, pal: &theme::Palette) -> COLORREF {
    let dark = theme::is_dark_color(pal.surface);
    let rgb = |r: u32, g: u32, b: u32| r | (g << 8) | (b << 16);
    match (tok, dark) {
        (Tok::Keyword | Tok::Heading, _) => pal.accent,
        (Tok::Comment, _) => pal.muted,
        (Tok::Type | Tok::Tag, true) => rgb(0x8F, 0xB8, 0xE8),
        (Tok::Type | Tok::Tag, false) => rgb(0x2F, 0x5F, 0x9E),
        (Tok::Function | Tok::Attr, true) => rgb(0xB9, 0xA6, 0xE8),
        (Tok::Function | Tok::Attr, false) => rgb(0x6A, 0x4F, 0xB0),
        (Tok::String, true) => rgb(0xD9, 0xB6, 0x7C),
        (Tok::String, false) => rgb(0x9A, 0x6A, 0x12),
        (Tok::Number | Tok::Constant, true) => rgb(0xE3, 0xA0, 0xB5),
        (Tok::Number | Tok::Constant, false) => rgb(0xB0, 0x3A, 0x62),
        (Tok::Variable, true) => rgb(0x9C, 0xC9, 0xE0),
        (Tok::Variable, false) => rgb(0x1E, 0x6E, 0x8C),
    }
}

/// 等寬字型：優先 Cascadia Mono，沒有安裝時用 Consolas。
fn mono_font(state: &mut State) -> HFONT {
    mark("預覽：等寬字型");
    let dpi = app::theme().dpi;
    let zoom = state.zoom;
    let key = dpi * 1000 + zoom;
    if state.mono.0 != 0 && state.mono.1 == key {
        return state.mono.0;
    }
    unsafe {
        if state.mono.0 != 0 {
            DeleteObject(state.mono.0);
        }
        let make = |face: &str| {
            let f = wide(face);
            CreateFontW(-MulDiv(10 * zoom as i32, dpi as i32, 7200), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, f.as_ptr())
        };
        let mut font = make("Cascadia Mono");
        let dc = GetDC(0);
        let old = SelectObject(dc, font);
        let mut name = [0u16; 64];
        let n = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr());
        SelectObject(dc, old);
        ReleaseDC(0, dc);
        if !String::from_utf16_lossy(&name[..n.max(0) as usize]).trim_end_matches('\0').eq_ignore_ascii_case("Cascadia Mono") {
            DeleteObject(font);
            font = make("Consolas");
        }
        state.mono = (font, key);
        font
    }
}

fn text_size(dc: HDC, text: &[u16]) -> SIZE {
    let mut sz = SIZE::default();
    if text.is_empty() {
        return sz;
    }
    unsafe {
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut sz);
    }
    sz
}

/// 文字內容的行高與一屏可見行數
fn text_metrics(state: &mut State) -> (i32, i32) {
    let font = mono_font(state);
    unsafe {
        let dc = GetDC(0);
        let old = SelectObject(dc, font);
        let sz = text_size(dc, &[b'0' as u16]);
        SelectObject(dc, old);
        ReleaseDC(0, dc);
        (sz.cy + s(3), sz.cx)
    }
}

fn paint_text(state: &mut State, dc: HDC, body: &RECT) {
    let font = mono_font(state);
    let (lh, cw) = text_metrics(state);
    let t = app::theme();
    let p = &t.pal;
    let Content::Text { doc, .. } = &state.content else { return };
    if doc.lines.is_empty() {
        theme::draw_text(dc, tr!("（空白檔案）", "(Empty file)", "（空のファイル）"), body, t.fonts.ui, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        return;
    }
    let gutter = text_gutter(doc.lines.len(), cw);
    let shift = state.hscroll as i32;
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        SaveDC(dc);
        IntersectClipRect(dc, body.left, body.top, body.right, body.bottom);
        // 行號欄的底色
        theme::fill(dc, &RECT { left: body.left, top: body.top, right: body.left + gutter - s(8), bottom: body.bottom }, theme::blend(p.ink, p.surface, 0.035));
        let visible = (body.height() / lh + 1).max(1) as usize;
        let rows = || doc.lines.iter().enumerate().skip(state.scroll).take(visible);
        for (row, _) in rows() {
            let y = body.top + s(4) + (row - state.scroll) as i32 * lh;
            let num: Vec<u16> = (row + 1).to_string().encode_utf16().collect();
            let nw = text_size(dc, &num).cx;
            SetTextColor(dc, theme::blend(p.muted, p.surface, 0.75));
            TextOutW(dc, body.left + gutter - s(16) - nw, y, num.as_ptr(), num.len() as i32);
        }
        // 內容往左右捲時不蓋到行號
        IntersectClipRect(dc, body.left + gutter - s(8), body.top, body.right, body.bottom);
        for (row, line) in rows() {
            let y = body.top + s(4) + (row - state.scroll) as i32 * lh;
            // 片段之間的空隙是一般文字
            let mut x = body.left + gutter - shift;
            let mut at = 0usize;
            let mut segments: Vec<(usize, usize, COLORREF)> = Vec::new();
            for sp in &line.spans {
                if sp.start > at {
                    segments.push((at, sp.start, p.ink));
                }
                segments.push((sp.start, sp.end, tok_color(sp.tok, p)));
                at = sp.end;
            }
            if at < line.text.len() {
                segments.push((at, line.text.len(), p.ink));
            }
            for (a, b, color) in segments {
                if x > body.right {
                    break;
                }
                if a >= b {
                    continue;
                }
                let w: Vec<u16> = line.text[a..b].encode_utf16().collect();
                SetTextColor(dc, color);
                TextOutW(dc, x, y, w.as_ptr(), w.len() as i32);
                x += text_size(dc, &w).cx;
            }
        }
        RestoreDC(dc, -1);
        SelectObject(dc, old);
    }
}

/// 行號欄的寬度
fn text_gutter(lines: usize, cw: i32) -> i32 {
    lines.max(1).to_string().len() as i32 * cw + s(18)
}

/// 文字左右捲 `delta` 像素（最長的一行完整看得到就停）
fn scroll_text_sideways(state: &mut State, hwnd: HWND, body: &RECT, delta: i32) {
    let (_, cw) = text_metrics(state);
    let Content::Text { doc, .. } = &state.content else { return };
    // 全形字算兩格
    let columns = doc.lines.iter().map(|l| l.text.chars().map(|c| if u32::from(c) >= 0x1100 { 2 } else { 1 }).sum::<usize>()).max().unwrap_or(0);
    let width = (columns as i64 * cw as i64).min(i32::MAX as i64 / 4) as i32;
    let max = (width - (body.width() - text_gutter(doc.lines.len(), cw)) + s(12)).max(0);
    let next = (state.hscroll as i32 + delta).clamp(0, max) as usize;
    if next != state.hscroll {
        state.hscroll = next;
        invalidate(hwnd);
    }
}

/// 內容區（`body`）畫目前的內容；回傳內容的說明（影像尺寸、行數…）
pub(super) fn paint_content(state: &mut State, hwnd: HWND, dc: HDC, body: &RECT) -> String {
    let t = app::theme();
    let p = &t.pal;
    let f = &t.fonts;
    match &state.content {
        Content::Loading => {
            theme::draw_text(dc, tr!("正在載入預覽…", "Loading preview…", "プレビューを読み込んでいます…"), body, f.ui, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            String::new()
        }
        Content::Message(m) => {
            mark("預覽：paint 訊息");
            let icon_size = s(48);
            let mut text_top = body.top + body.height() / 2 - s(10);
            if state.icon != 0 {
                let iy = body.top + body.height() / 2 - icon_size - s(14);
                unsafe {
                    DrawIconEx(dc, body.left + (body.width() - icon_size) / 2, iy, state.icon, icon_size, icon_size, 0, 0, DI_NORMAL);
                }
                text_top = iy + icon_size + s(14);
            }
            let tr = RECT { left: body.left + s(24), top: text_top, right: body.right - s(24), bottom: body.bottom };
            theme::draw_text(dc, m, &tr, f.ui, p.muted, DT_CENTER | DT_TOP | DT_WORDBREAK);
            String::new()
        }
        Content::Image { bitmap, w, h, caption, provisional } => {
            mark("預覽：paint 圖片");
            // 畫出來了才排下一格：視窗關掉或收起來就自然停住
            if let Some(a) = state.anim.as_mut().filter(|a| !a.armed) {
                a.armed = true;
                unsafe {
                    SetTimer(hwnd, ANIM_TIMER, a.delay, std::ptr::null());
                }
            }
            let (bitmap, w, h, caption, provisional) = (*bitmap, *w, *h, caption.clone(), *provisional);
            let ib = image_box(body);
            let zoom = state.zoom;
            let scale = fit_scale(&ib, w, h, provisional) * zoom as f32 / 100.0;
            let (dw, dh) = (((w as f32 * scale).round() as i32).max(1), ((h as f32 * scale).round() as i32).max(1));
            // 超出框的部分才能移動
            let room = |shown: i32, size: i32| ((shown - size) / 2).max(0);
            let (mx, my) = (room(dw, ib.width()), room(dh, ib.height()));
            state.pan = (state.pan.0.clamp(-mx, mx), state.pan.1.clamp(-my, my));
            let x = ib.left + (ib.width() - dw) / 2 + state.pan.0;
            let y = ib.top + (ib.height() - dh) / 2 + state.pan.1;
            if bitmap != 0 {
                unsafe {
                    SaveDC(dc);
                    IntersectClipRect(dc, ib.left, ib.top, ib.right, ib.bottom);
                }
                blit(dc, bitmap, w, h, x, y, dw, dh);
                if zoom == 100 {
                    // 淺色的圖片邊緣補一條細框
                    let frame = theme::blend(p.ink, p.surface, 0.14);
                    theme::round_rect(dc, &RECT::new(x - 1, y - 1, dw + 2, dh + 2), 0, None, Some(frame));
                }
                unsafe {
                    RestoreDC(dc, -1);
                }
            }
            with_zoom(caption, zoom)
        }
        Content::Document { caption, .. } => {
            let caption = caption.clone();
            mark("預覽：paint 文件");
            paint_document(state, dc, body);
            with_zoom(caption, state.zoom)
        }
        Content::Sheet { caption, .. } => {
            let caption = caption.clone();
            mark("預覽：paint 試算表");
            paint_sheet(state, dc, body);
            with_zoom(caption, state.zoom)
        }
        Content::Text { caption, .. } => {
            let caption = caption.clone();
            mark("預覽：paint 文字");
            paint_text(state, dc, body);
            mark("預覽：paint 文字完成");
            with_zoom(caption, state.zoom)
        }
    }
}

/// [`ANIM_TIMER`] 到了：換下一格並重畫
pub(super) fn animate(state: &mut State, hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, ANIM_TIMER);
    }
    let Some(anim) = state.anim.as_mut() else { return };
    anim.armed = false;
    let Some(delay) = anim.player.advance() else { return };
    anim.delay = delay;
    let next = frame_bitmap(&anim.player, app::theme().pal.surface);
    if let Content::Image { bitmap, .. } = &mut state.content {
        unsafe {
            DeleteObject(*bitmap);
        }
        *bitmap = next;
        invalidate(hwnd);
    }
}

/// 動畫目前的畫面做成點陣圖，透明的地方是卡片底色
fn frame_bitmap(player: &gif::Player, bg: COLORREF) -> HBITMAP {
    let back = 0xFF00_0000 | (bg & 0xFF) << 16 | (bg & 0xFF00) | (bg >> 16) & 0xFF;
    let (width, height) = player.size();
    let pixels = player.pixels().iter().map(|&p| if p == 0 { back } else { p }).collect();
    make_bitmap(&Image { provisional: false, width, height, pixels, caption: String::new() }, bg)
}

/// 放大或縮小時，說明後面附上倍率
fn with_zoom(caption: String, zoom: u32) -> String {
    if zoom == 100 {
        caption
    } else {
        trf!("{caption} · {zoom}%", "{caption} · {zoom}%", "{caption} · {zoom}%")
    }
}

fn paint(state: &mut State, hwnd: HWND, dc: HDC) {
    mark("預覽：paint 開始");
    let rect = client_rect(hwnd);
    let t = app::theme();
    let p = &t.pal;
    let f = &t.fonts;
    theme::fill(dc, &rect, p.surface);
    theme::round_rect(dc, &rect, 0, None, Some(p.line));
    let Some(target) = state.target.clone() else { return };
    // 標題：名稱與說明
    let (open_r, close_r) = header_buttons(&rect);
    let buttons = state.mode != Mode::Hover;
    let extra = state.title_extra;
    let mut title = title_rect(state, rect.width());
    title.bottom += extra;
    if extra > 0 {
        theme::draw_text(dc, &target.name, &title, f.ui_bold, p.ink, TITLE_FMT | DT_END_ELLIPSIS);
    } else {
        theme::draw_text(dc, &target.name, &title, f.ui_bold, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    let header = s(HEADER) + extra;
    let meta = RECT { top: title.bottom, bottom: header - s(6), ..title };
    theme::draw_text(dc, &target.meta, &meta, f.small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    // 開啟、關閉按鈕（懸停時滑鼠穿透，不顯示）
    if buttons {
        let hot_fill = |on: bool| if on { p.hover } else { p.surface };
        theme::round_rect(dc, &open_r, open_r.height(), Some(hot_fill(state.hot == Hot::Open)), Some(p.line));
        let open_label = if target.restore { tr!("還原", "Restore", "元に戻す") } else { tr!("開啟", "Open", "開く") };
        theme::draw_text(dc, open_label, &open_r, f.ui, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        theme::round_rect(dc, &close_r, close_r.height(), Some(hot_fill(state.hot == Hot::Close)), None);
        theme::draw_text(dc, &theme::glyph::CLOSE.to_string(), &close_r, f.icon_small, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    let line = RECT { left: rect.left + s(PAD), top: header - 1, right: rect.right - s(PAD), bottom: header };
    theme::fill(dc, &line, theme::blend(p.ink, p.surface, 0.08));
    // 內容
    let body = body_rect(state, &rect);
    mark("預覽：paint 內容");
    let caption = paint_content(state, hwnd, dc, &body);
    mark("預覽：paint 底部");
    // 底部：操作提示與內容說明
    let foot = RECT { left: rect.left + s(PAD) + s(4), top: rect.bottom - s(FOOTER), right: rect.right - s(PAD) - s(4), bottom: rect.bottom };
    let sep = RECT { left: rect.left + s(PAD), top: foot.top, right: rect.right - s(PAD), bottom: foot.top + 1 };
    theme::fill(dc, &sep, theme::blend(p.ink, p.surface, 0.08));
    let scroll_hint = match state.content {
        Content::Image { .. } => Some(tr!("Ctrl+滾輪縮放", "Ctrl+wheel to zoom", "Ctrl+ホイールで拡大/縮小")),
        Content::Text { .. } | Content::Document { .. } => Some(tr!("滾輪捲動，加 Ctrl 縮放", "Wheel to scroll, Ctrl+wheel to zoom", "ホイールでスクロール、Ctrlを押しながらで拡大/縮小")),
        Content::Sheet { .. } => Some(tr!("滾輪捲動（Shift 左右，Ctrl 縮放）", "Wheel to scroll (Shift sideways, Ctrl to zoom)", "ホイールでスクロール（Shiftで左右、Ctrlで拡大/縮小）")),
        _ => None,
    };
    // 預覽鍵照目前的快速鍵寫（沒有設快速鍵時不提）；`k` 放在句子裡（中文和英數之間空一格）
    let k = state.opts.key.map(|c| c.inline_label()).unwrap_or_default();
    let close = state.opts.key.map_or_else(|| "Esc".to_string(), |c| trf!("{}或 Esc", "{} or Esc", "{} またはEsc", c.inline_label().trim_start()));
    let hint = match (state.mode, scroll_hint) {
        (Mode::Hover, _) if state.opts.key.is_none() => tr!("移開滑鼠就關閉", "Move the mouse away to close", "マウスを離すと閉じます").to_string(),
        (Mode::Hover, _) if state.opts.space => trf!("放開{k}關閉 · 按住時移到別的項目就換", "Release {k} to close · move to another item while holding to switch", "{k} を離すと閉じる · 押したまま移動で切り替え"),
        (Mode::Hover, _) => trf!("移開滑鼠就關閉 · 按住{k}放大，輕點留著", "Move the mouse away to close · hold {k} to enlarge, tap to keep open", "マウスを外すと閉じる · {k} 長押しで拡大、タップで固定"),
        (Mode::Hold, Some(h)) => trf!("放開{k}關閉 · 按住時 ↑↓ 換項目 · {h}", "Release {k} to close · ↑↓ to switch items while holding · {h}", "{k} を離すと閉じます · 押し続けたまま ↑↓ で項目を切り替え · {h}"),
        (Mode::Hold, None) => trf!("放開{k}關閉 · 按住時 ↑↓ 換項目", "Release {k} to close · ↑↓ to switch items while holding", "{k} を離すと閉じます · 押し続けたまま ↑↓ で項目を切り替え"),
        (Mode::Pinned, Some(h)) if target.restore => trf!("{close} 關閉 · ↑↓ 換項目 · {h}", "{close} to close · ↑↓ to switch items · {h}", "{close} で閉じる · ↑↓ で項目を切り替え · {h}"),
        (Mode::Pinned, None) if target.restore => trf!("{close} 關閉 · ↑↓ 換項目", "{close} to close · ↑↓ to switch items", "{close} で閉じる · ↑↓ で項目を切り替え"),
        (Mode::Pinned, Some(h)) => trf!("{close} 關閉 · ↑↓ 換項目 · {h} · Enter 開啟", "{close} to close · ↑↓ to switch items · {h} · Enter to open", "{close} で閉じる · ↑↓ で項目を切り替え · {h} · Enterで開く"),
        (Mode::Pinned, None) => trf!("{close} 關閉 · ↑↓ 換項目 · Enter 開啟", "{close} to close · ↑↓ to switch items · Enter to open", "{close} で閉じる · ↑↓ で項目を切り替え · Enterで開く"),
    };
    // 說明靠右（最多占一半多一點），操作提示在左邊剩下的空間，兩者不重疊
    let cap_w = if caption.is_empty() { 0 } else { (theme::text_width(dc, &caption, f.small) + s(2)).min(foot.width() * 55 / 100) };
    let hint_r = RECT { right: foot.right - cap_w - if cap_w > 0 { s(16) } else { 0 }, ..foot };
    theme::draw_text(dc, &hint, &hint_r, f.small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    if cap_w > 0 {
        let cap_r = RECT { left: foot.right - cap_w, ..foot };
        theme::draw_text(dc, &caption, &cap_r, f.small, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    mark("預覽：paint 完成");
}

fn scroll_by(state: &mut State, hwnd: HWND, body: &RECT, lines: i64) {
    let total = match &state.content {
        Content::Text { doc, .. } => doc.lines.len(),
        _ => return,
    };
    let (lh, _) = text_metrics(state);
    let page = (body.height() / lh.max(1)).max(1) as usize;
    let max_top = total.saturating_sub(page.saturating_sub(1));
    let next = (state.scroll as i64 + lines).clamp(0, max_top as i64) as usize;
    if next != state.scroll {
        state.scroll = next;
        invalidate(hwnd);
    }
}

/// 滑鼠滾輪（由主視窗轉來，或直接送到預覽視窗）。試算表按住 Shift 時左右捲動。
pub fn wheel(state: &mut State, delta: i32) {
    if !is_open(state) {
        return;
    }
    let popup = state.popup;
    let body = body_rect(state, &client_rect(popup));
    if unsafe { GetKeyState(VK_CONTROL) } < 0 {
        let pt = cursor_in(popup);
        zoom_wheel(state, popup, &body, delta, pt);
    } else {
        wheel_in(state, popup, &body, delta);
    }
}

/// `hwnd` 上內容區是 `body` 時的滾輪
pub(super) fn wheel_in(state: &mut State, hwnd: HWND, body: &RECT, delta: i32) {
    let lines = -(delta as i64) * 3 / 120;
    let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
    match state.content {
        Content::Sheet { .. } if shift => scroll_sheet(state, hwnd, body, 0, -notches(delta)),
        Content::Sheet { .. } => scroll_sheet(state, hwnd, body, lines, 0),
        // 文件依像素捲動（觸控板的細微捲動也有反應），一格約三行
        Content::Document { .. } => {
            let line = app::theme().fonts.ui_height * state.zoom as i32 / 100 + s(7);
            scroll_document(state, hwnd, body, -(delta as i64) * 3 * line as i64 / 120);
        }
        Content::Text { .. } if shift => scroll_text_sideways(state, hwnd, body, -delta / 2),
        _ => scroll_by(state, hwnd, body, lines),
    }
}

/// 水平滾輪（觸控板左右滑動、滾輪左右撥）：試算表、文字左右捲動
pub fn hwheel(state: &mut State, delta: i32) {
    if is_open(state) {
        let popup = state.popup;
        let body = body_rect(state, &client_rect(popup));
        hwheel_in(state, popup, &body, delta);
    }
}

pub(super) fn hwheel_in(state: &mut State, hwnd: HWND, body: &RECT, delta: i32) {
    match state.content {
        Content::Sheet { .. } => scroll_sheet(state, hwnd, body, 0, notches(delta)),
        Content::Text { .. } => scroll_text_sideways(state, hwnd, body, delta / 2),
        _ => {}
    }
}

// ---------------------------------------------------------------- 縮放

/// Ctrl+滾輪（按不按 Alt 都可以）：放大縮小。`pt` 是滑鼠在 `hwnd` 上的位置，圖片以它為中心
pub(super) fn zoom_wheel(state: &mut State, hwnd: HWND, body: &RECT, delta: i32, pt: POINT) {
    let (low, high) = match state.content {
        Content::Image { .. } => IMAGE_ZOOM,
        Content::Text { .. } | Content::Document { .. } | Content::Sheet { .. } => TEXT_ZOOM,
        _ => return,
    };
    let old = state.zoom;
    let mut new = (old as f64 * ZOOM_STEP.powf(delta as f64 / 120.0)).round() as u32;
    if new == old {
        new = if delta > 0 { old + 1 } else { old.saturating_sub(1) };
    }
    // 經過原本大小時停一下
    if (old < 100 && new > 100) || (old > 100 && new < 100) {
        new = 100;
    }
    set_zoom(state, hwnd, body, new.clamp(low, high), pt);
}

/// 點兩下：回到原本大小
pub(super) fn zoom_reset(state: &mut State, hwnd: HWND, body: &RECT) {
    let center = POINT { x: body.left + body.width() / 2, y: body.top + body.height() / 2 };
    set_zoom(state, hwnd, body, 100, center);
}

fn set_zoom(state: &mut State, hwnd: HWND, body: &RECT, zoom: u32, pt: POINT) {
    let old = state.zoom;
    if zoom == old {
        return;
    }
    state.zoom = zoom;
    match state.content {
        Content::Image { w, h, .. } => {
            // 游標下的那一點留在原地
            let ib = image_box(body);
            let k = zoom as f32 / old as f32;
            let moved = |p: i32, from: i32| (from as f32 - (from - p) as f32 * k).round() as i32;
            let (dx, dy) = (pt.x - (ib.left + ib.width() / 2), pt.y - (ib.top + ib.height() / 2));
            state.pan = if zoom == 100 { (0, 0) } else { (moved(state.pan.0, dx), moved(state.pan.1, dy)) };
            sharpen(state, &ib, w, h);
        }
        // 大致停在同一個地方
        Content::Document { .. } => state.scroll = state.scroll * zoom as usize / old as usize,
        Content::Text { .. } => state.hscroll = state.hscroll * zoom as usize / old as usize,
        _ => {}
    }
    invalidate(hwnd);
}

/// 放大到比影像的像素還大：在背景再載一次清楚的
fn sharpen(state: &mut State, ib: &RECT, w: i32, h: i32) {
    // 影像比當初要求的小：那就是原圖，沒有更清楚的
    // 動畫本來就是原始大小
    if state.anim.is_some() || state.sharpening || state.edge >= ZOOM_EDGE || w.max(h) < state.edge * 9 / 10 || fit_scale(ib, w, h, false) * state.zoom as f32 / 100.0 <= 1.05 {
        return;
    }
    let Some(target) = state.target.clone() else { return };
    state.sharpening = true;
    state.edge = ZOOM_EDGE;
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancel = Some(cancel.clone());
    let (generation, opts) = (state.generation, state.opts);
    std::thread::spawn(move || {
        let result = load(&target, ZOOM_EDGE, opts, &cancel);
        if !cancel.load(Ordering::Relaxed) {
            app::post(WorkerMsg::Preview { generation, path: target.path, result });
        }
    });
}

/// 放大的圖片可以拖曳：按下時回傳 true（呼叫端接著抓住滑鼠）
pub(super) fn drag_start(state: &mut State, body: &RECT, pt: POINT) -> bool {
    let inside = pt.x >= body.left && pt.x < body.right && pt.y >= body.top && pt.y < body.bottom;
    if state.zoom > 100 && inside && matches!(state.content, Content::Image { .. }) {
        state.drag = Some(pt);
        true
    } else {
        false
    }
}

pub(super) fn drag_move(state: &mut State, hwnd: HWND, pt: POINT) {
    let Some(last) = state.drag else { return };
    state.pan = (state.pan.0 + pt.x - last.x, state.pan.1 + pt.y - last.y);
    state.drag = Some(pt);
    invalidate(hwnd);
}

pub(super) fn drag_end(state: &mut State) {
    state.drag = None;
}

/// 滾輪的格數（不足一格也算一格）
fn notches(delta: i32) -> i64 {
    match delta as i64 / 120 {
        0 => delta.signum() as i64,
        n => n,
    }
}

fn hit(state: &State, hwnd: HWND, x: i32, y: i32) -> Hot {
    let (open_r, close_r) = header_buttons(&client_rect(hwnd));
    let pt = POINT { x, y };
    let inside = |r: &RECT| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom;
    if state.target.is_none() || state.mode == Mode::Hover {
        Hot::None
    } else if inside(&close_r) {
        Hot::Close
    } else if inside(&open_r) {
        Hot::Open
    } else {
        Hot::None
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(a) = app::app_opt() else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    if msg == WM_PAINT {
        mark("預覽視窗：WM_PAINT");
    }
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => 3, // MA_NOACTIVATE：點預覽視窗不搶走清單的焦點
        WM_TIMER if wparam == ANIM_TIMER => {
            animate(&mut a.preview, hwnd);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rect = client_rect(hwnd);
            {
                let buf = Buffered::new(hdc, rect);
                paint(&mut a.preview, hwnd, buf.hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEWHEEL => {
            wheel(&mut a.preview, ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32);
            0
        }
        WM_MOUSEHWHEEL => {
            hwheel(&mut a.preview, ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32);
            0
        }
        WM_MOUSEMOVE => {
            drag_move(&mut a.preview, hwnd, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) });
            let st = &mut a.preview;
            if !st.tracking {
                track_mouse_leave(hwnd);
                st.tracking = true;
            }
            let h = hit(st, hwnd, get_x_lparam(lparam), get_y_lparam(lparam));
            if h != st.hot {
                st.hot = h;
                invalidate(hwnd);
            }
            0
        }
        WM_MOUSELEAVE => {
            let st = &mut a.preview;
            st.tracking = false;
            if st.hot != Hot::None {
                st.hot = Hot::None;
                invalidate(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            match hit(&a.preview, hwnd, get_x_lparam(lparam), get_y_lparam(lparam)) {
                Hot::Close => a.hide_preview(),
                Hot::Open => {
                    if let Some(t) = a.preview.target.clone() {
                        a.hide_preview();
                        if t.restore {
                            a.restore_previewed(&t.path);
                        } else {
                            a.open_path(&t.path, t.is_dir);
                        }
                    }
                }
                Hot::None => {
                    let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                    let body = body_rect(&a.preview, &client_rect(hwnd));
                    if drag_start(&mut a.preview, &body, pt) {
                        SetCapture(hwnd);
                    }
                }
            }
            0
        }
        WM_RBUTTONUP => {
            let mut pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
            ClientToScreen(hwnd, &mut pt);
            PostMessageW(a.hwnd, app::WM_APP_SETTINGS_MENU, super::settings_dialog::P_PREVIEW, ((pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16)) as i32 as LPARAM);
            0
        }
        WM_LBUTTONDBLCLK => {
            let body = body_rect(&a.preview, &client_rect(hwnd));
            zoom_reset(&mut a.preview, hwnd, &body);
            0
        }
        WM_LBUTTONUP => {
            if a.preview.drag.is_some() {
                drag_end(&mut a.preview);
                ReleaseCapture();
            }
            0
        }
        WM_CAPTURECHANGED => {
            drag_end(&mut a.preview);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 把影像合成到底色上，建立可直接貼上的 DIB。
fn make_bitmap(img: &Image, bg: COLORREF) -> HBITMAP {
    let (br, bgc, bb) = ((bg & 0xFF), ((bg >> 8) & 0xFF), ((bg >> 16) & 0xFF));
    let any_alpha = img.pixels.iter().any(|p| p >> 24 != 0);
    let premultiplied = any_alpha
        && img.pixels.iter().all(|p| {
            let a = p >> 24;
            (p & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && ((p >> 16) & 0xFF) <= a
        });
    let out: Vec<u32> = img
        .pixels
        .iter()
        .map(|p| {
            if !any_alpha {
                return p | 0xFF00_0000;
            }
            let a = p >> 24;
            let (b, g, r) = (p & 0xFF, (p >> 8) & 0xFF, (p >> 16) & 0xFF);
            let mix = |c: u32, back: u32| {
                if premultiplied {
                    (c + back * (255 - a) / 255).min(255)
                } else {
                    (c * a + back * (255 - a)) / 255
                }
            };
            0xFF00_0000 | mix(b, bb) | (mix(g, bgc) << 8) | (mix(r, br) << 16)
        })
        .collect();
    unsafe {
        let bi = BITMAPINFO::top_down_32(img.width, img.height);
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hdc = GetDC(0);
        let hbm = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
        ReleaseDC(0, hdc);
        if hbm != 0 && !bits.is_null() {
            std::ptr::copy_nonoverlapping(out.as_ptr(), bits as *mut u32, out.len());
        }
        hbm
    }
}

/// 資訊卡用的 48 像素圖示：系統的，壓縮檔則和清單一樣（見 [`own_archive_icon`]）。
pub(super) fn file_icon(path: &str, is_dir: bool) -> HICON {
    unsafe {
        if !is_dir && own_archive_icon(&paths::extension_lower(path)) {
            return archive_icon(app::theme().s(48));
        }
        let w = wide(path);
        // 雲端尚未下載的檔案：只依副檔名取圖示。讀檔案本身的圖示（程式、捷徑）會觸發下載
        let attrs = GetFileAttributesW(w.as_ptr());
        let cloud = !is_dir && attrs != INVALID_FILE_ATTRIBUTES && attrs & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0;
        let (as_attrs, flags) = if cloud { (FILE_ATTRIBUTE_NORMAL, SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES) } else { (0, SHGFI_SYSICONINDEX) };
        let mut info: SHFILEINFOW = std::mem::zeroed();
        if SHGetFileInfoW(w.as_ptr(), as_attrs, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, flags) == 0 {
            return 0;
        }
        let mut list: *mut std::ffi::c_void = std::ptr::null_mut();
        if SHGetImageList(SHIL_EXTRALARGE, &IID_IIMAGELIST, &mut list) < 0 || list.is_null() {
            return 0;
        }
        (comctl().image_list_get_icon)(list as HIMAGELIST, info.iIcon, ILD_TRANSPARENT)
    }
}

// ---------------------------------------------------------------- Office 文件的繪製

/// 文件預覽的字型（依 DPI 建立）
#[derive(Clone, Copy)]
struct DocFonts {
    dpi: u32,
    body: HFONT,
    h1: HFONT,
    h2: HFONT,
    h3: HFONT,
    /// 投影片標籤
    label: HFONT,
    /// 表格的字型
    cell: HFONT,
    cell_bold: HFONT,
    zoom: u32,
}

fn create_doc_font(tenths_pt: i32, weight: i32, dpi: u32) -> HFONT {
    let face = wide(feather_core::i18n::ui_face());
    unsafe { CreateFontW(-MulDiv(tenths_pt, dpi as i32, 720), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, face.as_ptr()) }
}

fn doc_fonts(state: &mut State) -> DocFonts {
    let t = app::theme();
    let (dpi, zoom) = (t.dpi, state.zoom);
    if let Some(f) = state.doc_fonts {
        if f.dpi == dpi && f.zoom == zoom {
            return f;
        }
        unsafe {
            for h in [f.body, f.h1, f.h2, f.h3, f.label, f.cell, f.cell_bold] {
                DeleteObject(h);
            }
        }
    }
    let size = |tenths: i32| tenths * zoom as i32 / 100;
    let f = DocFonts {
        dpi,
        zoom,
        body: create_doc_font(size(100), FW_NORMAL, dpi),
        h1: create_doc_font(size(160), 700, dpi),
        h2: create_doc_font(size(130), FW_SEMIBOLD, dpi),
        h3: create_doc_font(size(110), FW_SEMIBOLD, dpi),
        label: create_doc_font(size(85), FW_SEMIBOLD, dpi),
        cell: scaled_font(t.fonts.ui, zoom),
        cell_bold: scaled_font(t.fonts.ui_bold, zoom),
    };
    state.doc_fonts = Some(f);
    f
}

/// 介面字型照 `zoom`% 放大的副本
fn scaled_font(base: HFONT, zoom: u32) -> HFONT {
    unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        GetObjectW(base, std::mem::size_of::<LOGFONTW>() as i32, &mut lf as *mut LOGFONTW as *mut std::ffi::c_void);
        lf.height = lf.height * zoom as i32 / 100;
        CreateFontIndirectW(&lf)
    }
}

/// 文件段落：自動換行（沒有空格的長字串也會斷開），展開定位點
const PARA_FMT: u32 = DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EXPANDTABS | DT_EDITCONTROL | DT_NOPREFIX;
const CELL_PAD_X: i32 = 8;
const CELL_PAD_Y: i32 = 5;
/// 表格下方「還有更多內容」說明的高度
const TABLE_NOTE: i32 = 22;
/// 試算表格線上方的空間
const SHEET_TOP: i32 = 6;

/// 文件的排版結果：依內容寬度、高度與 DPI，從頭往下排到需要的位置為止（長文件不必一次排完）
#[derive(Default)]
struct DocLayout {
    key: (i32, i32, u32),
    /// 封面的顯示大小（沒有封面時是 0）
    cover: (i32, i32),
    items: Vec<Laid>,
    /// 下一個區塊的位置；全部排完時就是總高度
    next: i32,
}

struct Laid {
    y: i32,
    h: i32,
    /// 表格的欄寬與列高
    grid: Option<(Vec<i32>, Vec<i32>)>,
}

fn block_font(b: &Block, f: &DocFonts) -> HFONT {
    match b {
        Block::Heading { level: 1, .. } => f.h1,
        Block::Heading { level: 2, .. } => f.h2,
        Block::Heading { .. } => f.h3,
        _ => f.body,
    }
}

/// 區塊前後的間距（未縮放）
fn block_spacing(b: &Block) -> (i32, i32) {
    match b {
        Block::Heading { level: 1, .. } => (18, 8),
        Block::Heading { .. } => (14, 6),
        Block::Paragraph(_) => (0, 9),
        Block::Item { .. } => (0, 4),
        Block::Slide { .. } => (24, 10),
        Block::Table(_) => (4, 14),
    }
}

fn item_indent(level: u8) -> i32 {
    s(22) * (level as i32 + 1)
}

/// 文件內容的範圍（內文區再往內縮一點）
fn doc_inner(body: &RECT) -> RECT {
    RECT { left: body.left + s(8), top: body.top + s(10), right: body.right - s(8), bottom: body.bottom }
}

/// 表格的欄寬（依內容，放不下時寬的欄平分空間）與列高（依換行後的文字高度）
fn table_grid(dc: HDC, t: &Table, width: i32, fonts: &DocFonts) -> (Vec<i32>, Vec<i32>) {
    let line_h = app::theme().fonts.ui_height * fonts.zoom as i32 / 100;
    let (px, py) = (s(CELL_PAD_X), s(CELL_PAD_Y));
    let font = |r: usize| if r == 0 { fonts.cell_bold } else { fonts.cell };
    let mut natural = vec![s(28); t.cols];
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate().take(t.cols) {
            let w = cell.lines().map(|l| theme::text_width(dc, l, font(r))).max().unwrap_or(0);
            natural[c] = natural[c].max(w.min(s(360) * fonts.zoom as i32 / 100) + 2 * px);
        }
    }
    let widths = office::fit_columns(&natural, width, s(56));
    let rows = t
        .rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let text_h = row.iter().zip(&widths).map(|(cell, w)| theme::text_height(dc, cell, font(r), w - 2 * px, PARA_FMT)).max().unwrap_or(0);
            text_h.max(line_h) + 2 * py
        })
        .collect();
    (widths, rows)
}

/// 排版到 `until`（相對於內容頂端的像素）為止。
#[allow(clippy::too_many_arguments)]
fn extend_layout(dc: HDC, fonts: &DocFonts, doc: &Document, cover: Option<&Cover>, layout: &mut DocLayout, width: i32, height: i32, until: i32) {
    let key = (width, height, fonts.dpi * 1000 + fonts.zoom);
    if layout.key != key {
        *layout = DocLayout { key, ..Default::default() };
        if let Some(c) = cover {
            // 封面最多占可見高度的一半多一點，不放大
            let max_h = (height * 55 / 100).max(s(120));
            let scale = (width as f32 / c.w as f32).min(max_h as f32 / c.h as f32).min(1.0);
            let (w, h) = (((c.w as f32 * scale).round() as i32).max(1), ((c.h as f32 * scale).round() as i32).max(1));
            layout.cover = (w, h);
            layout.next = h + s(6);
        }
    }
    while layout.items.len() < doc.blocks.len() && layout.next <= until {
        let i = layout.items.len();
        let b = &doc.blocks[i];
        let (before, after) = block_spacing(b);
        let y = layout.next + if i == 0 && layout.cover.1 == 0 { 0 } else { s(before) };
        let (h, grid) = match b {
            Block::Heading { text, .. } | Block::Paragraph(text) => (theme::text_height(dc, text, block_font(b, fonts), width, PARA_FMT), None),
            Block::Item { level, text } => (theme::text_height(dc, text, fonts.body, width - item_indent(*level), PARA_FMT), None),
            Block::Slide { .. } => (s(24), None),
            Block::Table(t) => {
                let (cols, rows) = table_grid(dc, t, width, fonts);
                let mut h = rows.iter().sum::<i32>() + 1;
                if t.more_rows || t.more_cols {
                    h += s(TABLE_NOTE);
                }
                (h, Some((cols, rows)))
            }
        };
        layout.items.push(Laid { y, h, grid });
        layout.next = y + h + s(after);
    }
}

/// 把點陣圖貼到 (x, y)，大小不同時以 HALFTONE 縮放。
#[allow(clippy::too_many_arguments)]
fn blit(dc: HDC, bitmap: HBITMAP, sw: i32, sh: i32, x: i32, y: i32, dw: i32, dh: i32) {
    unsafe {
        let mem = CreateCompatibleDC(dc);
        let old = SelectObject(mem, bitmap);
        if dw == sw && dh == sh {
            BitBlt(dc, x, y, dw, dh, mem, 0, 0, SRCCOPY);
        } else {
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
            StretchBlt(dc, x, y, dw, dh, mem, 0, 0, sw, sh, SRCCOPY);
        }
        SelectObject(mem, old);
        DeleteDC(mem);
    }
}

fn draw_table(dc: HDC, t: &Table, cols: &[i32], rows: &[i32], x: i32, y: i32, fonts: &DocFonts) {
    let th = app::theme();
    let (p, f) = (&th.pal, &th.fonts);
    let (px, py) = (s(CELL_PAD_X), s(CELL_PAD_Y));
    let width: i32 = cols.iter().sum();
    let height: i32 = rows.iter().sum();
    let line = theme::blend(p.ink, p.surface, 0.16);
    // 第一列當作標題列
    if let Some(h0) = rows.first() {
        theme::fill(dc, &RECT { left: x, top: y, right: x + width, bottom: y + h0 }, theme::blend(p.ink, p.surface, 0.05));
    }
    let mut cy = y;
    for (r, (row, rh)) in t.rows.iter().zip(rows).enumerate() {
        let font = if r == 0 { fonts.cell_bold } else { fonts.cell };
        let mut cx = x;
        for (cell, cw) in row.iter().zip(cols) {
            if !cell.is_empty() {
                let cr = RECT { left: cx + px, top: cy + py, right: cx + cw - px, bottom: cy + rh - py + s(2) };
                theme::draw_text(dc, cell, &cr, font, p.ink, PARA_FMT);
            }
            cx += cw;
        }
        cy += rh;
        theme::fill(dc, &RECT { left: x, top: cy, right: x + width, bottom: cy + 1 }, line);
    }
    theme::fill(dc, &RECT { left: x, top: y, right: x + width, bottom: y + 1 }, line);
    let mut cx = x;
    theme::fill(dc, &RECT { left: cx, top: y, right: cx + 1, bottom: y + height + 1 }, line);
    for cw in cols {
        cx += cw;
        theme::fill(dc, &RECT { left: cx - 1, top: y, right: cx, bottom: y + height + 1 }, line);
    }
    if t.more_rows || t.more_cols {
        let note = RECT { left: x, top: y + height + s(4), right: x + width.max(s(320)), bottom: y + height + s(TABLE_NOTE) };
        theme::draw_text(dc, tr!("（表格還有更多內容沒有顯示）", "(The table has more content that isn't shown)", "（表には表示されていない内容がさらにあります）"), &note, f.small, p.muted, DT_LEFT | DT_TOP | DT_SINGLELINE);
    }
}

fn draw_block(dc: HDC, b: &Block, l: &Laid, x: i32, y: i32, width: i32, fonts: &DocFonts) {
    let p = &app::theme().pal;
    let r = RECT { left: x, top: y, right: x + width, bottom: y + l.h };
    match b {
        Block::Heading { text, .. } => theme::draw_text(dc, text, &r, block_font(b, fonts), p.ink, PARA_FMT),
        Block::Paragraph(text) => theme::draw_text(dc, text, &r, fonts.body, p.ink, PARA_FMT),
        Block::Item { level, text } => {
            let indent = item_indent(*level);
            let bullet = match level % 3 {
                0 => "•",
                1 => "–",
                _ => "·",
            };
            let br = RECT { left: x + indent - s(16), right: x + indent, ..r };
            theme::draw_text(dc, bullet, &br, fonts.body, p.muted, DT_LEFT | DT_TOP | DT_SINGLELINE);
            theme::draw_text(dc, text, &RECT { left: x + indent, ..r }, fonts.body, p.ink, PARA_FMT);
        }
        Block::Slide { number } => {
            let label = trf!("投影片 {number}", "Slide {number}", "スライド {number}");
            let pill = RECT { left: x, top: y, right: x + theme::text_width(dc, &label, fonts.label) + s(22), bottom: y + l.h };
            theme::round_rect(dc, &pill, pill.height(), Some(theme::blend(p.accent, p.surface, 0.14)), None);
            theme::draw_text(dc, &label, &pill, fonts.label, p.accent, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let mid = y + l.h / 2;
            theme::fill(dc, &RECT { left: pill.right + s(10), top: mid, right: x + width, bottom: mid + 1 }, theme::blend(p.ink, p.surface, 0.12));
        }
        Block::Table(t) => {
            if let Some((cols, rows)) = &l.grid {
                draw_table(dc, t, cols, rows, x, y, fonts);
            }
        }
    }
}

fn paint_document(state: &mut State, dc: HDC, body: &RECT) {
    let fonts = doc_fonts(state);
    let th = app::theme();
    let p = &th.pal;
    let inner = doc_inner(body);
    let scroll = state.scroll as i32;
    let Content::Document { doc, cover, layout, .. } = &mut state.content else { return };
    extend_layout(dc, &fonts, doc, cover.as_ref(), layout, inner.width(), inner.height(), scroll + inner.height());
    if doc.blocks.is_empty() && cover.is_none() {
        theme::draw_text(dc, tr!("（文件裡沒有文字內容）", "(The document has no text)", "（ドキュメントにテキストがありません）"), body, th.fonts.ui, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        return;
    }
    unsafe {
        SaveDC(dc);
        IntersectClipRect(dc, body.left, body.top, body.right, body.bottom);
    }
    if let Some(c) = cover {
        let (w, h) = layout.cover;
        let x = inner.left + (inner.width() - w) / 2;
        let y = inner.top - scroll;
        if y + h > body.top {
            blit(dc, c.bitmap, c.w, c.h, x, y, w, h);
            theme::round_rect(dc, &RECT::new(x - 1, y - 1, w + 2, h + 2), 0, None, Some(theme::blend(p.ink, p.surface, 0.14)));
        }
    }
    let first = layout.items.partition_point(|l| l.y + l.h < scroll);
    for (b, l) in doc.blocks.iter().zip(&layout.items).skip(first) {
        let y = inner.top + l.y - scroll;
        if y > body.bottom {
            break;
        }
        draw_block(dc, b, l, inner.left, y, inner.width(), &fonts);
    }
    unsafe {
        RestoreDC(dc, -1);
    }
}

/// 文件捲動 `delta` 像素（需要時往下排版）。
fn scroll_document(state: &mut State, hwnd: HWND, body: &RECT, delta: i64) {
    let fonts = doc_fonts(state);
    let inner = doc_inner(body);
    let want = (state.scroll as i64 + delta).clamp(0, i32::MAX as i64 / 2) as i32;
    let Content::Document { doc, cover, layout, .. } = &mut state.content else { return };
    unsafe {
        let dc = GetDC(0);
        extend_layout(dc, &fonts, doc, cover.as_ref(), layout, inner.width(), inner.height(), want + inner.height() * 2);
        ReleaseDC(0, dc);
    }
    let max = (layout.next - inner.height() + s(12)).max(0);
    let next = want.min(max) as usize;
    if next != state.scroll {
        state.scroll = next;
        invalidate(hwnd);
    }
}

fn sheet_row_height(zoom: u32) -> i32 {
    app::theme().fonts.ui_height * zoom as i32 / 100 + s(10)
}

/// 試算表用的字型（內容、欄名列號）：100% 時就是介面字型
fn sheet_fonts(state: &mut State) -> (HFONT, HFONT) {
    let t = app::theme();
    let (zoom, dpi) = (state.zoom, t.dpi);
    if zoom == 100 {
        return (t.fonts.ui, t.fonts.small);
    }
    if let Some((z, d, ui, small)) = state.sheet_fonts {
        if z == zoom && d == dpi {
            return (ui, small);
        }
        unsafe {
            DeleteObject(ui);
            DeleteObject(small);
        }
    }
    let fonts = (scaled_font(t.fonts.ui, zoom), scaled_font(t.fonts.small, zoom));
    state.sheet_fonts = Some((zoom, dpi, fonts.0, fonts.1));
    fonts
}

/// 試算表的欄寬（依前 200 列的內容）與列號欄的寬度
fn sheet_columns(dc: HDC, book: &Workbook, (ui, small): (HFONT, HFONT), zoom: u32) -> (Vec<i32>, i32) {
    let t = &book.table;
    let pad = s(CELL_PAD_X);
    let scaled = |v: i32| v * zoom as i32 / 100;
    let mut cols: Vec<i32> = (0..t.cols).map(|c| (theme::text_width(dc, &office::column_name(c), small) + 2 * pad).max(scaled(s(44)))).collect();
    for row in t.rows.iter().take(200) {
        for (c, cell) in row.iter().enumerate().take(t.cols) {
            if !cell.is_empty() {
                let w = cell.lines().map(|l| theme::text_width(dc, l, ui)).max().unwrap_or(0);
                cols[c] = cols[c].max(w.min(scaled(s(260))) + 2 * pad);
            }
        }
    }
    let gutter = theme::text_width(dc, &t.rows.len().max(1).to_string(), small) + 2 * pad;
    (cols, gutter.max(scaled(s(36))))
}

fn sheet_content(book: Workbook, caption: String) -> Content {
    let dpi = app::theme().dpi;
    let fonts = (app::theme().fonts.ui, app::theme().fonts.small);
    let (cols, gutter) = unsafe {
        let dc = GetDC(0);
        let r = sheet_columns(dc, &book, fonts, 100);
        ReleaseDC(0, dc);
        r
    };
    Content::Sheet { book, caption, cols, gutter, dpi, zoom: 100 }
}

fn sheet_grid(body: &RECT) -> RECT {
    RECT { top: body.top + s(SHEET_TOP), bottom: body.bottom - s(2), ..*body }
}

fn paint_sheet(state: &mut State, dc: HDC, body: &RECT) {
    let fonts = sheet_fonts(state);
    let (ui, small) = fonts;
    let current = state.zoom;
    let th = app::theme();
    let (p, f) = (&th.pal, &th.fonts);
    let (top, left) = (state.scroll, state.hscroll);
    let Content::Sheet { book, cols, gutter, dpi, zoom, .. } = &mut state.content else { return };
    if *dpi != th.dpi || *zoom != current {
        (*cols, *gutter) = sheet_columns(dc, book, fonts, current);
        *dpi = th.dpi;
        *zoom = current;
    }
    let t = &book.table;
    if t.rows.is_empty() {
        theme::draw_text(dc, tr!("（這個工作表是空的）", "(This sheet is empty)", "（このシートは空です）"), body, f.ui, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        return;
    }
    let grid = sheet_grid(body);
    let rh = sheet_row_height(current);
    let pad = s(CELL_PAD_X);
    let line = theme::blend(p.ink, p.surface, 0.12);
    let head_bg = theme::blend(p.ink, p.surface, 0.045);
    unsafe {
        SaveDC(dc);
        IntersectClipRect(dc, grid.left, grid.top, grid.right, grid.bottom);
    }
    // 看得到的欄
    let mut visible: Vec<(usize, i32, i32)> = Vec::new();
    let mut x = grid.left + *gutter;
    for (c, w) in cols.iter().enumerate().skip(left) {
        if x >= grid.right {
            break;
        }
        visible.push((c, x, *w));
        x += w;
    }
    let right = x.min(grid.right);
    let rows_bottom = (grid.top + rh * (t.rows.len().saturating_sub(top) as i32 + 1)).min(grid.bottom);
    // 欄名列與列號欄的底色
    theme::fill(dc, &RECT { left: grid.left, top: grid.top, right, bottom: grid.top + rh }, head_bg);
    theme::fill(dc, &RECT { left: grid.left, top: grid.top, right: grid.left + *gutter, bottom: rows_bottom }, head_bg);
    for &(c, x, w) in &visible {
        let r = RECT { left: x, top: grid.top, right: x + w, bottom: grid.top + rh };
        theme::draw_text(dc, &office::column_name(c), &r, small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    let mut y = grid.top + rh;
    for (ri, row) in t.rows.iter().enumerate().skip(top) {
        if y >= grid.bottom {
            break;
        }
        let num = RECT { left: grid.left, top: y, right: grid.left + *gutter - pad, bottom: y + rh };
        theme::draw_text(dc, &(ri + 1).to_string(), &num, small, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        for &(c, x, w) in &visible {
            let Some(cell) = row.get(c).filter(|c| !c.is_empty()) else { continue };
            let text = if cell.contains('\n') { cell.replace('\n', " ") } else { cell.clone() };
            let align = match office::cell_align(cell) {
                office::Align::Left => DT_LEFT,
                office::Align::Center => DT_CENTER,
                office::Align::Right => DT_RIGHT,
            };
            let r = RECT { left: x + pad, top: y, right: x + w - pad, bottom: y + rh };
            theme::draw_text(dc, &text, &r, ui, p.ink, align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        y += rh;
        theme::fill(dc, &RECT { left: grid.left, top: y - 1, right, bottom: y }, line);
    }
    // 格線
    theme::fill(dc, &RECT { left: grid.left, top: grid.top + rh - 1, right, bottom: grid.top + rh }, line);
    theme::fill(dc, &RECT { left: grid.left + *gutter - 1, top: grid.top, right: grid.left + *gutter, bottom: rows_bottom }, line);
    for &(_, x, w) in &visible {
        theme::fill(dc, &RECT { left: x + w - 1, top: grid.top, right: x + w, bottom: rows_bottom }, line);
    }
    unsafe {
        RestoreDC(dc, -1);
    }
}

/// 試算表捲動 `rows` 列、`cols` 欄（最後一列、最右邊的欄完整顯示時就停）。
fn scroll_sheet(state: &mut State, hwnd: HWND, body: &RECT, rows: i64, cols: i64) {
    let Content::Sheet { book, cols: widths, gutter, .. } = &state.content else { return };
    let grid = sheet_grid(body);
    let rh = sheet_row_height(state.zoom).max(1);
    let visible = ((grid.height() - rh) / rh).max(1) as usize;
    let max_top = book.table.rows.len().saturating_sub(visible);
    let avail = grid.width() - gutter;
    let mut max_left = widths.len().saturating_sub(1);
    let mut sum = 0;
    for i in (0..widths.len()).rev() {
        sum += widths[i];
        if sum > avail {
            break;
        }
        max_left = i;
    }
    let top = (state.scroll as i64 + rows).clamp(0, max_top as i64) as usize;
    let left = (state.hscroll as i64 + cols).clamp(0, max_left as i64) as usize;
    if (top, left) != (state.scroll, state.hscroll) {
        state.scroll = top;
        state.hscroll = left;
        invalidate(hwnd);
    }
}

// ---------------------------------------------------------------- 背景載入

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn msg(text: &str) -> Result<Loaded, FsError> {
    Ok(Loaded::Message(text.to_string()))
}

/// 最近產生過的預覽：同一個檔案（路徑、大小、修改時間都相同）以同樣的設定再預覽時直接重用。
/// 懸停時滑鼠在幾個影片或圖片之間來回，就不必每次重新啟動縮圖工作程序。
#[derive(PartialEq, Eq)]
struct CacheKey {
    path: String,
    size: u64,
    modified: u64,
    edge: i32,
    images: bool,
    pdf: bool,
}

/// 總共最多約 32 MiB、24 個項目（一張置中大小的影片縮圖約 2～3 MiB）。
static CACHE: Mutex<ByteLru<CacheKey, Loaded>> = Mutex::new(ByteLru::new(32 * 1024 * 1024, 24));

/// 快取項目大約占用的記憶體；訊息不快取（本來就很快，錯誤也要能重試）。
fn cache_cost(loaded: &Loaded) -> Option<usize> {
    match loaded {
        Loaded::Image(img) => Some(img.pixels.len() * 4 + img.caption.len() + 64),
        Loaded::Text { doc, caption } => Some(
            doc.lines.iter().map(|l| l.text.len() + l.spans.len() * std::mem::size_of::<quicklook::Span>() + 48).sum::<usize>() + caption.len() + 64,
        ),
        Loaded::Office { office, cover, caption } => Some(office.approx_bytes() + cover.as_ref().map_or(0, |c| c.pixels.len() * 4) + caption.len() + 64),
        // 重新讀檔就好；快取裡放整個檔案太佔記憶體
        Loaded::Animation { .. } | Loaded::Message(_) => None,
    }
}

/// 系統縮圖快取裡現成的影像（不呼叫任何縮圖處理程式）。第二個值：夠大、不用再做
fn cached_thumbnail(target: &Target, edge: i32, opts: Opts) -> Option<(Image, bool)> {
    let video = match quicklook::classify(&target.name) {
        Kind::Image if opts.images => false,
        Kind::Video if opts.images => true,
        _ => return None,
    };
    if target.is_dir || paths::is_device_path(&target.path) {
        return None;
    }
    let (w, h, pixels) = unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let found = extract_with(&target.path, edge, SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY);
        if com >= 0 {
            CoUninitialize();
        }
        found.ok()?
    };
    let caption = if video { tr!("影片縮圖", "Video thumbnail", "ビデオのサムネイル") } else { tr!("圖片", "Image", "画像") };
    let sharp = w.max(h) >= edge * 3 / 4;
    Some((Image { provisional: !sharp, width: w, height: h, pixels, caption: caption.to_string() }, sharp))
}

fn load(target: &Target, edge: i32, opts: Opts, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    let path = target.path.as_str();
    // 手機裡的內容不在背景讀（不是檔案系統的路徑，而且手機可能很慢）
    if paths::is_device_path(path) {
        return msg(if target.is_dir { tr!("手機裡的資料夾。按 Enter 開啟。", "A folder on the device. Press Enter to open it.", "デバイス上のフォルダーです。Enterキーを押して開きます。") } else { tr!("手機裡的檔案不在這裡預覽。按 Enter 開啟（會先複製到電腦）。", "Files on a device aren't previewed here. Press Enter to open it (it's copied to this PC first).", "デバイス上のファイルはここではプレビューされません。Enterキーを押して開いてください（先にこのPCにコピーされます）。") });
    }
    mark("背景：讀取屬性");
    let Some((attrs, size, modified)) = fs::attributes_size_modified(path) else {
        return Err(FsError::msg(trf!("無法讀取：{}", "Couldn't read: {}", "読み取れませんでした：{}", last_error_text())));
    };
    if attrs & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0 {
        return msg(tr!("這個檔案在雲端，還沒下載到這台電腦；為了不觸發下載，先不讀取內容。按 Enter 開啟。", "This file is in the cloud and hasn't been downloaded to this PC; its contents aren't read so the download isn't triggered. Press Enter to open it.", "このファイルはクラウドにあり、このPCにダウンロードされていません。ダウンロードを開始しないよう、内容は読み取られません。開くにはEnterキーを押してください。"));
    }
    if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
        let count = std::fs::read_dir(paths::to_long_path(path)).map(|d| d.take(100_000).count()).unwrap_or(0);
        if target.restore && count > 0 {
            return Ok(Loaded::Message(trn!(count; "這個資料夾有 {count} 個項目。還原後就能開啟。", "This folder has {count} item. Restore it to open it.", "This folder has {count} items. Restore it to open it.", "このフォルダーには {count} 個の項目があります。開くには復元してください。")));
        }
        return Ok(Loaded::Message(if count == 0 { tr!("空的資料夾", "Empty folder", "空のフォルダー").to_string() } else { trn!(count; "這個資料夾有 {count} 個項目。按 Enter 開啟。", "This folder has {count} item. Press Enter to open it.", "This folder has {count} items. Press Enter to open it.", "このフォルダーには {count} 個の項目があります。開くにはEnterキーを押してください。") }));
    }
    let key = CacheKey { path: path.to_string(), size, modified, edge, images: opts.images, pdf: opts.pdf };
    if let Some(hit) = CACHE.lock().ok().and_then(|mut c| c.get(&key)) {
        mark("背景：使用快取");
        return Ok(hit);
    }
    let result = load_content(target, size, edge, opts, cancel);
    if let Ok(loaded) = &result {
        if let Some(cost) = cache_cost(loaded) {
            if let Ok(mut c) = CACHE.lock() {
                c.put(key, loaded.clone(), cost);
            }
        }
    }
    result
}

/// 效能量測（`--perf`）：用與懸停預覽相同的程式路徑載入一個檔案，回傳耗時（毫秒）與結果說明。
/// `use_cache` 為 false 時先清空 Stillfeather 自己的預覽快取（量測真正的解碼或縮圖工作程序）。
pub fn perf_load(path: &str, edge: i32, use_cache: bool) -> (f64, String) {
    if !use_cache {
        if let Ok(mut c) = CACHE.lock() {
            c.clear();
        }
    }
    let target = Target { path: path.to_string(), name: paths::file_name(path).to_string(), is_dir: false, meta: String::new(), restore: false };
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let result = load(&target, edge, Opts { images: true, pdf: true, space: false, key: None, cache_first: false }, &cancel);
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let what = match result {
        Ok(Loaded::Image(img)) => trf!("影像 {}×{}（{}）", "Image {}×{} ({})", "画像 {}×{} ({})", img.width, img.height, img.caption),
        Ok(Loaded::Text { doc, caption }) => trf!("文字 {} 行（{}）", "Text, {} lines ({})", "テキスト、{} 行（{}）", doc.lines.len(), caption),
        Ok(Loaded::Office { cover, caption, .. }) => trf!("Office（{caption}{}）", "Office ({caption}{})", "Office（{caption}{}）", if cover.is_some() { tr!(" · 含封面縮圖", " · with cover thumbnail", " · 表紙のサムネイル付き") } else { "" }),
        Ok(Loaded::Animation { caption, .. }) => trf!("影像（{}）", "Image ({})", "画像（{}）", caption),
        Ok(Loaded::Message(m)) => trf!("訊息：{m}", "Message: {m}", "メッセージ：{m}"),
        Err(FsError::Message(m)) => trf!("錯誤：{m}", "Error: {m}", "エラー: {m}"),
        Err(FsError::Cancelled) => tr!("已取消", "Cancelled", "キャンセル済み").into(),
    };
    (ms, what)
}

fn load_content(target: &Target, size: u64, edge: i32, opts: Opts, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    let path = target.path.as_str();
    match quicklook::classify(&target.name) {
        Kind::Image | Kind::Video if !opts.images => msg(tr!("設定中已關閉圖片與影片的快速預覽。", "Quick preview of images and videos is turned off in Settings.", "画像と動画のクイックプレビューは設定でオフになっています。")),
        Kind::Pdf if !opts.pdf => msg(tr!("設定中已關閉 PDF 的快速預覽。", "Quick preview of PDFs is turned off in Settings.", "PDFのクイックプレビューは設定でオフになっています。")),
        Kind::Image if size > MAX_IMAGE_BYTES => msg(tr!("圖片超過 1 GiB，不產生預覽。", "The image is larger than 1 GiB, so no preview is made.", "画像が1 GiBを超えているため、プレビューは作成されません。")),
        Kind::Image => animation(&target.name, path, size).map_or_else(|| thumbnail(path, edge, false, cancel), Ok),
        Kind::Video => thumbnail(path, edge, true, cancel),
        Kind::Pdf => pdf(path, edge, cancel),
        Kind::Text(lang) => match paths::extension_lower(&target.name).as_str() {
            ext @ ("csv" | "tsv") => delimited(path, size, ext == "tsv"),
            _ => text(path, size, lang),
        },
        Kind::Office(format) => office_doc(path, format, edge, opts, cancel),
        Kind::LegacyOffice => msg(tr!("舊版 Office 格式（.doc、.xls、.ppt）沒有內容預覽；用 Office 另存成 .docx、.xlsx 或 .pptx 就能預覽。按 Enter 開啟。", "Old Office formats (.doc, .xls, .ppt) have no content preview; save them as .docx, .xlsx or .pptx in Office to preview them. Press Enter to open.", "古いOffice形式（.doc、.xls、.ppt）には内容のプレビューがありません。Officeで.docx、.xlsx、.pptxとして保存するとプレビューできます。開くにはEnterキーを押してください。")),
        Kind::Other => {
            // 沒有副檔名的小檔案（LICENSE、README）試著當純文字
            if paths::extension_lower(&target.name).is_empty() && size <= MAX_TEXT_BYTES {
                if let Ok(Loaded::Text { doc, caption }) = text(path, size, Lang::Plain) {
                    return Ok(Loaded::Text { doc, caption });
                }
            }
            msg(tr!("這種檔案沒有內容預覽。按 Enter 用預設程式開啟。", "There's no content preview for this type of file. Press Enter to open it in its default app.", "この種類のファイルにはコンテンツプレビューがありません。Enterキーを押すと既定のアプリで開きます。"))
        }
    }
}

/// GIF 動畫：讀得進來、有兩格以上才是；其他的（單張、太大、壞掉）照一般圖片處理
fn animation(name: &str, path: &str, size: u64) -> Option<Loaded> {
    if paths::extension_lower(name) != "gif" || size > MAX_ANIM_BYTES {
        return None;
    }
    mark("背景：讀取動畫");
    let mut bytes = Vec::new();
    let file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_ALL).open(paths::to_long_path(path)).ok()?;
    file.take(MAX_ANIM_BYTES).read_to_end(&mut bytes).ok()?;
    let mut player = Box::new(gif::Player::open(bytes)?);
    let delay = player.advance()?;
    let (w, h) = player.size();
    Some(Loaded::Animation { player, delay, caption: trf!("GIF 動畫 · {w} × {h}", "Animated GIF · {w} × {h}", "GIF アニメーション · {w} × {h}") })
}

/// 這台電腦能不能產生簡報的縮圖（裝了 Office 或 LibreOffice 的縮圖處理程式時可以）：
/// 0 = 還不知道、1 = 可以、2 = 不行（之後不再啟動縮圖工作程序，只顯示文字）。
static SHELL_OFFICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn office_doc(path: &str, format: Format, edge: i32, opts: Opts, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    mark("背景：讀取 Office 文件");
    // 只讀用到的部分（中央目錄和幾個 XML），文件裡的圖片、影片不讀，多大都可以
    let file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_ALL).open(paths::to_long_path(path)).map_err(|e| FsError::msg(trf!("無法讀取：{e}", "Couldn't read: {e}", "読み取れませんでした：{e}")))?;
    let zip = match office::opened(Zip::open_file(file)) {
        Ok(zip) => zip,
        Err(e) => return msg(&e),
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(FsError::Cancelled);
    }
    // 簡報：文件裡存了縮圖時，同時請 Windows 產生第 1 張投影片的影像當封面（和讀文字同時進行）
    let want_cover = format.is_presentation() && opts.images && SHELL_OFFICE.load(Ordering::Relaxed) != 2 && office::has_thumbnail(&zip);
    std::thread::scope(|scope| {
        let cover = want_cover.then(|| scope.spawn(move || thumbnail(path, edge.min(COVER_EDGE), false, cancel)));
        mark("背景：解析 Office 文件");
        let extracted = office::read(format, &zip);
        mark("背景：解析 Office 文件完成");
        let cover = match cover.map(|h| h.join()) {
            Some(Ok(Ok(Loaded::Image(img)))) => {
                SHELL_OFFICE.store(1, Ordering::Relaxed);
                Some(img)
            }
            Some(Ok(Err(FsError::Cancelled))) | None => None,
            Some(_) => {
                // 第一次就失敗：這台電腦沒有簡報的縮圖處理程式
                let _ = SHELL_OFFICE.compare_exchange(0, 2, Ordering::Relaxed, Ordering::Relaxed);
                None
            }
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(FsError::Cancelled);
        }
        match (extracted, cover) {
            (Ok(office), cover) => {
                let caption = office::caption(format, &office);
                Ok(Loaded::Office { office, cover, caption })
            }
            // 文字讀不出來但有縮圖：至少顯示第 1 張投影片
            (Err(_), Some(mut img)) => {
                img.caption = trf!("{} · 第 1 張投影片", "{} · slide 1", "{} · スライド 1", format.label());
                Ok(Loaded::Image(img))
            }
            (Err(e), None) => msg(&e),
        }
    })
}

/// CSV、TSV 排成表格；只有一欄（或二進位）時照純文字處理
fn delimited(path: &str, size: u64, tab: bool) -> Result<Loaded, FsError> {
    let Some((content, _)) = read_text(path)? else { return text(path, size, Lang::Plain) };
    let book = office::delimited(&content, tab, size > MAX_TEXT_BYTES);
    if book.table.cols < 2 {
        return text(path, size, Lang::Plain);
    }
    let kind = if tab { "TSV" } else { "CSV" };
    let mut caption = if book.rows_at_least {
        trf!("{kind} · 超過 {} 列 × {} 欄", "{kind} · more than {} rows × {} columns", "{kind} · {} 行 × {} 列超", book.used_rows, book.used_cols)
    } else {
        trf!("{kind} · {} 列 × {} 欄", "{kind} · {} rows × {} columns", "{kind} · {} 行 × {} 列", book.used_rows, book.used_cols)
    };
    if book.table.more_rows || book.table.more_cols {
        caption.push_str(&trf!(" · 只顯示前 {} 列、{} 欄", " · only the first {} rows and {} columns are shown", " · 最初の {} 行、{} 列のみ表示", book.table.rows.len(), book.table.cols));
    }
    Ok(Loaded::Office { office: Office::Workbook(book), cover: None, caption })
}

/// 文字檔的開頭（最多 1 MiB）解碼成文字，和編碼的說明；二進位檔案是 None
fn read_text(path: &str) -> Result<Option<(String, &'static str)>, FsError> {
    let mut bytes = Vec::new();
    std::fs::File::open(paths::to_long_path(path))
        .and_then(|f| f.take(MAX_TEXT_BYTES).read_to_end(&mut bytes))
        .map_err(|e| FsError::msg(trf!("無法讀取：{e}", "Couldn't read: {e}", "読み取れませんでした：{e}")))?;
    Ok(match quicklook::decode(&bytes) {
        Decoded::Text(t) => Some((t, "")),
        Decoded::Binary => None,
        Decoded::Legacy => Some((legacy_decode(&bytes), tr!("系統字碼頁 · ", "System code page · ", "システムコードページ · "))),
    })
}

fn text(path: &str, size: u64, lang: Lang) -> Result<Loaded, FsError> {
    mark("背景：讀取文字");
    let Some((content, encoding)) = read_text(path)? else { return msg(tr!("看起來是二進位檔案，沒有文字預覽。", "This looks like a binary file, so there's no text preview.", "バイナリファイルのようですので、テキストのプレビューはありません。")) };
    mark("背景：語法上色");
    let doc = quicklook::highlight(&content, lang);
    mark("背景：語法上色完成");
    let mut caption = trf!("{}{} · {} 行", "{}{} · {} lines", "{}{} · {} 行", encoding, lang.label(), doc.lines.len());
    if size > MAX_TEXT_BYTES {
        caption.push_str(tr!(" · 只顯示前 1 MiB", " · only the first 1 MiB is shown", " · 先頭の1 MiBのみ表示しています"));
    } else if doc.truncated_lines {
        caption.push_str(&trf!(" · 只顯示前 {} 行", " · only the first {} lines are shown", " · 先頭の{}行のみ表示しています", quicklook::MAX_LINES));
    }
    if doc.long_lines {
        caption.push_str(tr!(" · 過長的行已截斷", " · long lines are cut off", " · 長い行は切り捨てられています"));
    }
    Ok(Loaded::Text { doc, caption })
}

/// 不是 UTF-8 的文字以系統預設字碼頁（繁體中文 Windows 為 Big5）解碼。
fn legacy_decode(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut out = vec![0u16; n as usize];
        MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), bytes.len() as i32, out.as_mut_ptr(), n);
        String::from_utf16_lossy(&out)
    }
}

fn duration_text(hundred_ns: u64) -> String {
    let secs = hundred_ns / 10_000_000;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn thumbnail(path: &str, edge: i32, video: bool, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    mark("背景：縮圖工作程序");
    let exe = std::env::current_exe().map_err(|e| FsError::msg(trf!("找不到預覽工作程式：{e}", "Can't find the preview worker: {e}", "プレビューワーカーが見つかりません：{e}")))?;
    let edge_arg = edge.to_string();
    let out = run_child(exe.as_os_str(), &["--preview-worker".as_ref(), path.as_ref(), edge_arg.as_ref()], &[], cancel)?;
    let (mut img, ow, oh, dur) = parse_worker_output(out, video)?;
    let mut parts = vec![if video { tr!("影片縮圖", "Video thumbnail", "ビデオのサムネイル").to_string() } else { tr!("圖片", "Image", "画像").to_string() }];
    if ow > 0 && oh > 0 {
        parts.push(format!("{ow} × {oh}"));
    }
    if dur > 0 {
        parts.push(duration_text(dur));
    }
    let ext = paths::extension_lower(path);
    if !video && (ext == "gif" || ext.starts_with("tif")) {
        parts.push(tr!("顯示第 1 幀", "Showing frame 1", "フレーム 1 を表示中").into());
    }
    img.caption = parts.join(" · ");
    Ok(Loaded::Image(img))
}

/// 在工作程序解碼一張圖片（縮到邊長 `edge` 以內）：側欄圖示換成自己的圖片時用。第三方的解碼器出錯也不影響 Stillfeather
pub(super) fn decode_image(path: &str, edge: i32) -> Result<Image, String> {
    let cancel = AtomicBool::new(false);
    let exe = std::env::current_exe().map_err(|e| trf!("找不到預覽工作程式：{e}", "Can't find the preview worker: {e}", "プレビューワーカーが見つかりません：{e}"))?;
    let edge_arg = edge.to_string();
    let out = run_child(exe.as_os_str(), &["--preview-worker".as_ref(), path.as_ref(), edge_arg.as_ref()], &[], &cancel).map_err(fs_error_text)?;
    parse_worker_output(out, false).map(|(img, ..)| img).map_err(fs_error_text)
}

fn fs_error_text(e: FsError) -> String {
    match e {
        FsError::Cancelled => tr!("已取消", "Cancelled", "キャンセル済み").to_string(),
        FsError::Message(m) => m.text,
    }
}

/// 這台電腦的 Windows 能不能直接產生 PDF 縮圖（裝了 Acrobat 等 PDF 縮圖處理程式時可以）：
/// 0 = 還不知道、1 = 可以、2 = 不行。只在第一次預覽 PDF 時試一次。
static SHELL_PDF: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn pdf(path: &str, edge: i32, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    // 先用 Windows 的縮圖介面（約 0.1 秒）；沒有 PDF 縮圖處理程式時才改用 PowerShell 轉第 1 頁（啟動就要約 0.4 秒）。
    if SHELL_PDF.load(Ordering::Relaxed) != 2 {
        match thumbnail(path, edge, false, cancel) {
            Ok(Loaded::Image(mut img)) => {
                SHELL_PDF.store(1, Ordering::Relaxed);
                img.caption = tr!("PDF 第 1 頁", "PDF page 1", "PDF 1ページ目").to_string();
                return Ok(Loaded::Image(img));
            }
            Err(FsError::Cancelled) => return Err(FsError::Cancelled),
            _ => {
                // 第一次就失敗：這台電腦沒有 PDF 縮圖處理程式，之後直接用 PowerShell
                if SHELL_PDF.load(Ordering::Relaxed) == 0 {
                    SHELL_PDF.store(2, Ordering::Relaxed);
                }
            }
        }
    }
    pdf_powershell(path, edge, cancel)
}

fn pdf_powershell(path: &str, edge: i32, cancel: &AtomicBool) -> Result<Loaded, FsError> {
    let exe = std::env::current_exe().map_err(|e| FsError::msg(trf!("找不到預覽工作程式：{e}", "Can't find the preview worker: {e}", "プレビューワーカーが見つかりません：{e}")))?;
    let dir = std::env::temp_dir().join(format!(
        "FeatherFiles-preview-{}-{}-{}",
        std::process::id(),
        unsafe { GetTickCount64() },
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| FsError::msg(trf!("無法建立暫存資料夾：{e}", "Couldn't create the temporary folder: {e}", "一時フォルダーを作成できませんでした：{e}")))?;
    let result = (|| {
        let png = dir.join("preview.png");
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let ps = std::path::Path::new(&system_root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let script = feather_core::base64::encode_utf16le(PDF_SCRIPT);
        let png_str = png.to_string_lossy().to_string();
        let edge_str = edge.to_string();
        let out = run_child(
            ps.as_os_str(),
            &[
                "-NoProfile".as_ref(),
                "-NonInteractive".as_ref(),
                "-WindowStyle".as_ref(),
                "Hidden".as_ref(),
                "-OutputFormat".as_ref(),
                "Text".as_ref(),
                "-EncodedCommand".as_ref(),
                script.as_ref(),
            ],
            &[("FEATHER_PREVIEW_INPUT", path), ("FEATHER_PREVIEW_OUTPUT", &png_str), ("FEATHER_PREVIEW_EDGE", &edge_str)],
            cancel,
        )?;
        if out.code != 0 || !png.exists() {
            return Err(FsError::msg(simplify_error(&out.stderr, true)));
        }
        let pages: Option<u32> = String::from_utf8_lossy(&out.stdout).trim().parse().ok();
        let png_os = png.as_os_str().to_owned();
        let out = run_child(exe.as_os_str(), &["--preview-worker".as_ref(), png_os.as_ref(), edge_str.as_ref()], &[], cancel)?;
        let (mut img, _, _, _) = parse_worker_output(out, false)?;
        img.caption = match pages {
            Some(n) if n > 1 => trf!("PDF 第 1 頁，共 {n} 頁", "PDF page 1 of {n}", "PDF 1 / {n} ページ"),
            _ => tr!("PDF 第 1 頁", "PDF page 1", "PDF 1ページ目").to_string(),
        };
        Ok(Loaded::Image(img))
    })();
    // 只刪除這次建立的唯一暫存資料夾。
    let _ = std::fs::remove_dir_all(&dir);
    result
}

struct ChildOutput {
    code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// 正在執行的預覽工作程式（子程序）。檔案「正在使用中」時，開著檔案的若是它們，算是 Stillfeather 自己（見 locks.rs）。
static WORKERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// 這個程序是不是 Stillfeather 的預覽工作程式
pub fn is_worker(pid: u32) -> bool {
    WORKERS.lock().is_ok_and(|w| w.contains(&pid))
}

struct WorkerEntry(u32);

impl Drop for WorkerEntry {
    fn drop(&mut self) {
        if let Ok(mut w) = WORKERS.lock() {
            w.retain(|p| *p != self.0);
        }
    }
}

fn run_child(program: &std::ffi::OsStr, args: &[&std::ffi::OsStr], envs: &[(&str, &str)], cancel: &AtomicBool) -> Result<ChildOutput, FsError> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| FsError::msg(trf!("無法啟動預覽工作程式：{e}", "Couldn't start the preview worker: {e}", "プレビューワーカーを起動できませんでした：{e}")))?;
    if let Ok(mut w) = WORKERS.lock() {
        w.push(child.id());
    }
    let _entry = WorkerEntry(child.id());
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_reader = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(s) = stdout.as_mut() {
            // 放大用的影像最大（邊長 ZOOM_EDGE）約 36 MiB
            let _ = s.take(64 * 1024 * 1024).read_to_end(&mut v);
        }
        v
    });
    let err_reader = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(s) = stderr.as_mut() {
            let _ = s.take(64 * 1024).read_to_end(&mut v);
        }
        v
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                return Err(FsError::msg(e.to_string()));
            }
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(FsError::Cancelled);
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(FsError::msg(tr!("預覽超過 8 秒，已停止工作程式。", "The preview took longer than 8 seconds, so the worker was stopped.", "プレビューに8秒以上かかったため、ワーカーを停止しました。")));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    Ok(ChildOutput { code: status.code().unwrap_or(-1), stdout, stderr })
}

fn simplify_error(stderr: &[u8], pdf: bool) -> String {
    let text = String::from_utf8_lossy(stderr);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if first.is_empty() {
        return if pdf {
            tr!("PDF 無法預覽；檔案可能損壞、受密碼保護，或系統 PDF 元件不可用。", "The PDF can't be previewed; the file may be damaged or password-protected, or the system PDF component isn't available.", "PDFをプレビューできません。ファイルが破損しているか、パスワードで保護されているか、システムのPDFコンポーネントが利用できない可能性があります。").into()
        } else {
            tr!("沒有可用的預覽；檔案可能損壞，或系統缺少對應的解碼器。", "No preview available; the file may be damaged, or the system is missing a suitable decoder.", "プレビューを利用できません。ファイルが破損しているか、システムに適切なデコーダーがない可能性があります。").into()
        };
    }
    let short: String = first.chars().take(220).collect();
    trf!("無法預覽：{short}", "Can't preview: {short}", "プレビューできません：{short}")
}

/// 解析工作程序的輸出："FFP2"、縮圖寬高、原始寬高、長度（100 奈秒）、BGRA 像素。
fn parse_worker_output(out: ChildOutput, video: bool) -> Result<(Image, u32, u32, u64), FsError> {
    if out.code != 0 {
        let mut e = simplify_error(&out.stderr, false);
        if video && out.stderr.is_empty() {
            e = tr!("沒有可用的影片縮圖；系統可能缺少這種影片格式的解碼器。", "No video thumbnail available; the system may be missing a decoder for this video format.", "動画のサムネイルを利用できません。システムにこの動画形式のデコーダーがない可能性があります。").into();
        }
        return Err(FsError::msg(e));
    }
    let b = &out.stdout;
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if b.len() < 28 || &b[0..4] != MAGIC {
        return Err(FsError::msg(tr!("預覽輸出無效。", "The preview output is invalid.", "プレビューの出力が無効です。")));
    }
    let w = u32_at(4) as i32;
    let h = u32_at(8) as i32;
    let (ow, oh) = (u32_at(12), u32_at(16));
    let dur = u64::from_le_bytes(b[20..28].try_into().unwrap_or([0; 8]));
    if w < 1 || h < 1 || w > 2 * ZOOM_EDGE || h > 2 * ZOOM_EDGE || b.len() != 28 + (w * h * 4) as usize {
        return Err(FsError::msg(tr!("預覽尺寸超過上限。", "The preview is larger than the size limit.", "プレビューがサイズ制限を超えています。")));
    }
    let pixels = b[28..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok((Image { provisional: false, width: w, height: h, pixels, caption: String::new() }, ow, oh, dur))
}

// ---------------------------------------------------------------- 工作程序（--preview-worker）

#[repr(C)]
struct ImageFactoryVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    get_image: unsafe extern "system" fn(*mut std::ffi::c_void, SIZE, u32, *mut HBITMAP) -> HRESULT,
}

#[repr(C)]
pub(super) struct ComObject<V> {
    pub vtbl: *const V,
}

/// IPropertyStore（屬性欄也用，見 media.rs）
#[repr(C)]
pub(super) struct PropertyStoreVtbl {
    query_interface: usize,
    add_ref: usize,
    pub release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    get_count: usize,
    get_at: usize,
    pub get_value: unsafe extern "system" fn(*mut std::ffi::c_void, *const PROPERTYKEY, *mut PROPVARIANT) -> HRESULT,
}

const IID_ISHELLITEMIMAGEFACTORY: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);
pub(super) const IID_IPROPERTYSTORE: GUID = GUID::from_u128(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
/// System.Image.HorizontalSize／VerticalSize
pub(super) const FMTID_IMAGE: GUID = GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03);
/// System.Video.FrameWidth／FrameHeight
pub(super) const FMTID_VIDEO: GUID = GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03);
/// System.Media.Duration
pub(super) const FMTID_MEDIA: GUID = GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03);

/// 子程序入口：輸出 "FFP2" + 縮圖寬高 + 原始寬高 + 長度 + BGRA 像素到標準輸出。
pub fn worker_main(path: &str, edge: Option<&str>) -> i32 {
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let edge = edge.and_then(|e| e.parse::<i32>().ok()).unwrap_or(640).clamp(64, ZOOM_EDGE.max(feather_core::background::MAX_EDGE as i32));
    let result = unsafe { extract(path, edge) };
    match result {
        Ok((w, h, pixels)) => {
            let (ow, oh, dur) = unsafe { properties(path) };
            let mut out = Vec::with_capacity(28 + pixels.len() * 4);
            out.extend_from_slice(MAGIC);
            out.extend_from_slice(&(w as u32).to_le_bytes());
            out.extend_from_slice(&(h as u32).to_le_bytes());
            out.extend_from_slice(&ow.to_le_bytes());
            out.extend_from_slice(&oh.to_le_bytes());
            out.extend_from_slice(&dur.to_le_bytes());
            for p in pixels {
                out.extend_from_slice(&p.to_le_bytes());
            }
            let mut stdout = std::io::stdout().lock();
            if stdout.write_all(&out).and_then(|_| stdout.flush()).is_err() {
                return 3;
            }
            0
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{e}");
            2
        }
    }
}

/// 原始寬高與影片長度（讀不到就是 0）。
unsafe fn properties(path: &str) -> (u32, u32, u64) {
    let w = wide(path);
    let mut obj: *mut std::ffi::c_void = std::ptr::null_mut();
    if SHGetPropertyStoreFromParsingName(w.as_ptr(), std::ptr::null_mut(), 0, &IID_IPROPERTYSTORE, &mut obj) < 0 || obj.is_null() {
        return (0, 0, 0);
    }
    let vt = &*(*(obj as *mut ComObject<PropertyStoreVtbl>)).vtbl;
    let get = |fmtid: GUID, pid: u32| -> u64 {
        let key = PROPERTYKEY { fmtid, pid };
        let mut pv: PROPVARIANT = std::mem::zeroed();
        if (vt.get_value)(obj, &key, &mut pv) < 0 {
            return 0;
        }
        let v = match pv.vt {
            VT_UI4 => pv.data[0] & 0xFFFF_FFFF,
            VT_UI8 => pv.data[0],
            _ => 0,
        };
        PropVariantClear(&mut pv);
        v
    };
    let mut width = get(FMTID_IMAGE, 3) as u32;
    let mut height = get(FMTID_IMAGE, 4) as u32;
    if width == 0 || height == 0 {
        width = get(FMTID_VIDEO, 3) as u32;
        height = get(FMTID_VIDEO, 4) as u32;
    }
    let dur = get(FMTID_MEDIA, 3);
    (vt.release)(obj);
    (width, height, dur)
}

unsafe fn extract(path: &str, edge: i32) -> Result<(i32, i32, Vec<u32>), String> {
    extract_with(path, edge, SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY)
}

/// 用 Windows Shell 的縮圖介面取得 `path` 縮到邊長 `edge` 以內的影像（BGRA 像素）。清單縮圖的工作程序也用它。
pub(super) unsafe fn extract_with(path: &str, edge: i32, flags: u32) -> Result<(i32, i32, Vec<u32>), String> {
    let w = wide(path);
    let mut obj: *mut std::ffi::c_void = std::ptr::null_mut();
    let hr = SHCreateItemFromParsingName(w.as_ptr(), std::ptr::null_mut(), &IID_ISHELLITEMIMAGEFACTORY, &mut obj);
    if hr < 0 || obj.is_null() {
        return Err(trf!("無法開啟檔案（0x{:08X}）。", "Couldn't open the file (0x{:08X}).", "ファイルを開けませんでした（0x{:08X}）。", hr as u32));
    }
    let vt = &*(*(obj as *mut ComObject<ImageFactoryVtbl>)).vtbl;
    let mut hbm: HBITMAP = 0;
    let hr = (vt.get_image)(obj, SIZE { cx: edge, cy: edge }, flags, &mut hbm);
    (vt.release)(obj);
    if hr < 0 || hbm == 0 {
        return Err(tr!("沒有可用的縮圖：格式可能不支援、檔案損壞，或系統缺少對應的解碼器。", "No thumbnail available: the format may not be supported, the file may be damaged, or the system is missing a suitable decoder.", "サムネイルを利用できません。形式に対応していない、ファイルが破損している、またはシステムに適切なデコーダーがない可能性があります。").into());
    }
    let mut bm: BITMAP = std::mem::zeroed();
    GetObjectW(hbm, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut std::ffi::c_void);
    let (bw, bh) = (bm.bmWidth, bm.bmHeight.abs());
    if bw < 1 || bh < 1 || bw > 2 * ZOOM_EDGE || bh > 2 * ZOOM_EDGE {
        DeleteObject(hbm);
        return Err(tr!("縮圖尺寸無效。", "Invalid thumbnail size.", "サムネイルのサイズが無効です。").into());
    }
    let mut pixels = vec![0u32; (bw * bh) as usize];
    let mut bi = BITMAPINFO::top_down_32(bw, bh);
    let hdc = GetDC(0);
    let lines = GetDIBits(hdc, hbm, 0, bh as u32, pixels.as_mut_ptr() as *mut std::ffi::c_void, &mut bi, DIB_RGB_COLORS);
    ReleaseDC(0, hdc);
    DeleteObject(hbm);
    if lines == 0 {
        return Err(tr!("無法讀取縮圖像素。", "Couldn't read the thumbnail pixels.", "サムネイルのピクセルを読み取れませんでした。").into());
    }
    Ok((bw, bh, pixels))
}

// Windows PowerShell 5.1 提供 .NET Framework 的 WinRT 投影；不覆寫執行原則、不載入模組或下載任何東西。
// 使用者資料只透過環境變數傳入，不會被當成腳本文字或殼層參數解讀。
const PDF_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
$previewSource = $null
$previewRandom = $null
$previewPage = $null
$previewOutput = $null
$previewManaged = $null
try {
    $previewPath = [IO.Path]::GetFullPath($env:FEATHER_PREVIEW_INPUT)
    $previewCurrent = $previewPath
    $previewLeaf = $true
    while ($null -ne $previewCurrent) {
        $previewAttributes = [int][IO.File]::GetAttributes($previewCurrent)
        if (($previewAttributes -band (0x1000 -bor 0x40000 -bor 0x400000)) -ne 0) { throw '雲端尚未下載或離線的檔案不讀取內容。' }
        if ($previewLeaf -and (($previewAttributes -band 0x10) -ne 0)) { throw '資料夾不提供內容預覽。' }
        $previewLeaf = $false
        $previewCurrent = [IO.Path]::GetDirectoryName($previewCurrent)
    }
    # 直接從檔案讀（需要哪一段讀哪一段），不整個載進記憶體
    $previewSource = [IO.File]::Open($previewPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    [Windows.Data.Pdf.PdfDocument,Windows.Data.Pdf,ContentType=WindowsRuntime] | Out-Null
    [Windows.Data.Pdf.PdfPageRenderOptions,Windows.Data.Pdf,ContentType=WindowsRuntime] | Out-Null
    [Windows.Storage.Streams.InMemoryRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime] | Out-Null
    $previewAsTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Length -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
    $previewRandom = [IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream($previewSource)
    $previewOperation = [Windows.Data.Pdf.PdfDocument]::LoadFromStreamAsync($previewRandom)
    $previewTask = $previewAsTask.MakeGenericMethod([Windows.Data.Pdf.PdfDocument]).Invoke($null, @($previewOperation))
    $previewDocument = $previewTask.GetAwaiter().GetResult()
    if ($previewDocument.PageCount -lt 1) { throw 'PDF 沒有可顯示的頁面。' }
    [Console]::Out.Write([string]$previewDocument.PageCount)
    $previewPage = $previewDocument.GetPage(0)
    $previewSize = $previewPage.Size
    if ($previewSize.Width -le 0 -or $previewSize.Height -le 0) { throw 'PDF 頁面尺寸無效。' }
    $previewEdge = 640.0
    [double]::TryParse($env:FEATHER_PREVIEW_EDGE, [ref]$previewEdge) | Out-Null
    $previewScale = [Math]::Min(1280.0, [Math]::Max(64.0, $previewEdge)) / [Math]::Max($previewSize.Width, $previewSize.Height)
    $previewOptions = New-Object Windows.Data.Pdf.PdfPageRenderOptions
    $previewOptions.DestinationWidth = [uint32][Math]::Max(1, [Math]::Round($previewSize.Width * $previewScale))
    $previewOptions.DestinationHeight = [uint32][Math]::Max(1, [Math]::Round($previewSize.Height * $previewScale))
    $previewOutput = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
    $previewAsAction = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and -not $_.IsGenericMethod -and $_.GetParameters().Length -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' } | Select-Object -First 1
    $previewRenderTask = $previewAsAction.Invoke($null, @($previewPage.RenderToStreamAsync($previewOutput, $previewOptions)))
    $previewRenderTask.GetAwaiter().GetResult()
    $previewOutput.Seek(0)
    $previewManaged = [IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($previewOutput)
    $previewTarget = [IO.File]::Create($env:FEATHER_PREVIEW_OUTPUT)
    try { $previewManaged.CopyTo($previewTarget) } finally { $previewTarget.Dispose() }
} catch {
    [Console]::Error.WriteLine($_.Exception.GetBaseException().Message)
    exit 2
} finally {
    if ($null -ne $previewManaged) { $previewManaged.Dispose() }
    if ($null -ne $previewPage) { $previewPage.Dispose() }
    if ($null -ne $previewOutput) { $previewOutput.Dispose() }
    if ($null -ne $previewRandom) { $previewRandom.Dispose() }
    if ($null -ne $previewSource) { $previewSource.Dispose() }
}
"#;
