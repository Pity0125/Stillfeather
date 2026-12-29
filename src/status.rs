//! 檔案、資料夾的狀態（進行中、等待中、未開始、完成）和到期日。
//!
//! 只記在 Stillfeather 自己的資料裡（設定檔旁的 `status.json`），不寫進檔案。和備註分開存：舊版程式寫
//! 備註時會丟掉不認得的欄位，放在一起狀態會不見。跟著檔案走的部分和備註共用（見 pathmap.rs）；
//! 在 Stillfeather 以外改名、搬走的，本機 NTFS／ReFS 磁碟上的用記下的磁碟序號與檔案識別碼找回來
//! （見 win/fileid.rs）。「逾期」不存，畫的時候照今天判斷。

use crate::entry::Entry;
use crate::json::{self, Value};
use crate::pathmap::{tidy, Item, PathMap};
use crate::paths;
use crate::searchquery::Ymd;
use std::num::NonZeroU32;

pub const FILE_NAME: &str = "status.json";
/// 最多記幾個項目
pub const MAX_ITEMS: usize = 20_000;
/// 檔案大小上限（讀取時）
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// 固定的四個狀態，順序也是排序的順序
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum State {
    Doing,
    Waiting,
    Todo,
    Done,
}

impl State {
    pub const ALL: [State; 4] = [State::Doing, State::Waiting, State::Todo, State::Done];

    /// 檔案裡的代號
    pub fn code(self) -> &'static str {
        match self {
            State::Doing => "doing",
            State::Waiting => "waiting",
            State::Todo => "todo",
            State::Done => "done",
        }
    }

    pub fn parse(code: &str) -> Option<State> {
        State::ALL.into_iter().find(|s| s.code().eq_ignore_ascii_case(code))
    }

    /// 畫面上的名稱
    pub fn label(self) -> &'static str {
        match self {
            State::Doing => tr!("進行中", "In progress", "進行中"),
            State::Waiting => tr!("等待中", "Waiting", "待機中"),
            State::Todo => tr!("未開始", "Not started", "未開始"),
            State::Done => tr!("完成", "Done", "完了"),
        }
    }
}

/// 狀態和到期日，壓成 4 個位元組：清單每一列帶著它，`Entry` 不會變大。
/// 位元 0–2 是狀態（1–4），3–7 是日、8–11 是月、12 以上是年（沒有到期日時日期都是 0）
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Mark(NonZeroU32);

impl std::fmt::Debug for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mark({:?}, {:?})", self.state(), self.due())
    }
}

impl Mark {
    pub fn new(state: State, due: Option<Ymd>) -> Mark {
        let date = due.map_or(0, |d| ((d.y as u32) << 12) | (d.m << 8) | (d.d << 3));
        Mark(NonZeroU32::new(date | (state as u32 + 1)).expect("狀態的部分不是 0"))
    }

    pub fn state(self) -> State {
        State::ALL[((self.0.get() & 7).clamp(1, 4) - 1) as usize]
    }

    /// 到期日
    pub fn due(self) -> Option<Ymd> {
        let v = self.0.get();
        let y = (v >> 12) as i32;
        (y != 0).then_some(Ymd { y, m: (v >> 8) & 15, d: (v >> 3) & 31 })
    }

    /// 換狀態，到期日照舊
    pub fn with_state(self, state: State) -> Mark {
        Mark::new(state, self.due())
    }

    /// 過期幾天；「完成」的不算逾期
    pub fn overdue(self, today: Ymd) -> Option<i64> {
        let due = self.due().filter(|_| self.state() != State::Done)?;
        let late = today.days() - due.days();
        (late > 0).then_some(late)
    }
}

/// 篩選籤「狀態」的條件（沒設狀態的項目一律不符合）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    /// 設了狀態而且不是「完成」
    Open,
    /// 過了到期日（完成的不算）
    Overdue,
    Is(State),
}

impl Filter {
    pub fn matches(self, mark: Option<Mark>, today: Ymd) -> bool {
        let Some(mark) = mark else { return false };
        match self {
            Filter::Open => mark.state() != State::Done,
            Filter::Overdue => mark.overdue(today).is_some(),
            Filter::Is(state) => mark.state() == state,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Filter::Open => tr!("未完成", "Not done", "未完了"),
            Filter::Overdue => tr!("逾期", "Overdue", "期限切れ"),
            Filter::Is(state) => state.label(),
        }
    }
}

/// `GetFinalPathNameByHandleW` 的結果去掉 `\\?\` 前綴
pub fn plain_final_path(path: &str) -> String {
    match (path.strip_prefix(r"\\?\UNC\"), path.strip_prefix(r"\\?\")) {
        (Some(rest), _) => format!(r"\\{rest}"),
        (None, Some(rest)) => rest.to_string(),
        _ => path.to_string(),
    }
}

/// 在資源回收筒裡（磁碟根目錄下的 `$Recycle.Bin`，舊的是 `RECYCLER`）
pub fn in_recycle_bin(path: &str) -> bool {
    path.split('\\').nth(1).is_some_and(|folder| folder.eq_ignore_ascii_case("$Recycle.Bin") || folder.eq_ignore_ascii_case("RECYCLER"))
}

/// 程式存檔時用的暫存名稱（`~WRL0001.tmp`、`~$報告.docx`）
pub fn looks_temporary(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or(path);
    name.starts_with('~') || name.to_ascii_lowercase().ends_with(".tmp")
}

/// 畫面上的日期：`2026/12/31`
pub fn date_text(d: Ymd) -> String {
    format!("{:04}/{:02}/{:02}", d.y, d.m, d.d)
}

/// 「到期」欄的文字：逾期幾天、今天、明天或日期；沒有到期日是空的。完成的一律寫日期
pub fn due_text(mark: Mark, today: Ymd) -> String {
    let Some(due) = mark.due() else { return String::new() };
    if let Some(late) = mark.overdue(today) {
        return trn!(late; "逾期 {late} 天", "{late} day overdue", "{late} days overdue", "{late}日超過");
    }
    match due.days() - today.days() {
        0 if mark.state() != State::Done => tr!("今天", "Today", "今日").to_string(),
        1 if mark.state() != State::Done => tr!("明天", "Tomorrow", "明日").to_string(),
        _ => date_text(due),
    }
}

/// 一行寫出狀態和到期日（並排與內容檢視、底部狀態列、預覽窗格）：「進行中・明天到期」
pub fn summary(mark: Mark, today: Ymd) -> String {
    let state = mark.state().label();
    let Some(due) = mark.due() else { return state.to_string() };
    let when = if mark.overdue(today).is_some() {
        due_text(mark, today)
    } else {
        match due.days() - today.days() {
            0 if mark.state() != State::Done => tr!("今天到期", "due today", "今日が期限").to_string(),
            1 if mark.state() != State::Done => tr!("明天到期", "due tomorrow", "明日が期限").to_string(),
            _ => {
                let date = date_text(due);
                trf!("{date} 到期", "due {date}", "期限 {date}")
            }
        }
    };
    let dot = tr!("・", " · ", "・");
    format!("{state}{dot}{when}")
}

/// 和 [`summary`] 一樣，寫「今天到期」「逾期幾天」這種相對的說法時後面補上日期
pub fn summary_with_date(mark: Mark, today: Ymd) -> String {
    let text = summary(mark, today);
    match mark.due() {
        Some(due) if !text.contains(&date_text(due)) => {
            let date = date_text(due);
            trf!("{text}（{date}）", "{text} ({date})", "{text}（{date}）")
        }
        _ => text,
    }
}

/// 磁碟序號和檔案識別碼（在別的程式改名、搬走後找回來用）
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct FileKey {
    pub volume: u64,
    pub id: u128,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record {
    pub mark: Mark,
    pub file: Option<FileKey>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Statuses {
    map: PathMap<Record>,
}

impl Statuses {
    /// 什麼都沒有（收起來的也沒有）
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 沒有任何項目設了狀態（收起來的不算）
    pub fn live_is_empty(&self) -> bool {
        self.map.live_is_empty()
    }

    /// 設了狀態的項目數
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn get(&self, path: &str) -> Option<Mark> {
        self.map.get(path).map(|i| i.value.mark)
    }

    pub fn record(&self, path: &str) -> Option<Record> {
        self.map.get(path).map(|i| i.value)
    }

    /// 全部設了狀態的：（路徑, 內容），順序不固定
    pub fn records(&self) -> impl Iterator<Item = (&str, Record)> {
        self.map.items().map(|i| (i.path.as_str(), i.value))
    }

    /// 設狀態（None 是清掉，連到期日一起）。原本記的檔案識別碼留著。回傳有沒有變
    pub fn set(&mut self, path: &str, mark: Option<Mark>) -> bool {
        let path = tidy(path);
        if path.is_empty() {
            return false;
        }
        let Some(mark) = mark else { return self.map.take(&path).is_some() };
        if let Some(item) = self.map.get_mut(&path) {
            return std::mem::replace(&mut item.value.mark, mark) != mark;
        }
        if self.len() >= MAX_ITEMS {
            return false;
        }
        self.map.insert(path, Record { mark, file: None });
        true
    }

    /// 記下（或拿掉）檔案識別碼；沒有設狀態的項目不記。回傳有沒有變
    pub fn set_file(&mut self, path: &str, file: Option<FileKey>) -> bool {
        match self.map.get_mut(path) {
            Some(item) => std::mem::replace(&mut item.value.file, file) != file,
            None => false,
        }
    }

    pub fn any_under(&self, path: &str) -> bool {
        self.map.any_under(path)
    }

    pub fn has_binned(&self, path: &str) -> bool {
        self.map.has_binned(path)
    }

    /// 改名、搬移：`from` 和它底下的換到 `to`
    pub fn moved(&mut self, pairs: &[(String, String)]) -> bool {
        self.map.moved(pairs)
    }

    /// 刪到資源回收筒：先收起來
    pub fn trashed(&mut self, items: &[String]) -> bool {
        self.map.trashed(items)
    }

    /// 從資源回收筒拿回來
    pub fn restored(&mut self, items: &[String]) -> bool {
        self.map.restored(items)
    }

    /// 永久刪除
    pub fn removed(&mut self, items: &[String]) -> bool {
        self.map.removed(items)
    }

    /// `roots` 本身與底下設了狀態的路徑
    pub fn paths_under<'a>(&self, roots: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        roots.into_iter().flat_map(|root| self.map.paths_under(root)).collect()
    }

    /// 資料夾 `dir` 列出的 `entries` 裡找不到、但記著狀態的（別的程式改名或搬走了，或是隱藏的項目）
    pub fn missing_in(&self, dir: &str, entries: &[Entry]) -> Vec<String> {
        let Some(folder) = self.map.folder(dir) else { return Vec::new() };
        let shown: std::collections::HashSet<String> = entries.iter().map(|e| paths::fold_case(&e.name)).collect();
        folder.iter().filter(|(name, _)| !shown.contains(*name)).map(|(_, item)| item.path.clone()).collect()
    }

    /// 掛到清單的每一列上。回傳有沒有任何一列變了
    pub fn attach(&self, entries: &mut [Entry]) -> bool {
        self.map.attach(entries, |e, record| {
            let mark = record.map(|r| r.mark);
            std::mem::replace(&mut e.status, mark) != mark
        })
    }

    /// 匯出用：不含收起來的，也不帶磁碟序號和識別碼
    pub fn portable(&self) -> Statuses {
        let mut out = Statuses::default();
        for i in self.map.items() {
            out.map.insert(i.path.clone(), Record { file: None, ..i.value });
        }
        out
    }

    /// 併入另一份（匯入設定檔）：同一個路徑用 `other` 的狀態，原本其他的留著。回傳有沒有變
    pub fn merge(&mut self, other: &Statuses) -> bool {
        let mut changed = false;
        for i in other.map.items() {
            changed |= self.set(&i.path, Some(i.value.mark));
        }
        changed
    }

    pub fn to_json(&self) -> String {
        let line = |i: &Item<Record>| {
            let r = i.value;
            let mut s = format!("    {{ \"Path\": {}, \"State\": {}", json::quote(&i.path), json::quote(r.mark.state().code()));
            if let Some(due) = r.mark.due() {
                s.push_str(&format!(", \"Due\": \"{}\"", due.text()));
            }
            if let Some(f) = r.file {
                // 64 位元和 128 位元的數字寫成十六進位字串（JSON 的數字放不下）
                s.push_str(&format!(", \"Volume\": \"{:016x}\", \"Id\": \"{:032x}\"", f.volume, f.id));
            }
            s.push_str(" }");
            s
        };
        let list = |items: Vec<String>| if items.is_empty() { "[]".to_string() } else { format!("[\n{}\n  ]", items.join(",\n")) };
        format!(
            "{{\n  \"Version\": 1,\n  \"Statuses\": {},\n  \"Binned\": {}\n}}",
            list(self.map.sorted().into_iter().map(line).collect()),
            list(self.map.binned().iter().map(line).collect())
        )
    }

    /// 讀取。個別看不懂的項目略過；整個檔案格式不對才回傳錯誤（呼叫端不可以覆寫它）
    pub fn from_json(text: &str) -> Result<Statuses, String> {
        let root = json::parse(text)?;
        let Some(Value::Arr(items)) = root.get("Statuses") else {
            return Err(tr!("狀態檔缺少 Statuses 清單。", "The status file is missing its Statuses list.", "状態ファイルにStatusesリストがありません。").into());
        };
        let read = |item: &Value| {
            let (Some(Value::Str(path)), Some(Value::Str(state))) = (item.get("Path"), item.get("State")) else { return None };
            let path = tidy(path);
            let state = State::parse(state)?;
            let due = match item.get("Due") {
                Some(Value::Str(d)) => parse_date(d),
                _ => None,
            };
            let file = match (item.get("Volume"), item.get("Id")) {
                (Some(Value::Str(v)), Some(Value::Str(i))) => u64::from_str_radix(v, 16).ok().zip(u128::from_str_radix(i, 16).ok()).map(|(volume, id)| FileKey { volume, id }),
                _ => None,
            };
            (!path.is_empty()).then(|| Item { path, value: Record { mark: Mark::new(state, due), file } })
        };
        let mut all = Statuses::default();
        for i in items.iter().filter_map(read).take(MAX_ITEMS) {
            all.map.insert(i.path, i.value);
        }
        if let Some(Value::Arr(items)) = root.get("Binned") {
            all.map.set_binned(items.iter().filter_map(read).collect());
        }
        Ok(all)
    }
}

/// 專案頁的「到期順序」（小的在前）：逾期 → 有到期日（近的在前）→ 沒有到期日 → 完成
pub fn project_rank(mark: Mark, today: Ymd) -> u32 {
    // 1601-01-01 到最晚的日期（9999-12-31）不到 2^22 天
    const SPAN: u32 = 1 << 24;
    let day = |d: Ymd| (d.days() + 200_000) as u32;
    match (mark.state(), mark.due()) {
        (State::Done, due) => 3 * SPAN + due.map_or(0, day),
        (_, None) => 2 * SPAN,
        (_, Some(due)) if mark.overdue(today).is_some() => day(due),
        (_, Some(due)) => SPAN + day(due),
    }
}

/// 專案頁的一列：只用記下來的路徑（大小、修改時間、還在不在之後在背景讀）。資料夾或檔案先看有沒有副檔名猜。
/// 磁碟根目錄等沒有上一層的路徑回傳 None
pub fn project_entry(path: &str, dirs: &mut std::collections::HashMap<String, std::sync::Arc<str>>) -> Option<Entry> {
    let dir = paths::parent(path)?;
    let name = paths::file_name(path);
    if name.is_empty() {
        return None;
    }
    let dir = dirs.entry(dir).or_insert_with_key(|d| std::sync::Arc::from(d.as_str())).clone();
    let is_dir = paths::extension_lower(name).is_empty();
    Some(Entry { name: name.into(), dir, is_dir, size: 0, modified: 0, created: 0, is_link: false, hidden: false, cloud: Default::default(), media: None, note: None, status: None })
}

/// `2026-12-31`
fn parse_date(text: &str) -> Option<Ymd> {
    let mut parts = text.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    Ymd::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::sample;

    fn day(y: i32, m: u32, d: u32) -> Ymd {
        Ymd::new(y, m, d).unwrap()
    }

    fn mark(state: State, due: Option<Ymd>) -> Mark {
        Mark::new(state, due)
    }

    #[test]
    fn projects_are_ordered_overdue_then_soon_then_undated_then_done() {
        let today = day(2026, 12, 29);
        let order = [
            mark(State::Doing, Some(day(2026, 11, 1))),
            mark(State::Waiting, Some(day(2026, 12, 28))),
            mark(State::Todo, Some(day(2026, 12, 29))),
            mark(State::Doing, Some(day(2027, 3, 1))),
            mark(State::Doing, None),
            mark(State::Done, None),
            mark(State::Done, Some(day(2020, 1, 1))),
            mark(State::Done, Some(day(9999, 12, 31))),
        ];
        let ranks: Vec<u32> = order.iter().map(|m| project_rank(*m, today)).collect();
        assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{ranks:?}");
        // 1970 以前的日期也排得對
        assert!(project_rank(mark(State::Doing, Some(day(1601, 1, 1))), today) < ranks[0]);
    }

    #[test]
    fn project_rows_come_from_the_recorded_path() {
        let mut dirs = std::collections::HashMap::new();
        let folder = project_entry("C:\\work\\春日咖啡", &mut dirs).unwrap();
        let file = project_entry("C:\\work\\報價.xlsx", &mut dirs).unwrap();
        assert!(folder.is_dir && !file.is_dir);
        assert_eq!(folder.full_path(), "C:\\work\\春日咖啡");
        assert!(std::sync::Arc::ptr_eq(&folder.dir, &file.dir));
        assert!(project_entry("D:\\", &mut dirs).is_none());
    }

    #[test]
    fn mark_keeps_state_and_date_in_four_bytes() {
        assert_eq!(std::mem::size_of::<Option<Mark>>(), 4);
        for state in State::ALL {
            for due in [None, Some(day(1601, 1, 1)), Some(day(2026, 12, 31)), Some(day(9999, 12, 31))] {
                let m = mark(state, due);
                assert_eq!((m.state(), m.due()), (state, due));
            }
        }
        assert_eq!(mark(State::Todo, Some(day(2027, 2, 3))).with_state(State::Done), mark(State::Done, Some(day(2027, 2, 3))));
    }

    #[test]
    fn overdue_counts_days_and_skips_done() {
        let today = day(2026, 3, 1);
        assert_eq!(mark(State::Doing, Some(day(2026, 2, 28))).overdue(today), Some(1));
        assert_eq!(mark(State::Todo, Some(day(2026, 2, 1))).overdue(today), Some(28));
        assert_eq!(mark(State::Waiting, Some(today)).overdue(today), None);
        assert_eq!(mark(State::Waiting, Some(day(2026, 3, 2))).overdue(today), None);
        assert_eq!(mark(State::Done, Some(day(2025, 1, 1))).overdue(today), None);
        assert_eq!(mark(State::Doing, None).overdue(today), None);
    }

    #[test]
    fn finds_marks_that_a_listing_no_longer_shows() {
        let mut all = Statuses::default();
        let todo = Some(mark(State::Todo, None));
        all.set(r"C:\Data\a.txt", todo);
        all.set(r"C:\Data\B.txt", todo);
        all.set(r"C:\Data\sub\c.txt", todo);
        let listed = [sample("b.txt", false, 0, 0)];
        assert_eq!(all.missing_in(r"c:\data\", &listed), [r"C:\Data\a.txt"]);
        assert!(all.missing_in(r"C:\Other", &listed).is_empty());
        let mut under = all.paths_under([r"C:\Data\sub"]);
        under.sort();
        assert_eq!(under, [r"C:\Data\sub\c.txt"]);
    }

    #[test]
    fn places_found_by_file_id() {
        assert_eq!(plain_final_path(r"\\?\C:\a\b.txt"), r"C:\a\b.txt");
        assert_eq!(plain_final_path(r"\\?\UNC\server\share\a"), r"\\server\share\a");
        assert!(in_recycle_bin(r"C:\$Recycle.Bin\S-1-5-21-1\$R1AB.txt"));
        assert!(in_recycle_bin(r"D:\$RECYCLE.BIN\x"));
        assert!(in_recycle_bin(r"C:\RECYCLER\S-1\Dc1.txt"));
        assert!(!in_recycle_bin(r"C:\a\$Recycle.Bin\x"));
        assert!(!in_recycle_bin(r"C:\Recycle.Bin\x"));
        for temporary in [r"C:\a\~WRL0001.tmp", r"C:\a\x.TMP", r"C:\a\~$報告.docx"] {
            assert!(looks_temporary(temporary), "{temporary}");
        }
        assert!(!looks_temporary(r"C:\~a\報告.docx"));
    }

    #[test]
    fn filters() {
        let today = day(2026, 3, 10);
        let late = Some(mark(State::Waiting, Some(day(2026, 3, 1))));
        let done = Some(mark(State::Done, Some(day(2026, 3, 1))));
        let todo = Some(mark(State::Todo, None));
        let pick = |f: Filter| [late, done, todo, None].map(|m| f.matches(m, today));
        assert_eq!(pick(Filter::Open), [true, false, true, false]);
        assert_eq!(pick(Filter::Overdue), [true, false, false, false]);
        assert_eq!(pick(Filter::Is(State::Done)), [false, true, false, false]);
    }

    #[test]
    fn texts_for_cells_and_lines() {
        let today = day(2026, 12, 28);
        let due = |d| mark(State::Doing, Some(d));
        assert_eq!(due_text(due(day(2026, 12, 27)), today), "逾期 1 天");
        assert_eq!(due_text(due(today), today), "今天");
        assert_eq!(due_text(due(day(2026, 12, 29)), today), "明天");
        assert_eq!(due_text(due(day(2027, 1, 5)), today), "2027/01/05");
        assert_eq!(due_text(mark(State::Done, Some(today)), today), "2026/12/28");
        assert_eq!(due_text(mark(State::Done, Some(day(2026, 1, 1))), today), "2026/01/01");
        assert_eq!(due_text(mark(State::Doing, None), today), "");
        assert_eq!(summary(due(day(2026, 12, 29)), today), "進行中・明天到期");
        assert_eq!(summary(due(day(2026, 12, 25)), today), "進行中・逾期 3 天");
        assert_eq!(summary(mark(State::Waiting, Some(day(2027, 1, 5))), today), "等待中・2027/01/05 到期");
        assert_eq!(summary(mark(State::Todo, None), today), "未開始");
        assert_eq!(summary_with_date(due(day(2026, 12, 25)), today), "進行中・逾期 3 天（2026/12/25）");
        assert_eq!(summary_with_date(mark(State::Waiting, Some(day(2027, 1, 5))), today), "等待中・2027/01/05 到期");
        assert_eq!(summary_with_date(mark(State::Done, None), today), "完成");
    }

    #[test]
    fn set_change_and_clear() {
        let mut s = Statuses::default();
        let doing = mark(State::Doing, None);
        assert!(s.set("C:\\Work\\a.txt", Some(doing)));
        assert!(!s.set("c:\\work\\A.TXT", Some(doing)));
        assert_eq!(s.get("C:/Work/a.txt/"), Some(doing));
        let key = FileKey { volume: 0xABCD, id: 42 };
        assert!(s.set_file("C:\\Work\\a.txt", Some(key)));
        assert!(!s.set_file("C:\\Work\\none.txt", Some(key)));
        // 換狀態：識別碼留著
        assert!(s.set("C:\\Work\\a.txt", Some(doing.with_state(State::Done))));
        assert_eq!(s.record("C:\\Work\\a.txt"), Some(Record { mark: mark(State::Done, None), file: Some(key) }));
        assert!(s.set("C:\\Work\\a.txt", None));
        assert!(!s.set("C:\\Work\\a.txt", None));
        assert!(s.is_empty() && !s.set("", Some(doing)));
    }

    #[test]
    fn follows_the_files() {
        let mut s = Statuses::default();
        let m = mark(State::Waiting, Some(day(2026, 12, 31)));
        s.set("C:\\a\\Proj", Some(m));
        s.set("C:\\a\\Proj\\x.txt", Some(mark(State::Todo, None)));
        assert!(s.moved(&[("C:\\a\\Proj".into(), "D:\\New".into())]));
        assert_eq!(s.get("D:\\New"), Some(m));
        assert_eq!(s.get("D:\\New\\x.txt").map(Mark::state), Some(State::Todo));
        assert_eq!(s.get("C:\\a\\Proj"), None);
        assert!(s.trashed(&["D:\\New".into()]));
        assert!(s.live_is_empty() && !s.is_empty() && s.has_binned("D:\\New\\x.txt"));
        assert!(s.restored(&["D:\\New".into()]));
        assert_eq!(s.len(), 2);
        assert!(s.removed(&["D:\\New".into()]));
        assert!(s.is_empty());
    }

    #[test]
    fn attaches_to_rows() {
        let mut s = Statuses::default();
        s.set("C:\\t\\b.txt", Some(mark(State::Doing, None)));
        let mut list = vec![sample("a.txt", false, 1, 1), sample("B.TXT", false, 1, 1)];
        assert!(s.attach(&mut list));
        assert_eq!((list[0].status, list[1].status.map(Mark::state)), (None, Some(State::Doing)));
        assert!(!s.attach(&mut list));
        assert!(Statuses::default().attach(&mut list));
        assert_eq!(list[1].status, None);
    }

    #[test]
    fn json_roundtrip_and_portable_copy() {
        let mut s = Statuses::default();
        s.set("C:\\x\\\"q\".txt", Some(mark(State::Doing, Some(day(2026, 12, 31)))));
        s.set_file("C:\\x\\\"q\".txt", Some(FileKey { volume: u64::MAX, id: u128::MAX - 1 }));
        s.set("D:\\照片", Some(mark(State::Done, None)));
        s.set("C:\\gone", Some(mark(State::Todo, None)));
        s.trashed(&["C:\\gone".into()]);
        let text = s.to_json();
        let back = Statuses::from_json(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.to_json(), text);
        let portable = s.portable();
        assert!(!portable.to_json().contains("Volume"));
        assert!(!portable.has_binned("C:\\gone"));
        assert_eq!(portable.len(), 2);
        // 匯入：同一個路徑用匯入的（本機的識別碼留著），其他的留著
        let mut other = Statuses::default();
        other.set("D:\\照片", Some(mark(State::Waiting, None)));
        other.set("E:\\new", Some(mark(State::Todo, None)));
        let mut mine = s.clone();
        assert!(mine.merge(&other));
        assert_eq!(mine.len(), 3);
        assert_eq!(mine.get("D:\\照片").map(Mark::state), Some(State::Waiting));
        assert!(mine.record("C:\\x\\\"q\".txt").unwrap().file.is_some());
    }

    #[test]
    fn skips_bad_entries_and_refuses_bad_files() {
        let partly = r#"{"Statuses": [ {"Path": "C:\\a", "State": "Doing", "Due": "2026-02-30"}, {"Path": "C:\\b", "State": "later"}, {"State": "todo"}, {"Path": "C:\\c", "State": "done", "Volume": "zz", "Id": "1"} ]}"#;
        let s = Statuses::from_json(partly).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s.get("C:\\a"), Some(mark(State::Doing, None)));
        assert_eq!(s.record("C:\\c"), Some(Record { mark: mark(State::Done, None), file: None }));
        assert!(Statuses::from_json("{}").is_err());
        assert!(Statuses::from_json("not json").is_err());
    }
}
