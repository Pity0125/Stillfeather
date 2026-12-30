//! 自訂的位置圖示（設定的 `CustomIcons`）：側欄、分頁與「本機」頁上的位置圖示可以換成自己的圖片，
//! 沒換的照「圖示樣式」。這裡是和 Windows 無關的部分：有哪些種類、檔名、匯出匯入時的檢查。
//!
//! 一種位置一張圖，存在設定檔旁邊的 [`DIR_NAME`] 資料夾，一種一個檔，格式和側欄左上角的圖示一樣（[`Logo`]）。
//! 有哪些圖以資料夾裡的檔案為準，設定只記開或關。

use crate::base64;
use crate::brand::Logo;
use crate::json::{self, Value};
use std::collections::BTreeMap;

/// 放圖片的資料夾（在設定檔旁邊）
pub const DIR_NAME: &str = "icons";
/// 存下來的圖片最長邊
pub const MAX_EDGE: u32 = 256;
/// 一個檔案最大多少（檔頭加上最長邊的正方形）
pub const MAX_FILE_BYTES: usize = 12 + (MAX_EDGE * MAX_EDGE * 4) as usize;

/// 種類的代號：檔名和匯出檔用這個，不能改名。順序是設定裡列出的順序
pub const KINDS: [&str; 22] = [
    "this-pc",
    "home",
    "desktop",
    "documents",
    "downloads",
    "pictures",
    "music",
    "videos",
    "onedrive",
    "icloud",
    "folder",
    "recent",
    "projects",
    "recycle-bin",
    "system-drive",
    "drive",
    "removable-drive",
    "network-drive",
    "disc",
    "phone",
    "network",
    "computer",
];

/// 代號 → 圖檔內容
pub type Pictures = BTreeMap<&'static str, Vec<u8>>;

pub fn file_name(kind: &str) -> String {
    format!("{kind}.bin")
}

/// 讀圖檔的內容。格式不對或太大是 None
pub fn decode(bytes: &[u8]) -> Option<Logo> {
    if bytes.len() > MAX_FILE_BYTES {
        return None;
    }
    Logo::decode(bytes).filter(|l| l.width <= MAX_EDGE && l.height <= MAX_EDGE)
}

/// 匯出檔裡的那一段（代號 → base64）
pub fn to_json(pictures: &Pictures) -> String {
    let items: Vec<String> = pictures.iter().map(|(kind, bytes)| format!("{}: {}", json::quote(kind), json::quote(&base64::encode(bytes)))).collect();
    format!("{{{}}}", items.join(", "))
}

/// 讀匯出檔的那一段。不認得的代號（較新的版本多出來的）和壞掉的圖略過
pub fn from_json(value: Option<&Value>) -> Pictures {
    let Some(Value::Obj(items)) = value else { return Pictures::new() };
    items
        .iter()
        .filter_map(|(name, v)| {
            let kind = KINDS.iter().find(|k| *k == name)?;
            let Value::Str(s) = v else { return None };
            Some((*kind, base64::decode(s).filter(|b| decode(b).is_some())?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Vec<u8> {
        Logo { width: w, height: h, pixels: vec![0x80FF_0000; (w * h) as usize] }.encode()
    }

    #[test]
    fn kinds_are_distinct_file_names() {
        let mut names: Vec<String> = KINDS.iter().map(|k| file_name(k)).collect();
        assert!(names.iter().all(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '-' || c == '.')));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), KINDS.len());
    }

    #[test]
    fn only_small_valid_pictures() {
        assert!(decode(&picture(MAX_EDGE, MAX_EDGE)).is_some());
        assert!(decode(&picture(MAX_EDGE, 1)).is_some());
        assert!(decode(&picture(MAX_EDGE + 1, 1)).is_none());
        assert!(decode(b"").is_none());
        assert!(decode(b"SFL1 not a picture").is_none());
    }

    #[test]
    fn round_trip_skips_what_it_does_not_know() {
        let pictures: Pictures = [("desktop", picture(4, 2)), ("this-pc", picture(1, 1))].into();
        let text = to_json(&pictures);
        assert_eq!(from_json(Some(&json::parse(&text).unwrap())), pictures);
        let odd = text.replacen('{', r#"{"future-kind": "AAAA", "music": "AAAA", "videos": 3, "#, 1);
        assert_eq!(from_json(Some(&json::parse(&odd).unwrap())), pictures);
        assert!(from_json(None).is_empty());
        assert!(from_json(Some(&Value::Null)).is_empty());
        assert_eq!(to_json(&Pictures::new()), "{}");
    }
}
