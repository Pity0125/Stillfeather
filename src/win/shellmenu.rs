//! Windows 的檔案右鍵選單（IContextMenu），讓 Stillfeather 的右鍵選單也有使用者安裝的程式加入的項目：
//! 在終端中開啟、使用 Visual Studio 開啟、Open Git Bash here、7-Zip、傳送到、授與存取權給、
//! 新增 ▸ 等，與檔案總管的「其他選項」選單相同來源。
//!
//! 開啟、剪下、複製、貼上、刪除、重新命名、內容這些 Stillfeather 本來就有的命令，會把 Windows 的同名項目藏起來，
//! 仍由 Stillfeather 處理（行為一致，刪除也走 Stillfeather 的確認對話方塊）。
//!
//! 選單由 Stillfeather 自己畫（popup.rs）：先讓 Windows 與各程式把項目加進一個 HMENU，再讀出文字、圖示、狀態。
//! 哪些程式加了什麼是每次按右鍵時才問 Windows 的，所以之後安裝的程式也會自動出現，不必認識它。
//! 「新增 ▸」「傳送到 ▸」這類子選單是打開時才由 Windows 填入，圖示也可能由擴充程式自己畫，
//! 所以由這裡把 WM_INITMENUPOPUP、WM_DRAWITEM、WM_MEASUREITEM 交給它們（見 `handle_menu_msg`）。

use super::popup::{self, Entry, Mark, Place};
use super::sys::*;
use super::util::*;
use feather_core::paths;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;

pub(super) const IID_ISHELLFOLDER: GUID = GUID::from_u128(0x000214E6_0000_0000_C000_000000000046);
const IID_ICONTEXTMENU: GUID = GUID::from_u128(0x000214E4_0000_0000_C000_000000000046);
const IID_ICONTEXTMENU2: GUID = GUID::from_u128(0x000214F4_0000_0000_C000_000000000046);
const IID_ICONTEXTMENU3: GUID = GUID::from_u128(0xBCFCE0A0_EC17_11D0_8D10_00A0C90F2719);

/// Windows 項目的命令編號範圍（Stillfeather 自己的命令都小於 0x1000）。
const FIRST: u32 = 0x2000;
const LAST: u32 = 0x7FFF;

type QueryInterface = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

#[repr(C)]
struct ComObject {
    vtbl: *const c_void,
}

#[repr(C)]
pub(super) struct ShellFolderVtbl {
    pub query_interface: QueryInterface,
    pub add_ref: usize,
    pub release: Release,
    parse_display_name: usize,
    enum_objects: usize,
    bind_to_object: usize,
    bind_to_storage: usize,
    compare_ids: usize,
    pub create_view_object: unsafe extern "system" fn(*mut c_void, HWND, *const GUID, *mut *mut c_void) -> HRESULT,
    get_attributes_of: usize,
    pub get_ui_object_of: unsafe extern "system" fn(*mut c_void, HWND, u32, *const *const c_void, *const GUID, *mut u32, *mut *mut c_void) -> HRESULT,
    get_display_name_of: usize,
    set_name_of: usize,
}

/// IContextMenu → IContextMenu2 → IContextMenu3 的方法依序排在同一張表；
/// 只呼叫實際取得的介面版本有的方法。
#[repr(C)]
struct ContextMenuVtbl {
    query_interface: QueryInterface,
    add_ref: usize,
    release: Release,
    query_context_menu: unsafe extern "system" fn(*mut c_void, HMENU, u32, u32, u32, u32) -> HRESULT,
    invoke_command: unsafe extern "system" fn(*mut c_void, *const CMINVOKECOMMANDINFOEX) -> HRESULT,
    get_command_string: unsafe extern "system" fn(*mut c_void, usize, u32, *mut u32, *mut u8, u32) -> HRESULT,
    handle_menu_msg: unsafe extern "system" fn(*mut c_void, u32, WPARAM, LPARAM) -> HRESULT,
    handle_menu_msg2: unsafe extern "system" fn(*mut c_void, u32, WPARAM, LPARAM, *mut LRESULT) -> HRESULT,
}

pub(super) unsafe fn vtbl<T>(obj: *mut c_void) -> &'static T {
    &*((*(obj as *mut ComObject)).vtbl as *const T)
}

/// 釋放 COM 物件（null 時略過）。
pub(super) unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        (vtbl::<ContextMenuVtbl>(obj).release)(obj);
    }
}

/// SHParseDisplayName 傳回的項目識別碼，用完以 CoTaskMemFree 釋放。
pub(super) struct Pidl(pub *mut c_void);

impl Pidl {
    pub(super) fn parse(path: &str) -> Option<Pidl> {
        // 手機等裝置上的項目沒有 Windows 認得的路徑，從「本機」一層層找
        if paths::is_device_path(path) {
            return unsafe { super::device::pidl(path) }.map(Pidl);
        }
        // 「網路」列出過的電腦和裝置：用記著的 PIDL，不必再連到它
        if let Some(pidl) = unsafe { super::network::pidl(path) } {
            return Some(Pidl(pidl));
        }
        if paths::is_network_device(path) {
            return None;
        }
        let w = wide(path);
        let mut pidl: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { SHParseDisplayName(w.as_ptr(), std::ptr::null_mut(), &mut pidl, 0, std::ptr::null_mut()) };
        (hr >= 0 && !pidl.is_null()).then_some(Pidl(pidl))
    }
}

impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(self.0) }
    }
}

/// 選單顯示期間要收到選單訊息的 Windows 選單
#[derive(Clone, Copy)]
struct Active {
    /// 它的命令編號範圍
    ids: (u32, u32),
    cm2: *mut c_void,
    cm3: *mut c_void,
}

impl Active {
    fn of(menu: &ShellMenu) -> Active {
        Active { ids: menu.ids.get(), cm2: menu.cm2, cm3: menu.cm3 }
    }

    fn owns(&self, id: u32) -> bool {
        (self.ids.0..self.ids.1).contains(&id)
    }
}

thread_local! {
    /// 正在顯示的 Windows 選單（IContextMenu2、IContextMenu3），供主視窗轉送選單訊息。
    /// 一般的右鍵選單只有一個；右鍵拖曳的選單是每個拖放處理常式一個。
    static ACTIVE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) };
    /// 有好幾個時，各子選單屬於哪一個（ACTIVE 的索引）
    static SUBMENUS: RefCell<Vec<(HMENU, usize)>> = const { RefCell::new(Vec::new()) };
}

pub struct ShellMenu {
    cm: *mut c_void,
    cm2: *mut c_void,
    cm3: *mut c_void,
    /// 資料夾空白處的選單交給 Windows 的站台（「新增 ▸」建好項目後藉它進入改名，見 [`super::menusite`]）
    site: *mut c_void,
    /// 命令編號範圍 [開始, 結束)：好幾個處理常式共用一個選單時各分一段
    ids: Cell<(u32, u32)>,
    /// 選到 Windows 項目時，選單要留到執行命令之後才銷毀（部分擴充程式執行時還會查詢它）。
    menu: Cell<HMENU>,
}

impl Drop for ShellMenu {
    fn drop(&mut self) {
        unsafe {
            if self.menu.get() != 0 {
                DestroyMenu(self.menu.get());
            }
            if !self.site.is_null() {
                super::menusite::detach(self.cm);
                super::menusite::release_site(self.site);
            }
            release(self.cm3);
            release(self.cm2);
            release(self.cm);
        }
    }
}

impl ShellMenu {
    pub(super) fn wrap(cm: *mut c_void) -> ShellMenu {
        let mut cm2: *mut c_void = std::ptr::null_mut();
        let mut cm3: *mut c_void = std::ptr::null_mut();
        unsafe {
            let qi = vtbl::<ContextMenuVtbl>(cm).query_interface;
            if qi(cm, &IID_ICONTEXTMENU3, &mut cm3) < 0 {
                cm3 = std::ptr::null_mut();
            }
            if qi(cm, &IID_ICONTEXTMENU2, &mut cm2) < 0 {
                cm2 = std::ptr::null_mut();
            }
        }
        ShellMenu { cm, cm2, cm3, site: std::ptr::null_mut(), ids: Cell::new((FIRST, LAST + 1)), menu: Cell::new(0) }
    }

    /// 選取項目的選單。項目必須在同一個資料夾（搜尋結果跨資料夾時回傳 None，只顯示 Stillfeather 自己的項目）。
    pub fn for_items(owner: HWND, items: &[String]) -> Option<ShellMenu> {
        let cm = unsafe { ui_object(owner, items, &IID_ICONTEXTMENU)? };
        Some(ShellMenu::wrap(cm))
    }

    /// 資料夾空白處的選單（貼上捷徑、新增 ▸、在終端中開啟、Git 等）。
    pub fn for_background(owner: HWND, folder: &str) -> Option<ShellMenu> {
        let pidl = Pidl::parse(folder)?;
        unsafe {
            let mut sf: *mut c_void = std::ptr::null_mut();
            if SHBindToObject(std::ptr::null_mut(), pidl.0, std::ptr::null_mut(), &IID_ISHELLFOLDER, &mut sf) < 0 || sf.is_null() {
                return None;
            }
            let mut cm: *mut c_void = std::ptr::null_mut();
            let hr = (vtbl::<ShellFolderVtbl>(sf).create_view_object)(sf, owner, &IID_ICONTEXTMENU, &mut cm);
            release(sf);
            if hr < 0 || cm.is_null() {
                return None;
            }
            let mut menu = ShellMenu::wrap(cm);
            // 在填入選單之前交給它：Windows 在 QueryContextMenu 時載入「新增 ▸」等處理程式，並把站台轉給它們
            menu.site = super::menusite::attach(cm, owner, folder);
            Some(menu)
        }
    }

    /// Windows 項目的標準動詞（open、delete、properties…）；擴充程式的項目常常沒有。
    fn verb(&self, cmd: u32) -> Option<String> {
        let (first, end) = self.ids.get();
        if !(first..end).contains(&cmd) {
            return None;
        }
        let mut buf = [0u16; 128];
        let hr = unsafe {
            (vtbl::<ContextMenuVtbl>(self.cm).get_command_string)(
                self.cm,
                (cmd - first) as usize,
                GCS_VERBW,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut u8,
                buf.len() as u32,
            )
        };
        if hr < 0 {
            return None;
        }
        let v = from_wide(&buf);
        (!v.is_empty()).then(|| v.to_ascii_lowercase())
    }

    /// 執行使用者選的 Windows 項目。`directory` 是目前資料夾（例如「在終端中開啟」的起始位置）。
    pub fn invoke(&self, owner: HWND, cmd: u32, directory: &str, pt: POINT) -> Result<(), String> {
        let dir = wide(directory);
        let offset = (cmd - self.ids.get().0) as usize;
        let mut info: CMINVOKECOMMANDINFOEX = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32;
        info.fMask = CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE;
        if key_down(VK_SHIFT) {
            info.fMask |= CMIC_MASK_SHIFT_DOWN;
        }
        if key_down(VK_CONTROL) {
            info.fMask |= CMIC_MASK_CONTROL_DOWN;
        }
        info.hwnd = owner;
        // MAKEINTRESOURCE：以「相對於第一個命令的位移」指定命令
        info.lpVerb = offset as *const u8;
        info.lpVerbW = offset as *const u16;
        if !directory.is_empty() && !paths::is_device_path(directory) {
            info.lpDirectoryW = dir.as_ptr();
        }
        info.nShow = SW_SHOWNORMAL;
        info.ptInvoke = pt;
        let hr = unsafe { (vtbl::<ContextMenuVtbl>(self.cm).invoke_command)(self.cm, &info) };
        // 使用者在 Windows 自己的對話方塊按取消（ERROR_CANCELLED）不算錯誤
        if hr >= 0 || hr as u32 == 0x800704C7 {
            Ok(())
        } else {
            Err(trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", hr as u32))
        }
    }
}

/// 同一個資料夾中的項目的 Shell 物件（右鍵選單、拖曳資料、拖放目標…）。
/// 項目不在同一個資料夾時回傳 None。
pub(super) unsafe fn ui_object(owner: HWND, items: &[String], iid: &GUID) -> Option<*mut c_void> {
    let first = items.first()?;
    let parent = paths::parent(first).unwrap_or_default();
    if items.iter().any(|p| !paths::same_path(&paths::parent(p).unwrap_or_default(), &parent)) {
        return None;
    }
    let pidls: Vec<Pidl> = items.iter().map(|p| Pidl::parse(p)).collect::<Option<_>>()?;
    // 每個項目都以 SHBindToParent 取得「在父資料夾內的相對識別碼」；父資料夾用第一個的。
    let mut folder: *mut c_void = std::ptr::null_mut();
    let mut children: Vec<*const c_void> = Vec::with_capacity(pidls.len());
    for (i, pidl) in pidls.iter().enumerate() {
        let mut sf: *mut c_void = std::ptr::null_mut();
        let mut child: *const c_void = std::ptr::null();
        if SHBindToParent(pidl.0, &IID_ISHELLFOLDER, &mut sf, &mut child) < 0 || sf.is_null() {
            release(folder);
            return None;
        }
        if i == 0 {
            folder = sf;
        } else {
            release(sf);
        }
        children.push(child);
    }
    let mut obj: *mut c_void = std::ptr::null_mut();
    let hr = (vtbl::<ShellFolderVtbl>(folder).get_ui_object_of)(folder, owner, children.len() as u32, children.as_ptr(), iid, std::ptr::null_mut(), &mut obj);
    release(folder);
    drop(pidls);
    (hr >= 0 && !obj.is_null()).then_some(obj)
}

/// 選單顯示期間，把選單訊息交給 Windows（與其他程式）的處理程式。主視窗收到的也轉過來（有的程式會自己送）。
pub fn handle_menu_msg(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let (targets, owner) = targets(msg, wparam, lparam);
    let mut answer = None;
    for a in targets {
        if let Some(r) = unsafe { forward(&a, msg, wparam, lparam) } {
            answer = Some(r);
            // 選單打開的通知交給每一個，其他的訊息有人處理就好
            if msg != WM_INITMENUPOPUP {
                break;
            }
        }
    }
    // 子選單打開時才填入的內容（裡面可能還有子選單）也是同一個處理常式的
    if let (WM_INITMENUPOPUP, Some(i)) = (msg, owner) {
        unsafe { remember_submenus(wparam as HMENU, i) };
    }
    answer
}

/// 這則選單訊息要交給哪些 Windows 選單；第二個值是（有好幾個時）它屬於哪一個
fn targets(msg: u32, wparam: WPARAM, lparam: LPARAM) -> (Vec<Active>, Option<usize>) {
    // 先抄出來：處理常式執行時可能又送選單訊息進來
    let all = ACTIVE.with(|a| a.borrow().clone());
    if all.len() <= 1 {
        return (all, None);
    }
    let by_id = |id: u32| all.iter().position(|a| a.owns(id));
    let owner = match msg {
        WM_INITMENUPOPUP => SUBMENUS.with(|s| s.borrow().iter().find(|m| m.0 == wparam as HMENU).map(|m| m.1)),
        WM_MEASUREITEM if lparam != 0 => by_id(unsafe { (*(lparam as *const MEASUREITEMSTRUCT)).itemID }),
        WM_DRAWITEM if lparam != 0 => by_id(unsafe { (*(lparam as *const DRAWITEMSTRUCT)).itemID }),
        _ => None,
    };
    match owner.and_then(|i| all.get(i).map(|a| (i, *a))) {
        Some((i, a)) => (vec![a], Some(i)),
        None => (all, None),
    }
}

unsafe fn forward(a: &Active, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !a.cm3.is_null() {
        let mut result: LRESULT = 0;
        if (vtbl::<ContextMenuVtbl>(a.cm3).handle_menu_msg2)(a.cm3, msg, wparam, lparam, &mut result) >= 0 {
            return Some(result);
        }
    }
    if !a.cm2.is_null() && msg != WM_MENUCHAR && (vtbl::<ContextMenuVtbl>(a.cm2).handle_menu_msg)(a.cm2, msg, wparam, lparam) >= 0 {
        return Some(if msg == WM_INITMENUPOPUP { 0 } else { 1 });
    }
    None
}

/// 選單裡的子選單
unsafe fn submenus(menu: HMENU) -> Vec<HMENU> {
    (0..GetMenuItemCount(menu)).map(|pos| item_info(menu, pos).0.hSubMenu).filter(|m| *m != 0).collect()
}

unsafe fn remember_submenus(menu: HMENU, owner: usize) {
    for sub in submenus(menu) {
        SUBMENUS.with(|s| {
            let mut s = s.borrow_mut();
            if !s.iter().any(|m| m.0 == sub) {
                s.push((sub, owner));
            }
        });
    }
}

fn set_active(menus: Vec<Active>, subs: Vec<(HMENU, usize)>) {
    ACTIVE.with(|a| *a.borrow_mut() = menus);
    SUBMENUS.with(|s| *s.borrow_mut() = subs);
}

/// Stillfeather 自己的選單項目：命令編號、文字（\t 後是快捷鍵）、是否可用、前面的圖示字形。id 為 0 是分隔線。
#[derive(Clone, Copy)]
pub struct Cmd<'a> {
    pub id: u16,
    pub text: &'a str,
    pub enabled: bool,
    pub glyph: Option<char>,
}

impl<'a> Cmd<'a> {
    pub fn new(id: u16, text: &'a str, glyph: char) -> Cmd<'a> {
        Cmd { id, text, enabled: true, glyph: Some(glyph) }
    }

    pub fn enabled(mut self, on: bool) -> Cmd<'a> {
        self.enabled = on;
        self
    }
}

/// 選單中的一段：Stillfeather 自己的項目，或 Windows 的項目（已安裝的程式加入的命令）。段與段之間自動加分隔線。
pub enum Part<'a> {
    Ours(Vec<Cmd<'a>>),
    Shell,
}

pub enum Pick {
    Ours(u16),
    Shell(u32),
}

/// 顯示合併的右鍵選單。`hide` 是要藏起來的 Windows 動詞（Stillfeather 已有同樣的命令）；
/// `default` 是粗體的預設項目（通常是「開啟」）。
///
/// 選單照樣先組成 Windows 的 HMENU（其他程式只會往 HMENU 裡加項目），再讀出每一項的文字、圖示與狀態，
/// 由 popup.rs 照 Stillfeather 的樣子畫；選到的命令編號不變，照常交給 [`ShellMenu::invoke`]。
pub fn popup(owner: HWND, parts: &[Part], shell: Option<&ShellMenu>, item_menu: bool, hide: &[&str], default: Option<u16>, pt: POINT) -> Option<Pick> {
    unsafe {
        let menu = CreatePopupMenu();
        let mut shell_added = false;
        let mut glyphs: Vec<(u32, char)> = Vec::new();
        for part in parts {
            match part {
                Part::Ours(items) => append_ours(menu, items, &mut glyphs, true),
                Part::Shell => {
                    let Some(sm) = shell else { continue };
                    if GetMenuItemCount(menu) > 0 {
                        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    }
                    let start = GetMenuItemCount(menu).max(0) as u32;
                    let mut flags = CMF_NORMAL;
                    if item_menu {
                        flags |= CMF_ITEMMENU;
                    }
                    if key_down(VK_SHIFT) {
                        flags |= CMF_EXTENDEDVERBS;
                    }
                    let hr = (vtbl::<ContextMenuVtbl>(sm.cm).query_context_menu)(sm.cm, menu, start, FIRST, LAST, flags);
                    if hr < 0 {
                        continue;
                    }
                    shell_added = true;
                    gather_strays(menu);
                    // 藏起與 Stillfeather 重複的項目
                    let mut pos = 0;
                    while pos < GetMenuItemCount(menu) {
                        let id = GetMenuItemID(menu, pos);
                        if id != u32::MAX && (FIRST..=LAST).contains(&id) && sm.verb(id).is_some_and(|v| hide.contains(&v.as_str())) {
                            DeleteMenu(menu, pos as u32, MF_BYPOSITION);
                            continue;
                        }
                        pos += 1;
                    }
                }
            }
        }
        tidy_separators(menu);
        set_active(shell.filter(|_| shell_added).map(Active::of).into_iter().collect(), Vec::new());
        let cmd = show(owner, menu, &glyphs, default, pt);
        set_active(Vec::new(), Vec::new());
        match (cmd, shell) {
            (Some(c), Some(sm)) if (FIRST..=LAST).contains(&c) => {
                sm.menu.set(menu);
                Some(Pick::Shell(c))
            }
            (c, _) => {
                DestroyMenu(menu);
                c.filter(|c| *c < FIRST).map(|c| Pick::Ours(c as u16))
            }
        }
    }
}

/// 把 Stillfeather 的項目接在選單後面（前面已經有東西時先加分隔線）。
/// `commands`：一般右鍵選單的命令（補上快速鍵提示，文字裡的「&」照原樣顯示）；
/// false 時「&」是底線字母的記號。
unsafe fn append_ours(menu: HMENU, items: &[Cmd], glyphs: &mut Vec<(u32, char)>, commands: bool) {
    if GetMenuItemCount(menu) > 0 {
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    }
    for c in items.iter() {
        if c.id == 0 {
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            continue;
        }
        let mut text = if commands {
            let title = if let Some(cmd) = super::app::shortcut_command(c.id) {
                super::app::app().keymap.with_hint(c.text.split('\t').next().unwrap_or(c.text), cmd, "\t")
            } else {
                c.text.into()
            };
            // 選單文字的「&」是底線字母的記號
            wide(&title.replace('&', "&&"))
        } else {
            wide(c.text)
        };
        let mut mii: MENUITEMINFOW = std::mem::zeroed();
        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_STRING;
        mii.fType = MFT_STRING;
        mii.fState = if c.enabled { 0 } else { MFS_GRAYED };
        mii.wID = c.id as u32;
        mii.dwTypeData = text.as_mut_ptr();
        if let Some(g) = c.glyph {
            glyphs.push((c.id as u32, g));
        }
        InsertMenuItemW(menu, GetMenuItemCount(menu).max(0) as u32, 1, &mii);
    }
}

/// 讀出 HMENU，照 Stillfeather 的樣子顯示並等使用者選
unsafe fn show(owner: HWND, menu: HMENU, glyphs: &[(u32, char)], default: Option<u16>, pt: POINT) -> Option<u32> {
    // 選單打開的通知：有些程式這時才補上項目的文字或狀態
    handle_menu_msg(WM_INITMENUPOPUP, menu as WPARAM, 0);
    let pct = super::app::theme().menu_size;
    let mut entries = read_menu(menu, popup::icon_px(pct));
    for e in entries.iter_mut() {
        if e.id != 0 && e.id < FIRST {
            e.glyph = glyphs.iter().find(|g| g.0 == e.id).map(|g| g.1);
            e.bold = default.is_some_and(|d| d as u32 == e.id);
        }
    }
    popup::track(owner, entries, Place::At(POINT { x: pt.x, y: pt.y }), pct)
}

pub enum DropPick {
    Ours(u16),
    /// 第幾個拖放處理常式、命令編號
    Handler(usize, u32),
}

/// 右鍵拖曳放開時的選單：Stillfeather 的命令（`top`）、各拖放處理常式加的項目、`bottom`（取消）。
/// 選到處理常式的項目時，用那一個的 [`ShellMenu::invoke`] 執行。
pub fn drop_popup(owner: HWND, top: &[Cmd], handlers: &[&ShellMenu], bottom: &[Cmd], default: Option<u16>, pt: POINT) -> Option<DropPick> {
    unsafe {
        let menu = CreatePopupMenu();
        let mut glyphs = Vec::new();
        append_ours(menu, top, &mut glyphs, false);
        let mut flags = CMF_NORMAL;
        if key_down(VK_SHIFT) {
            flags |= CMF_EXTENDEDVERBS;
        }
        if !handlers.is_empty() {
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        }
        let mut next = FIRST;
        let mut subs = Vec::new();
        for (i, sm) in handlers.iter().enumerate() {
            sm.ids.set((next, next));
            if next > LAST {
                continue;
            }
            let before = submenus(menu);
            let start = GetMenuItemCount(menu).max(0) as u32;
            let hr = (vtbl::<ContextMenuVtbl>(sm.cm).query_context_menu)(sm.cm, menu, start, next, LAST, flags);
            if hr >= 0 {
                // 傳回值的低 16 位元：它用掉的命令編號個數
                let end = (next + (hr as u32 & 0xFFFF)).min(LAST + 1);
                sm.ids.set((next, end));
                next = end;
            }
            subs.extend(submenus(menu).into_iter().filter(|m| !before.contains(m)).map(|m| (m, i)));
        }
        gather_strays(menu);
        append_ours(menu, bottom, &mut glyphs, false);
        tidy_separators(menu);
        set_active(handlers.iter().map(|sm| Active::of(sm)).collect(), subs);
        let cmd = show(owner, menu, &glyphs, default, pt);
        set_active(Vec::new(), Vec::new());
        match cmd {
            Some(c) if (FIRST..=LAST).contains(&c) => {
                let picked = handlers.iter().position(|sm| Active::of(sm).owns(c));
                match picked {
                    // 執行時處理常式可能還要查選單：交給它保管，和它一起銷毀
                    Some(i) => handlers[i].menu.set(menu),
                    None => {
                        DestroyMenu(menu);
                    }
                }
                picked.map(|i| DropPick::Handler(i, c))
            }
            c => {
                DestroyMenu(menu);
                c.filter(|c| *c < FIRST).map(|c| DropPick::Ours(c as u16))
            }
        }
    }
}

/// 有些程式不照 Windows 給的位置，把項目插在整個選單的最前面（跑到 Stillfeather 的命令上面）：
/// 後面已經有同樣文字的就拿掉，沒有的搬到 Windows 項目那一段的最後。
unsafe fn gather_strays(menu: HMENU) {
    let ours = |pos: i32| {
        let id = GetMenuItemID(menu, pos);
        id != 0 && id < FIRST
    };
    // 最前面連續、不是 Stillfeather 的項目；後面要真的有 Stillfeather 的命令才算跑錯位置
    let strays = (0..GetMenuItemCount(menu)).find(|&p| ours(p)).unwrap_or(0);
    for _ in 0..strays {
        let (mut mii, text) = item_info(menu, 0);
        let again = !text.is_empty() && (1..GetMenuItemCount(menu)).any(|p| !ours(p) && item_info(menu, p).1 == text);
        // RemoveMenu 不會銷毀子選單（搬走的項目還要用）；重複的那一份才連子選單一起刪
        if again || mii.fType & MFT_SEPARATOR != 0 {
            DeleteMenu(menu, 0, MF_BYPOSITION);
        } else {
            let mut w = wide(&text);
            mii.dwTypeData = w.as_mut_ptr();
            mii.fMask = ITEM_MASK;
            InsertMenuItemW(menu, GetMenuItemCount(menu) as u32, 1, &mii);
            RemoveMenu(menu, 0, MF_BYPOSITION);
        }
    }
}

const ITEM_MASK: u32 = MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_CHECKMARKS | MIIM_DATA | MIIM_STRING | MIIM_BITMAP;

/// HMENU 第 `pos` 項的資料與文字
unsafe fn item_info(menu: HMENU, pos: i32) -> (MENUITEMINFOW, String) {
    let mut buf = vec![0u16; 1024];
    let mut mii: MENUITEMINFOW = std::mem::zeroed();
    mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
    mii.fMask = ITEM_MASK;
    mii.dwTypeData = buf.as_mut_ptr();
    mii.cch = buf.len() as u32;
    GetMenuItemInfoW(menu, pos as u32, 1, &mut mii);
    mii.dwTypeData = std::ptr::null_mut();
    buf[1023] = 0;
    (mii, from_wide(&buf))
}

/// 讀出一層選單的項目（`px`：圖示的邊長）。子選單展開時才讀：先送 WM_INITMENUPOPUP 讓 Windows 填入
/// （「新增 ▸」「傳送到 ▸」「開啟檔案 ▸」都是這時才有內容）。
unsafe fn read_menu(menu: HMENU, px: i32) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for pos in 0..GetMenuItemCount(menu) {
        let (mii, raw) = item_info(menu, pos);
        if mii.fType & MFT_SEPARATOR != 0 {
            // 開頭與連續的分隔線不要（子選單沒有整理過）
            if out.last().is_some_and(|e| !e.separator) {
                out.push(Entry::separator());
            }
            continue;
        }
        let (text, mnemonic) = popup::split_mnemonic(&raw);
        let on = mii.fState & MFS_CHECKED != 0;
        let mut e = Entry {
            enabled: mii.fState & MFS_GRAYED == 0,
            on,
            mark: match (on, mii.fType & MFT_RADIOCHECK != 0) {
                (false, _) => Mark::None,
                (true, true) => Mark::Radio,
                (true, false) => Mark::Check,
            },
            bold: mii.fState & MFS_DEFAULT != 0,
            mnemonic,
            ..Entry::new(if mii.hSubMenu != 0 { 0 } else { mii.wID }, &text)
        };
        e.image = if mii.hbmpItem == HBMMENU_CALLBACK {
            callback_image(menu, &mii, px)
        } else if !(0..=11).contains(&mii.hbmpItem) {
            bitmap_image(mii.hbmpItem, px)
        } else if mii.hbmpUnchecked != 0 && !on {
            // 舊的做法（SetMenuItemBitmaps）：圖示放在「沒有勾選」的標記
            bitmap_image(mii.hbmpUnchecked, px)
        } else {
            None
        };
        if e.text.is_empty() && mii.fType & MFT_OWNERDRAW != 0 {
            // 程式自己畫整個項目、沒有給文字：留一塊給它畫
            let (id, data) = (mii.wID, mii.dwItemData);
            let mut mis = MEASUREITEMSTRUCT { CtlType: ODT_MENU, CtlID: 0, itemID: id, itemWidth: 0, itemHeight: 0, itemData: data };
            handle_menu_msg(WM_MEASUREITEM, 0, &mut mis as *mut _ as LPARAM);
            e.paint = Some((
                mis.itemWidth.min(800) as i32,
                mis.itemHeight.min(200) as i32,
                Box::new(move |hdc, r, hot| {
                    let state = if hot { ODS_SELECTED } else { 0 };
                    let mut dis = DRAWITEMSTRUCT { CtlType: ODT_MENU, CtlID: 0, itemID: id, itemAction: 1, itemState: state, hwndItem: menu, hDC: hdc, rcItem: *r, itemData: data };
                    let saved = SaveDC(hdc);
                    handle_menu_msg(WM_DRAWITEM, 0, &mut dis as *mut _ as LPARAM);
                    RestoreDC(hdc, saved);
                }),
            ));
        }
        if mii.hSubMenu != 0 {
            let (sub, opened) = (mii.hSubMenu, Cell::new(false));
            e.submenu = Some(Box::new(move || {
                // 填入只做一次：再送一次有的程式會重複加項目
                if !opened.replace(true) {
                    handle_menu_msg(WM_INITMENUPOPUP, sub as WPARAM, pos as LPARAM);
                }
                read_menu(sub, px)
            }));
        }
        out.push(e);
    }
    if out.last().is_some_and(|e| e.separator) {
        out.pop();
    }
    out
}

/// 項目的點陣圖讀成預乘 alpha 的圖示。沒有 alpha 的舊格式：和左上角同色的當成透明
unsafe fn bitmap_image(bitmap: HBITMAP, px: i32) -> Option<popup::Image> {
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(bitmap, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut c_void) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    if !(1..=512).contains(&w) || !(1..=512).contains(&h) {
        return None;
    }
    let mut bits = vec![0u32; (w * h) as usize];
    let mut bi = BITMAPINFO::top_down_32(w, h);
    let hdc = GetDC(0);
    let lines = GetDIBits(hdc, bitmap, 0, h as u32, bits.as_mut_ptr() as *mut c_void, &mut bi, DIB_RGB_COLORS);
    ReleaseDC(0, hdc);
    if lines == 0 {
        return None;
    }
    if bm.bmBitsPixel != 32 || bits.iter().all(|p| p >> 24 == 0) {
        key_out(&mut bits);
    }
    let (dw, dh) = fit(w, h, px);
    popup::Image::new(&resample(&bits, w as usize, h as usize, dw as usize, dh as usize), dw, dh)
}

/// 程式自己畫圖示（HBMMENU_CALLBACK，例如「新增 ▸」裡各種檔案的圖示）：在黑底與白底各畫一次，
/// 由兩次的差算出透明度，不管它用什麼方式畫都對
unsafe fn callback_image(menu: HMENU, mii: &MENUITEMINFOW, px: i32) -> Option<popup::Image> {
    let mut mis = MEASUREITEMSTRUCT { CtlType: ODT_MENU, CtlID: 0, itemID: mii.wID, itemWidth: 0, itemHeight: 0, itemData: mii.dwItemData };
    handle_menu_msg(WM_MEASUREITEM, 0, &mut mis as *mut _ as LPARAM)?;
    let (w, h) = (mis.itemWidth as i32, mis.itemHeight as i32);
    if !(1..=128).contains(&w) || !(1..=128).contains(&h) {
        return None;
    }
    let shot = |back: u32| -> Option<Vec<u32>> {
        let bi = BITMAPINFO::top_down_32(w, h);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(0, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            return None;
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        pixels.fill(back);
        let dc = CreateCompatibleDC(0);
        let old = SelectObject(dc, dib);
        let mut dis = DRAWITEMSTRUCT {
            CtlType: ODT_MENU,
            CtlID: 0,
            itemID: mii.wID,
            itemAction: 1,
            itemState: 0,
            hwndItem: menu,
            hDC: dc,
            rcItem: RECT::new(0, 0, w, h),
            itemData: mii.dwItemData,
        };
        handle_menu_msg(WM_DRAWITEM, 0, &mut dis as *mut _ as LPARAM);
        GdiFlush();
        let out = pixels.to_vec();
        SelectObject(dc, old);
        DeleteDC(dc);
        DeleteObject(dib);
        Some(out)
    };
    let (black, white) = (shot(0)?, shot(0x00FF_FFFF)?);
    let bits: Vec<u32> = black.iter().zip(&white).map(|(b, w)| recover_alpha(*b, *w)).collect();
    if bits.iter().all(|p| *p == 0) {
        return None;
    }
    let (dw, dh) = fit(w, h, px);
    popup::Image::new(&resample(&bits, w as usize, h as usize, dw as usize, dh as usize), dw, dh)
}

/// 同一個像素畫在黑底與白底的顏色 → 預乘 alpha 的顏色
fn recover_alpha(black: u32, white: u32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as i32;
    let a = [0, 8, 16].into_iter().map(|s| 255 - (ch(white, s) - ch(black, s))).max().unwrap_or(0).clamp(0, 255) as u32;
    let c = |s: u32| (ch(black, s) as u32).min(a) << s;
    a << 24 | c(16) | c(8) | c(0)
}

/// 沒有 alpha 的圖：和左上角同色的變透明，其他不透明
fn key_out(bits: &mut [u32]) {
    let Some(key) = bits.first().map(|p| p & 0x00FF_FFFF) else { return };
    for p in bits.iter_mut() {
        *p = if *p & 0x00FF_FFFF == key { 0 } else { *p | 0xFF00_0000 };
    }
}

/// 圖示放進 `px` 見方（照比例；比較長的一邊剛好 `px`）
fn fit(w: i32, h: i32, px: i32) -> (i32, i32) {
    let long = w.max(h).max(1);
    ((w * px / long).max(1), (h * px / long).max(1))
}

/// 預乘 alpha 的圖縮放：縮小時取蓋到的範圍平均，放大時雙線性內插
fn resample(src: &[u32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u32> {
    if (sw, sh) == (dw, dh) {
        return src.to_vec();
    }
    // 一個方向上，每個目的像素由哪些來源像素、各佔多少組成
    let weights = |s: usize, d: usize| -> Vec<Vec<(usize, f32)>> {
        let r = s as f32 / d as f32;
        let half = (r / 2.0).max(0.5);
        (0..d)
            .map(|i| {
                let c = (i as f32 + 0.5) * r;
                let (from, to) = ((c - half - 0.5).floor().max(0.0) as usize, ((c + half + 0.5).ceil() as usize).min(s));
                let w: Vec<(usize, f32)> = (from..to)
                    .map(|k| {
                        let x = k as f32 + 0.5;
                        let v = if r > 1.0 { (x + 0.5).min(c + half) - (x - 0.5).max(c - half) } else { 1.0 - (x - c).abs() };
                        (k, v.max(0.0))
                    })
                    .collect();
                let sum: f32 = w.iter().map(|x| x.1).sum::<f32>().max(1e-6);
                w.into_iter().map(|(k, v)| (k, v / sum)).collect()
            })
            .collect()
    };
    let (wx, wy) = (weights(sw, dw), weights(sh, dh));
    let mut out = Vec::with_capacity(dw * dh);
    for ys in &wy {
        for xs in &wx {
            let mut acc = [0f32; 4];
            for (y, fy) in ys {
                for (x, fx) in xs {
                    let p = src[y * sw + x];
                    for (k, a) in acc.iter_mut().enumerate() {
                        *a += ((p >> (8 * k)) & 0xFF) as f32 * fx * fy;
                    }
                }
            }
            out.push(acc.iter().enumerate().fold(0, |p, (k, a)| p | (a.round().clamp(0.0, 255.0) as u32) << (8 * k)));
        }
    }
    out
}

/// 移除開頭、結尾與連續的分隔線。
unsafe fn tidy_separators(menu: HMENU) {
    let is_sep = |pos: i32| {
        let state = GetMenuState(menu, pos as u32, MF_BYPOSITION);
        state != u32::MAX && state & MF_POPUP == 0 && state & MF_SEPARATOR != 0
    };
    let mut pos = 0;
    let mut prev_sep = true;
    while pos < GetMenuItemCount(menu) {
        let sep = is_sep(pos);
        if sep && prev_sep {
            DeleteMenu(menu, pos as u32, MF_BYPOSITION);
            continue;
        }
        prev_sep = sep;
        pos += 1;
    }
    let n = GetMenuItemCount(menu);
    if n > 0 && is_sep(n - 1) {
        DeleteMenu(menu, (n - 1) as u32, MF_BYPOSITION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_from_two_backgrounds() {
        assert_eq!(recover_alpha(0, 0x00FF_FFFF), 0); // 沒畫到
        assert_eq!(recover_alpha(0x0012_3456, 0x0012_3456), 0xFF12_3456); // 不透明
        // 半透明的白：黑底上是 0x80，白底上還是 0xFF
        assert_eq!(recover_alpha(0x0080_8080, 0x00FF_FFFF), 0x8080_8080);
        // 畫的人把 alpha 位元組寫壞也沒關係
        assert_eq!(recover_alpha(0xFF12_3456, 0x0012_3456), 0xFF12_3456);
    }

    #[test]
    fn old_bitmaps_and_sizes() {
        let mut b = [0x00C0_C0C0, 0x0000_00FF, 0x00C0_C0C0];
        key_out(&mut b);
        assert_eq!(b, [0, 0xFF00_00FF, 0]);
        assert_eq!(fit(16, 16, 24), (24, 24));
        assert_eq!(fit(12, 16, 16), (12, 16));
        assert_eq!(fit(100, 1, 16), (16, 1));
        // 純色縮放後還是同一個顏色
        let solid = vec![0xFF20_4060; 16 * 16];
        for n in [8, 16, 20, 24, 28, 33] {
            assert!(resample(&solid, 16, 16, n, n).iter().all(|p| *p == 0xFF20_4060), "{n}");
        }
        // 2×2 縮成 1×1：四個像素的平均
        assert_eq!(resample(&[0xFF00_0000, 0, 0xFF00_0000, 0], 2, 2, 1, 1), [0x8000_0000]);
    }
}
