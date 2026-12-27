//! 檔案識別碼（本機的 NTFS、ReFS）：設了狀態的項目記下它，在別的程式改名、搬走（同一顆磁碟）時找得回來。
//! 會讀磁碟，只在背景執行緒呼叫。只用開資料夾、看屬性的權限，不需要系統管理員。

use super::sys::*;
use super::util::wide;
use feather_core::paths;
use feather_core::status::{self, FileKey};

const FILE_READ_ATTRIBUTES: u32 = 0x80;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// 捷徑連結、雲端檔案看它本身，不跟過去、不下載
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_FLAG_OPEN_NO_RECALL: u32 = 0x0010_0000;
const OPEN_FLAGS: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
/// 存檔的程式常先把原檔改名、再換上新檔：原處沒有時等一下再確認
const SETTLE_MS: u64 = 1500;

/// 要查的項目：路徑與上次記下的識別碼
pub struct Check {
    pub path: String,
    pub file: Option<FileKey>,
}

#[derive(Debug, PartialEq)]
pub enum Found {
    /// 還在原處：記下（換過的）識別碼
    Key(String, FileKey),
    /// 原處沒有了，在同一顆磁碟的另一個位置找到它
    Moved(String, String),
}

/// 查每一個項目。還在原處的以原處為準；原處沒有、記過識別碼的才用識別碼找
pub fn check(checks: Vec<Check>) -> Vec<Found> {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for c in checks {
        if !local(&c.path) {
            continue;
        }
        if exists(&c.path) {
            refresh_key(&c, &mut found);
        } else if c.file.is_some() {
            missing.push(c);
        }
    }
    if missing.is_empty() {
        return found;
    }
    std::thread::sleep(std::time::Duration::from_millis(SETTLE_MS));
    let mut volumes = Volumes::default();
    for c in missing {
        if exists(&c.path) {
            refresh_key(&c, &mut found);
            continue;
        }
        let Some(to) = c.file.and_then(|key| volumes.locate(&c.path, key)) else { continue };
        // 在資源回收筒裡是刪掉了；暫存名稱是別的程式存檔到一半
        let deleted = status::in_recycle_bin(&to);
        let temporary = status::looks_temporary(&to) && !status::looks_temporary(&c.path);
        if !deleted && !temporary && !paths::same_path(&to, &c.path) && !exists(&c.path) {
            found.push(Found::Moved(c.path, to));
        }
    }
    found
}

/// 本機磁碟上的路徑（磁碟代號可能暫時不在：隨身碟換了代號）
fn local(path: &str) -> bool {
    if paths::is_unc(path) {
        return false;
    }
    let Some(root) = paths::drive_root(path) else { return false };
    !matches!(unsafe { GetDriveTypeW(wide(&root).as_ptr()) }, DRIVE_REMOTE | DRIVE_CDROM)
}

fn exists(path: &str) -> bool {
    unsafe { GetFileAttributesW(wide(&paths::to_long_path(path)).as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

fn refresh_key(c: &Check, found: &mut Vec<Found>) {
    if let Some(key) = key_of(&c.path).filter(|k| c.file != Some(*k)) {
        found.push(Found::Key(c.path.clone(), key));
    }
}

/// 關掉時自動 CloseHandle
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open(path: &str) -> Option<Handle> {
    let w = wide(&paths::to_long_path(path));
    let h = unsafe { CreateFileW(w.as_ptr(), FILE_READ_ATTRIBUTES, FILE_SHARE_ALL, std::ptr::null(), OPEN_EXISTING, OPEN_FLAGS, 0) };
    (h != INVALID_HANDLE_VALUE).then_some(Handle(h))
}

/// 這個檔案所在的磁碟是 ReFS（true）、NTFS（false）；其他檔案系統（FAT、exFAT）沒有固定的識別碼
fn refs_volume(h: &Handle) -> Option<bool> {
    let mut name = [0u16; 32];
    let ok = unsafe { GetVolumeInformationByHandleW(h.0, std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32) };
    if ok == 0 {
        return None;
    }
    let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    match String::from_utf16_lossy(&name[..end]).as_str() {
        "NTFS" => Some(false),
        "ReFS" => Some(true),
        _ => None,
    }
}

fn info(h: &Handle) -> Option<FileKey> {
    let mut info = FILE_ID_INFO { volume: 0, id: [0; 16] };
    let size = std::mem::size_of::<FILE_ID_INFO>() as u32;
    let ok = unsafe { GetFileInformationByHandleEx(h.0, FILE_ID_INFO_CLASS, &mut info as *mut FILE_ID_INFO as *mut _, size) };
    (ok != 0).then(|| FileKey { volume: info.volume, id: u128::from_le_bytes(info.id) })
}

/// 這個路徑現在的識別碼（不是 NTFS、ReFS 時是 None）
pub fn key_of(path: &str) -> Option<FileKey> {
    let h = open(path)?;
    refs_volume(&h)?;
    info(&h)
}

/// `GetFinalPathNameByHandleW` 的路徑
fn final_path(h: &Handle) -> Option<String> {
    let mut buf = vec![0u16; 520];
    loop {
        let n = unsafe { GetFinalPathNameByHandleW(h.0, buf.as_mut_ptr(), buf.len() as u32, 0) } as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            return Some(status::plain_final_path(&String::from_utf16_lossy(&buf[..n])));
        }
        buf.resize(n + 1, 0);
    }
}

/// 打開過的磁碟（根目錄的控制代碼當 `OpenFileById` 的提示）
struct Volume {
    root: Handle,
    serial: u64,
    refs: bool,
}

impl Volume {
    fn open(root: &str) -> Option<Volume> {
        let root = open(root)?;
        let refs = refs_volume(&root)?;
        let serial = info(&root)?.volume;
        Some(Volume { root, serial, refs })
    }

    fn locate(&self, id: u128) -> Option<String> {
        let desc = FILE_ID_DESCRIPTOR { size: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32, kind: if self.refs { 2 } else { 0 }, id: id.to_le_bytes() };
        let h = unsafe { OpenFileById(self.root.0, &desc, FILE_READ_ATTRIBUTES, FILE_SHARE_ALL, std::ptr::null(), FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT) };
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        final_path(&Handle(h))
    }
}

#[derive(Default)]
pub struct Volumes {
    /// 打開過的：磁碟根目錄 → 磁碟
    opened: Vec<(String, Option<Volume>)>,
    /// 本機磁碟都打開過了
    all: bool,
}

impl Volumes {
    fn add(&mut self, root: &str) {
        if !self.opened.iter().any(|(r, _)| paths::same_path(r, root)) {
            self.opened.push((root.to_string(), Volume::open(root)));
        }
    }

    fn with_serial(&self, serial: u64) -> Option<&Volume> {
        self.opened.iter().filter_map(|(_, v)| v.as_ref()).find(|v| v.serial == serial)
    }

    /// 在那顆磁碟上用識別碼找。原本的磁碟代號優先（其他磁碟可能在休眠，不必叫醒）
    pub fn locate(&mut self, old: &str, key: FileKey) -> Option<String> {
        if let Some(root) = paths::drive_root(old) {
            self.add(&root);
        }
        if self.with_serial(key.volume).is_none() && !self.all {
            self.all = true;
            for root in local_drives() {
                self.add(&root);
            }
        }
        self.with_serial(key.volume)?.locate(key.id)
    }
}

/// 本機的固定磁碟、隨身碟、RAM 磁碟
fn local_drives() -> Vec<String> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    buf[..n.min(buf.len())]
        .split(|c| *c == 0)
        .filter(|p| !p.is_empty())
        .map(String::from_utf16_lossy)
        .filter(|root| matches!(unsafe { GetDriveTypeW(wide(root).as_ptr()) }, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK))
        .collect()
}
