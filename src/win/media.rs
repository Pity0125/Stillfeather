//! 圖片、影片與音樂的屬性欄（拍攝日期、尺寸、長度；哪些檔案、顯示格式與傳輸格式見 `feather_core::media`）。
//!
//! - 屬性在子程序讀（本程式以 `--media-worker` 執行），用 Windows 的屬性系統（`SHGetPropertyStoreFromParsingName`），
//!   和檔案總管的「拍攝日期」「尺寸」「長度」欄是同一份資料。第三方的屬性處理程式當掉或卡住時只有子程序結束；
//!   一個檔案超過 10 秒沒回答就結束那個子程序，那個檔案當成沒有資料。子程序以較低的優先順序執行，閒置一分鐘就結束。
//!   雲端尚未下載的檔案只取不必開檔就有的屬性（`GPS_FASTPROPERTIESONLY`），不觸發下載。
//! - 主程式：顯示屬性欄（相片資料夾，或依這些欄位排序）時，把分頁裡還沒有資料的檔案依清單順序排進佇列，
//!   用背景讀取圖示的方式慢慢補上；結果放進快取（以路徑、修改時間與大小為鍵，自動重新整理不必重讀），
//!   每 150 毫秒合併一次：補進分頁的項目、依屬性欄排序時重新排序、重畫清單。換資料夾或分頁時丟掉還沒做的要求。
//! - 搜尋的 `taken:` 條件在搜尋執行緒裡用 [`Reader`] 讀（同樣在子程序），符合的結果直接帶著屬性。

use super::preview::{ComObject, PropertyStoreVtbl, FMTID_IMAGE, FMTID_MEDIA, FMTID_VIDEO, IID_IPROPERTYSTORE};
use super::sys::*;
use super::util::*;
use feather_core::entry::Entry;
use feather_core::media::{self, Media};
use feather_core::paths;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

/// 工作執行緒讀完一個檔案（lParam 是 `Box<Done>`）
pub const WM_APP_MEDIA: u32 = WM_APP + 20;
/// 收到結果後合併更新
pub const TIMER_MERGE: usize = 20;
const MERGE_MS: u32 = 150;
/// 一個檔案最多等多久
const TIMEOUT: Duration = Duration::from_secs(10);
/// 閒置多久就結束工作程序
const IDLE: Duration = Duration::from_secs(60);
/// 快取超過這麼多項時整個清掉（之後需要時再讀）
const CACHE_MAX: usize = 300_000;

/// System.Photo.DateTaken
const FMTID_PHOTO_DATE_TAKEN: GUID = GUID::from_u128(0x14b81da1_0135_4d31_96d9_6cbfc9671a99);
const PID_PHOTO_DATE_TAKEN: u32 = 36867;
/// System.Media.DateEncoded（影片的「媒體建立日期」：手機與相機拍的影片沒有 DateTaken）
const FMTID_MEDIA_DATE_ENCODED: GUID = GUID::from_u128(0x2e4b640d_5019_46d8_8881_55414cc5caa0);
const PID_MEDIA_DATE_ENCODED: u32 = 100;
const VT_FILETIME: u16 = 64;
/// GETPROPERTYSTOREFLAGS：只取不必開檔就有的屬性
const GPS_FASTPROPERTIESONLY: u32 = 0x8;

/// 快取的鍵：小寫的完整路徑；值記下讀的時候的修改時間與大小（檔案改過就重讀）
type Key = String;

fn key_of(e: &Entry) -> Key {
    e.full_path().to_lowercase()
}

struct Request {
    key: Key,
    path: String,
    stamp: (u64, u64),
}

/// 一個檔案的結果
pub struct Done {
    key: Key,
    stamp: (u64, u64),
    media: Media,
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Request>,
    started: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

#[derive(Default)]
pub struct Loader {
    cache: HashMap<Key, ((u64, u64), Arc<Media>)>,
    /// 已經排進佇列或正在讀的
    pending: HashSet<Key>,
    shared: Arc<Shared>,
    armed: bool,
}

impl Loader {
    /// 快取裡這個項目的屬性（檔案改過就不算）
    pub fn lookup(&self, e: &Entry) -> Option<Arc<Media>> {
        let (stamp, m) = self.cache.get(&key_of(e))?;
        (*stamp == (e.modified, e.size)).then(|| m.clone())
    }

    /// 把這些項目裡還沒有屬性、也還沒排進佇列的依序排進去。還沒開始做的舊要求先丟掉
    /// （換資料夾或分頁時，舊資料夾的就不讀了；正在讀的照樣收下）
    pub fn request<'a>(&mut self, owner: HWND, entries: impl Iterator<Item = &'a Entry>) {
        let Ok(mut q) = self.shared.queue.lock() else { return };
        for r in q.items.drain(..) {
            self.pending.remove(&r.key);
        }
        for e in entries {
            if e.media.is_some() || !media::wants(e) {
                continue;
            }
            let key = key_of(e);
            if self.pending.contains(&key) {
                continue;
            }
            self.pending.insert(key.clone());
            q.items.push_back(Request { key, path: e.full_path(), stamp: (e.modified, e.size) });
        }
        if !q.items.is_empty() && !q.started {
            q.started = true;
            let shared = self.shared.clone();
            std::thread::spawn(move || worker_thread(shared, owner));
        }
        drop(q);
        self.shared.ready.notify_one();
    }

    /// 工作執行緒讀完一個檔案：放進快取，稍後合併更新
    pub fn on_result(&mut self, owner: HWND, done: Done) {
        self.pending.remove(&done.key);
        if self.cache.len() >= CACHE_MAX {
            self.cache.clear();
        }
        self.cache.insert(done.key, (done.stamp, Arc::new(done.media)));
        if !self.armed {
            self.armed = true;
            unsafe {
                SetTimer(owner, TIMER_MERGE, MERGE_MS, std::ptr::null());
            }
        }
    }

    /// 合併更新的計時到了（之後由呼叫的人把結果補進分頁）
    pub fn merge_due(&mut self, owner: HWND) {
        self.armed = false;
        unsafe {
            KillTimer(owner, TIMER_MERGE);
        }
    }

    /// 把快取裡有的屬性補進項目；回傳補了幾個
    pub fn fill(&self, entries: &mut [Entry]) -> usize {
        let mut n = 0;
        for e in entries.iter_mut() {
            if e.media.is_none() && media::wants(e) {
                if let Some(m) = self.lookup(e) {
                    e.media = Some(m);
                    n += 1;
                }
            }
        }
        n
    }
}

// ---------------------------------------------------------------- 工作執行緒（主程式裡，管理子程序）

fn worker_thread(shared: Arc<Shared>, owner: HWND) {
    let mut reader = Reader::default();
    loop {
        let req = {
            let Ok(mut q) = shared.queue.lock() else { return };
            loop {
                if let Some(r) = q.items.pop_front() {
                    break r;
                }
                let Ok((g, wait)) = shared.ready.wait_timeout(q, IDLE) else { return };
                q = g;
                if wait.timed_out() && q.items.is_empty() {
                    // 閒置太久：結束子程序（下一個要求再開）
                    reader = Reader::default();
                }
            }
        };
        let media = reader.read(&req.path);
        let done = Box::into_raw(Box::new(Done { key: req.key, stamp: req.stamp, media }));
        if unsafe { PostMessageW(owner, WM_APP_MEDIA, 0, done as LPARAM) } == 0 {
            // 主視窗已經關了
            drop(unsafe { Box::from_raw(done) });
            if let Ok(mut q) = shared.queue.lock() {
                q.started = false;
            }
            return;
        }
    }
}

/// 從工作執行緒的訊息取回結果
pub unsafe fn take_done(lparam: LPARAM) -> Option<Box<Done>> {
    (lparam != 0).then(|| Box::from_raw(lparam as *mut Done))
}

/// 用子程序讀屬性（主程式的工作執行緒與搜尋執行緒都用）。子程序當掉或卡住時結束它，那個檔案當成沒有資料，
/// 下一個檔案再開新的子程序。
#[derive(Default)]
pub struct Reader {
    child: Option<WorkerChild>,
    next_id: u64,
    /// 連續失敗的次數：一直失敗（例如這台電腦開不了子程序）就不再試
    failures: u32,
}

impl Reader {
    pub fn read(&mut self, path: &str) -> Media {
        if self.failures >= 5 {
            return Media::default();
        }
        if self.child.is_none() {
            match WorkerChild::start() {
                Ok(c) => self.child = Some(c),
                Err(_) => {
                    self.failures += 1;
                    return Media::default();
                }
            }
        }
        let Some(c) = self.child.as_mut() else { return Media::default() };
        self.next_id += 1;
        match c.ask(self.next_id, path) {
            Ok(m) => {
                self.failures = 0;
                m
            }
            Err(()) => {
                self.child = None;
                self.failures += 1;
                Media::default()
            }
        }
    }
}

struct WorkerChild {
    process: Child,
    stdin: ChildStdin,
    replies: mpsc::Receiver<(u64, Media)>,
}

impl WorkerChild {
    fn start() -> std::io::Result<WorkerChild> {
        let exe = std::env::current_exe()?;
        let mut cmd = Command::new(exe);
        cmd.arg(media::WORKER_ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut process = cmd.spawn()?;
        let (Some(stdin), Some(stdout)) = (process.stdin.take(), process.stdout.take()) else {
            let _ = process.kill();
            let _ = process.wait();
            return Err(std::io::Error::other("無法連接屬性工作程序"));
        };
        let (tx, replies) = mpsc::channel();
        std::thread::spawn(move || {
            let out = std::io::BufReader::new(stdout);
            for line in out.lines() {
                let Ok(line) = line else { return };
                let Some(reply) = media::parse_reply(&line) else { return };
                if tx.send(reply).is_err() {
                    return;
                }
            }
        });
        Ok(WorkerChild { process, stdin, replies })
    }

    /// Err：子程序不能再用
    fn ask(&mut self, id: u64, path: &str) -> Result<Media, ()> {
        let Some(line) = media::encode_request(id, path) else { return Ok(Media::default()) };
        self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).map_err(|_| ())?;
        loop {
            match self.replies.recv_timeout(TIMEOUT) {
                Ok((rid, m)) if rid == id => return Ok(m),
                // 之前逾時的要求晚到的回答
                Ok(_) => continue,
                Err(_) => return Err(()),
            }
        }
    }
}

impl Drop for WorkerChild {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

// ---------------------------------------------------------------- 工作程序（--media-worker）

/// 子程序入口：從標準輸入一行一個要求，每個要求回答一行
pub fn worker_main() -> i32 {
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        // 目前程序的虛擬代號（GetCurrentProcess 的回傳值）
        SetPriorityClass(-1, BELOW_NORMAL_PRIORITY_CLASS);
    }
    let stdin = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    for line in stdin.lines() {
        let Ok(line) = line else { break };
        let Some((id, path)) = media::parse_request(&line) else { continue };
        let m = unsafe { read_properties(path) };
        if out.write_all(media::encode_reply(id, &m).as_bytes()).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
    0
}

unsafe fn read_properties(path: &str) -> Media {
    let w = wide(path);
    let attrs = GetFileAttributesW(w.as_ptr());
    if attrs != INVALID_FILE_ATTRIBUTES && attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Media::default();
    }
    // 雲端尚未下載的檔案：只取不必開檔就有的屬性，不觸發下載
    let cloud = attrs != INVALID_FILE_ATTRIBUTES && attrs & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0;
    let flags = if cloud { GPS_FASTPROPERTIESONLY } else { 0 };
    let mut obj: *mut std::ffi::c_void = std::ptr::null_mut();
    if SHGetPropertyStoreFromParsingName(w.as_ptr(), std::ptr::null_mut(), flags, &IID_IPROPERTYSTORE, &mut obj) < 0 || obj.is_null() {
        return Media::default();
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
            // FILETIME 的低、高 32 位元依序排列，合起來就是 64 位元的值
            VT_UI8 | VT_FILETIME => pv.data[0],
            _ => 0,
        };
        PropVariantClear(&mut pv);
        v
    };
    let ext = paths::extension_lower(path);
    let mut m = Media::default();
    if !media::is_audio_ext(&ext) {
        m.taken = get(FMTID_PHOTO_DATE_TAKEN, PID_PHOTO_DATE_TAKEN);
        if m.taken == 0 && feather_core::thumbs::is_video_ext(&ext) {
            m.taken = get(FMTID_MEDIA_DATE_ENCODED, PID_MEDIA_DATE_ENCODED);
        }
        m.width = get(FMTID_IMAGE, 3) as u32;
        m.height = get(FMTID_IMAGE, 4) as u32;
        if m.width == 0 || m.height == 0 {
            m.width = get(FMTID_VIDEO, 3) as u32;
            m.height = get(FMTID_VIDEO, 4) as u32;
        }
    }
    if media::is_av_ext(&ext) {
        m.duration = get(FMTID_MEDIA, 3);
    }
    (vt.release)(obj);
    m
}
