//! 資料夾空白處右鍵選單的「站台」（site）：讓 Windows 的「新增 ▸」建好項目後能叫 Stillfeather 選取並重新命名。
//!
//! 檔案總管裡用「新增 ▸ 資料夾」（或文字文件等）建立的項目會馬上進入改名。「新增 ▸」的處理程式透過
//! `IObjectWithSite::SetSite` 拿到站台，以 `IServiceProvider::QueryService` 要 `INewMenuClient`：
//! `IncludeItems` 問要列出哪些項目，建好後以 `SelectAndEditItem` 給新項目的完整識別碼與旗標（改名或只選取）。
//! Stillfeather 的清單不是 Windows 的資料夾檢視，沒有站台時「新增 ▸」只會建立項目，不會進入改名。
//!
//! 這裡提供一個只做這件事的小物件：`IServiceProvider`（不管要哪一個服務，要的介面有就回答，同
//! [`super::shellwin`]）、`INewMenuClient`，以及 `IShellView`（有些處理程式改呼叫 `IShellView::SelectItem`）。
//! 拿到的項目以 [`WM_APP_BEGIN_RENAME`](super::app::WM_APP_BEGIN_RENAME) 交給主視窗（清單可能還沒有它：
//! 主視窗會補上）。Windows 要過哪些介面都記在 trace.log。
//! 呼叫在建立選單的那條執行緒（右鍵選單的背景執行緒，見 shellworker.rs），所以結果用 PostMessage 交給主視窗；
//! 物件以參考計數管理，選單釋放時先 `SetSite(null)`。

use super::app::{NewItem, WM_APP_BEGIN_RENAME};
use super::crashlog;
use super::shellwin::{guid_text, QueryFn, RefFn, ServiceProviderVtbl, ShellViewVtbl, IID_IOLE_WINDOW, IID_ISERVICE_PROVIDER, IID_ISHELL_VIEW, SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT};
use super::sys::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) const IID_IOBJECTWITHSITE: GUID = GUID::from_u128(0xFC4801A3_2BA9_11CF_A229_00AA003D7352);
pub(super) const IID_INEWMENUCLIENT: GUID = GUID::from_u128(0xDCB07FDC_3BB5_451C_90BE_966644FED7B0);

/// `IncludeItems` 的回答：檔案（NMCII_ITEMS 1）與資料夾（NMCII_FOLDERS 2）都列出
const NMCII_BOTH: u32 = 0x1 | 0x2;
/// `SelectAndEditItem` 旗標的改名位元（NMCSAEI_EDIT）。0 是只選取；Windows 10 送 3，也是改名
const NMCSAEI_EDIT: u32 = 0x1;

/// IShellView::SelectItem 的旗標：SVSI_EDIT 是 0x3（含 SVSI_SELECT），只看多出來的那一位
const SVSI_EDIT_BIT: u32 = 0x2;

fn same(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

#[repr(C)]
struct Site {
    /// 第一個指標是 IServiceProvider（也是 IUnknown 的身分）
    sp: *const ServiceProviderVtbl,
    /// 第二個是 IShellView（也是 IOleWindow）
    sv: *const ShellViewVtbl,
    /// 第三個是 INewMenuClient
    nmc: *const NewMenuClientVtbl,
    refs: AtomicU32,
    owner: HWND,
    folder: String,
}

/// IShellView 的 this 指標往前一格就是物件開頭
unsafe fn from_sv(this: *mut c_void) -> *mut Site {
    (this as *mut u8).sub(std::mem::size_of::<usize>()) as *mut Site
}

/// INewMenuClient 的 this 指標往前兩格
unsafe fn from_nmc(this: *mut c_void) -> *mut Site {
    (this as *mut u8).sub(2 * std::mem::size_of::<usize>()) as *mut Site
}

unsafe fn query(site: *mut Site, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    *out = std::ptr::null_mut();
    if riid.is_null() {
        return E_POINTER;
    }
    let riid = &*riid;
    let p: *mut c_void = if same(riid, &IID_IUNKNOWN) || same(riid, &IID_ISERVICE_PROVIDER) {
        &mut (*site).sp as *mut _ as *mut c_void
    } else if same(riid, &IID_ISHELL_VIEW) || same(riid, &IID_IOLE_WINDOW) {
        &mut (*site).sv as *mut _ as *mut c_void
    } else if same(riid, &IID_INEWMENUCLIENT) {
        &mut (*site).nmc as *mut _ as *mut c_void
    } else {
        return E_NOINTERFACE;
    };
    add_ref(site);
    *out = p;
    S_OK
}

unsafe fn add_ref(site: *mut Site) -> u32 {
    (*site).refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe fn release(site: *mut Site) -> u32 {
    let left = (*site).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(Box::from_raw(site));
    }
    left
}

// ---- IServiceProvider

unsafe extern "system" fn sp_qi(this: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    query(this as *mut Site, riid, out)
}
unsafe extern "system" fn sp_add_ref(this: *mut c_void) -> u32 {
    add_ref(this as *mut Site)
}
unsafe extern "system" fn sp_release(this: *mut c_void) -> u32 {
    release(this as *mut Site)
}
unsafe extern "system" fn query_service(this: *mut c_void, service: *const GUID, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let hr = query(this as *mut Site, riid, out);
    let answer = if hr == S_OK { "有" } else { "沒有" };
    crashlog::note("右鍵選單：QueryService", &format!("服務 {} 介面 {}：{answer}", guid_text(service), guid_text(riid)));
    hr
}

static SERVICE_PROVIDER_VTBL: ServiceProviderVtbl = ServiceProviderVtbl { query_interface: sp_qi, add_ref: sp_add_ref, release: sp_release, query_service };

// ---- IShellView（IOleWindow 2 + IShellView 11）

unsafe extern "system" fn sv_qi(this: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    query(from_sv(this), riid, out)
}
unsafe extern "system" fn sv_add_ref(this: *mut c_void) -> u32 {
    add_ref(from_sv(this))
}
unsafe extern "system" fn sv_release(this: *mut c_void) -> u32 {
    release(from_sv(this))
}
unsafe extern "system" fn sv_get_window(this: *mut c_void, out: *mut HWND) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    *out = (*from_sv(this)).owner;
    S_OK
}
unsafe extern "system" fn sv_not_impl(_this: *mut c_void) -> HRESULT {
    E_NOTIMPL
}
unsafe extern "system" fn sv_ok(_this: *mut c_void) -> HRESULT {
    S_OK
}
unsafe extern "system" fn sv_create_view_window(_this: *mut c_void, _prev: *mut c_void, _fs: *const c_void, _browser: *mut c_void, _rect: *const c_void, out: *mut HWND) -> HRESULT {
    if !out.is_null() {
        *out = 0;
    }
    E_NOTIMPL
}
unsafe extern "system" fn sv_get_current_info(_this: *mut c_void, out: *mut [u32; 2]) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    *out = [0, 0];
    S_OK
}
unsafe extern "system" fn sv_get_item_object(_this: *mut c_void, _item: u32, _riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

/// 「新增 ▸」建好項目後呼叫：選取它，旗標有 SVSI_EDIT 時進入改名。
unsafe extern "system" fn sv_select_item(this: *mut c_void, child: *const c_void, flags: u32) -> HRESULT {
    let site = from_sv(this);
    if child.is_null() || flags & (SVSI_SELECT | SVSI_FOCUSED | SVSI_ENSUREVISIBLE) == 0 {
        return S_OK;
    }
    let Some(path) = super::shellwin::item_path(&(*site).folder, child) else {
        crashlog::crumb("右鍵選單：SelectItem 取不到新項目的路徑");
        return E_FAIL;
    };
    let edit = flags & SVSI_EDIT_BIT != 0;
    crashlog::crumb(if edit { "右鍵選單：SelectItem 要求改名新項目" } else { "右鍵選單：SelectItem 要求選取項目" });
    post_new_item(site, path, edit, false)
}

static SHELL_VIEW_VTBL: ShellViewVtbl = ShellViewVtbl {
    query_interface: sv_qi,
    add_ref: sv_add_ref,
    release: sv_release,
    get_window: sv_get_window,
    context_sensitive_help: sv_not_impl,
    translate_accelerator: sv_not_impl,
    enable_modeless: sv_ok,
    ui_activate: sv_ok,
    refresh: sv_ok,
    create_view_window: sv_create_view_window,
    destroy_view_window: sv_ok,
    get_current_info: sv_get_current_info,
    add_property_sheet_pages: sv_not_impl,
    save_view_state: sv_ok,
    select_item: sv_select_item,
    get_item_object: sv_get_item_object,
};

// ---- INewMenuClient（IUnknown 3 + IncludeItems、SelectAndEditItem）

#[repr(C)]
struct NewMenuClientVtbl {
    query_interface: QueryFn,
    add_ref: RefFn,
    release: RefFn,
    include_items: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    select_and_edit_item: unsafe extern "system" fn(*mut c_void, *const c_void, u32) -> HRESULT,
}

unsafe extern "system" fn nmc_qi(this: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    query(from_nmc(this), riid, out)
}
unsafe extern "system" fn nmc_add_ref(this: *mut c_void) -> u32 {
    add_ref(from_nmc(this))
}
unsafe extern "system" fn nmc_release(this: *mut c_void) -> u32 {
    release(from_nmc(this))
}

/// 「新增 ▸」要列出哪些項目：檔案和資料夾都要，少了一個選單就少那一類
unsafe extern "system" fn nmc_include_items(_this: *mut c_void, out: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    *out = NMCII_BOTH;
    S_OK
}

/// 「新增 ▸」建好項目後呼叫：`pidl` 是新項目的完整識別碼。可能先要求選取、再要求改名。
unsafe extern "system" fn nmc_select_and_edit_item(this: *mut c_void, pidl: *const c_void, flags: u32) -> HRESULT {
    if pidl.is_null() {
        return E_POINTER;
    }
    let site = from_nmc(this);
    // 只取檔名，接在站台記的資料夾後面：桌面、OneDrive 等位置照識別碼換出來的路徑寫法可能和分頁的不一樣
    let name = super::shellwin::pidl_path(pidl).map(|p| feather_core::paths::file_name(&p).to_string()).filter(|n| !n.is_empty());
    let Some(name) = name else {
        crashlog::note("右鍵選單：SelectAndEditItem", "取不到新項目的名稱");
        return E_FAIL;
    };
    let edit = flags & NMCSAEI_EDIT != 0;
    crashlog::note("右鍵選單：SelectAndEditItem", &format!("旗標 {flags}（{}）", if edit { "改名" } else { "選取" }));
    post_new_item(site, feather_core::paths::join(&(*site).folder, &name), edit, true)
}

/// 交給主視窗選取（`edit` 時改名）。`created`：「新增 ▸」剛建立的，記下來讓 Ctrl+Z 可以刪掉
unsafe fn post_new_item(site: *mut Site, path: String, edit: bool, created: bool) -> HRESULT {
    let msg = Box::into_raw(Box::new(NewItem { tab: None, path, edit, created }));
    if PostMessageW((*site).owner, WM_APP_BEGIN_RENAME, 0, msg as LPARAM) == 0 {
        drop(Box::from_raw(msg));
        return E_FAIL;
    }
    S_OK
}

static NEW_MENU_CLIENT_VTBL: NewMenuClientVtbl = NewMenuClientVtbl {
    query_interface: nmc_qi,
    add_ref: nmc_add_ref,
    release: nmc_release,
    include_items: nmc_include_items,
    select_and_edit_item: nmc_select_and_edit_item,
};

// ---- IObjectWithSite（右鍵選單那一邊）

#[repr(C)]
struct ObjectWithSiteVtbl {
    query_interface: QueryFn,
    add_ref: RefFn,
    release: RefFn,
    set_site: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_site: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

/// 新的站台（參考計數 1；呼叫端用完以 [`release_site`] 釋放）
fn new_site(owner: HWND, folder: &str) -> *mut c_void {
    let site = Box::new(Site { sp: &SERVICE_PROVIDER_VTBL, sv: &SHELL_VIEW_VTBL, nmc: &NEW_MENU_CLIENT_VTBL, refs: AtomicU32::new(1), owner, folder: folder.to_string() });
    Box::into_raw(site) as *mut c_void
}

/// 釋放 [`attach`] 傳回的站台
pub(super) unsafe fn release_site(site: *mut c_void) {
    if !site.is_null() {
        release(site as *mut Site);
    }
}

/// 把站台交給右鍵選單（`cm`：IContextMenu）。選單不支援站台時回傳 null。
/// 傳回的站台由呼叫端保管：選單釋放前呼叫 [`detach`]，再 [`release_site`]。
pub(super) unsafe fn attach(cm: *mut c_void, owner: HWND, folder: &str) -> *mut c_void {
    if cm.is_null() {
        return std::ptr::null_mut();
    }
    let qi = (*(*(cm as *mut *const ObjectWithSiteVtbl))).query_interface;
    let mut ows: *mut c_void = std::ptr::null_mut();
    if qi(cm, &IID_IOBJECTWITHSITE, &mut ows) < 0 || ows.is_null() {
        crashlog::crumb("右鍵選單：選單不接受站台（沒有 IObjectWithSite），「新增 ▸」不會進入改名");
        return std::ptr::null_mut();
    }
    let site = new_site(owner, folder);
    let v = &*(*(ows as *mut *const ObjectWithSiteVtbl));
    let hr = (v.set_site)(ows, site);
    (v.release)(ows);
    if hr < 0 {
        crashlog::note("右鍵選單：SetSite 失敗", &format!("0x{:08X}", hr as u32));
        release_site(site);
        return std::ptr::null_mut();
    }
    site
}

/// 右鍵選單放開站台（`SetSite(null)`），之後才釋放選單與站台
pub(super) unsafe fn detach(cm: *mut c_void) {
    if cm.is_null() {
        return;
    }
    let qi = (*(*(cm as *mut *const ObjectWithSiteVtbl))).query_interface;
    let mut ows: *mut c_void = std::ptr::null_mut();
    if qi(cm, &IID_IOBJECTWITHSITE, &mut ows) < 0 || ows.is_null() {
        return;
    }
    let v = &*(*(ows as *mut *const ObjectWithSiteVtbl));
    (v.set_site)(ows, std::ptr::null_mut());
    (v.release)(ows);
}

// 會連結到 Windows 的函式（PostMessageW 等），只在 Windows 上執行
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn site_interfaces_share_one_identity() {
        unsafe {
            let site = new_site(0, "C:\\");
            let mut sv: *mut c_void = std::ptr::null_mut();
            assert_eq!(query(site as *mut Site, &IID_ISHELL_VIEW, &mut sv), S_OK);
            assert_eq!(from_sv(sv), site as *mut Site);
            let mut unk: *mut c_void = std::ptr::null_mut();
            assert_eq!(sv_qi(sv, &IID_IUNKNOWN, &mut unk), S_OK);
            assert_eq!(unk, site);
            let mut none: *mut c_void = std::ptr::null_mut();
            assert_eq!(sp_qi(site, &IID_IOBJECTWITHSITE, &mut none), E_NOINTERFACE);
            assert!(none.is_null());
            // 1（建立）+ 2（兩次 QueryInterface）
            assert_eq!((*(site as *mut Site)).refs.load(Ordering::Relaxed), 3);
            sv_release(sv);
            sp_release(unk);
            release_site(site);
        }
    }

    #[test]
    fn new_menu_client_reports_new_items() {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
            // 借一個一定存在的檔案換出識別碼；站台只取它的檔名
            let exe = std::env::current_exe().unwrap();
            let name = exe.file_name().unwrap().to_string_lossy().into_owned();
            let wide: Vec<u16> = exe.to_string_lossy().encode_utf16().chain(Some(0)).collect();
            let mut pidl: *mut c_void = std::ptr::null_mut();
            assert_eq!(SHParseDisplayName(wide.as_ptr(), std::ptr::null_mut(), &mut pidl, 0, std::ptr::null_mut()), S_OK);

            let site = new_site(0, "D:\\新增測試");
            let mut nmc: *mut c_void = std::ptr::null_mut();
            assert_eq!(query(site as *mut Site, &IID_INEWMENUCLIENT, &mut nmc), S_OK);
            let vtbl = &**(nmc as *const *const NewMenuClientVtbl);
            // 檔案和資料夾都要，少一個「新增 ▸」就少一半項目
            let mut include = 0u32;
            assert_eq!((vtbl.include_items)(nmc, &mut include), S_OK);
            assert_eq!(include, 3);
            // 0 只選取，1 和 Windows 10 送的 3 是改名。owner 是 0：訊息排到這個執行緒自己的佇列
            for (flags, edit) in [(0, false), (1, true), (3, true)] {
                assert_eq!((vtbl.select_and_edit_item)(nmc, pidl, flags), S_OK);
                let mut msg: MSG = std::mem::zeroed();
                assert_ne!(PeekMessageW(&mut msg, 0, WM_APP_BEGIN_RENAME, WM_APP_BEGIN_RENAME, 1 /* PM_REMOVE */), 0);
                let item = Box::from_raw(msg.lParam as *mut NewItem);
                assert_eq!(item.path, format!("D:\\新增測試\\{name}"));
                assert_eq!((item.edit, item.created), (edit, true));
            }
            (vtbl.release)(nmc);
            release_site(site);
            CoTaskMemFree(pidl);
        }
    }
}
