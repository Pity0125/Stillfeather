//! 側欄的「資源回收筒」：讀各本機磁碟 `$Recycle.Bin` 裡目前使用者的 `$I` 紀錄，列出原本的名稱、位置與刪除時間。
//! 只讀取；還原、永久刪除與清空在 fileops。清單項目的「資料夾」欄放記號（見 feather_core::recyclebin）。

use super::fs;
use super::sys::*;
use feather_core::entry::Entry;
use feather_core::recyclebin::{self, BinItem};
use feather_core::{paths, undo};
use std::sync::atomic::{AtomicBool, Ordering};

// 只有這裡用到（放在 sys.rs 會和安裝程式自己宣告的同名函式衝突）
#[cfg_attr(windows, link(name = "kernel32", kind = "raw-dylib"))]
extern "system" {
    fn GetCurrentProcess() -> HANDLE;
    fn LocalFree(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

#[cfg_attr(windows, link(name = "advapi32", kind = "raw-dylib"))]
extern "system" {
    fn OpenProcessToken(process: HANDLE, access: u32, token: *mut HANDLE) -> BOOL;
    fn GetTokenInformation(token: HANDLE, class: u32, info: *mut std::ffi::c_void, len: u32, needed: *mut u32) -> BOOL;
    fn ConvertSidToStringSidW(sid: *mut std::ffi::c_void, out: *mut *mut u16) -> BOOL;
}

#[cfg_attr(windows, link(name = "shell32", kind = "raw-dylib"))]
extern "system" {
    fn SHQueryRecycleBinW(root: *const u16, info: *mut SHQUERYRBINFO) -> i32;
}

/// shellapi.h 的 SHQUERYRBINFO（64 位元的排法）
#[repr(C)]
#[allow(non_snake_case, clippy::upper_case_acronyms)]
struct SHQUERYRBINFO {
    cbSize: u32,
    i64Size: i64,
    i64NumItems: i64,
}

/// 最多列幾個（和搜尋結果一樣）
pub const MAX_ITEMS: usize = 50_000;

/// 資源回收筒（所有磁碟）裡有幾個項目；問不到時 None
pub fn count() -> Option<u64> {
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
    let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    (hr == 0).then(|| info.i64NumItems.max(0) as u64)
}

/// 目前使用者的 SID 字串（資源回收筒裡每個使用者各有一個以它命名的資料夾）
fn user_sid() -> Option<String> {
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        // TOKEN_USER：第一個欄位是 SID 指標，後面接著 SID 本身；用 u64 陣列保持對齊
        let mut buf = [0u64; 64];
        let mut len = 0;
        let ok = GetTokenInformation(token, TOKEN_USER_CLASS, buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let sid = *(buf.as_ptr().cast::<*mut std::ffi::c_void>());
        let mut text: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut text) == 0 || text.is_null() {
            return None;
        }
        let n = (0..256).take_while(|&i| *text.add(i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Some(out)
    }
}

/// 各本機磁碟（固定與卸除式）的 `$Recycle.Bin`：讀清單與自動更新的監看都用這幾個
pub fn roots() -> Vec<String> {
    fs::drives()
        .into_iter()
        .filter(|(_, kind)| matches!(*kind, DRIVE_FIXED | DRIVE_REMOVABLE))
        .map(|(root, _)| paths::join(&root, "$Recycle.Bin"))
        .filter(|bin| fs::is_dir(bin))
        .collect()
}

/// 讀資源回收筒。回傳清單項目（名稱是原本的名稱、時間是刪除時間）、每一項對應的紀錄，以及是否超過上限
pub fn list(cancel: &AtomicBool) -> (Vec<Entry>, Vec<BinItem>, bool) {
    let mut entries = Vec::new();
    let mut items = Vec::new();
    let sid = user_sid();
    for bin in roots() {
        let users: Vec<std::path::PathBuf> = match &sid {
            Some(sid) => vec![paths::join(&bin, sid).into()],
            None => std::fs::read_dir(&bin).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default(),
        };
        for user in users {
            let Ok(files) = std::fs::read_dir(&user) else { continue };
            for f in files.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    return (entries, items, false);
                }
                let info_name = f.file_name().to_string_lossy().into_owned();
                let Some(data_name) = undo::data_name_for(&info_name) else { continue };
                if f.metadata().is_ok_and(|m| m.len() > 65_536) {
                    continue;
                }
                let Some(info) = std::fs::read(f.path()).ok().and_then(|b| undo::parse_recycle_info(&b)) else { continue };
                let data = user.join(&data_name).to_string_lossy().into_owned();
                // 資料不在了（紀錄是清空到一半留下的）：不列出
                let Some(attrs) = fs::attributes(&data) else { continue };
                let (Some(folder), name) = (paths::parent(&info.original), paths::file_name(&info.original).to_string()) else { continue };
                if name.is_empty() {
                    continue;
                }
                if entries.len() >= MAX_ITEMS {
                    return (entries, items, true);
                }
                entries.push(Entry {
                    name,
                    dir: recyclebin::marked_dir(&folder, items.len()).into(),
                    is_dir: attrs & FILE_ATTRIBUTE_DIRECTORY != 0,
                    size: info.size,
                    modified: info.deleted,
                    created: 0,
                    is_link: false,
                    hidden: false,
                    cloud: Default::default(),
                    media: None,
                    note: None,
                    status: None,
                });
                items.push(BinItem { original: info.original, info: f.path().to_string_lossy().into_owned(), data });
            }
        }
    }
    (entries, items, false)
}
