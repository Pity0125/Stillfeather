//! 清單「大小」欄的資料夾大小：背景執行緒與佇列。要算哪些、走訪、快取與欄位文字見 `feather_core::foldersize`；
//! 主視窗決定要算哪些、取消與重畫見 app/sizecol.rs。
//!
//! - 最多兩個背景執行緒，開在背景模式（CPU、磁碟讓給前景）；一個資料夾算超過一秒就讓給後面的，閒置一分鐘就結束。
//! - 選取資料夾時狀態列在自己的執行緒（一般優先順序）算，和清單共用結果。
//! - 改名、搬移、刪除之前先取消和來源有關的計算，等執行緒放開資料夾（最多 0.5 秒）：裡面開著資料夾時
//!   Windows 會拒絕改名。
//! - 走訪時不握著佇列的鎖，介面不會被低優先順序的執行緒卡住。

use super::app::{self, WorkerMsg};
use super::fs;
use super::sys::*;
use feather_core::foldersize::{self as core, Affected, FolderSize, Job, Scheduler, Step, Want};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// 停下來後決定要算哪些（見 App::scan_folder_sizes）
pub const TIMER_SCAN: usize = 23;
/// 合併重畫算好的大小
pub const TIMER_MERGE: usize = 24;

/// 閒置多久就結束執行緒
const IDLE: Duration = Duration::from_secs(60);
/// 改名、搬移、刪除前最多等多久讓背景放開資料夾
const STOP_WAIT: Duration = Duration::from_millis(500);
/// 選取停這麼久狀態列才開始算（按住方向鍵經過的資料夾不會每個都算）
const STATUS_DELAY: Duration = Duration::from_millis(200);

/// 算完一個資料夾（交給主視窗）
pub struct Done {
    pub key: String,
    pub size: FolderSize,
    /// 開始算時清單上的修改時間
    pub modified: u64,
    /// 算完之後又被取消（改名等）就不用這個結果
    pub cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    sched: Scheduler,
    workers: usize,
    idle: usize,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// 有新的要算、或一個計算結束了
    changed: Condvar,
}

/// 背景計算的佇列（複製的是同一個）
#[derive(Clone, Default)]
pub struct Queue(Arc<Shared>);

impl Queue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_wanted(&self, wants: &[Want]) {
        self.change(|s| s.set_wanted(wants));
    }

    /// 全部取消（狀態列自己的除外）
    pub fn clear(&self) {
        self.change(Scheduler::clear);
    }

    /// 檔案作業進行中：和 `sources` 有關的先不算
    pub fn block(&self, sources: Affected) {
        self.change(|s| s.block(sources));
    }

    pub fn unblock(&self) {
        self.change(Scheduler::unblock);
    }

    /// 拖放中不開始新的
    pub fn pause(&self) {
        self.change(Scheduler::pause);
    }

    pub fn resume(&self) {
        self.change(Scheduler::resume);
    }

    /// 結果送到主視窗了
    pub fn delivered(&self, key: &str) {
        self.change(|s| s.delivered(key));
    }

    /// 現在不要開始算 `key`（拖放中、或和進行中的檔案作業有關）
    pub fn holding(&self, key: &str) -> bool {
        self.lock().sched.holding(key)
    }

    /// 改過了：和 `changed` 有關、算到一半的取消（不用等）
    pub fn cancel(&self, changed: &Affected) {
        self.change(|s| s.stop(changed));
    }

    /// 改名、搬移、刪除之前：取消和 `changed` 有關的計算，等它們放開資料夾（最多 [`STOP_WAIT`]）
    pub fn stop(&self, changed: &Affected) {
        let mut st = self.lock();
        st.sched.stop(changed);
        let deadline = Instant::now() + STOP_WAIT;
        while st.sched.busy_with(changed) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            st = self.0.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// 狀態列選取的資料夾：在自己的執行緒用一般優先順序算。回傳取消用的旗標
    pub fn start_status(&self, key: String, path: String, modified: u64) -> Arc<AtomicBool> {
        let cancel = self.lock().sched.status_started(&key, modified);
        let (queue, flag) = (self.clone(), cancel.clone());
        std::thread::spawn(move || {
            let start = Instant::now() + STATUS_DELAY;
            while Instant::now() < start && !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let size = fs::folder_size(&path, &flag);
            let deliver = queue.lock().sched.finished(&flag);
            queue.0.changed.notify_all();
            if let (Some(size), Some(modified)) = (size, deliver) {
                app::post(WorkerMsg::FolderSize(Done { key, size, modified, cancel: flag }));
            }
        });
        cancel
    }

    fn change(&self, f: impl FnOnce(&mut Scheduler)) {
        let mut st = self.lock();
        f(&mut st.sched);
        self.kick(st);
    }

    /// 需要時開執行緒（最多 [`core::WORKERS`] 個），並叫醒閒著的
    fn kick(&self, mut st: MutexGuard<'_, State>) {
        let more = st.sched.waiting().saturating_sub(st.idle).min(core::WORKERS.saturating_sub(st.workers));
        for _ in 0..more {
            st.workers += 1;
            let queue = self.clone();
            std::thread::spawn(move || queue.work());
        }
        drop(st);
        self.0.changed.notify_all();
    }

    fn work(self) {
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
        while let Some(job) = self.next_job() {
            self.run(job);
        }
    }

    /// 等下一個要算的；閒置超過 [`IDLE`] 回傳 None（執行緒結束）
    fn next_job(&self) -> Option<Job> {
        let since = Instant::now();
        let mut st = self.lock();
        loop {
            if let Some(job) = st.sched.take() {
                return Some(job);
            }
            let left = IDLE.saturating_sub(since.elapsed());
            if left.is_zero() {
                st.workers -= 1;
                return None;
            }
            st.idle += 1;
            st = self.0.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
            st.idle -= 1;
        }
    }

    /// 算一輪：完成、取消，或超過一秒讓給後面的
    fn run(&self, mut job: Job) {
        let started = Instant::now();
        let walk = job.walk.get_or_insert_with(|| fs::folder_walk(&job.path));
        let step = walk.run(&mut fs::DirLister, &job.cancel, Some(core::SLICE), &mut || started.elapsed());
        let mut st = self.lock();
        let done = match step {
            Step::Yield => {
                st.sched.yielded(job);
                None
            }
            Step::Done(size) => st.sched.finished(&job.cancel).map(|modified| Done { key: job.key, size, modified, cancel: job.cancel }),
            Step::Cancelled => {
                st.sched.finished(&job.cancel);
                None
            }
        };
        drop(st);
        self.0.changed.notify_all();
        if let Some(done) = done {
            app::post(WorkerMsg::FolderSize(done));
        }
    }
}
