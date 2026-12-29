//! 「最近使用的檔案」（側欄「常用位置」的第一項）：讀 Windows 自己的最近清單——使用者的「最近使用的項目」
//! 資料夾（FOLDERID_Recent，`%APPDATA%\Microsoft\Windows\Recent`）裡的捷徑。Windows 在任何程式開啟檔案時
//! 都會在這裡留下捷徑，所以列出的是整台電腦最近開過的檔案，不只是在 Stillfeather 裡開的。
//!
//! 依捷徑的修改時間（上次使用的時間）由新到舊，讀最新的 [`LINK_LIMIT`] 個捷徑，解析出目標（`IShellLinkW::GetPath`，
//! 不解析、不碰網路），留下還在的檔案，最多 [`MAX_FILES`] 個。資料夾、已經刪掉或搬走的檔案略過；網路上的檔案也略過
//! （離線時要等 SMB 逾時）。在背景執行緒讀，讀好後顯示成和搜尋結果一樣的清單（見 app/search.rs 的 `show_recent`）。

use super::fs;
use super::sys::*;
use super::util::*;
use feather_core::entry::Entry;
use feather_core::paths;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

/// 最多讀幾個最近的捷徑
const LINK_LIMIT: usize = 400;
/// 最多列出幾個檔案
pub const MAX_FILES: usize = 150;

const FOLDERID_RECENT: GUID = GUID::from_u128(0xAE50C081_EBD2_438A_8655_8A092E34987A);
const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_C000_000000000046);
const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214F9_0000_0000_C000_000000000046);
const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010B_0000_0000_C000_000000000046);

type QueryInterface = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

/// IShellLinkW 的函式表（GetPath 是第 4 格，SetWorkingDirectory 第 10、SetPath 第 21）
#[repr(C)]
struct ShellLinkVtbl {
    query_interface: QueryInterface,
    add_ref: usize,
    release: Release,
    get_path: unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> HRESULT,
    get_id_list_to_description: [usize; 4],
    get_working_directory: usize,
    set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT,
    get_arguments_to_resolve: [usize; 10],
    set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT,
}

/// IPersistFile 用到的前幾格（Load 是第 6 格、Save 第 7）
#[repr(C)]
struct PersistFileVtbl {
    query_interface: QueryInterface,
    add_ref: usize,
    release: Release,
    get_class_id: usize,
    is_dirty: usize,
    load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT,
    save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT,
}

unsafe fn vtbl<T>(obj: *mut c_void) -> &'static T {
    &**(obj as *mut *const T)
}

/// 捷徑（.lnk）指向資料夾時回傳那個資料夾：在原分頁打開它，不交給 Windows 另開視窗。
/// 指向檔案、「本機」之類沒有路徑的位置、或指向的資料夾不在時回傳 None（照一般捷徑開啟）
pub fn folder_target(lnk: &str) -> Option<String> {
    shortcut_target(lnk).filter(|(_, folder)| *folder).map(|(target, _)| target)
}

/// 捷徑（.lnk）指向的完整路徑，以及它是不是資料夾。不是捷徑、讀不到，或指向「本機」之類沒有路徑的
/// 位置時回傳 None
pub fn shortcut_target(lnk: &str) -> Option<(String, bool)> {
    if paths::extension_lower(paths::file_name(lnk)) != "lnk" {
        return None;
    }
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut link) < 0 || link.is_null() {
            return None;
        }
        let mut target = None;
        let mut file: *mut c_void = std::ptr::null_mut();
        if (vtbl::<ShellLinkVtbl>(link).query_interface)(link, &IID_IPERSIST_FILE, &mut file) >= 0 && !file.is_null() {
            let w = wide(&paths::to_long_path(lnk));
            let mut buf = vec![0u16; 1024];
            // 捷徑裡記的目標屬性（不用碰目標本身）
            let mut data: WIN32_FIND_DATAW = std::mem::zeroed();
            if (vtbl::<PersistFileVtbl>(file).load)(file, w.as_ptr(), 0 /* STGM_READ */) >= 0
                && (vtbl::<ShellLinkVtbl>(link).get_path)(link, buf.as_mut_ptr(), buf.len() as i32, &mut data as *mut WIN32_FIND_DATAW as *mut c_void, 0) == 0
            {
                target = Some((from_wide(&buf), data.dwFileAttributes));
            }
            (vtbl::<PersistFileVtbl>(file).release)(file);
        }
        (vtbl::<ShellLinkVtbl>(link).release)(link);
        let (target, attributes) = target.filter(|(t, _)| paths::is_fully_qualified(t))?;
        // 網路上的目標不在這裡檢查（離線時要等 SMB 逾時、視窗凍住）：照捷徑裡記的屬性，讀取交給背景
        let folder = if fs::on_local_drive(&target) { fs::is_dir(&target) } else { attributes & FILE_ATTRIBUTE_DIRECTORY != 0 };
        Some((target, folder))
    }
}

/// 建立指向 `target` 的捷徑，工作資料夾是它所在的資料夾；失敗時回傳 HRESULT。要在有初始化 COM 的執行緒上呼叫
pub fn create_shortcut(lnk: &str, target: &str) -> Result<(), u32> {
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut link);
        if hr < 0 || link.is_null() {
            return Err(hr as u32);
        }
        let v = vtbl::<ShellLinkVtbl>(link);
        let dir = paths::parent(target).unwrap_or_default();
        let mut hr = (v.set_path)(link, wide(target).as_ptr());
        if hr >= 0 {
            hr = (v.set_working_directory)(link, wide(&dir).as_ptr());
        }
        if hr >= 0 {
            let mut file: *mut c_void = std::ptr::null_mut();
            hr = (v.query_interface)(link, &IID_IPERSIST_FILE, &mut file);
            if hr >= 0 && !file.is_null() {
                let f = vtbl::<PersistFileVtbl>(file);
                hr = (f.save)(file, wide(lnk).as_ptr(), 1);
                (f.release)(file);
            }
        }
        (v.release)(link);
        if hr >= 0 {
            Ok(())
        } else {
            Err(hr as u32)
        }
    }
}

/// 讀最近使用的檔案，由新到舊。要在有初始化 COM 的執行緒上呼叫（見 `show_recent`）。
pub fn recent_files(cancel: &AtomicBool) -> Vec<Entry> {
    let Some(dir) = fs::known_folder(&FOLDERID_RECENT) else { return Vec::new() };
    let Ok(read) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut links: Vec<(std::time::SystemTime, std::path::PathBuf)> = read
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by_key(|l| std::cmp::Reverse(l.0));
    links.truncate(LINK_LIMIT);
    let mut out: Vec<Entry> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut link) < 0 || link.is_null() {
            return out;
        }
        let mut file: *mut c_void = std::ptr::null_mut();
        if (vtbl::<ShellLinkVtbl>(link).query_interface)(link, &IID_IPERSIST_FILE, &mut file) < 0 || file.is_null() {
            (vtbl::<ShellLinkVtbl>(link).release)(link);
            return out;
        }
        let mut buf = vec![0u16; 1024];
        for (_, path) in &links {
            if cancel.load(Ordering::Relaxed) || out.len() >= MAX_FILES {
                break;
            }
            let w = wide(&path.to_string_lossy());
            if (vtbl::<PersistFileVtbl>(file).load)(file, w.as_ptr(), 0 /* STGM_READ */) < 0 {
                continue;
            }
            buf[0] = 0;
            // 只取捷徑裡記的路徑，不解析（Resolve 會去找搬走的檔案，可能很慢）
            if (vtbl::<ShellLinkVtbl>(link).get_path)(link, buf.as_mut_ptr(), buf.len() as i32, std::ptr::null_mut(), 0) != 0 {
                continue;
            }
            let target = from_wide(&buf);
            if target.is_empty() || !paths::is_fully_qualified(&target) || !fs::on_local_drive(&target) {
                continue;
            }
            if !seen.insert(target.to_lowercase()) {
                continue;
            }
            if let Some(e) = fs::entry_of(&target).filter(|e| !e.is_dir) {
                out.push(e);
            }
        }
        (vtbl::<PersistFileVtbl>(file).release)(file);
        (vtbl::<ShellLinkVtbl>(link).release)(link);
    }
    out
}
