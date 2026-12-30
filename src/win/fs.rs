//! 檔案系統列舉：資料夾清單、檔名搜尋、樹狀子資料夾、磁碟與已知資料夾。
//! 只讀取中繼資料，不開啟檔案內容；全部在背景執行緒執行並可取消。

use super::sys::*;
use super::util::*;
use feather_core::entry::{is_listed, Entry};
use feather_core::category::Category;
use feather_core::foldersize::{Item, Lister, Step, Walk};
pub use feather_core::foldersize::FolderSize;
use feather_core::searchquery::Filter;
use feather_core::{paths, sorting};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const SEARCH_MAX_RESULTS: usize = 50_000;
pub const SEARCH_BATCH: usize = 128;
pub const SEARCH_BATCH_MS: u128 = 100;
pub const TREE_MAX_CHILDREN: usize = 2_000;

/// 讀取失敗的原因：給人看的文字，以及 Win32 錯誤碼（有的話）。介面依錯誤碼分辨「要登入」「找不到電腦」
/// 「資料夾不見了」；顯示時當成文字用（`Display`、`Deref<Target = str>`）。
#[derive(Debug, Clone)]
pub struct Msg {
    pub text: String,
    pub code: Option<u32>,
}

impl std::fmt::Display for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::ops::Deref for Msg {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

#[derive(Debug)]
pub enum FsError {
    Cancelled,
    Message(Msg),
}

impl FsError {
    /// 只有文字（不是 Win32 錯誤）
    pub fn msg(text: impl Into<String>) -> FsError {
        FsError::Message(Msg { text: text.into(), code: None })
    }

    /// Win32 錯誤：說明文字加上錯誤碼
    pub fn win32(code: u32) -> FsError {
        FsError::Message(Msg { text: error_text(code), code: Some(code) })
    }

    pub fn code(&self) -> Option<u32> {
        match self {
            FsError::Message(m) => m.code,
            FsError::Cancelled => None,
        }
    }
}

impl From<String> for FsError {
    fn from(s: String) -> Self {
        FsError::msg(s)
    }
}

pub fn attributes(path: &str) -> Option<u32> {
    let w = wide(&paths::to_long_path(path));
    let a = unsafe { GetFileAttributesW(w.as_ptr()) };
    if a == INVALID_FILE_ATTRIBUTES {
        None
    } else {
        Some(a)
    }
}

pub fn is_dir(path: &str) -> bool {
    if paths::is_device_path(path) {
        return super::device::is_dir(path);
    }
    attributes(path).is_some_and(|a| a & FILE_ATTRIBUTE_DIRECTORY != 0)
}

pub fn is_file(path: &str) -> bool {
    if paths::is_device_path(path) {
        return super::device::is_file(path);
    }
    attributes(path).is_some_and(|a| a & FILE_ATTRIBUTE_DIRECTORY == 0)
}

/// 本機的硬碟、隨身碟或 RAM 磁碟上的路徑（只看路徑與磁碟機類型，不碰那個位置本身）。
/// 網路位置（UNC、對應的網路磁碟機）離線時，連 [`is_file`]、[`is_dir`] 都要等到 SMB 逾時（約 20 秒）；
/// 光碟機也要等轉起來。這些位置不要在介面執行緒上檢查，交給背景讀取（見 [`read_dir_or_file`]）。
pub fn on_local_drive(path: &str) -> bool {
    if paths::is_unc(path) {
        return false;
    }
    let Some(root) = paths::drive_root(path) else { return false };
    let w = wide(&root);
    matches!(unsafe { GetDriveTypeW(w.as_ptr()) }, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK)
}

/// 屬性、大小與修改時間（FILETIME）。預覽前檢查，以及判斷快取的預覽是否還是同一份檔案。
pub fn attributes_size_modified(path: &str) -> Option<(u32, u64, u64)> {
    let w = wide(&paths::to_long_path(path));
    let mut data: WIN32_FILE_ATTRIBUTE_DATA = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileAttributesExW(w.as_ptr(), GET_FILE_EX_INFO_STANDARD, &mut data) };
    if ok == 0 {
        None
    } else {
        let size = ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
        let modified = ((data.ftLastWriteTime.dwHighDateTime as u64) << 32) | data.ftLastWriteTime.dwLowDateTime as u64;
        Some((data.dwFileAttributes, size, modified))
    }
}

/// 建立時間（FILETIME）。預覽窗格的「建立日期」
pub fn creation_time(path: &str) -> Option<u64> {
    let w = wide(&paths::to_long_path(path));
    let mut data: WIN32_FILE_ATTRIBUTE_DATA = unsafe { std::mem::zeroed() };
    if unsafe { GetFileAttributesExW(w.as_ptr(), GET_FILE_EX_INFO_STANDARD, &mut data) } == 0 {
        return None;
    }
    let t = ((data.ftCreationTime.dwHighDateTime as u64) << 32) | data.ftCreationTime.dwLowDateTime as u64;
    (t != 0).then_some(t)
}

/// 是否為「連結」型的重新解析點（junction、符號連結）。GetFileAttributes 只看得出有重新解析點，
/// 要再讀標籤才分得出 OneDrive 等雲端檔案（不是連結，照一般項目處理）。讀不到標籤時保守地當作連結。
pub fn is_link_path(path: &str) -> bool {
    let w = wide(&paths::to_long_path(paths::trim_end_sep(path)));
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe { FindFirstFileExW(w.as_ptr(), FIND_EX_INFO_BASIC, &mut data, FIND_EX_SEARCH_NAME_MATCH, std::ptr::null(), 0) };
    if handle == INVALID_HANDLE_VALUE {
        return attributes(path).is_some_and(|a| a & FILE_ATTRIBUTE_REPARSE_POINT != 0);
    }
    unsafe {
        FindClose(handle);
    }
    data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && paths::reparse_is_link(data.dwReserved0)
}

struct Finder {
    handle: HANDLE,
    data: WIN32_FIND_DATAW,
    first: bool,
}

enum Next {
    Item,
    End,
    Error(u32),
}

impl Finder {
    /// 開始列舉；空的磁碟根目錄會回傳 Ok(None)。
    fn open(dir: &str) -> Result<Option<Finder>, u32> {
        let pattern = wide(&paths::to_long_path(&paths::join(dir, "*")));
        let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
        let handle = unsafe {
            FindFirstFileExW(
                pattern.as_ptr(),
                FIND_EX_INFO_BASIC,
                &mut data,
                FIND_EX_SEARCH_NAME_MATCH,
                std::ptr::null(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let code = unsafe { GetLastError() };
            return if code == ERROR_FILE_NOT_FOUND { Ok(None) } else { Err(code) };
        }
        Ok(Some(Finder { handle, data, first: true }))
    }

    fn next(&mut self) -> Next {
        if self.first {
            self.first = false;
            return Next::Item;
        }
        if unsafe { FindNextFileW(self.handle, &mut self.data) } != 0 {
            Next::Item
        } else {
            match unsafe { GetLastError() } {
                ERROR_NO_MORE_FILES => Next::End,
                code => Next::Error(code),
            }
        }
    }

    fn name(&self) -> String {
        from_wide(&self.data.cFileName)
    }

    fn is_dots(&self) -> bool {
        let n = &self.data.cFileName;
        (n[0] == b'.' as u16 && n[1] == 0) || (n[0] == b'.' as u16 && n[1] == b'.' as u16 && n[2] == 0)
    }

    fn attrs(&self) -> u32 {
        self.data.dwFileAttributes
    }

    /// 連結（junction、符號連結）；OneDrive 等雲端檔案雖然也有重新解析點，但不算連結。
    fn is_link(&self) -> bool {
        self.attrs() & FILE_ATTRIBUTE_REPARSE_POINT != 0 && paths::reparse_is_link(self.data.dwReserved0)
    }

    fn size(&self) -> u64 {
        ((self.data.nFileSizeHigh as u64) << 32) | self.data.nFileSizeLow as u64
    }

    fn modified(&self) -> u64 {
        let t = &self.data.ftLastWriteTime;
        ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
    }

    fn created(&self) -> u64 {
        let t = &self.data.ftCreationTime;
        ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
    }

    fn entry(&self, dir: &Arc<str>) -> Entry {
        let a = self.attrs();
        Entry { name: self.name(), dir: dir.clone(), is_dir: a & FILE_ATTRIBUTE_DIRECTORY != 0, size: self.size(), modified: self.modified(), created: self.created(), is_link: self.is_link(), hidden: a & FILE_ATTRIBUTE_HIDDEN != 0, cloud: feather_core::entry::cloud_state(a, a & FILE_ATTRIBUTE_DIRECTORY != 0), media: None, note: None, status: None }
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        unsafe {
            FindClose(self.handle);
        }
    }
}

/// 「用裡面的檔名命名」要看的內容：資料夾裡直接放的檔案名稱；一個都沒有時是子資料夾名稱
pub struct Contents {
    pub names: Vec<String>,
    /// `names` 是子資料夾名稱
    pub are_dirs: bool,
    /// 超過上限或時間到，沒看完
    pub more: bool,
}

/// 只列名稱、不打開檔案（雲端檔案不會下載）；隱藏、系統和暫存檔不算。最多收 `limit` 個檔案、
/// 看到 `deadline` 為止。讀不到時回傳 None
pub fn content_names(path: &str, limit: usize, deadline: Instant, cancel: &AtomicBool) -> Option<Contents> {
    let empty = || Some(Contents { names: Vec::new(), are_dirs: false, more: false });
    let mut finder = match Finder::open(path) {
        Ok(Some(f)) => f,
        Ok(None) => return empty(),
        Err(_) => return None,
    };
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    let (mut more, mut more_dirs) = (false, false);
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            more = true;
            break;
        }
        match finder.next() {
            Next::End => break,
            Next::Error(_) if files.is_empty() && dirs.is_empty() => return None,
            Next::Error(_) => {
                more = true;
                break;
            }
            Next::Item => {}
        }
        let attrs = finder.attrs();
        if finder.is_dots() || attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
            continue;
        }
        let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
        let name = finder.name();
        if feather_core::foldername::ignored(&name, is_dir) {
            continue;
        }
        if is_dir {
            // 超過上限的子資料夾不收；後面可能還有檔案，繼續看
            if dirs.len() < limit {
                dirs.push(name);
            } else {
                more_dirs = true;
            }
        } else if files.len() == limit {
            more = true;
            break;
        } else {
            files.push(name);
        }
    }
    let are_dirs = files.is_empty() && !dirs.is_empty();
    Some(Contents { names: if are_dirs { dirs } else { files }, are_dirs, more: more || (are_dirs && more_dirs) })
}

/// 資料夾裡所有項目（含隱藏的）的名稱，看到 `deadline` 為止：判斷新名稱是不是已經有了
pub fn all_names(path: &str, deadline: Instant, cancel: &AtomicBool) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(Some(mut finder)) = Finder::open(path) else { return names };
    while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
        if !matches!(finder.next(), Next::Item) {
            break;
        }
        if !finder.is_dots() {
            names.push(finder.name());
        }
    }
    names
}

fn require_dir(path: &str, reject_reparse: bool) -> Result<u32, FsError> {
    check_dir(path, attributes(path), reject_reparse)
}

/// `attrs`：剛用 [`attributes`] 取得的屬性（失敗時的原因還在 GetLastError 裡）
fn check_dir(path: &str, attrs: Option<u32>, reject_reparse: bool) -> Result<u32, FsError> {
    let a = match attrs {
        Some(a) => a,
        None => {
            let code = unsafe { GetLastError() };
            let text = match code {
                ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => trf!("資料夾不存在：{path}", "The folder doesn't exist: {path}", "フォルダーが存在しません: {path}"),
                _ => error_text(code),
            };
            return Err(FsError::Message(Msg { text, code: Some(code) }));
        }
    };
    if a & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(FsError::msg(trf!("這不是資料夾：{path}", "This isn't a folder: {path}", "これはフォルダーではありません: {path}")));
    }
    if reject_reparse && a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && is_link_path(path) {
        return Err(FsError::msg(tr!("不支援搜尋目錄連結（junction 或符號連結），請改選實際目標資料夾。", "Searching directory links (junctions or symbolic links) isn't supported; choose the actual target folder instead.", "ディレクトリリンク（ジャンクションやシンボリックリンク）の検索には対応していません。代わりに実際のリンク先フォルダーを選んでください。")));
    }
    Ok(a)
}

pub struct Listing {
    pub entries: Vec<Entry>,
    pub skipped: usize,
}

/// 讀取單一資料夾，不開啟檔案內容；根目錄的列舉錯誤會回報給呼叫端，不以空清單掩蓋。
/// 只有電腦名稱的網路路徑（`\\nas`）：列出那台電腦分享的資料夾（NetShareEnum，level 1）。
/// 只列磁碟共用（STYPE_DISKTREE）；C$、ADMIN$ 這類特殊共用（STYPE_SPECIAL）只在顯示隱藏項目時列出。
/// 每個共用資料夾是一個資料夾項目（`\\nas\share`）。在背景執行緒呼叫（電腦離線時要等逾時）。
pub fn list_shares(server: &str, show_hidden: bool, sort_col: usize, desc: bool, folders_on_top: bool) -> Result<Listing, FsError> {
    let unc = format!("\\\\{server}");
    let w = wide(&unc);
    let dir: Arc<str> = Arc::from(unc.as_str());
    let mut entries = Vec::new();
    let mut resume: u32 = 0;
    loop {
        let mut buf: *mut u8 = std::ptr::null_mut();
        let (mut read, mut total) = (0u32, 0u32);
        let rc = unsafe { NetShareEnum(w.as_ptr(), 1, &mut buf, MAX_PREFERRED_LENGTH, &mut read, &mut total, &mut resume) };
        if rc != 0 && rc != ERROR_MORE_DATA {
            if !buf.is_null() {
                unsafe {
                    NetApiBufferFree(buf as *mut std::ffi::c_void);
                }
            }
            return Err(FsError::win32(rc));
        }
        if !buf.is_null() {
            let items = unsafe { std::slice::from_raw_parts(buf as *const SHARE_INFO_1, read as usize) };
            for it in items {
                if it.shi1_type & 0xFF != STYPE_DISKTREE || (it.shi1_type & STYPE_SPECIAL != 0 && !show_hidden) || it.shi1_netname.is_null() {
                    continue;
                }
                let name = unsafe { from_wide_ptr(it.shi1_netname) };
                if !name.is_empty() {
                    entries.push(Entry { name, dir: dir.clone(), is_dir: true, size: 0, modified: 0, created: 0, is_link: false, hidden: false, cloud: Default::default(), media: None, note: None, status: None });
                }
            }
            unsafe {
                NetApiBufferFree(buf as *mut std::ffi::c_void);
            }
        }
        if rc == 0 || read == 0 {
            break;
        }
    }
    sorting::sort_entries(&mut entries, sort_col, desc, folders_on_top);
    Ok(Listing { entries, skipped: 0 })
}

/// 網路位置要帳號密碼時，叫出 Windows 自己的登入視窗（有「記住我的認證」）。成功回傳 Ok；使用者按取消是
/// Err(1223)。`remote` 是共用資料夾（`\\nas\share`），只有電腦名稱時用 `\\nas\IPC$`。
/// 不加 CONNECT_UPDATE_PROFILE：不會變成永久的網路磁碟機對應。在背景執行緒呼叫。
pub fn connect_interactive(owner: HWND, remote: &str) -> Result<(), u32> {
    let w = wide(remote);
    let ipc = remote.trim_end_matches(paths::is_sep).to_ascii_uppercase().ends_with("\\IPC$");
    let nr = NETRESOURCEW {
        dwScope: 0,
        dwType: if ipc { RESOURCETYPE_ANY } else { RESOURCETYPE_DISK },
        dwDisplayType: 0,
        dwUsage: 0,
        lpLocalName: std::ptr::null_mut(),
        lpRemoteName: w.as_ptr() as *mut u16,
        lpComment: std::ptr::null_mut(),
        lpProvider: std::ptr::null_mut(),
    };
    let rc = unsafe { WNetAddConnection3W(owner, &nr, std::ptr::null(), std::ptr::null(), CONNECT_INTERACTIVE | CONNECT_PROMPT) };
    if rc == 0 {
        Ok(())
    } else {
        Err(rc)
    }
}

/// 讀取失敗的錯誤碼是不是「需要帳號密碼」（存取被拒、密碼錯誤、登入失敗、尚未驗證）
pub fn needs_credentials(code: Option<u32>) -> bool {
    matches!(code, Some(5 | 86 | 1326 | 1244))
}

/// 單一項目的清單資料（剛新增的資料夾、Windows「新增 ▸」剛建立的項目）。找不到時回傳 None。
pub fn entry_of(path: &str) -> Option<Entry> {
    let dir = paths::parent(path)?;
    let w = wide(&paths::to_long_path(paths::trim_end_sep(path)));
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe { FindFirstFileExW(w.as_ptr(), FIND_EX_INFO_BASIC, &mut data, FIND_EX_SEARCH_NAME_MATCH, std::ptr::null(), 0) };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let f = Finder { handle, data, first: false };
    Some(f.entry(&Arc::from(dir.as_str())))
}

pub fn read_dir(path: &str, show_hidden: bool, sort_col: usize, desc: bool, folders_on_top: bool, cancel: &AtomicBool) -> Result<Listing, FsError> {
    if path == paths::NETWORK_PAGE {
        return super::network::list(sort_col, desc, folders_on_top, cancel);
    }
    if paths::is_device_path(path) {
        return super::device::list(path, show_hidden, sort_col, desc, folders_on_top, cancel);
    }
    require_dir(path, false)?;
    list_dir(path, show_hidden, sort_col, desc, folders_on_top, cancel)
}

/// 同 [`read_dir`]，但 `path` 其實是檔案時回傳 `Ok(None)`，讓呼叫端改開它所在的資料夾並選取它。
/// 給還不知道是檔案還是資料夾的網路位置用：只碰一次那個位置就同時知道是哪一種，離線時也只等一次逾時。
pub fn read_dir_or_file(path: &str, show_hidden: bool, sort_col: usize, desc: bool, folders_on_top: bool, cancel: &AtomicBool) -> Result<Option<Listing>, FsError> {
    if path == paths::NETWORK_PAGE {
        return super::network::list(sort_col, desc, folders_on_top, cancel).map(Some);
    }
    if paths::is_device_path(path) {
        return match super::device::list(path, show_hidden, sort_col, desc, folders_on_top, cancel) {
            Err(FsError::Message(_)) if super::device::is_file(path) => Ok(None),
            r => r.map(Some),
        };
    }
    let attrs = attributes(path);
    if attrs.is_some_and(|a| a & FILE_ATTRIBUTE_DIRECTORY == 0) {
        return Ok(None);
    }
    check_dir(path, attrs, false)?;
    list_dir(path, show_hidden, sort_col, desc, folders_on_top, cancel).map(Some)
}

/// 列桌面時要一起列出的「公用」桌面（只有選擇器打開，見 [`merge_public_desktop`]）
static PUBLIC_DESKTOP: OnceLock<(String, String)> = OnceLock::new();

/// 之後列出自己的桌面時，把「公用」桌面的項目也列進來（和 Windows 的開啟視窗、桌面畫面相同）。
/// 選擇器是自己的一個程序，開始時呼叫一次。
pub fn merge_public_desktop() {
    if let (Some(own), Some(public)) = (known_folder(&FOLDERID_DESKTOP), known_folder(&FOLDERID_PUBLIC_DESKTOP)) {
        let _ = PUBLIC_DESKTOP.set((own, public));
    }
}

fn list_dir(path: &str, show_hidden: bool, sort_col: usize, desc: bool, folders_on_top: bool, cancel: &AtomicBool) -> Result<Listing, FsError> {
    let mut entries = Vec::new();
    let skipped = 0usize;
    collect_dir(path, show_hidden, cancel, &mut entries)?;
    if let Some((_, public)) = PUBLIC_DESKTOP.get().filter(|(own, _)| paths::same_path(own, path)) {
        // 「公用」桌面讀不到不影響自己的桌面
        if let Err(FsError::Cancelled) = collect_dir(public, show_hidden, cancel, &mut entries) {
            return Err(FsError::Cancelled);
        }
    }
    sorting::sort_entries(&mut entries, sort_col, desc, folders_on_top);
    Ok(Listing { entries, skipped })
}

/// 要不要連受保護的作業系統檔案一起列：看檔案總管資料夾選項的「隱藏保護的作業系統檔案」
/// （取消勾選時 ShowSuperHidden 是 1；沒有這個值＝隱藏）。每次列舉讀一次，在檔案總管改了按 F5 就跟上
fn show_protected() -> bool {
    super::shellreg::read_dword(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "ShowSuperHidden") == Some(1)
}

/// 把資料夾裡的項目接到 `entries` 後面（每一項記著自己所在的資料夾）
fn collect_dir(path: &str, show_hidden: bool, cancel: &AtomicBool, entries: &mut Vec<Entry>) -> Result<(), FsError> {
    let dir: Arc<str> = Arc::from(path);
    let Some(mut f) = Finder::open(path).map_err(FsError::win32)? else {
        return Ok(());
    };
    let protected = show_protected();
    let mut count = 0usize;
    loop {
        match f.next() {
            Next::End => break,
            Next::Error(code) => return Err(FsError::win32(code)),
            Next::Item => {}
        }
        count += 1;
        if count.is_multiple_of(512) && cancel.load(Ordering::Relaxed) {
            return Err(FsError::Cancelled);
        }
        if f.is_dots() || !is_listed(f.attrs(), show_hidden, protected) {
            continue;
        }
        entries.push(f.entry(&dir));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(FsError::Cancelled);
    }
    Ok(())
}

pub struct SearchSummary {
    pub scanned: usize,
    pub matched: usize,
    pub skipped: usize,
    pub truncated: bool,
}

/// 搜尋範圍
#[derive(Clone, Debug)]
pub enum SearchScope {
    /// 目前資料夾（與子資料夾）
    Folder(String),
    /// 整台電腦：所有本機磁碟與卸除式磁碟（不含網路磁碟與光碟機）
    Computer,
}

/// 「整台電腦」要搜尋的磁碟根目錄
pub fn computer_roots() -> Vec<String> {
    drives().into_iter().filter(|(_, kind)| matches!(*kind, DRIVE_FIXED | DRIVE_REMOVABLE)).map(|(root, _)| root).collect()
}

/// 子資料夾最深幾層（防止連結被換掉時無限遞迴）
const SEARCH_MAX_DEPTH: u16 = 128;

/// 搜尋整台電腦時略過的資料夾：系統的元件存放區與回收筒等，內容龐大、使用者幾乎不會要找，
/// 而且多半無法讀取，只會拖慢搜尋。
fn skip_in_computer_scope(dir: &str, name: &str) -> bool {
    let at_root = dir.len() <= 3; // 「C:\」
    if at_root {
        return name.eq_ignore_ascii_case("$Recycle.Bin") || name.eq_ignore_ascii_case("System Volume Information") || name.eq_ignore_ascii_case("$WinREAgent");
    }
    name.eq_ignore_ascii_case("WinSxS") && dir.len() == 10 && dir.get(3..).is_some_and(|d| d.eq_ignore_ascii_case("Windows"))
}

/// 等待列舉的資料夾（多個執行緒共用）
struct Work {
    stack: Vec<(String, u16)>,
    /// 正在列舉資料夾的執行緒數
    active: usize,
}

struct Shared<'a> {
    work: std::sync::Mutex<Work>,
    ready: std::sync::Condvar,
    /// 停止：取消、達到上限或根目錄讀取失敗
    halt: AtomicBool,
    cancel: &'a AtomicBool,
    /// 檔名、副檔名、大小與日期的條件（建立項目之前先判斷，不符合的不配置記憶體、不佔結果上限）
    filter: &'a Filter,
    /// 篩選籤的類型（「文件」）：要看副檔名分類，建立項目後判斷，一樣在計入上限之前
    category: Option<Category>,
    recursive: bool,
    show_hidden: bool,
    show_protected: bool,
    computer: bool,
    /// 只搜尋單一資料夾時，根目錄讀不到要回報錯誤（整台電腦時讀不到的磁碟只算略過）
    strict_root: bool,
    scanned: std::sync::atomic::AtomicUsize,
    matched: std::sync::atomic::AtomicUsize,
    skipped: std::sync::atomic::AtomicUsize,
    truncated: AtomicBool,
    fatal: std::sync::Mutex<Option<String>>,
}

impl Shared<'_> {
    fn stopped(&self) -> bool {
        self.halt.load(Ordering::Relaxed) || self.cancel.load(Ordering::Relaxed)
    }

    fn fail(&self, message: String) {
        if let Ok(mut f) = self.fatal.lock() {
            f.get_or_insert(message);
        }
        self.halt.store(true, Ordering::Relaxed);
    }

    /// 取下一個資料夾；全部做完（或停止）時回傳 None。
    fn next(&self) -> Option<(String, u16)> {
        let mut w = self.work.lock().ok()?;
        loop {
            if self.stopped() {
                return None;
            }
            if let Some(item) = w.stack.pop() {
                w.active += 1;
                return Some(item);
            }
            if w.active == 0 {
                self.ready.notify_all();
                return None;
            }
            // 逾時也醒來，確認是否已取消
            w = self.ready.wait_timeout(w, std::time::Duration::from_millis(50)).ok()?.0;
        }
    }

    fn done(&self, subdirs: Vec<(String, u16)>) {
        if let Ok(mut w) = self.work.lock() {
            let more = !subdirs.is_empty();
            w.stack.extend(subdirs);
            w.active -= 1;
            if more || w.active == 0 {
                self.ready.notify_all();
            }
        }
    }
}

/// 一個搜尋執行緒：反覆取出資料夾、列舉、比對檔名，子資料夾放回共用的佇列。
fn search_worker(sh: &Shared, tx: std::sync::mpsc::Sender<Vec<Entry>>) {
    while let Some((dir, depth)) = sh.next() {
        let mut subdirs = Vec::new();
        let mut found = Vec::new();
        search_dir(sh, &dir, depth, &mut subdirs, &mut found);
        if !found.is_empty() && tx.send(found).is_err() {
            sh.halt.store(true, Ordering::Relaxed);
        }
        sh.done(subdirs);
    }
}

fn search_dir(sh: &Shared, dir: &str, depth: u16, subdirs: &mut Vec<(String, u16)>, found: &mut Vec<Entry>) {
    let root = depth == 0;
    let mut finder = match Finder::open(dir) {
        Ok(Some(f)) => f,
        Ok(None) => return,
        Err(code) => {
            if root && sh.strict_root {
                sh.fail(error_text(code));
            } else {
                sh.skipped.fetch_add(1, Ordering::Relaxed);
            }
            return;
        }
    };
    let mut dir_arc: Option<Arc<str>> = None;
    let mut scanned = 0usize;
    loop {
        match finder.next() {
            Next::End => break,
            Next::Error(code) => {
                if root && sh.strict_root {
                    sh.fail(error_text(code));
                } else {
                    sh.skipped.fetch_add(1, Ordering::Relaxed);
                }
                break;
            }
            Next::Item => {}
        }
        if finder.is_dots() {
            continue;
        }
        scanned += 1;
        if scanned.is_multiple_of(256) {
            sh.scanned.fetch_add(256, Ordering::Relaxed);
            if sh.stopped() {
                return;
            }
        }
        let a = finder.attrs();
        if !is_listed(a, sh.show_hidden, sh.show_protected) {
            continue;
        }
        let is_dir = a & FILE_ATTRIBUTE_DIRECTORY != 0;
        let is_link = finder.is_link();
        // 目錄連結（junction、符號連結）一律不遞迴；OneDrive 等雲端資料夾照常搜尋
        if sh.recursive && is_dir && !is_link && depth < SEARCH_MAX_DEPTH {
            let name = finder.name();
            if !(sh.computer && skip_in_computer_scope(dir, &name)) {
                subdirs.push((paths::join(dir, &name), depth + 1));
            }
        }
        // 直接用 UTF-16 檔名、大小與修改時間判斷；不符合的項目不配置任何記憶體
        if sh.filter.matches(feather_core::namematch::until_nul(&finder.data.cFileName), is_dir, finder.size(), finder.modified()) {
            let arc = dir_arc.get_or_insert_with(|| Arc::from(dir)).clone();
            let entry = finder.entry(&arc);
            if sh.category.is_some_and(|c| !c.matches(&entry)) {
                continue;
            }
            // 只有真的還有下一筆符合時，才標示為「已達上限」。
            if sh.matched.fetch_add(1, Ordering::Relaxed) >= SEARCH_MAX_RESULTS {
                sh.truncated.store(true, Ordering::Relaxed);
                sh.halt.store(true, Ordering::Relaxed);
                break;
            }
            found.push(entry);
        }
    }
    sh.scanned.fetch_add(scanned % 256, Ordering::Relaxed);
}

/// 只比對檔名（與大小、修改日期等屬性），多個執行緒同時列舉資料夾。Scanned 含隱藏項目；Skipped 計算無法讀取的資料夾。
/// 目錄重新解析點一律不遞迴。結果每 128 筆或 100 毫秒分批回報（在呼叫端的執行緒上）。
/// 沒有檔名時也可以搜尋，只要有其他條件（`category` 是篩選籤的類型，None 是不限）。
pub fn search(
    scope: &SearchScope,
    filter: &Filter,
    category: Option<Category>,
    recursive: bool,
    show_hidden: bool,
    cancel: &AtomicBool,
    mut report: impl FnMut(Vec<Entry>, usize, usize),
) -> Result<SearchSummary, FsError> {
    let category = category.filter(|c| *c != Category::All);
    if filter.is_unrestricted() && category.is_none() {
        return Err(FsError::msg(tr!("請輸入要搜尋的檔案名稱，或先選篩選條件。", "Enter a file name to search for, or pick a filter first.", "検索するファイル名を入力するか、先にフィルターを選択してください。")));
    }
    let (roots, computer) = match scope {
        SearchScope::Folder(root) => {
            require_dir(root, true)?;
            (vec![root.clone()], false)
        }
        SearchScope::Computer => {
            let roots = computer_roots();
            if roots.is_empty() {
                return Err(FsError::msg(tr!("找不到可以搜尋的磁碟。", "Can't find any drives to search.", "検索できるドライブが見つかりません。")));
            }
            (roots, true)
        }
    };
    let sh = Shared {
        // 根目錄依反向放入，讓 C: 先被取出
        work: std::sync::Mutex::new(Work { stack: roots.into_iter().rev().map(|r| (r, 0)).collect(), active: 0 }),
        ready: std::sync::Condvar::new(),
        halt: AtomicBool::new(false),
        cancel,
        filter,
        category,
        recursive,
        show_hidden,
        show_protected: show_protected(),
        computer,
        strict_root: !computer,
        scanned: Default::default(),
        matched: Default::default(),
        skipped: Default::default(),
        truncated: AtomicBool::new(false),
        fatal: std::sync::Mutex::new(None),
    };
    let threads = if recursive { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8) } else { 1 };
    let (tx, rx) = std::sync::mpsc::channel::<Vec<Entry>>();
    let mut batch: Vec<Entry> = Vec::with_capacity(SEARCH_BATCH);
    // 拍攝日期（taken:）：列舉的執行緒只先留下圖片與影片，這裡讀屬性後再篩選（在子程序讀，見 media.rs）；
    // 讀到的屬性跟著結果走，屬性欄不必再讀一次
    let mut reader = filter.taken.map(|t| (t, super::media::Reader::default()));
    let mut dropped = 0usize;
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let tx = tx.clone();
            let sh = &sh;
            scope.spawn(move || search_worker(sh, tx));
        }
        drop(tx);
        let mut last = Instant::now();
        loop {
            let disconnected = match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(mut entries) => {
                    if let Some((range, r)) = reader.as_mut() {
                        let before = entries.len();
                        entries.retain_mut(|e| {
                            if cancel.load(Ordering::Relaxed) {
                                return false;
                            }
                            let m = r.read(&e.full_path());
                            let keep = m.taken().is_some_and(|t| range.contains(t));
                            if keep {
                                e.media = Some(Arc::new(m));
                            }
                            keep
                        });
                        dropped += before - entries.len();
                    }
                    batch.append(&mut entries);
                    false
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => true,
            };
            if cancel.load(Ordering::Relaxed) {
                sh.halt.store(true, Ordering::Relaxed);
            }
            if disconnected {
                break;
            }
            if batch.len() >= SEARCH_BATCH || last.elapsed().as_millis() >= SEARCH_BATCH_MS {
                report(std::mem::take(&mut batch), sh.scanned.load(Ordering::Relaxed), sh.skipped.load(Ordering::Relaxed));
                last = Instant::now();
            }
        }
    });
    let scanned = sh.scanned.load(Ordering::Relaxed);
    let skipped = sh.skipped.load(Ordering::Relaxed);
    if let Some(message) = sh.fatal.lock().ok().and_then(|mut f| f.take()) {
        return Err(FsError::msg(message));
    }
    report(batch, scanned, skipped);
    if cancel.load(Ordering::Relaxed) {
        return Err(FsError::Cancelled);
    }
    let matched = sh.matched.load(Ordering::Relaxed).min(SEARCH_MAX_RESULTS).saturating_sub(dropped);
    Ok(SearchSummary { scanned, matched, skipped, truncated: sh.truncated.load(Ordering::Relaxed) })
}

pub struct ChildFolder {
    pub name: String,
    pub path: String,
    pub is_link: bool,
}

pub struct FolderListing {
    pub folders: Vec<ChildFolder>,
    pub truncated: bool,
}

/// 查有沒有子資料夾時最多看幾個項目
const PROBE_MAX_ENTRIES: usize = 20_000;

/// 側欄要不要畫展開箭頭：`path` 裡有沒有（照顯示設定會列出的）子資料夾。在背景執行緒呼叫。
/// 不查的回傳 None，箭頭照畫：網路位置、光碟、手機（慢，或會連線）、只在雲端的資料夾（列出內容會下載清單）、
/// 讀不到、項目太多。
pub fn has_child_folder(path: &str, show_hidden: bool) -> Option<bool> {
    if paths::is_device_path(path) || !on_local_drive(path) {
        return None;
    }
    if attributes(path)? & (FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0 {
        return None;
    }
    let Some(mut f) = Finder::open(path).ok()? else { return Some(false) };
    let protected = show_protected();
    for _ in 0..PROBE_MAX_ENTRIES {
        match f.next() {
            Next::End => return Some(false),
            Next::Error(_) => return None,
            Next::Item => {}
        }
        let a = f.attrs();
        if !f.is_dots() && a & FILE_ATTRIBUTE_DIRECTORY != 0 && is_listed(a, show_hidden, protected) {
            return Some(true);
        }
    }
    None
}

/// 逐一查 `todo` 裡的資料夾有沒有子資料夾，查過的拿掉；超過 `budget` 就停。只回傳看得出來的
pub fn probe_child_folders(todo: &mut VecDeque<String>, show_hidden: bool, budget: Option<Duration>) -> Vec<(String, bool)> {
    let start = Instant::now();
    let mut found = Vec::new();
    while budget.is_none_or(|b| start.elapsed() < b) {
        let Some(path) = todo.pop_front() else { break };
        if let Some(has) = has_child_folder(&path, show_hidden) {
            found.push((path, has));
        }
    }
    found
}

/// 樹狀側欄展開時才讀取子資料夾，每次最多 2,000 個。
pub fn child_folders(path: &str, show_hidden: bool, cancel: &AtomicBool) -> Result<FolderListing, FsError> {
    if paths::is_device_path(path) {
        return super::device::child_folders(path, show_hidden, cancel);
    }
    if path == paths::NETWORK_PAGE {
        return super::network::computers(cancel);
    }
    // 側欄展開一台電腦（`\\nas`）：它分享的資料夾
    if let Some(server) = paths::unc_server(path) {
        let shares = list_shares(server, show_hidden, sorting::COL_NAME, false, true)?.entries;
        let folders = shares.into_iter().take(TREE_MAX_CHILDREN).map(|e| ChildFolder { path: e.full_path(), name: e.name, is_link: false }).collect();
        return Ok(FolderListing { folders, truncated: false });
    }
    require_dir(path, false)?;
    let mut folders = Vec::new();
    let mut truncated = false;
    let Some(mut f) = Finder::open(path).map_err(FsError::win32)? else {
        return Ok(FolderListing { folders, truncated });
    };
    let protected = show_protected();
    loop {
        match f.next() {
            Next::End => break,
            Next::Error(code) => return Err(FsError::win32(code)),
            Next::Item => {}
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(FsError::Cancelled);
        }
        let a = f.attrs();
        if f.is_dots() || a & FILE_ATTRIBUTE_DIRECTORY == 0 || !is_listed(a, show_hidden, protected) {
            continue;
        }
        if folders.len() >= TREE_MAX_CHILDREN {
            truncated = true;
            break;
        }
        let name = f.name();
        folders.push(ChildFolder { path: paths::join(path, &name), name, is_link: f.is_link() });
    }
    sorting::sort_by_name(&mut folders, |e| &e.name);
    Ok(FolderListing { folders, truncated })
}

/// 麵包屑的子資料夾選單最多列出幾個資料夾
pub const MENU_MAX_FOLDERS: usize = 10_000;

pub struct MenuFolders {
    pub folders: Vec<Entry>,
    /// 超過 [`MENU_MAX_FOLDERS`]，只列出前面的
    pub truncated: bool,
}

/// 麵包屑的子資料夾選單：`path` 底下的資料夾（不含檔案）。隱藏項目依清單的顯示設定，
/// 順序與清單相同（`sort_col`、`desc` 是分頁目前的排序）。在背景執行緒呼叫。
pub fn menu_folders(path: &str, show_hidden: bool, sort_col: usize, desc: bool, cancel: &AtomicBool) -> Result<MenuFolders, FsError> {
    if paths::is_device_path(path) {
        return super::device::menu_folders(path, show_hidden, sort_col, desc, cancel);
    }
    // 麵包屑的「網路」那一段：列出找到的電腦
    if path == paths::NETWORK_PAGE {
        let folders = super::network::computers(cancel)?.folders.into_iter().take(MENU_MAX_FOLDERS);
        let entries = folders.map(|f| Entry { name: f.name, dir: Arc::from("\\\\"), is_dir: true, size: 0, modified: 0, created: 0, is_link: false, hidden: false, cloud: Default::default(), media: None, note: None, status: None });
        return Ok(MenuFolders { folders: entries.collect(), truncated: false });
    }
    // 麵包屑的電腦那一段（`\\nas`）：列出它分享的資料夾
    if let Some(server) = paths::unc_server(path) {
        let mut folders = list_shares(server, show_hidden, sort_col, desc, true)?.entries;
        let truncated = folders.len() > MENU_MAX_FOLDERS;
        folders.truncate(MENU_MAX_FOLDERS);
        return Ok(MenuFolders { folders, truncated });
    }
    require_dir(path, false)?;
    let dir: Arc<str> = Arc::from(path);
    let mut folders = Vec::new();
    let mut truncated = false;
    let Some(mut f) = Finder::open(path).map_err(FsError::win32)? else {
        return Ok(MenuFolders { folders, truncated });
    };
    let protected = show_protected();
    loop {
        match f.next() {
            Next::End => break,
            Next::Error(code) => return Err(FsError::win32(code)),
            Next::Item => {}
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(FsError::Cancelled);
        }
        let a = f.attrs();
        if f.is_dots() || a & FILE_ATTRIBUTE_DIRECTORY == 0 || !is_listed(a, show_hidden, protected) {
            continue;
        }
        if folders.len() >= MENU_MAX_FOLDERS {
            truncated = true;
            break;
        }
        folders.push(f.entry(&dir));
    }
    sorting::sort_entries(&mut folders, sort_col, desc, true);
    Ok(MenuFolders { folders, truncated })
}

/// 目前的磁碟根目錄與類型；只呼叫 GetDriveType，不讀取磁碟內容。
pub fn drives() -> Vec<(String, u32)> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    let mut out = Vec::new();
    for part in buf[..n.min(buf.len())].split(|c| *c == 0) {
        if part.is_empty() {
            continue;
        }
        let root = String::from_utf16_lossy(part);
        let w = wide(&root);
        let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
        out.push((root, kind));
    }
    out
}

/// 檔案總管「新增網路位置」加的捷徑（見 netplaces.rs）
pub const FOLDERID_NETHOOD: GUID = GUID::from_u128(0xC5ABBF53_E17F_4121_8900_86626FC2C973);
pub const FOLDERID_PROFILE: GUID = GUID::from_u128(0x5E6C858F_0E22_4760_9AFE_EA3317B67173);
pub const FOLDERID_DESKTOP: GUID = GUID::from_u128(0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641);
/// 「公用」桌面：裝好程式後常在這裡放捷徑，Windows 的桌面畫面是它和自己的桌面合起來的
pub const FOLDERID_PUBLIC_DESKTOP: GUID = GUID::from_u128(0xC4AA340D_F20F_4863_AFEF_F87EF2E6BA25);
pub const FOLDERID_DOCUMENTS: GUID = GUID::from_u128(0xFDD39AD0_238F_46AF_ADB4_6C85480369C7);
pub const FOLDERID_DOWNLOADS: GUID = GUID::from_u128(0x374DE290_123F_4565_9164_39C4925E467B);
pub const FOLDERID_PICTURES: GUID = GUID::from_u128(0x33E28130_4E1E_4676_835A_98395C3BC3BB);
pub const FOLDERID_MUSIC: GUID = GUID::from_u128(0x4BD8D571_6D19_48D3_BE97_422220080E43);
pub const FOLDERID_VIDEOS: GUID = GUID::from_u128(0x18989B1D_99B5_455B_841C_AB7C74E4DDFC);
pub const FOLDERID_SKYDRIVE: GUID = GUID::from_u128(0xA52BBA46_E9E1_435F_B3D9_28DAA648C0F6);

pub fn known_folder(id: &GUID) -> Option<String> {
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(id, 0, 0, &mut p);
        if hr < 0 || p.is_null() {
            if !p.is_null() {
                CoTaskMemFree(p as *mut std::ffi::c_void);
            }
            return None;
        }
        let s = from_wide_ptr(p);
        CoTaskMemFree(p as *mut std::ffi::c_void);
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

pub fn profile_dir() -> String {
    known_folder(&FOLDERID_PROFILE)
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".to_string())
}

/// 不允許直接操作的系統與使用者設定檔根目錄。
pub fn protected_folders() -> Vec<String> {
    let mut out = Vec::new();
    for var in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                out.push(v);
            }
        }
    }
    if let Ok(root) = std::env::var("SystemRoot") {
        out.push(paths::join(&root, "System32"));
    }
    out.push(profile_dir());
    out
}

/// 路徑本身或任一上層是否為重新解析點（leaf_may_be_missing：最後一段可以不存在）。
pub fn reparse_in_ancestors(path: &str, leaf_may_be_missing: bool) -> Result<Option<String>, String> {
    let mut current = Some(paths::trim_end_sep(path).to_string());
    let mut leaf = true;
    while let Some(p) = current {
        match attributes(&p) {
            Some(a) if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && is_link_path(&p) => return Ok(Some(p)),
            Some(_) => {}
            None if leaf && leaf_may_be_missing => {}
            None => return Err(trf!("無法讀取：{p}（{}）", "Couldn't read: {p} ({})", "読み取れませんでした：{p}（{}）", last_error_text())),
        }
        leaf = false;
        current = paths::parent(&p);
    }
    Ok(None)
}

#[cfg_attr(windows, link(name = "kernel32", kind = "raw-dylib"))]
extern "system" {
    fn GetDiskFreeSpaceExW(dir: *const u16, available: *mut u64, total: *mut u64, total_free: *mut u64) -> BOOL;
}

/// 磁碟區名稱（沒有設定時是空字串）；讀不到（沒放光碟、網路斷線）回傳 None。可能要等磁碟或網路，在背景呼叫
pub fn volume_label(root: &str) -> Option<String> {
    let w = wide(root);
    let mut name = [0u16; 261];
    let ok = unsafe { GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), name.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) } != 0;
    ok.then(|| from_wide(&name))
}

/// 磁碟代號的種類（不讀磁碟，很快）
pub fn drive_kind(root: &str) -> paths::DriveKind {
    let w = wide(root);
    match unsafe { GetDriveTypeW(w.as_ptr()) } {
        DRIVE_REMOVABLE => paths::DriveKind::Removable,
        DRIVE_CDROM => paths::DriveKind::Optical,
        DRIVE_REMOTE => paths::DriveKind::Network,
        DRIVE_RAMDISK => paths::DriveKind::RamDisk,
        _ => paths::DriveKind::Fixed,
    }
}

/// 磁碟的剩餘空間與總容量（剩餘是目前使用者可以用的，同檔案總管；有配額時可能比實際剩的少）。
/// 沒有放光碟、讀卡機沒插卡、網路磁碟斷線時是 None。
pub fn disk_space(root: &str) -> Option<(u64, u64)> {
    let w = wide(root);
    let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut available, &mut total, &mut free) } != 0;
    (ok && total > 0).then_some((available, total))
}

/// 雲端尚未同步下來的資料夾：列舉它們可能會連上雲端抓資料，不進去
const CLOUD_FOLDER_ATTRS: u32 = FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

/// 資料夾大小的走訪（見 feather_core::foldersize）用的列舉。雲端檔案用它記錄的大小，不會下載。
pub struct DirLister;

impl Lister for DirLister {
    fn list(&mut self, dir: &str, each: &mut dyn FnMut(Item) -> bool) -> bool {
        let mut f = match Finder::open(dir) {
            Ok(Some(f)) => f,
            Ok(None) => return true,
            Err(_) => return false,
        };
        loop {
            match f.next() {
                Next::End => return true,
                Next::Error(_) => return false,
                Next::Item => {}
            }
            if f.is_dots() {
                continue;
            }
            let item = if f.attrs() & FILE_ATTRIBUTE_DIRECTORY == 0 {
                Item::File { size: f.size() }
            } else if f.attrs() & CLOUD_FOLDER_ATTRS != 0 {
                Item::CloudDir
            } else {
                Item::Dir { path: (!f.is_link()).then(|| paths::join(dir, &f.name())) }
            };
            if !each(item) {
                return true;
            }
        }
    }
}

/// 列舉上一層時看到的屬性（有些雲端屬性只在列舉時出現）
fn listed_attributes(path: &str) -> Option<u32> {
    let w = wide(&paths::to_long_path(paths::trim_end_sep(path)));
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe { FindFirstFileExW(w.as_ptr(), FIND_EX_INFO_BASIC, &mut data, FIND_EX_SEARCH_NAME_MATCH, std::ptr::null(), 0) };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    unsafe {
        FindClose(handle);
    }
    Some(data.dwFileAttributes)
}

/// 開始算一個資料夾的大小：雲端尚未同步的資料夾本身不進去
pub fn folder_walk(root: &str) -> Walk {
    if listed_attributes(root).is_some_and(|a| a & CLOUD_FOLDER_ATTRS != 0) {
        Walk::unreadable()
    } else {
        Walk::new(root)
    }
}

/// 一口氣算完資料夾裡所有檔案的大小（含子資料夾、隱藏檔）。不跟著連結（junction、符號連結）走，避免重複計算
/// 或繞圈。取消時回傳 None。
pub fn folder_size(root: &str, cancel: &AtomicBool) -> Option<FolderSize> {
    let started = std::time::Instant::now();
    match folder_walk(root).run(&mut DirLister, cancel, None, &mut || started.elapsed()) {
        Step::Done(size) => Some(size),
        Step::Yield | Step::Cancelled => None,
    }
}

/// 資料夾樹內是否含重新解析點；找到第一個就停止。
pub fn reparse_in_tree(root: &str) -> Result<Option<String>, String> {
    let mut pending = vec![root.to_string()];
    while let Some(dir) = pending.pop() {
        let Some(a) = attributes(&dir) else { return Err(trf!("無法讀取：{dir}（{}）", "Couldn't read: {dir} ({})", "読み取れませんでした：{dir}（{}）", last_error_text())) };
        if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && is_link_path(&dir) {
            return Ok(Some(dir));
        }
        let mut f = match Finder::open(&dir) {
            Ok(Some(f)) => f,
            Ok(None) => continue,
            Err(code) => return Err(trf!("無法列舉：{dir}（{}）", "Couldn't list: {dir} ({})", "一覧を取得できませんでした：{dir}（{}）", error_text(code))),
        };
        loop {
            match f.next() {
                Next::End => break,
                Next::Error(code) => return Err(trf!("無法列舉：{dir}（{}）", "Couldn't list: {dir} ({})", "一覧を取得できませんでした：{dir}（{}）", error_text(code))),
                Next::Item => {}
            }
            if f.is_dots() {
                continue;
            }
            let a = f.attrs();
            let child = paths::join(&dir, &f.name());
            if f.is_link() {
                return Ok(Some(child));
            }
            if a & FILE_ATTRIBUTE_DIRECTORY != 0 {
                pending.push(child);
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_desktop_is_merged_into_own_desktop() {
        let base = std::env::temp_dir().join(format!("stillfeather-merge-{}", std::process::id()));
        let (own, public) = (base.join("own"), base.join("public"));
        std::fs::create_dir_all(own.join("資料夾")).unwrap();
        std::fs::create_dir_all(public.join("共用資料夾")).unwrap();
        std::fs::write(own.join("a.txt"), "x").unwrap();
        std::fs::write(public.join("b.lnk"), "x").unwrap();
        let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let _ = PUBLIC_DESKTOP.set((text(&own), text(&public)));

        let cancel = AtomicBool::new(false);
        let list = |dir: &std::path::Path| read_dir(&text(dir), false, 0, false, true, &cancel).ok().unwrap().entries;
        let merged = list(&own);
        let names: Vec<&str> = merged.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["共用資料夾", "資料夾", "a.txt", "b.lnk"]);
        // 每一項記著自己所在的資料夾，完整路徑指向真正的檔案
        assert!(merged.iter().all(|e| std::path::Path::new(&e.full_path()).exists()));
        // 其他資料夾照舊
        assert_eq!(list(&public).len(), 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn names_for_naming_a_folder() {
        let base = std::env::temp_dir().join(format!("stillfeather-names-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let dir = base.to_string_lossy().into_owned();
        let read = |limit| {
            let cancel = AtomicBool::new(false);
            let c = content_names(&dir, limit, Instant::now() + std::time::Duration::from_secs(5), &cancel).unwrap();
            (c.names.len(), c.are_dirs, c.more)
        };
        assert_eq!(read(2), (0, false, false));
        // 沒有檔案時用子資料夾名稱；超過上限要說「超過」
        for sub in ["甲1", "甲2", "甲3"] {
            std::fs::create_dir_all(base.join(sub)).unwrap();
        }
        assert_eq!(read(2), (2, true, true));
        assert_eq!(read(3), (3, true, false));
        // 有檔案就只看檔案，子資料夾沒收完不算
        std::fs::write(base.join("a.txt"), "x").unwrap();
        std::fs::write(base.join("desktop.ini"), "x").unwrap();
        assert_eq!(read(2), (1, false, false));
        let _ = std::fs::remove_dir_all(&base);
    }
}
