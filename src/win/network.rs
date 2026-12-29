//! 「網路」頁：區域網路上的電腦和裝置，和檔案總管的「網路」是同一份清單（Windows 的「網路」殼層資料夾）。
//!
//! 電腦寫成它的網路路徑（`\\電腦名稱`）：點兩下列出它分享的資料夾（見 fs::list_shares），複製路徑、釘選、
//! 開新分頁都和一般網路路徑一樣。其他裝置（媒體裝置、路由器、印表機…）寫成「::network\名稱」，點兩下交給
//! Windows 開（和檔案總管相同）。列出過的項目記著 PIDL 和圖示：右鍵選單、拖放、開啟裝置不必再上網路查一次。
//!
//! 在背景執行緒列出（離線的電腦可能讓 Windows 等很久）。裝置是陸續找到的，頁面開著時隔一陣子重讀幾次
//! （見 app/network.rs）。

use super::device::{children, display_name, id_list_of, item_from_name, string, ComInit, SIGDN_DESKTOPABSOLUTEPARSING};
use super::fs::{ChildFolder, FolderListing, FsError, Listing};
use super::sys::*;
use feather_core::entry::Entry;
use feather_core::paths;
use feather_core::sorting;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// 「網路」
const NETWORK_FOLDER: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
/// System.Category：Windows 回報的裝置類別（「媒體裝置」「網路基礎結構」…，跟著 Windows 的顯示語言）
const PKEY_CATEGORY: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xD5CDD502_2E9C_101B_9397_08002B2CF9AE), pid: 2 };

/// 網路上一個項目另外需要的資料
#[derive(Clone, Debug)]
pub struct Info {
    /// 類型欄的文字
    pub kind: Arc<str>,
    /// 系統影像清單裡的圖示索引（取不到是 -1）
    pub icon: i32,
    /// 電腦（`\\名稱`，能列出分享的資料夾）還是其他裝置
    pub computer: bool,
    pidl: Arc<[u8]>,
}

/// 完整路徑（小寫鍵）→ 上一輪列出的項目
static ITEMS: Mutex<BTreeMap<String, Info>> = Mutex::new(BTreeMap::new());

/// 這個路徑在上一輪列出的清單裡
pub fn info(path: &str) -> Option<Info> {
    ITEMS.lock().ok()?.get(&paths::path_key(path)).cloned()
}

/// 「網路」清單上這一列的類型與圖示（其他清單上的項目是 None）
pub fn listed(e: &Entry) -> Option<Info> {
    paths::is_network_listing_dir(&e.dir).then(|| info(&e.full_path())).flatten()
}

/// 網路上項目的 PIDL（列出過的才有），呼叫端用 CoTaskMemFree 釋放
pub unsafe fn pidl(path: &str) -> Option<*mut c_void> {
    let item = info(path)?;
    let p = ILClone(item.pidl.as_ptr() as *const c_void);
    (!p.is_null()).then_some(p)
}

unsafe fn icon_index(pidl: &[u8]) -> i32 {
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let size = std::mem::size_of::<SHFILEINFOW>() as u32;
    // 用 PIDL 問：和檔案總管看到的同一個圖示，不必再連到那台裝置
    if SHGetFileInfoW(pidl.as_ptr() as *const u16, 0, &mut info, size, SHGFI_PIDL | SHGFI_SYSICONINDEX) == 0 {
        -1
    } else {
        info.iIcon
    }
}

/// 列舉「網路」資料夾；順便換掉記著的項目（離開網路的不留著）
fn enumerate(cancel: &AtomicBool) -> Result<Vec<Entry>, FsError> {
    let _com = ComInit::new();
    let server_dir: Arc<str> = Arc::from("\\\\");
    let device_dir: Arc<str> = Arc::from(paths::NETWORK_PAGE);
    let computer_kind: Arc<str> = Arc::from(tr!("電腦", "Computer", "コンピューター"));
    let mut out = Vec::new();
    let mut found = BTreeMap::new();
    unsafe {
        let Some(root) = item_from_name(NETWORK_FOLDER) else {
            return Err(FsError::msg(tr!("開不了 Windows 的「網路」。", "Windows' Network folder couldn't be opened.", "Windowsの「ネットワーク」フォルダーを開けませんでした。")));
        };
        for (name, item) in children(&root, false, Some(cancel))? {
            if cancel.load(Ordering::Relaxed) {
                return Err(FsError::Cancelled);
            }
            let parsing = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default();
            let Some(pidl) = id_list_of(&item) else { continue };
            // 電腦的解析名稱是 `\\名稱`：清單裡的名稱用它，完整路徑就是網路路徑
            let server = paths::unc_server(&parsing).map(str::to_string);
            let computer = server.is_some();
            let (name, dir, kind) = match server {
                Some(server) => (server, server_dir.clone(), computer_kind.clone()),
                None => {
                    let category = string(&item, &PKEY_CATEGORY).filter(|c| !c.trim().is_empty());
                    let kind: Arc<str> = Arc::from(category.as_deref().unwrap_or(tr!("裝置", "Device", "デバイス")));
                    (name, device_dir.clone(), kind)
                }
            };
            let entry = Entry { name, dir, is_dir: true, size: 0, modified: 0, created: 0, is_link: false, hidden: false, cloud: Default::default(), media: None, note: None, status: None };
            let icon = icon_index(&pidl);
            found.insert(paths::path_key(&entry.full_path()), Info { kind, icon, computer, pidl: pidl.into() });
            out.push(entry);
        }
    }
    if let Ok(mut items) = ITEMS.lock() {
        *items = found;
    }
    Ok(out)
}

/// 清單用（同 fs::read_dir）
pub fn list(sort_col: usize, desc: bool, folders_on_top: bool, cancel: &AtomicBool) -> Result<Listing, FsError> {
    let mut entries = enumerate(cancel)?;
    sorting::sort_entries(&mut entries, sort_col, desc, folders_on_top);
    Ok(Listing { entries, skipped: 0 })
}

/// 側欄「網路」展開時：找到的電腦
pub fn computers(cancel: &AtomicBool) -> Result<FolderListing, FsError> {
    let mut entries = enumerate(cancel)?;
    entries.retain(|e| info(&e.full_path()).is_some_and(|i| i.computer));
    sorting::sort_by_name(&mut entries, |e| &e.name);
    let folders = entries.into_iter().map(|e| ChildFolder { path: e.full_path(), name: e.name, is_link: false }).collect();
    Ok(FolderListing { folders, truncated: false })
}
