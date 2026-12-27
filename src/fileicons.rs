//! 清單裡「每個檔案各自有圖示」的檔案類型（捷徑、程式、圖示檔…）。
//!
//! 一般檔案的圖示只看副檔名，同一種副檔名共用一個（見 `src/win/icons.rs`）。這些類型不行：
//! 每個捷徑顯示它自己指定的圖示或目標程式的圖示，每個 .exe 有自己的圖示。圖示要用檔案的完整路徑
//! 向 Windows 取，快取也要以檔案（路徑、修改時間、大小）區分，不能把不同的 .lnk 當成同一個。
//! Windows 端（背景載入、加進清單的影像清單）在 `src/win/fileicons.rs`。
//!
//! 圖示上的標記（[`Badges`]）也在這裡：Windows 的覆蓋圖示（加密軟體、同步狀態等）和 NTFS 加密的鎖頭，
//! 每個檔案各自查一次，記在 [`BadgeCache`]。

use crate::entry::Entry;
use std::collections::HashMap;

/// 圖示由檔案本身決定的副檔名（登錄的 DefaultIcon 是 "%1"，或有自己的圖示處理程式）
const PER_FILE: &[&str] = &["lnk", "url", "pif", "appref-ms", "website", "exe", "scr", "cpl", "ico", "cur", "ani"];
/// 捷徑類：圖示加上捷徑箭頭（和檔案總管相同）
const SHORTCUTS: &[&str] = &["lnk", "url", "pif", "appref-ms", "website"];

/// 一次執行最多記住幾個檔案的圖示（每個佔清單影像清單的一格）；超過時其餘的顯示副檔名的圖示
pub const MAX_FILE_ICONS: usize = 4096;
/// 最多記住幾個檔案的標記；超過時整個清掉重記
pub const MAX_BADGES: usize = 20_000;
/// 剛查完這麼短的時間內收到的變更通知不理：避免某個處理常式查一次就發一次通知時不停重查
const SETTLE_MS: u64 = 500;

/// 圖示上的標記
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Badges {
    /// Windows 覆蓋圖示的編號（0 = 沒有）：加密軟體的鎖頭、OneDrive 同步狀態等，和檔案總管相同
    pub overlay: u8,
    /// NTFS 加密（EFS）的檔案：另外畫鎖頭
    pub encrypted: bool,
}

impl Badges {
    pub fn is_empty(self) -> bool {
        self.overlay == 0 && !self.encrypted
    }
}

struct Known {
    /// 查的時候的（修改時間, 大小）
    stamp: (u64, u64),
    generation: u32,
    at_ms: u64,
    badges: Badges,
}

/// 查過的標記，以完整路徑（小寫）為鍵。清單重新讀取或收到變更通知後，舊的照樣先畫（畫面不閃），
/// 同時在背景重查。
#[derive(Default)]
pub struct BadgeCache {
    map: HashMap<String, Known>,
    generation: u32,
}

impl BadgeCache {
    /// 目前知道的標記（沒查過是 `None`），以及要不要重查：沒查過、檔案改過，或清單重新讀取、收到通知過
    pub fn lookup(&self, id: &str, stamp: (u64, u64)) -> (Option<Badges>, bool) {
        match self.map.get(id) {
            Some(k) => (Some(k.badges), k.stamp != stamp || k.generation != self.generation),
            None => (None, true),
        }
    }

    /// 記下查到的結果；回傳畫面要不要重畫
    pub fn record(&mut self, id: String, stamp: (u64, u64), badges: Badges, now_ms: u64) -> bool {
        if self.map.len() >= MAX_BADGES && !self.map.contains_key(&id) {
            self.map.clear();
        }
        let old = self.map.insert(id, Known { stamp, generation: self.generation, at_ms: now_ms, badges });
        old.map_or(!badges.is_empty(), |k| k.badges != badges)
    }

    /// 這個檔案有變（Windows 的通知，加密軟體加解密後也會發）：下次畫到時重查。回傳是否記得它
    pub fn touch(&mut self, id: &str, now_ms: u64) -> bool {
        let generation = self.generation.wrapping_sub(1);
        match self.map.get_mut(id) {
            Some(k) if now_ms.saturating_sub(k.at_ms) >= SETTLE_MS => {
                k.generation = generation;
                true
            }
            _ => false,
        }
    }

    /// 清單重新讀取（換資料夾、F5、切換分頁）：畫到的都重查一次
    pub fn refresh_all(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}

/// 這種副檔名的圖示是不是每個檔案各自的
pub fn per_file(ext: &str) -> bool {
    PER_FILE.contains(&ext)
}

/// 捷徑類的副檔名（圖示要加捷徑箭頭）
pub fn is_shortcut(ext: &str) -> bool {
    SHORTCUTS.contains(&ext)
}

/// 這個項目要不要用它自己的圖示
pub fn wants(entry: &Entry) -> bool {
    !entry.is_dir && per_file(&entry.extension())
}

/// 快取的鍵：完整路徑（不分大小寫）加上修改時間與大小。不同的捷徑是不同的鍵；
/// 捷徑改過（換了圖示或目標）時修改時間不同，也會重新取。
pub fn key(entry: &Entry) -> String {
    format!("{}|{}|{}", entry.full_path().to_lowercase(), entry.modified, entry.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::sample;

    #[test]
    fn which_files_have_their_own_icon() {
        for ext in ["lnk", "url", "exe", "ico", "appref-ms"] {
            assert!(per_file(ext), "{ext}");
        }
        for ext in ["txt", "docx", "dll", "png", ""] {
            assert!(!per_file(ext), "{ext}");
        }
        assert!(wants(&sample("藍色星原：旅謠.lnk", false, 834, 1)));
        assert!(wants(&sample("Setup.EXE", false, 1, 1)));
        // 資料夾名稱剛好像捷徑也不算
        assert!(!wants(&sample("links.lnk", true, 0, 1)));
        assert!(is_shortcut("lnk") && is_shortcut("url"));
        assert!(!is_shortcut("exe") && !is_shortcut("ico"));
    }

    #[test]
    fn marks_are_remembered_until_the_file_or_listing_changes() {
        let lock = Badges { overlay: 3, encrypted: false };
        let mut c = BadgeCache::default();
        assert_eq!(c.lookup("c:\\a.docx", (1, 10)), (None, true));
        assert!(c.record("c:\\a.docx".into(), (1, 10), lock, 1000));
        assert_eq!(c.lookup("c:\\a.docx", (1, 10)), (Some(lock), false));
        // 改過（修改時間或大小不同）：舊的先畫著，同時重查
        assert_eq!(c.lookup("c:\\a.docx", (2, 10)), (Some(lock), true));
        assert_eq!(c.lookup("c:\\a.docx", (1, 11)), (Some(lock), true));
        // 重新讀取清單
        c.refresh_all();
        assert_eq!(c.lookup("c:\\a.docx", (1, 10)), (Some(lock), true));
        // 查到一樣的結果不用重畫；不一樣才要
        assert!(!c.record("c:\\a.docx".into(), (1, 10), lock, 2000));
        assert!(c.record("c:\\a.docx".into(), (1, 10), Badges::default(), 3000));
        // 沒有標記的新檔案不用重畫
        assert!(!c.record("c:\\b.txt".into(), (1, 1), Badges::default(), 3000));
    }

    #[test]
    fn change_notifications_recheck_one_file() {
        let efs = Badges { overlay: 0, encrypted: true };
        let mut c = BadgeCache::default();
        c.record("c:\\a.txt".into(), (1, 1), efs, 1000);
        c.record("c:\\b.txt".into(), (1, 1), efs, 1000);
        // 剛查完就來的通知不理（避免不停重查）
        assert!(!c.touch("c:\\a.txt", 1200));
        assert!(c.touch("c:\\a.txt", 1600));
        assert_eq!(c.lookup("c:\\a.txt", (1, 1)), (Some(efs), true));
        assert_eq!(c.lookup("c:\\b.txt", (1, 1)), (Some(efs), false));
        assert!(!c.touch("c:\\never.txt", 9999));
    }

    #[test]
    fn mark_cache_stays_bounded() {
        let mut c = BadgeCache::default();
        for i in 0..MAX_BADGES + 5 {
            c.record(format!("c:\\{i}"), (0, 0), Badges::default(), 0);
        }
        assert!(c.map.len() <= MAX_BADGES);
        assert!(Badges::default().is_empty() && !Badges { overlay: 1, encrypted: false }.is_empty());
    }

    #[test]
    fn each_shortcut_is_its_own_cache_entry() {
        let a = sample("藍色星原：旅謠.lnk", false, 834, 100);
        let b = sample("記事本.lnk", false, 834, 100);
        assert_ne!(key(&a), key(&b));
        // 同一個捷徑：路徑大小寫不同仍是同一個
        let a2 = sample("藍色星原：旅謠.LNK", false, 834, 100);
        assert_eq!(key(&a), key(&a2));
        // 改過（修改時間或大小不同）就重新取
        assert_ne!(key(&a), key(&sample("藍色星原：旅謠.lnk", false, 834, 101)));
        assert_ne!(key(&a), key(&sample("藍色星原：旅謠.lnk", false, 900, 100)));
        assert!(key(&a).starts_with("c:\\t\\藍色星原：旅謠.lnk|"));
    }
}
