//! 側欄的資源回收筒畫面用的共用部分（讀取在 win/recyclebin.rs，`$I` 紀錄的格式見 [`crate::undo`]）。
//!
//! 清單沿用搜尋結果的清單，每一項的「資料夾」欄放的是記號：`\u{1}原始資料夾\u{1}第幾筆紀錄`。控制字元不能出現在
//! Windows 的路徑裡，所以開啟、刪除、改名、搬移等任何操作都找不到它，不會動到原始位置上後來建立的同名檔案。

/// 記號的分隔字元
const MARK: char = '\u{1}';

/// 資源回收筒裡的一個項目
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinItem {
    /// 原本的完整路徑
    pub original: String,
    /// `$I` 紀錄檔
    pub info: String,
    /// `$R` 資料（檔案或資料夾本身）
    pub data: String,
}

impl BinItem {
    /// 永久刪除前的最後一道檢查：紀錄與資料要在同一個磁碟、同一個使用者的 `X:\$Recycle.Bin\<SID>\` 裡，
    /// 名稱成對（`$I…`、`$R…`，後面相同）。不是的話一律不刪。
    pub fn is_record(&self) -> bool {
        fn split(path: &str) -> Option<[&str; 4]> {
            // 「*」「?」在 SHFileOperation 是萬用字元
            if path.contains(['*', '?', '\0', '/']) {
                return None;
            }
            let mut parts = path.split('\\');
            let found = [parts.next()?, parts.next()?, parts.next()?, parts.next()?];
            parts.next().is_none().then_some(found)
        }
        fn tail<'a>(name: &'a str, mark: &str) -> Option<&'a str> {
            let head = name.get(..2)?;
            (head.eq_ignore_ascii_case(mark) && name.len() > 2).then(|| &name[2..])
        }
        let (Some(info), Some(data)) = (split(&self.info), split(&self.data)) else { return false };
        let drive = info[0].len() == 2 && info[0].as_bytes()[0].is_ascii_alphabetic() && info[0].ends_with(':');
        drive
            && info[0].eq_ignore_ascii_case(data[0])
            && info[1].eq_ignore_ascii_case("$Recycle.Bin")
            && data[1].eq_ignore_ascii_case("$Recycle.Bin")
            && info[2].starts_with("S-")
            && info[2] == data[2]
            && matches!((tail(info[3], "$I"), tail(data[3], "$R")), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
    }
}

/// 清單項目的「資料夾」欄：原始資料夾加上記號與紀錄編號
pub fn marked_dir(folder: &str, index: usize) -> String {
    format!("{MARK}{folder}{MARK}{index}")
}

/// 記號裡的（原始資料夾, 紀錄編號）；不是記號時 None
pub fn parse_dir(dir: &str) -> Option<(&str, usize)> {
    let (folder, index) = dir.strip_prefix(MARK)?.rsplit_once(MARK)?;
    Some((folder, index.parse().ok()?))
}

/// 畫面上顯示的資料夾：記號拿掉，其他照原樣
pub fn shown_dir(dir: &str) -> &str {
    parse_dir(dir).map_or(dir, |(folder, _)| folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_folders_round_trip_and_never_name_a_real_path() {
        let dir = marked_dir(r"C:\Users\pity0\文件", 17);
        assert_eq!(parse_dir(&dir), Some((r"C:\Users\pity0\文件", 17)));
        assert_eq!(shown_dir(&dir), r"C:\Users\pity0\文件");
        assert!(dir.starts_with('\u{1}'));
        // 一般的路徑不受影響
        assert_eq!(parse_dir(r"C:\Users"), None);
        assert_eq!(shown_dir(r"C:\Users"), r"C:\Users");
        // 排序時同一個資料夾的項目排在一起，子資料夾在它後面
        assert!(marked_dir(r"C:\a", 9) < marked_dir(r"C:\a\b", 1));
    }

    #[test]
    fn only_paired_records_inside_the_recycle_bin_can_be_purged() {
        let item = |info: &str, data: &str| BinItem { original: r"C:\a\b.txt".into(), info: info.into(), data: data.into() };
        assert!(item(r"C:\$Recycle.Bin\S-1-5-21-1\$IAB12CD.txt", r"C:\$Recycle.Bin\S-1-5-21-1\$RAB12CD.txt").is_record());
        // 資料夾沒有副檔名、磁碟代號大小寫不同
        assert!(item(r"D:\$RECYCLE.BIN\S-1-5-21-1\$IXYZ123", r"d:\$Recycle.Bin\S-1-5-21-1\$RXYZ123").is_record());
        for (info, data) in [
            // 資料不在回收筒裡
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB.txt", r"C:\Users\pity0\b.txt"),
            // 整個回收筒、整個使用者資料夾
            (r"C:\$Recycle.Bin\S-1-5-21-1\$I", r"C:\$Recycle.Bin\S-1-5-21-1\$R"),
            (r"C:\$Recycle.Bin\S-1-5-21-1", r"C:\$Recycle.Bin\S-1-5-21-1"),
            // 更深的路徑、萬用字元、斜線
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB", r"C:\$Recycle.Bin\S-1-5-21-1\$RAB\inner"),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$I*", r"C:\$Recycle.Bin\S-1-5-21-1\$R*"),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB", "C:\\$Recycle.Bin\\S-1-5-21-1\\$RAB/.."),
            // 不成對：不同名稱、不同使用者、不同磁碟、前綴錯
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB", r"C:\$Recycle.Bin\S-1-5-21-1\$RCD"),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB", r"C:\$Recycle.Bin\S-1-5-21-2\$RAB"),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IAB", r"D:\$Recycle.Bin\S-1-5-21-1\$RAB"),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$RAB", r"C:\$Recycle.Bin\S-1-5-21-1\$IAB"),
            // 網路路徑
            (r"\\nas\$Recycle.Bin\S-1-5-21-1\$IAB", r"\\nas\$Recycle.Bin\S-1-5-21-1\$RAB"),
        ] {
            assert!(!item(info, data).is_record(), "{info} / {data}");
        }
    }
}
