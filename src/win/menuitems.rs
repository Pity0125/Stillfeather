//! 精簡右鍵選單設定裡要列出的「其他程式加的項目」：按右鍵時看到的記下來（`menu-items.json`，和設定檔放在一起），
//! 打開設定的「右鍵選單」時再用幾個範例檔案向各程式問一次，剛裝好的程式也列得出來。

use super::app;
use super::shellmenu;
use super::shellworker::{self, Request, Source};
use super::sys::*;
use feather_core::menufilter::{self, ShellItem};
use feather_core::paths;
use std::rc::Rc;

fn file_path() -> Result<String, String> {
    let settings = app::settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, menufilter::FILE_NAME))
}

/// 看過的其他程式項目
pub fn load() -> Vec<ShellItem> {
    let Ok(path) = file_path() else { return Vec::new() };
    if std::fs::metadata(&path).map_or(true, |m| m.len() > menufilter::MAX_FILE_BYTES) {
        return Vec::new();
    }
    std::fs::read_to_string(path).map_or_else(|_| Vec::new(), |t| menufilter::from_json(&t))
}

/// 記下這些項目（有新的才寫檔；寫不進去就算了，只是清單少幾項）
pub fn remember(items: Vec<ShellItem>) {
    if items.is_empty() {
        return;
    }
    let mut known = load();
    if menufilter::remember(&mut known, items) {
        if let Ok(path) = file_path() {
            let _ = app::write_atomic(&path, &menufilter::to_json(&known));
        }
    }
}

/// 名稱裡要換掉的檔名：選取的項目和它們所在的資料夾
pub fn names_of(source: &Source) -> Vec<String> {
    let mut names = Vec::new();
    match source {
        Source::Items(items) => {
            for p in items.iter().take(20) {
                names.push(paths::file_name(p).to_string());
            }
            if let Some(dir) = items.first().and_then(|p| paths::parent(p)) {
                names.push(paths::file_name(&dir).to_string());
            }
        }
        Source::Background(folder) => names.push(paths::file_name(folder).to_string()),
    }
    names
}

/// 向各程式問一輪：幾種常見的檔案、一個資料夾和資料夾空白處。在背景執行緒上做，這裡定時收結果
pub struct Scan {
    pending: Vec<(Rc<shellworker::Menu>, Vec<String>)>,
    /// 範例檔案放的地方（做完刪掉）
    dir: String,
    started: u64,
}

/// 最多等多久
const SCAN_LIMIT_MS: u64 = 15_000;

impl Scan {
    pub fn start(owner: HWND) -> Option<Scan> {
        let dir = paths::join(&std::env::temp_dir().to_string_lossy(), &format!("Stillfeather-menu-{}", std::process::id()));
        let folder = paths::join(&dir, "sf-folder");
        std::fs::create_dir_all(&folder).ok()?;
        // 空的壓縮檔（只有結尾紀錄），壓縮軟體才會給解壓縮的項目
        let empty_zip: [u8; 22] = [0x50, 0x4B, 5, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut sources = vec![Source::Background(folder.clone()), Source::Items(vec![folder])];
        for ext in ["txt", "jpg", "zip", "pdf", "mp4", "docx"] {
            let path = paths::join(&dir, &format!("sf-sample.{ext}"));
            let content: &[u8] = if ext == "zip" { &empty_zip } else { &[] };
            if std::fs::write(&path, content).is_ok() {
                sources.push(Source::Items(vec![path]));
            }
        }
        let pending = sources
            .into_iter()
            .filter_map(|source| {
                let names = names_of(&source);
                let item_menu = matches!(source, Source::Items(_));
                let hide = if item_menu { super::pane::ITEM_HIDDEN_VERBS } else { super::pane::BACKGROUND_HIDDEN_VERBS };
                let hide = hide.iter().map(|v| v.to_string()).collect();
                shellworker::Menu::request(Request { source, hide, item_menu, extended: false, px: 16, owner }).map(|m| (m, names))
            })
            .collect();
        Some(Scan { pending, dir, started: unsafe { GetTickCount64() } })
    }

    /// 收已經問到的。回傳（有沒有新的項目, 做完了沒）
    pub fn poll(&mut self) -> (bool, bool) {
        let mut found = Vec::new();
        self.pending.retain(|(menu, names)| match menu.items(0) {
            Some(items) => {
                found.extend(shellmenu::described(&items, names));
                false
            }
            None => true,
        });
        let added = !found.is_empty();
        remember(found);
        let done = self.pending.is_empty() || unsafe { GetTickCount64() } - self.started > SCAN_LIMIT_MS;
        (added, done)
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.pending.clear();
        // 只刪自己剛建的那幾個
        for ext in ["txt", "jpg", "zip", "pdf", "mp4", "docx"] {
            let _ = std::fs::remove_file(paths::join(&self.dir, &format!("sf-sample.{ext}")));
        }
        let _ = std::fs::remove_dir(paths::join(&self.dir, "sf-folder"));
        let _ = std::fs::remove_dir(&self.dir);
    }
}
