//! 讀取、操作別的程式的對話方塊（Microsoft Active Accessibility，螢幕閱讀器用的同一套介面）：
//! 檔案總管的「檔案使用中」對話方塊是 DirectUI 畫的，裡面沒有一般的按鈕視窗，只能透過無障礙物件
//! 讀到文字（檔名）、找到按鈕（重試、略過、取消）與核取方塊（對所有目前項目執行此動作），並按下它們。見 inuse.rs。
//!
//! 只讀名稱、角色、狀態與按下預設動作；任何一步失敗都只是找不到那個項目。需要已初始化 COM 的執行緒。

use super::sys::*;
use std::ffi::c_void;

const IID_IACCESSIBLE: GUID = GUID::from_u128(0x618736E0_3C3D_11CF_810C_00AA00389B71);
const OBJID_CLIENT: u32 = 0xFFFF_FFFC;
const VT_I4: u16 = 3;
const VT_DISPATCH: u16 = 9;
const MAX_DEPTH: usize = 10;
const MAX_ITEMS: usize = 400;

pub const ROLE_STATICTEXT: i32 = 0x29;
pub const ROLE_TEXT: i32 = 0x2A;
pub const ROLE_PUSHBUTTON: i32 = 0x2B;
pub const ROLE_CHECKBUTTON: i32 = 0x2C;
const STATE_CHECKED: u32 = 0x10;
const STATE_UNAVAILABLE: u32 = 0x1;
const STATE_INVISIBLE: u32 = 0x8000;

#[cfg_attr(windows, link(name = "oleacc", kind = "raw-dylib"))]
extern "system" {
    fn AccessibleObjectFromWindow(hwnd: HWND, id: u32, riid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    fn AccessibleChildren(container: *mut c_void, start: i32, count: i32, children: *mut PROPVARIANT, obtained: *mut i32) -> HRESULT;
}

#[cfg_attr(windows, link(name = "oleaut32", kind = "raw-dylib"))]
extern "system" {
    fn SysFreeString(s: *mut u16);
    fn SysStringLen(s: *const u16) -> u32;
}

type Bstr = *mut u16;

/// IAccessible（IDispatch 的 7 格之後）
#[repr(C)]
struct AccVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _dispatch: [usize; 4],
    _get_parent: usize,
    get_child_count: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    _get_child: usize,
    get_name: unsafe extern "system" fn(*mut c_void, PROPVARIANT, *mut Bstr) -> HRESULT,
    _get_value: usize,
    _get_description: usize,
    get_role: unsafe extern "system" fn(*mut c_void, PROPVARIANT, *mut PROPVARIANT) -> HRESULT,
    get_state: unsafe extern "system" fn(*mut c_void, PROPVARIANT, *mut PROPVARIANT) -> HRESULT,
    // get_accHelp、HelpTopic、KeyboardShortcut、Focus、Selection、DefaultAction、accSelect、accLocation、accNavigate、accHitTest
    _help: [usize; 10],
    do_default_action: unsafe extern "system" fn(*mut c_void, PROPVARIANT) -> HRESULT,
}

unsafe fn vtbl(obj: *mut c_void) -> &'static AccVtbl {
    &**(obj as *mut *const AccVtbl)
}

fn child_var(id: i32) -> PROPVARIANT {
    PROPVARIANT { vt: VT_I4, reserved: [0; 3], data: [id as u32 as u64, 0] }
}

/// 一個無障礙物件（自己持有一個參考，用完釋放）
struct Acc(*mut c_void);

impl Clone for Acc {
    fn clone(&self) -> Acc {
        unsafe {
            (vtbl(self.0).add_ref)(self.0);
        }
        Acc(self.0)
    }
}

impl Drop for Acc {
    fn drop(&mut self) {
        unsafe {
            (vtbl(self.0).release)(self.0);
        }
    }
}

/// 對話方塊裡的一個項目
pub struct Item {
    pub role: i32,
    pub name: String,
    state: u32,
    acc: Acc,
    child: i32,
}

impl Item {
    pub fn checked(&self) -> bool {
        self.state & STATE_CHECKED != 0
    }

    /// 看得到、可以按
    pub fn usable(&self) -> bool {
        self.state & (STATE_UNAVAILABLE | STATE_INVISIBLE) == 0
    }

    /// 按下（按鈕）或切換勾選（核取方塊）
    pub fn press(&self) -> bool {
        unsafe { (vtbl(self.acc.0).do_default_action)(self.acc.0, child_var(self.child)) >= 0 }
    }
}

unsafe fn bstr(b: Bstr) -> String {
    if b.is_null() {
        return String::new();
    }
    let len = SysStringLen(b) as usize;
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(b, len));
    SysFreeString(b);
    s
}

unsafe fn describe(acc: &Acc, child: i32) -> (i32, String, u32) {
    let v = vtbl(acc.0);
    let mut name: Bstr = std::ptr::null_mut();
    let name = if (v.get_name)(acc.0, child_var(child), &mut name) >= 0 { bstr(name) } else { String::new() };
    let mut role: PROPVARIANT = std::mem::zeroed();
    let role = if (v.get_role)(acc.0, child_var(child), &mut role) >= 0 && role.vt == VT_I4 { role.data[0] as u32 as i32 } else { 0 };
    let mut state: PROPVARIANT = std::mem::zeroed();
    let state = if (v.get_state)(acc.0, child_var(child), &mut state) >= 0 && state.vt == VT_I4 { state.data[0] as u32 } else { 0 };
    (role, name, state)
}

unsafe fn walk(acc: &Acc, depth: usize, out: &mut Vec<Item>) {
    if depth > MAX_DEPTH || out.len() >= MAX_ITEMS {
        return;
    }
    let mut count = 0i32;
    if (vtbl(acc.0).get_child_count)(acc.0, &mut count) < 0 || count <= 0 {
        return;
    }
    let count = count.min(200);
    let mut children: Vec<PROPVARIANT> = (0..count).map(|_| std::mem::zeroed()).collect();
    let mut got = 0i32;
    if AccessibleChildren(acc.0, 0, count, children.as_mut_ptr(), &mut got) < 0 {
        return;
    }
    for v in children.iter().take(got.max(0) as usize) {
        match v.vt {
            VT_DISPATCH => {
                let disp = v.data[0] as usize as *mut c_void;
                if disp.is_null() {
                    continue;
                }
                let mut child: *mut c_void = std::ptr::null_mut();
                let ok = (vtbl(disp).query_interface)(disp, &IID_IACCESSIBLE, &mut child) >= 0 && !child.is_null();
                (vtbl(disp).release)(disp);
                if ok {
                    let child = Acc(child);
                    let (role, name, state) = describe(&child, 0);
                    out.push(Item { role, name, state, acc: child.clone(), child: 0 });
                    walk(&child, depth + 1, out);
                }
            }
            VT_I4 => {
                let id = v.data[0] as u32 as i32;
                let (role, name, state) = describe(acc, id);
                out.push(Item { role, name, state, acc: acc.clone(), child: id });
            }
            _ => {}
        }
    }
}

/// 視窗裡所有的項目（文字、按鈕、核取方塊…），依無障礙樹的順序
pub fn items(hwnd: HWND) -> Vec<Item> {
    let mut out = Vec::new();
    unsafe {
        let mut obj: *mut c_void = std::ptr::null_mut();
        if AccessibleObjectFromWindow(hwnd, OBJID_CLIENT, &IID_IACCESSIBLE, &mut obj) < 0 || obj.is_null() {
            return out;
        }
        let root = Acc(obj);
        walk(&root, 0, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtable_slots() {
        use std::mem::{offset_of, size_of};
        let slot = size_of::<usize>();
        assert_eq!(offset_of!(AccVtbl, get_child_count), 8 * slot);
        assert_eq!(offset_of!(AccVtbl, get_name), 10 * slot);
        assert_eq!(offset_of!(AccVtbl, get_role), 13 * slot);
        assert_eq!(offset_of!(AccVtbl, get_state), 14 * slot);
        assert_eq!(offset_of!(AccVtbl, do_default_action), 25 * slot);
        assert_eq!(size_of::<PROPVARIANT>(), 24);
    }
}
