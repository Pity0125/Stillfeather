//! 批次重新命名：選多個項目按 F2。尋找取代（可以區分大小寫、可以連副檔名一起），再加上編號（前面或後面），
//! 對話方塊即時列出改名前後的對照，有問題的（名稱無效、互相重複、和資料夾裡其他項目同名）標出來、不改。
//!
//! 實際改名時，目標名稱剛好是這批另一個項目原本的名稱（例如 a、b 互換，或「1、2、3」整批往後編號）時，
//! 先把那些項目改成暫時的名稱，其他的改完後再改成最後的名稱（[`steps`]）。復原時用同樣的方法反過來改。
//! 介面在 `src/win/batchrename.rs`。

use crate::paths;
use std::collections::{HashMap, HashSet};

/// 編號加在哪裡
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberAt {
    #[default]
    None,
    Before,
    After,
}

/// 改名的規則
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// 要找的文字；空的時候：「取代為」有寫就整個名稱（不含副檔名）換成它，沒寫就不改
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    /// 尋找取代也套用在副檔名（平常只改副檔名前面的部分）
    pub include_ext: bool,
    pub number: NumberAt,
    pub start: u32,
    /// 編號至少幾位數（不足補 0）
    pub digits: u32,
    /// 編號和名稱之間的文字
    pub separator: String,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule { find: String::new(), replace: String::new(), match_case: false, include_ext: false, number: NumberAt::None, start: 1, digits: 2, separator: "_".into() }
    }
}

/// 要改名的項目
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub dir: String,
    pub name: String,
    pub is_dir: bool,
}

/// 這個項目改不了的原因
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// 新名稱是空的
    Empty,
    /// 有不能用的字元，或結尾是空白、句點
    Invalid,
    /// CON、NUL 等保留名稱
    Reserved,
    /// 和這批另一個項目的新名稱相同
    Duplicate,
    /// 和資料夾裡另一個（不在這批裡的）項目同名
    Exists,
}

impl Problem {
    pub fn label(self) -> &'static str {
        match self {
            Problem::Empty => tr!("名稱是空的", "Name is empty", "名前が空です"),
            Problem::Invalid => tr!("有不能用的字元，或結尾是空白、句點", "Has characters that can't be used, or ends with a space or period", "使用できない文字が含まれているか、末尾がスペースまたはピリオドです"),
            Problem::Reserved => tr!("CON、NUL 等是保留的名稱", "CON, NUL and similar names are reserved", "CON、NULなどは予約された名前です"),
            Problem::Duplicate => tr!("和這批裡另一個新名稱重複", "Same as another new name in this batch", "この一括処理内の別の新しい名前と同じです"),
            Problem::Exists => tr!("資料夾裡已經有這個名稱", "Another item in the folder already has this name", "フォルダー内の別の項目がすでにこの名前を使用しています"),
        }
    }
}

/// 一個項目的結果
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub new_name: String,
    /// 新名稱和原本的完全相同（不必改）
    pub unchanged: bool,
    pub problem: Option<Problem>,
}

impl Planned {
    /// 會真的改名
    pub fn will_rename(&self) -> bool {
        !self.unchanged && self.problem.is_none()
    }
}

/// Windows 比較檔名的方式（不分大小寫）
pub fn name_key(name: &str) -> String {
    paths::fold_case(name)
}

/// 名稱拆成「主檔名」和「.副檔名」：資料夾、沒有句點或只有開頭一個句點（.gitignore）的整個是主檔名
fn split_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn chars_eq(a: char, b: char, match_case: bool) -> bool {
    if match_case {
        a == b
    } else {
        a == b || paths::fold_char(a) == paths::fold_char(b)
    }
}

/// 把 `text` 裡所有的 `find` 換成 `replace`（由左到右、不重疊）
pub fn replace_all(text: &str, find: &str, replace: &str, match_case: bool) -> String {
    if find.is_empty() {
        return text.to_string();
    }
    let hay: Vec<char> = text.chars().collect();
    let needle: Vec<char> = find.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < hay.len() {
        if i + needle.len() <= hay.len() && hay[i..i + needle.len()].iter().zip(&needle).all(|(a, b)| chars_eq(*a, *b, match_case)) {
            out.push_str(replace);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// 第 `index` 個項目（從 0 起）的新名稱
pub fn new_name(name: &str, is_dir: bool, rule: &Rule, index: usize) -> String {
    let (stem, ext) = if rule.include_ext { (name, "") } else { split_ext(name, is_dir) };
    let mut stem = if rule.find.is_empty() {
        if rule.replace.is_empty() {
            stem.to_string()
        } else {
            rule.replace.clone()
        }
    } else {
        replace_all(stem, &rule.find, &rule.replace, rule.match_case)
    };
    if rule.number != NumberAt::None {
        let n = rule.start as u64 + index as u64;
        let width = rule.digits.clamp(1, 9) as usize;
        let num = format!("{n:0width$}");
        // 名稱本身是空的（取代成空白）：只留編號，不留多餘的分隔字
        stem = if stem.is_empty() {
            num
        } else if rule.number == NumberAt::Before {
            format!("{num}{}{stem}", rule.separator)
        } else {
            format!("{stem}{}{num}", rule.separator)
        };
    }
    format!("{stem}{ext}")
}

/// 編號的預設位數：最大的編號有幾位數（至少 2 位，01、02…）
pub fn default_digits(start: u32, count: usize) -> u32 {
    let last = start as u64 + count.saturating_sub(1) as u64;
    (last.to_string().len() as u32).max(2)
}

/// `name` 是不是 `base` 後面加編號：「報告 (2)」
fn is_numbered(name: &str, base: &str) -> bool {
    name.strip_prefix(base).and_then(|r| r.strip_prefix(" (")).and_then(|r| r.strip_suffix(')')).is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n >= 2))
}

/// 名稱本身能不能用。`ext` 是保留下來的副檔名（沒有時給 ""）：只剩副檔名也算空的
pub fn name_problem(new_name: &str, ext: &str) -> Option<Problem> {
    if new_name.trim().is_empty() || (!ext.is_empty() && new_name.len() == ext.len()) {
        Some(Problem::Empty)
    } else if !paths::valid_name(new_name) {
        Some(Problem::Invalid)
    } else if paths::is_reserved_device_name(new_name) {
        Some(Problem::Reserved)
    } else {
        None
    }
}

/// 算出每個項目的新名稱與問題。`exists(dir, name_key)`：資料夾裡有沒有這個名稱的項目（不必管這批裡的項目，這裡會排除）
pub fn plan(items: &[Item], rule: &Rule, exists: impl Fn(&str, &str) -> bool) -> Vec<Planned> {
    let mut out: Vec<Planned> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let new_name = new_name(&it.name, it.is_dir, rule, i);
            let unchanged = new_name == it.name;
            // 副檔名前面的部分變成空的（「a.txt」取代掉 a 只剩「.txt」）也算空的
            let ext = if rule.include_ext { "" } else { split_ext(&it.name, it.is_dir).1 };
            let problem = name_problem(&new_name, ext);
            Planned { new_name, unchanged, problem }
        })
        .collect();
    check_conflicts(items, &mut out, exists);
    out
}

/// 新名稱都決定好之後，標出互相重複、和其他項目同名的（批次重新命名與「用裡面的檔名命名」共用）
fn check_conflicts(items: &[Item], out: &mut [Planned], exists: impl Fn(&str, &str) -> bool) {
    // 這批項目原本的名稱（依資料夾）：改名後會空出來，不算和別人同名
    let olds: HashSet<(String, String)> = items.iter().map(|it| (name_key(&it.dir), name_key(&it.name))).collect();
    // 互相重複：同一個資料夾裡新名稱相同的（不改名的項目也算，它的名稱還在）
    let mut seen: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, (it, p)) in items.iter().zip(out.iter()).enumerate() {
        seen.entry((name_key(&it.dir), name_key(&p.new_name))).or_default().push(i);
    }
    for idx in seen.values().filter(|v| v.len() > 1) {
        for &i in idx {
            // 原本就叫這個名稱、不改的那一個沒有問題；其他的才是重複
            if !out[i].unchanged {
                out[i].problem.get_or_insert(Problem::Duplicate);
            }
        }
    }
    // 和資料夾裡其他項目同名（只改大小寫時是同一個項目）
    for (it, p) in items.iter().zip(out.iter_mut()) {
        if p.problem.is_some() || p.unchanged {
            continue;
        }
        let key = name_key(&p.new_name);
        if key == name_key(&it.name) {
            continue;
        }
        let dir = name_key(&it.dir);
        if !olds.contains(&(dir, key.clone())) && exists(&it.dir, &key) {
            p.problem = Some(Problem::Exists);
        }
    }
    // 這批裡有問題、不會改名的項目還佔著原本的名稱：要改成那個名稱的也改不了。
    // 這又讓那一個留在原地、佔著它的名稱，一個接一個往下找（整批往後編號時會一路連到底，只走一遍）。
    let mut wanting: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, (it, p)) in items.iter().zip(out.iter()).enumerate() {
        let key = name_key(&p.new_name);
        if p.will_rename() && key != name_key(&it.name) {
            wanting.entry((name_key(&it.dir), key)).or_default().push(i);
        }
    }
    let mut stuck: Vec<usize> = (0..out.len()).filter(|&i| out[i].problem.is_some()).collect();
    while let Some(i) = stuck.pop() {
        let Some(blocked) = wanting.remove(&(name_key(&items[i].dir), name_key(&items[i].name))) else { continue };
        for j in blocked {
            if out[j].problem.is_none() {
                out[j].problem = Some(Problem::Exists);
                stuck.push(j);
            }
        }
    }
}

/// 名稱已經各自決定好的改名表（「用裡面的檔名命名」）：`auto` 是算出來的名稱（None：不改），`typed` 是使用者
/// 手動改的（優先）。算出來的名稱和同一個位置的其他項目同名時自動加 (2)、(3)；手動改的照打的，有問題就標出來
pub fn plan_names(items: &[Item], auto: &[Option<String>], typed: &[Option<String>], exists: impl Fn(&str, &str) -> bool) -> Vec<Planned> {
    let dir_keys: Vec<String> = items.iter().map(|it| name_key(&it.dir)).collect();
    let wanted: Vec<&str> = (0..items.len()).map(|i| typed[i].as_deref().or(auto[i].as_deref()).unwrap_or(&items[i].name)).collect();
    // 會改名的項目空出原本的名稱（手動打了不能用的名稱的不會改）
    let leaving: HashSet<(String, String)> = (0..items.len())
        .filter(|&i| wanted[i] != items[i].name && typed[i].as_deref().is_none_or(|t| name_problem(t, "").is_none()))
        .map(|i| (dir_keys[i].clone(), name_key(&items[i].name)))
        .collect();
    // 先佔位：不改名的留著原名，手動打的用打的
    let mut taken: HashSet<(String, String)> =
        (0..items.len()).filter(|&i| typed[i].is_some() || wanted[i] == items[i].name).map(|i| (dir_keys[i].clone(), name_key(wanted[i]))).collect();
    let mut names: Vec<String> = wanted.iter().map(|s| s.to_string()).collect();
    let used = |i: usize, key: &(String, String), taken: &HashSet<(String, String)>| {
        taken.contains(key) || (key.1 != name_key(&items[i].name) && !leaving.contains(key) && exists(&items[i].dir, &key.1))
    };
    // 本來就叫「名稱 (2)」、而那個名稱別人也要用或已經有了的，留著自己的名稱，不要換成 (3)
    let mut wanting: HashMap<(String, String), usize> = HashMap::new();
    for i in 0..items.len() {
        *wanting.entry((dir_keys[i].clone(), name_key(wanted[i]))).or_default() += 1;
    }
    for i in 0..items.len() {
        if typed[i].is_some() || !is_numbered(&name_key(&items[i].name), &name_key(wanted[i])) {
            continue;
        }
        let base = (dir_keys[i].clone(), name_key(wanted[i]));
        let rival = wanting[&base] > 1;
        if rival || used(i, &base, &taken) {
            names[i] = items[i].name.clone();
            taken.insert((dir_keys[i].clone(), name_key(&names[i])));
        }
    }
    // 同一個名稱下一個要試的號碼：試過的都佔掉了，不必每次從 (2) 找起（幾千個資料夾同名時差很多）
    let mut next: HashMap<(String, String), usize> = HashMap::new();
    for i in 0..items.len() {
        if typed[i].is_some() || names[i] == items[i].name {
            continue;
        }
        let dir = &dir_keys[i];
        let base = names[i].clone();
        if used(i, &(dir.clone(), name_key(&base)), &taken) {
            let n = next.entry((dir.clone(), name_key(&base))).or_insert(2);
            loop {
                names[i] = format!("{base} ({n})");
                *n += 1;
                if !used(i, &(dir.clone(), name_key(&names[i])), &taken) {
                    break;
                }
            }
        }
        taken.insert((dir.clone(), name_key(&names[i])));
    }
    let mut out: Vec<Planned> = items
        .iter()
        .zip(names)
        .map(|(it, new_name)| {
            let unchanged = new_name == it.name;
            let problem = if unchanged { None } else { name_problem(&new_name, "") };
            Planned { new_name, unchanged, problem }
        })
        .collect();
    check_conflicts(items, &mut out, exists);
    out
}

/// 依序要做的改名（完整路徑）：目標剛好是這批另一個項目原本的名稱時，先改成暫時的名稱（`temp(i)` 是第 i 個的暫時路徑），
/// 其他的改完再改成最後的名稱。只改大小寫的不必繞。回傳（來源, 目的地, 這一步完成後第 i 個項目就改好了）。
pub fn steps(pairs: &[(String, String)], temp: impl Fn(usize) -> String) -> Vec<(String, String, Option<usize>)> {
    let sources: HashMap<String, usize> = pairs.iter().enumerate().map(|(i, (from, _))| (name_key(from), i)).collect();
    let needs_temp: Vec<bool> = pairs.iter().enumerate().map(|(i, (_, to))| sources.get(&name_key(to)).is_some_and(|j| *j != i)).collect();
    let mut out = Vec::new();
    for (i, (from, _)) in pairs.iter().enumerate() {
        if needs_temp[i] {
            out.push((from.clone(), temp(i), None));
        }
    }
    for (i, (from, to)) in pairs.iter().enumerate() {
        if !needs_temp[i] {
            out.push((from.clone(), to.clone(), Some(i)));
        }
    }
    for (i, (_, to)) in pairs.iter().enumerate() {
        if needs_temp[i] {
            out.push((temp(i), to.clone(), Some(i)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> Item {
        Item { dir: r"C:\相片".into(), name: name.into(), is_dir: false }
    }

    #[test]
    fn find_and_replace() {
        let r = Rule { find: "img".into(), replace: "旅行".into(), ..Rule::default() };
        assert_eq!(new_name("IMG_0001.JPG", false, &r, 0), "旅行_0001.JPG");
        // 副檔名預設不動
        let r = Rule { find: "jpg".into(), replace: "png".into(), ..Rule::default() };
        assert_eq!(new_name("jpg sample.jpg", false, &r, 0), "png sample.jpg");
        let r = Rule { include_ext: true, ..r };
        assert_eq!(new_name("jpg sample.jpg", false, &r, 0), "png sample.png");
        // 區分大小寫
        let r = Rule { find: "a".into(), replace: "b".into(), match_case: true, ..Rule::default() };
        assert_eq!(new_name("AaA.txt", false, &r, 0), "AbA.txt");
        // 資料夾整個名稱都是主檔名
        let r = Rule { find: ".".into(), replace: "-".into(), ..Rule::default() };
        assert_eq!(new_name("v1.2", true, &r, 0), "v1-2");
        assert_eq!(replace_all("aaa", "aa", "b", true), "ba");
        assert_eq!(replace_all("Straße", "STRASSE", "x", false), "Straße");
    }

    #[test]
    fn folder_names_are_numbered_and_checked() {
        let folder = |dir: &str, name: &str| Item { dir: dir.into(), name: name.into(), is_dir: true };
        let at = |name: &str| folder(r"C:\案子", name);
        let some = |s: &str| Some(s.to_string());
        let items = [at("A"), at("B"), at("空的"), at("春日咖啡 (2)"), at("E")];
        let auto = [some("春日咖啡"), some("春日咖啡"), None, some("春日咖啡"), some("舊案")];
        let sibling = |_: &str, key: &str| key == name_key("舊案") || items.iter().any(|i| name_key(&i.name) == key);
        let names = |out: &[Planned]| out.iter().map(|p| p.new_name.clone()).collect::<Vec<_>>();
        let out = plan_names(&items, &auto, &vec![None; 5], sibling);
        assert_eq!(names(&out), ["春日咖啡", "春日咖啡 (3)", "空的", "春日咖啡 (2)", "舊案 (2)"]);
        assert!(out.iter().all(|p| p.problem.is_none()));
        assert!(out[2].unchanged && out[3].unchanged);
        // 手動改的照打的；不能用的、和別人同名的標出來
        let typed = [some("春:日"), some("E"), None, None, None];
        let out = plan_names(&items, &auto, &typed, sibling);
        assert_eq!(out[0].problem, Some(Problem::Invalid));
        assert_eq!((out[1].new_name.as_str(), out[1].problem), ("E", None));
        assert_eq!(names(&out)[3..], ["春日咖啡", "舊案 (2)"]);
        let typed = [some("舊案"), None, None, None, None];
        assert_eq!(plan_names(&items, &auto, &typed, sibling)[0].problem, Some(Problem::Exists));
        // 不同資料夾的同一個名稱不用編號；只差大小寫也算改名
        let items = [folder(r"C:\甲", "1"), folder(r"C:\乙", "2"), folder(r"C:\乙", "abc")];
        let auto = [some("合約"), some("合約"), some("ABC")];
        let out = plan_names(&items, &auto, &vec![None; 3], |_, key| key == "abc");
        assert_eq!(names(&out), ["合約", "合約", "ABC"]);
        assert!(out.iter().all(|p| p.will_rename()));
    }

    #[test]
    fn numbering() {
        let r = Rule { number: NumberAt::After, start: 1, digits: 2, ..Rule::default() };
        assert_eq!(new_name("海邊.jpg", false, &r, 0), "海邊_01.jpg");
        assert_eq!(new_name("海邊.jpg", false, &r, 10), "海邊_11.jpg");
        let r = Rule { number: NumberAt::Before, separator: " ".into(), start: 9, digits: 1, ..Rule::default() };
        assert_eq!(new_name("a.txt", false, &r, 1), "10 a.txt");
        // 整個名稱換掉再加編號
        let r = Rule { replace: "旅行".into(), number: NumberAt::After, ..Rule::default() };
        assert_eq!(new_name("IMG_0001.HEIC", false, &r, 2), "旅行_03.HEIC");
        // 名稱取代成空的：只留編號
        let r = Rule { find: "IMG_0001".into(), replace: String::new(), number: NumberAt::After, ..Rule::default() };
        assert_eq!(new_name("IMG_0001.jpg", false, &r, 0), "01.jpg");
        assert_eq!(default_digits(1, 9), 2);
        assert_eq!(default_digits(1, 120), 3);
        assert_eq!(default_digits(995, 10), 4);
    }

    #[test]
    fn problems_are_flagged() {
        let items = vec![item("a.txt"), item("b.txt"), item("c.txt"), item("keep.txt")];
        // 全部換成同一個名稱：重複
        let r = Rule { replace: "same".into(), ..Rule::default() };
        let p = plan(&items, &r, |_, _| false);
        assert!(p.iter().all(|x| x.problem == Some(Problem::Duplicate)), "{p:?}");
        // 加編號就不重複
        let r = Rule { number: NumberAt::After, ..r };
        let p = plan(&items, &r, |_, _| false);
        assert!(p.iter().all(Planned::will_rename), "{p:?}");
        // 和資料夾裡其他項目同名；這批原本的名稱不算
        let exists = |_: &str, k: &str| k == name_key("same_01.txt") || k == name_key("b.txt");
        let p = plan(&items, &r, exists);
        assert_eq!(p[0].problem, Some(Problem::Exists));
        assert!(p[1].will_rename());
        // 不能用的字元、保留名稱、空的
        let r = Rule { find: "a".into(), replace: "x?".into(), ..Rule::default() };
        assert_eq!(plan(&items[..1], &r, |_, _| false)[0].problem, Some(Problem::Invalid));
        let r = Rule { replace: "CON".into(), ..Rule::default() };
        assert_eq!(plan(&items[..1], &r, |_, _| false)[0].problem, Some(Problem::Reserved));
        let r = Rule { find: "a".into(), ..Rule::default() };
        assert_eq!(plan(&items[..1], &r, |_, _| false)[0].problem, Some(Problem::Empty));
        // 沒找到的不改（不算問題）
        let r = Rule { find: "zzz".into(), replace: "y".into(), ..Rule::default() };
        let p = plan(&items, &r, |_, _| true);
        assert!(p.iter().all(|x| x.unchanged && x.problem.is_none()));
        // 只改大小寫：同一個項目，不算同名
        let r = Rule { find: "a".into(), replace: "A".into(), match_case: true, ..Rule::default() };
        let p = plan(&items[..1], &r, |_, _| true);
        assert!(p[0].will_rename(), "{p:?}");
        // 新名稱和另一個不改的項目的名稱相同
        let items2 = vec![item("a.txt"), item("b.txt")];
        let r = Rule { find: "a".into(), replace: "b".into(), ..Rule::default() };
        let p = plan(&items2, &r, |_, _| false);
        assert_eq!(p[0].problem, Some(Problem::Duplicate));
        assert!(p[1].unchanged && p[1].problem.is_none());
    }

    #[test]
    fn names_kept_by_items_that_cannot_be_renamed_are_still_taken() {
        // 資料夾裡有 y2.txt、y.txt，還有沒選的 y21.txt：依序加編號（不加分隔字）時 y2 → y21（已經有了，不改），
        // y → y2 原本會被當成可以改（y2 是這批的舊名稱），實際上 y2.txt 留在原地，改名一定失敗
        let items = vec![item("y2.txt"), item("y.txt")];
        let r = Rule { number: NumberAt::After, separator: String::new(), start: 1, digits: 1, ..Rule::default() };
        let p = plan(&items, &r, |_, k| k == name_key("y21.txt"));
        assert_eq!((p[0].new_name.as_str(), p[0].problem), ("y21.txt", Some(Problem::Exists)));
        assert_eq!((p[1].new_name.as_str(), p[1].problem), ("y2.txt", Some(Problem::Exists)));
        // 連鎖：k32 → k321（已經有了）、k3 → k32（k32 留著）、k → k3（k3 也因此留著）
        let items = vec![item("k32.txt"), item("k3.txt"), item("k.txt")];
        let p = plan(&items, &r, |_, k| k == name_key("k321.txt"));
        assert!(p.iter().all(|q| q.problem == Some(Problem::Exists)), "{p:?}");
        // 改到這批另一個項目的舊名稱、那個項目也會改走：仍然可以（例如整批往後編號）
        let items = vec![item("p1.txt"), item("p.txt")];
        let p = plan(&items, &r, |_, _| false);
        assert_eq!(p.iter().map(|q| q.new_name.as_str()).collect::<Vec<_>>(), ["p11.txt", "p2.txt"]);
        let items = vec![item("p.txt"), item("p1.txt")];
        let p = plan(&items, &r, |_, _| false);
        assert_eq!(p.iter().map(|q| (q.new_name.as_str(), q.problem)).collect::<Vec<_>>(), [("p1.txt", None), ("p12.txt", None)]);
    }

    #[test]
    fn swaps_go_through_temporary_names() {
        let pairs = vec![(r"C:\d\a".to_string(), r"C:\d\b".to_string()), (r"C:\d\B".to_string(), r"C:\d\a".to_string()), (r"C:\d\x".to_string(), r"C:\d\y".to_string())];
        let s = steps(&pairs, |i| format!(r"C:\d\tmp{i}"));
        let plain: Vec<(&str, &str, Option<usize>)> = s.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), *c)).collect();
        assert_eq!(
            plain,
            [
                (r"C:\d\a", r"C:\d\tmp0", None),
                (r"C:\d\B", r"C:\d\tmp1", None),
                (r"C:\d\x", r"C:\d\y", Some(2)),
                (r"C:\d\tmp0", r"C:\d\b", Some(0)),
                (r"C:\d\tmp1", r"C:\d\a", Some(1)),
            ]
        );
        // 只改大小寫不繞
        let pairs = vec![(r"C:\d\a.JPG".to_string(), r"C:\d\a.jpg".to_string())];
        assert_eq!(steps(&pairs, |_| unreachable!()).len(), 1);
    }

    #[test]
    fn thousands_of_folders_wanting_the_same_name() {
        // 選很多資料夾時每讀一批就重算一次：同名的編號和「佔住名稱」的連鎖都只能走一遍
        let n = 3000;
        let folder = |name: String| Item { dir: r"C:\a".into(), name, is_dir: true };
        let items: Vec<Item> = (0..n).map(|i| folder(format!("舊{i}"))).collect();
        let auto = vec![Some("春日".to_string()); n];
        let typed = vec![None; n];
        let out = plan_names(&items, &auto, &typed, |_, key| key == "春日 (3)");
        assert!(out.iter().all(|p| p.will_rename()));
        assert_eq!([out[0].new_name.as_str(), out[1].new_name.as_str(), out[2].new_name.as_str()], ["春日", "春日 (2)", "春日 (4)"]);
        assert_eq!(out[n - 1].new_name, format!("春日 ({})", n + 1));
        // 整批往後編號、最後一個被占住：一個擋一個，全部都改不了
        let items: Vec<Item> = (0..n).map(|i| folder(i.to_string())).collect();
        let typed: Vec<Option<String>> = (0..n).map(|i| Some((i + 1).to_string())).collect();
        let out = plan_names(&items, &vec![None; n], &typed, |_, key| key == n.to_string());
        assert!(out.iter().all(|p| p.problem == Some(Problem::Exists)));
    }
}
