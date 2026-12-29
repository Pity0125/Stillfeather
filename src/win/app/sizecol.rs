//! 詳細資料檢視「大小」欄的資料夾大小（「檢視 › 顯示 › 資料夾大小」打開時）：決定要算哪些、欄位寫什麼、
//! 重畫，以及改名、搬移、刪除、拖放之前的取消。背景執行緒見 win/foldersize.rs，邏輯見 feather_core::foldersize。

use super::*;
use std::collections::VecDeque;
use crate::win::foldersize::{Done, Queue, TIMER_MERGE, TIMER_SCAN};
use feather_core::foldersize::{self as core, Affected, Plan, Record, Results, Want};
use feather_core::grouping::{self, GroupBy};

#[derive(Default)]
pub(in crate::win) struct SizeColumn {
    pub queue: Queue,
    /// 算好的結果（狀態列也用）
    pub results: Results,
    /// 兩欄畫面上要算的
    wants: [VecDeque<Want>; 2],
    /// 要算的資料夾：從什麼時候起、是否已經寫「計算中」
    waiting: HashMap<String, (u64, bool)>,
    /// 結果到了、還沒重畫的
    changed: HashSet<String>,
    /// 每一欄正在顯示的清單（分頁、路徑、搜尋的世代）和開始顯示的時間
    entered: [Option<(TabId, String, u64, u64)>; 2],
    /// 每一欄上次畫的最上面一列與每頁列數：變了就是捲動或改了大小
    pub seen_rows: [(isize, isize); 2],
    /// 排定決定要算哪些的時間（None：沒有排定）
    scan_due: Option<u64>,
    merge_due: bool,
    /// 依大小分組的清單上次因為資料夾大小重排的時間
    regrouped_at: u64,
    /// 有新結果，分組可能要重排
    regroup_due: bool,
    /// 進行中的檔案作業會改到的路徑（完成時重算）
    op_changes: Affected,
}

impl SizeColumn {
    /// 「大小」欄裡資料夾那一列的字
    pub(in crate::win) fn cell(&mut self, tab: &Tab, e: &Entry) -> String {
        // 資源回收筒：刪除時記下的大小
        if tab.recycle.is_some() {
            return format_size(Some(e.size));
        }
        if e.is_link {
            return "—".into();
        }
        let key = paths::path_key(&e.full_path());
        let record = self.results.get(&key);
        let sizing = self.waiting.get(&key).is_some_and(|w| w.1);
        core::cell_text(record.as_ref().map(|r| &r.size), sizing)
    }
}

/// 貼上、搬移、拖放到 `dest` 之後大小變了的地方：來源、目的地裡的同名項目、目的地本身，和它們的上層
pub(in crate::win) fn transfer_changes<S: AsRef<str>>(sources: &[S], dest: Option<&str>) -> Affected {
    let mut all: Vec<String> = sources.iter().map(|s| s.as_ref().to_string()).collect();
    if let Some(d) = dest {
        all.extend(sources.iter().map(|s| paths::join(d, paths::file_name(s.as_ref()))));
    }
    let mut a = Affected::new(&all);
    a.add_containers(dest);
    a
}

/// 裡面的東西可能多了或少了的資料夾（右鍵選單的 Windows 命令之後）
pub(in crate::win) fn changed_folders<'a>(dirs: impl IntoIterator<Item = &'a str>) -> Affected {
    let mut a = Affected::default();
    a.add_containers(dirs);
    a
}

/// 依大小分組時，結果陸續到，最快這麼久重排一次（列一直跳會點錯）
const REGROUP_MS: u64 = 600;

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// 搜尋結果用世代分辨是不是同一次搜尋
fn list_key(tab: &Tab) -> (String, u64) {
    (tab.path.clone(), if tab.search_mode { tab.generation } else { 0 })
}

impl App {
    /// 這一欄的「大小」欄要不要顯示資料夾大小
    pub(in crate::win) fn sizes_shown(&self, side: Side) -> bool {
        // 大小欄藏起來時（設定的「清單欄位」）不用算
        self.settings.show_folder_sizes && !self.settings.hidden_columns.contains(&feather_core::sorting::COL_SIZE) && !self.picker_mode() && self.view[side.index()] == ViewMode::Details && (side == Side::Left || self.ws.dual)
    }

    fn arm_scan(&mut self, ms: u64, restart: bool) {
        let due = now_ms() + ms;
        if restart || self.sizes.scan_due.is_none_or(|d| due < d) {
            self.sizes.scan_due = Some(due);
            unsafe {
                SetTimer(self.hwnd, TIMER_SCAN, ms as u32, std::ptr::null());
            }
        }
    }

    fn arm_merge(&mut self, ms: u64) {
        if !self.sizes.merge_due {
            self.sizes.merge_due = true;
            unsafe {
                SetTimer(self.hwnd, TIMER_MERGE, ms as u32, std::ptr::null());
            }
        }
    }

    /// 清單的內容或畫面上的列可能換了：停下來後決定要算哪些。`scrolled` 時重新計時
    pub(in crate::win) fn sizes_touch(&mut self, scrolled: bool) {
        if self.settings.show_folder_sizes && !self.picker_mode() {
            self.arm_scan(core::DEBOUNCE_MS as u64, scrolled);
        }
    }

    /// 這一欄換了資料夾、分頁或檢視：它的計算馬上取消
    pub(in crate::win) fn sizes_drop(&mut self, side: Side) {
        if !self.sizes.wants[side.index()].is_empty() {
            self.sizes.wants[side.index()].clear();
            self.sizes_submit();
        }
        self.sizes_touch(false);
    }

    /// 清單重新整理了：換成別的資料夾、分頁或搜尋時，原本的計算馬上取消
    pub(in crate::win) fn sizes_list_changed(&mut self, side: Side) {
        let i = side.index();
        let now_shown = self.bound[i].and_then(|id| self.tabs.get(&id).map(|t| (id, list_key(t))));
        let same = match (&self.sizes.entered[i], now_shown) {
            (Some((id, path, generation, _)), Some((shown, key))) => *id == shown && (path, generation) == (&key.0, &key.1),
            _ => false,
        };
        if same {
            self.sizes_touch(false);
        } else {
            self.sizes_drop(side);
        }
    }

    /// 把兩欄要算的交給背景（作用中的那一欄先）
    fn sizes_submit(&mut self) {
        let a = self.active_side().index();
        let all: Vec<Want> = self.sizes.wants[a].iter().chain(&self.sizes.wants[1 - a]).cloned().collect();
        let keys: HashSet<&str> = all.iter().map(|w| w.key.as_str()).collect();
        self.sizes.waiting.retain(|k, _| keys.contains(k.as_str()));
        let now = now_ms();
        for w in &all {
            self.sizes.waiting.entry(w.key.clone()).or_insert((now, false));
        }
        self.sizes.queue.set_wanted(&all);
    }

    fn grouped_by_size(&self, side: Side) -> bool {
        self.bound[side.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| matches!(t.group, Some((GroupBy::Size, _))))
    }

    /// 依大小分組的清單：把目前知道的資料夾大小交給分頁。回傳有沒有資料夾該換組（分頁的列還沒重排）
    pub(in crate::win) fn sync_group_sizes(&mut self, side: Side) -> bool {
        let shown = self.sizes_shown(side);
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get_mut(&id)) else { return false };
        if !matches!(tab.group, Some((GroupBy::Size, _))) {
            return false;
        }
        let mut sizes = HashMap::new();
        let mut moved = false;
        for e in tab.entries.iter().filter(|e| e.is_dir) {
            let key = paths::path_key(&e.full_path());
            let old = tab.dir_sizes.get(&key).copied();
            let new = if !shown || e.is_link {
                None
            } else if tab.recycle.is_some() {
                Some(e.size)
            } else {
                // 快取滿了丟掉的沿用原本的
                self.sizes.results.get(&key).map_or(old, |r| (!r.size.all_unreadable()).then_some(r.size.bytes))
            };
            moved |= grouping::size_rank(e, old) != grouping::size_rank(e, new);
            if let Some(n) = new {
                sizes.insert(key, n);
            }
        }
        tab.dir_sizes = sizes;
        moved
    }

    /// 資料夾大小到了或選項改了：依大小分組的清單重排。正在改名、拖曳、開著選單時晚一點
    fn regroup_by_size(&mut self) {
        self.sizes.regroup_due = false;
        if !self.grouped_by_size(Side::Left) && !self.grouped_by_size(Side::Right) {
            return;
        }
        let busy = crate::win::dragdrop::drag_active()
            || crate::win::update::gui_busy()
            || self.lists.iter().any(|&l| l != 0 && send(l, LVM_GETEDITCONTROL, 0, 0) != 0)
            || unsafe { GetAsyncKeyState(VK_LBUTTON) < 0 || GetAsyncKeyState(VK_RBUTTON) < 0 };
        let wait = (self.sizes.regrouped_at + REGROUP_MS).saturating_sub(now_ms());
        if busy || wait > 0 {
            self.sizes.regroup_due = true;
            self.arm_merge(if busy { REGROUP_MS } else { wait });
            return;
        }
        for side in [Side::Left, Side::Right] {
            if !self.grouped_by_size(side) || (side == Side::Right && !self.ws.dual) {
                continue;
            }
            if self.regroup_sizes(side) {
                self.sizes.regrouped_at = now_ms();
                self.sizes_touch(false);
            }
        }
    }

    /// TIMER_SCAN：看畫面上看得到的列，要（重新）算的排進背景
    pub(in crate::win) fn scan_folder_sizes(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_SCAN);
        }
        self.sizes.scan_due = None;
        let now = now_ms();
        let mut later: Option<u64> = None;
        let mut wants: [VecDeque<Want>; 2] = Default::default();
        // 同一個磁碟只問一次 Windows 是哪一種（依大小分組時要看上萬個資料夾，一個一個問畫面會卡住）
        let mut drives: HashMap<Option<String>, bool> = HashMap::new();
        let mut local = |full: &str| *drives.entry(paths::drive_root(full)).or_insert_with(|| fs::on_local_drive(full));
        for side in [Side::Left, Side::Right] {
            let i = side.index();
            if !self.sizes_shown(side) {
                continue;
            }
            let Some(id) = self.bound[i] else { continue };
            let Some(tab) = self.tabs.get(&id) else { continue };
            if tab.loading {
                // 同一個資料夾重新讀取中（換資料夾時已經取消了）：原本的照算
                wants[i] = std::mem::take(&mut self.sizes.wants[i]);
                continue;
            }
            let (path, generation) = list_key(tab);
            let entered = match &self.sizes.entered[i] {
                Some((t, p, g, at)) if (*t, p, *g) == (id, &path, generation) => *at,
                _ => now,
            };
            self.sizes.entered[i] = Some((id, path, generation, entered));
            // 搜尋跑完才開始算；「本機」頁沒有清單；資源回收筒直接寫刪除時記下的大小
            if tab.searching || tab.drives || tab.recycle.is_some() {
                continue;
            }
            let list = self.lists[i];
            let top = send(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
            let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize;
            // 多看一列：最下面可能露出半列
            for row in top..(top + page + 1).min(tab.row_count()) {
                // 「專案」頁還沒讀到、找不到的資料夾不算
                let Some(e) = tab.row(row).filter(|e| e.is_dir && !e.is_link && !paths::is_device_path(&e.dir) && !(tab.projects && e.modified == 0)) else { continue };
                let full = e.full_path();
                let key = paths::path_key(&full);
                match core::plan(self.sizes.results.get(&key).as_ref(), e.modified, entered, now) {
                    // 網路位置、光碟不算（和狀態列相同）
                    Plan::Compute if local(&full) => wants[i].push_back(Want { key, path: full, modified: e.modified }),
                    Plan::Later(ms) => later = Some(later.map_or(ms, |l| l.min(ms))),
                    _ => {}
                }
            }
        }
        // 依大小分組：畫面外（和收合的組裡）的資料夾也要有大小才分得了組，排在看得到的後面
        for side in [Side::Left, Side::Right] {
            let i = side.index();
            if !self.sizes_shown(side) {
                continue;
            }
            let Some(tab) = self.bound[i].and_then(|id| self.tabs.get(&id)) else { continue };
            if !matches!(tab.group, Some((GroupBy::Size, _))) || tab.loading || tab.searching || tab.drives || tab.recycle.is_some() {
                continue;
            }
            let entered = self.sizes.entered[i].as_ref().map_or(now, |e| e.3);
            let queued: HashSet<String> = wants[i].iter().map(|w| w.key.clone()).collect();
            for e in tab.entries.iter().filter(|e| e.is_dir && !e.is_link && !paths::is_device_path(&e.dir) && !(tab.projects && e.modified == 0) && tab.shows(e)) {
                let full = e.full_path();
                let key = paths::path_key(&full);
                if queued.contains(&key) {
                    continue;
                }
                let record = self.sizes.results.get(&key);
                // 分頁已經有、快取丟掉的不重算（超過快取容量的大資料夾不會算個不停）
                if record.is_none() && tab.dir_sizes.contains_key(&key) {
                    continue;
                }
                match core::plan(record.as_ref(), e.modified, entered, now) {
                    Plan::Compute if local(&full) => wants[i].push_back(Want { key, path: full, modified: e.modified }),
                    Plan::Later(ms) => later = Some(later.map_or(ms, |l| l.min(ms))),
                    _ => {}
                }
            }
        }
        self.sizes.wants = wants;
        self.sizes_submit();
        // 清單內容換了（重新讀取、改名）：已經知道的大小補上
        self.regroup_by_size();
        if self.sizes.waiting.values().any(|(_, shown)| !*shown) {
            self.arm_merge(core::SIZING_AFTER_MS);
        }
        if let Some(ms) = later {
            self.arm_scan(ms, false);
        }
        // 改名、搬移前停掉的狀態列計算：重新算
        if self.folder_size_touched && self.folder_size_job.is_none() {
            self.refresh_footer_quietly();
        }
    }

    /// TIMER_MERGE：重畫有變的列（結果到了，或等夠久、要寫「計算中」）
    pub(in crate::win) fn merge_folder_sizes(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_MERGE);
        }
        self.sizes.merge_due = false;
        let now = now_ms();
        let mut again: Option<u64> = None;
        let SizeColumn { waiting, changed, .. } = &mut self.sizes;
        for (key, (since, shown)) in waiting.iter_mut().filter(|(_, (_, shown))| !*shown) {
            let left = (*since + core::SIZING_AFTER_MS).saturating_sub(now);
            if left == 0 {
                *shown = true;
                changed.insert(key.clone());
            } else {
                again = Some(again.map_or(left, |a| a.min(left)));
            }
        }
        let changed = std::mem::take(&mut self.sizes.changed);
        if !changed.is_empty() {
            for side in [Side::Left, Side::Right] {
                self.redraw_size_rows(side, &changed);
            }
        }
        if let Some(ms) = again {
            self.arm_merge(ms);
        }
        if self.sizes.regroup_due {
            self.regroup_by_size();
        }
    }

    fn redraw_size_rows(&self, side: Side, keys: &HashSet<String>) {
        if !self.sizes_shown(side) {
            return;
        }
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return };
        let list = self.lists[side.index()];
        let top = send(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
        let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize;
        for row in top..(top + page + 1).min(tab.row_count()) {
            if tab.row(row).is_some_and(|e| e.is_dir && keys.contains(&paths::path_key(&e.full_path()))) {
                send(list, LVM_REDRAWITEMS, row, row as LPARAM);
            }
        }
    }

    /// 一個資料夾算好了（清單或狀態列）：記下來，稍後合併重畫；狀態列選著它時換上
    pub(in crate::win) fn on_folder_size(&mut self, done: Done) {
        self.sizes.queue.delivered(&done.key);
        if self.folder_size_job.as_ref().is_some_and(|(_, c)| Arc::ptr_eq(c, &done.cancel)) {
            self.folder_size_job = None;
        }
        if done.cancel.load(Ordering::Relaxed) {
            self.sizes_touch(false);
            return;
        }
        self.sizes.results.put(done.key.clone(), Record { size: done.size, at: now_ms(), modified: done.modified, dirty: false });
        self.sizes.waiting.remove(&done.key);
        // 結果大致照清單順序回來：找到就停，拿掉第一個不用搬動後面（依大小分組時可能上萬個）
        for wants in &mut self.sizes.wants {
            if let Some(i) = wants.iter().position(|w| w.key == done.key) {
                wants.remove(i);
            }
        }
        if self.settings.show_folder_sizes {
            self.sizes.changed.insert(done.key);
            self.sizes.regroup_due = true;
            self.arm_merge(core::MERGE_MS as u64);
        }
        if self.folder_size_touched {
            self.refresh_footer_quietly();
        }
        // 預覽窗格的「大小」（只有選一個資料夾時會顯示算出來的大小）
        if self.selected_count(self.active_side()) == 1 {
            self.sync_inspector();
        }
    }

    /// 改名、搬移、刪除之前（確認視窗關掉之後）：取消和 `paths` 有關的計算，等背景放開資料夾
    pub(in crate::win) fn sizes_stop<S: AsRef<str>>(&mut self, paths: &[S]) {
        let changed = Affected::new(paths.iter().map(AsRef::as_ref));
        self.cancel_status_size(&changed);
        self.sizes.queue.stop(&changed);
        self.sizes_touch(false);
    }

    /// 狀態列正在算的和 `changed` 有關就取消；做完（在 TIMER_SCAN）重新算，不管清單的選項有沒有打開
    fn cancel_status_size(&mut self, changed: &Affected) {
        if self.folder_size_job.as_ref().is_some_and(|(k, _)| changed.touches(k)) {
            self.cancel_folder_size();
            self.arm_scan(core::DEBOUNCE_MS as u64, false);
        }
    }

    /// `changed` 改過了：算到一半的取消，和它們有關的結果下次看到時重算（先留著舊數字）
    fn sizes_changed(&mut self, changed: &Affected) {
        if changed.is_empty() {
            return;
        }
        self.cancel_status_size(changed);
        self.sizes.queue.cancel(changed);
        self.sizes.results.mark(changed);
    }

    /// 改名成功（連同批次）：結果搬到新的名稱
    pub(in crate::win) fn sizes_renamed(&mut self, pairs: &[(String, String)]) {
        self.sizes.results.rename_many(pairs);
        self.sizes_touch(false);
    }

    /// 開始背景的檔案作業：停掉和來源有關的，作業期間也不算它們；完成時把 `changed` 重算
    pub(in crate::win) fn sizes_op_started(&mut self, sources: &[String], changed: Affected) {
        self.sizes_stop(sources);
        self.sizes.queue.block(Affected::new(sources));
        self.sizes.op_changes = changed;
    }

    /// 檔案作業結束：改到的重算（作業中算到一半的也重來），被擋住的接著算
    pub(in crate::win) fn sizes_op_finished(&mut self) {
        let changed = std::mem::take(&mut self.sizes.op_changes);
        self.sizes_changed(&changed);
        self.sizes.queue.unblock();
        self.sizes_resume();
    }

    /// 拖放、右鍵選單的 Windows 命令開始前：停掉和 `paths` 有關的，結束前不開始新的
    pub(in crate::win) fn sizes_hold<S: AsRef<str>>(&mut self, paths: &[S]) {
        self.sizes.queue.pause();
        self.sizes_stop(paths);
    }

    /// 對應 [`App::sizes_hold`]：`changed` 可能改過了，重算
    pub(in crate::win) fn sizes_release(&mut self, changed: &Affected) {
        self.sizes_changed(changed);
        self.sizes.queue.resume();
        self.sizes_resume();
    }

    /// 擋住的可以接著算了：清單重新排，狀態列選著資料夾的話重新算
    fn sizes_resume(&mut self) {
        self.sizes_touch(false);
        if self.folder_size_touched && self.folder_size_job.is_none() {
            self.refresh_footer_quietly();
        }
    }

    /// 按 F5：目前資料夾（搜尋結果是全部）裡的大小重算
    pub(in crate::win) fn sizes_recompute(&mut self) {
        self.sizes.queue.clear();
        let id = self.active_tab_id();
        match self.tabs.get(&id).filter(|t| !t.search_mode && !t.path.is_empty()) {
            Some(t) => self.sizes.results.mark_under(&t.path),
            None => self.sizes.results.mark_all(),
        }
        self.sizes_touch(false);
    }

    /// 「資料夾大小」打開或關掉（套用設定之後）
    pub(in crate::win) fn sizes_option_applied(&mut self) {
        if self.settings.show_folder_sizes {
            self.sizes_touch(false);
        } else {
            self.sizes_off();
        }
        // 選項或大小欄關掉了：資料夾回到「未指定」；打開了：快取裡有的先分好
        self.sizes.regrouped_at = 0;
        self.regroup_by_size();
        for list in self.lists {
            invalidate(list);
        }
    }

    /// 關掉選項、關閉視窗：清單的計算全部取消，不留計時器
    pub(in crate::win) fn sizes_off(&mut self) {
        self.sizes.wants = Default::default();
        self.sizes.waiting.clear();
        self.sizes.changed.clear();
        self.sizes.entered = Default::default();
        self.sizes.scan_due = None;
        self.sizes.merge_due = false;
        unsafe {
            KillTimer(self.hwnd, TIMER_SCAN);
            KillTimer(self.hwnd, TIMER_MERGE);
        }
        self.sizes.queue.clear();
    }
}
