//! 最近去過的資料夾（`recent-folders.json`，和設定檔放在同一個資料夾），與 Ctrl+P「快速前往」的挑選順序。

use crate::json::{self, Value};
use crate::namematch::Needle;
use crate::paths;

pub const FILE_NAME: &str = "recent-folders.json";
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
/// 最多記幾個
pub const MAX: usize = 50;
/// 清單最多列幾個
pub const SHOWN: usize = 12;
/// 還沒打字時，最近去過的最多列幾個（後面接釘選的）
const SHOWN_RECENT: usize = 8;

/// 記下剛去過的資料夾：移到最前面（不分大小寫、結尾的 `\` 不算）
pub fn add(list: &mut Vec<String>, path: &str) {
    list.retain(|p| !paths::same_path(p, path));
    list.insert(0, path.to_string());
    list.truncate(MAX);
}

pub fn to_json(list: &[String]) -> String {
    let items: Vec<String> = list.iter().map(|p| format!("\n    {}", json::quote(p))).collect();
    format!("{{\n  \"Version\": 1,\n  \"Folders\": [{}\n  ]\n}}", items.join(","))
}

/// 讀不懂時當成空的
pub fn from_json(text: &str) -> Vec<String> {
    let Ok(root) = json::parse(text) else { return Vec::new() };
    let Some(Value::Arr(items)) = root.get("Folders") else { return Vec::new() };
    let mut list: Vec<String> = Vec::new();
    for v in items {
        if let Value::Str(p) = v {
            if paths::is_fully_qualified(p) && !list.iter().any(|q| paths::same_path(q, p)) {
                list.push(p.clone());
            }
        }
    }
    list.truncate(MAX);
    list
}

/// 可以前往的一個資料夾
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    /// 顯示的名稱（釘選的用側欄上的名稱，例如「下載」）
    pub name: String,
    pub pinned: bool,
}

/// Ctrl+P 列出哪些：`recent`（新到舊）與 `pinned` 裡符合 `query` 的，不含 `current`。
/// `query` 用空白分成幾個詞，每個詞都要出現在名稱或路徑裡；只靠名稱就符合的排前面，
/// 其餘照原本的順序（最近去過的在前，接著釘選的）。
pub fn rank(query: &str, recent: &[String], pinned: &[(String, String)], current: &str) -> Vec<Target> {
    let words: Vec<Needle> = query.split_whitespace().filter_map(Needle::new).collect();
    let pin_name = |path: &str| pinned.iter().find(|(p, _)| paths::same_path(p, path)).map(|(_, n)| n.clone());
    let mut all: Vec<Target> = Vec::new();
    let recent_count = if words.is_empty() { SHOWN_RECENT } else { MAX };
    for path in recent.iter().filter(|p| !paths::same_path(p, current)).take(recent_count) {
        let pin = pin_name(path);
        let pinned = pin.is_some();
        all.push(Target { name: pin.unwrap_or_else(|| paths::tab_title(path)), path: path.clone(), pinned });
    }
    for (path, name) in pinned {
        if !paths::same_path(path, current) && !all.iter().any(|t| paths::same_path(&t.path, path)) {
            all.push(Target { path: path.clone(), name: name.clone(), pinned: true });
        }
    }
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let mut by_name: Vec<Target> = Vec::new();
    let mut by_path: Vec<Target> = Vec::new();
    for t in all {
        let (name, folder, path) = (wide(&t.name), wide(&paths::tab_title(&t.path)), wide(&t.path));
        if words.iter().all(|w| w.matches(&name) || w.matches(&folder)) {
            by_name.push(t);
        } else if words.iter().all(|w| w.matches(&name) || w.matches(&path)) {
            by_path.push(t);
        }
    }
    by_name.extend(by_path);
    by_name.truncate(SHOWN);
    by_name
}

/// 路徑列自動完成：把輸入的字拆成「要列出的資料夾」與「名稱開頭」。`~` 開頭換成 `home`。
/// 不像路徑（沒有 `\`、`/`，也不是 `~`）時，列出目前資料夾 `here` 裡的。回傳 None 表示沒有可以完成的。
pub fn split_completion(input: &str, home: &str, here: &str) -> Option<(String, String)> {
    let text = input.trim_start().trim_start_matches('"');
    if text.is_empty() {
        return None;
    }
    let text = expand_home(text, home).replace('/', "\\");
    match text.rfind('\\') {
        Some(at) => {
            let (dir, leaf) = text.split_at(at + 1);
            // `\\伺服器` 這種還沒打到共用資料夾的不列
            if dir == r"\\" || dir == r"\" && here.is_empty() {
                return None;
            }
            let dir = if paths::is_fully_qualified(dir) {
                dir.to_string()
            } else if here.is_empty() {
                return None;
            } else if let Some(rest) = dir.strip_prefix('\\') {
                paths::join(&paths::drive_root(here)?, rest)
            } else {
                paths::join(here, dir)
            };
            Some((dir, leaf.to_string()))
        }
        None if here.is_empty() || text.contains(':') => None,
        None => Some((here.to_string(), text)),
    }
}

/// `~`、`~\…` 換成使用者資料夾（`~$檔名` 這類不算）
pub fn expand_home(input: &str, home: &str) -> String {
    match input.strip_prefix('~') {
        Some("") => home.to_string(),
        Some(rest) if rest.starts_with(['\\', '/']) => format!("{}{}", paths::trim_end_sep(home), rest),
        _ => input.to_string(),
    }
}

/// 從資料夾裡的子資料夾挑出名稱符合的：開頭符合的在前，其次是中間符合的；各自維持原本的順序
pub fn complete(mut names: Vec<String>, leaf: &str) -> Vec<String> {
    if leaf.is_empty() {
        names.truncate(SHOWN);
        return names;
    }
    let low = leaf.to_lowercase();
    let (mut starts, rest): (Vec<String>, Vec<String>) = names.into_iter().partition(|n| n.to_lowercase().starts_with(&low));
    starts.extend(rest.into_iter().filter(|n| n.to_lowercase().contains(&low)));
    starts.truncate(SHOWN);
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn newest_first_without_duplicates() {
        let mut list = v(&[r"C:\a", r"C:\b"]);
        add(&mut list, r"c:\B\");
        assert_eq!(list, v(&[r"c:\B\", r"C:\a"]));
        for i in 0..MAX + 5 {
            add(&mut list, &format!(r"C:\x{i}"));
        }
        assert_eq!(list.len(), MAX);
        assert_eq!(from_json(&to_json(&list)), list);
        assert!(from_json("{").is_empty());
        assert!(from_json(r#"{"Folders":["relative",1]}"#).is_empty());
        assert_eq!(from_json(&to_json(&[])), Vec::<String>::new());
    }

    #[test]
    fn ranking_prefers_name_matches_then_recency() {
        let recent = v(&[r"C:\work\report\old", r"C:\photo", r"C:\now"]);
        let pinned = vec![(r"C:\Users\me\Downloads".to_string(), "下載".to_string()), (r"C:\report".to_string(), "report".to_string())];
        let names = |q: &str| rank(q, &recent, &pinned, r"c:\now\").into_iter().map(|t| t.path).collect::<Vec<_>>();
        assert_eq!(names(""), v(&[r"C:\work\report\old", r"C:\photo", r"C:\Users\me\Downloads", r"C:\report"]));
        assert_eq!(names("REPORT"), v(&[r"C:\report", r"C:\work\report\old"]));
        assert_eq!(names("下載"), v(&[r"C:\Users\me\Downloads"]));
        assert_eq!(names("down"), v(&[r"C:\Users\me\Downloads"]));
        assert_eq!(names("work old"), v(&[r"C:\work\report\old"]));
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn completion_splits_folder_and_prefix() {
        let split = |s: &str| split_completion(s, r"C:\Users\me", r"D:\data\sub");
        assert_eq!(split(r"C:\Win"), Some((r"C:\".into(), "Win".into())));
        assert_eq!(split(r"C:\Windows\"), Some((r"C:\Windows\".into(), "".into())));
        assert_eq!(split("~/Down"), Some((r"C:\Users\me\".into(), "Down".into())));
        assert_eq!(split(r"\To"), Some((r"D:\".into(), "To".into())));
        assert_eq!(split("Pho"), Some((r"D:\data\sub".into(), "Pho".into())));
        assert_eq!(split(r"Photos\20"), Some((r"D:\data\sub\Photos\".into(), "20".into())));
        assert_eq!(split(""), None);
        assert_eq!(split("C:"), None);
        assert_eq!(split(r"\\nas"), None);
        assert_eq!(split_completion("abc", r"C:\Users\me", ""), None);
    }

    #[test]
    fn home_and_completion_order() {
        assert_eq!(expand_home("~", r"C:\Users\me"), r"C:\Users\me");
        assert_eq!(expand_home(r"~\Pictures", r"C:\Users\me"), r"C:\Users\me\Pictures");
        assert_eq!(expand_home("~$doc.docx", r"C:\Users\me"), "~$doc.docx");
        assert_eq!(complete(v(&["beta-al", "Alpha", "gamma-al", "delta"]), "al"), v(&["Alpha", "beta-al", "gamma-al"]));
        assert_eq!(complete(v(&["file2", "file10"]), ""), v(&["file2", "file10"]));
    }
}
