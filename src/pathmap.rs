//! 依完整路徑記的資料（備註、狀態）跟著檔案走的部分。
//!
//! - 以完整路徑記，不分大小寫
//! - 在 Stillfeather 裡改名、搬移時跟著走（資料夾連裡面的一起）
//! - 刪到資源回收筒時先收起來，還原或 Ctrl+Z 時拿回來；永久刪除就丟掉
//! - 列出資料夾時同一個資料夾只查一次（`attach`）

use crate::entry::Entry;
use crate::paths;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// 收起來的（刪到資源回收筒的）最多幾筆，超過丟最舊的
pub const MAX_BINNED: usize = 2_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Item<T> {
    /// 完整路徑（原本的大小寫，反斜線分隔，結尾沒有反斜線）
    pub path: String,
    pub value: T,
}

/// 一個資料夾裡的：名稱（`paths::fold_case`）→ 內容
pub type Folder<T> = HashMap<String, Item<T>>;

#[derive(Clone, Debug, PartialEq)]
pub struct PathMap<T> {
    /// 資料夾（[`dir_key`]）→ 那個資料夾裡的
    live: HashMap<String, Folder<T>>,
    /// 刪到資源回收筒的，最舊的在前
    binned: Vec<Item<T>>,
}

impl<T> Default for PathMap<T> {
    fn default() -> Self {
        PathMap { live: HashMap::new(), binned: Vec::new() }
    }
}

/// 整理路徑：斜線換成反斜線，去掉結尾的反斜線
pub fn tidy(path: &str) -> String {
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

impl<T: Clone> PathMap<T> {
    /// 什麼都沒有（收起來的也沒有）
    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.binned.is_empty()
    }

    /// 沒有還在用的（收起來的不算）
    pub fn live_is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// 不含收起來的那些
    pub fn live_only(&self) -> PathMap<T> {
        PathMap { live: self.live.clone(), binned: Vec::new() }
    }

    /// 還在用的項目數
    pub fn len(&self) -> usize {
        self.live.values().map(HashMap::len).sum()
    }

    pub fn get(&self, path: &str) -> Option<&Item<T>> {
        if self.live.is_empty() {
            return None;
        }
        let (dir, name) = split(path);
        self.live.get(&dir)?.get(&name)
    }

    pub fn get_mut(&mut self, path: &str) -> Option<&mut Item<T>> {
        let (dir, name) = split(path);
        self.live.get_mut(&dir)?.get_mut(&name)
    }

    /// `path` 本身或它底下有沒有（沒有的話改名、搬移時什麼都不用做）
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

    /// 資料夾 `dir` 裡直接記著的（不含子資料夾的）
    pub fn folder(&self, dir: &str) -> Option<&Folder<T>> {
        if self.live.is_empty() {
            return None;
        }
        self.live.get(&dir_key(dir))
    }

    /// `path` 本身與底下記著的路徑
    pub fn paths_under(&self, path: &str) -> Vec<String> {
        let root = tidy(path);
        let key = paths::fold_case(&root);
        let mut found: Vec<String> = self.get(&root).map(|i| i.path.clone()).into_iter().collect();
        found.extend(self.live.iter().filter(|(d, _)| within(d, &key)).flat_map(|(_, folder)| folder.values().map(|i| i.path.clone())));
        found
    }

    /// 寫入（`path` 要是 [`tidy`] 過的）
    pub fn insert(&mut self, path: String, value: T) {
        let (dir, name) = split(&path);
        self.live.entry(dir).or_default().insert(name, Item { path, value });
    }

    /// 拿掉這一個（不含底下的）
    pub fn take(&mut self, path: &str) -> Option<Item<T>> {
        let (dir, name) = split(path);
        let folder = self.live.get_mut(&dir)?;
        let item = folder.remove(&name);
        if folder.is_empty() {
            self.live.remove(&dir);
        }
        item
    }

    /// `path` 本身與底下的：（`path` 之後的部分, 項目）。`remove` 時同時拿掉
    pub fn under(&mut self, path: &str, remove: bool) -> Vec<(String, Item<T>)> {
        let root = tidy(path);
        let key = paths::fold_case(&root);
        let chars = root.chars().count();
        let mut found = Vec::new();
        if let Some(item) = if remove { self.take(&root) } else { self.get(&root).cloned() } {
            found.push((String::new(), item));
        }
        let dirs: Vec<String> = self.live.keys().filter(|d| within(d, &key)).cloned().collect();
        for dir in dirs {
            let folder = if remove { self.live.remove(&dir).unwrap_or_default() } else { self.live[&dir].clone() };
            for item in folder.into_values() {
                found.push((item.path.chars().skip(chars).collect(), item));
            }
        }
        found
    }

    /// 改名、搬移：`from` 和它底下的換到 `to`。整批一起算，兩個名稱互換也不會互相蓋掉
    pub fn moved(&mut self, pairs: &[(String, String)]) -> bool {
        let mut taken = Vec::new();
        for (from, to) in pairs {
            let to = tidy(to);
            for (rest, item) in self.under(from, true) {
                taken.push((format!("{to}{rest}"), item.value));
            }
        }
        let changed = !taken.is_empty();
        for (path, value) in taken {
            self.insert(path, value);
        }
        changed
    }

    /// 刪到資源回收筒：先收起來（同一個路徑新建的檔案不會拿到舊的）
    pub fn trashed(&mut self, items: &[String]) -> bool {
        let before = self.binned.len();
        for path in items {
            let found = self.under(path, true);
            self.binned.extend(found.into_iter().map(|(_, n)| n));
        }
        let changed = self.binned.len() != before;
        self.trim_binned();
        changed
    }

    /// 從資源回收筒拿回來（還原、Ctrl+Z）。同一個路徑收過好幾次的拿最近的那一次
    pub fn restored(&mut self, items: &[String]) -> bool {
        let mut changed = false;
        for path in items {
            let key = dir_key(path);
            let mut done = HashSet::new();
            let mut i = self.binned.len();
            while i > 0 {
                i -= 1;
                let at = dir_key(&self.binned[i].path);
                if within(&at, &key) && done.insert(at) {
                    let item = self.binned.remove(i);
                    self.insert(item.path, item.value);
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

    /// 還在用的每一筆（順序不固定）
    pub fn items(&self) -> impl Iterator<Item = &Item<T>> {
        self.live.values().flat_map(HashMap::values)
    }

    /// 還在用的，依路徑排好（寫檔用：內容沒變時寫出來的檔案也一樣）
    pub fn sorted(&self) -> Vec<&Item<T>> {
        let mut all: Vec<&Item<T>> = self.items().collect();
        all.sort_by(|a, b| a.path.cmp(&b.path));
        all
    }

    pub fn binned(&self) -> &[Item<T>] {
        &self.binned
    }

    /// 讀檔時放回收起來的（太多時只留最新的）
    pub fn set_binned(&mut self, binned: Vec<Item<T>>) {
        self.binned = binned;
        self.trim_binned();
    }

    fn trim_binned(&mut self) {
        if self.binned.len() > MAX_BINNED {
            self.binned.drain(..self.binned.len() - MAX_BINNED);
        }
    }

    /// 掛到清單的每一列上（同一個資料夾只查一次資料夾）。`apply` 回傳那一列有沒有變；回傳有沒有任何一列變了
    pub fn attach(&self, entries: &mut [Entry], mut apply: impl FnMut(&mut Entry, Option<&T>) -> bool) -> bool {
        let mut changed = false;
        let mut last: Option<(Arc<str>, Option<&Folder<T>>)> = None;
        for e in entries {
            let folder = match &last {
                Some((dir, folder)) if Arc::ptr_eq(dir, &e.dir) => *folder,
                _ => {
                    let folder = if self.live.is_empty() { None } else { self.live.get(&dir_key(&e.dir)) };
                    last = Some((e.dir.clone(), folder));
                    folder
                }
            };
            let value = folder.and_then(|f| f.get(&paths::fold_case(&e.name))).map(|i| &i.value);
            changed |= apply(e, value);
        }
        changed
    }
}
