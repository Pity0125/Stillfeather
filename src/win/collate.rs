//! 名稱排序鍵：用 Windows 的地區排序，和檔案總管相同。
//!
//! 順序看使用者的地區格式（簡體中文依拼音、繁體中文依筆畫、重音字母和原字母排在一起），
//! 數字照大小比（file2 < file10）、不分大小寫。排序鍵直接比位元組，排十萬個項目也只要每個算一次。

use super::sys::*;

/// `LCMapStringEx` 的旗標：和檔案總管（`StrCmpLogicalW`）的名稱順序相同，見下面的測試
const LCMAP_SORTKEY: u32 = 0x0000_0400;
const NORM_IGNORECASE: u32 = 0x0000_0001;
const SORT_DIGITSASNUMBERS: u32 = 0x0000_0008;
const FLAGS: u32 = LCMAP_SORTKEY | NORM_IGNORECASE | SORT_DIGITSASNUMBERS;

/// 一個名稱的排序鍵（使用者的地區格式）
pub fn name_key(name: &str) -> Vec<u8> {
    key_in(std::ptr::null(), name)
}

/// `locale` 是空指標時用使用者的地區格式
fn key_in(locale: *const u16, name: &str) -> Vec<u8> {
    let wide: Vec<u16> = name.encode_utf16().collect();
    if wide.is_empty() {
        return Vec::new();
    }
    // 排序鍵的大小單位是位元組（不是字元）
    let map = |key: *mut u8, cap: usize| unsafe {
        LCMapStringEx(locale, FLAGS, wide.as_ptr(), wide.len() as i32, key.cast(), cap as i32, std::ptr::null(), std::ptr::null(), 0)
    };
    // 大多不超過每字 8 位元組；不夠時再問要多大
    let mut key = vec![0u8; wide.len() * 8 + 16];
    let mut len = map(key.as_mut_ptr(), key.len());
    if len <= 0 {
        let need = map(std::ptr::null_mut(), 0);
        if need > 0 {
            key.resize(need as usize, 0);
            len = map(key.as_mut_ptr(), key.len());
        }
    }
    if len <= 0 {
        // 系統排不出來（不應該發生）：照小寫的位元組
        return name.to_lowercase().into_bytes();
    }
    key.truncate(len as usize);
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::util::wide;
    use std::cmp::Ordering;

    #[cfg_attr(windows, link(name = "shlwapi", kind = "raw-dylib"))]
    extern "system" {
        fn StrCmpLogicalW(a: *const u16, b: *const u16) -> i32;
    }

    const NAMES: &[&str] = &[
        "a", "A2", "a10", "a2", "B", "b", "Zeta", "éclair", "egg", "Eve", "_temp", "-dash", "~tilde", "(1)", "[x]", "#1", "@at", "1", "2", "10", "007", "7",
        "file.txt", "file (2).txt", "file-2.txt", "file_2.txt", "file2.txt", "file10.txt", "co-op", "coop", "co op", "it's", "its",
        "阿", "波", "中", "一", "人", "龍", "新建資料夾", "新建資料夾 (2)", "新建文本文档.txt", "照片", "文件", "下載", "音樂", "ｆｕｌｌ", "full", "あ", "ア", "한", "😀",
    ];

    #[test]
    fn same_order_as_explorer() {
        let mut mine: Vec<&str> = NAMES.to_vec();
        mine.sort_by(|a, b| name_key(a).cmp(&name_key(b)).then_with(|| a.cmp(b)));
        let mut explorer: Vec<&str> = NAMES.to_vec();
        explorer.sort_by(|a, b| match unsafe { StrCmpLogicalW(wide(a).as_ptr(), wide(b).as_ptr()) } {
            0 => a.cmp(b),
            n if n < 0 => Ordering::Less,
            _ => Ordering::Greater,
        });
        assert_eq!(mine, explorer);
    }

    #[test]
    fn chinese_follows_pinyin_or_strokes_by_locale() {
        let sorted = |locale: &str| {
            let tag = wide(locale);
            let mut v = vec!["中", "龍", "阿", "一", "人"];
            v.sort_by_key(|s| key_in(tag.as_ptr(), s));
            v
        };
        assert_eq!(sorted("zh-CN"), ["阿", "龍", "人", "一", "中"], "拼音 a long ren yi zhong");
        assert_eq!(sorted("zh-TW"), ["一", "人", "中", "阿", "龍"], "筆畫 1 2 4 8 16");
    }

    #[test]
    fn long_and_empty_names() {
        let long = "漢".repeat(255);
        assert!(name_key(&long).len() > 255);
        assert!(name_key("").is_empty());
        assert_eq!(name_key("ABC"), name_key("abc"));
    }
}
