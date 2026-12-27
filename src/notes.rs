//! 使用者寫的備註（清單的「備註」欄）。
//!
//! 只記在 Stillfeather 自己的資料裡（設定檔旁的 `notes.json`），不寫進檔案、也不改名稱：
//! 路徑只能用英文的檔案（有些程式遇到中文路徑會出錯）一樣可以寫中文說明。
//!
//! - 以完整路徑記，不分大小寫；在 Stillfeather 裡改名、搬移、複製時跟著走（資料夾連裡面的一起）
//! - 刪到資源回收筒時先收起來，還原或 Ctrl+Z 時拿回來；永久刪除就丟掉
//! - 在 Stillfeather 以外改名或搬走的不會跟著（備註留在原來的路徑）

use crate::entry::Entry;
use crate::json::{self, Value};
use crate::paths;
use crate::plan::Stamp;
use std::collections::HashMap;
use std::sync::Arc;

pub const FILE_NAME: &str = "notes.json";
/// 一則備註最多幾個字
pub const MAX_CHARS: usize = 500;
/// 最多記幾則
pub const MAX_NOTES: usize = 20_000;
/// 收起來的（刪到資源回收筒的）最多幾則，超過丟最舊的
pub const MAX_BINNED: usize = 2_000;
/// 檔案大小上限（讀取時）
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// 整理使用者打的字：換行、定位字元換成空白，其他控制字元拿掉，去掉前後空白，太長的截掉
pub fn clean(text: &str) -> String {
    let flat: String = text.chars().filter_map(|c| if matches!(c, '\n' | '\r' | '\t') { Some(' ') } else { (!c.is_control()).then_some(c) }).collect();
    let cut: String = flat.trim().chars().take(MAX_CHARS).collect();
    cut.trim_end().to_string()
}

#[derive(Clone, Debug, PartialEq)]
struct Note {
    /// 完整路徑（原本的大小寫，反斜線分隔，結尾沒有反斜線）
    path: String,
    text: Arc<str>,
}

/// 一個資料夾裡的備註：名稱（`paths::fold_case`）→ 備註
type Folder = HashMap<String, Note>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// 資料夾（[`dir_key`]）→ 那個資料夾裡的備註。列出資料夾時只要查一次
    live: HashMap<String, Folder>,
    /// 刪到資源回收筒的，最舊的在前
    binned: Vec<Note>,
}

/// 整理路徑：斜線換成反斜線，去掉結尾的反斜線
fn tidy(path: &str) -> String {
    paths::normalize_separators(path).trim_end_matches('\\').to_string()
}

fn dir_key(dir: &str) -> String {
    paths::fold_case(&tidy(dir))
}

/// （資料夾的鍵, 名稱的鍵）
fn split(path: &str) -> (String, String) {
    let key = dir_key(path);
    match key.rfind('\\') {
        Some(i) => (key[..i].to_string(), key[i + 1..].to_string()),
        None => (String::new(), key),
    }
}

/// `dir`（[`dir_key`] 的結果）是不是 `root` 或在它底下
fn within(dir: &str, root: &str) -> bool {
    dir.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

impl Notes {
    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.binned.is_empty()
    }

    /// 不含收起來的（刪到資源回收筒的）那些
    pub fn live_only(&self) -> Notes {
        Notes { live: self.live.clone(), binned: Vec::new() }
    }

    /// 併入另一份（匯入設定檔）：同一個項目用 `other` 的，原本其他的留著。回傳有沒有變
    pub fn merge(&mut self, other: &Notes) -> bool {
        let mut changed = false;
        for n in other.live.values().flat_map(HashMap::values) {
            changed |= self.set(&n.path, &n.text);
        }
        changed
    }

    /// 有備註的項目數
    pub fn len(&self) -> usize {
        self.live.values().map(HashMap::len).sum()
    }

    pub fn get(&self, path: &str) -> Option<&str> {
        let (dir, name) = split(path);
        self.live.get(&dir)?.get(&name).map(|n| &*n.text)
    }

    /// `path` 本身或它底下有沒有備註（沒有的話改名、搬移時什麼都不用做）
    pub fn any_under(&self, path: &str) -> bool {
        if self.live.is_empty() {
            return false;
        }
        let key = dir_key(path);
        self.get(path).is_some() || self.live.keys().any(|d| within(d, &key))
    }

    /// 收起來的裡面有沒有 `path` 或它底下的
    pub fn has_binned(&self, path: &str) -> bool {
        let key = dir_key(path);
        self.binned.iter().any(|n| within(&dir_key(&n.path), &key))
    }

    /// 寫備註；空的就拿掉。回傳有沒有變
    pub fn set(&mut self, path: &str, text: &str) -> bool {
        let path = tidy(path);
        if path.is_empty() {
            return false;
        }
        let text = clean(text);
        if text.is_empty() {
            return self.take(&path).is_some();
        }
        match self.get(&path) {
            Some(old) if old == text => false,
            Some(_) => {
                self.insert(path, text.into());
                true
            }
            None if self.len() >= MAX_NOTES => false,
            None => {
                self.insert(path, text.into());
                true
            }
        }
    }

    fn insert(&mut self, path: String, text: Arc<str>) {
        let (dir, name) = split(&path);
        self.live.entry(dir).or_default().insert(name, Note { path, text });
    }

    /// 拿掉這一個（不含底下的）
    fn take(&mut self, path: &str) -> Option<Note> {
        let (dir, name) = split(path);
        let folder = self.live.get_mut(&dir)?;
        let note = folder.remove(&name);
        if folder.is_empty() {
            self.live.remove(&dir);
        }
        note
    }

    /// `path` 本身與底下的備註：（`path` 之後的部分, 備註）。`remove` 時同時拿掉
    fn under(&mut self, path: &str, remove: bool) -> Vec<(String, Note)> {
        let root = tidy(path);
        let key = paths::fold_case(&root);
        let chars = root.chars().count();
        let mut found = Vec::new();
        if let Some(n) = if remove { self.take(&root) } else { let (d, n) = split(&root); self.live.get(&d).and_then(|f| f.get(&n)).cloned() } {
            found.push((String::new(), n));
        }
        let dirs: Vec<String> = self.live.keys().filter(|d| within(d, &key)).cloned().collect();
        for dir in dirs {
            let folder = if remove { self.live.remove(&dir).unwrap_or_default() } else { self.live[&dir].clone() };
            for note in folder.into_values() {
                found.push((note.path.chars().skip(chars).collect(), note));
            }
        }
        found
    }

    /// 改名、搬移：`from` 和它底下的備註換到 `to`。整批一起算，兩個名稱互換也不會互相蓋掉
    pub fn moved(&mut self, pairs: &[(String, String)]) -> bool {
        let mut taken = Vec::new();
        for (from, to) in pairs {
            let to = tidy(to);
            for (rest, note) in self.under(from, true) {
                taken.push((format!("{to}{rest}"), note.text));
            }
        }
        let changed = !taken.is_empty();
        for (path, text) in taken {
            self.insert(path, text);
        }
        changed
    }

    /// 複製：`from` 和它底下的備註在 `to` 多一份
    pub fn copied(&mut self, pairs: &[(String, String)]) -> bool {
        let mut add = Vec::new();
        for (from, to) in pairs {
            let to = tidy(to);
            for (rest, note) in self.under(from, false) {
                add.push((format!("{to}{rest}"), note.text));
            }
        }
        let mut changed = false;
        for (path, text) in add {
            if self.len() < MAX_NOTES || self.get(&path).is_some() {
                changed |= self.get(&path) != Some(&*text);
                self.insert(path, text);
            }
        }
        changed
    }

    /// 刪到資源回收筒：先收起來（同一個路徑新建的檔案不會拿到舊的備註）
    pub fn trashed(&mut self, items: &[String]) -> bool {
        let before = self.binned.len();
        for path in items {
            let notes = self.under(path, true);
            self.binned.extend(notes.into_iter().map(|(_, n)| n));
        }
        let changed = self.binned.len() != before;
        if self.binned.len() > MAX_BINNED {
            self.binned.drain(..self.binned.len() - MAX_BINNED);
        }
        changed
    }

    /// 從資源回收筒拿回來（還原、Ctrl+Z）。同一個路徑收過好幾次的拿最近的那一次
    pub fn restored(&mut self, items: &[String]) -> bool {
        let mut changed = false;
        for path in items {
            let key = dir_key(path);
            let mut done = std::collections::HashSet::new();
            let mut i = self.binned.len();
            while i > 0 {
                i -= 1;
                let at = dir_key(&self.binned[i].path);
                if within(&at, &key) && done.insert(at) {
                    let note = self.binned.remove(i);
                    self.insert(note.path, note.text);
                    changed = true;
                }
            }
        }
        changed
    }

    /// 永久刪除：直接丟掉
    pub fn removed(&mut self, items: &[String]) -> bool {
        let mut changed = false;
        for path in items {
            changed |= !self.under(path, true).is_empty();
        }
        changed
    }

    /// 把備註掛到清單的每一列上（同一個資料夾只查一次資料夾）。回傳有沒有任何一列變了
    pub fn attach(&self, entries: &mut [Entry]) -> bool {
        let mut changed = false;
        let mut last: Option<(Arc<str>, Option<&Folder>)> = None;
        for e in entries {
            let folder = match &last {
                Some((dir, folder)) if Arc::ptr_eq(dir, &e.dir) => *folder,
                _ => {
                    let folder = if self.live.is_empty() { None } else { self.live.get(&dir_key(&e.dir)) };
                    last = Some((e.dir.clone(), folder));
                    folder
                }
            };
            let note = folder.and_then(|f| f.get(&paths::fold_case(&e.name))).map(|n| n.text.clone());
            if e.note != note {
                e.note = note;
                changed = true;
            }
        }
        changed
    }

    pub fn to_json(&self) -> String {
        let line = |n: &Note| format!("    {{ \"Path\": {}, \"Text\": {} }}", json::quote(&n.path), json::quote(&n.text));
        let list = |items: Vec<String>| if items.is_empty() { "[]".to_string() } else { format!("[\n{}\n  ]", items.join(",\n")) };
        // 依路徑排好：內容沒變時寫出來的檔案也一樣
        let mut live: Vec<&Note> = self.live.values().flat_map(HashMap::values).collect();
        live.sort_by(|a, b| a.path.cmp(&b.path));
        format!("{{\n  \"Version\": 1,\n  \"Notes\": {},\n  \"Binned\": {}\n}}", list(live.into_iter().map(line).collect()), list(self.binned.iter().map(line).collect()))
    }

    /// 讀取。個別看不懂的項目略過；整個檔案格式不對才回傳錯誤（呼叫端不可以覆寫它）
    pub fn from_json(text: &str) -> Result<Notes, String> {
        let root = json::parse(text)?;
        let Some(Value::Arr(items)) = root.get("Notes") else {
            return Err(tr!("備註檔缺少 Notes 清單。", "The notes file is missing its Notes list.", "メモファイルにNotesリストがありません。").into());
        };
        let read = |item: &Value| {
            let (Some(Value::Str(path)), Some(Value::Str(text))) = (item.get("Path"), item.get("Text")) else { return None };
            let (path, text) = (tidy(path), clean(text));
            (!path.is_empty() && !text.is_empty()).then(|| Note { path, text: text.into() })
        };
        let mut notes = Notes::default();
        for n in items.iter().filter_map(read).take(MAX_NOTES) {
            notes.insert(n.path, n.text);
        }
        if let Some(Value::Arr(items)) = root.get("Binned") {
            let all: Vec<Note> = items.iter().filter_map(read).collect();
            notes.binned = all[all.len().saturating_sub(MAX_BINNED)..].to_vec();
        }
        Ok(notes)
    }
}

/// 一次複製、搬移裡出現在目的地的項目
#[derive(Clone, Debug)]
pub struct Landed {
    pub path: String,
    pub is_dir: bool,
    pub stamp: Stamp,
}

/// 來源 `source` 到了目的地之後叫什麼：`landed` 是這次在目的地出現的項目。
/// 同名的優先；Windows 自動改過名的（「a - 複製.txt」「a (2).txt」）用名稱的樣子加上大小、修改時間認
/// （資料夾的修改時間會變，只看名稱）。找不到時回傳 None。
pub fn landed_as(source: &str, is_dir: bool, stamp: Stamp, landed: &[Landed]) -> Option<usize> {
    let name = paths::fold_case(paths::file_name(source));
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => (&name[..i], &name[i..]),
        _ => (&name[..], ""),
    };
    let same = |a: &Landed| a.is_dir == is_dir && (is_dir || a.stamp == stamp);
    let exact = landed.iter().position(|a| same(a) && paths::fold_case(paths::file_name(&a.path)) == name);
    exact.or_else(|| {
        landed.iter().position(|a| {
            let n = paths::fold_case(paths::file_name(&a.path));
            same(a) && n.starts_with(stem) && n.ends_with(ext)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::sample;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn set_get_and_clear() {
        let mut n = Notes::default();
        assert!(n.set("C:\\Work\\report.docx", "  第三季報告\r\n（給主管）  "));
        assert_eq!(n.get("c:\\work\\REPORT.DOCX"), Some("第三季報告  （給主管）"));
        assert_eq!(n.get("C:/Work/report.docx/"), Some("第三季報告  （給主管）"));
        assert!(!n.set("C:\\WORK\\report.docx", "第三季報告  （給主管）"));
        assert!(n.set("C:\\Work\\report.docx", "改好了"));
        assert_eq!(n.len(), 1);
        assert!(n.set("C:\\Work\\report.docx", "   "));
        assert_eq!((n.get("C:\\Work\\report.docx"), n.len()), (None, 0));
        assert!(!n.set("C:\\Work\\report.docx", ""));
        assert!(n.is_empty());
        assert!(!n.set("", "x"));
    }

    #[test]
    fn text_is_cleaned() {
        assert_eq!(clean("a\u{0}b\u{7}\tc"), "ab c");
        assert_eq!(clean(&"字".repeat(MAX_CHARS + 20)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn rename_and_move_carry_notes_including_folder_contents() {
        let mut n = Notes::default();
        n.set("C:\\a\\Proj", "專案");
        n.set("C:\\a\\Proj\\main.py", "主程式");
        n.set("C:\\a\\Proj\\sub\\Data.csv", "原始資料");
        n.set("C:\\a\\Proj2", "另一個，名字開頭一樣");
        assert!(n.any_under("c:\\a\\proj"));
        assert!(!n.any_under("C:\\a\\Pro"));
        assert!(n.moved(&pairs(&[("C:\\a\\Proj", "D:\\b\\New")])));
        assert_eq!(n.get("D:\\b\\New"), Some("專案"));
        assert_eq!(n.get("D:\\b\\New\\main.py"), Some("主程式"));
        assert_eq!(n.get("D:\\b\\New\\sub\\data.csv"), Some("原始資料"));
        assert_eq!(n.get("C:\\a\\Proj\\main.py"), None);
        assert_eq!(n.get("C:\\a\\Proj2"), Some("另一個，名字開頭一樣"));
        assert!(!n.moved(&pairs(&[("C:\\nothing", "C:\\else")])));
        // 只改大小寫：備註還在，存的路徑跟著新的寫法
        assert!(n.moved(&pairs(&[("D:\\b\\New", "D:\\b\\NEW")])));
        assert_eq!(n.get("d:\\b\\new\\main.py"), Some("主程式"));
        assert!(n.to_json().contains("D:\\\\b\\\\NEW\\\\main.py"));
    }

    #[test]
    fn swapping_two_names_keeps_both() {
        let mut n = Notes::default();
        n.set("C:\\x\\a.txt", "甲");
        n.set("C:\\x\\b.txt", "乙");
        n.moved(&pairs(&[("C:\\x\\a.txt", "C:\\x\\b.txt"), ("C:\\x\\b.txt", "C:\\x\\a.txt")]));
        assert_eq!((n.get("C:\\x\\a.txt"), n.get("C:\\x\\b.txt")), (Some("乙"), Some("甲")));
    }

    #[test]
    fn copy_keeps_the_original() {
        let mut n = Notes::default();
        n.set("C:\\x\\dir\\a.txt", "甲");
        assert!(n.copied(&pairs(&[("C:\\x\\dir", "C:\\y\\dir")])));
        assert_eq!((n.get("C:\\x\\dir\\a.txt"), n.get("C:\\y\\dir\\a.txt")), (Some("甲"), Some("甲")));
        assert!(!n.copied(&pairs(&[("C:\\x\\dir", "C:\\y\\dir")])));
    }

    #[test]
    fn trash_and_restore() {
        let mut n = Notes::default();
        n.set("C:\\x\\a.txt", "第一份");
        assert!(n.trashed(&s(&["C:\\x\\a.txt"])));
        assert_eq!(n.get("C:\\x\\a.txt"), None, "同一個路徑的新檔案不該拿到舊備註");
        assert!(n.has_binned("C:\\x") && n.has_binned("c:\\X\\A.txt") && !n.has_binned("C:\\x\\b.txt"));
        n.set("C:\\x\\a.txt", "第二份");
        n.trashed(&s(&["C:\\x"]));
        assert_eq!(n.len(), 0);
        assert!(n.restored(&s(&["C:\\x"])));
        assert_eq!(n.get("C:\\x\\a.txt"), Some("第二份"));
        assert!(n.removed(&s(&["C:\\x\\a.txt"])));
        assert!(n.restored(&s(&["C:\\x\\a.txt"])), "更早收起來的那一份還在");
        assert_eq!(n.get("C:\\x\\a.txt"), Some("第一份"));
        assert!(!n.restored(&s(&["C:\\x\\other"])));
    }

    #[test]
    fn attaches_to_listing_rows() {
        let mut n = Notes::default();
        n.set("C:\\t\\B.txt", "乙");
        let mut list = vec![sample("a.txt", false, 1, 1), sample("b.txt", false, 1, 1)];
        assert!(n.attach(&mut list));
        assert_eq!((list[0].note.as_deref(), list[1].note.as_deref()), (None, Some("乙")));
        assert!(!n.attach(&mut list), "沒有變");
        assert!(Notes::default().attach(&mut list));
        assert_eq!(list[1].note, None);
        // 磁碟根目錄裡的項目、只有電腦名稱那一層的共用資料夾
        n.set("C:\\Users", "使用者");
        n.set("\\\\nas\\share", "共用");
        let mut root = sample("users", true, 0, 0);
        root.dir = Arc::from("C:\\");
        let mut share = sample("share", true, 0, 0);
        share.dir = Arc::from("\\\\nas");
        let mut list = vec![root, share];
        n.attach(&mut list);
        assert_eq!((list[0].note.as_deref(), list[1].note.as_deref()), (Some("使用者"), Some("共用")));
    }

    #[test]
    fn json_roundtrip_and_bad_files() {
        let mut n = Notes::default();
        n.set("C:\\x\\\"q\".txt", "引號 \"和\" 反斜線 \\");
        n.set("D:\\照片", "旅行");
        n.set("C:\\gone", "收起來的");
        n.trashed(&s(&["C:\\gone"]));
        let text = n.to_json();
        let back = Notes::from_json(&text).unwrap();
        assert_eq!(back, n);
        assert_eq!(back.to_json(), text);
        assert_eq!(Notes::from_json(&Notes::default().to_json()).unwrap(), Notes::default());
        let partly = "{\"Notes\": [ {\"Path\": \"C:\\\\a\", \"Text\": \"好\"}, {\"Path\": 3}, {\"Text\": \"沒有路徑\"}, {\"Path\": \"C:\\\\b\", \"Text\": \" \"} ]}";
        assert_eq!(Notes::from_json(partly).unwrap().len(), 1);
        assert!(Notes::from_json("{}").is_err());
        assert!(Notes::from_json("not json").is_err());
    }

    #[test]
    fn finds_what_a_pasted_item_is_called() {
        let st = |size| Stamp { size, modified: size };
        let landed = |path: &str, size| Landed { path: path.into(), is_dir: false, stamp: st(size) };
        let all = [landed("C:\\d\\a (2).txt", 5), landed("C:\\d\\a.txt", 9), landed("C:\\d\\b - 複製.txt", 7)];
        assert_eq!(landed_as("C:\\s\\a.txt", false, st(9), &all), Some(1));
        assert_eq!(landed_as("C:\\s\\a.txt", false, st(5), &all), Some(0));
        assert_eq!(landed_as("C:\\s\\b.txt", false, st(7), &all), Some(2));
        assert_eq!(landed_as("C:\\s\\b.txt", false, st(8), &all), None);
        assert_eq!(landed_as("C:\\s\\c.txt", false, st(9), &all), None);
        let folder = [Landed { path: "C:\\d\\v1.2 - 複製".into(), is_dir: true, stamp: st(1) }];
        assert_eq!(landed_as("C:\\d\\v1.2", true, st(2), &folder), Some(0));
    }
}
