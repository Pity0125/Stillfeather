//! 每個檔案各自的圖示（捷徑、程式、圖示檔…，哪些類型與快取的鍵見 `feather_core::fileicons`）。
//!
//! - 清單要畫某一列時（LVN_GETDISPINFO，只有畫面上看得到的列）：已經取到就用它，還沒有就先顯示副檔名的
//!   圖示，並把這個檔案排進背景佇列。和縮圖（thumbs.rs）一樣是有上限的工作執行緒（最多兩個）、
//!   最後要求的先做（捲動後新出現的列優先）、換資料夾或分頁時丟掉還沒做的要求、收到結果後合併重畫。
//! - 工作執行緒用檔案的完整路徑呼叫 SHGetFileInfo（Windows 建議在背景執行緒呼叫）：捷徑會依它指定的
//!   圖示或目標程式的圖示，捷徑類加上 SHGFI_LINKOVERLAY 保留捷徑箭頭。捷徑指向離線的網路位置時，
//!   等待的只是那個工作執行緒，介面照常。
//! - 結果回到主執行緒後加進清單的影像清單（`Icons::add_file_icon`），以檔案為鍵記住索引。清單是虛擬清單，
//!   每次畫都會重新問圖示：重畫時依檔案找索引，排序、捲動或換了資料夾都不會畫到別的列上。
//! - 圖示上的標記（覆蓋圖示、NTFS 加密，見 `feather_core::fileicons::Badges`）也在這裡查：另一組工作執行緒，
//!   第三方的覆蓋圖示處理程式很慢時不拖住圖示。清單畫完一列後把標記畫在圖示上（`Icons::draw_marks`）。

use super::icons::Icons;
use super::sys::*;
use feather_core::entry::Entry;
use feather_core::fileicons::{self, BadgeCache, Badges};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

/// 工作執行緒取到一個圖示（lParam 是 `Box<Done>`）
pub const WM_APP_FILE_ICON: u32 = WM_APP + 17;
/// 收到圖示後合併重畫清單
pub const TIMER_REDRAW: usize = 17;
/// 系統沒給圖示的副檔名（或資料夾）再試一次（見 Icons::retry_in）
pub const TIMER_RETRY: usize = 31;
const REDRAW_MS: u32 = 60;
/// 同時最多幾個工作執行緒
const WORKERS: usize = 2;
/// 查標記平常只用一個工作執行緒（查一個檔案很快）；同一個查了這麼久還沒回來（覆蓋圖示處理程式卡住、
/// 離線的網路位置）才再開第二個，讓其他的不必等它
const MARK_STUCK: std::time::Duration = std::time::Duration::from_secs(1);
/// 取不到圖示的記錄太多時整個清掉（之後再遇到會重試一次）
const FAILED_MAX: usize = 20_000;
/// 同時最多排隊幾個標記查詢（超過的下次重畫時再排）
const MARKS_QUEUE_MAX: usize = 512;

struct Request {
    key: String,
    path: String,
    shortcut: bool,
}

/// 查一個檔案的標記
struct MarkRequest {
    id: String,
    path: String,
    stamp: (u64, u64),
    shortcut: bool,
}

enum Job {
    /// 檔案自己的圖示（和它的副檔名）
    Icon(Request, String),
    Mark(MarkRequest),
}

/// 一個要求的結果
pub enum Done {
    /// 小圖示（0 表示取不到；收到的一方負責 DestroyIcon），和大圖示檢視用的系統圖示
    Icon {
        key: String,
        ext: String,
        icon: HICON,
        /// 系統影像清單的索引，高 8 位元是覆蓋圖示（捷徑箭頭，見 icons::sized_system_icon）；取不到是 -1
        system: i32,
    },
    Mark {
        id: String,
        stamp: (u64, u64),
        badges: Badges,
    },
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Job>,
    started: usize,
    busy: usize,
    /// 最近一個工作開始的時間
    since: Option<std::time::Instant>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

#[derive(Default)]
pub struct FileIcons {
    /// 已經排進佇列或正在取的
    pending: HashSet<String>,
    /// 取不到的（同一個檔案不再試）
    failed: HashSet<String>,
    shared: Arc<Shared>,
    redraw_armed: bool,
    retry_armed: bool,
    /// 查過的標記
    marks: BadgeCache,
    marks_pending: HashSet<String>,
    marks_shared: Arc<Shared>,
}

/// 排進佇列；需要時再開一個工作執行緒（每一組最多 [`WORKERS`] 個；查標記的見 [`MARK_STUCK`]）
fn push(shared: &Arc<Shared>, owner: HWND, job: Job) {
    let Ok(mut q) = shared.queue.lock() else { return };
    let mark = matches!(job, Job::Mark(_));
    q.items.push_back(job);
    let idle = q.started - q.busy;
    let stuck = q.busy > 0 && q.since.is_some_and(|t| t.elapsed() >= MARK_STUCK);
    let wanted = !mark || q.started == 0 || stuck;
    if wanted && q.started < WORKERS && q.items.len() > idle {
        q.started += 1;
        let worker = shared.clone();
        std::thread::spawn(move || worker_thread(worker, owner));
    }
    drop(q);
    shared.ready.notify_one();
}

impl FileIcons {
    /// 清單裡這個項目的圖示索引：自己的圖示已經取到就用它；還沒有的話先給副檔名的圖示，並在背景取。
    pub fn index(&mut self, icons: &mut Icons, owner: HWND, e: &Entry) -> i32 {
        if fileicons::wants(e) && !feather_core::paths::is_device_path(&e.dir) {
            let key = fileicons::key(e);
            if let Some(i) = icons.file_icon(&key) {
                return i;
            }
            if icons.file_icon_count() < fileicons::MAX_FILE_ICONS && !self.pending.contains(&key) && !self.failed.contains(&key) {
                let ext = e.extension();
                let shortcut = fileicons::is_shortcut(&ext);
                self.pending.insert(key.clone());
                push(&self.shared, owner, Job::Icon(Request { key, path: e.full_path(), shortcut }, ext));
            }
        }
        let index = icons.index_for(e);
        // 系統這次沒給圖示：過一會兒重畫，再問一次
        if index < 0 && !self.retry_armed {
            if let Some(ms) = icons.retry_in() {
                self.retry_armed = true;
                unsafe {
                    SetTimer(owner, TIMER_RETRY, ms, std::ptr::null());
                }
            }
        }
        index
    }

    /// 重試的時間到了
    pub fn retry_due(&mut self, owner: HWND) {
        self.retry_armed = false;
        unsafe {
            KillTimer(owner, TIMER_RETRY);
        }
    }

    /// 這個項目圖示上的標記（還沒查到是空的）。沒查過、改過或清單重新讀取過的，在背景查；
    /// 結果和原本不同時重畫清單。呼叫的人先排除不該查的（手機、網路清單、資源回收筒）。
    pub fn marks(&mut self, owner: HWND, e: &Entry) -> Badges {
        let path = e.full_path();
        let id = path.to_lowercase();
        let stamp = (e.modified, e.size);
        let (known, stale) = self.marks.lookup(&id, stamp);
        if stale && self.marks_pending.len() < MARKS_QUEUE_MAX && !self.marks_pending.contains(&id) {
            self.marks_pending.insert(id.clone());
            let shortcut = !e.is_dir && fileicons::is_shortcut(&e.extension());
            push(&self.marks_shared, owner, Job::Mark(MarkRequest { id, path, stamp, shortcut }));
        }
        known.unwrap_or_default()
    }

    /// Windows 通知這個路徑有變（加密軟體、同步軟體改了標記也會發）：下次畫到時重查。回傳要不要重畫清單
    pub fn touch_mark(&mut self, path: &str) -> bool {
        self.marks.touch(&path.to_lowercase(), unsafe { GetTickCount64() })
    }

    /// 清單重新讀取：畫到的標記都重查一次（舊的照樣先畫著）
    pub fn refresh_marks(&mut self) {
        self.marks.refresh_all();
    }

    /// 換資料夾、分頁或開始搜尋：丟掉還沒開始取的（正在取的照樣收下）
    pub fn forget_queue(&mut self) {
        if let Ok(mut q) = self.shared.queue.lock() {
            for job in q.items.drain(..) {
                if let Job::Icon(r, _) = job {
                    self.pending.remove(&r.key);
                }
            }
        }
        if let Ok(mut q) = self.marks_shared.queue.lock() {
            for job in q.items.drain(..) {
                if let Job::Mark(m) = job {
                    self.marks_pending.remove(&m.id);
                }
            }
        }
    }

    /// 工作執行緒有結果了：圖示加進影像清單、標記記下來，稍後合併重畫清單
    pub fn on_result(&mut self, owner: HWND, done: Done, icons: &mut Icons) {
        match done {
            Done::Icon { key, ext, icon, system } => {
                self.pending.remove(&key);
                let added = icon != 0 && icons.add_file_icon(&key, &ext, icon, system).is_some();
                if icon != 0 {
                    unsafe {
                        DestroyIcon(icon);
                    }
                }
                if !added {
                    if self.failed.len() >= FAILED_MAX {
                        self.failed.clear();
                    }
                    self.failed.insert(key);
                    return;
                }
            }
            Done::Mark { id, stamp, badges } => {
                self.marks_pending.remove(&id);
                if !self.marks.record(id, stamp, badges, unsafe { GetTickCount64() }) {
                    return;
                }
            }
        }
        if !self.redraw_armed {
            self.redraw_armed = true;
            unsafe {
                SetTimer(owner, TIMER_REDRAW, REDRAW_MS, std::ptr::null());
            }
        }
    }

    /// 合併重畫的計時到了（之後由呼叫的人重畫清單）
    pub fn redraw_due(&mut self, owner: HWND) {
        self.redraw_armed = false;
        unsafe {
            KillTimer(owner, TIMER_REDRAW);
        }
    }
}

fn worker_thread(shared: Arc<Shared>, owner: HWND) {
    // 捷徑、網址捷徑等的圖示處理程式是 COM 物件
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    loop {
        let job = {
            let Ok(mut q) = shared.queue.lock() else { return };
            loop {
                // 最後要求的先做：捲動後新出現的列優先
                if let Some(job) = q.items.pop_back() {
                    q.busy += 1;
                    q.since = Some(std::time::Instant::now());
                    break job;
                }
                let Ok(g) = shared.ready.wait(q) else { return };
                q = g;
            }
        };
        let done = match job {
            Job::Icon(req, ext) => {
                let (icon, system) = unsafe { load(&req) };
                Done::Icon { key: req.key, ext, icon, system }
            }
            Job::Mark(m) => Done::Mark { badges: unsafe { load_marks(&m) }, id: m.id, stamp: m.stamp },
        };
        if let Ok(mut q) = shared.queue.lock() {
            q.busy -= 1;
        }
        let done = Box::into_raw(Box::new(done));
        if unsafe { PostMessageW(owner, WM_APP_FILE_ICON, 0, done as LPARAM) } == 0 {
            // 主視窗已經關了
            if let Done::Icon { icon, .. } = *unsafe { Box::from_raw(done) } {
                if icon != 0 {
                    unsafe {
                        DestroyIcon(icon);
                    }
                }
            }
        }
    }
}

/// 這個檔案的標記：NTFS 加密屬性，和 Windows 給的覆蓋圖示編號（加密軟體、同步軟體用它標記檔案）
unsafe fn load_marks(m: &MarkRequest) -> Badges {
    let encrypted = super::fs::attributes(&m.path).is_some_and(|a| a & FILE_ATTRIBUTE_ENCRYPTED != 0);
    let path = super::util::wide(&m.path);
    let mut info: SHFILEINFOW = std::mem::zeroed();
    // 要覆蓋圖示的編號一定得同時要圖示
    let flags = SHGFI_ICON | SHGFI_SMALLICON | SHGFI_SYSICONINDEX | SHGFI_ADDOVERLAYS | SHGFI_OVERLAYINDEX;
    let mut overlay = 0;
    if SHGetFileInfoW(path.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, flags) != 0 {
        if info.hIcon != 0 {
            DestroyIcon(info.hIcon);
        }
        overlay = ((info.iIcon as u32) >> 24) as i32;
    }
    // 捷徑的箭頭本來就在它自己的圖示上
    if m.shortcut && overlay == SHGetIconOverlayIndexW(std::ptr::null(), IDO_SHGIOI_LINK) {
        overlay = 0;
    }
    Badges { overlay: if (1..=15).contains(&overlay) { overlay as u8 } else { 0 }, encrypted }
}

/// 用完整路徑向 Windows 取這個檔案的小圖示（捷徑類加上捷徑箭頭）和它在系統影像清單的位置（[`Done::system`]）。
/// 取不到時回傳 (0, -1)。
unsafe fn load(req: &Request) -> (HICON, i32) {
    // 殼層的函式不接受 \\?\ 開頭的延伸路徑：用原本的路徑（太長取不到時就維持副檔名的圖示）
    let path = super::util::wide(&req.path);
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let flags = SHGFI_ICON | SHGFI_SMALLICON | SHGFI_SYSICONINDEX | if req.shortcut { SHGFI_LINKOVERLAY } else { 0 };
    if SHGetFileInfoW(path.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, flags) == 0 {
        return (0, -1);
    }
    let overlay = if req.shortcut { SHGetIconOverlayIndexW(std::ptr::null(), IDO_SHGIOI_LINK) } else { 0 };
    let system = if info.iIcon < 0 { -1 } else { (info.iIcon & 0x00FF_FFFF) | (overlay.clamp(0, 15) << 24) };
    (info.hIcon, system)
}
