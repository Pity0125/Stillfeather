//! 分頁的狀態：顯示中的資料夾或搜尋結果、篩選條件、排序、導覽歷史與背景工作的世代。
//! 和視窗無關的部分都在這裡，主視窗（`App`）以 `TabId` 管理多個分頁。

use super::*;
use feather_core::grouping::{self, GroupBy};

/// 日期分組的分界（今天、昨天、這週……的開始）
fn date_bounds() -> grouping::DateBounds {
    let today = local_today();
    let week = today.add_days(-(((today.weekday() + 7 - crate::win::util::first_day_of_week()) % 7) as i64));
    let month = today.first_of_month();
    let at = crate::win::util::local_midnight;
    grouping::DateBounds {
        tomorrow: at(today.add_days(1)),
        today: at(today),
        yesterday: at(today.add_days(-1)),
        week: at(week),
        last_week: at(week.add_days(-7)),
        month: at(month),
        last_month: at(month.add_days(-1).first_of_month()),
        year: at(feather_core::searchquery::Ymd { y: today.y, m: 1, d: 1 }),
    }
}

/// 這次搜尋在搜尋執行緒裡就套用的篩選籤條件（其他的條件在介面執行緒上篩選現有結果）
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::win) struct Baked {
    pub category: Option<Category>,
    pub size: Option<SizeRange>,
    pub time: Option<TimeRange>,
}

impl Baked {
    /// 用現在的條件篩選這次的結果，等於重新搜尋的結果（新的條件不比搜尋時寬）
    pub(super) fn covers(&self, category: Category, size: Option<SizeRange>, time: Option<TimeRange>) -> bool {
        let cat = self.category.is_none_or(|c| c == category);
        let size = self.size.is_none_or(|b| size.is_some_and(|n| b.covers(&n)));
        let time = self.time.is_none_or(|b| time.is_some_and(|n| b.covers(&n)));
        cat && size && time
    }
}

#[derive(Default)]
pub(in crate::win) struct ViewState {
    pub selected: Vec<usize>,
    pub focused: i32,
    pub top: i32,
}

/// 離開一個資料夾時的選取與捲動位置（完整路徑）：按上一頁、下一頁回到這個資料夾時還原，同檔案總管
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct HistoryView {
    pub selected: Vec<String>,
    /// 有焦點的項目
    pub focused: Option<String>,
    /// 最上面那一列的項目（捲動位置）
    pub top: Option<String>,
    /// 捲回 `top` 之後，焦點那一列不在畫面上就再捲過去（貼上後選取新項目用）
    pub reveal: bool,
}

/// 每個分頁記住幾個資料夾的選取與捲動位置
const HISTORY_VIEWS_MAX: usize = 64;
/// 每個資料夾最多記住幾個選取的項目（全選了很大的資料夾時不必全部記）
pub(in crate::win) const HISTORY_SELECT_MAX: usize = 5000;

pub(in crate::win) struct Tab {
    pub path: String,
    pub requested: String,
    /// 顯示的是「本機」磁碟頁（不是資料夾：`path` 是空的，紀錄裡用 `paths::DRIVES_PAGE` 代替）
    pub drives: bool,
    /// 「本機」頁選取的磁碟
    pub drive_cursor: Option<String>,
    pub back: Vec<String>,
    pub forward: Vec<String>,
    /// 目前資料夾（或搜尋結果）的全部項目
    pub entries: Vec<Entry>,
    /// 套用類型篩選後顯示的列；None 表示全部顯示
    pub rows: Option<Vec<u32>>,
    /// 詳細資料檢視的分組方式（None 表示不分組）。分組時 `rows` 裡夾著標題列（見 feather_core::grouping）
    pub group: Option<(GroupBy, bool)>,
    pub groups: Vec<grouping::Group>,
    /// 收合著的組；換了資料夾（`group_key`）就全部展開
    pub collapsed: std::collections::HashSet<String>,
    pub group_key: String,
    /// 依大小分組時，算出來的資料夾大小（[`paths::path_key`] → 位元組）。只有「資料夾大小」打開時有
    pub dir_sizes: HashMap<String, u64>,
    pub filter: Category,
    /// 篩選籤的修改日期條件（與換算好的時間範圍）
    pub date: Option<(DateSpec, TimeRange)>,
    /// 篩選籤的大小條件（有大小條件時不顯示資料夾）
    pub size: Option<SizeRange>,
    /// 篩選籤的狀態條件。只篩清單上現有的項目，不影響搜尋（搜尋執行緒不知道狀態）
    pub mark_filter: Option<feather_core::status::Filter>,
    pub summary: Summary,
    /// 篩選籤上的數字：符合日期、大小條件的各類型數量
    pub counts: [usize; category::COUNT],
    /// 搜尋結果的相關性分數，和 entries 一一對齊（不是搜尋結果時是空的）
    pub scores: Vec<u32>,
    pub scorer: Option<Scorer>,
    /// 開始搜尋前的排序：搜尋結果預設依相關性，離開搜尋時還原
    pub saved_sort: Option<(usize, bool)>,
    pub baked: Baked,
    /// 這次搜尋達到結果上限（沒有搜尋完整）
    pub truncated: bool,
    pub sort_col: usize,
    pub desc: bool,
    /// 讀取中的資料夾要用的排序：讀好、換上清單時才套用（畫面上還是舊資料夾時欄位箭頭不會先跳）
    pub pending_sort: Option<(usize, bool)>,
    /// 下一次讀取指定用這個排序，不看資料夾記住的（從別的視窗移過來的分頁）
    pub preset_sort: Option<(usize, bool)>,
    pub search_mode: bool,
    pub searching: bool,
    pub loading: bool,
    pub query: String,
    /// 搜尋框邊打邊篩選目前清單的條件（按 Enter 才搜尋子資料夾，見 search.rs 的 `live_filter`）
    pub live: Option<feather_core::searchquery::Filter>,
    /// 開始換資料夾時搜尋框的字：讀好時字沒變就清掉（讀取中又打了字就留著，套用在新資料夾）
    pub nav_query: String,
    pub recursive: bool,
    /// 這次搜尋是整台電腦（全域搜尋）
    pub search_global: bool,
    /// 顯示的是「最近使用的檔案」（`search_mode` 也是 true，用搜尋結果的清單顯示；見 search.rs 的 `show_recent`）
    pub recent: bool,
    /// 顯示的是「專案」頁（設了狀態的項目，同樣借用搜尋結果的清單；見 projects.rs）。相關性分數放的是「到期順序」
    pub projects: bool,
    /// 「專案」頁上找不到的項目（[`paths::path_key`]）：淡色顯示
    pub gone: std::collections::HashSet<String>,
    /// 顯示的是「資源回收筒」（同樣借用搜尋結果的清單，`search_mode` 也是 true；見 search.rs 的 `show_recycle`）。
    /// 清單裡每一項的紀錄在這裡，用項目「資料夾」欄的記號對應（見 feather_core::recyclebin）
    pub recycle: Option<std::sync::Arc<Vec<feather_core::recyclebin::BinItem>>>,
    pub status: String,
    pub generation: u64,
    pub cancel: Arc<AtomicBool>,
    pub view: ViewState,
    /// 離開過的資料夾的選取與捲動位置（小寫路徑 → 狀態，最近的在後面）
    pub history_views: Vec<(String, HistoryView)>,
    /// 上一頁、下一頁回到的資料夾讀好後要還原的焦點與捲動位置（選取放在 `pending_select`）
    pub pending_history: Option<HistoryView>,
    pub pending_select: Vec<String>,
    pub pending_rename: bool,
    /// 隱藏中的分頁設定變更後需要重新讀取（切回時才讀，背景分頁不掃描）。
    pub stale: bool,
    /// 這次讀取資料夾或搜尋開始的時間（寫進 trace.log 供效能量測）
    pub work_started: Option<std::time::Instant>,
    /// 選擇器的檔案類型篩選（一般視窗是 None）
    pub pick: Option<feather_core::picker::Filter>,
    /// 相片資料夾（圖片與影片佔一半以上）：沒記住檢視時用大圖示。換資料夾時判斷一次，自動重新整理不會讓檢視跳來跳去
    pub media: bool,
    /// 要顯示的屬性欄（拍攝日期、尺寸、長度；見 App::media_sync）
    pub media_cols: crate::win::pane::MediaCols,
    /// 還原的分頁還沒讀取：第一次顯示時才讀（`requested` 是要開的資料夾）
    pub restored: bool,
    /// 讀資料夾時無法讀取而略過的項目數（狀態列顯示）
    pub skipped: usize,
    /// 隱藏期間顯示的資料夾被刪除或搬走、已改成別的位置：切回這個分頁時在狀態列說明
    pub notice: Option<String>,
    /// 鎖定：不能關掉，下次開啟時還在
    pub locked: bool,
    /// 檔名最長的幾個項目（名稱欄的自動寬度用）；項目換了就重算
    pub long_names: std::cell::OnceCell<Vec<Entry>>,
}

impl Tab {
    pub(super) fn new() -> Tab {
        Tab {
            path: String::new(),
            requested: String::new(),
            drives: false,
            drive_cursor: None,
            back: Vec::new(),
            forward: Vec::new(),
            entries: Vec::new(),
            rows: None,
            group: None,
            groups: Vec::new(),
            collapsed: Default::default(),
            group_key: String::new(),
            dir_sizes: Default::default(),
            filter: Category::All,
            date: None,
            size: None,
            mark_filter: None,
            summary: Summary::default(),
            counts: [0; category::COUNT],
            scores: Vec::new(),
            scorer: None,
            saved_sort: None,
            baked: Baked::default(),
            truncated: false,
            sort_col: 0,
            desc: false,
            pending_sort: None,
            preset_sort: None,
            search_mode: false,
            searching: false,
            loading: false,
            query: String::new(),
            live: None,
            nav_query: String::new(),
            recursive: true,
            search_global: false,
            recent: false,
            projects: false,
            gone: Default::default(),
            recycle: None,
            status: tr!("選擇資料夾開始瀏覽", "Select a folder to start browsing", "フォルダーを選択して表示を開始").into(),
            generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            view: ViewState::default(),
            history_views: Vec::new(),
            pending_history: None,
            pending_select: Vec::new(),
            pending_rename: false,
            stale: false,
            work_started: None,
            pick: None,
            media: false,
            media_cols: Default::default(),
            restored: false,
            skipped: 0,
            notice: None,
            locked: false,
            long_names: Default::default(),
        }
    }

    /// 記下離開 `folder` 時的選取與捲動位置（同一個資料夾只留最新的一份）
    pub fn remember_view(&mut self, folder: &str, view: HistoryView) {
        let key = folder.to_lowercase();
        self.history_views.retain(|(k, _)| *k != key);
        if view != HistoryView::default() {
            self.history_views.push((key, view));
        }
        if self.history_views.len() > HISTORY_VIEWS_MAX {
            self.history_views.remove(0);
        }
    }

    /// 回到 `folder` 時要還原的選取與捲動位置
    /// 上一頁（`back`）或下一頁一次走 `steps` 步，離開的資料夾是 `current`：和按 `steps` 次一樣，
    /// 跳過的資料夾照順序放到另一邊，之後可以一步一步走回來
    pub fn step_history(&mut self, back: bool, steps: usize, current: String) {
        let (from, to) = if back { (&mut self.back, &mut self.forward) } else { (&mut self.forward, &mut self.back) };
        if !current.is_empty() {
            to.push(current);
        }
        for _ in 1..steps {
            if let Some(skipped) = from.pop() {
                to.push(skipped);
            }
        }
        from.pop();
    }

    pub fn recall_view(&self, folder: &str) -> Option<HistoryView> {
        let key = folder.to_lowercase();
        self.history_views.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| v.clone())
    }

    pub fn display_path(&self) -> String {
        if self.drives {
            paths::DRIVES_PAGE.into()
        } else if self.path.is_empty() {
            self.requested.clone()
        } else {
            self.path.clone()
        }
    }

    pub fn working(&self) -> bool {
        self.loading || self.searching
    }

    /// 清單上顯示的列數（已套用篩選）。
    pub fn row_count(&self) -> usize {
        self.rows.as_ref().map(Vec::len).unwrap_or(self.entries.len())
    }

    /// 第 i 個顯示列對應的項目。
    pub fn row(&self, i: usize) -> Option<&Entry> {
        match &self.rows {
            Some(r) => r.get(i).and_then(|j| self.entries.get(*j as usize)),
            None => self.entries.get(i),
        }
    }

    pub fn refilter(&mut self) {
        self.long_names.take();
        let plain = self.date.is_none() && self.size.is_none() && self.mark_filter.is_none() && self.live.is_none() && self.pick.as_ref().is_none_or(|p| p.is_all());
        self.rows = if plain {
            filter_rows(&self.entries, self.filter)
        } else {
            Some(self.entries.iter().enumerate().filter(|(_, e)| self.shows(e)).map(|(i, _)| i as u32).collect())
        };
        self.groups.clear();
        if let Some((by, desc)) = self.group {
            let shown = self.rows.take().unwrap_or_else(|| (0..self.entries.len() as u32).collect());
            let (groups, rows) = grouping::build(&self.entries, shown.into_iter(), by, desc, &date_bounds(), &self.collapsed, &|e| self.dir_size(e));
            self.groups = groups;
            self.rows = Some(rows);
        }
    }

    /// 依大小分組用的資料夾大小（還不知道是 None）
    pub fn dir_size(&self, e: &Entry) -> Option<u64> {
        if self.dir_sizes.is_empty() {
            return None;
        }
        self.dir_sizes.get(&paths::path_key(&e.full_path())).copied()
    }

    /// 第 i 列是分組標題時，回傳那一組
    pub fn header(&self, i: usize) -> Option<&grouping::Group> {
        self.group?;
        self.groups.get(grouping::header_of(*self.rows.as_ref()?.get(i)?)?)
    }

    /// 清單上的項目數：分組時不算標題列，收合起來的也算
    pub fn item_count(&self) -> usize {
        if self.group.is_some() { self.groups.iter().map(|g| g.count).sum() } else { self.row_count() }
    }

    /// 從第 i 列起找最近的項目列（不是標題）：先往 `up` 的方向，找不到再往另一邊
    pub fn item_beside(&self, i: usize, up: bool) -> Option<usize> {
        let n = self.row_count();
        let above = || (0..=i.min(n.saturating_sub(1))).rev().find(|&k| self.row(k).is_some());
        let below = || (i..n).find(|&k| self.row(k).is_some());
        if up { above().or_else(below) } else { below().or_else(above) }
    }

    /// 展開含有指定項目的組（要選取、改名收合組裡的項目之前）
    pub fn reveal(&mut self, mut wanted: impl FnMut(&Entry) -> bool) {
        let Some((by, _)) = self.group else { return };
        if !self.groups.iter().any(|g| g.collapsed) {
            return;
        }
        let bounds = date_bounds();
        let open: std::collections::HashSet<String> = self.entries.iter().filter(|e| self.shows(e) && wanted(e)).map(|e| grouping::key_of(e, by, &bounds, &|e| self.dir_size(e))).collect();
        let before = self.collapsed.len();
        self.collapsed.retain(|k| !open.contains(k));
        if self.collapsed.len() != before {
            self.refilter();
        }
    }

    /// 符合篩選籤的日期、大小、狀態條件、搜尋框邊打邊篩的條件（不看類型）
    pub(super) fn passes_conditions(&self, e: &Entry) -> bool {
        self.size.is_none_or(|r| !e.is_dir && r.contains(e.size))
            && self.date.as_ref().is_none_or(|(_, t)| t.contains(e.modified))
            && self.matches_mark(e)
            && self.matches_live(e)
    }

    /// 符合「狀態」條件（沒有條件時一律符合）
    pub fn matches_mark(&self, e: &Entry) -> bool {
        self.mark_filter.is_none_or(|f| f.matches(e.status, local_today()))
    }

    /// 符合搜尋框邊打邊篩的條件（沒有在篩時一律符合）
    pub fn matches_live(&self, e: &Entry) -> bool {
        self.live.as_ref().is_none_or(|f| f.matches(&e.name.encode_utf16().collect::<Vec<u16>>(), e.is_dir, e.size, e.modified))
    }

    /// 這個項目在清單上顯示嗎（類型、日期、大小篩選籤，以及選擇器的檔案類型）
    pub fn shows(&self, e: &Entry) -> bool {
        self.filter.matches(e) && self.passes_conditions(e) && self.pick.as_ref().is_none_or(|p| crate::win::picker::shows_entry(p, e))
    }

    pub fn resummarize(&mut self) {
        self.summary = Summary::of(&self.entries);
        self.counts = [0; category::COUNT];
        for i in 0..self.entries.len() {
            self.count(i);
        }
    }

    /// 篩選籤上的數字加上第 i 個項目
    fn count(&mut self, i: usize) {
        let Some(e) = self.entries.get(i) else { return };
        if self.passes_conditions(e) {
            let c = Category::of(e).index();
            self.counts[Category::All.index()] += 1;
            self.counts[c] += 1;
        }
    }

    /// 有搜尋執行緒認得的篩選籤條件（類型、日期或大小）：只靠篩選條件搜尋時看這個
    pub fn has_chip_conditions(&self) -> bool {
        self.filter != Category::All || self.date.is_some() || self.size.is_some()
    }

    /// 有任何篩選籤條件（連「狀態」）：清單空著的說明、狀態列、「清除篩選」
    pub fn has_conditions(&self) -> bool {
        self.has_chip_conditions() || self.mark_filter.is_some()
    }

    /// 狀態列上的篩選條件：「文件、本週、> 10 MB」
    pub fn condition_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.live.is_some() {
            parts.push(self.query.trim().to_string());
        }
        if self.filter != Category::All {
            parts.push(self.filter.label().into());
        }
        if let Some((d, _)) = &self.date {
            parts.push(d.label());
        }
        if let Some(s) = &self.size {
            parts.push(s.label());
        }
        if let Some(f) = self.mark_filter {
            parts.push(f.label().into());
        }
        parts.join(tr!("、", ", ", "、"))
    }

    /// 移除項目（相關性分數跟著移除）
    pub fn retain_entries(&mut self, mut keep: impl FnMut(&Entry) -> bool) {
        let flags: Vec<bool> = self.entries.iter().map(&mut keep).collect();
        if self.scores.len() == self.entries.len() {
            let mut it = flags.iter();
            self.scores.retain(|_| *it.next().unwrap_or(&true));
        } else {
            self.scores.clear();
        }
        let mut it = flags.iter();
        self.entries.retain(|_| *it.next().unwrap_or(&true));
    }

    /// 依目前的排序重排（搜尋結果連同相關性分數）
    pub fn resort(&mut self, folders_on_top: bool) {
        // 資源回收筒依刪除時間排序時不分資料夾、檔案：剛刪的一定在最前面
        if self.recycle.is_some() && self.sort_col == sorting::COL_MODIFIED {
            let desc = self.desc;
            self.entries.sort_by(|a, b| {
                let order = a.modified.cmp(&b.modified).then_with(|| sorting::name_cmp(&a.name, &b.name));
                if desc { order.reverse() } else { order }
            });
            return;
        }
        if let Some(scorer) = self.scorer.as_ref().filter(|_| self.scores.len() != self.entries.len()) {
            self.scores = self.entries.iter().map(|e| scorer.score(&e.name, e.is_dir, &e.dir)).collect();
        }
        // 專案頁：資料夾和檔案混在一起
        if self.projects && self.scores.len() == self.entries.len() {
            sorting::sort_mixed(&mut self.entries, &mut self.scores, self.sort_col, self.desc);
            return;
        }
        sorting::sort_scored(&mut self.entries, &mut self.scores, self.sort_col, self.desc, folders_on_top);
    }

    /// 借用搜尋結果清單的固定頁面（最近使用的檔案、專案）：打字是篩選、不會重新搜尋
    pub fn page_list(&self) -> bool {
        self.recent || self.projects
    }

    /// 離開搜尋結果（改顯示資料夾）：相關性分數不再需要，排序換回搜尋前的
    pub(super) fn leave_search(&mut self) {
        self.recent = false;
        self.projects = false;
        self.gone = Default::default();
        self.recycle = None;
        self.scores = Vec::new();
        self.scorer = None;
        self.baked = Baked::default();
        self.truncated = false;
        if let Some((col, desc)) = self.saved_sort.take() {
            self.sort_col = col;
            self.desc = desc;
        }
        if self.sort_col == sorting::COL_RELEVANCE {
            self.sort_col = sorting::COL_NAME;
            self.desc = false;
        }
    }

    /// 讀資料夾時用的排序（搜尋結果的相關性不是資料夾的排序）
    pub(super) fn folder_sort(&self) -> (usize, bool) {
        match self.saved_sort {
            Some(s) if s.0 != sorting::COL_RELEVANCE => s,
            None if self.sort_col != sorting::COL_RELEVANCE => (self.sort_col, self.desc),
            _ => (sorting::COL_NAME, false),
        }
    }

    /// 取消目前工作並開始新的一輪；舊結果會因世代不符而被忽略。
    pub(in crate::win) fn begin_work(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation += 1;
        (self.generation, self.cancel.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumping_several_steps_matches_pressing_back_one_by_one() {
        let paths = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut t = Tab::new();
        t.back = paths(&["A", "B", "C"]);
        // 目前在 D，從清單挑 B（兩步）：之後下一頁依序是 C、D
        t.step_history(true, 2, "D".into());
        assert_eq!((t.back.clone(), t.forward.clone()), (paths(&["A"]), paths(&["D", "C"])));
        // 在 B 按右鍵下一頁挑 D：回到原本的樣子
        t.step_history(false, 2, "B".into());
        assert_eq!((t.back.clone(), t.forward.clone()), (paths(&["A", "B", "C"]), Vec::new()));
        // 一步：和按一下按鈕一樣
        t.step_history(true, 1, "D".into());
        assert_eq!((t.back.clone(), t.forward.clone()), (paths(&["A", "B"]), paths(&["D"])));
    }

    #[test]
    fn history_views_are_remembered_per_folder() {
        let mut t = Tab::new();
        let v = |s: &str| HistoryView { selected: vec![s.to_string()], focused: Some(s.to_string()), top: None, reveal: false };
        t.remember_view(r"C:\Data", v(r"C:\Data\a"));
        t.remember_view(r"C:\Other", v(r"C:\Other\b"));
        // 不分大小寫；同一個資料夾只留最新的
        t.remember_view(r"c:\data", v(r"C:\Data\c"));
        assert_eq!(t.recall_view(r"C:\DATA"), Some(v(r"C:\Data\c")));
        assert_eq!(t.history_views.len(), 2);
        assert_eq!(t.recall_view(r"C:\Missing"), None);
        // 什麼都沒選、也沒捲動：不必記（舊的那一份也拿掉）
        t.remember_view(r"C:\Other", HistoryView::default());
        assert_eq!(t.recall_view(r"C:\Other"), None);
        // 有上限，最舊的先丟
        for i in 0..100 {
            t.remember_view(&format!(r"C:\F{i}"), v("x"));
        }
        assert_eq!(t.history_views.len(), HISTORY_VIEWS_MAX);
        assert_eq!(t.recall_view(r"C:\F0"), None);
        assert!(t.recall_view(r"C:\F99").is_some());
    }
}
