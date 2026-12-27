//! 用 Windows 的預覽處理常式（`IPreviewHandler`，檔案總管「預覽窗格」用的同一套）顯示 PDF、Office 等檔案：
//! 版面、字型和表格跟原檔一樣，沒有檔案大小上限，支援縮放的（例如 PDF）可以直接用 Ctrl+滾輪。
//!
//! - 處理常式一律在別的程序裡跑（`CLSCTX_LOCAL_SERVER`，一般是 prevhost.exe），它當掉不影響 Stillfeather。
//! - 呼叫它的是一條專屬的 STA 執行緒：Office 第一次開要好幾秒，主視窗照常操作。執行緒自己的視窗放在預覽窗格裡，
//!   處理常式的視窗是它的子視窗。
//! - 要顯示什麼記在 [`Want`]（只留最新的），執行緒做完手上的事就照最新的做：按方向鍵一路換檔案時，中間那些不載入。
//!   一個呼叫超過 [`STUCK`] 沒回來，下一次就換一條新的執行緒。
//! - 檔案內容用自己的 `IStream` 給它（[`Stream`]）：開檔時允許別人改名、刪除；換檔、或檔案要被改名刪除時先關檔。
//! - 雲端還沒下載的檔案不交給它（會觸發下載）；網路下載來的檔案預設也不交給它，和檔案總管一樣
//!   （2025 年 10 月起 Windows 不預覽這類檔案）。這兩種改用內建的預覽。

use super::fs;
use super::sys::*;
use super::theme;
use super::util::*;
use feather_core::{paths, quicklook};
use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 載入的結果（wParam 是編號；lParam：0 = 顯示了、[`CLOUD`]／[`DOWNLOADED`]、或負的 HRESULT）
pub const WM_APP_HANDLER: u32 = WM_APP + 44;
/// 焦點在處理常式裡時按了要交還給主視窗的鍵（wParam 是虛擬鍵碼）
pub const WM_APP_HANDLER_KEY: u32 = WM_APP + 45;

/// 沒有交給處理常式：雲端還沒下載
pub const CLOUD: isize = 1;
/// 沒有交給處理常式：網路下載來的檔案
pub const DOWNLOADED: isize = 2;

const CLASS: &str = "FeatherFiles.PreviewHost";
const WM_WAKE: u32 = WM_APP + 1;
/// 呼叫超過這麼久沒回來就當作卡住
const STUCK: Duration = Duration::from_secs(10);
/// 檔案要改名、刪除時，最多等這麼久讓處理常式放開
const RELEASE_WAIT: Duration = Duration::from_millis(600);

const IID_IPREVIEWHANDLER: GUID = GUID::from_u128(0x8895b1c6_b41f_4c1c_a562_0d564250836f);
const IID_IPREVIEWHANDLERVISUALS: GUID = GUID::from_u128(0x196bf9a5_b346_4ef0_aa1e_5dcdb76768b1);
const IID_IPREVIEWHANDLERFRAME: GUID = GUID::from_u128(0xfec87aaf_35f9_447a_adb7_20234491401a);
const IID_IOBJECTWITHSITE: GUID = GUID::from_u128(0xfc4801a3_2ba9_11cf_a229_00aa003d7352);
const IID_IINITIALIZEWITHSTREAM: GUID = GUID::from_u128(0xb824b49d_22ac_4161_ac8a_9916e8fa3f7f);
const IID_IINITIALIZEWITHITEM: GUID = GUID::from_u128(0x7f73be3f_fb79_493c_a6c7_7ee14e245841);
const IID_IINITIALIZEWITHFILE: GUID = GUID::from_u128(0xb7d14566_0509_4cce_a71f_0a554233bd9b);
const IID_ISHELLITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
const IID_ISEQUENTIALSTREAM: GUID = GUID::from_u128(0x0c733a30_2a1c_11ce_ade5_00aa0044773d);
const IID_ISTREAM: GUID = GUID::from_u128(0x0000000c_0000_0000_c000_000000000046);
/// Edge 附的 PDF 預覽處理常式：.pdf 沒有登錄處理常式時用（預設的 PDF 程式沒帶預覽元件時）
const EDGE_PDF: GUID = GUID::from_u128(0x3a84f9c2_6164_485c_a7d9_4b27f8ac009e);

const STGM_READ: u32 = 0;

/// 這種副檔名（不含點）登錄的預覽處理常式；沒有是 None
pub fn handler_for(ext: &str) -> Option<GUID> {
    if ext.is_empty() {
        return None;
    }
    let assoc = wide(&format!(".{ext}"));
    let key = wide("{8895b1c6-b41f-4c1c-a562-0d564250836f}");
    let mut buf = [0u16; 64];
    let mut len = buf.len() as u32;
    let mut clsid = GUID::from_u128(0);
    let found = unsafe {
        AssocQueryStringW(ASSOCF_NOTRUNCATE, ASSOCSTR_SHELLEXTENSION, assoc.as_ptr(), key.as_ptr(), buf.as_mut_ptr(), &mut len) == 0
            && CLSIDFromString(buf.as_ptr(), &mut clsid) >= 0
    };
    if found {
        Some(clsid)
    } else if ext.eq_ignore_ascii_case("pdf") {
        Some(EDGE_PDF)
    } else {
        None
    }
}

/// 給處理常式的外觀（跟著主題）
#[derive(Clone, Copy)]
pub struct Look {
    pub background: COLORREF,
    pub ink: COLORREF,
    pub font: LOGFONTW,
}

impl Look {
    fn blank() -> Look {
        Look { background: 0x00FF_FFFF, ink: 0, font: unsafe { std::mem::zeroed() } }
    }
}

/// 要交給處理常式的一個檔案
#[derive(Clone)]
pub struct Item {
    pub path: String,
    pub clsid: GUID,
    /// 網路下載來的檔案也交給它（設定裡開啟時）
    pub allow_downloaded: bool,
}

#[derive(Clone)]
struct Want {
    /// 編號和檔案；None：什麼都不顯示
    item: Option<(u64, Item)>,
    /// 放在父視窗的哪裡（父視窗用戶區座標）
    rect: RECT,
    look: Look,
}

struct Shared {
    want: Mutex<Want>,
    dirty: AtomicBool,
    quit: AtomicBool,
    /// 執行緒的視窗（還沒建好是 0）
    window: AtomicIsize,
    /// 正在呼叫處理常式的起始時間（`GetTickCount64`）；0 = 閒著
    busy_since: AtomicU64,
    /// 現在有沒有開著的預覽
    holding: AtomicBool,
    /// 交給處理常式的檔案：關掉它，那邊就讀不到、也不再佔著檔案
    file: Mutex<Option<SharedFile>>,
}

type SharedFile = Arc<Mutex<Option<File>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 主視窗這邊：要處理常式做什麼
#[derive(Default)]
pub struct Host {
    shared: Option<Arc<Shared>>,
    thread: Option<JoinHandle<()>>,
    generation: u64,
}

impl Host {
    /// 在 `parent` 裡顯示 `item`，回傳這次的編號（結果以 [`WM_APP_HANDLER`] 送給 `parent`）
    pub fn show(&mut self, parent: HWND, item: Item, rect: RECT, look: Look) -> u64 {
        self.generation += 1;
        let generation = self.generation;
        let shared = self.thread_for(parent);
        {
            let mut want = lock(&shared.want);
            *want = Want { item: Some((generation, item)), rect, look };
        }
        wake(&shared);
        generation
    }

    pub fn set_rect(&mut self, rect: RECT) {
        let Some(shared) = &self.shared else { return };
        {
            let mut want = lock(&shared.want);
            if want.rect == rect || want.item.is_none() {
                return;
            }
            want.rect = rect;
        }
        wake(shared);
    }

    pub fn hide(&mut self) {
        let Some(shared) = &self.shared else { return };
        {
            let mut want = lock(&shared.want);
            if want.item.is_none() {
                return;
            }
            want.item = None;
        }
        wake(shared);
    }

    /// 馬上放開目前的檔案（要改名、刪除、搬移之前）
    pub fn release(&mut self) {
        let Some(shared) = self.shared.clone() else { return };
        self.hide();
        if let Some(file) = lock(&shared.file).take() {
            *lock(&file) = None;
        }
        pump_until(RELEASE_WAIT, || !shared.holding.load(Ordering::SeqCst));
    }

    /// 程式要結束：卸載處理常式，最多等一下下
    pub fn shutdown(&mut self) {
        let Some(shared) = self.shared.take() else { return };
        shared.quit.store(true, Ordering::SeqCst);
        wake(&shared);
        if let Some(thread) = self.thread.take() {
            pump_until(RELEASE_WAIT, || thread.is_finished());
        }
    }

    /// 目前的執行緒；沒有、或卡住了就開一條新的
    fn thread_for(&mut self, parent: HWND) -> Arc<Shared> {
        if let Some(shared) = &self.shared {
            let since = shared.busy_since.load(Ordering::SeqCst);
            let stuck = since != 0 && unsafe { GetTickCount64() }.saturating_sub(since) > STUCK.as_millis() as u64;
            if !stuck && !self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
                return shared.clone();
            }
            // 卡住的那條不管它：它回來後看到 quit 就收掉
            shared.quit.store(true, Ordering::SeqCst);
            let window = shared.window.load(Ordering::SeqCst);
            if window != 0 {
                unsafe {
                    ShowWindowAsync(window, SW_HIDE);
                }
            }
            wake(shared);
        }
        let shared = Arc::new(Shared {
            want: Mutex::new(Want { item: None, rect: RECT::default(), look: Look::blank() }),
            dirty: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            window: AtomicIsize::new(0),
            busy_since: AtomicU64::new(0),
            holding: AtomicBool::new(false),
            file: Mutex::new(None),
        });
        let theirs = shared.clone();
        self.thread = std::thread::Builder::new().name("preview-handler".into()).spawn(move || run(theirs, parent)).ok();
        self.shared = Some(shared.clone());
        shared
    }
}

fn wake(shared: &Shared) {
    shared.dirty.store(true, Ordering::SeqCst);
    let window = shared.window.load(Ordering::SeqCst);
    if window != 0 {
        unsafe {
            PostMessageW(window, WM_WAKE, 0, 0);
        }
    }
}

/// 等到 `done`，期間照樣收別的執行緒傳來的訊息（處理常式的視窗是子視窗，卸載時會傳訊息給這邊）
fn pump_until(limit: Duration, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() && start.elapsed() < limit {
        unsafe {
            MsgWaitForMultipleObjectsEx(0, std::ptr::null(), 10, QS_SENDMESSAGE, 0);
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, 0, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, host_proc, IDC_ARROW);
}

/// 執行緒的視窗：只畫底色，內容是處理常式的子視窗
unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let shared = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared;
    match msg {
        WM_ERASEBKGND if !shared.is_null() => {
            let color = lock(&(*shared).want).look.background;
            theme::fill(wparam as HDC, &client_rect(hwnd), color);
            return 1;
        }
        WM_PAINT if !shared.is_null() => {
            let color = lock(&(*shared).want).look.background;
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            theme::fill(hdc, &client_rect(hwnd), color);
            EndPaint(hwnd, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn run(shared: Arc<Shared>, parent: HWND) {
    FRAME_TARGET.store(parent, Ordering::SeqCst);
    unsafe {
        if OleInitialize(std::ptr::null_mut()) < 0 {
            return;
        }
        let class = wide(CLASS);
        let window = CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0,
            0,
            10,
            10,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window == 0 {
            OleUninitialize();
            return;
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, Arc::as_ptr(&shared) as isize);
        shared.window.store(window, Ordering::SeqCst);
        let mut current: Option<Loaded> = None;
        let mut msg: MSG = std::mem::zeroed();
        loop {
            while !shared.quit.load(Ordering::SeqCst) && shared.dirty.swap(false, Ordering::SeqCst) {
                apply(&shared, &mut current, window, parent);
            }
            if shared.quit.load(Ordering::SeqCst) || GetMessageW(&mut msg, 0, 0, 0) <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(current.take());
        shared.holding.store(false, Ordering::SeqCst);
        shared.window.store(0, Ordering::SeqCst);
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        DestroyWindow(window);
        OleUninitialize();
    }
}

/// 照 [`Want`] 做：換檔、搬動大小或收起來
unsafe fn apply(shared: &Shared, current: &mut Option<Loaded>, window: HWND, parent: HWND) {
    let want = lock(&shared.want).clone();
    let Some((generation, item)) = want.item else {
        clear(shared, current, window);
        return;
    };
    if let Some(loaded) = current.as_mut().filter(|c| c.generation == generation) {
        place(window, loaded, want.rect);
        return;
    }
    if let Some(reason) = refusal(&item) {
        clear(shared, current, window);
        report(parent, generation, reason);
        return;
    }
    shared.busy_since.store(GetTickCount64().max(1), Ordering::SeqCst);
    let result = load(shared, current, window, generation, &item, want.rect, &want.look);
    shared.busy_since.store(0, Ordering::SeqCst);
    match result {
        Ok(()) => {
            // 載入中又換了要看的東西的話，下一輪處理
            let latest = lock(&shared.want).clone();
            if latest.item.is_some_and(|(g, _)| g == generation) {
                if let Some(loaded) = current.as_mut() {
                    place(window, loaded, latest.rect);
                }
                report(parent, generation, 0);
            }
        }
        Err(hr) => {
            clear(shared, current, window);
            report(parent, generation, hr as isize);
        }
    }
}

unsafe fn clear(shared: &Shared, current: &mut Option<Loaded>, window: HWND) {
    drop(current.take());
    shared.holding.store(false, Ordering::SeqCst);
    ShowWindow(window, SW_HIDE);
}

fn report(parent: HWND, generation: u64, code: isize) {
    unsafe {
        PostMessageW(parent, WM_APP_HANDLER, generation as WPARAM, code as LPARAM);
    }
}

/// 不交給處理常式的原因
fn refusal(item: &Item) -> Option<isize> {
    if let Some((attrs, ..)) = fs::attributes_size_modified(&item.path) {
        if attrs & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0 {
            return Some(CLOUD);
        }
    }
    (!item.allow_downloaded && downloaded(&item.path)).then_some(DOWNLOADED)
}

/// 網路下載來的（NTFS 的 Zone.Identifier），或放在網際網路區域的網路位置
fn downloaded(path: &str) -> bool {
    if quicklook::is_internet_share(path) {
        return true;
    }
    let stream = format!("{}:Zone.Identifier", paths::to_long_path(path));
    let mut bytes = Vec::new();
    File::open(stream).and_then(|f| f.take(4096).read_to_end(&mut bytes)).is_ok() && quicklook::zone_is_internet(&String::from_utf8_lossy(&bytes))
}

/// 開著的預覽
struct Loaded {
    generation: u64,
    handler: *mut c_void,
    /// 給處理常式的 IStream（沒有用串流初始化時是 null）
    stream: *mut c_void,
    file: Option<SharedFile>,
    /// 目前放的位置
    rect: RECT,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        unsafe {
            if let Some(site) = Com::query(self.handler, &IID_IOBJECTWITHSITE) {
                (site.vtbl::<SiteVtbl>().set_site)(site.0, std::ptr::null_mut());
            }
            let vt = vtbl::<HandlerVtbl>(self.handler);
            (vt.unload)(self.handler);
            release(self.handler);
            if let Some(file) = &self.file {
                *lock(file) = None;
            }
            if !self.stream.is_null() {
                release(self.stream);
            }
        }
    }
}

unsafe fn load(shared: &Shared, current: &mut Option<Loaded>, window: HWND, generation: u64, item: &Item, rect: RECT, look: &Look) -> Result<(), HRESULT> {
    // 先建新的再卸舊的：同一種檔案的話，prevhost 不會在兩次之間結束掉
    let mut handler: *mut c_void = std::ptr::null_mut();
    let hr = CoCreateInstance(&item.clsid, std::ptr::null_mut(), CLSCTX_LOCAL_SERVER, &IID_IPREVIEWHANDLER, &mut handler);
    drop(current.take());
    shared.holding.store(false, Ordering::SeqCst);
    if hr < 0 || handler.is_null() {
        return Err(if hr < 0 { hr } else { E_FAIL });
    }
    let mut loaded = Loaded { generation, handler, stream: std::ptr::null_mut(), file: None, rect: RECT::default() };
    shared.holding.store(true, Ordering::SeqCst);
    initialize(shared, &mut loaded, &item.path)?;
    if let Some(site) = Com::query(handler, &IID_IOBJECTWITHSITE) {
        (site.vtbl::<SiteVtbl>().set_site)(site.0, &FRAME as *const Frame as *mut c_void);
    }
    if let Some(visuals) = Com::query(handler, &IID_IPREVIEWHANDLERVISUALS) {
        let vt = visuals.vtbl::<VisualsVtbl>();
        (vt.set_background_color)(visuals.0, look.background);
        (vt.set_text_color)(visuals.0, look.ink);
        (vt.set_font)(visuals.0, &look.font);
    }
    // 先在窗格外面（看不到的地方）準備好，做完才移進來：載入中窗格照常顯示「正在載入」
    let (w, h) = (rect.width().max(1), rect.height().max(1));
    SetWindowPos(window, HWND_TOP, -(w + 20_000), rect.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let area = RECT { left: 0, top: 0, right: w, bottom: h };
    loaded.rect = area;
    let vt = vtbl::<HandlerVtbl>(handler);
    check((vt.set_window)(handler, window, &area))?;
    check((vt.do_preview)(handler))?;
    *current = Some(loaded);
    Ok(())
}

/// 移到 `rect`；大小變了就告訴處理常式
unsafe fn place(window: HWND, loaded: &mut Loaded, rect: RECT) {
    let (w, h) = (rect.width().max(1), rect.height().max(1));
    SetWindowPos(window, HWND_TOP, rect.left, rect.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let area = RECT { left: 0, top: 0, right: w, bottom: h };
    if area != loaded.rect {
        loaded.rect = area;
        (vtbl::<HandlerVtbl>(loaded.handler).set_rect)(loaded.handler, &area);
    }
}

/// 把內容交給處理常式：優先用串流（微軟建議的方式），再來是殼層項目、路徑
unsafe fn initialize(shared: &Shared, loaded: &mut Loaded, path: &str) -> Result<(), HRESULT> {
    let mut last = E_NOINTERFACE;
    if let Some(init) = Com::query(loaded.handler, &IID_IINITIALIZEWITHSTREAM) {
        match Stream::open(path) {
            Ok((stream, file)) => {
                *lock(&shared.file) = Some(file.clone());
                let hr = (init.vtbl::<InitVtbl>().initialize)(init.0, stream, STGM_READ);
                if hr >= 0 {
                    loaded.stream = stream;
                    loaded.file = Some(file);
                    return Ok(());
                }
                *lock(&file) = None;
                release(stream);
                last = hr;
            }
            Err(hr) => last = hr,
        }
    }
    if let Some(init) = Com::query(loaded.handler, &IID_IINITIALIZEWITHITEM) {
        let w = wide(path);
        let mut shell_item: *mut c_void = std::ptr::null_mut();
        if SHCreateItemFromParsingName(w.as_ptr(), std::ptr::null_mut(), &IID_ISHELLITEM, &mut shell_item) >= 0 && !shell_item.is_null() {
            let hr = (init.vtbl::<InitVtbl>().initialize)(init.0, shell_item, STGM_READ);
            release(shell_item);
            if hr >= 0 {
                return Ok(());
            }
            last = hr;
        }
    }
    if let Some(init) = Com::query(loaded.handler, &IID_IINITIALIZEWITHFILE) {
        let w = wide(path);
        let hr = (init.vtbl::<InitFileVtbl>().initialize)(init.0, w.as_ptr(), STGM_READ);
        if hr >= 0 {
            return Ok(());
        }
        last = hr;
    }
    Err(if last < 0 { last } else { E_FAIL })
}

fn check(hr: HRESULT) -> Result<(), HRESULT> {
    if hr < 0 {
        Err(hr)
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- COM 介面

#[repr(C)]
struct UnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct HandlerVtbl {
    base: UnknownVtbl,
    set_window: unsafe extern "system" fn(*mut c_void, HWND, *const RECT) -> HRESULT,
    set_rect: unsafe extern "system" fn(*mut c_void, *const RECT) -> HRESULT,
    do_preview: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    unload: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    set_focus: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    query_focus: unsafe extern "system" fn(*mut c_void, *mut HWND) -> HRESULT,
    translate_accelerator: unsafe extern "system" fn(*mut c_void, *const MSG) -> HRESULT,
}

/// IInitializeWithStream、IInitializeWithItem
#[repr(C)]
struct InitVtbl {
    base: UnknownVtbl,
    initialize: unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> HRESULT,
}

#[repr(C)]
struct InitFileVtbl {
    base: UnknownVtbl,
    initialize: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT,
}

#[repr(C)]
struct VisualsVtbl {
    base: UnknownVtbl,
    set_background_color: unsafe extern "system" fn(*mut c_void, COLORREF) -> HRESULT,
    set_font: unsafe extern "system" fn(*mut c_void, *const LOGFONTW) -> HRESULT,
    set_text_color: unsafe extern "system" fn(*mut c_void, COLORREF) -> HRESULT,
}

#[repr(C)]
struct SiteVtbl {
    base: UnknownVtbl,
    set_site: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_site: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

unsafe fn vtbl<'a, T>(obj: *mut c_void) -> &'a T {
    &**(obj as *const *const T)
}

unsafe fn release(obj: *mut c_void) {
    (vtbl::<UnknownVtbl>(obj).release)(obj);
}

/// `QueryInterface` 拿到的介面，用完自動釋放
struct Com(*mut c_void);

impl Com {
    unsafe fn query(obj: *mut c_void, iid: &GUID) -> Option<Com> {
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = (vtbl::<UnknownVtbl>(obj).query_interface)(obj, iid, &mut out);
        // 一定要用 `then`：`then_some` 會先建好 `Com` 才看條件，不支援那個介面時
        // 等於對空指標呼叫 `Release`，整個程式當掉（PowerPoint 的處理常式就踩到）
        (hr >= 0 && !out.is_null()).then(|| Com(out))
    }

    unsafe fn vtbl<'a, T>(&self) -> &'a T {
        vtbl(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { release(self.0) }
    }
}

// ---------------------------------------------------------------- 站台（IPreviewHandlerFrame）

/// 焦點在處理常式裡時的按鍵交給誰
static FRAME_TARGET: AtomicIsize = AtomicIsize::new(0);

#[repr(C)]
struct FrameVtbl {
    base: UnknownVtbl,
    get_window_context: unsafe extern "system" fn(*mut c_void, *mut FrameInfo) -> HRESULT,
    translate_accelerator: unsafe extern "system" fn(*mut c_void, *const MSG) -> HRESULT,
}

#[repr(C)]
struct FrameInfo {
    accelerators: isize,
    count: u32,
}

/// 固定不釋放的物件，參考計數不用管
#[repr(C)]
struct Frame {
    vtbl: &'static FrameVtbl,
}

static FRAME_VTBL: FrameVtbl = FrameVtbl {
    base: UnknownVtbl { query_interface: frame_query, add_ref: frame_ref, release: frame_ref },
    get_window_context: frame_context,
    translate_accelerator: frame_accelerator,
};
static FRAME: Frame = Frame { vtbl: &FRAME_VTBL };

unsafe extern "system" fn frame_query(this: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || riid.is_null() {
        return E_POINTER;
    }
    let iid = &*riid;
    if *iid == IID_IUNKNOWN || *iid == IID_IPREVIEWHANDLERFRAME {
        *out = this;
        S_OK
    } else {
        *out = std::ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn frame_ref(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn frame_context(_this: *mut c_void, info: *mut FrameInfo) -> HRESULT {
    if info.is_null() {
        return E_POINTER;
    }
    *info = FrameInfo { accelerators: 0, count: 0 };
    S_OK
}

/// Esc、Tab、F6、Alt+P 交還給主視窗，其他鍵處理常式自己用
unsafe extern "system" fn frame_accelerator(_this: *mut c_void, msg: *const MSG) -> HRESULT {
    let Some(msg) = msg.as_ref() else { return E_POINTER };
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return S_FALSE;
    }
    let vk = msg.wParam as u32;
    let alt = msg.lParam & (1 << 29) != 0;
    if vk == VK_ESCAPE || vk == VK_TAB || vk == VK_F6 || (alt && vk == u32::from(b'P')) {
        PostMessageW(FRAME_TARGET.load(Ordering::SeqCst), WM_APP_HANDLER_KEY, vk as WPARAM, 0);
        S_OK
    } else {
        S_FALSE
    }
}

// ---------------------------------------------------------------- IStream

#[repr(C)]
struct StreamVtbl {
    base: UnknownVtbl,
    read: unsafe extern "system" fn(*mut c_void, *mut u8, u32, *mut u32) -> HRESULT,
    write: unsafe extern "system" fn(*mut c_void, *const u8, u32, *mut u32) -> HRESULT,
    seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> HRESULT,
    set_size: unsafe extern "system" fn(*mut c_void, u64) -> HRESULT,
    copy_to: unsafe extern "system" fn(*mut c_void, *mut c_void, u64, *mut u64, *mut u64) -> HRESULT,
    commit: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    revert: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    lock_region: unsafe extern "system" fn(*mut c_void, u64, u64, u32) -> HRESULT,
    unlock_region: unsafe extern "system" fn(*mut c_void, u64, u64, u32) -> HRESULT,
    stat: unsafe extern "system" fn(*mut c_void, *mut StatStg, u32) -> HRESULT,
    clone: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

/// STATSTG
#[repr(C)]
struct StatStg {
    name: *mut u16,
    kind: u32,
    size: u64,
    modified: u64,
    created: u64,
    accessed: u64,
    mode: u32,
    locks: u32,
    clsid: GUID,
    state: u32,
    reserved: u32,
}

const STGTY_STREAM: u32 = 2;
const STATFLAG_NONAME: u32 = 1;
const STG_E_ACCESSDENIED: HRESULT = 0x8003_0005_u32 as HRESULT;
const STG_E_INVALIDFUNCTION: HRESULT = 0x8003_0001_u32 as HRESULT;
const STG_E_READFAULT: HRESULT = 0x8003_001E_u32 as HRESULT;

/// 唯讀的 IStream：讀一個本機檔案。開檔時允許別人讀、寫、改名、刪除；
/// [`Loaded`] 收掉時把檔案關掉（處理常式手上還有參考也讀不到了）。
#[repr(C)]
struct Stream {
    vtbl: &'static StreamVtbl,
    refs: AtomicU32,
    file: SharedFile,
    position: Mutex<u64>,
    /// `Stat` 回報的檔名（處理常式靠副檔名認格式）
    name: String,
}

static STREAM_VTBL: StreamVtbl = StreamVtbl {
    base: UnknownVtbl { query_interface: stream_query, add_ref: stream_add_ref, release: stream_release },
    read: stream_read,
    write: stream_write,
    seek: stream_seek,
    set_size: stream_set_size,
    copy_to: stream_copy_to,
    commit: stream_commit,
    revert: stream_revert,
    lock_region: stream_lock_region,
    unlock_region: stream_lock_region,
    stat: stream_stat,
    clone: stream_clone,
};

impl Stream {
    /// 新的串流（參考計數 1）和它用的檔案
    fn open(path: &str) -> Result<(*mut c_void, SharedFile), HRESULT> {
        let file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_ALL).open(paths::to_long_path(path)).map_err(|_| STG_E_ACCESSDENIED)?;
        let file = Arc::new(Mutex::new(Some(file)));
        // 檔名裡的 # 會讓 Edge 的 PDF 預覽讀不到
        let name = paths::file_name(path).replace('#', "_");
        Ok((Stream::boxed(file.clone(), 0, name), file))
    }

    fn boxed(file: SharedFile, position: u64, name: String) -> *mut c_void {
        Box::into_raw(Box::new(Stream { vtbl: &STREAM_VTBL, refs: AtomicU32::new(1), file, position: Mutex::new(position), name })) as *mut c_void
    }

    /// 從目前位置讀滿 `buf`（到結尾為止），回傳讀到的位元組數
    fn fill(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut file = lock(&self.file);
        let Some(f) = file.as_mut() else { return Err(std::io::ErrorKind::NotConnected.into()) };
        let mut position = lock(&self.position);
        f.seek(SeekFrom::Start(*position))?;
        let mut done = 0;
        while done < buf.len() {
            match f.read(&mut buf[done..]) {
                Ok(0) => break,
                Ok(n) => done += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        *position += done as u64;
        Ok(done)
    }

    fn length(&self) -> Option<std::fs::Metadata> {
        lock(&self.file).as_ref().and_then(|f| f.metadata().ok())
    }
}

unsafe fn stream_of<'a>(this: *mut c_void) -> &'a Stream {
    &*(this as *const Stream)
}

unsafe extern "system" fn stream_query(this: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || riid.is_null() {
        return E_POINTER;
    }
    let iid = &*riid;
    if *iid == IID_IUNKNOWN || *iid == IID_ISEQUENTIALSTREAM || *iid == IID_ISTREAM {
        stream_add_ref(this);
        *out = this;
        S_OK
    } else {
        *out = std::ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn stream_add_ref(this: *mut c_void) -> u32 {
    stream_of(this).refs.fetch_add(1, Ordering::SeqCst) + 1
}

unsafe extern "system" fn stream_release(this: *mut c_void) -> u32 {
    let left = stream_of(this).refs.fetch_sub(1, Ordering::SeqCst) - 1;
    if left == 0 {
        drop(Box::from_raw(this as *mut Stream));
    }
    left
}

unsafe extern "system" fn stream_read(this: *mut c_void, out: *mut u8, len: u32, read: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let buf = std::slice::from_raw_parts_mut(out, len as usize);
    let (done, hr) = match stream_of(this).fill(buf) {
        Ok(n) => (n, if n == len as usize { S_OK } else { S_FALSE }),
        Err(_) => (0, STG_E_READFAULT),
    };
    if !read.is_null() {
        *read = done as u32;
    }
    hr
}

unsafe extern "system" fn stream_write(_this: *mut c_void, _data: *const u8, _len: u32, written: *mut u32) -> HRESULT {
    if !written.is_null() {
        *written = 0;
    }
    STG_E_ACCESSDENIED
}

unsafe extern "system" fn stream_seek(this: *mut c_void, offset: i64, origin: u32, new: *mut u64) -> HRESULT {
    let s = stream_of(this);
    let base = match origin {
        0 => 0,
        1 => *lock(&s.position),
        2 => match s.length() {
            Some(m) => m.len(),
            None => return STG_E_READFAULT,
        },
        _ => return STG_E_INVALIDFUNCTION,
    };
    let Some(position) = base.checked_add_signed(offset) else { return STG_E_INVALIDFUNCTION };
    *lock(&s.position) = position;
    if !new.is_null() {
        *new = position;
    }
    S_OK
}

unsafe extern "system" fn stream_set_size(_this: *mut c_void, _size: u64) -> HRESULT {
    STG_E_ACCESSDENIED
}

/// 有些處理常式先整個複製到暫存檔
unsafe extern "system" fn stream_copy_to(this: *mut c_void, target: *mut c_void, count: u64, read: *mut u64, written: *mut u64) -> HRESULT {
    if target.is_null() {
        return E_POINTER;
    }
    let s = stream_of(this);
    let write = vtbl::<StreamVtbl>(target).write;
    let mut buf = vec![0u8; 256 * 1024];
    let (mut total_read, mut total_written) = (0u64, 0u64);
    let mut hr = S_OK;
    while total_read < count {
        let want = (count - total_read).min(buf.len() as u64) as usize;
        let n = match s.fill(&mut buf[..want]) {
            Ok(n) => n,
            Err(_) => {
                hr = STG_E_READFAULT;
                break;
            }
        };
        if n == 0 {
            break;
        }
        total_read += n as u64;
        let mut done = 0u32;
        let result = write(target, buf.as_ptr(), n as u32, &mut done);
        total_written += u64::from(done);
        if result < 0 {
            hr = result;
            break;
        }
    }
    if !read.is_null() {
        *read = total_read;
    }
    if !written.is_null() {
        *written = total_written;
    }
    hr
}

unsafe extern "system" fn stream_commit(_this: *mut c_void, _flags: u32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn stream_revert(_this: *mut c_void) -> HRESULT {
    S_OK
}

unsafe extern "system" fn stream_lock_region(_this: *mut c_void, _offset: u64, _len: u64, _kind: u32) -> HRESULT {
    STG_E_INVALIDFUNCTION
}

unsafe extern "system" fn stream_stat(this: *mut c_void, out: *mut StatStg, flags: u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let s = stream_of(this);
    let Some(meta) = s.length() else { return STG_E_READFAULT };
    let mut name = std::ptr::null_mut();
    if flags & STATFLAG_NONAME == 0 {
        let w = wide(&s.name);
        name = CoTaskMemAlloc(w.len() * 2) as *mut u16;
        if !name.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), name, w.len());
        }
    }
    *out = StatStg {
        name,
        kind: STGTY_STREAM,
        size: meta.len(),
        modified: meta.last_write_time(),
        created: meta.creation_time(),
        accessed: meta.last_access_time(),
        mode: STGM_READ,
        locks: 0,
        clsid: GUID::from_u128(0),
        state: 0,
        reserved: 0,
    };
    S_OK
}

unsafe extern "system" fn stream_clone(this: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let s = stream_of(this);
    *out = Stream::boxed(s.file.clone(), *lock(&s.position), s.name.clone());
    S_OK
}
