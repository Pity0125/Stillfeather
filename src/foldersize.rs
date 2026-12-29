//! 清單「大小」欄的資料夾大小（背景執行緒見 win/foldersize.rs）。
//!
//! 這裡是和平台無關的部分：走訪資料夾（可以取消、算到一半讓給別的、之後接著算）、欄位與狀態列的文字、
//! 什麼時候重算、結果的快取（改名後搬移、檔案作業後標記）、要算哪些與先後順序。

use crate::format::{format_size, group_digits};
use crate::paths;
use crate::thumbs::Cache;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// 最多看幾個項目（很大的資料夾，例如整個磁碟，算不完也沒關係）
pub const ITEM_LIMIT: u64 = 400_000;
/// 最多算多久（只計真正在算的時間，讓給別人時不算）
pub const TIME_LIMIT: Duration = Duration::from_secs(20);
/// 一個資料夾算超過這麼久，有別的在等就讓給它們
pub const SLICE: Duration = Duration::from_secs(1);
/// 最多幾個背景執行緒
pub const WORKERS: usize = 2;
/// 最多記住幾個資料夾的結果，滿了丟掉最久沒用的
pub const CACHE_ITEMS: usize = 2000;
/// 開資料夾、捲動停下這麼久才決定要算哪些
pub const DEBOUNCE_MS: u32 = 200;
/// 決定要算之後這麼久還沒好才寫「計算中」（加上 [`DEBOUNCE_MS`] 是列出來後 0.3 秒），免得整排閃一下
pub const SIZING_AFTER_MS: u64 = 100;
/// 算好的結果合併重畫的間隔
pub const MERGE_MS: u32 = 100;
/// 資料夾的修改時間變了：同一個資料夾最多這麼久重算一次（有程式一直在寫入時不會算個不停）
pub const CHANGED_MS: u64 = 30_000;
/// 重新進入資料夾時，結果超過這麼久就重算
pub const REENTER_MS: u64 = 5 * 60_000;
/// 選取資料夾（狀態列）時，結果超過這麼久就重算
pub const STATUS_MS: u64 = 60_000;

// ------------------------------------------------------------ 結果與文字

/// 資料夾的總大小
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    /// 項目太多或花太久，只算了一部分（實際的大小比 bytes 大）
    pub partial: bool,
    /// 讀不到（或只列出一部分）的資料夾數
    pub unreadable: u64,
}

impl FolderSize {
    /// 整個讀不到：連這個資料夾自己都列不出來
    pub fn all_unreadable(&self) -> bool {
        self.unreadable > 0 && self.files == 0 && self.folders == 0
    }
}

/// 沒算完的大小：不寫小數、往下取整（「120 GB」）
fn floor_size(bytes: u64) -> String {
    match bytes {
        b if b < 1 << 10 => format!("{b} B"),
        b if b < 1 << 20 => format!("{} KB", group_digits(b >> 10)),
        b if b < 1 << 30 => format!("{} MB", group_digits(b >> 20)),
        b => format!("{} GB", group_digits(b >> 30)),
    }
}

/// 清單「大小」欄的字。`size` 是算好的結果（重算中的是舊數字）；沒有結果時，
/// `sizing` 表示排隊中或正在算、已經等了一下。
pub fn cell_text(size: Option<&FolderSize>, sizing: bool) -> String {
    match size {
        Some(s) if s.all_unreadable() => "—".to_string(),
        Some(s) if s.partial => format!("> {}", floor_size(s.bytes)),
        Some(s) => format_size(Some(s.bytes)),
        None if sizing => tr!("計算中", "Sizing…", "サイズを計算中…").to_string(),
        None => "—".to_string(),
    }
}

/// 量清單「大小」欄最小寬度用的字：沒算完、一般大小、計算中各自常見裡最寬的
pub fn widest_cells() -> [String; 3] {
    let cell = |bytes, partial| cell_text(Some(&FolderSize { bytes, partial, ..Default::default() }), false);
    [cell(999 << 30, true), cell((999 << 20) + (943 << 10), false), cell_text(None, true)]
}

/// 狀態列的字：「1.2 GB（3,456 個檔案）」
pub fn status_text(size: &FolderSize) -> String {
    if size.all_unreadable() {
        return tr!("無法讀取內容", "Couldn't read the contents", "内容を読み取れませんでした").to_string();
    }
    let bytes = format_size(Some(size.bytes));
    if size.partial {
        trf!("超過 {}（項目太多，沒有算完）", "Over {} (too many items to finish)", "{} を超えています（項目が多すぎて計算を完了できません）", bytes)
    } else if size.files == 0 && size.folders == 0 {
        tr!("空的資料夾", "Empty folder", "空のフォルダー").to_string()
    } else if size.unreadable > 0 {
        let files = trn!(size.files; "{} 個檔案", "{} file", "{} files", "{} ファイル", group_digits(size.files));
        let folders = trn!(size.unreadable; "{} 個資料夾", "{} folder", "{} folders", "{} 個のフォルダー", group_digits(size.unreadable));
        trf!("{}（{}，有 {}讀不到）", "{} ({}, {} couldn't be read)", "{}（{}、{} 件を読み取れませんでした）", bytes, files, folders)
    } else {
        trn!(size.files; "{}（{} 個檔案）", "{} ({} file)", "{} ({} files)", "{}（{} ファイル）", bytes, group_digits(size.files))
    }
}

// ------------------------------------------------------------ 走訪

/// 列舉到的一項
pub enum Item {
    File { size: u64 },
    /// 子資料夾；`path` 是 None 時不往下走（連結，避免重複計算或繞圈）
    Dir { path: Option<String> },
    /// 雲端尚未同步的子資料夾：不進去（列舉它可能會連上雲端下載），當成讀不到
    CloudDir,
}

/// 列舉一個資料夾（不含 `.`、`..`）的方式；Windows 上見 win/fs.rs
pub trait Lister {
    /// 逐項呼叫 `each`，它回傳 false 就停下來。回傳 false 表示開不了，或列舉到一半出錯。
    /// 回傳時不能還開著這個資料夾。
    fn list(&mut self, dir: &str, each: &mut dyn FnMut(Item) -> bool) -> bool;
}

/// 走訪到一半的狀態
pub struct Walk {
    pending: Vec<String>,
    total: FolderSize,
    seen: u64,
    spent: Duration,
}

/// [`Walk::run`] 的結果
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Done(FolderSize),
    /// 這一輪的時間用完了（沒有開著任何資料夾），之後呼叫 run 接著算
    Yield,
    Cancelled,
}

impl Walk {
    pub fn new(root: &str) -> Walk {
        Walk { pending: vec![root.to_string()], total: FolderSize::default(), seen: 0, spent: Duration::ZERO }
    }

    /// 不用走訪就知道結果：整個讀不到（雲端尚未同步的資料夾本身）
    pub fn unreadable() -> Walk {
        Walk { pending: Vec::new(), total: FolderSize { unreadable: 1, ..Default::default() }, seen: 0, spent: Duration::ZERO }
    }

    /// 一直算到完成或取消；`slice` 有值時，算滿這麼久就在兩個資料夾之間停下來。
    /// `clock` 是遞增的時間（只用它的差）。開每個資料夾前、每 512 個項目檢查一次取消與上限。
    pub fn run(&mut self, lister: &mut dyn Lister, cancel: &AtomicBool, slice: Option<Duration>, clock: &mut dyn FnMut() -> Duration) -> Step {
        let started = clock();
        let spent_before = self.spent;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Step::Cancelled;
            }
            let Some(dir) = self.pending.pop() else {
                return Step::Done(self.total);
            };
            let (total, pending, seen) = (&mut self.total, &mut self.pending, &mut self.seen);
            let mut over = false;
            let listed = lister.list(&dir, &mut |item| {
                *seen += 1;
                match item {
                    Item::File { size } => {
                        total.files += 1;
                        total.bytes += size;
                    }
                    Item::Dir { path } => {
                        total.folders += 1;
                        pending.extend(path);
                    }
                    Item::CloudDir => {
                        total.folders += 1;
                        total.unreadable += 1;
                    }
                }
                if seen.is_multiple_of(512) {
                    if cancel.load(Ordering::Relaxed) {
                        return false;
                    }
                    over = *seen >= ITEM_LIMIT || spent_before + clock().saturating_sub(started) > TIME_LIMIT;
                    return !over;
                }
                true
            });
            if !listed {
                self.total.unreadable += 1;
            }
            if cancel.load(Ordering::Relaxed) {
                return Step::Cancelled;
            }
            let used = clock().saturating_sub(started);
            self.spent = spent_before + used;
            if over || (!self.pending.is_empty() && (self.seen >= ITEM_LIMIT || self.spent > TIME_LIMIT)) {
                self.total.partial = true;
                self.pending = Vec::new();
                return Step::Done(self.total);
            }
            if slice.is_some_and(|s| used >= s) && !self.pending.is_empty() {
                return Step::Yield;
            }
        }
    }
}

// ------------------------------------------------------------ 快取與重算

/// 記住的一筆結果
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub size: FolderSize,
    /// 算好的時間（毫秒，遞增的時鐘）
    pub at: u64,
    /// 當時清單上這個資料夾的修改時間
    pub modified: u64,
    /// 檔案作業或 F5 之後要重算（先留著舊數字）
    pub dirty: bool,
}

/// 畫面上的一個資料夾要不要（重新）算
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Keep,
    Compute,
    /// 剛算過不久又變了：過這麼多毫秒再算
    Later(u64),
}

/// `modified` 是清單上現在的修改時間，`entered` 是這一欄開始顯示這個資料夾清單的時間
pub fn plan(record: Option<&Record>, modified: u64, entered: u64, now: u64) -> Plan {
    let Some(r) = record else { return Plan::Compute };
    if r.dirty || entered.saturating_sub(r.at) > REENTER_MS {
        return Plan::Compute;
    }
    if r.modified != modified {
        let age = now.saturating_sub(r.at);
        return if age >= CHANGED_MS { Plan::Compute } else { Plan::Later(CHANGED_MS - age) };
    }
    Plan::Keep
}

/// 狀態列可以直接用這筆結果（不用重算）
pub fn status_fresh(record: &Record, now: u64) -> bool {
    !record.dirty && now.saturating_sub(record.at) < STATUS_MS
}

/// 一批改動到的路徑。和它們「有關」的資料夾：本身、上層、裡面的；
/// 只是裡面多了或少了東西的資料夾（[`Affected::add_containers`]）只算本身和上層。
#[derive(Clone, Debug, Default)]
pub struct Affected {
    paths: HashSet<String>,
    /// 改動的路徑和它們所有的上層
    ancestors: HashSet<String>,
}

impl Affected {
    pub fn new<S: AsRef<str>>(changed: impl IntoIterator<Item = S>) -> Affected {
        let mut a = Affected::default();
        for p in changed {
            let key = paths::path_key(p.as_ref());
            a.add_ancestors(key.clone());
            a.paths.insert(key);
        }
        a
    }

    /// 這些資料夾裡多了或少了東西（貼上、搬進來的目的地）：它們和上層的大小變了，裡面原有的沒有
    pub fn add_containers<S: AsRef<str>>(&mut self, dirs: impl IntoIterator<Item = S>) {
        for d in dirs {
            self.add_ancestors(paths::path_key(d.as_ref()));
        }
    }

    /// `key` 和它所有的上層
    fn add_ancestors(&mut self, key: String) {
        let mut up = Some(key);
        while let Some(k) = up {
            up = paths::parent(&k);
            if !self.ancestors.insert(k) {
                break;
            }
        }
    }

    /// `key`（[`paths::path_key`]）和改動的路徑有沒有關係
    pub fn touches(&self, key: &str) -> bool {
        // 多數時候什麼都沒改：不必逐層往上找（佇列裡每一個工作都會問一次）
        if self.paths.is_empty() && self.ancestors.is_empty() {
            return false;
        }
        if self.ancestors.contains(key) {
            return true;
        }
        let mut up = Some(key.to_string());
        while let Some(k) = up {
            if self.paths.contains(&k) {
                return true;
            }
            up = paths::parent(&k);
        }
        false
    }

    pub fn is_empty(&self) -> bool {
        self.ancestors.is_empty()
    }

    pub fn extend(&mut self, other: Affected) {
        self.paths.extend(other.paths);
        self.ancestors.extend(other.ancestors);
    }
}

/// 算好的結果（以 [`paths::path_key`] 為鍵）
pub struct Results {
    map: Cache<String, Record>,
}

impl Default for Results {
    fn default() -> Self {
        Results { map: Cache::new(usize::MAX, CACHE_ITEMS) }
    }
}

impl Results {
    /// 取用（標示為最近用過）
    pub fn get(&mut self, key: &str) -> Option<Record> {
        self.map.get(&key.to_string()).copied()
    }

    pub fn put(&mut self, key: String, record: Record) {
        self.map.put(key, record, 0);
    }

    /// 改動到的：保留舊數字，下次看到時重算
    pub fn mark(&mut self, changed: &Affected) {
        for (key, r) in self.map.iter_mut() {
            if changed.touches(key) {
                r.dirty = true;
            }
        }
    }

    /// 按 F5：`dir`（含自己）裡面的都重算
    pub fn mark_under(&mut self, dir: &str) {
        for (key, r) in self.map.iter_mut() {
            if paths::is_same_or_descendant(dir, key) {
                r.dirty = true;
            }
        }
    }

    pub fn mark_all(&mut self) {
        for (_, r) in self.map.iter_mut() {
            r.dirty = true;
        }
    }

    /// 改名成功（`(舊的, 新的)`）：它們和裡面資料夾的結果搬到新的路徑，不用重算。
    /// 先全部取出再放回，名稱互換、接龍也不會蓋掉
    pub fn rename_many(&mut self, pairs: &[(String, String)]) {
        let pairs: Vec<(String, String)> =
            pairs.iter().map(|(old, new)| (paths::path_key(old), paths::path_key(new))).filter(|(old, new)| old != new).collect();
        if pairs.is_empty() {
            return;
        }
        let keys: Vec<String> = self.map.iter_mut().map(|(k, _)| k.clone()).collect();
        let mut moved = Vec::new();
        for k in keys {
            let Some((old, new)) = pairs.iter().find(|(old, _)| paths::is_same_or_descendant(old, &k)) else { continue };
            let target = format!("{new}{}", &k[old.len()..]);
            if let Some(r) = self.map.remove(&k) {
                moved.push((target, r));
            }
        }
        for (k, r) in moved {
            self.map.put(k, r, 0);
        }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.map.len()
    }
}

// ------------------------------------------------------------ 佇列

/// 畫面上看得到、要算的一列
#[derive(Clone, Debug)]
pub struct Want {
    pub key: String,
    pub path: String,
    pub modified: u64,
}

/// 一個資料夾的計算
pub struct Job {
    pub key: String,
    pub path: String,
    /// 清單上的修改時間（記在結果裡）
    pub modified: u64,
    pub walk: Option<Walk>,
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    fn new(w: &Want) -> Job {
        Job { key: w.key.clone(), path: w.path.clone(), modified: w.modified, walk: None, cancel: Arc::new(AtomicBool::new(false)) }
    }
}

struct Running {
    key: String,
    cancel: Arc<AtomicBool>,
    /// 狀態列自己的執行緒（不受畫面捲動影響）
    status: bool,
    modified: u64,
}

/// 要算哪些、先後順序：畫面上的依列出的順序；算超過一秒讓出來的排在還沒開始的後面，輪過一遍再接著算。
/// 和進行中的檔案作業有關的先不算，拖放中不開始新的。
#[derive(Default)]
pub struct Scheduler {
    fresh: VecDeque<Job>,
    parked: VecDeque<Job>,
    running: Vec<Running>,
    /// 算完、結果還沒送到介面執行緒的（不要重新排進去）
    delivering: HashSet<String>,
    blocked: Affected,
    paused: u32,
}

impl Scheduler {
    /// 畫面上要算的資料夾換了（依顯示順序，作用中的那一欄在前）：捲走的拿掉（正在算的取消）
    pub fn set_wanted(&mut self, wants: &[Want]) {
        // 鍵 → 清單上的修改時間（兩欄開著同一個資料夾時用前面那一欄的）。依大小分組時要算的可能上萬個，查表不要整串找
        let mut wanted: HashMap<&str, u64> = HashMap::with_capacity(wants.len());
        for w in wants {
            wanted.entry(w.key.as_str()).or_insert(w.modified);
        }
        for r in &mut self.running {
            if r.status {
                continue;
            }
            match wanted.get(r.key.as_str()) {
                Some(&modified) => r.modified = modified,
                None => r.cancel.store(true, Ordering::Relaxed),
            }
        }
        self.parked.retain(|j| wanted.contains_key(j.key.as_str()));
        let live = self.running.iter().filter(|r| !r.cancel.load(Ordering::Relaxed)).map(|r| &r.key);
        let mut taken: HashSet<String> = live.chain(&self.delivering).cloned().collect();
        for j in &mut self.parked {
            if let Some(&modified) = wanted.get(j.key.as_str()) {
                j.modified = modified;
            }
            taken.insert(j.key.clone());
        }
        self.fresh = wants.iter().filter(|w| taken.insert(w.key.clone())).map(Job::new).collect();
    }

    /// 下一個要算的（沒有、或拖放中是 None），記為正在算
    pub fn take(&mut self) -> Option<Job> {
        if self.paused > 0 {
            return None;
        }
        let blocked = &self.blocked;
        let job = match self.fresh.iter().position(|j| !blocked.touches(&j.key)) {
            Some(i) => self.fresh.remove(i),
            None => {
                let i = self.parked.iter().position(|j| !blocked.touches(&j.key))?;
                self.parked.remove(i)
            }
        }?;
        self.running.push(Running { key: job.key.clone(), cancel: job.cancel.clone(), status: false, modified: job.modified });
        Some(job)
    }

    /// 有幾個可以開始的
    pub fn waiting(&self) -> usize {
        if self.paused > 0 {
            return 0;
        }
        if self.blocked.paths.is_empty() && self.blocked.ancestors.is_empty() {
            return self.fresh.len() + self.parked.len();
        }
        self.fresh.iter().chain(self.parked.iter()).filter(|j| !self.blocked.touches(&j.key)).count()
    }

    /// 現在不要開始算 `key`：拖放中，或它和進行中的檔案作業有關
    pub fn holding(&self, key: &str) -> bool {
        self.paused > 0 || self.blocked.touches(key)
    }

    fn forget_running(&mut self, cancel: &Arc<AtomicBool>) -> Option<Running> {
        let i = self.running.iter().position(|r| Arc::ptr_eq(&r.cancel, cancel))?;
        Some(self.running.swap_remove(i))
    }

    /// 算超過一秒讓出來：排到後面（取消了的丟掉）
    pub fn yielded(&mut self, mut job: Job) {
        let r = self.forget_running(&job.cancel);
        if !job.cancel.load(Ordering::Relaxed) {
            job.modified = r.map_or(job.modified, |r| r.modified);
            self.parked.push_back(job);
        }
    }

    /// 一個計算結束（完成或取消），資料夾已經放開。結果要交給介面執行緒時（沒有取消）回傳清單上
    /// 最新的修改時間；介面執行緒收到後呼叫 [`Scheduler::delivered`]，在那之前不重新排
    pub fn finished(&mut self, cancel: &Arc<AtomicBool>) -> Option<u64> {
        let r = self.forget_running(cancel)?;
        if r.cancel.load(Ordering::Relaxed) {
            return None;
        }
        self.delivering.insert(r.key);
        Some(r.modified)
    }

    /// 結果送到了
    pub fn delivered(&mut self, key: &str) {
        self.delivering.remove(key);
    }

    /// 狀態列要自己算 `key`：佇列裡的拿掉、背景正在算的取消
    pub fn status_started(&mut self, key: &str, modified: u64) -> Arc<AtomicBool> {
        self.fresh.retain(|j| j.key != key);
        self.parked.retain(|j| j.key != key);
        for r in self.running.iter().filter(|r| !r.status && r.key == key) {
            r.cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.running.push(Running { key: key.to_string(), cancel: cancel.clone(), status: true, modified });
        cancel
    }

    /// 改名、搬移、刪除之前：和 `changed` 有關的正在算的取消、排隊的拿掉（之後畫面上還看得到會重新排進來）
    pub fn stop(&mut self, changed: &Affected) {
        for r in &self.running {
            if changed.touches(&r.key) {
                r.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.fresh.retain(|j| !changed.touches(&j.key));
        self.parked.retain(|j| !changed.touches(&j.key));
    }

    /// 和 `changed` 有關、還沒放開的計算（要等它們結束）
    pub fn busy_with(&self, changed: &Affected) -> bool {
        self.running.iter().any(|r| changed.touches(&r.key))
    }

    /// 全部取消（換資料夾、關掉選項、關閉視窗）；狀態列自己的計算由它自己取消
    pub fn clear(&mut self) {
        self.fresh.clear();
        self.parked.clear();
        for r in self.running.iter().filter(|r| !r.status) {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// 檔案作業進行中：和來源有關的先不算
    pub fn block(&mut self, sources: Affected) {
        self.blocked.extend(sources);
    }

    /// 檔案作業都做完了
    pub fn unblock(&mut self) {
        self.blocked = Affected::default();
    }

    pub fn pause(&mut self) {
        self.paused += 1;
    }

    pub fn resume(&mut self) {
        self.paused = self.paused.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_at_a_drive_root_touches_everything_below() {
        assert!(Affected::new(["C:\\"]).touches(&paths::path_key("C:\\a\\b")));
        assert!(!Affected::default().touches("c:\\a"));
    }
    use std::collections::HashMap;

    /// 假的檔案系統：資料夾路徑 → 內容；`broken` 裡的列舉到一半出錯，沒有列在 `dirs` 的開不了
    #[derive(Default)]
    struct Fake {
        dirs: HashMap<String, Vec<(&'static str, u64)>>,
        broken: HashSet<String>,
        listed: Vec<String>,
        /// 每列一個資料夾，假時鐘走幾毫秒
        step_ms: u64,
        now_ms: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl Fake {
        /// 名稱以 / 結尾是子資料夾、@ 是連結、~ 是雲端資料夾；其他是檔案（大小）
        fn add(&mut self, dir: &str, items: &[(&'static str, u64)]) {
            self.dirs.insert(dir.to_string(), items.to_vec());
        }

        fn walk(&mut self, w: &mut Walk, slice: Option<Duration>, cancel: &AtomicBool) -> Step {
            let now = self.now_ms.clone();
            w.run(self, cancel, slice, &mut || Duration::from_millis(now.get()))
        }
    }

    impl Lister for Fake {
        fn list(&mut self, dir: &str, each: &mut dyn FnMut(Item) -> bool) -> bool {
            self.listed.push(dir.to_string());
            self.now_ms.set(self.now_ms.get() + self.step_ms);
            let Some(items) = self.dirs.get(dir) else { return false };
            for (name, size) in items {
                let item = if let Some(n) = name.strip_suffix('/') {
                    Item::Dir { path: Some(paths::join(dir, n)) }
                } else if name.ends_with('@') {
                    Item::Dir { path: None }
                } else if name.ends_with('~') {
                    Item::CloudDir
                } else {
                    Item::File { size: *size }
                };
                if !each(item) {
                    return true;
                }
            }
            !self.broken.contains(dir)
        }
    }

    fn done(step: Step) -> FolderSize {
        match step {
            Step::Done(s) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn walk_counts_skips_links_and_cloud_folders() {
        let mut fs = Fake::default();
        fs.add(r"C:\a", &[("x", 10), ("sub/", 0), ("junction@", 0), ("cloud~", 0), ("locked/", 0)]);
        fs.add(r"C:\a\sub", &[("y", 5), ("z", 1)]);
        let s = done(fs.walk(&mut Walk::new(r"C:\a"), None, &AtomicBool::new(false)));
        assert_eq!(s, FolderSize { bytes: 16, files: 3, folders: 4, partial: false, unreadable: 2 });
        assert!(!s.all_unreadable());
        // 連結和雲端資料夾沒有進去
        assert!(!fs.listed.iter().any(|d| d.contains("junction") || d.contains("cloud")));
    }

    #[test]
    fn walk_unreadable_root_and_midway_error() {
        let mut fs = Fake::default();
        let s = done(fs.walk(&mut Walk::new(r"C:\nope"), None, &AtomicBool::new(false)));
        assert!(s.all_unreadable());
        assert!(done(fs.walk(&mut Walk::unreadable(), None, &AtomicBool::new(false))).all_unreadable());
        // 列舉到一半出錯：算到的照算，標成讀不到一個
        fs.add(r"C:\b", &[("x", 7)]);
        fs.broken.insert(r"C:\b".into());
        let s = done(fs.walk(&mut Walk::new(r"C:\b"), None, &AtomicBool::new(false)));
        assert_eq!((s.bytes, s.unreadable, s.all_unreadable()), (7, 1, false));
    }

    #[test]
    fn walk_cancels_before_each_folder_and_yields_between_folders() {
        let mut fs = Fake::default();
        fs.add(r"C:\a", &[("1/", 0), ("2/", 0), ("3/", 0)]);
        for n in ["1", "2", "3"] {
            fs.add(&format!(r"C:\a\{n}"), &[("f", 100)]);
        }
        let cancel = AtomicBool::new(true);
        assert_eq!(fs.walk(&mut Walk::new(r"C:\a"), None, &cancel), Step::Cancelled);
        assert!(fs.listed.is_empty());
        // 每個資料夾花 600 毫秒、每輪 1 秒：列兩個就讓出，接著算結果一樣
        fs.step_ms = 600;
        let mut w = Walk::new(r"C:\a");
        let cancel = AtomicBool::new(false);
        assert_eq!(fs.walk(&mut w, Some(SLICE), &cancel), Step::Yield);
        assert_eq!(fs.listed.len(), 2);
        let s = done(fs.walk(&mut w, Some(SLICE), &cancel));
        assert_eq!((s.bytes, s.files, s.partial), (300, 3, false));
        assert_eq!(fs.listed.len(), 4);
    }

    #[test]
    fn walk_time_limit_counts_only_working_time() {
        let mut fs = Fake::default();
        fs.add(r"C:\a", &[("1/", 0), ("2/", 0), ("3/", 0)]);
        for n in ["1", "2", "3"] {
            fs.add(&format!(r"C:\a\{n}"), &[("f", 1)]);
        }
        fs.step_ms = 7_000;
        let mut w = Walk::new(r"C:\a");
        let cancel = AtomicBool::new(false);
        assert_eq!(fs.walk(&mut w, Some(SLICE), &cancel), Step::Yield);
        // 讓出去很久之後接著算：閒著的時間不算
        fs.now_ms.set(fs.now_ms.get() + 3_600_000);
        assert_eq!(fs.walk(&mut w, Some(SLICE), &cancel), Step::Yield);
        let s = done(fs.walk(&mut w, Some(SLICE), &cancel));
        assert!(s.partial, "真正算了 21 秒：超過上限");
        assert_eq!(s.files, 2);
    }

    #[test]
    fn walk_item_limit() {
        struct Huge;
        impl Lister for Huge {
            fn list(&mut self, dir: &str, each: &mut dyn FnMut(Item) -> bool) -> bool {
                if dir == r"C:\h" {
                    for _ in 0..ITEM_LIMIT + 10_000 {
                        if !each(Item::File { size: 1 }) {
                            break;
                        }
                    }
                }
                true
            }
        }
        let s = done(Walk::new(r"C:\h").run(&mut Huge, &AtomicBool::new(false), None, &mut || Duration::ZERO));
        assert!(s.partial);
        assert_eq!(s.files, ITEM_LIMIT.div_ceil(512) * 512);
    }

    #[test]
    fn texts() {
        let size = |bytes, files, folders, partial, unreadable| FolderSize { bytes, files, folders, partial, unreadable };
        assert_eq!(cell_text(Some(&size(0, 0, 0, false, 0)), false), "0 B");
        assert_eq!(cell_text(Some(&size(3 << 29, 5, 1, false, 0)), true), "1.5 GB");
        assert_eq!(cell_text(Some(&size((120 << 30) + (900 << 20), 9, 1, true, 0)), false), "> 120 GB");
        assert_eq!(cell_text(Some(&size(1_300 << 30, 9, 1, true, 0)), false), "> 1,300 GB");
        assert_eq!(cell_text(Some(&size(700, 1, 0, true, 0)), false), "> 700 B");
        assert_eq!(cell_text(Some(&size(0, 0, 0, false, 1)), false), "—");
        assert_eq!(cell_text(Some(&size(10, 1, 1, false, 1)), false), "10 B");
        assert_eq!(cell_text(None, false), "—");
        assert_eq!(cell_text(None, true), "計算中");
        assert_eq!(widest_cells(), ["> 999 GB", "999.9 MB", "計算中"]);
        assert_eq!(status_text(&size(0, 0, 0, false, 0)), "空的資料夾");
        assert_eq!(status_text(&size(0, 0, 0, false, 1)), "無法讀取內容");
        assert_eq!(status_text(&size(2048, 3, 1, false, 0)), "2.0 KB（3 個檔案）");
        assert_eq!(status_text(&size(1 << 30, 123_456, 9, false, 5)), "1.0 GB（123,456 個檔案，有 5 個資料夾讀不到）");
        assert!(status_text(&size(1 << 30, 9, 9, true, 0)).starts_with("超過 1.0 GB"));
    }

    fn record(at: u64, modified: u64) -> Record {
        Record { size: FolderSize::default(), at, modified, dirty: false }
    }

    #[test]
    fn when_to_compute_again() {
        assert_eq!(plan(None, 1, 0, 0), Plan::Compute);
        let r = record(1_000_000, 7);
        // 沒變、剛算過：停在原地、重畫都不重算
        assert_eq!(plan(Some(&r), 7, 900_000, 1_000_000 + 10 * 60_000), Plan::Keep);
        // 重新進入資料夾時超過 5 分鐘
        assert_eq!(plan(Some(&r), 7, 1_000_000 + REENTER_MS, 1_400_000), Plan::Keep);
        assert_eq!(plan(Some(&r), 7, 1_000_001 + REENTER_MS, 1_400_000), Plan::Compute);
        // 修改時間變了：30 秒內最多一次
        assert_eq!(plan(Some(&r), 8, 0, 1_010_000), Plan::Later(20_000));
        assert_eq!(plan(Some(&r), 8, 0, 1_030_000), Plan::Compute);
        // 標記過的（檔案作業、F5）馬上重算
        assert_eq!(plan(Some(&Record { dirty: true, ..r }), 7, 0, 1_000_001), Plan::Compute);
        assert!(status_fresh(&r, 1_059_999));
        assert!(!status_fresh(&r, 1_060_000));
        assert!(!status_fresh(&Record { dirty: true, ..r }, 1_000_001));
    }

    #[test]
    fn affected_paths() {
        let a = Affected::new([r"C:\Work\Plans\a"]);
        for hit in [r"C:\Work\Plans\a", r"C:\Work\Plans", r"C:\Work", r"C:\", r"C:\Work\Plans\a\deep\er"] {
            assert!(a.touches(&paths::path_key(hit)), "{hit}");
        }
        for miss in [r"C:\Work\Plans\ab", r"C:\Work\Other", r"D:\Work\Plans\a", r"C:\Work\Plan"] {
            assert!(!a.touches(&paths::path_key(miss)), "{miss}");
        }
        assert!(!Affected::default().touches(r"c:\"));
        // 貼進 D:\dest：它和上層有關，裡面原有的沒有
        let mut b = Affected::default();
        b.add_containers([r"D:\dest"]);
        assert!(!b.is_empty() && b.touches(&paths::path_key(r"D:\dest")) && b.touches(&paths::path_key(r"D:\")));
        assert!(!b.touches(&paths::path_key(r"D:\dest\old")) && !b.touches(&paths::path_key(r"D:\other")));
    }

    #[test]
    fn results_mark_rename_and_evict() {
        let mut r = Results::default();
        let key = paths::path_key;
        for p in [r"C:\a", r"C:\a\b", r"C:\a\b\c", r"C:\a\bb", r"C:\z"] {
            r.put(key(p), record(1, 1));
        }
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        r.rename_many(&[pair(r"C:\a\b", r"C:\a\New")]);
        assert!(r.get(&key(r"C:\a\b")).is_none() && r.get(&key(r"C:\a\b\c")).is_none());
        assert!(r.get(&key(r"C:\a\new\c")).is_some() && r.get(&key(r"C:\a\bb")).is_some());
        // 互換名稱
        r.put(key(r"C:\q"), record(111, 1));
        r.put(key(r"C:\w"), record(222, 1));
        r.rename_many(&[pair(r"C:\q", r"C:\w"), pair(r"C:\w", r"C:\q")]);
        assert_eq!((r.get(&key(r"C:\q")).unwrap().at, r.get(&key(r"C:\w")).unwrap().at), (222, 111));
        r.mark(&Affected::new([r"C:\a\new\c\file.txt"]));
        let dirty = |r: &mut Results, p: &str| r.get(&key(p)).unwrap().dirty;
        assert!(dirty(&mut r, r"C:\a") && dirty(&mut r, r"C:\a\new") && dirty(&mut r, r"C:\a\new\c"));
        assert!(!dirty(&mut r, r"C:\a\bb") && !dirty(&mut r, r"C:\z"));
        r.mark_under(r"C:\a");
        assert!(dirty(&mut r, r"C:\a\bb") && !dirty(&mut r, r"C:\z"));
        r.mark_all();
        assert!(dirty(&mut r, r"C:\z"));
        // 滿了丟掉最久沒用的
        let mut r = Results::default();
        for i in 0..CACHE_ITEMS {
            r.put(format!("{i}"), record(1, 1));
        }
        assert!(r.get("0").is_some());
        r.put("new".into(), record(1, 1));
        assert_eq!(r.count(), CACHE_ITEMS);
        assert!(r.get("0").is_some() && r.get("1").is_none() && r.get("new").is_some());
    }

    fn wants(names: &[&str]) -> Vec<Want> {
        names.iter().map(|n| Want { key: paths::path_key(&format!(r"C:\{n}")), path: format!(r"C:\{n}"), modified: 1 }).collect()
    }

    #[test]
    fn queue_takes_visible_rows_in_order_and_drops_scrolled_away() {
        let mut s = Scheduler::default();
        s.set_wanted(&wants(&["a", "b", "c", "a"]));
        let a = s.take().unwrap();
        assert_eq!(a.path, r"C:\a");
        // 捲動：a 走了（取消），c 還在、多了 d
        s.set_wanted(&wants(&["c", "d"]));
        assert!(a.cancel.load(Ordering::Relaxed));
        assert_eq!(s.take().unwrap().path, r"C:\c");
        assert_eq!(s.take().unwrap().path, r"C:\d");
        assert!(s.take().is_none());
        // 取消的又出現在畫面上：重新排進去，不會一直停在「計算中」
        s.set_wanted(&wants(&["a", "c", "d"]));
        assert_eq!(s.take().unwrap().path, r"C:\a");
    }

    #[test]
    fn queue_yields_go_behind_and_come_back() {
        let mut s = Scheduler::default();
        s.set_wanted(&wants(&["big", "small", "tiny"]));
        let big = s.take().unwrap();
        s.yielded(big);
        let small = s.take().unwrap();
        let tiny = s.take().unwrap();
        assert_eq!((small.path.as_str(), tiny.path.as_str()), (r"C:\small", r"C:\tiny"));
        let big = s.take().unwrap();
        assert_eq!(big.path, r"C:\big");
        s.yielded(big);
        // small 算完、結果還在路上：不重新排；tiny 取消：重新排，在讓出來的 big 前面
        s.finished(&small.cancel);
        tiny.cancel.store(true, Ordering::Relaxed);
        s.finished(&tiny.cancel);
        s.set_wanted(&wants(&["big", "small", "tiny"]));
        assert_eq!(s.take().unwrap().path, r"C:\tiny");
        assert_eq!(s.take().unwrap().path, r"C:\big");
        assert!(s.take().is_none());
        // 結果送到了（畫面上仍要算時才會再排）
        s.delivered(&small.key);
        s.set_wanted(&wants(&["small"]));
        assert_eq!(s.take().unwrap().path, r"C:\small");
    }

    #[test]
    fn queue_running_keeps_latest_modified_time() {
        let mut s = Scheduler::default();
        s.set_wanted(&wants(&["a"]));
        let a = s.take().unwrap();
        s.set_wanted(&[Want { modified: 9, ..wants(&["a"])[0].clone() }]);
        assert!(s.take().is_none(), "正在算的不重複排");
        assert_eq!(s.finished(&a.cancel), Some(9));
    }

    #[test]
    fn queue_stop_block_pause_and_status() {
        let mut s = Scheduler::default();
        s.set_wanted(&wants(&["src", "other", "src\\in"]));
        let src = s.take().unwrap();
        let changed = Affected::new([r"C:\src"]);
        s.stop(&changed);
        assert!(src.cancel.load(Ordering::Relaxed) && s.busy_with(&changed));
        assert_eq!(s.finished(&src.cancel), None, "取消的結果不送出");
        assert!(!s.busy_with(&changed));
        // 作業進行中：和來源有關的先不算，其他照算
        s.block(Affected::new([r"C:\src"]));
        s.set_wanted(&wants(&["src", "other", "src\\in"]));
        assert_eq!(s.take().unwrap().path, r"C:\other");
        assert!(s.take().is_none() && s.waiting() == 0);
        assert!(s.holding(&paths::path_key(r"C:\src")) && !s.holding(&paths::path_key(r"C:\other")));
        s.unblock();
        assert_eq!(s.waiting(), 2);
        // 拖放中不開始新的
        s.pause();
        assert!(s.take().is_none());
        s.resume();
        assert_eq!(s.take().unwrap().path, r"C:\src");
        // 狀態列自己算：佇列裡的拿掉，捲動不取消它
        let c = s.status_started(&paths::path_key(r"C:\src\in"), 1);
        assert!(s.take().is_none());
        s.set_wanted(&wants(&["src\\in"]));
        assert!(!c.load(Ordering::Relaxed) && s.take().is_none());
        s.clear();
        assert!(!c.load(Ordering::Relaxed));
        assert!(s.busy_with(&Affected::new([r"C:\src\in"])));
    }
}
