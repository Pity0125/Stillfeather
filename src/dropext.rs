//! 右鍵拖曳選單裡其他程式的項目（7-Zip、WinRAR 的解壓縮等）：要查哪些登錄機碼、處理常式的 CLSID 怎麼認。
//! 讀登錄與建立物件在 win/dropmenu.rs。

use crate::paths;

/// 放進 `folder` 時要查的登錄類別（HKCR 下的機碼），同檔案總管：
/// 磁碟根目錄是 Drive，其他是 Directory，兩者都加上 Folder
pub fn classes(folder: &str) -> [&'static str; 2] {
    if paths::is_drive_root(folder) {
        ["Drive", "Folder"]
    } else {
        ["Directory", "Folder"]
    }
}

/// 一個處理常式機碼的 CLSID：寫在預設值；預設值不是 CLSID（例如是說明文字）時機碼名稱本身就是
pub fn handler_clsid(key_name: &str, default_value: Option<&str>) -> Option<u128> {
    default_value.and_then(parse_clsid).or_else(|| parse_clsid(key_name))
}

/// 登錄裡寫的 CLSID「{8-4-4-4-12}」（大小寫都可以）
pub fn parse_clsid(text: &str) -> Option<u128> {
    let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let parts: Vec<&str> = inner.split('-').collect();
    if parts.len() != 5 || parts.iter().zip([8, 4, 4, 4, 12]).any(|(p, n)| p.len() != n || !p.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    u128::from_str_radix(&parts.concat(), 16).ok()
}

/// [`parse_clsid`] 的反向，和登錄裡的寫法相同（封鎖清單用它當值的名稱）
pub fn format_clsid(v: u128) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (v >> 96) as u32,
        (v >> 80) as u16,
        (v >> 64) as u16,
        (v >> 48) as u16,
        (v & 0xFFFF_FFFF_FFFF) as u64
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEVEN_ZIP: &str = "{23170F69-40C1-278A-1000-000100020000}";

    #[test]
    fn classes_by_destination() {
        assert_eq!(classes(r"C:\"), ["Drive", "Folder"]);
        assert_eq!(classes(r"C:\Users\me\Downloads"), ["Directory", "Folder"]);
        assert_eq!(classes(r"\\nas\share"), ["Directory", "Folder"]);
    }

    #[test]
    fn clsid_from_key_or_default_value() {
        let id = 0x23170F69_40C1_278A_1000_000100020000;
        assert_eq!(handler_clsid("7-Zip", Some(SEVEN_ZIP)), Some(id));
        assert_eq!(handler_clsid(SEVEN_ZIP, None), Some(id));
        // 機碼名稱是 CLSID、預設值是說明文字
        assert_eq!(handler_clsid(SEVEN_ZIP, Some("7-Zip Shell Extension")), Some(id));
        assert_eq!(handler_clsid("WinRAR", Some("")), None);
        assert_eq!(handler_clsid("WinRAR", None), None);
    }

    #[test]
    fn clsid_format_round_trips() {
        let lower = "{b41db860-64e4-11d2-9906-e49fadc173ca}";
        let v = parse_clsid(lower).unwrap();
        assert_eq!(format_clsid(v), lower.to_uppercase());
        assert_eq!(parse_clsid(&format!(" {SEVEN_ZIP} ")), parse_clsid(SEVEN_ZIP));
        for bad in ["", "{}", "23170F69-40C1-278A-1000-000100020000", "{23170F69-40C1-278A-1000-00010002000}", "{23170F69-40C1-278A-1000-00010002000G}", "{23170F6940C1278A1000000100020000}", "{+3170F69-40C1-278A-1000-000100020000}"] {
            assert_eq!(parse_clsid(bad), None, "{bad}");
        }
    }
}
