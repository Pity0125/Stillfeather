//! 復原（Ctrl+Z）：記錄重新命名、移動、刪除到資源回收筒與剛新增的項目，並提供從資源回收筒找回項目所需的解析。
//!
//! 刪除到資源回收筒時，Windows 會在該磁碟的 `$Recycle.Bin\<使用者 SID>` 放兩個檔案：
//! `$Rxxxxxx.ext` 是項目本身，`$Ixxxxxx.ext` 記錄原本的完整路徑與刪除時間。
//! 復原刪除時依「原路徑相同、刪除時間落在這次操作期間」找出對應的項目，搬回原位並移除紀錄。

use crate::paths;
use crate::plan::Stamp;
use std::collections::{HashMap, HashSet};

/// 最多記住幾個可以復原的操作
pub const MAX_UNDO: usize = 30;

/// 一個已完成、可以復原的操作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 重新命名：`from` 改成了 `to`（完整路徑）
    Rename { from: String, to: String },
    /// 批次重新命名：每一項是（原本的位置, 改名後的位置）；按一次 Ctrl+Z 全部改回來
    Renames { items: Vec<(String, String)> },
    /// 移動：每一項是（原本的位置, 移動後的位置）。`expect` 見 [`Moved`]
    Move { items: Vec<(String, String)>, expect: HashMap<String, Stamp> },
    /// 刪除到資源回收筒：原本的位置，以及操作期間（FILETIME，100 奈秒單位）
    Recycle { items: Vec<String>, since: u64, until: u64 },
    /// 移到新資料夾：在 `dir` 建了 `folder`（完整路徑；建好後馬上改了名就跟著換，見 `History::renamed`），
    /// 把 `names` 從 `dir` 搬進去。按一次 Ctrl+Z 全部搬回 `dir`，資料夾空了就刪掉
    NewFolder { dir: String, folder: String, names: Vec<String> },
    /// 剛新增的資料夾或檔案（「新增資料夾」、Windows 的「新增 ▸」）：復原就是刪掉它。`stamp` 是建好時的
    /// 大小與修改時間，判斷之後有沒有動過；`naming`：還在第一次取名，改好的名字記在同一筆（見 `History::renamed`）
    Created { path: String, is_dir: bool, stamp: Stamp, naming: bool },
}

impl Action {
    /// 選單與狀態列上的說明，例如「重新命名」「移動 3 個項目」。
    pub fn label(&self) -> String {
        match self {
            Action::Rename { .. } => tr!("重新命名", "rename", "名前の変更").to_string(),
            Action::Renames { items } if items.len() == 1 => tr!("重新命名", "rename", "名前の変更").to_string(),
            Action::Renames { items } => trf!("重新命名 {} 個項目", "rename of {} items", "{} 個の項目の名前の変更", items.len()),
            Action::Move { items, .. } if items.len() == 1 => tr!("移動", "move", "移動").to_string(),
            Action::Move { items, .. } => trf!("移動 {} 個項目", "move of {} items", "{} 個の項目の移動", items.len()),
            Action::Recycle { items, .. } if items.len() == 1 => tr!("刪除", "deletion", "削除").to_string(),
            Action::Recycle { items, .. } => trf!("刪除 {} 個項目", "deletion of {} items", "{}個の項目の削除", items.len()),
            Action::NewFolder { .. } => tr!("移到新資料夾", "move to a new folder", "新しいフォルダーへ移動").to_string(),
            Action::Created { is_dir: true, .. } => tr!("新增資料夾", "new folder", "新しいフォルダー").to_string(),
            Action::Created { .. } => tr!("新增檔案", "new file", "新しいファイル").to_string(),
        }
    }
}

/// 復原紀錄：新的在最後，超過上限時丟掉最舊的。
#[derive(Default, Debug)]
pub struct History {
    items: Vec<Action>,
}

impl History {
    pub fn push(&mut self, action: Action) {
        let empty = match &action {
            Action::Rename { .. } | Action::Created { .. } => false,
            Action::Renames { items } | Action::Move { items, .. } => items.is_empty(),
            Action::Recycle { items, .. } => items.is_empty(),
            Action::NewFolder { names, .. } => names.is_empty(),
        };
        if empty {
            return;
        }
        self.items.push(action);
        if self.items.len() > MAX_UNDO {
            let extra = self.items.len() - MAX_UNDO;
            self.items.drain(..extra);
        }
    }

    /// 剛「移到新資料夾」又把那個資料夾改了名（建好後直接進入改名），或剛新增的項目第一次取名：記在同一筆裡，
    /// 按一次 Ctrl+Z 就全部復原。是的話回傳 true（不必另外記一筆重新命名）。
    pub fn renamed(&mut self, from: &str, to: &str) -> bool {
        match self.items.last_mut() {
            Some(Action::NewFolder { folder, .. }) if paths::eq_ignore_case(folder, from) => {
                *folder = to.to_string();
                true
            }
            Some(Action::Created { path, naming, .. }) if *naming && paths::eq_ignore_case(path, from) => {
                *path = to.to_string();
                *naming = false;
                true
            }
            _ => false,
        }
    }

    /// 剛新增了 `path`。`naming`：接著讓使用者取名。Windows 可能通知兩次（先選取、再改名），同一個只記一筆。
    pub fn created(&mut self, path: &str, is_dir: bool, stamp: Stamp, naming: bool) {
        if let Some(Action::Created { path: last, naming: n, .. }) = self.items.last_mut() {
            if paths::eq_ignore_case(last, path) {
                *n |= naming;
                return;
            }
        }
        self.push(Action::Created { path: path.to_string(), is_dir, stamp, naming });
    }

    /// 最後一筆是剛新增的 `path`，而且還在第一次取名
    pub fn is_naming(&self, path: &str) -> bool {
        matches!(self.items.last(), Some(Action::Created { path: p, naming: true, .. }) if paths::eq_ignore_case(p, path))
    }

    /// 第一次取名結束了（沒有改名就離開改名框）：之後再改名另外記一筆
    pub fn naming_done(&mut self, path: &str) {
        if let Some(Action::Created { path: p, naming, .. }) = self.items.last_mut() {
            if paths::eq_ignore_case(p, path) {
                *naming = false;
            }
        }
    }

    pub fn pop(&mut self) -> Option<Action> {
        self.items.pop()
    }

    pub fn last(&self) -> Option<&Action> {
        self.items.last()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// 批次重新命名的復原：挑出能改回原本名稱的。`items` 是（原本的位置, 改名後的位置），`exists` 看磁碟上有沒有。
/// 要在改名後的位置、原本的名稱也得空著；被這批裡另一個也會改回去的項目佔著的（兩個名稱互換、接龍）也算空著，
/// 改回去時會經過暫時的名稱。只改大小寫的是同一個項目
pub fn restorable(mut items: Vec<(String, String)>, exists: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    items.retain(|(_, to)| exists(to));
    loop {
        let leaving: HashSet<String> = items.iter().map(|(_, to)| paths::path_key(to)).collect();
        let before = items.len();
        items.retain(|(from, to)| paths::eq_ignore_case(from, to) || leaving.contains(&paths::path_key(from)) || !exists(from));
        if items.len() == before {
            return items;
        }
    }
}

/// 剛新增的項目現在的狀態
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatedState {
    /// 不在原處了（或同一個位置換成另一種項目）
    Gone,
    /// 動過了：資料夾裡有東西，或檔案的內容改過
    Changed,
    /// 和剛建好時一樣，可以直接刪掉
    Untouched,
}

/// `now`：現在的（是不是資料夾, 大小與修改時間），不存在是 None；`empty`：資料夾裡什麼都沒有。
pub fn created_state(is_dir: bool, stamp: Stamp, now: Option<(bool, Stamp)>, empty: bool) -> CreatedState {
    match now {
        Some((dir, now)) if dir == is_dir => {
            let untouched = if is_dir { empty } else { now == stamp };
            if untouched {
                CreatedState::Untouched
            } else {
                CreatedState::Changed
            }
        }
        _ => CreatedState::Gone,
    }
}

/// 移動前後的路徑：每個來源移到 `dest` 底下的同名項目。來源已在 `dest` 裡的略過。
pub fn move_pairs(sources: &[String], dest: &str) -> Vec<(String, String)> {
    sources
        .iter()
        .filter(|s| paths::parent(s).is_none_or(|p| !paths::eq_ignore_case(paths::trim_end_sep(&p), paths::trim_end_sep(dest))))
        .filter(|s| !paths::file_name(s).is_empty())
        .map(|s| (s.clone(), paths::join(dest, paths::file_name(s))))
        .collect()
}

/// 一次移動裡之後可以搬回來的項目（移動前看過目的地才決定，見 [`before_move`]）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// （原本的位置, 移動後的位置）
    pub items: Vec<(String, String)>,
    /// 目的地原本就有同名項目的（鍵是原本的位置）：來源的大小與修改時間，移完對得上才能搬回來
    pub expect: HashMap<String, Stamp>,
}

/// 移動開始前呼叫：`stat` 回傳（是不是資料夾, 大小與修改時間），不存在時是 None。
///
/// 目的地的名字已經有人用（或這次有兩個來源同名）時，移完之後那個名字底下不一定是搬過去的項目：
/// 衝突時選「兩個都保留」，搬過去的會改叫「名稱 (2)」；同名資料夾則是合併在一起。只照名字搬回來，
/// 會把原本就在目的地的東西搬走，所以這種資料夾不記，檔案要和來源對得上（覆蓋）才搬回來。
pub fn before_move(sources: &[String], dest: &str, stat: impl Fn(&str) -> Option<(bool, Stamp)>) -> Moved {
    let pairs = move_pairs(sources, dest);
    let mut targets: HashMap<String, usize> = HashMap::new();
    for (_, to) in &pairs {
        *targets.entry(paths::path_key(to)).or_default() += 1;
    }
    let mut out = Moved::default();
    for (from, to) in pairs {
        if targets[&paths::path_key(&to)] > 1 || stat(&to).is_some() {
            match stat(&from) {
                Some((false, stamp)) => out.expect.insert(from.clone(), stamp),
                _ => continue,
            };
        }
        out.items.push((from, to));
    }
    out
}

/// 移完之後 `to` 底下的是不是搬過去的那一個。只有 [`before_move`] 記了大小與時間（`expect`）的需要比；
/// 同一磁碟改路徑不會動到修改時間，跨磁碟時目的地的時間格式可能比較粗（FAT 是 2 秒）。
pub fn is_moved_item(from: &str, to: &str, expect: Option<&Stamp>, now: Option<(bool, Stamp)>) -> bool {
    let Some(want) = expect else { return true };
    let root = |p: &str| paths::fold_case(p.get(..paths::root_len(p)).unwrap_or(""));
    let slack = if root(from) == root(to) { 0 } else { 2_000_000_000 };
    matches!(now, Some((false, s)) if s.size == want.size && s.modified.abs_diff(want.modified) <= slack)
}

/// 現在時間（FILETIME：自 1601-01-01 起的 100 奈秒數，UTC）。
pub fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (unix.as_secs() + 11_644_473_600) * 10_000_000 + unix.subsec_nanos() as u64 / 100
}

/// 一秒的 FILETIME 單位數
pub const FILETIME_SECOND: u64 = 10_000_000;

/// 資源回收筒中 `$I` 紀錄檔的內容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecycleInfo {
    /// 原本的完整路徑
    pub original: String,
    /// 刪除時間（FILETIME）
    pub deleted: u64,
    /// 刪除時的大小（位元組）
    pub size: u64,
}

/// 解析 `$I` 紀錄檔。版本 1（Windows Vista～8.1）路徑固定 260 字元；版本 2（Windows 10 起）先記錄路徑長度。
pub fn parse_recycle_info(bytes: &[u8]) -> Option<RecycleInfo> {
    let u64_at = |i: usize| bytes.get(i..i + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    let version = u64_at(0)?;
    let size = u64_at(8)?;
    let deleted = u64_at(16)?;
    let (start, chars) = match version {
        1 => (24, 260),
        2 => {
            let n = u32::from_le_bytes(bytes.get(24..28)?.try_into().ok()?) as usize;
            (28, n)
        }
        _ => return None,
    };
    let raw = bytes.get(start..start + chars * 2).or_else(|| bytes.get(start..))?;
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    let original = String::from_utf16(&units).ok()?;
    if original.is_empty() {
        return None;
    }
    Some(RecycleInfo { original, deleted, size })
}

/// `$I` 紀錄檔對應的項目名稱（`$IAB12CD.txt` → `$RAB12CD.txt`）。
pub fn data_name_for(info_name: &str) -> Option<String> {
    info_name.strip_prefix("$I").map(|rest| format!("$R{rest}"))
}

/// 在候選紀錄中挑出要還原的那一個：原路徑相同、刪除時間在 [since, until] 之內，取最晚刪除的。
pub fn pick_restore(candidates: &[RecycleInfo], original: &str, since: u64, until: u64) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| paths::eq_ignore_case(paths::trim_end_sep(&c.original), paths::trim_end_sep(original)))
        .filter(|(_, c)| c.deleted >= since && c.deleted <= until)
        .max_by_key(|(_, c)| c.deleted)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapped_names_can_be_undone() {
        let pairs = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let disk = |names: &'static [&'static str]| move |p: &str| names.iter().any(|n| paths::eq_ignore_case(n, p));
        // 互換、接龍：原本的名稱被這批裡的另一個佔著
        let swap = pairs(&[("C:\\a\\甲", "C:\\a\\乙"), ("C:\\a\\乙", "C:\\a\\甲")]);
        assert_eq!(restorable(swap.clone(), disk(&["C:\\a\\甲", "C:\\a\\乙"])), swap);
        let chain = pairs(&[("C:\\a\\1", "C:\\a\\2"), ("C:\\a\\2", "C:\\a\\3")]);
        assert_eq!(restorable(chain.clone(), disk(&["C:\\a\\2", "C:\\a\\3"])), chain);
        // 只改大小寫
        let case = pairs(&[("C:\\a\\abc", "C:\\a\\ABC")]);
        assert_eq!(restorable(case.clone(), disk(&["C:\\a\\ABC"])), case);
        // 接龍的後面那個改不回去（原本的名稱被別的項目用掉了），前面那個也跟著改不回去
        let blocked = pairs(&[("C:\\a\\1", "C:\\a\\2"), ("C:\\a\\2", "C:\\a\\3"), ("C:\\a\\x", "C:\\a\\y")]);
        assert_eq!(restorable(blocked, disk(&["C:\\a\\1", "C:\\a\\2", "C:\\a\\3", "C:\\a\\y"])), pairs(&[("C:\\a\\x", "C:\\a\\y")]));
        // 改名後的項目不見了
        assert!(restorable(pairs(&[("C:\\a\\1", "C:\\a\\2")]), disk(&[])).is_empty());
    }

    fn info_v2(path: &str, deleted: u64, size: u64) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(2u64.to_le_bytes());
        b.extend(size.to_le_bytes());
        b.extend(deleted.to_le_bytes());
        let units: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        b.extend((units.len() as u32).to_le_bytes());
        for u in units {
            b.extend(u.to_le_bytes());
        }
        b
    }

    fn info_v1(path: &str, deleted: u64) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(1u64.to_le_bytes());
        b.extend(42u64.to_le_bytes());
        b.extend(deleted.to_le_bytes());
        let mut units: Vec<u16> = path.encode_utf16().collect();
        units.resize(260, 0);
        for u in units {
            b.extend(u.to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_both_versions() {
        let v2 = parse_recycle_info(&info_v2(r"C:\Users\pity0\Desktop\報告.docx", 133_000_000_000_000_000, 1234)).unwrap();
        assert_eq!(v2.original, r"C:\Users\pity0\Desktop\報告.docx");
        assert_eq!(v2.deleted, 133_000_000_000_000_000);
        assert_eq!(v2.size, 1234);
        let v1 = parse_recycle_info(&info_v1(r"D:\舊資料", 5)).unwrap();
        assert_eq!(v1.original, r"D:\舊資料");
        assert_eq!(v1.size, 42);
        assert_eq!(parse_recycle_info(&[0u8; 10]), None);
        let mut bad = info_v2("x", 1, 1);
        bad[0] = 9;
        assert_eq!(parse_recycle_info(&bad), None);
        assert_eq!(parse_recycle_info(&info_v2("", 1, 1)), None);
    }

    #[test]
    fn data_names() {
        assert_eq!(data_name_for("$IAB12CD.txt").as_deref(), Some("$RAB12CD.txt"));
        assert_eq!(data_name_for("$IXYZ").as_deref(), Some("$RXYZ"));
        assert_eq!(data_name_for("$RAB12CD.txt"), None);
        assert_eq!(data_name_for("desktop.ini"), None);
    }

    #[test]
    fn picks_newest_within_window() {
        let c = vec![
            RecycleInfo { original: r"C:\a\x.txt".into(), deleted: 100, size: 0 },
            RecycleInfo { original: r"C:\A\X.TXT".into(), deleted: 300, size: 0 },
            RecycleInfo { original: r"C:\a\x.txt".into(), deleted: 900, size: 0 },
            RecycleInfo { original: r"C:\a\y.txt".into(), deleted: 350, size: 0 },
        ];
        assert_eq!(pick_restore(&c, r"C:\a\x.txt", 200, 500), Some(1));
        assert_eq!(pick_restore(&c, r"C:\a\x.txt", 0, 1000), Some(2));
        assert_eq!(pick_restore(&c, r"C:\a\x.txt", 400, 800), None);
        assert_eq!(pick_restore(&c, r"C:\a\z.txt", 0, 1000), None);
    }

    #[test]
    fn move_pairs_skip_same_folder() {
        let src = vec![r"C:\a\x.txt".to_string(), r"C:\b\y".to_string(), r"C:\dest\z.txt".to_string()];
        let pairs = move_pairs(&src, r"C:\dest");
        assert_eq!(pairs, vec![(r"C:\a\x.txt".to_string(), r"C:\dest\x.txt".to_string()), (r"C:\b\y".to_string(), r"C:\dest\y".to_string())]);
        assert_eq!(move_pairs(&src, r"C:\dest\").len(), 2);
    }

    #[test]
    fn move_onto_existing_name_is_checked() {
        let stamp = |size, modified| Stamp { size, modified };
        // 目的地原本就有 same.txt（另一個檔案）和資料夾 dir
        let before = |p: &str| match p {
            r"C:\dest\same.txt" => Some((false, stamp(5, 100))),
            r"C:\dest\dir" | r"C:\a\dir" => Some((true, stamp(0, 7))),
            r"C:\a\same.txt" => Some((false, stamp(9, 200))),
            r"C:\a\new.txt" => Some((false, stamp(1, 1))),
            _ => None,
        };
        let src = [r"C:\a\new.txt", r"C:\a\same.txt", r"C:\a\dir"].map(String::from);
        let m = before_move(&src, r"C:\dest", before);
        // 資料夾是合併，不能整個搬回來
        assert_eq!(m.items.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), [r"C:\a\new.txt", r"C:\a\same.txt"]);
        assert_eq!(m.expect.get(r"C:\a\same.txt"), Some(&stamp(9, 200)));
        assert!(!m.expect.contains_key(r"C:\a\new.txt"));
        let check = |now| is_moved_item(r"C:\a\same.txt", r"C:\dest\same.txt", m.expect.get(r"C:\a\same.txt"), now);
        // 覆蓋：目的地現在是來源那個檔案
        assert!(check(Some((false, stamp(9, 200)))));
        // 兩個都保留：那個名字底下還是原本的檔案
        assert!(!check(Some((false, stamp(5, 100)))));
        assert!(!check(None));
        // 同一磁碟改路徑時間不會變；跨磁碟容許 2 秒
        let want = stamp(9, 10_000_000_000);
        let near = Some((false, stamp(9, 11_000_000_000)));
        assert!(!is_moved_item(r"C:\a\x", r"C:\b\x", Some(&want), near));
        assert!(is_moved_item(r"C:\a\x", r"E:\b\x", Some(&want), near));
        assert!(is_moved_item(r"C:\a\x", r"C:\b\x", None, None));
    }

    #[test]
    fn two_sources_with_one_name_are_checked() {
        let stat = |p: &str| match p {
            r"C:\a\x.txt" => Some((false, Stamp { size: 1, modified: 1 })),
            r"C:\b\X.txt" => Some((false, Stamp { size: 2, modified: 2 })),
            _ => None,
        };
        let m = before_move(&[r"C:\a\x.txt".to_string(), r"C:\b\X.txt".to_string()], r"C:\dest", stat);
        assert_eq!(m.items.len(), 2);
        assert_eq!(m.expect.len(), 2);
    }

    #[test]
    fn history_is_bounded_and_skips_empty() {
        let mut h = History::default();
        h.push(Action::Move { items: vec![], expect: HashMap::new() });
        h.push(Action::Recycle { items: vec![], since: 0, until: 0 });
        assert!(h.is_empty());
        for i in 0..(MAX_UNDO + 5) {
            h.push(Action::Rename { from: format!("a{i}"), to: format!("b{i}") });
        }
        assert_eq!(h.len(), MAX_UNDO);
        assert_eq!(h.pop(), Some(Action::Rename { from: format!("a{}", MAX_UNDO + 4), to: format!("b{}", MAX_UNDO + 4) }));
        assert_eq!(h.last().map(|a| a.label()), Some("重新命名".to_string()));
    }

    #[test]
    fn labels() {
        let one = Action::Move { items: vec![("a".into(), "b".into())], expect: HashMap::new() };
        assert_eq!(one.label(), "移動");
        let many = Action::Recycle { items: vec!["a".into(), "b".into(), "c".into()], since: 0, until: 0 };
        assert!(!Action::Renames { items: vec![("a".into(), "b".into()), ("c".into(), "d".into())] }.label().is_empty());
        let mut h = History::default();
        h.push(Action::Renames { items: vec![] });
        assert!(h.is_empty());
        assert_eq!(many.label(), "刪除 3 個項目");
    }

    #[test]
    fn filetime_is_plausible() {
        // 2020 年之後、2200 年之前
        let now = filetime_now();
        assert!(now > 132_223_104_000_000_000);
        assert!(now < 195_000_000_000_000_000);
    }

    #[test]
    fn created_items_and_their_first_name() {
        let stamp = Stamp { size: 0, modified: 5 };
        let mut h = History::default();
        // 「新增 ▸」：Windows 先要求選取、再要求改名，只記一筆
        h.created("C:\\a\\新增文字文件.txt", false, stamp, false);
        h.created("C:\\A\\新增文字文件.TXT", false, Stamp { size: 9, modified: 9 }, true);
        assert_eq!(h.len(), 1);
        assert_eq!(h.last().unwrap().label(), "新增檔案");
        assert!(h.is_naming("c:\\a\\新增文字文件.txt"));
        // 第一次取名算同一筆
        assert!(h.renamed("C:\\a\\新增文字文件.txt", "C:\\a\\筆記.txt"));
        assert_eq!(h.last(), Some(&Action::Created { path: "C:\\a\\筆記.txt".into(), is_dir: false, stamp, naming: false }));
        // 之後按 F2 再改名：另外一筆
        assert!(!h.renamed("C:\\a\\筆記.txt", "C:\\a\\筆記2.txt"));
        // 沒改名就離開改名框，之後的改名也是另外一筆
        h.created("C:\\a\\新增資料夾", true, Stamp::default(), true);
        h.naming_done("C:\\a\\新增資料夾");
        assert!(!h.is_naming("C:\\a\\新增資料夾"));
        assert!(!h.renamed("C:\\a\\新增資料夾", "C:\\a\\x"));
        assert_eq!(h.len(), 2);
        assert_eq!(h.last().unwrap().label(), "新增資料夾");
    }

    #[test]
    fn created_item_state() {
        let stamp = Stamp { size: 0, modified: 5 };
        // 資料夾：空的才算沒動過（修改時間不管）
        assert_eq!(created_state(true, stamp, Some((true, Stamp { size: 0, modified: 99 })), true), CreatedState::Untouched);
        assert_eq!(created_state(true, stamp, Some((true, stamp)), false), CreatedState::Changed);
        // 檔案：大小和修改時間都一樣
        assert_eq!(created_state(false, stamp, Some((false, stamp)), false), CreatedState::Untouched);
        assert_eq!(created_state(false, stamp, Some((false, Stamp { size: 1, modified: 5 })), false), CreatedState::Changed);
        assert_eq!(created_state(false, stamp, Some((false, Stamp { size: 0, modified: 6 })), false), CreatedState::Changed);
        // 不在了，或同一個名字換成另一種項目
        assert_eq!(created_state(false, stamp, None, false), CreatedState::Gone);
        assert_eq!(created_state(false, stamp, Some((true, stamp)), false), CreatedState::Gone);
        assert_eq!(created_state(true, stamp, Some((false, stamp)), false), CreatedState::Gone);
    }

    #[test]
    fn new_folder_follows_its_rename() {
        let mut h = History::default();
        h.push(Action::NewFolder { dir: "C:\\a".into(), folder: "C:\\a\\新增資料夾".into(), names: vec![] });
        assert!(h.is_empty(), "沒有搬任何項目不記");
        h.push(Action::NewFolder { dir: "C:\\a".into(), folder: "C:\\a\\新增資料夾".into(), names: vec!["x.txt".into()] });
        assert!(h.renamed("C:\\A\\新增資料夾", "C:\\a\\報告"));
        assert_eq!(h.last(), Some(&Action::NewFolder { dir: "C:\\a".into(), folder: "C:\\a\\報告".into(), names: vec!["x.txt".into()] }));
        // 改的不是那個資料夾：照常另外記
        assert!(!h.renamed("C:\\a\\x.txt", "C:\\a\\y.txt"));
        assert_eq!(h.len(), 1);
        assert!(!h.last().unwrap().label().is_empty());
    }
}
