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
use crate::pathmap::{tidy, Item, PathMap};
use crate::paths;
use crate::plan::Stamp;
use std::sync::Arc;

pub const FILE_NAME: &str = "notes.json";
/// 一則備註最多幾個字
pub const MAX_CHARS: usize = 500;
/// 最多記幾則
pub const MAX_NOTES: usize = 20_000;
/// 檔案大小上限（讀取時）
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// 整理使用者打的字：換行、定位字元換成空白，其他控制字元拿掉，去掉前後空白，太長的截掉
pub fn clean(text: &str) -> String {
    let flat: String = text.chars().filter_map(|c| if matches!(c, '\n' | '\r' | '\t') { Some(' ') } else { (!c.is_control()).then_some(c) }).collect();
    let cut: String = flat.trim().chars().take(MAX_CHARS).collect();
    cut.trim_end().to_string()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// 依路徑記的備註（跟著檔案走的部分見 pathmap.rs）
    map: PathMap<Arc<str>>,
}

impl Notes {
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 不含收起來的（刪到資源回收筒的）那些
    pub fn live_only(&self) -> Notes {
        Notes { map: self.map.live_only() }
    }

    /// 併入另一份（匯入設定檔）：同一個項目用 `other` 的，原本其他的留著。回傳有沒有變
    pub fn merge(&mut self, other: &Notes) -> bool {
        let mut changed = false;
        for n in other.map.items() {
            changed |= self.set(&n.path, &n.value);
        }
        changed
    }

    /// 有備註的項目數
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn get(&self, path: &str) -> Option<&str> {
        self.map.get(path).map(|n| &*n.value)
    }

    /// `path` 本身或它底下有沒有備註（沒有的話改名、搬移時什麼都不用做）
    pub fn any_under(&self, path: &str) -> bool {
        self.map.any_under(path)
    }

    /// 收起來的裡面有沒有 `path` 或它底下的
    pub fn has_binned(&self, path: &str) -> bool {
        self.map.has_binned(path)
    }

    /// 寫備註；空的就拿掉。回傳有沒有變
    pub fn set(&mut self, path: &str, text: &str) -> bool {
        let path = tidy(path);
        if path.is_empty() {
            return false;
        }
        let text = clean(text);
        if text.is_empty() {
            return self.map.take(&path).is_some();
        }
        match self.get(&path) {
            Some(old) if old == text => false,
            Some(_) => {
                self.map.insert(path, text.into());
                true
            }
            None if self.len() >= MAX_NOTES => false,
            None => {
                self.map.insert(path, text.into());
                true
            }
        }
    }

    /// 改名、搬移：`from` 和它底下的備註換到 `to`
    pub fn moved(&mut self, pairs: &[(String, String)]) -> bool {
        self.map.moved(pairs)
    }

    /// 複製：`from` 和它底下的備註在 `to` 多一份
    pub fn copied(&mut self, pairs: &[(String, String)]) -> bool {
        let mut add = Vec::new();
        for (from, to) in pairs {
            let to = tidy(to);
            for (rest, note) in self.map.under(from, false) {
                add.push((format!("{to}{rest}"), note.value));
            }
        }
        let mut changed = false;
        for (path, text) in add {
            if self.len() < MAX_NOTES || self.get(&path).is_some() {
                changed |= self.get(&path) != Some(&*text);
                self.map.insert(path, text);
            }
        }
        changed
    }

    /// 刪到資源回收筒：先收起來（同一個路徑新建的檔案不會拿到舊的備註）
    pub fn trashed(&mut self, items: &[String]) -> bool {
        self.map.trashed(items)
    }

    /// 從資源回收筒拿回來（還原、Ctrl+Z）
    pub fn restored(&mut self, items: &[String]) -> bool {
        self.map.restored(items)
    }

    /// 永久刪除：直接丟掉
    pub fn removed(&mut self, items: &[String]) -> bool {
        self.map.removed(items)
    }

    /// 把備註掛到清單的每一列上。回傳有沒有任何一列變了
    pub fn attach(&self, entries: &mut [Entry]) -> bool {
        self.map.attach(entries, |e, note| {
            if e.note.as_ref() == note {
                return false;
            }
            e.note = note.cloned();
            true
        })
    }

    pub fn to_json(&self) -> String {
        let line = |n: &Item<Arc<str>>| format!("    {{ \"Path\": {}, \"Text\": {} }}", json::quote(&n.path), json::quote(&n.value));
        let list = |items: Vec<String>| if items.is_empty() { "[]".to_string() } else { format!("[\n{}\n  ]", items.join(",\n")) };
        // 依路徑排好：內容沒變時寫出來的檔案也一樣
        format!("{{\n  \"Version\": 1,\n  \"Notes\": {},\n  \"Binned\": {}\n}}", list(self.map.sorted().into_iter().map(line).collect()), list(self.map.binned().iter().map(line).collect()))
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
            (!path.is_empty() && !text.is_empty()).then(|| Item { path, value: Arc::<str>::from(text) })
        };
        let mut notes = Notes::default();
        for n in items.iter().filter_map(read).take(MAX_NOTES) {
            notes.map.insert(n.path, n.value);
        }
        if let Some(Value::Arr(items)) = root.get("Binned") {
            notes.map.set_binned(items.iter().filter_map(read).collect());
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
