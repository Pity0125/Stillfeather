//! 精簡右鍵選單：哪些項目要顯示。
//!
//! - Stillfeather 自己的項目用固定的代號（[`BUILTINS`]）
//! - Windows 與其他程式加的項目用動詞；沒有動詞時用名稱，名稱裡的檔名換成「…」（[`shell_item`]），
//!   換一個檔案按右鍵時還認得是同一項
//! - 使用者沒動過的項目照預設（常用的顯示）；動過的記在設定的 `compact_show`、`compact_hide`

use crate::json::{self, Value};

/// Stillfeather 自己的項目：（代號, 預設顯示）。順序就是設定裡列出的順序
pub const BUILTINS: [(&str, bool); 24] = [
    ("open", true),
    ("newtab", true),
    ("powershell", true),
    ("location", true),
    ("preview", false),
    ("cut", true),
    ("copy", true),
    ("paste", true),
    ("rename", true),
    ("namefrom", false),
    ("delete", true),
    ("pin", true),
    ("startmenu", false),
    ("note", false),
    ("status", false),
    ("tofolder", false),
    ("copypath", true),
    ("properties", true),
    ("view", true),
    ("sort", true),
    ("undo", true),
    ("refresh", true),
    ("newfolder", true),
    ("selectall", false),
];

/// 其他程式的項目最多記幾個
pub const MAX_KNOWN: usize = 200;
/// 一個代號或名稱最長幾個字
pub const MAX_LEN: usize = 160;

/// 使用者沒改過時，內建項目要不要顯示
pub fn builtin_default(key: &str) -> bool {
    BUILTINS.iter().any(|(k, on)| *k == key && *on)
}

/// 其他程式的一個右鍵項目
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellItem {
    /// 記在設定裡的代號（`v:動詞` 或 `n:名稱`）
    pub key: String,
    /// 設定裡顯示的名稱
    pub label: String,
}

/// 由選單文字、動詞與選取項目的名稱算出代號和顯示名稱。分隔線或沒有文字的回傳 None。
/// `names`：按右鍵時選取的項目（或資料夾）的檔名
pub fn shell_item(text: &str, verb: &str, names: &[&str]) -> Option<ShellItem> {
    let label = plain_label(text, names);
    if label.is_empty() {
        return None;
    }
    let verb = verb.trim().to_lowercase();
    // 有些程式的動詞是亂數或 CLSID，每次不同：這種用名稱認
    let stable = !verb.is_empty() && !verb.starts_with('{') && !verb.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let key = if stable { format!("v:{verb}") } else { format!("n:{}", label.to_lowercase()) };
    Some(ShellItem { key: clip(&key), label: clip(&label) })
}

fn clip(s: &str) -> String {
    s.chars().take(MAX_LEN).collect()
}

/// 選單文字整理成顯示名稱：拿掉底線字母的記號、Tab 後的快速鍵、結尾的刪節號，檔名換成「…」
fn plain_label(text: &str, names: &[&str]) -> String {
    let text = text.split('\t').next().unwrap_or("");
    // 中文選單的「(&E)」整個拿掉
    let mut s = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' && chars.get(i + 1) == Some(&'&') && chars.get(i + 3) == Some(&')') {
            i += 4;
            continue;
        }
        if chars[i] == '&' {
            // 「&&」是一個「&」
            if chars.get(i + 1) == Some(&'&') {
                s.push('&');
                i += 1;
            }
        } else {
            s.push(chars[i]);
        }
        i += 1;
    }
    // 引號裡是檔名的換掉（引號裡的程式名稱，例如「記事本」，要留著）
    for (open, close) in [('"', '"'), ('“', '”'), ('「', '」'), ('『', '』'), ('\'', '\'')] {
        s = mask_quoted(&s, open, close, names);
    }
    // 沒有引號的：整個檔名，或放在壓縮檔名前面的主檔名（「壓縮成 photo.zip」）
    for name in names {
        let stem = name.rsplit_once('.').map_or(*name, |(stem, _)| stem);
        // 短又沒有副檔名的（名叫「Git」的資料夾）不整個換，不然「Git Bash Here」會被改掉
        if (name.contains('.') && name.chars().count() >= 3) || name.chars().count() >= 8 {
            s = s.replace(name, "…");
        }
        if stem.chars().count() >= 2 {
            for tail in [".zip", ".7z", ".rar", ".tar", "\\", "/"] {
                s = s.replace(&format!("{stem}{tail}"), &format!("…{tail}"));
            }
        }
    }
    s.trim().trim_end_matches("...").trim_end_matches('…').trim().to_string()
}

/// 引號裡的是檔名時換成的字（不是檔名回傳 None）：壓縮檔名留下副檔名，「壓縮成 ….zip」和「….7z」才分得開
fn masked(inner: &str, names: &[&str]) -> Option<String> {
    let l = inner.to_lowercase();
    if let Some(ext) = [".zip", ".7z", ".rar", ".tar", ".gz"].iter().find(|e| l.ends_with(*e)) {
        return Some(format!("…{ext}"));
    }
    let named = names.iter().any(|name| {
        let stem = name.rsplit_once('.').map_or(*name, |(stem, _)| stem);
        stem.chars().count() >= 2 && inner.contains(stem)
    });
    (named || l.ends_with('\\')).then(|| "…".to_string())
}

/// `open`…`close` 之間的檔名換成「…」。單引號只在前面是空白或開頭時算（「Program's」不是引號）
fn mask_quoted(s: &str, open: char, close: char, names: &[&str]) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts = c == open && (open != '\'' || i == 0 || chars[i - 1] == ' ');
        if starts {
            if let Some(len) = chars[i + 1..].iter().position(|x| *x == close) {
                let inner: String = chars[i + 1..i + 1 + len].iter().collect();
                if let Some(mask) = (len > 0).then(|| masked(&inner, names)).flatten() {
                    out.push(open);
                    out.push_str(&mask);
                    out.push(close);
                    i += len + 2;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 其他程式的項目，使用者沒改過時要不要顯示：常用的（開啟方式、壓縮與解壓縮、新增、以系統管理員身分執行）
pub fn shell_default(item: &ShellItem) -> bool {
    const VERBS: [&str; 4] = ["v:openas", "v:runas", "v:extract", "v:new"];
    if VERBS.contains(&item.key.as_str()) {
        return true;
    }
    let l = item.label.to_lowercase();
    // 「新增」子選單（名稱要整個相同：「新增至我的最愛」之類的不算）
    if ["新增", "新建", "new"].contains(&l.as_str()) {
        return true;
    }
    [
        "開啟檔案", "開啟方式", "打开方式", "open with", "以系統管理員身分", "以管理员身份", "run as administrator", "解壓縮全部", "全部提取", "extract all",
        "7-zip", "winrar", "bandizip", "壓縮", "解壓", "压缩", "解压", "compress", "extract",
    ]
    .iter()
    .any(|word| l.contains(word))
}

/// 使用者的選擇（`show`：打開的、`hide`：關掉的）蓋過預設
pub fn shown(key: &str, default: bool, show: &[String], hide: &[String]) -> bool {
    if hide.iter().any(|k| k == key) {
        false
    } else {
        default || show.iter().any(|k| k == key)
    }
}

/// 使用者把 `key` 打開或關掉：和預設一樣時兩個清單都不記
pub fn set_shown(key: &str, on: bool, default: bool, show: &mut Vec<String>, hide: &mut Vec<String>) {
    show.retain(|k| k != key);
    hide.retain(|k| k != key);
    if on != default {
        let list = if on { show } else { hide };
        if list.len() < MAX_KNOWN {
            list.push(key.to_string());
        }
    }
}

/// 看過的其他程式項目（設定裡要列出來給使用者勾）。回傳有沒有加新的
pub fn remember(known: &mut Vec<ShellItem>, items: impl IntoIterator<Item = ShellItem>) -> bool {
    let mut changed = false;
    for item in items {
        if let Some(at) = known.iter().position(|k| k.key == item.key) {
            // 同一個動詞換了名稱（換了語言、程式更新）：用新的
            if known[at].label != item.label {
                known[at].label = item.label;
                changed = true;
            }
        } else if known.len() < MAX_KNOWN {
            known.push(item);
            changed = true;
        }
    }
    changed
}

const FILE_VERSION: i64 = 1;
/// 看過的項目存的檔名（和設定檔放在一起）
pub const FILE_NAME: &str = "menu-items.json";
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub fn to_json(known: &[ShellItem]) -> String {
    let rows: Vec<String> = known.iter().map(|k| format!("[{}, {}]", json::quote(&k.key), json::quote(&k.label))).collect();
    format!("{{\n\"Version\": {FILE_VERSION},\n\"Items\": [\n{}\n]\n}}\n", rows.join(",\n"))
}

/// 讀不懂的部分略過（只是一份看過的清單）
pub fn from_json(text: &str) -> Vec<ShellItem> {
    let Ok(root) = json::parse(text) else { return Vec::new() };
    let Some(Value::Arr(rows)) = root.get("Items") else { return Vec::new() };
    let mut out = Vec::new();
    remember(
        &mut out,
        rows.iter().filter_map(|row| match row {
            Value::Arr(pair) => match pair.as_slice() {
                [Value::Str(key), Value::Str(label)] if !key.is_empty() && !label.is_empty() => Some(ShellItem { key: clip(key), label: clip(label) }),
                _ => None,
            },
            _ => None,
        }),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, verb: &str, names: &[&str]) -> ShellItem {
        shell_item(text, verb, names).unwrap()
    }

    #[test]
    fn same_item_for_different_files() {
        for (a, na, b, nb) in [
            ("壓縮成 \"photo.zip\"(&Q)", "photo.png", "壓縮成 \"report.zip\"(&Q)", "report.docx"),
            ("Add to photo.zip", "photo.png", "Add to report.zip", "report.docx"),
            ("解壓縮到 photo\\", "photo.zip", "解壓縮到 report\\", "report.zip"),
            ("以「記事本」編輯 photo.png…", "photo.png", "以「記事本」編輯 report.docx…", "report.docx"),
        ] {
            assert_eq!(item(a, "", &[na]), item(b, "", &[nb]), "{a}");
        }
        assert_eq!(item("Open with Code", "", &["a"]).label, "Open with Code");
        assert_eq!(item("開啟檔案(&H)", "", &[]).label, "開啟檔案");
        assert_eq!(item("Edit with Notepad++ && more...\tCtrl+E", "", &[]).label, "Edit with Notepad++ & more");
        assert_eq!(item("Bob's Tool", "", &[]).label, "Bob's Tool");
        // 同一個檔案的 zip 和 7z 是兩個項目
        assert_eq!(item("壓縮為「bt.zip」", "", &["bt.txt"]).label, "壓縮為「….zip」");
        assert_ne!(item("壓縮為「bt.zip」", "", &["bt.txt"]).key, item("壓縮為「bt.7z」(&7)", "", &["bt.txt"]).key);
        // 引號裡的程式名稱、和資料夾同名的字都留著
        assert_eq!(item("以「記事本」編輯", "", &["photo.png"]).label, "以「記事本」編輯");
        assert_eq!(item("Git Bash Here", "", &["Git"]).label, "Git Bash Here");
        assert!(shell_item("", "open", &[]).is_none());
    }

    #[test]
    fn verbs_identify_items_when_stable() {
        assert_eq!(item("Run as &administrator", "RunAs", &[]).key, "v:runas");
        assert_eq!(item("Tool", "{645FF040-5081-101B-9F08-00AA002F954E}", &[]).key, "n:tool");
        assert_eq!(item("Tool", "0a1b-22", &[]).key, "n:tool");
    }

    #[test]
    fn common_items_are_on_by_default() {
        for (text, verb) in [("開啟檔案(&H)", ""), ("Open with", "openas"), ("7-Zip", ""), ("壓縮成 \"a.zip\"", ""), ("全部解壓縮", ""), ("新增(&W)", ""), ("以系統管理員身分執行(&A)", "")] {
            assert!(shell_default(&item(text, verb, &[])), "{text}");
        }
        for text in ["授與存取權給", "還原舊版(&V)", "新增至媒體櫃", "上傳到雲端硬碟", "使用 Microsoft Defender 掃描"] {
            assert!(!shell_default(&item(text, "", &[])), "{text}");
        }
        assert!(builtin_default("copy"));
        assert!(!builtin_default("note"));
        assert!(!builtin_default("nothing"));
    }

    #[test]
    fn choices_override_defaults() {
        let (mut show, mut hide) = (Vec::new(), Vec::new());
        set_shown("copy", false, true, &mut show, &mut hide);
        set_shown("note", true, false, &mut show, &mut hide);
        assert!(!shown("copy", true, &show, &hide));
        assert!(shown("note", false, &show, &hide));
        assert!(shown("cut", true, &show, &hide));
        // 改回預設：不再記
        set_shown("copy", true, true, &mut show, &mut hide);
        set_shown("note", false, false, &mut show, &mut hide);
        assert!(show.is_empty() && hide.is_empty());
    }

    #[test]
    fn remembered_items_round_trip() {
        let mut known = Vec::new();
        assert!(remember(&mut known, [item("7-Zip", "", &[]), item("Git \"Bash\"", "git_shell", &[])]));
        assert!(!remember(&mut known, [item("7-Zip", "", &[])]));
        assert_eq!(from_json(&to_json(&known)), known);
        assert!(from_json("not json").is_empty());
        let many = (0..MAX_KNOWN + 5).map(|i| item(&format!("Tool {i}x"), "", &[]));
        remember(&mut known, many);
        assert_eq!(known.len(), MAX_KNOWN);
    }
}
