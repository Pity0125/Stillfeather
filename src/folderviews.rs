//! 每個資料夾各自的檢視模式與排序（Rust 版專用，存在設定檔旁的 `folder-views.json`）。
//!
//! - 檢視與排序分開記，只記和該資料夾預設不同的部分；兩項都改回預設就移除整筆。
//! - 路徑不分大小寫，結尾的反斜線不算（`C:\` 這種根目錄除外）。
//! - 最多記住 [`MAX_FOLDERS`] 個資料夾，超過時移除最久沒有改過的。
//! - 搜尋結果的檢視用 [`SEARCH_KEY`] 另外記一份（搜尋結果的排序不記）。
//! - 副檔名、隱藏項目等顯示選項是整體設定，不在這裡。

use crate::grouping::GroupBy;
use crate::json::{self, Value};
use crate::paths;
use crate::sorting;
use crate::view::ViewMode;
use std::collections::HashMap;

/// 排序：欄位（`sorting::COL_*`）與是否遞減
pub type Sort = (usize, bool);
/// 分組方式與是否遞減
pub type Group = (GroupBy, bool);

pub const MAX_FOLDERS: usize = 5_000;
/// 搜尋結果的檢視
pub const SEARCH_KEY: &str = "::search";
/// 檔案大小上限（讀取時）
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
struct Record {
    /// 原本的路徑
    path: String,
    view: Option<ViewMode>,
    sort: Option<Sort>,
    group: Option<Group>,
    /// 最後修改的順序
    n: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderViews {
    /// 鍵（小寫）→ 記錄
    map: HashMap<String, Record>,
    counter: u64,
}

/// 比對用的鍵：不分大小寫，去掉結尾的反斜線（根目錄保留）。
pub fn key(path: &str) -> String {
    let p = path.trim();
    let trimmed = p.trim_end_matches(['\\', '/']);
    let p = if trimmed.len() == 2 && trimmed.ends_with(':') { &p[..3.min(p.len())] } else { trimmed };
    p.to_lowercase()
}

impl FolderViews {
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 記住檢視（不是只記排序）的資料夾有幾個
    pub fn view_count(&self) -> usize {
        self.map.values().filter(|r| r.view.is_some()).count()
    }

    /// 這個資料夾記住的檢視；沒有記錄時回傳 None（用預設）。
    pub fn get(&self, path: &str) -> Option<ViewMode> {
        if path.trim().is_empty() {
            return None;
        }
        self.map.get(&key(path)).and_then(|r| r.view)
    }

    /// 這個資料夾記住的排序；沒有記錄時回傳 None（用預設）。
    pub fn sort(&self, path: &str) -> Option<Sort> {
        if path.trim().is_empty() {
            return None;
        }
        self.map.get(&key(path)).and_then(|r| r.sort)
    }

    /// 這個資料夾記住的分組方式；沒有分組時回傳 None
    pub fn group(&self, path: &str) -> Option<Group> {
        if path.trim().is_empty() {
            return None;
        }
        self.map.get(&key(path)).and_then(|r| r.group)
    }

    /// 記下資料夾的分組方式；不分組就不記。回傳內容是否有變。
    pub fn set_group(&mut self, path: &str, group: Group) -> bool {
        let group = (group.0 != GroupBy::None).then_some(group);
        self.update(path, |r| r.group = group)
    }

    /// 記下資料夾的檢視；和預設相同就不記。回傳內容是否有變。
    pub fn set(&mut self, path: &str, mode: ViewMode, default: ViewMode) -> bool {
        let view = (mode != default).then_some(mode);
        self.update(path, |r| r.view = view)
    }

    /// 記下資料夾的排序；和預設相同、或是不能記的欄位（相關性）就不記。回傳內容是否有變。
    pub fn set_sort(&mut self, path: &str, sort: Sort, default: Sort) -> bool {
        if sorting::column_key(sort.0).is_none() {
            return false;
        }
        let sort = (sort != default).then_some(sort);
        self.update(path, |r| r.sort = sort)
    }

    /// 改一筆記錄：兩項都沒有了就移除整筆
    fn update(&mut self, path: &str, change: impl FnOnce(&mut Record)) -> bool {
        if path.trim().is_empty() {
            return false;
        }
        let k = key(path);
        let old = self.map.get(&k).cloned();
        let mut new = old.clone().unwrap_or_else(|| Record { path: path.trim().to_string(), view: None, sort: None, group: None, n: 0 });
        change(&mut new);
        if new.view.is_none() && new.sort.is_none() && new.group.is_none() {
            return self.map.remove(&k).is_some();
        }
        if old.is_some_and(|o| o.view == new.view && o.sort == new.sort && o.group == new.group) {
            return false;
        }
        self.counter += 1;
        new.path = path.trim().to_string();
        new.n = self.counter;
        self.map.insert(k, new);
        self.trim();
        true
    }

    /// 超過上限時移除最久沒有改過的
    fn trim(&mut self) {
        while self.map.len() > MAX_FOLDERS {
            let oldest = self.map.iter().min_by_key(|(_, r)| r.n).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.map.remove(&k);
                }
                None => break,
            }
        }
    }

    /// 清掉所有資料夾記住的檢視（「套用到所有資料夾」）；排序留著
    pub fn clear_views(&mut self) {
        for r in self.map.values_mut() {
            r.view = None;
        }
        self.map.retain(|_, r| r.sort.is_some() || r.group.is_some());
    }

    /// 另一個程序（選擇器）存記錄：`self` 是檔案目前的內容，只把那個程序改過的（`next` 和它上次讀到的
    /// `base` 不一樣的）套上來，檢視和排序分開算；主視窗在這段時間改的保留
    pub fn apply_changes(&mut self, base: &FolderViews, next: &FolderViews) {
        let fields = |v: &FolderViews, k: &str| v.map.get(k).map_or((None, None, None), |r| (r.view, r.sort, r.group));
        let removed = base.map.keys().filter(|k| !next.map.contains_key(*k)).cloned();
        for k in next.ordered().iter().map(|r| key(&r.path)).chain(removed) {
            let ((base_view, base_sort, base_group), (view_now, sort_now, group_now)) = (fields(base, &k), fields(next, &k));
            if (base_view, base_sort, base_group) == (view_now, sort_now, group_now) {
                continue;
            }
            let (mut view, mut sort, mut group) = fields(self, &k);
            if view_now != base_view {
                view = view_now;
            }
            if sort_now != base_sort {
                sort = sort_now;
            }
            if group_now != base_group {
                group = group_now;
            }
            match next.map.get(&k).or_else(|| self.map.get(&k)).map(|r| r.path.clone()) {
                Some(path) if view.is_some() || sort.is_some() || group.is_some() => {
                    self.counter += 1;
                    self.map.insert(k, Record { path, view, sort, group, n: self.counter });
                }
                _ => {
                    self.map.remove(&k);
                }
            }
        }
        self.trim();
    }

    /// 改名之後（`names` 見 [`paths::after_renames`]）：資料夾和它底下的記錄跟著換到新路徑。回傳內容是否有變
    pub fn renamed(&mut self, names: &HashMap<String, String>) -> bool {
        let moved: Vec<(String, Record)> =
            self.map.iter().filter_map(|(k, r)| paths::after_renames(&r.path, names).map(|path| (k.clone(), Record { path, ..r.clone() }))).collect();
        // 先全部拿掉再放回去：名稱互換也不會互相蓋掉
        for (k, _) in &moved {
            self.map.remove(k);
        }
        let changed = !moved.is_empty();
        for (_, record) in moved {
            self.map.insert(key(&record.path), record);
        }
        changed
    }

    /// 依最後修改的順序（舊到新）
    fn ordered(&self) -> Vec<&Record> {
        let mut v: Vec<_> = self.map.values().collect();
        v.sort_by_key(|r| r.n);
        v
    }

    pub fn to_json(&self) -> String {
        let items: Vec<String> = self
            .ordered()
            .iter()
            .map(|r| {
                let mut line = format!("    {{ \"Path\": {}", json::quote(&r.path));
                if let Some(mode) = r.view {
                    line.push_str(&format!(", \"View\": {}", json::quote(mode.as_str())));
                }
                if let Some((column, descending)) = r.sort.and_then(|(c, d)| Some((sorting::column_key(c)?, d))) {
                    line.push_str(&format!(", \"Sort\": {}, \"Descending\": {descending}", json::quote(column)));
                }
                if let Some((by, descending)) = r.group {
                    line.push_str(&format!(", \"Group\": {}, \"GroupDescending\": {descending}", json::quote(by.as_str())));
                }
                line.push_str(" }");
                line
            })
            .collect();
        if items.is_empty() {
            "{\n  \"Version\": 1,\n  \"Folders\": []\n}".to_string()
        } else {
            format!("{{\n  \"Version\": 1,\n  \"Folders\": [\n{}\n  ]\n}}", items.join(",\n"))
        }
    }

    /// 讀取記錄。個別無效的項目略過（不讓一筆壞資料清掉全部）；整個檔案格式不對才回傳錯誤。
    pub fn from_json(text: &str) -> Result<FolderViews, String> {
        let root = json::parse(text)?;
        let Some(Value::Arr(items)) = root.get("Folders") else {
            return Err(tr!("資料夾檢視記錄缺少 Folders 清單。", "The folder view record is missing its Folders list.", "フォルダー表示レコードにFoldersリストがありません。").into());
        };
        let mut views = FolderViews::default();
        for item in items {
            let Some(Value::Str(path)) = item.get("Path") else { continue };
            if path.trim().is_empty() {
                continue;
            }
            let view = match item.get("View") {
                Some(Value::Str(v)) => ViewMode::parse(v),
                _ => None,
            };
            let sort = match item.get("Sort") {
                Some(Value::Str(c)) => sorting::column_from_key(c).map(|c| (c, matches!(item.get("Descending"), Some(Value::Bool(true))))),
                _ => None,
            };
            let group = match item.get("Group") {
                Some(Value::Str(g)) => GroupBy::parse(g).filter(|g| *g != GroupBy::None).map(|g| (g, matches!(item.get("GroupDescending"), Some(Value::Bool(true))))),
                _ => None,
            };
            if view.is_none() && sort.is_none() && group.is_none() {
                continue;
            }
            views.counter += 1;
            views.map.insert(key(path), Record { path: path.trim().to_string(), view, sort, group, n: views.counter });
        }
        views.trim();
        Ok(views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_follow_renamed_folders() {
        let mut v = FolderViews::default();
        v.set(r"C:\甲", ViewMode::Large, ViewMode::Details);
        v.set(r"C:\甲\裡面", ViewMode::List, ViewMode::Details);
        v.set(r"C:\乙", ViewMode::Tiles, ViewMode::Details);
        let names = [(r"C:\甲", "乙"), (r"C:\乙", "甲")].map(|(from, to)| (crate::paths::path_key(from), to.to_string()));
        assert!(v.renamed(&names.into_iter().collect()));
        assert_eq!(v.get(r"C:\乙"), Some(ViewMode::Large));
        assert_eq!(v.get(r"C:\乙\裡面"), Some(ViewMode::List));
        assert_eq!(v.get(r"C:\甲"), Some(ViewMode::Tiles));
        assert_eq!(v.len(), 3);
        let other = [(crate::paths::path_key(r"C:\沒記過"), "x".to_string())].into_iter().collect();
        assert!(!v.renamed(&other));
    }

    #[test]
    fn keys_ignore_case_and_trailing_slash() {
        assert_eq!(key("C:\\Users\\Pity0\\Desktop\\"), key("c:\\users\\PITY0\\desktop"));
        assert_eq!(key("C:\\"), "c:\\");
        assert_eq!(key("C:"), "c:");
        assert_eq!(key("D:\\資料\\照片"), "d:\\資料\\照片");
        assert_eq!(key("\\\\NAS\\Share\\"), "\\\\nas\\share");
    }

    #[test]
    fn set_get_and_default_removes() {
        let mut v = FolderViews::default();
        assert_eq!(v.get("C:\\Photos"), None);
        assert!(v.set("C:\\Photos", ViewMode::Large, ViewMode::Details));
        assert_eq!(v.get("c:\\photos\\"), Some(ViewMode::Large));
        assert!(!v.set("C:\\PHOTOS", ViewMode::Large, ViewMode::Details));
        assert!(v.set("C:\\Photos", ViewMode::Details, ViewMode::Details));
        assert_eq!(v.get("C:\\Photos"), None);
        assert!(v.is_empty());
        assert!(!v.set("", ViewMode::Large, ViewMode::Details));
        assert!(v.set(SEARCH_KEY, ViewMode::List, ViewMode::Details));
        assert_eq!(v.get(SEARCH_KEY), Some(ViewMode::List));
    }

    #[test]
    fn roundtrip_keeps_order_and_unicode() {
        let mut v = FolderViews::default();
        v.set("C:\\Users\\pity0\\圖片", ViewMode::ExtraLarge, ViewMode::Details);
        v.set("D:\\Music \"Live\"", ViewMode::Tiles, ViewMode::Details);
        v.set("E:\\", ViewMode::List, ViewMode::Details);
        let text = v.to_json();
        let back = FolderViews::from_json(&text).unwrap();
        assert_eq!(back.get("c:\\users\\PITY0\\圖片"), Some(ViewMode::ExtraLarge));
        assert_eq!(back.get("D:\\Music \"Live\""), Some(ViewMode::Tiles));
        assert_eq!(back.get("e:\\"), Some(ViewMode::List));
        assert_eq!(back.to_json(), text);
        assert_eq!(FolderViews::from_json(&FolderViews::default().to_json()).unwrap().len(), 0);
    }

    #[test]
    fn bad_items_are_skipped() {
        let text = r#"{"Folders":[{"Path":"C:\\A","View":"Huge"},{"Path":"C:\\B","View":"List"},{"View":"List"},3]}"#;
        let v = FolderViews::from_json(text).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v.get("C:\\B"), Some(ViewMode::List));
        assert!(FolderViews::from_json("[]").is_err());
        assert!(FolderViews::from_json("not json").is_err());
    }

    #[test]
    fn sort_is_kept_apart_from_view() {
        let by_date = (sorting::COL_MODIFIED, true);
        let by_name = (sorting::COL_NAME, false);
        let mut v = FolderViews::default();
        // 和預設相同不記
        assert!(!v.set_sort("C:\\Downloads", by_date, by_date));
        assert!(v.is_empty());
        // 預設是新的在前的資料夾改回依名稱，要記下來
        assert!(v.set_sort("C:\\Downloads", by_name, by_date));
        assert_eq!(v.sort("c:\\downloads\\"), Some(by_name));
        assert_eq!(v.get("C:\\Downloads"), None);
        assert_eq!(v.view_count(), 0);
        // 檢視改回預設時，排序的記錄還在
        assert!(v.set("C:\\Downloads", ViewMode::Large, ViewMode::Details));
        assert!(v.set("C:\\Downloads", ViewMode::Details, ViewMode::Details));
        assert_eq!(v.sort("C:\\Downloads"), Some(by_name));
        // 兩項都回到預設才移除整筆
        assert!(v.set_sort("C:\\Downloads", by_date, by_date));
        assert!(v.is_empty());
        // 相關性不能記
        assert!(!v.set_sort("C:\\x", (sorting::COL_RELEVANCE, false), by_name));
        assert!(!v.set_sort("", by_date, by_name));
    }

    #[test]
    fn sort_roundtrip_and_old_files() {
        let mut v = FolderViews::default();
        v.set_sort("C:\\A", (sorting::COL_SIZE, true), (sorting::COL_NAME, false));
        v.set("C:\\B", ViewMode::List, ViewMode::Details);
        v.set_sort("C:\\B", (sorting::COL_TYPE, false), (sorting::COL_NAME, false));
        let text = v.to_json();
        let back = FolderViews::from_json(&text).unwrap();
        assert_eq!(back.sort("C:\\A"), Some((sorting::COL_SIZE, true)));
        assert_eq!(back.get("C:\\A"), None);
        assert_eq!(back.sort("C:\\B"), Some((sorting::COL_TYPE, false)));
        assert_eq!(back.get("C:\\B"), Some(ViewMode::List));
        assert_eq!(back.view_count(), 1);
        assert_eq!(back.to_json(), text);
        // 舊版寫的檔案只有 View
        let old = FolderViews::from_json(r#"{"Folders":[{"Path":"C:\\C","View":"Tiles"},{"Path":"C:\\D","Sort":"Bogus"}]}"#).unwrap();
        assert_eq!(old.len(), 1);
        assert_eq!(old.get("C:\\C"), Some(ViewMode::Tiles));
        assert_eq!(old.sort("C:\\C"), None);
    }

    #[test]
    fn clearing_views_keeps_sorts() {
        let mut v = FolderViews::default();
        v.set("C:\\A", ViewMode::List, ViewMode::Details);
        v.set("C:\\B", ViewMode::List, ViewMode::Details);
        v.set_sort("C:\\B", (sorting::COL_SIZE, true), (sorting::COL_NAME, false));
        v.clear_views();
        assert_eq!(v.len(), 1);
        assert_eq!(v.view_count(), 0);
        assert_eq!(v.sort("C:\\B"), Some((sorting::COL_SIZE, true)));
    }

    #[test]
    fn oldest_is_evicted() {
        let mut v = FolderViews::default();
        for i in 0..MAX_FOLDERS + 3 {
            v.set(&format!("C:\\f{i}"), ViewMode::List, ViewMode::Details);
        }
        assert_eq!(v.len(), MAX_FOLDERS);
        assert_eq!(v.get("C:\\f0"), None);
        assert_eq!(v.get("C:\\f2"), None);
        assert_eq!(v.get("C:\\f3"), Some(ViewMode::List));
        // 重新設定會變成最新的
        v.set("C:\\f3", ViewMode::Tiles, ViewMode::Details);
        v.set("C:\\new", ViewMode::List, ViewMode::Details);
        assert_eq!(v.get("C:\\f3"), Some(ViewMode::Tiles));
        assert_eq!(v.get("C:\\f4"), None);
    }

    #[test]
    fn picker_changes_are_merged_into_the_file() {
        let name = (sorting::COL_NAME, false);
        let newest = (sorting::COL_MODIFIED, true);
        let mut base = FolderViews::default();
        base.set_sort("C:\\a", newest, name);
        base.set("C:\\b", ViewMode::Large, ViewMode::Details);
        // 選擇器：a 改回預設排序、c 改排序
        let mut picker = base.clone();
        picker.set_sort("C:\\a", name, name);
        picker.set_sort("C:\\c", newest, name);
        // 主視窗同時改了 b、d
        let mut file = base.clone();
        file.set("C:\\b", ViewMode::Small, ViewMode::Details);
        file.set_sort("C:\\d", newest, name);
        file.apply_changes(&base, &picker);
        assert_eq!(file.sort("C:\\a"), None);
        assert_eq!(file.sort("C:\\c"), Some(newest));
        assert_eq!(file.get("C:\\b"), Some(ViewMode::Small));
        assert_eq!(file.sort("C:\\d"), Some(newest));
        // 寫出去再讀回來一樣
        let back = FolderViews::from_json(&file.to_json()).unwrap();
        assert_eq!(back.sort("C:\\c"), Some(newest));
        assert_eq!(back.len(), file.len());
    }

    #[test]
    fn view_and_sort_merge_separately() {
        let name = (sorting::COL_NAME, false);
        let newest = (sorting::COL_MODIFIED, true);
        let mut base = FolderViews::default();
        base.set("C:\\a", ViewMode::Large, ViewMode::Details);
        // 選擇器「套用到所有資料夾」清掉檢視；主視窗同時改了同一個資料夾的排序
        let mut picker = base.clone();
        picker.clear_views();
        let mut file = base.clone();
        file.set_sort("C:\\a", newest, name);
        file.apply_changes(&base, &picker);
        assert_eq!(file.get("C:\\a"), None);
        assert_eq!(file.sort("C:\\a"), Some(newest));
        // 選擇器只改排序：主視窗改的檢視保留
        let mut picker = base.clone();
        picker.set_sort("C:\\a", newest, name);
        let mut file = base.clone();
        file.set("C:\\a", ViewMode::Small, ViewMode::Details);
        file.apply_changes(&base, &picker);
        assert_eq!(file.get("C:\\a"), Some(ViewMode::Small));
        assert_eq!(file.sort("C:\\a"), Some(newest));
    }

    #[test]
    fn grouping_is_remembered_per_folder() {
        let mut v = FolderViews::default();
        assert!(v.set_group("C:\\a", (GroupBy::Modified, true)));
        assert!(!v.set_group("C:\\a", (GroupBy::Modified, true)));
        let back = FolderViews::from_json(&v.to_json()).unwrap();
        assert_eq!(back.group("c:\\A\\"), Some((GroupBy::Modified, true)));
        // 只記分組的資料夾在「套用到所有資料夾」後還在
        let mut back = back;
        back.clear_views();
        assert_eq!(back.group("C:\\a"), Some((GroupBy::Modified, true)));
        assert!(back.set_group("C:\\a", (GroupBy::None, false)));
        assert!(back.is_empty());
    }
}
