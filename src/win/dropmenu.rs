//! 右鍵拖曳放開時的選單：複製到這裡、移動到這裡、建立捷徑到這裡，加上安裝的程式加的項目
//! （7-Zip、WinRAR、Bandizip 的「解壓縮到這裡」等）。那些程式是 Windows 的「拖放處理常式」：登錄在 HKCR\Directory（磁碟是 Drive）與 Folder 的
//! shellex\DragDropHandlers；建立後交給它目的地資料夾與拖曳的資料（IShellExtInit），
//! 再讓它把項目加進選單（IContextMenu）。和檔案總管的做法相同，選單由 Stillfeather 畫（shellmenu.rs）。

use super::shellmenu::{self, Cmd, DropPick, Pidl, ShellMenu};
use super::sys::*;
use super::theme::glyph;
use super::util::*;
use feather_core::dropext;
use std::ffi::c_void;

const IID_ISHELLEXTINIT: GUID = GUID::from_u128(0x000214E8_0000_0000_C000_000000000046);
const IID_ICONTEXTMENU: GUID = GUID::from_u128(0x000214E4_0000_0000_C000_000000000046);

const COPY_ID: u16 = 1;
const MOVE_ID: u16 = 2;
const LINK_ID: u16 = 3;
const CANCEL_ID: u16 = 4;

/// 右鍵拖曳的選單裡選了什麼
pub enum Choice {
    Copy,
    Move,
    Link,
    /// 其他程式加的項目（已經在這裡執行了）
    Ran(Result<(), String>),
    Cancel,
}

/// 顯示右鍵拖曳的選單，等使用者選。`allowed`：拖曳來源接受的效果；`same`：放回原本的資料夾
/// （沒有「移動到這裡」）；`default`：用左鍵拖放時會做的事（粗體）。
pub fn choose(owner: HWND, folder: &str, data: *mut c_void, allowed: u32, same: bool, default: u32, pt: POINT) -> Choice {
    let mut top = Vec::new();
    if allowed & DROPEFFECT_COPY != 0 {
        top.push(Cmd::new(COPY_ID, tr!("複製到這裡(&C)", "&Copy here", "ここにコピー(&C)"), glyph::COPY));
    }
    if allowed & DROPEFFECT_MOVE != 0 && !same {
        top.push(Cmd::new(MOVE_ID, tr!("移動到這裡(&M)", "&Move here", "ここに移動(&M)"), glyph::MOVE_TO));
    }
    if allowed & DROPEFFECT_LINK != 0 {
        top.push(Cmd::new(LINK_ID, tr!("建立捷徑到這裡(&S)", "Create &shortcuts here", "ここにショートカットを作成(&S)"), glyph::LINK));
    }
    let bottom = [Cmd { id: CANCEL_ID, text: tr!("取消", "Cancel", "キャンセル"), enabled: true, glyph: None }];
    let default = [(DROPEFFECT_COPY, COPY_ID), (DROPEFFECT_MOVE, MOVE_ID), (DROPEFFECT_LINK, LINK_ID)].into_iter().find(|d| d.0 == default).map(|d| d.1);
    let handlers = load(folder, data);
    let menus: Vec<&ShellMenu> = handlers.iter().map(|h| &h.menu).collect();
    match shellmenu::drop_popup(owner, &top, &menus, &bottom, default, pt) {
        Some(DropPick::Ours(COPY_ID)) => Choice::Copy,
        Some(DropPick::Ours(MOVE_ID)) => Choice::Move,
        Some(DropPick::Ours(LINK_ID)) => Choice::Link,
        Some(DropPick::Handler(i, cmd)) => Choice::Ran(handlers[i].menu.invoke(owner, cmd, folder, pt)),
        _ => Choice::Cancel,
    }
}

/// Windows（與使用者）停用的 Shell 擴充：檔案總管不會載入它們
const BLOCKED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";

#[repr(C)]
struct ShellExtInitVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    initialize: unsafe extern "system" fn(*mut c_void, *const c_void, *mut c_void, HKEY) -> HRESULT,
}

/// 開著的登錄機碼
pub(super) struct RegKey(HKEY);

impl RegKey {
    pub(super) fn open(root: HKEY, sub: &str) -> Option<RegKey> {
        let sub = wide(sub);
        let mut key: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut key) };
        (rc == 0).then_some(RegKey(key))
    }

    /// 子機碼的名稱
    pub(super) fn subkeys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for index in 0..256 {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let rc = unsafe { RegEnumKeyExW(self.0, index, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
            if rc != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..(len as usize).min(name.len())]));
        }
        out
    }

    /// 子機碼 `sub` 的預設值
    pub(super) fn default_value(&self, sub: &str) -> Option<String> {
        let sub = wide(sub);
        let mut buf = [0u16; 128];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let rc = unsafe { RegGetValueW(self.0, sub.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
        (rc == 0).then(|| from_wide(&buf))
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

/// 一個處理常式。欄位順序就是釋放順序：先放掉它的物件，再關登錄機碼（初始化時交給了它）
struct Handler {
    menu: ShellMenu,
    _key: RegKey,
}

/// 目的地 `folder`、拖曳資料 `data` 的拖放處理常式（已經初始化、可以加選單項目的）
fn load(folder: &str, data: *mut c_void) -> Vec<Handler> {
    let Some(pidl) = Pidl::parse(folder) else { return Vec::new() };
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for class in dropext::classes(folder) {
        for clsid in registered(class) {
            if seen.contains(&clsid) || blocked(clsid) {
                continue;
            }
            seen.push(clsid);
            if let Some(h) = create(class, clsid, &pidl, data) {
                out.push(h);
            }
        }
    }
    out
}

/// 某個類別登錄的拖放處理常式
fn registered(class: &str) -> Vec<u128> {
    let Some(key) = RegKey::open(HKEY_CLASSES_ROOT, &format!(r"{class}\shellex\DragDropHandlers")) else { return Vec::new() };
    key.subkeys().iter().filter_map(|name| dropext::handler_clsid(name, key.default_value(name).as_deref())).collect()
}

fn blocked(clsid: u128) -> bool {
    let key = wide(BLOCKED);
    let name = wide(&dropext::format_clsid(clsid));
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().any(|root| unsafe {
        RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0
    })
}

/// 建立並初始化一個處理常式；任何一步失敗（檔案類型不合、程式已經移除…）就略過它
fn create(class: &str, clsid: u128, folder: &Pidl, data: *mut c_void) -> Option<Handler> {
    let clsid = GUID::from_u128(clsid);
    let key = RegKey::open(HKEY_CLASSES_ROOT, class)?;
    unsafe {
        let mut init: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&clsid, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELLEXTINIT, &mut init) < 0 || init.is_null() {
            return None;
        }
        let vt = shellmenu::vtbl::<ShellExtInitVtbl>(init);
        let mut cm: *mut c_void = std::ptr::null_mut();
        if (vt.initialize)(init, folder.0, data, key.0) >= 0 && (vt.query_interface)(init, &IID_ICONTEXTMENU, &mut cm) < 0 {
            cm = std::ptr::null_mut();
        }
        (vt.release)(init);
        (!cm.is_null()).then(|| Handler { menu: ShellMenu::wrap(cm), _key: key })
    }
}
