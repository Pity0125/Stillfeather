//! 檔案「正在使用中」時說出是哪個程式。Windows 自己的訊息只說「檔案在另一個程式中開啟」，不說是哪個程式，
//! 看起來什麼都沒開時就不知道要關什麼。這裡用 Windows 內建的 Restart Manager（rstrtmgr.dll 的 RmStartSession、
//! RmRegisterResources、RmGetList；PowerToys 的 File Locksmith 也是用它）找出開著檔案的程式，
//! 由 App::resolve_in_use（app/fileactions.rs）顯示在對話方塊裡：勾選要結束的程式、切換到那個程式、略過、重試。
//!
//! 先找出「真的被鎖住」的檔案：用刪除權限、允許別人讀寫刪除的方式開一次，失敗而且是共用違規
//! （ERROR_SHARING_VIOLATION）才算。開著檔案、但允許刪除的程式（防毒、索引、很多文字編輯器）不擋操作，不列出來，
//! 免得什麼都要問。資料夾要掃描裡面的檔案：最多 [`SCAN_LIMIT`] 個、[`SCAN_BUDGET_MS`] 毫秒（同 File Locksmith 設上限；
//! 選取很多項目時也以這個時間為限）。
//! 只檢查本機磁碟上的項目（網路上的開檔可能要等很久，Restart Manager 也看不到別台電腦的程式）。

use super::fs;
use super::sys::*;
use super::util::*;
use feather_core::paths;
use std::ffi::c_void;
use std::time::{Duration, Instant};

/// 資料夾裡最多檢查幾個檔案
pub const SCAN_LIMIT: usize = 600;
/// 最多花多少時間檢查（介面執行緒上做，不能讓視窗停太久）
pub const SCAN_BUDGET_MS: u64 = 300;

const ERROR_SHARING_VIOLATION: u32 = 32;
const ERROR_MORE_DATA: u32 = 234;
const DELETE: u32 = 0x0001_0000;
const FILE_SHARE_ALL: u32 = 0x7;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const GW_OWNER: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
struct RmUniqueProcess {
    pid: u32,
    start: FILETIME,
}

/// RM_PROCESS_INFO（668 位元組）
#[repr(C)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    app_name: [u16; 256],
    service_name: [u16; 64],
    app_type: i32,
    app_status: u32,
    session: u32,
    restartable: BOOL,
}

#[cfg_attr(windows, link(name = "rstrtmgr", kind = "raw-dylib"))]
extern "system" {
    fn RmStartSession(session: *mut u32, flags: u32, key: *mut u16) -> u32;
    fn RmEndSession(session: u32) -> u32;
    fn RmRegisterResources(session: u32, files: u32, names: *const *const u16, apps: u32, processes: *const RmUniqueProcess, services: u32, service_names: *const *const u16) -> u32;
    fn RmGetList(session: u32, needed: *mut u32, count: *mut u32, info: *mut RmProcessInfo, reasons: *mut u32) -> u32;
    fn RmShutdown(session: u32, flags: u32, callback: *const c_void) -> u32;
}

#[cfg_attr(windows, link(name = "user32", kind = "raw-dylib"))]
extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(HWND, LPARAM) -> BOOL, param: LPARAM) -> BOOL;
    fn GetWindow(hwnd: HWND, cmd: u32) -> HWND;
}

/// 開著檔案的程式是哪一種（RM_APP_TYPE）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 有視窗的程式
    App,
    /// 主控台程式（命令提示字元、PowerShell…）
    Console,
    /// Windows 服務
    Service,
    /// Windows 檔案總管
    Explorer,
    /// 系統的重要程序：不能結束
    Critical,
    Other,
}

/// 開著檔案的一個程式。同名的程序（例如好幾個「Microsoft Edge WebView2」）併成一筆，`count` 是有幾個。
#[derive(Clone)]
pub struct Locker {
    /// Windows 說的程式名稱（例如「Microsoft Word」）
    pub name: String,
    pub kind: Kind,
    /// 同名的程序有幾個
    pub count: usize,
    /// 程式的主視窗（找得到時）：「切換到那個程式」用
    pub window: HWND,
    /// 是 Stillfeather 自己（例如快速預覽或它的工作程式還開著那個檔案）
    pub ours: bool,
    /// 這些程序（程序代號與開始時間：程序結束後代號可能被別的程式用，加上開始時間才不會關錯）
    processes: Vec<RmUniqueProcess>,
}

impl Locker {
    /// 可以請它結束（服務、檔案總管、系統程序不行）
    pub fn can_end(&self) -> bool {
        matches!(self.kind, Kind::App | Kind::Console | Kind::Other) && !self.ours
    }
}

/// 這個檔案（或資料夾）是不是被別的程式開著、不允許刪除或搬移
fn is_locked(path: &str) -> bool {
    let w = wide(&paths::to_long_path(path));
    let h = unsafe { CreateFileW(w.as_ptr(), DELETE, FILE_SHARE_ALL, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, 0) };
    if h == INVALID_HANDLE_VALUE {
        return unsafe { GetLastError() } == ERROR_SHARING_VIOLATION;
    }
    unsafe {
        CloseHandle(h);
    }
    false
}

/// `items` 裡被鎖住的檔案（資料夾掃描裡面的檔案，不跟著連結走）。第二個值：檢查到上限或時間用完，沒有檢查完。
pub fn locked_files(items: &[String]) -> (Vec<String>, bool) {
    let started = Instant::now();
    let budget = Duration::from_millis(SCAN_BUDGET_MS);
    let mut locked = Vec::new();
    let mut checked = 0usize;
    let mut stack: Vec<String> = Vec::new();
    for item in items.iter().filter(|p| fs::on_local_drive(p)) {
        // 選了上萬個項目時也不能讓視窗停太久（沒檢查到的照 Windows 自己的訊息）
        if started.elapsed() > budget {
            return (locked, true);
        }
        if fs::is_dir(item) && !fs::is_link_path(item) {
            stack.push(item.clone());
        } else {
            checked += 1;
            if is_locked(item) {
                locked.push(item.clone());
            }
        }
    }
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(paths::to_long_path(&dir)) else { continue };
        for e in read.flatten() {
            if checked >= SCAN_LIMIT || started.elapsed() > budget {
                return (locked, true);
            }
            let Ok(kind) = e.file_type() else { continue };
            let path = paths::join(&dir, &e.file_name().to_string_lossy());
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                stack.push(path);
            } else {
                checked += 1;
                if is_locked(&path) {
                    locked.push(path);
                }
            }
        }
    }
    (locked, false)
}

/// 開著這些檔案的程式（Restart Manager）。找不到、或 Restart Manager 不能用時是空的。
pub fn lockers(files: &[String]) -> Vec<Locker> {
    if files.is_empty() {
        return Vec::new();
    }
    let me = std::process::id();
    let mut out: Vec<Locker> = Vec::new();
    unsafe {
        let Some(session) = start(files) else { return out };
        let mut infos: Vec<RmProcessInfo> = Vec::new();
        let mut needed = 0u32;
        let mut reasons = 0u32;
        for _ in 0..4 {
            let mut count = infos.len() as u32;
            let rc = RmGetList(session, &mut needed, &mut count, if infos.is_empty() { std::ptr::null_mut() } else { infos.as_mut_ptr() }, &mut reasons);
            if rc == 0 {
                infos.truncate(count as usize);
                break;
            }
            if rc != ERROR_MORE_DATA {
                infos.clear();
                break;
            }
            // 清單在兩次呼叫之間可能變長：多留一些
            infos = (0..needed + 4).map(|_| std::mem::zeroed()).collect();
        }
        RmEndSession(session);
        let mut seen: Vec<u32> = Vec::new();
        for info in &infos {
            let pid = info.process.pid;
            if seen.contains(&pid) {
                continue;
            }
            seen.push(pid);
            let kind = match info.app_type {
                1 | 2 => Kind::App,
                3 => Kind::Service,
                4 => Kind::Explorer,
                5 => Kind::Console,
                1000 => Kind::Critical,
                _ => Kind::Other,
            };
            let mut name = from_wide(&info.app_name);
            if name.trim().is_empty() {
                name = from_wide(&info.service_name);
            }
            if name.trim().is_empty() {
                name = format!("PID {pid}");
            }
            let ours = pid == me || super::preview::is_worker(pid);
            let window = if ours { 0 } else { main_window(pid) };
            match out.iter_mut().find(|l| l.name == name && l.kind == kind && l.ours == ours) {
                Some(l) => {
                    l.count += 1;
                    l.processes.push(info.process);
                    if l.window == 0 {
                        l.window = window;
                    }
                }
                None => out.push(Locker { name, kind, count: 1, window, ours, processes: vec![info.process] }),
            }
        }
    }
    out
}

unsafe fn start(files: &[String]) -> Option<u32> {
    let mut session = 0u32;
    let mut key = [0u16; 64];
    if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
        return None;
    }
    let names: Vec<Vec<u16>> = files.iter().map(|f| wide(f)).collect();
    let ptrs: Vec<*const u16> = names.iter().map(|n| n.as_ptr()).collect();
    if RmRegisterResources(session, ptrs.len() as u32, ptrs.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) != 0 {
        RmEndSession(session);
        return None;
    }
    Some(session)
}

/// 請這些程式結束（只有選的這幾個；Restart Manager 的正常關閉：像登出時一樣請程式自己關，程式可能先問要不要存檔；
/// 不強制結束）。全部都結束了回傳 true。會等程式關閉，可能要幾秒。
pub fn shut_down(lockers: &[&Locker]) -> bool {
    let processes: Vec<RmUniqueProcess> = lockers.iter().filter(|l| l.can_end()).flat_map(|l| l.processes.iter().copied()).collect();
    if processes.is_empty() {
        return true;
    }
    unsafe {
        let mut session = 0u32;
        let mut key = [0u16; 64];
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return false;
        }
        let rc = if RmRegisterResources(session, 0, std::ptr::null(), processes.len() as u32, processes.as_ptr(), 0, std::ptr::null()) == 0 {
            RmShutdown(session, 0, std::ptr::null())
        } else {
            1
        };
        RmEndSession(session);
        rc == 0
    }
}

struct Find {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn find_window(hwnd: HWND, param: LPARAM) -> BOOL {
    let f = &mut *(param as *mut Find);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == f.pid && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER) == 0 {
        f.found = hwnd;
        return 0;
    }
    1
}

/// 程式的主視窗（看得到、沒有擁有者的最上層視窗）；沒有時是 0
pub fn main_window(pid: u32) -> HWND {
    let mut f = Find { pid, found: 0 };
    unsafe {
        EnumWindows(find_window, &mut f as *mut Find as LPARAM);
    }
    f.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_layout() {
        // 與 Windows SDK 的 RM_UNIQUE_PROCESS、RM_PROCESS_INFO 相同
        assert_eq!(std::mem::size_of::<RmUniqueProcess>(), 12);
        assert_eq!(std::mem::size_of::<RmProcessInfo>(), 668);
    }
}
