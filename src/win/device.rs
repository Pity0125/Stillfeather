//! 手機、相機等沒有磁碟代號的裝置（MTP／PTP，「本機」裡的虛擬資料夾）。它們不是檔案系統裡的路徑，Stillfeather 寫成
//! 「::this-pc\裝置\資料夾…」（見 feather_core::paths::DEVICE_PREFIX），在這裡換成殼層的物件：列出裝置和資料夾內容、
//! 給右鍵選單與拖放用的 PIDL，以及用 Windows 的 IFileOperation 複製、搬移、刪除、改名、新增資料夾（做法和檔案總管相同）。
//!
//! 讀資料夾和檔案作業在背景執行緒做（手機回應可能很慢）。走過的路徑記著對應的 PIDL，下次不必從頭一層層找；
//! 裝置插拔時清掉（[`forget`]）。

use super::app::{self, WorkerMsg};
use super::fileops::OpReport;
use super::shellmenu::IID_ICONTEXTMENU;
use super::fs::{ChildFolder, FolderListing, FsError, Listing, MenuFolders};
use super::shellmenu::{release, vtbl};
use super::sys::*;
use super::util::*;
use feather_core::entry::Entry;
use feather_core::paths;
use feather_core::plan::OpKind;
use feather_core::sorting;
use std::collections::{BTreeMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const IID_ISHELLITEM2: GUID = GUID::from_u128(0x7E9FB0D3_919F_4307_AB2E_9B1860310C93);
const IID_IENUMSHELLITEMS: GUID = GUID::from_u128(0x70629033_E363_4A28_A567_0DB78006E6D7);
const BHID_ENUMITEMS: GUID = GUID::from_u128(0x94F60519_2850_4924_AA5A_D15E84868039);
const BHID_SFUIOBJECT: GUID = GUID::from_u128(0x3981E225_F559_11D3_8E3A_00C04F6837D5);
const IID_ISHELLITEMARRAY: GUID = GUID::from_u128(0xB63EA76D_1F85_456F_A19C_48159EFA858B);
const CLSID_FILEOPERATION: GUID = GUID::from_u128(0x3AD05575_8857_4850_9277_11B85BDB8E09);
const IID_IFILEOPERATION: GUID = GUID::from_u128(0x947AAB5F_0A5C_4C13_B4D6_4BF7836FC9F8);

/// System.FileName、System.Size、System.DateModified
const PKEY_FILE_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x41CF5AE0_F75A_4806_BD87_59C7D9248EB9), pid: 100 };
const PKEY_SIZE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB725F130_47EF_101A_A5F1_02608C9EEBAC), pid: 12 };
const PKEY_DATE_MODIFIED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB725F130_47EF_101A_A5F1_02608C9EEBAC), pid: 14 };

/// 「本機」
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

const SFGAO_HIDDEN: u32 = 0x0008_0000;
const SFGAO_STREAM: u32 = 0x0040_0000;
const SFGAO_FOLDER: u32 = 0x2000_0000;
const SFGAO_FILESYSTEM: u32 = 0x4000_0000;
const SIGDN_NORMALDISPLAY: u32 = 0;
pub(super) const SIGDN_DESKTOPABSOLUTEPARSING: u32 = 0x8002_8000;

const FOF_SILENT: u32 = 0x0004;
const FOF_NOERRORUI: u32 = 0x0400;

#[repr(C)]
struct ItemVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: usize,
    release: usize,
    bind_to_handler: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *const GUID, *mut *mut c_void) -> HRESULT,
    get_parent: usize,
    get_display_name: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> HRESULT,
    get_attributes: unsafe extern "system" fn(*mut c_void, u32, *mut u32) -> HRESULT,
    compare: usize,
    // IShellItem2
    get_property_store: usize,
    get_property_store_with_create_object: usize,
    get_property_store_for_keys: usize,
    get_property_description_list: usize,
    update: usize,
    get_property: usize,
    get_clsid: usize,
    get_file_time: unsafe extern "system" fn(*mut c_void, *const PROPERTYKEY, *mut FILETIME) -> HRESULT,
    get_int32: usize,
    get_string: unsafe extern "system" fn(*mut c_void, *const PROPERTYKEY, *mut *mut u16) -> HRESULT,
    get_uint32: usize,
    get_uint64: unsafe extern "system" fn(*mut c_void, *const PROPERTYKEY, *mut u64) -> HRESULT,
    get_bool: unsafe extern "system" fn(*mut c_void, *const PROPERTYKEY, *mut BOOL) -> HRESULT,
}

#[repr(C)]
struct EnumVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    next: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, *mut u32) -> HRESULT,
}

#[repr(C)]
struct ArrayVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    bind_to_handler: usize,
    get_property_store: usize,
    get_property_description_list: usize,
    get_attributes: usize,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_item_at: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

/// IFileOperation
#[repr(C)]
struct OpVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    advise: usize,
    unadvise: usize,
    set_operation_flags: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    set_progress_message: usize,
    set_progress_dialog: usize,
    set_properties: usize,
    set_owner_window: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    apply_properties_to_item: usize,
    apply_properties_to_items: usize,
    rename_item: unsafe extern "system" fn(*mut c_void, *mut c_void, *const u16, *mut c_void) -> HRESULT,
    rename_items: usize,
    move_item: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const u16, *mut c_void) -> HRESULT,
    move_items: usize,
    copy_item: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const u16, *mut c_void) -> HRESULT,
    copy_items: usize,
    delete_item: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
    delete_items: usize,
    new_item: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *const u16, *const u16, *mut c_void) -> HRESULT,
    perform_operations: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    get_any_operations_aborted: unsafe extern "system" fn(*mut c_void, *mut BOOL) -> HRESULT,
}

/// 一個 COM 物件（離開範圍時釋放）
pub(super) struct Com(*mut c_void);

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { release(self.0) }
    }
}

/// 背景執行緒用殼層物件前要初始化 COM（已經初始化成別種模式時照用，不解除）
pub(super) struct ComInit(bool);

impl ComInit {
    pub(super) fn new() -> ComInit {
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        ComInit(hr >= 0)
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// 「本機」裡的一個裝置
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// 「::this-pc\名稱」
    pub path: String,
}

/// 走過的裝置路徑 → PIDL 位元組
static PIDLS: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());

/// 裝置插拔：忘掉記著的 PIDL
pub fn forget() {
    if let Ok(mut c) = PIDLS.lock() {
        c.clear();
    }
}

fn forget_under(path: &str) {
    if let Ok(mut c) = PIDLS.lock() {
        c.retain(|p, _| !paths::is_same_or_descendant(path, p));
    }
}

fn cached(path: &str) -> Option<Vec<u8>> {
    PIDLS.lock().ok()?.get(path).cloned()
}

unsafe fn pidl_bytes(pidl: *const c_void) -> Vec<u8> {
    let p = pidl as *const u8;
    let mut len = 0usize;
    loop {
        let cb = u16::from_le_bytes([*p.add(len), *p.add(len + 1)]) as usize;
        if cb == 0 {
            break;
        }
        len += cb;
    }
    std::slice::from_raw_parts(p, len + 2).to_vec()
}

pub(super) unsafe fn id_list_of(item: &Com) -> Option<Vec<u8>> {
    let mut pidl: *mut c_void = std::ptr::null_mut();
    if SHGetIDListFromObject(item.0, &mut pidl) < 0 || pidl.is_null() {
        return None;
    }
    let bytes = pidl_bytes(pidl);
    CoTaskMemFree(pidl);
    Some(bytes)
}

unsafe fn remember(path: &str, item: &Com) {
    if let Some(bytes) = id_list_of(item) {
        if let Ok(mut c) = PIDLS.lock() {
            c.insert(path.to_string(), bytes);
        }
    }
}

unsafe fn item_from_bytes(bytes: &[u8]) -> Option<Com> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    (SHCreateItemFromIDList(bytes.as_ptr() as *const c_void, &IID_ISHELLITEM2, &mut obj) >= 0 && !obj.is_null()).then(|| Com(obj))
}

pub(super) unsafe fn item_from_name(name: &str) -> Option<Com> {
    let w = wide(name);
    let mut obj: *mut c_void = std::ptr::null_mut();
    (SHCreateItemFromParsingName(w.as_ptr(), std::ptr::null_mut(), &IID_ISHELLITEM2, &mut obj) >= 0 && !obj.is_null()).then(|| Com(obj))
}

unsafe fn take_string(p: *mut u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let s = from_wide_ptr(p);
    CoTaskMemFree(p as *mut c_void);
    Some(s)
}

pub(super) unsafe fn display_name(item: &Com, kind: u32) -> Option<String> {
    let mut p: *mut u16 = std::ptr::null_mut();
    if (vtbl::<ItemVtbl>(item.0).get_display_name)(item.0, kind, &mut p) < 0 {
        return None;
    }
    take_string(p)
}

unsafe fn attributes(item: &Com, mask: u32) -> u32 {
    let mut out = 0u32;
    // 回傳 S_FALSE 表示只有部分屬性
    if (vtbl::<ItemVtbl>(item.0).get_attributes)(item.0, mask, &mut out) < 0 {
        return 0;
    }
    out & mask
}

/// 資料夾（壓縮檔雖然也能打開，但有 SFGAO_STREAM，算檔案）
pub(super) unsafe fn is_folder(item: &Com) -> bool {
    let a = attributes(item, SFGAO_FOLDER | SFGAO_STREAM);
    a & SFGAO_FOLDER != 0 && a & SFGAO_STREAM == 0
}

pub(super) unsafe fn string(item: &Com, key: &PROPERTYKEY) -> Option<String> {
    let mut p: *mut u16 = std::ptr::null_mut();
    if (vtbl::<ItemVtbl>(item.0).get_string)(item.0, key, &mut p) < 0 {
        return None;
    }
    take_string(p)
}

/// 是或否的屬性；沒有這個屬性時 None
pub(super) unsafe fn boolean(item: &Com, key: &PROPERTYKEY) -> Option<bool> {
    let mut v: BOOL = 0;
    ((vtbl::<ItemVtbl>(item.0).get_bool)(item.0, key, &mut v) >= 0).then_some(v != 0)
}

/// 殼層項目自己的右鍵選單（IContextMenu）；呼叫端負責釋放
pub(super) unsafe fn context_menu(item: &Com) -> Option<*mut c_void> {
    let mut cm: *mut c_void = std::ptr::null_mut();
    let hr = (vtbl::<ItemVtbl>(item.0).bind_to_handler)(item.0, std::ptr::null_mut(), &BHID_SFUIOBJECT, &IID_ICONTEXTMENU, &mut cm);
    (hr >= 0 && !cm.is_null()).then_some(cm)
}

unsafe fn size_of_item(item: &Com) -> u64 {
    let mut v = 0u64;
    if (vtbl::<ItemVtbl>(item.0).get_uint64)(item.0, &PKEY_SIZE, &mut v) < 0 {
        return 0;
    }
    v
}

unsafe fn modified(item: &Com) -> u64 {
    let mut t = FILETIME::default();
    if (vtbl::<ItemVtbl>(item.0).get_file_time)(item.0, &PKEY_DATE_MODIFIED, &mut t) < 0 {
        return 0;
    }
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

fn hresult_error(hr: HRESULT) -> FsError {
    let code = hr as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        FsError::win32(code & 0xFFFF)
    } else {
        FsError::msg(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windowsがエラー0x{:08X} を報告しました。", code))
    }
}

/// `folder` 底下的項目和它們的名稱。`file_names`：用檔案名稱（含副檔名，不受「隱藏副檔名」影響）；
/// 裝置本身用顯示的名稱。同名的第二個起加上「 (2)」，路徑才分得出來。
pub(super) unsafe fn children(folder: &Com, file_names: bool, cancel: Option<&AtomicBool>) -> Result<Vec<(String, Com)>, FsError> {
    let mut en: *mut c_void = std::ptr::null_mut();
    let hr = (vtbl::<ItemVtbl>(folder.0).bind_to_handler)(folder.0, std::ptr::null_mut(), &BHID_ENUMITEMS, &IID_IENUMSHELLITEMS, &mut en);
    if hr < 0 || en.is_null() {
        return Err(hresult_error(hr));
    }
    let en = Com(en);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    loop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(FsError::Cancelled);
        }
        let mut batch = [std::ptr::null_mut::<c_void>(); 32];
        let mut got = 0u32;
        let hr = (vtbl::<EnumVtbl>(en.0).next)(en.0, batch.len() as u32, batch.as_mut_ptr(), &mut got);
        if hr < 0 {
            return Err(hresult_error(hr));
        }
        for &raw in batch.iter().take(got as usize) {
            let raw = Com(raw);
            let mut item: *mut c_void = std::ptr::null_mut();
            if (vtbl::<ItemVtbl>(raw.0).query_interface)(raw.0, &IID_ISHELLITEM2, &mut item) < 0 || item.is_null() {
                continue;
            }
            let item = Com(item);
            let name = file_names.then(|| string(&item, &PKEY_FILE_NAME)).flatten().filter(|n| !n.is_empty()).or_else(|| display_name(&item, SIGDN_NORMALDISPLAY));
            let Some(name) = name.filter(|n| !n.is_empty()) else { continue };
            out.push((paths::unique_name(&name, &mut seen), item));
        }
        if hr != 0 || got == 0 {
            break;
        }
    }
    Ok(out)
}

/// 裝置路徑對應的殼層項目
unsafe fn locate(path: &str) -> Option<Com> {
    let path = paths::trim_end_sep(path);
    if let Some(item) = cached(path).and_then(|b| item_from_bytes(&b)) {
        return Some(item);
    }
    let (folder, parent, name) = if paths::is_device_root(path) {
        (item_from_name(THIS_PC)?, paths::DRIVES_PAGE.to_string(), path[paths::DEVICE_PREFIX.len()..].to_string())
    } else {
        let parent = paths::parent(path)?;
        (locate(&parent)?, parent, paths::file_name(path).to_string())
    };
    let kids = children(&folder, !paths::is_device_root(path), None).ok()?;
    let found = kids.iter().position(|(n, _)| *n == name).or_else(|| kids.iter().position(|(n, _)| paths::eq_ignore_case(n, &name)))?;
    // 同一層的一起記下，找兄弟時不必再列舉
    for (n, item) in &kids {
        remember(&paths::join(&parent, n), item);
    }
    kids.into_iter().nth(found).map(|(_, item)| item)
}

/// 裝置路徑的 PIDL，呼叫端用 CoTaskMemFree 釋放（右鍵選單、拖放用；呼叫端已經初始化 COM）
pub unsafe fn pidl(path: &str) -> Option<*mut c_void> {
    let item = locate(path)?;
    let mut p: *mut c_void = std::ptr::null_mut();
    (SHGetIDListFromObject(item.0, &mut p) >= 0 && !p.is_null()).then_some(p)
}

/// 手機、相機等（沒有檔案系統路徑、解析名稱是裝置介面的虛擬資料夾）
unsafe fn is_portable(item: &Com) -> bool {
    let a = attributes(item, SFGAO_FOLDER | SFGAO_FILESYSTEM);
    a & SFGAO_FOLDER != 0 && a & SFGAO_FILESYSTEM == 0 && display_name(item, SIGDN_DESKTOPABSOLUTEPARSING).is_some_and(|p| p.contains(r"\\?\"))
}

/// 可攜裝置（手機、相機、播放器）在裝置管理員裡的介面類別
const GUID_DEVINTERFACE_WPD: GUID = GUID::from_u128(0x6AC27878_A6FA_4155_BA85_F98F491D4F33);

#[cfg_attr(windows, link(name = "cfgmgr32", kind = "raw-dylib"))]
extern "system" {
    fn CM_Get_Device_Interface_List_SizeW(len: *mut u32, class: *const GUID, device_id: *const u16, flags: u32) -> u32;
    fn CM_Get_Device_Interface_ListW(class: *const GUID, device_id: *const u16, buf: *mut u16, len: u32, flags: u32) -> u32;
}

/// 有沒有接著手機、相機這類裝置。只問裝置管理員，不經過殼層、不載入任何元件；問不到時當作有。
fn phone_connected() -> bool {
    // flags 0：只算目前接著的。清單是一串以 0 結尾的字串，空的時候長度是 1
    let mut len = 0;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVINTERFACE_WPD, std::ptr::null(), 0) } != 0 {
        return true;
    }
    if len <= 1 {
        return false;
    }
    let mut list = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_WPD, std::ptr::null(), list.as_mut_ptr(), len, 0) } != 0 {
        return true;
    }
    list.split(|&c| c == 0).any(|s| !s.is_empty() && paths::may_be_phone_interface(&String::from_utf16_lossy(s)))
}

/// 目前接著的裝置（在背景執行緒呼叫）
pub fn devices() -> Vec<Device> {
    // 大部分時候沒有接手機：列舉「本機」會讓殼層載入一堆元件（記憶體、代號、CPU），
    // 啟動和每次切回視窗都會做，所以先確定有裝置才做
    if !phone_connected() {
        return Vec::new();
    }
    let _com = ComInit::new();
    unsafe {
        let Some(this_pc) = item_from_name(THIS_PC) else { return Vec::new() };
        let Ok(kids) = children(&this_pc, false, None) else { return Vec::new() };
        kids.into_iter()
            .filter(|(_, item)| is_portable(item))
            .map(|(name, item)| {
                let path = paths::join(paths::DRIVES_PAGE, &name);
                remember(&path, &item);
                Device { name, path }
            })
            .collect()
    }
}

unsafe fn read_once(path: &str, cancel: &AtomicBool) -> Result<Vec<Entry>, FsError> {
    let folder = locate(path).ok_or_else(|| missing(path))?;
    let dir: Arc<str> = Arc::from(paths::trim_end_sep(path));
    let kids = children(&folder, true, Some(cancel))?;
    let mut out = Vec::with_capacity(kids.len());
    for (name, item) in kids {
        if cancel.load(Ordering::Relaxed) {
            return Err(FsError::Cancelled);
        }
        remember(&paths::join(&dir, &name), &item);
        let a = attributes(&item, SFGAO_FOLDER | SFGAO_STREAM | SFGAO_HIDDEN);
        let is_dir = a & SFGAO_FOLDER != 0 && a & SFGAO_STREAM == 0;
        let size = if is_dir { 0 } else { size_of_item(&item) };
        out.push(Entry { name, dir: dir.clone(), is_dir, size, modified: modified(&item), created: 0, is_link: false, hidden: a & SFGAO_HIDDEN != 0, cloud: Default::default(), media: None, note: None, status: None });
    }
    Ok(out)
}

fn missing(path: &str) -> FsError {
    FsError::msg(trf!(
        "找不到「{}」。手機拔掉了嗎？解鎖手機、USB 用途選「傳輸檔案」後再試一次。",
        "Couldn't find “{}”. Was the phone unplugged? Unlock it, choose “File transfer” for USB and try again.",
        "「{}」が見つかりませんでした。スマートフォンが取り外された可能性があります。ロックを解除し、USBで「ファイル転送」を選択して、もう一度お試しください。",
        paths::friendly(path)
    ))
}

/// 讀一個裝置資料夾；讀不到時忘掉記著的 PIDL 再找一次（裝置重新插上後舊的會失效）
fn read(path: &str, show_hidden: bool, cancel: &AtomicBool) -> Result<Vec<Entry>, FsError> {
    let _com = ComInit::new();
    let mut entries = match unsafe { read_once(path, cancel) } {
        Err(FsError::Message(_)) => {
            forget();
            unsafe { read_once(path, cancel) }?
        }
        r => r?,
    };
    if !show_hidden {
        entries.retain(|e| !e.hidden);
    }
    Ok(entries)
}

/// 清單用（同 fs::read_dir）
pub fn list(path: &str, show_hidden: bool, sort_col: usize, desc: bool, folders_on_top: bool, cancel: &AtomicBool) -> Result<Listing, FsError> {
    let mut entries = read(path, show_hidden, cancel)?;
    sorting::sort_entries(&mut entries, sort_col, desc, folders_on_top);
    Ok(Listing { entries, skipped: 0 })
}

/// 側欄展開用（同 fs::child_folders）
pub fn child_folders(path: &str, show_hidden: bool, cancel: &AtomicBool) -> Result<FolderListing, FsError> {
    let mut entries = read(path, show_hidden, cancel)?;
    entries.retain(|e| e.is_dir);
    sorting::sort_by_name(&mut entries, |e| &e.name);
    let truncated = entries.len() > super::fs::TREE_MAX_CHILDREN;
    let folders = entries.into_iter().take(super::fs::TREE_MAX_CHILDREN).map(|e| ChildFolder { path: e.full_path(), name: e.name, is_link: false }).collect();
    Ok(FolderListing { folders, truncated })
}

/// 麵包屑的子資料夾選單用（同 fs::menu_folders）
pub fn menu_folders(path: &str, show_hidden: bool, sort_col: usize, desc: bool, cancel: &AtomicBool) -> Result<MenuFolders, FsError> {
    let mut folders = read(path, show_hidden, cancel)?;
    folders.retain(|e| e.is_dir);
    sorting::sort_entries(&mut folders, sort_col, desc, true);
    let truncated = folders.len() > super::fs::MENU_MAX_FOLDERS;
    folders.truncate(super::fs::MENU_MAX_FOLDERS);
    Ok(MenuFolders { folders, truncated })
}

/// 這些路徑現在是資料夾（`Some(true)`）、檔案（`Some(false)`）還是不在（`None`）。
/// 裝置的重新讀上一層，不看記著的 PIDL；其他路徑照檔案系統
pub fn kinds(items: &[String]) -> Vec<Option<bool>> {
    let _com = ComInit::new();
    let mut folders: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    items
        .iter()
        .map(|p| {
            if !paths::is_device_path(p) {
                return super::fs::attributes(p).map(|a| a & FILE_ATTRIBUTE_DIRECTORY != 0);
            }
            let Some(parent) = paths::parent(p) else {
                return devices().iter().any(|d| paths::same_path(&d.path, p)).then_some(true);
            };
            let names = folders.entry(parent.clone()).or_insert_with(|| {
                forget_under(&parent);
                unsafe { locate(&parent).and_then(|f| children(&f, true, None).ok()) }
                    .map(|k| k.into_iter().map(|(n, item)| (n.to_lowercase(), unsafe { is_folder(&item) })).collect())
                    .unwrap_or_default()
            });
            names.get(&paths::file_name(p).to_lowercase()).copied()
        })
        .collect()
}

fn kind(path: &str) -> Option<bool> {
    kinds(std::slice::from_ref(&path.to_string())).first().copied().flatten()
}

/// 資料夾在不在（分頁顯示的資料夾被刪掉、搬走之後用）
pub fn is_dir(path: &str) -> bool {
    kind(path) == Some(true)
}

pub fn is_file(path: &str) -> bool {
    kind(path) == Some(false)
}

// ---------------------------------------------------------------- 檔案作業

/// 要處理的項目：路徑，或剪貼簿裡拿到的 PIDL
pub enum Source {
    Path(String),
    Pidl(Vec<u8>),
}

/// 任何路徑（檔案系統或裝置）的殼層項目
unsafe fn shell_item(source: &Source) -> Option<Com> {
    match source {
        Source::Path(p) if paths::is_device_path(p) => locate(p),
        Source::Path(p) => item_from_name(p),
        Source::Pidl(b) => item_from_bytes(b),
    }
}

/// 項目的名稱（貼上後選取、錯誤訊息用）
unsafe fn source_name(source: &Source) -> String {
    match source {
        Source::Path(p) if paths::is_device_root(p) => p[paths::DEVICE_PREFIX.len()..].to_string(),
        Source::Path(p) => paths::file_name(p).to_string(),
        Source::Pidl(b) => item_from_bytes(b)
            .and_then(|i| string(&i, &PKEY_FILE_NAME).filter(|n| !n.is_empty()).or_else(|| display_name(&i, SIGDN_NORMALDISPLAY)))
            .unwrap_or_default(),
    }
}

struct Operation(Com);

impl Operation {
    unsafe fn new(owner: HWND, flags: u32) -> Result<Operation, String> {
        let mut obj: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(&CLSID_FILEOPERATION, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IFILEOPERATION, &mut obj);
        if hr < 0 || obj.is_null() {
            return Err(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windows がエラー 0x{:08X} を報告しました。", hr as u32));
        }
        let op = Operation(Com(obj));
        (op.vt().set_operation_flags)(obj, flags);
        if owner != 0 {
            (op.vt().set_owner_window)(obj, owner);
        }
        Ok(op)
    }

    unsafe fn vt(&self) -> &'static OpVtbl {
        vtbl::<OpVtbl>(self.0 .0)
    }

    fn ptr(&self) -> *mut c_void {
        self.0 .0
    }

    /// 執行排進去的項目。回傳 `Ok(true)`：使用者取消了（部分可能已經做完）
    unsafe fn run(&self) -> Result<bool, String> {
        let hr = (self.vt().perform_operations)(self.ptr());
        let mut aborted: BOOL = 0;
        (self.vt().get_any_operations_aborted)(self.ptr(), &mut aborted);
        // ERROR_CANCELLED、COPYENGINE_E_USER_CANCELLED
        if aborted != 0 || matches!(hr as u32, 0x8007_04C7 | 0x8027_0000) {
            return Ok(true);
        }
        if hr < 0 {
            return Err(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windows がエラー 0x{:08X} を報告しました。", hr as u32));
        }
        Ok(false)
    }
}

/// 在背景複製、搬移或刪除，做完送 WorkerMsg::FileOp（和磁碟上的檔案作業一樣回報）
pub fn start(kind: OpKind, sources: Vec<Source>, dest: Option<String>, owner: HWND) {
    std::thread::spawn(move || {
        let report = perform(kind, &sources, dest.as_deref(), owner);
        app::post(WorkerMsg::FileOp(report));
    });
}

fn perform(kind: OpKind, sources: &[Source], dest: Option<&str>, owner: HWND) -> OpReport {
    let _com = ComInit::new();
    let total = sources.len();
    let mut errors = Vec::new();
    let mut names = Vec::new();
    let mut queued: Vec<&Source> = Vec::new();
    let outcome = unsafe {
        (|| -> Result<bool, String> {
            // 刪除已經在 Stillfeather 的對話方塊確認過；複製和移動保留 Windows 的覆蓋、合併提示
            let flags = if kind.is_delete() { FOF_NOCONFIRMATION as u32 } else { FOF_NOCONFIRMMKDIR as u32 };
            let op = Operation::new(owner, flags)?;
            let target = match dest {
                Some(d) => Some(shell_item(&Source::Path(d.to_string())).ok_or_else(|| missing_text(d))?),
                None => None,
            };
            for source in sources {
                let name = source_name(source);
                let Some(item) = shell_item(source) else {
                    errors.push(trf!("找不到「{name}」。", "Couldn't find “{name}”.", "「{name}」が見つかりませんでした。"));
                    continue;
                };
                let hr = match (&target, kind) {
                    (Some(t), OpKind::Copy) => (op.vt().copy_item)(op.ptr(), item.0, t.0, std::ptr::null(), std::ptr::null_mut()),
                    (Some(t), OpKind::Move) => (op.vt().move_item)(op.ptr(), item.0, t.0, std::ptr::null(), std::ptr::null_mut()),
                    _ => (op.vt().delete_item)(op.ptr(), item.0, std::ptr::null_mut()),
                };
                if hr < 0 {
                    errors.push(trf!("{name}：Windows 回報錯誤 0x{:08X}。", "{name}: Windows reported error 0x{:08X}.", "{name}：Windows がエラー 0x{:08X} を報告しました。", hr as u32));
                    continue;
                }
                names.push(name);
                queued.push(source);
            }
            if queued.is_empty() {
                return Ok(false);
            }
            op.run()
        })()
    };
    let cancelled = matches!(outcome, Ok(true));
    let failed = outcome.is_err();
    if let Err(e) = outcome {
        errors.push(e);
    }
    let created: Vec<String> = dest.filter(|_| !kind.is_delete()).map(|d| names.iter().map(|n| paths::join(d, n)).collect()).unwrap_or_default();
    // 取消或出錯時看實際做完幾個
    let completed = if !cancelled && !failed {
        queued.len()
    } else if kind.is_delete() {
        let gone: Vec<String> = queued.iter().filter_map(|s| if let Source::Path(p) = s { Some(p.clone()) } else { None }).collect();
        kinds(&gone).iter().filter(|k| k.is_none()).count()
    } else {
        kinds(&created).iter().filter(|k| k.is_some()).count()
    };
    OpReport { kind, completed, skipped: total - completed.min(total), errors, cancelled, undo: false, created }
}

fn missing_text(path: &str) -> String {
    match missing(path) {
        FsError::Message(m) => m.text,
        FsError::Cancelled => String::new(),
    }
}

/// 在另一個執行緒做一件很快的殼層作業並等它做完（不在介面執行緒上跑訊息迴圈）
fn quickly(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    std::thread::spawn(move || {
        let _com = ComInit::new();
        f()
    })
    .join()
    .unwrap_or_else(|_| Err(tr!("作業失敗。", "The operation failed.", "操作に失敗しました。").into()))
}

/// 改名（不顯示 Windows 的對話方塊，錯誤回傳給呼叫端）
pub fn rename(path: &str, new_name: &str) -> Result<(), String> {
    let (path, new_name) = (path.to_string(), new_name.to_string());
    quickly(move || unsafe {
        let item = locate(&path).ok_or_else(|| missing_text(&path))?;
        let op = Operation::new(0, FOF_SILENT | FOF_NOERRORUI | FOF_NOCONFIRMATION as u32)?;
        let w = wide(&new_name);
        let hr = (op.vt().rename_item)(op.ptr(), item.0, w.as_ptr(), std::ptr::null_mut());
        if hr < 0 {
            return Err(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windows がエラー 0x{:08X} を報告しました。", hr as u32));
        }
        let cancelled = op.run()?;
        forget();
        match cancelled {
            false => Ok(()),
            true => Err(tr!("手機不接受這個名稱。", "The device didn't accept that name.", "デバイスはその名前を受け付けませんでした。").into()),
        }
    })
}

/// 在裝置的資料夾裡建立「新增資料夾」（名稱重複時加上 (2)…），回傳它的路徑
pub fn create_new_folder(dir: &str) -> Result<String, String> {
    let existing: HashSet<String> = read(dir, true, &AtomicBool::new(false))
        .map_err(|e| match e {
            FsError::Message(m) => m.text,
            FsError::Cancelled => String::new(),
        })?
        .into_iter()
        .map(|e| e.name.to_lowercase())
        .collect();
    let name = (1..1000)
        .map(|i| if i == 1 { tr!("新增資料夾", "New folder", "新しいフォルダー").to_string() } else { trf!("新增資料夾 ({i})", "New folder ({i})", "新しいフォルダー ({i})") })
        .find(|n| !existing.contains(&n.to_lowercase()))
        .ok_or_else(|| tr!("無法決定新資料夾名稱。", "Couldn't pick a name for the new folder.", "新しいフォルダーの名前を決定できませんでした。").to_string())?;
    let (dir, created) = (dir.to_string(), name.clone());
    let target = dir.clone();
    // 有些裝置不能建資料夾（例如 iPhone 是唯讀的），Windows 不一定回錯誤，所以建完再看一次清單
    let refused = || tr!("這個裝置不允許在這裡新增資料夾。", "The device doesn't allow creating a folder here.", "このデバイスでは、ここにフォルダーを作成できません。").to_string();
    quickly(move || unsafe {
        let folder = locate(&target).ok_or_else(|| missing_text(&target))?;
        let op = Operation::new(0, FOF_SILENT | FOF_NOERRORUI | FOF_NOCONFIRMATION as u32)?;
        let w = wide(&created);
        let hr = (op.vt().new_item)(op.ptr(), folder.0, FILE_ATTRIBUTE_DIRECTORY, w.as_ptr(), std::ptr::null(), std::ptr::null_mut());
        if hr < 0 {
            return Err(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windows がエラー 0x{:08X} を報告しました。", hr as u32));
        }
        match op.run()? {
            false => Ok(()),
            true => Err(refused()),
        }
    })?;
    forget();
    let there = read(&dir, true, &AtomicBool::new(false)).is_ok_and(|list| list.iter().any(|e| e.name == name));
    if !there {
        return Err(refused());
    }
    Ok(paths::join(&dir, &name))
}

// ---------------------------------------------------------------- 複製到電腦

/// 暫存資料夾（開啟手機上的檔案、挑給其他程式時先複製到這裡）
fn temp_root() -> std::path::PathBuf {
    std::env::temp_dir().join("Stillfeather").join("phone")
}

/// 刪掉幾天前的暫存複本（啟動時在背景做）
pub fn clean_temp() {
    let Ok(read) = std::fs::read_dir(temp_root()) else { return };
    let week = std::time::Duration::from_secs(7 * 24 * 60 * 60);
    for e in read.flatten() {
        if e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > week) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// 把手機上的檔案複製到暫存資料夾，回傳電腦上的路徑（順序同 `items`；不是裝置路徑的照原樣）。
/// 在背景執行緒呼叫；大檔案時 Windows 會顯示進度。
pub fn copy_to_computer(items: &[String], owner: HWND) -> Result<Vec<String>, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if !paths::is_device_path(item) {
            out.push(item.clone());
            continue;
        }
        // 每個檔案各自一個資料夾：同名的檔案（不同資料夾來的）不會撞在一起
        let dir = temp_root().join(format!("{stamp}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let report = perform(OpKind::Copy, &[Source::Path(item.clone())], Some(&dir.to_string_lossy()), owner);
        if report.cancelled {
            return Err(String::new());
        }
        // 暫存資料夾是新的：裡面那一個就是複製來的（名稱以實際的檔名為準，清單上的「 (2)」手機裡沒有）
        let copy = std::fs::read_dir(&dir).ok().and_then(|mut r| r.find_map(|e| e.ok()));
        match copy.filter(|_| report.errors.is_empty()) {
            Some(copy) => out.push(copy.path().to_string_lossy().into_owned()),
            None => return Err(report.errors.first().cloned().unwrap_or_else(|| trf!("無法從手機複製「{}」。", "Couldn't copy “{}” from the device.", "デバイスから「{}」をコピーできませんでした。", paths::file_name(item)))),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- 剪貼簿

/// 資料物件（剪貼簿）裡的殼層項目的 PIDL。在介面執行緒呼叫
pub unsafe fn items_from_data(data: *mut c_void) -> Vec<Vec<u8>> {
    let mut array: *mut c_void = std::ptr::null_mut();
    if SHCreateShellItemArrayFromDataObject(data, &IID_ISHELLITEMARRAY, &mut array) < 0 || array.is_null() {
        return Vec::new();
    }
    let array = Com(array);
    let vt = vtbl::<ArrayVtbl>(array.0);
    let mut count = 0u32;
    if (vt.get_count)(array.0, &mut count) < 0 {
        return Vec::new();
    }
    (0..count.min(10_000))
        .filter_map(|i| {
            let mut item: *mut c_void = std::ptr::null_mut();
            if (vt.get_item_at)(array.0, i, &mut item) < 0 || item.is_null() {
                return None;
            }
            id_list_of(&Com(item))
        })
        .collect()
}
