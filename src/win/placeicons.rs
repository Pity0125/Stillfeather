//! 「Windows 預設」圖示樣式（設定「主題與顏色 › 圖示樣式」）：側欄、收合的側欄、分頁與「本機」頁上的位置圖示
//! 改用 Windows 自己的圖示。預設的「簡約」樣式畫 Stillfeather 自己的圖形（見 `tree::Place::style`），不會用到這裡。
//!
//! 圖示從哪裡來：
//! - 本機、資源回收筒、使用者資料夾、最近使用：Windows 的虛擬資料夾（`::{…}`）。回收筒空的和有東西的圖示不同
//! - 桌面、文件…、OneDrive、固定磁碟、常用位置上的資料夾：問實際的路徑，自訂的資料夾圖示也看得到。
//!   只問本機固定磁碟上的：網路與卸除式裝置可能很慢，改用系統內建圖示或一般資料夾
//! - 其他資料夾：和清單一樣的一般資料夾圖示
//! - USB、網路磁碟、光碟機：系統內建圖示
//!
//! 開著「自訂圖示」時，換過圖片的種類先畫使用者的圖片（customicons.rs），沒換的才照上面的樣式。
//! 呼叫端用 [`look`] 決定某個位置要畫什麼，用 [`draw`] 畫。
//!
//! 取不到時 [`draw`] 回傳 false，呼叫端改畫簡約的圖示。圖示記在 UI 執行緒的快取裡，同一個來源和大小只取一次。

use super::app;
use super::customicons;
use super::icons;
use super::sys::*;
use super::tree::{self, Place};
use super::util::*;
use feather_core::paths::{self, DriveKind};
use std::cell::RefCell;
use std::collections::HashMap;

/// 本機、資源回收筒、使用者資料夾
const THIS_PC: &[&str] = &["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"];
const NETWORK: &[&str] = &["::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}"];
const RECYCLE_BIN: &[&str] = &["::{645FF040-5081-101B-9F08-00AA002F954E}"];
const USER_FILES: &[&str] = &["::{59031a47-3f72-44a7-89c5-5595fe6b30ee}"];
/// 「最近使用」：Windows 的「最近的位置」，沒有的話用最近項目資料夾
const RECENT: &[&str] = &["shell:::{22877a6d-37a1-461a-91b0-dbda5aaebc99}", "shell:Recent"];

/// 圖示的來源
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    /// 虛擬資料夾（前面的取不到才試後面的）
    Shell(&'static [&'static str]),
    /// 本機固定磁碟上的資料夾或磁碟
    Path(String),
    /// 和清單一樣的一般資料夾
    Folder,
    /// 系統內建圖示（SHSTOCKICONID）
    Stock(i32),
}

/// 某個位置要畫的圖示：先試使用者的圖片，再試 Windows 的
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    custom: Option<&'static str>,
    system: Option<Source>,
}

/// 照目前的設定，某個位置要畫什麼（參數同 [`source`]）。簡約樣式而且沒開自訂圖示時是 None
pub(super) fn look(place: Place, path: &str, pinned: bool) -> Option<Look> {
    let t = app::theme();
    if !t.custom_icons && !t.windows_icons {
        return None;
    }
    let custom = t.custom_icons.then(|| {
        // 釘選的磁碟根目錄、分頁開著磁碟根目錄：算磁碟
        kind(if place == Place::Folder && paths::is_drive_root(path) { tree::drive_place(path) } else { place })
    });
    Some(Look { custom, system: t.windows_icons.then(|| source(place, path, pinned)) })
}

/// 在 `area` 中央畫邊長 `px` 的圖示。沒有可以畫的回傳 false（呼叫端改畫簡約的）。
/// 簡約樣式時，自訂的圖片和旁邊的底色方塊一樣大（填滿 `area`），才不會小一圈
pub unsafe fn draw(hdc: HDC, area: &RECT, look: &Look, px: i32) -> bool {
    let own = if look.system.is_some() { px } else { px.max(area.width().min(area.height())) };
    look.custom.is_some_and(|kind| customicons::draw(hdc, area, kind, own)) || look.system.as_ref().is_some_and(|s| draw_system(hdc, area, s, px))
}

/// 只畫 Windows 的圖示，不管目前的設定（設定裡的樣本）
pub(super) unsafe fn draw_windows(hdc: HDC, area: &RECT, place: Place, path: &str, px: i32) -> bool {
    draw_system(hdc, area, &source(place, path, false), px)
}

/// 這種位置在自訂圖示裡的代號（feather_core::customicons::KINDS）
pub(super) fn kind(place: Place) -> &'static str {
    match place {
        Place::ThisPc => "this-pc",
        Place::Home => "home",
        Place::Desktop => "desktop",
        Place::Documents => "documents",
        Place::Downloads => "downloads",
        Place::Pictures => "pictures",
        Place::Music => "music",
        Place::Videos => "videos",
        Place::Cloud => "onedrive",
        Place::ICloud => "icloud",
        Place::Folder => "folder",
        Place::Recent => "recent",
        Place::Projects => "projects",
        Place::RecycleBin => "recycle-bin",
        Place::SystemDrive => "system-drive",
        Place::Drive => "drive",
        Place::Removable => "removable-drive",
        Place::NetworkDrive => "network-drive",
        Place::Disc => "disc",
        Place::Phone => "phone",
        Place::Network => "network",
        Place::Computer => "computer",
    }
}

/// 某種位置的系統圖示從哪裡來。`path` 是它指向的資料夾或磁碟（虛擬位置用不到）；
/// `pinned`：常用位置上的項目，一般資料夾也問實際的路徑
fn source(place: Place, path: &str, pinned: bool) -> Source {
    match place {
        Place::ThisPc => Source::Shell(THIS_PC),
        Place::RecycleBin => Source::Shell(RECYCLE_BIN),
        Place::Home => Source::Shell(USER_FILES),
        Place::Recent => Source::Shell(RECENT),
        // Windows 沒有對應的虛擬資料夾：取不到圖示就畫旗子
        Place::Projects => Source::Shell(&[]),
        Place::Removable => Source::Stock(SIID_DRIVEREMOVE),
        Place::NetworkDrive => Source::Stock(SIID_DRIVENET),
        Place::Disc => Source::Stock(SIID_DRIVECD),
        Place::Phone => Source::Stock(SIID_DEVICECELLPHONE),
        Place::Network => Source::Shell(NETWORK),
        Place::Computer => Source::Stock(SIID_DESKTOPPC),
        // 設定裡的樣本：沒有實際的磁碟
        Place::SystemDrive | Place::Drive if path.is_empty() => Source::Stock(SIID_DRIVEFIXED),
        Place::SystemDrive | Place::Drive => Source::Path(paths::drive_root(path).unwrap_or_else(|| path.to_string())),
        // 釘選的磁碟根目錄、分頁開著磁碟根目錄：用磁碟的圖示
        Place::Folder if paths::is_drive_root(path) => source(tree::drive_place(path), path, pinned),
        Place::Folder if !pinned => Source::Folder,
        Place::Desktop | Place::Documents | Place::Downloads | Place::Pictures | Place::Music | Place::Videos | Place::Cloud | Place::ICloud | Place::Folder => {
            if is_local(path) {
                Source::Path(path.to_string())
            } else {
                Source::Folder
            }
        }
    }
}

/// 本機固定磁碟上的路徑（問它的圖示不會因為網路或裝置而卡住）
fn is_local(path: &str) -> bool {
    !paths::is_unc(path) && paths::drive_root(path).is_some_and(|r| matches!(super::fs::drive_kind(&r), DriveKind::Fixed | DriveKind::RamDisk))
}

#[derive(Default)]
struct Cache {
    /// 來源 → 系統影像清單裡的索引（取不到是 None）
    index: HashMap<Source, Option<i32>>,
    /// （索引, 邊長）→ 圖示（做不出來是 0）
    icons: HashMap<(i32, i32), HICON>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// 在 `area` 中央畫邊長 `px` 的系統圖示。取不到時回傳 false
unsafe fn draw_system(hdc: HDC, area: &RECT, source: &Source, px: i32) -> bool {
    let Some(index) = index_of(source) else { return false };
    let icon = sized(index, px);
    if icon == 0 {
        return false;
    }
    let x = area.left + (area.width() - px) / 2;
    let y = area.top + (area.height() - px) / 2;
    DrawIconEx(hdc, x, y, icon, px, px, 0, 0, DI_NORMAL) != 0
}

/// 資源回收筒裡的東西可能變了：下次畫時重新問它的圖示
pub fn bin_changed() {
    CACHE.with(|c| c.borrow_mut().index.remove(&Source::Shell(RECYCLE_BIN)));
}

/// 快取只在查和記的時候借用：殼層呼叫期間畫面可能重新進入這裡
fn index_of(source: &Source) -> Option<i32> {
    if let Some(found) = CACHE.with(|c| c.borrow().index.get(source).copied()) {
        return found;
    }
    let found = unsafe { load_index(source) };
    CACHE.with(|c| c.borrow_mut().index.insert(source.clone(), found));
    found
}

fn sized(index: i32, px: i32) -> HICON {
    if let Some(icon) = CACHE.with(|c| c.borrow().icons.get(&(index, px)).copied()) {
        return icon;
    }
    let icon = unsafe { icons::sized_system_icon(index, px) };
    let kept = CACHE.with(|c| *c.borrow_mut().icons.entry((index, px)).or_insert(icon));
    if kept != icon && icon != 0 {
        unsafe {
            DestroyIcon(icon);
        }
    }
    kept
}

unsafe fn load_index(source: &Source) -> Option<i32> {
    match source {
        Source::Shell(names) => names.iter().find_map(|name| virtual_index(name)),
        Source::Path(path) => file_index(&wide(path), 0, 0).or_else(|| folder_index()),
        Source::Folder => folder_index(),
        Source::Stock(id) => {
            let mut info: SHSTOCKICONINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHSTOCKICONINFO>() as u32;
            (SHGetStockIconInfo(*id, SHGSI_SYSICONINDEX, &mut info) >= 0).then_some(info.iSysImageIndex)
        }
    }
}

unsafe fn folder_index() -> Option<i32> {
    file_index(&wide("folder"), FILE_ATTRIBUTE_DIRECTORY, SHGFI_USEFILEATTRIBUTES)
}

unsafe fn file_index(name: &[u16], attrs: u32, flags: u32) -> Option<i32> {
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let ok = SHGetFileInfoW(name.as_ptr(), attrs, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | flags);
    (ok != 0).then_some(info.iIcon)
}

/// 虛擬資料夾的圖示：先解析成 PIDL 再問
unsafe fn virtual_index(name: &str) -> Option<i32> {
    let w = wide(name);
    let mut pidl = std::ptr::null_mut();
    if SHParseDisplayName(w.as_ptr(), std::ptr::null_mut(), &mut pidl, 0, std::ptr::null_mut()) < 0 || pidl.is_null() {
        return None;
    }
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let ok = SHGetFileInfoW(pidl as *const u16, 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_PIDL | SHGFI_SYSICONINDEX);
    CoTaskMemFree(pidl);
    (ok != 0).then_some(info.iIcon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_its_own_picture() {
        assert_eq!(Place::ALL.map(kind), feather_core::customicons::KINDS);
    }
}
