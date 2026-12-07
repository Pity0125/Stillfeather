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

/// IShellLinkW 用到的前幾格（GetPath 是第 4 格）
#[repr(C)]
struct ShellLinkVtbl {
    query_interface: QueryInterface,
    add_ref: usize,
    release: Release,
    get_path: unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> HRESULT,
}

/// IPersistFile 用到的前幾格（Load 是第 6 格）
#[repr(C)]
struct PersistFileVtbl {
    query_interface: QueryInterface,
    add_ref: usize,
    release: Release,
    get_class_id: usize,
    is_dirty: usize,
    load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT,
}

unsafe fn vtbl<T>(obj: *mut c_void) -> &'static T {
    &**(obj as *mut *const T)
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
