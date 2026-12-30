//! 檔案總管「新增網路位置」加的位置（沒有磁碟代號的網路資料夾），列在「本機」頁的「網路位置」那組。
//!
//! 每個位置是「Network Shortcuts」裡的一個資料夾，裡面的 `target.lnk` 指向真正的位置；舊的直接是一個 `.lnk`。
//! 只讀本機上的捷徑，不連線，所以 NAS 離線時照樣列得出來。FTP、網頁之類沒有路徑的開不了，不列。

use super::device::ComInit;
use super::{fs, recent};
use feather_core::{paths, sorting};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetPlace {
    /// 使用者取的名稱（資料夾或捷徑的名稱）
    pub name: String,
    /// `\\nas\share`
    pub path: String,
    /// 電腦上的捷徑（「Network Shortcuts」裡的資料夾或 `.lnk`）
    source: String,
}

impl NetPlace {
    /// 要移除時刪掉的東西。捷徑資料夾裡只會有檔案（`target.lnk`、`desktop.ini`）：有子資料夾就不是單純的捷徑，回傳 None
    pub fn removable(&self) -> Option<&str> {
        let dir = std::path::Path::new(&self.source);
        let plain = !dir.is_dir() || std::fs::read_dir(dir).ok()?.all(|e| e.is_ok_and(|e| e.file_type().is_ok_and(|t| t.is_file())));
        plain.then_some(self.source.as_str())
    }
}

/// 目前有的網路位置，照名稱排（在背景執行緒呼叫）
pub fn places() -> Vec<NetPlace> {
    fs::known_folder(&fs::FOLDERID_NETHOOD).map(|dir| read(&dir)).unwrap_or_default()
}

fn read(dir: &str) -> Vec<NetPlace> {
    let Ok(items) = std::fs::read_dir(dir) else { return Vec::new() };
    // 沒有加過的人（大多數）到這裡就結束，不初始化 COM
    let mut items = items.flatten().peekable();
    if items.peek().is_none() {
        return Vec::new();
    }
    let _com = ComInit::new();
    let mut out: Vec<NetPlace> = Vec::new();
    for item in items {
        let file = item.file_name().to_string_lossy().into_owned();
        let path = paths::join(dir, &file);
        let (name, lnk, source) = if item.file_type().is_ok_and(|t| t.is_dir()) {
            (file, paths::join(&path, "target.lnk"), path)
        } else if paths::extension_lower(&file) == "lnk" {
            (file[..file.len() - ".lnk".len()].to_string(), path.clone(), path)
        } else {
            continue;
        };
        let Some((target, _)) = recent::shortcut_target(&lnk).filter(|(t, _)| paths::is_unc(t)) else { continue };
        // 選取、開啟都認路徑：指到同一個地方的只列一個
        if !out.iter().any(|p| paths::same_path(&p.path, &target)) {
            out.push(NetPlace { name, path: target, source });
        }
    }
    sorting::sort_by_name(&mut out, |p| &p.name);
    out
}
