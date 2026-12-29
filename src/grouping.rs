//! 詳細資料檢視的「分組方式」（和檔案總管一樣：名稱、修改日期、類型、大小、建立日期）。
//!
//! 清單是虛擬清單（列號對應到分頁的項目），分組就是在列裡插入標題列：標題列的值帶著 [`HEADER`] 位元，
//! 其他列照舊是項目的索引。收合的組只留標題。組內保持清單目前的排序。

use crate::entry::Entry;
use crate::sorting;
use std::collections::{BTreeMap, HashSet};

/// 列的值帶這個位元就是標題列，其餘位元是第幾組
pub const HEADER: u32 = 1 << 31;

/// 這個列值是哪一組的標題（不是標題列回傳 None）
pub fn header_of(row: u32) -> Option<usize> {
    (row & HEADER != 0).then_some((row & !HEADER) as usize)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupBy {
    #[default]
    None,
    Name,
    Modified,
    Type,
    Size,
    Created,
}

impl GroupBy {
    pub const ALL: [GroupBy; 6] = [GroupBy::None, GroupBy::Name, GroupBy::Modified, GroupBy::Type, GroupBy::Size, GroupBy::Created];

    /// 存在資料夾檢視記錄裡的字
    pub fn as_str(self) -> &'static str {
        match self {
            GroupBy::None => "None",
            GroupBy::Name => "Name",
            GroupBy::Modified => "Modified",
            GroupBy::Type => "Type",
            GroupBy::Size => "Size",
            GroupBy::Created => "Created",
        }
    }

    pub fn parse(s: &str) -> Option<GroupBy> {
        GroupBy::ALL.into_iter().find(|g| g.as_str().eq_ignore_ascii_case(s))
    }

    /// 剛選這個分組方式時的方向：日期從新的開始
    pub fn default_desc(self) -> bool {
        matches!(self, GroupBy::Modified | GroupBy::Created)
    }
}

/// 日期分組的分界（本地時間各天 0 點的 FILETIME）
#[derive(Clone, Copy, Debug, Default)]
pub struct DateBounds {
    pub tomorrow: u64,
    pub today: u64,
    pub yesterday: u64,
    pub week: u64,
    pub last_week: u64,
    pub month: u64,
    pub last_month: u64,
    pub year: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// 記住哪些組收合著用的鍵
    pub key: String,
    pub label: String,
    pub count: usize,
    pub collapsed: bool,
    /// 標題在清單上的列號
    pub row: usize,
}

/// 日期落在哪一段：數字越大越新
fn date_rank(t: u64, b: &DateBounds) -> u8 {
    if t >= b.tomorrow {
        8
    } else if t >= b.today {
        7
    } else if t >= b.yesterday {
        6
    } else if t >= b.week {
        5
    } else if t >= b.last_week {
        4
    } else if t >= b.month {
        3
    } else if t >= b.last_month {
        2
    } else if t >= b.year {
        1
    } else {
        0
    }
}

fn date_label(rank: u8) -> &'static str {
    match rank {
        8 => tr!("之後", "Later", "これより後"),
        7 => tr!("今天", "Today", "今日"),
        6 => tr!("昨天", "Yesterday", "昨日"),
        5 => tr!("這週初", "Earlier this week", "今週"),
        4 => tr!("上週", "Last week", "先週"),
        3 => tr!("這個月初", "Earlier this month", "今月"),
        2 => tr!("上個月", "Last month", "先月"),
        1 => tr!("今年初", "Earlier this year", "今年"),
        _ => tr!("很久以前", "A long time ago", "かなり前"),
    }
}

fn name_rank(name: &str) -> u8 {
    let Some(c) = name.chars().next() else { return 0 };
    match c.to_ascii_uppercase() {
        '0'..='9' => 1,
        'A'..='H' => 2,
        'I'..='P' => 3,
        'Q'..='Z' => 4,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => 5,
        c if c.is_alphabetic() => 6,
        _ => 0,
    }
}

fn name_label(rank: u8) -> &'static str {
    match rank {
        1 => "0 – 9",
        2 => "A – H",
        3 => "I – P",
        4 => "Q – Z",
        5 => tr!("中文字", "Chinese characters", "漢字"),
        6 => tr!("其他文字", "Other letters", "その他の文字"),
        _ => tr!("符號", "Symbols", "記号"),
    }
}

/// `dir`：資料夾算出來的大小（「檢視 › 顯示 › 資料夾大小」打開時才有）；還不知道的資料夾是「未指定」
pub fn size_rank(e: &Entry, dir: Option<u64>) -> u8 {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    match e.size().or(dir) {
        None => 0,
        Some(0) => 1,
        Some(n) if n <= 16 * KB => 2,
        Some(n) if n <= MB => 3,
        Some(n) if n <= 128 * MB => 4,
        Some(n) if n <= GB => 5,
        Some(n) if n <= 4 * GB => 6,
        Some(_) => 7,
    }
}

fn size_label(rank: u8) -> &'static str {
    match rank {
        0 => tr!("未指定", "Unspecified", "指定なし"),
        1 => tr!("空的（0 KB）", "Empty (0 KB)", "空（0 KB）"),
        2 => tr!("很小（0 – 16 KB）", "Tiny (0 – 16 KB)", "極小（0 – 16 KB）"),
        3 => tr!("小（16 KB – 1 MB）", "Small (16 KB – 1 MB)", "小（16 KB – 1 MB）"),
        4 => tr!("中（1 – 128 MB）", "Medium (1 – 128 MB)", "中（1 – 128 MB）"),
        5 => tr!("大（128 MB – 1 GB）", "Large (128 MB – 1 GB)", "大（128 MB – 1 GB）"),
        6 => tr!("很大（1 – 4 GB）", "Huge (1 – 4 GB)", "特大（1 – 4 GB）"),
        _ => tr!("超大（超過 4 GB）", "Gigantic (over 4 GB)", "超特大（4 GB 超）"),
    }
}

/// 項目屬於哪一段。類型以名稱分（`rank` 固定 0），其他用數字（也是順序）
fn bucket(e: &Entry, by: GroupBy, bounds: &DateBounds, dir: &dyn Fn(&Entry) -> Option<u64>) -> (u8, Option<String>) {
    match by {
        GroupBy::Modified => (date_rank(e.modified, bounds), None),
        GroupBy::Created => (date_rank(e.created, bounds), None),
        GroupBy::Name => (name_rank(&e.name), None),
        GroupBy::Size => (size_rank(e, if e.is_dir { dir(e) } else { None }), None),
        GroupBy::Type => (0, Some(e.type_label())),
        GroupBy::None => (0, None),
    }
}

/// 項目所在組的鍵（[`Group::key`]）：展開某個項目所在的組時用
pub fn key_of(e: &Entry, by: GroupBy, bounds: &DateBounds, dir: &dyn Fn(&Entry) -> Option<u64>) -> String {
    match bucket(e, by, bounds, dir) {
        (_, Some(kind)) => format!("Type:{kind}"),
        (rank, None) => format!("{}:{rank}", by.as_str()),
    }
}

/// 把 `shown`（要顯示的項目索引，已依清單的排序）分組。回傳各組和清單的列。`by` 是 None 時不要呼叫
pub fn build(entries: &[Entry], shown: impl Iterator<Item = u32>, by: GroupBy, desc: bool, bounds: &DateBounds, collapsed: &HashSet<String>, dir: &dyn Fn(&Entry) -> Option<u64>) -> (Vec<Group>, Vec<u32>) {
    // 數字分組（日期、名稱、大小）：鍵就是順序
    let mut ranked: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
    // 類型：以類型名稱分，之後依名稱排
    let mut typed: std::collections::HashMap<String, Vec<u32>> = Default::default();
    for i in shown {
        let Some(e) = entries.get(i as usize) else { continue };
        match bucket(e, by, bounds, dir) {
            (_, Some(kind)) => typed.entry(kind).or_default().push(i),
            (rank, None) => ranked.entry(rank).or_default().push(i),
        }
    }
    let mut parts: Vec<(String, String, Vec<u32>)> = ranked
        .into_iter()
        .map(|(rank, items)| {
            let label = match by {
                GroupBy::Modified | GroupBy::Created => date_label(rank),
                GroupBy::Name => name_label(rank),
                _ => size_label(rank),
            };
            (format!("{}:{rank}", by.as_str()), label.to_string(), items)
        })
        .collect();
    let mut types: Vec<(String, Vec<u32>)> = typed.into_iter().collect();
    types.sort_by(|a, b| sorting::name_cmp(&a.0, &b.0));
    parts.extend(types.into_iter().map(|(label, items)| (format!("Type:{label}"), label, items)));
    if desc {
        parts.reverse();
    }
    let mut groups = Vec::with_capacity(parts.len());
    let mut rows = Vec::new();
    for (key, label, items) in parts {
        let folded = collapsed.contains(&key);
        rows.push(HEADER | groups.len() as u32);
        groups.push(Group { key, label, count: items.len(), collapsed: folded, row: rows.len() - 1 });
        if !folded {
            rows.extend(items);
        }
    }
    (groups, rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::sample;

    fn bounds() -> DateBounds {
        DateBounds { tomorrow: 900, today: 800, yesterday: 700, week: 600, last_week: 500, month: 400, last_month: 300, year: 200 }
    }

    fn run(entries: &[Entry], by: GroupBy, desc: bool, collapsed: &[&str]) -> Vec<String> {
        run_with(entries, by, desc, collapsed, None)
    }

    fn run_with(entries: &[Entry], by: GroupBy, desc: bool, collapsed: &[&str], dir_size: Option<u64>) -> Vec<String> {
        let collapsed = collapsed.iter().map(|s| s.to_string()).collect();
        let (groups, rows) = build(entries, 0..entries.len() as u32, by, desc, &bounds(), &collapsed, &|e| dir_size.filter(|_| e.name == "資料"));
        rows.iter()
            .map(|&r| match header_of(r) {
                Some(g) => format!("[{} {}]", groups[g].label, groups[g].count),
                None => entries[r as usize].name.clone(),
            })
            .collect()
    }

    #[test]
    fn dates_group_from_newest_and_keep_the_list_order() {
        let e = vec![sample("old", false, 1, 100), sample("b", false, 1, 850), sample("a", false, 1, 810), sample("week", false, 1, 650)];
        assert_eq!(run(&e, GroupBy::Modified, true, &[]), ["[今天 2]", "b", "a", "[這週初 1]", "week", "[很久以前 1]", "old"]);
        assert_eq!(run(&e, GroupBy::Modified, false, &["Modified:7"]), ["[很久以前 1]", "old", "[這週初 1]", "week", "[今天 2]"]);
    }

    #[test]
    fn folders_join_the_size_groups_once_their_size_is_known() {
        let e = vec![sample("資料", true, 0, 0), sample("a.txt", false, 5, 0)];
        assert_eq!(run(&e, GroupBy::Size, false, &[]), ["[未指定 1]", "資料", "[很小（0 – 16 KB） 1]", "a.txt"]);
        assert_eq!(run_with(&e, GroupBy::Size, false, &[], Some(10)), ["[很小（0 – 16 KB） 2]", "資料", "a.txt"]);
        assert_eq!(run_with(&e, GroupBy::Size, false, &[], Some(0))[0], "[空的（0 KB） 1]");
    }

    #[test]
    fn names_sizes_and_types() {
        let e = vec![sample("資料", true, 0, 0), sample("Zed.txt", false, 0, 0), sample("2025.txt", false, 20_000, 0), sample("alpha.png", false, 5, 0), sample("_x.png", false, 5 * 1024 * 1024 * 1024, 0)];
        assert_eq!(run(&e, GroupBy::Name, false, &[]), ["[符號 1]", "_x.png", "[0 – 9 1]", "2025.txt", "[A – H 1]", "alpha.png", "[Q – Z 1]", "Zed.txt", "[中文字 1]", "資料"]);
        let sizes = run(&e, GroupBy::Size, false, &[]);
        assert_eq!(sizes[0], "[未指定 1]");
        assert_eq!(sizes[2], "[空的（0 KB） 1]");
        assert_eq!(sizes[sizes.len() - 2], "[超大（超過 4 GB） 1]");
        let types = run(&e, GroupBy::Type, false, &[]);
        assert_eq!(types.iter().filter(|r| r.starts_with('[')).count(), 3);
        assert_eq!(GroupBy::parse("created"), Some(GroupBy::Created));
        assert_eq!(header_of(HEADER | 3), Some(3));
        assert_eq!(header_of(3), None);
    }
}
