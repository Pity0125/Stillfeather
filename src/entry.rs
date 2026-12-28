//! 檔案清單的一列。

use crate::media::Media;
use crate::paths;
use crate::status::Mark;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// 所在資料夾；同一資料夾的項目共用同一份字串以節省記憶體。
    pub dir: Arc<str>,
    pub is_dir: bool,
    pub size: u64,
    /// FILETIME（100 奈秒，UTC，自 1601 年起）。
    pub modified: u64,
    /// 重新解析點（符號連結、junction、部分雲端位置）。
    pub is_link: bool,
    /// 隱藏的項目（清單上圖示和名稱淡一點，和檔案總管相同）
    pub hidden: bool,
    /// 圖片、影片與音樂的屬性（拍攝日期、尺寸、長度）：在背景讀到後才補上；讀過但沒有資料時各欄是 0（見 media.rs）
    pub media: Option<Arc<Media>>,
    /// 使用者寫的備註（見 notes.rs）；清單讀好後才掛上
    pub note: Option<Arc<str>>,
    /// 狀態和到期日（見 status.rs）；和備註一起掛上
    pub status: Option<Mark>,
}

impl Entry {
    pub fn full_path(&self) -> String {
        paths::join(&self.dir, &self.name)
    }

    pub fn size(&self) -> Option<u64> {
        if self.is_dir {
            None
        } else {
            Some(self.size)
        }
    }

    /// 小寫副檔名（不含句點）；資料夾為空字串。
    pub fn extension(&self) -> String {
        if self.is_dir {
            String::new()
        } else {
            paths::extension_lower(&self.name)
        }
    }

    /// 顯示名稱：關閉副檔名時去掉最後一段；像 ".gitignore" 這種只有副檔名的名稱維持原樣。
    pub fn display_name(&self, show_extensions: bool) -> &str {
        if self.is_dir || show_extensions {
            return &self.name;
        }
        match self.name.rfind('.') {
            Some(i) if i > 0 => &self.name[..i],
            _ => &self.name,
        }
    }

    /// 類型欄：「連結」、「資料夾」、「PNG 檔案」、「檔案」。
    pub fn type_label(&self) -> String {
        if self.is_link {
            tr!("連結", "Link", "リンク").to_string()
        } else if self.is_dir {
            tr!("資料夾", "Folder", "フォルダー").to_string()
        } else {
            let ext = self.extension();
            if ext.is_empty() {
                tr!("檔案", "File", "ファイル").to_string()
            } else {
                trf!("{} 檔案", "{} File", "{} ファイル", ext.to_uppercase())
            }
        }
    }
}

/// 清單、側欄和搜尋要不要列出這個項目（`attrs` 是 Win32 的 FILE_ATTRIBUTE_*），規則和檔案總管相同：
/// 隱藏的項目要開「顯示隱藏的項目」才列；同時是隱藏和系統的（受保護的作業系統檔案，例如
/// pagefile.sys、System Volume Information）還要在檔案總管的資料夾選項取消「隱藏保護的作業系統檔案」
/// （`show_protected`）。
pub fn is_listed(attrs: u32, show_hidden: bool, show_protected: bool) -> bool {
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    attrs & HIDDEN == 0 || (show_hidden && (attrs & SYSTEM == 0 || show_protected))
}

#[cfg(test)]
pub(crate) fn sample(name: &str, is_dir: bool, size: u64, modified: u64) -> Entry {
    Entry { name: name.into(), dir: Arc::from("C:\\t"), is_dir, size, modified, is_link: false, hidden: false, media: None, note: None, status: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_system_files_stay_hidden() {
        const NORMAL: u32 = 0x80;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        for show_hidden in [false, true] {
            for show_protected in [false, true] {
                // 一般的和只有系統屬性的項目一直都列
                assert!(is_listed(NORMAL, show_hidden, show_protected));
                assert!(is_listed(SYSTEM, show_hidden, show_protected));
                assert_eq!(is_listed(HIDDEN, show_hidden, show_protected), show_hidden);
                assert_eq!(is_listed(HIDDEN | SYSTEM, show_hidden, show_protected), show_hidden && show_protected);
            }
        }
    }

    #[test]
    fn labels() {
        let f = sample("README.md", false, 10, 0);
        assert_eq!(f.type_label(), "MD 檔案");
        assert_eq!(f.display_name(false), "README");
        assert_eq!(f.display_name(true), "README.md");
        assert_eq!(f.full_path(), "C:\\t\\README.md");
        let g = sample(".gitignore", false, 1, 0);
        assert_eq!(g.display_name(false), ".gitignore");
        assert_eq!(g.type_label(), "GITIGNORE 檔案");
        let d = sample("src", true, 0, 0);
        assert_eq!(d.type_label(), "資料夾");
        assert_eq!(d.size(), None);
        let n = sample("Makefile", false, 0, 0);
        assert_eq!(n.type_label(), "檔案");
    }
}
