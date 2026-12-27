//! Windows 的檔案右鍵選單（IContextMenu），讓 Stillfeather 的右鍵選單也有使用者安裝的程式加入的項目：
//! 在終端中開啟、使用 Visual Studio 開啟、Open Git Bash here、7-Zip、傳送到、授與存取權給、
//! 新增 ▸ 等，與檔案總管的「其他選項」選單相同來源。
//!
//! 開啟、剪下、複製、貼上、刪除、重新命名、內容這些 Stillfeather 本來就有的命令，會把 Windows 的同名項目藏起來，
//! 仍由 Stillfeather 處理（行為一致，刪除也走 Stillfeather 的確認對話方塊）。
//!
//! 選單由 Stillfeather 自己畫（popup.rs）：先讓 Windows 與各程式把項目加進一個 HMENU，再讀出文字、圖示、狀態。
//! 哪些程式加了什麼是每次按右鍵時才問 Windows 的，所以之後安裝的程式也會自動出現，不必認識它。
//! 一般的右鍵選單這一步在背景執行緒上做（shellworker.rs），哪個程式卡住都不會拖住視窗。
//! 「新增 ▸」「傳送到 ▸」這類子選單是打開時才由 Windows 填入，圖示也可能由擴充程式自己畫，
//! 所以由這裡把 WM_INITMENUPOPUP、WM_DRAWITEM、WM_MEASUREITEM 交給它們（見 `handle_menu_msg`）。

use feather_core::menufilter;
use super::popup::{self, Entry, Mark, Place};
use super::shellworker::{self, Request, Source};
use super::sys::*;
use super::util::*;
use feather_core::paths;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::rc::Rc;

pub(super) const IID_ISHELLFOLDER: GUID = GUID::from_u128(0x000214E6_0000_0000_C000_000000000046);
pub(super) const IID_ICONTEXTMENU: GUID = GUID::from_u128(0x000214E4_0000_0000_C000_000000000046);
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

/// 項目的右鍵選單裡有沒有某個標準動詞（小寫；例如快速存取裡釘選的資料夾有 `unpinfromhome`）。`cm` 在這裡釋放
pub(super) unsafe fn has_verb(cm: *mut c_void, verb: &str) -> bool {
    let sm = ShellMenu::wrap(cm);
    let menu = CreatePopupMenu();
    if menu == 0 {
        return false;
    }
    sm.menu.set(menu);
    if (vtbl::<ContextMenuVtbl>(cm).query_context_menu)(cm, menu, 0, FIRST, LAST, CMF_NORMAL) < 0 {
        return false;
    }
    (0..GetMenuItemCount(menu)).any(|i| sm.verb(GetMenuItemID(menu, i)).as_deref() == Some(verb))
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

    /// 資料夾空白處的選單（貼上捷徑、新增 ▸、在終端中開啟、Git 等）。`notify`：「新增 ▸」建好項目後通知的主視窗
    pub fn for_background(owner: HWND, notify: HWND, folder: &str) -> Option<ShellMenu> {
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
            menu.site = super::menusite::attach(cm, notify, folder);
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
        self.invoke_with(owner, cmd, directory, pt, key_down(VK_SHIFT), key_down(VK_CONTROL)).map_err(invoke_error)
    }

    /// 同上，Shift／Ctrl 由呼叫端給（背景執行緒讀不到）；失敗時回傳 HRESULT
    pub(super) fn invoke_with(&self, owner: HWND, cmd: u32, directory: &str, pt: POINT, shift: bool, ctrl: bool) -> Result<(), u32> {
        let dir = wide(directory);
        let offset = (cmd - self.ids.get().0) as usize;
        let mut info: CMINVOKECOMMANDINFOEX = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32;
        info.fMask = CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE;
        if shift {
            info.fMask |= CMIC_MASK_SHIFT_DOWN;
        }
        if ctrl {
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
            Err(hr as u32)
        }
    }
}

/// 執行 Windows 的項目失敗時的說明
pub fn invoke_error(hr: u32) -> String {
    trf!("Windows 回報錯誤 0x{:08X}。", "Windows reported error 0x{:08X}.", "Windowsがエラー0x{:08X} を報告しました。", hr)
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

/// 這段期間選單訊息交給 `sm`，結束時換回原本的：背景執行緒上外掛可能跑自己的訊息迴圈，中途又插進別的工作
struct Scope(Vec<Active>);

impl Scope {
    fn of(sm: &ShellMenu) -> Scope {
        Scope(ACTIVE.with(|a| std::mem::replace(&mut *a.borrow_mut(), vec![Active::of(sm)])))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.with(|a| *a.borrow_mut() = std::mem::take(&mut self.0));
    }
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
    /// 自己組好的項目（有子選單的），後面接著命令（同一段，中間沒有分隔線）
    Custom(Box<dyn Fn() -> Vec<Entry>>, Vec<Cmd<'a>>),
}

pub enum Pick {
    Ours(u16),
    /// Windows 的項目：交給 [`shellworker::Menu::invoke`] 執行
    Shell(Rc<shellworker::Menu>, u32),
}

/// 從 Windows 的 HMENU 讀出的一項，只有資料，可以跨執行緒
#[derive(Clone)]
pub struct Item {
    id: u32,
    /// 原文（含「&」與 Tab 後的快速鍵）
    text: String,
    separator: bool,
    enabled: bool,
    on: bool,
    radio: bool,
    bold: bool,
    image: Option<Pixels>,
    /// 程式自己畫整個項目、沒有給文字
    drawn: Option<Drawn>,
    /// 子選單和它在上一層的位置
    submenu: Option<(HMENU, u32)>,
    /// 標準動詞（只有最上層的命令；沒有時是空的）
    verb: String,
}

/// 最上層的項目在精簡右鍵選單裡的代號和名稱（`names`：按右鍵時的檔名）
pub(super) fn described(items: &[Item], names: &[String]) -> Vec<menufilter::ShellItem> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    items.iter().filter(|i| !i.separator).filter_map(|i| menufilter::shell_item(&i.text, &i.verb, &names)).collect()
}

/// 預乘 alpha 的圖
#[derive(Clone)]
struct Pixels {
    data: Vec<u32>,
    w: i32,
    h: i32,
}

/// 程式自己畫的項目：一般和反白各畫好一張
#[derive(Clone)]
struct Drawn {
    normal: Pixels,
    hot: Pixels,
}

/// 打開子選單時取得它的項目
type Expander = Rc<dyn Fn(HMENU, u32) -> Vec<Entry>>;

/// 打開子選單最多等多久，之後先顯示「載入中…」
const SUB_WAIT_MS: u32 = 300;

/// 顯示合併的右鍵選單。`hide` 是要藏起來的 Windows 動詞（Stillfeather 已有同樣的命令）；
/// `default` 是粗體的預設項目（通常是「開啟」）。`shell`：要接哪一種 Windows 選單（有 [`Part::Shell`] 時）。
///
/// Windows 的項目在背景執行緒向各程式要（其他程式只會往 HMENU 裡加項目），讀出每一項的文字、圖示與狀態後
/// 和 Stillfeather 的項目一起由 popup.rs 畫。太慢時先只顯示 Stillfeather 的，其他的收進子選單。
pub fn popup(owner: HWND, parts: &[Part], shell: Option<Source>, item_menu: bool, hide: &[&str], default: Option<u16>, pt: POINT) -> Option<Pick> {
    let (menu, names) = request(owner, parts, shell, item_menu, hide);
    let cmd = track(owner, parts, &menu, None, default, pt);
    remember(&menu, &names);
    picked(cmd?, menu)
}

/// 精簡右鍵選單：先顯示 `compact`（Windows 的項目只留使用者勾的，`choices`：打開的、關掉的代號），
/// 選「顯示其他選項」時在原地換成完整的 `full`。
#[allow(clippy::too_many_arguments)]
pub fn popup_compact(owner: HWND, mut compact: Vec<Part>, full: &[Part], choices: (Vec<String>, Vec<String>), shell: Option<Source>, item_menu: bool, hide: &[&str], default: Option<u16>, pt: POINT) -> Option<Pick> {
    let (menu, names) = request(owner, full, shell, item_menu, hide);
    compact.push(Part::Ours(vec![Cmd::new(super::app::id::MORE_OPTIONS, tr!("顯示其他選項", "Show more options", "その他のオプションを表示"), super::theme::glyph::OPEN_NEW_TAB)]));
    let keep: Keep = {
        let (names, (show, hidden)) = (names.clone(), choices);
        Rc::new(move |item: &Item| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            menufilter::shell_item(&item.text, &item.verb, &names).is_some_and(|i| menufilter::shown(&i.key, menufilter::shell_default(&i), &show, &hidden))
        })
    };
    let mut cmd = track(owner, &compact, &menu, Some(keep), default, pt);
    if cmd == Some(super::app::id::MORE_OPTIONS as u32) {
        cmd = track(owner, full, &menu, None, default, pt);
    }
    remember(&menu, &names);
    picked(cmd?, menu)
}

/// 精簡選單裡 Windows 的項目要不要留
type Keep = Rc<dyn Fn(&Item) -> bool>;

/// 精簡右鍵選單：Stillfeather 的命令裡使用者要顯示的（`key`：命令對到的代號，見 [`menufilter::BUILTINS`]）
pub fn keep_cmds<'a>(cmds: &[Cmd<'a>], key: fn(u16) -> &'static str, show: &[String], hide: &[String]) -> Vec<Cmd<'a>> {
    cmds.iter()
        .filter(|c| {
            let k = key(c.id);
            menufilter::shown(k, menufilter::builtin_default(k), show, hide)
        })
        .copied()
        .collect()
}

/// 有 [`Part::Shell`] 時在背景開始向各程式要項目；另外回傳名稱裡要換掉的檔名
fn request(owner: HWND, parts: &[Part], shell: Option<Source>, item_menu: bool, hide: &[&str]) -> (Option<Rc<shellworker::Menu>>, Vec<String>) {
    let px = popup::icon_px(super::app::theme().menu_size);
    let Some(source) = shell.filter(|_| parts.iter().any(|p| matches!(p, Part::Shell))) else { return (None, Vec::new()) };
    let names = super::menuitems::names_of(&source);
    let hide = hide.iter().map(|v| v.to_string()).collect();
    (shellworker::Menu::request(Request { source, hide, item_menu, extended: key_down(VK_SHIFT), px, owner }), names)
}

fn track(owner: HWND, parts: &[Part], menu: &Option<Rc<shellworker::Menu>>, keep: Option<Keep>, default: Option<u16>, pt: POINT) -> Option<u32> {
    let ready = menu.as_ref().and_then(|m| m.items(shellworker::WAIT_MS));
    let mut entries = Vec::new();
    for part in parts {
        let block = match (part, menu) {
            (Part::Ours(cmds), _) => our_entries(cmds, default),
            (Part::Custom(build, cmds), _) => {
                let mut block = build();
                block.extend(our_entries(cmds, default));
                block
            }
            (Part::Shell, Some(m)) => match &ready {
                Some(items) => to_entries(filtered(items.clone(), &keep), &worker_expander(m.clone())),
                None => vec![later_entry(m.clone(), keep.clone())],
            },
            (Part::Shell, None) => Vec::new(),
        };
        append_block(&mut entries, block);
    }
    tidy(&mut entries);
    popup::track(owner, entries, Place::At(pt), super::app::theme().menu_size)
}

/// 精簡選單只留勾選的，分隔線也不要（留下的項目排在一起）
fn filtered(items: Vec<Item>, keep: &Option<Keep>) -> Vec<Item> {
    match keep {
        Some(keep) => items.into_iter().filter(|i| !i.separator && keep(i)).collect(),
        None => items,
    }
}

/// 這次看到的其他程式項目記下來，設定裡可以勾
fn remember(menu: &Option<Rc<shellworker::Menu>>, names: &[String]) {
    if let Some(items) = menu.as_ref().and_then(|m| m.items(0)) {
        super::menuitems::remember(described(&items, names));
    }
}

fn picked(cmd: u32, menu: Option<Rc<shellworker::Menu>>) -> Option<Pick> {
    if (FIRST..=LAST).contains(&cmd) {
        menu.map(|m| Pick::Shell(m, cmd))
    } else {
        (cmd < FIRST).then(|| Pick::Ours(cmd as u16))
    }
}

/// Stillfeather 的項目（補上快速鍵提示）
fn our_entries(cmds: &[Cmd], default: Option<u16>) -> Vec<Entry> {
    cmds.iter()
        .map(|c| {
            if c.id == 0 {
                return Entry::separator();
            }
            let title = if let Some(cmd) = super::app::shortcut_command(c.id) {
                super::app::app().keymap.with_hint(c.text.split('\t').next().unwrap_or(c.text), cmd, "\t")
            } else {
                c.text.into()
            };
            Entry { enabled: c.enabled, glyph: c.glyph, bold: default == Some(c.id), ..Entry::new(c.id as u32, &title) }
        })
        .collect()
}

/// 接一段（前面已經有東西時先加分隔線）
fn append_block(entries: &mut Vec<Entry>, block: Vec<Entry>) {
    if block.is_empty() {
        return;
    }
    if !entries.is_empty() {
        entries.push(Entry::separator());
    }
    entries.extend(block);
}

/// 移除開頭、結尾與連續的分隔線
fn tidy(entries: &mut Vec<Entry>) {
    let mut after_separator = true;
    entries.retain(|e| {
        let keep = !(e.separator && after_separator);
        if keep {
            after_separator = e.separator;
        }
        keep
    });
    if entries.last().is_some_and(|e| e.separator) {
        entries.pop();
    }
}

/// Windows 的項目還沒好：收在一個子選單，打開時還沒好就顯示「載入中…」
fn later_entry(menu: Rc<shellworker::Menu>, keep: Option<Keep>) -> Entry {
    let mut e = Entry::new(0, tr!("其他程式的項目", "From other apps", "他のアプリから"));
    e.glyph = Some(super::theme::glyph::MORE);
    e.submenu = Some(Box::new(move || match menu.items(0) {
        Some(items) => or_empty(to_entries(filtered(items, &keep), &worker_expander(menu.clone()))),
        None => {
            let (menu, keep) = (menu.clone(), keep.clone());
            vec![loading(move || menu.items(0).map(|items| or_empty(to_entries(filtered(items, &keep), &worker_expander(menu.clone())))))]
        }
    }));
    e
}

/// 「載入中…」：`poll` 有結果時 popup.rs 用它換掉整層
fn loading(poll: impl Fn() -> Option<Vec<Entry>> + 'static) -> Entry {
    Entry { enabled: false, wait: Some(Box::new(poll)), ..Entry::new(0, tr!("載入中…", "Loading…", "読み込んでいます…")) }
}

fn or_empty(entries: Vec<Entry>) -> Vec<Entry> {
    if entries.is_empty() {
        vec![popup::empty()]
    } else {
        entries
    }
}

/// 背景執行緒上的選單：子選單請它展開
fn worker_expander(menu: Rc<shellworker::Menu>) -> Expander {
    Rc::new(move |sub, pos| {
        let pending = menu.expand(sub, pos);
        match pending.wait(SUB_WAIT_MS) {
            Some(items) => to_entries(items, &worker_expander(menu.clone())),
            None => {
                let menu = menu.clone();
                vec![loading(move || pending.take().map(|items| or_empty(to_entries(items, &worker_expander(menu.clone())))))]
            }
        }
    })
}

/// 這個執行緒上的選單（右鍵拖曳）：直接展開
fn local_expander(px: i32, opened: Rc<RefCell<HashSet<HMENU>>>) -> Expander {
    Rc::new(move |sub, pos| {
        // 填入只做一次：再送一次有的程式會重複加項目
        if opened.borrow_mut().insert(sub) {
            handle_menu_msg(WM_INITMENUPOPUP, sub as WPARAM, pos as LPARAM);
        }
        let items = unsafe { read_items(sub, px) };
        to_entries(items, &local_expander(px, opened.clone()))
    })
}

fn to_entries(items: Vec<Item>, expand: &Expander) -> Vec<Entry> {
    items.into_iter().map(|item| to_entry(item, expand)).collect()
}

fn to_entry(item: Item, expand: &Expander) -> Entry {
    if item.separator {
        return Entry::separator();
    }
    let (text, mnemonic) = popup::split_mnemonic(&item.text);
    let mut e = Entry {
        enabled: item.enabled,
        on: item.on,
        mark: match (item.on, item.radio) {
            (false, _) => Mark::None,
            (true, true) => Mark::Radio,
            (true, false) => Mark::Check,
        },
        bold: item.bold,
        mnemonic,
        ..Entry::new(item.id, &text)
    };
    e.image = item.image.and_then(|p| popup::Image::new(&p.data, p.w, p.h));
    if let Some(d) = item.drawn {
        let (w, h) = (d.normal.w, d.normal.h);
        if let (Some(normal), Some(hot)) = (popup::Image::new(&d.normal.data, w, h), popup::Image::new(&d.hot.data, w, h)) {
            e.paint = Some((w, h, Box::new(move |hdc, r, is_hot| unsafe {
                let image = if is_hot { &hot } else { &normal };
                image.draw(hdc, r.left, r.top, 255);
            })));
        }
    }
    if let Some((sub, pos)) = item.submenu {
        let expand = expand.clone();
        e.submenu = Some(Box::new(move || expand(sub, pos)));
    }
    e
}

/// 把右鍵拖曳選單的 Stillfeather 項目接在選單後面（前面已經有東西時先加分隔線）。文字裡的「&」是底線字母的記號
unsafe fn append_ours(menu: HMENU, items: &[Cmd], glyphs: &mut Vec<(u32, char)>) {
    if GetMenuItemCount(menu) > 0 {
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    }
    for c in items.iter() {
        if c.id == 0 {
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            continue;
        }
        let mut text = wide(c.text);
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

/// 讀出 HMENU，照 Stillfeather 的樣子顯示並等使用者選（右鍵拖曳的選單）
unsafe fn show(owner: HWND, menu: HMENU, glyphs: &[(u32, char)], default: Option<u16>, pt: POINT) -> Option<u32> {
    // 選單打開的通知：有些程式這時才補上項目的文字或狀態
    handle_menu_msg(WM_INITMENUPOPUP, menu as WPARAM, 0);
    let pct = super::app::theme().menu_size;
    let px = popup::icon_px(pct);
    let mut entries = to_entries(read_items(menu, px), &local_expander(px, Rc::default()));
    for e in entries.iter_mut() {
        if e.id != 0 && e.id < FIRST {
            e.glyph = glyphs.iter().find(|g| g.0 == e.id).map(|g| g.1);
            e.bold = default.is_some_and(|d| d as u32 == e.id);
        }
    }
    popup::track(owner, entries, Place::At(POINT { x: pt.x, y: pt.y }), pct)
}

/// 佔位的項目（見 [`build`]）
const MARKER: u32 = 1;

/// 背景執行緒：向 Windows 與各程式要選單並讀出來。`window`：背景執行緒自己的視窗
pub(super) unsafe fn build(window: HWND, request: &Request) -> Option<(ShellMenu, Vec<Item>)> {
    let sm = match &request.source {
        Source::Items(paths) => ShellMenu::for_items(window, paths)?,
        Source::Background(folder) => ShellMenu::for_background(window, request.owner, folder)?,
    };
    let menu = CreatePopupMenu();
    // 和 ShellMenu 一起銷毀（執行命令、展開子選單時都還要它）
    sm.menu.set(menu);
    // 先放一個佔位的項目：有些程式把項目插在整個選單最前面，gather_strays 才認得出來
    let marker = wide("-");
    AppendMenuW(menu, MF_STRING, MARKER as usize, marker.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let mut flags = CMF_NORMAL;
    if request.item_menu {
        flags |= CMF_ITEMMENU;
    }
    if request.extended {
        flags |= CMF_EXTENDEDVERBS;
    }
    if (vtbl::<ContextMenuVtbl>(sm.cm).query_context_menu)(sm.cm, menu, 2, FIRST, LAST, flags) < 0 {
        return None;
    }
    gather_strays(menu);
    // 藏起與 Stillfeather 重複的項目
    let mut pos = 0;
    while pos < GetMenuItemCount(menu) {
        let id = GetMenuItemID(menu, pos);
        if id != u32::MAX && (FIRST..=LAST).contains(&id) && sm.verb(id).is_some_and(|v| request.hide.contains(&v)) {
            DeleteMenu(menu, pos as u32, MF_BYPOSITION);
            continue;
        }
        pos += 1;
    }
    DeleteMenu(menu, MARKER, MF_BYCOMMAND);
    tidy_separators(menu);
    let items = {
        let _active = Scope::of(&sm);
        // 選單打開的通知：有些程式這時才補上項目的文字或狀態
        handle_menu_msg(WM_INITMENUPOPUP, menu as WPARAM, 0);
        let mut items = read_items(menu, request.px);
        for item in items.iter_mut().filter(|i| i.id != 0) {
            item.verb = sm.verb(item.id).unwrap_or_default();
        }
        items
    };
    Some((sm, items))
}

/// 背景執行緒：展開子選單（`first`：第一次，請 Windows 填入）
pub(super) unsafe fn expand(sm: &ShellMenu, sub: HMENU, pos: u32, first: bool, px: i32) -> Vec<Item> {
    let _active = Scope::of(sm);
    if first {
        handle_menu_msg(WM_INITMENUPOPUP, sub as WPARAM, pos as LPARAM);
    }
    read_items(sub, px)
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
        append_ours(menu, top, &mut glyphs);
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
        append_ours(menu, bottom, &mut glyphs);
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
unsafe fn read_items(menu: HMENU, px: i32) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for pos in 0..GetMenuItemCount(menu) {
        let (mii, raw) = item_info(menu, pos);
        let mut item = Item { id: 0, text: String::new(), separator: false, enabled: false, on: false, radio: false, bold: false, image: None, drawn: None, submenu: None, verb: String::new() };
        if mii.fType & MFT_SEPARATOR != 0 {
            // 開頭與連續的分隔線不要（子選單沒有整理過）
            if out.last().is_some_and(|e| !e.separator) {
                item.separator = true;
                out.push(item);
            }
            continue;
        }
        item.id = if mii.hSubMenu != 0 { 0 } else { mii.wID };
        item.enabled = mii.fState & MFS_GRAYED == 0;
        item.on = mii.fState & MFS_CHECKED != 0;
        item.radio = mii.fType & MFT_RADIOCHECK != 0;
        item.bold = mii.fState & MFS_DEFAULT != 0;
        item.image = if mii.hbmpItem == HBMMENU_CALLBACK {
            callback_image(menu, &mii, px)
        } else if !(0..=11).contains(&mii.hbmpItem) {
            bitmap_image(mii.hbmpItem, px)
        } else if mii.hbmpUnchecked != 0 && !item.on {
            // 舊的做法（SetMenuItemBitmaps）：圖示放在「沒有勾選」的標記
            bitmap_image(mii.hbmpUnchecked, px)
        } else {
            None
        };
        item.text = raw;
        if item.text.is_empty() && mii.fType & MFT_OWNERDRAW != 0 {
            item.drawn = drawn_item(menu, &mii);
        }
        if mii.hSubMenu != 0 {
            item.submenu = Some((mii.hSubMenu, pos as u32));
        }
        out.push(item);
    }
    if out.last().is_some_and(|e| e.separator) {
        out.pop();
    }
    out
}

/// 程式自己畫整個項目、沒有給文字：問它要多大，一般和反白各畫一張
unsafe fn drawn_item(menu: HMENU, mii: &MENUITEMINFOW) -> Option<Drawn> {
    let mut mis = MEASUREITEMSTRUCT { CtlType: ODT_MENU, CtlID: 0, itemID: mii.wID, itemWidth: 0, itemHeight: 0, itemData: mii.dwItemData };
    handle_menu_msg(WM_MEASUREITEM, 0, &mut mis as *mut _ as LPARAM);
    let (w, h) = (mis.itemWidth.min(800) as i32, mis.itemHeight.min(200) as i32);
    let normal = draw_item(menu, mii, w, h, 0)?;
    let hot = draw_item(menu, mii, w, h, ODS_SELECTED)?;
    Some(Drawn { normal: Pixels { data: normal, w, h }, hot: Pixels { data: hot, w, h } })
}

/// 請程式把項目畫出來（WM_DRAWITEM）：在黑底與白底各畫一次，由兩次的差算出透明度，不管它用什麼方式畫都對
unsafe fn draw_item(menu: HMENU, mii: &MENUITEMINFOW, w: i32, h: i32, state: u32) -> Option<Vec<u32>> {
    if w <= 0 || h <= 0 {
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
            itemState: state,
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
    Some(black.iter().zip(&white).map(|(b, w)| recover_alpha(*b, *w)).collect())
}

/// 項目的點陣圖讀成預乘 alpha 的圖示。沒有 alpha 的舊格式：和左上角同色的當成透明
unsafe fn bitmap_image(bitmap: HBITMAP, px: i32) -> Option<Pixels> {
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
    Some(Pixels { data: resample(&bits, w as usize, h as usize, dw as usize, dh as usize), w: dw, h: dh })
}

/// 程式自己畫圖示（HBMMENU_CALLBACK，例如「新增 ▸」裡各種檔案的圖示）
unsafe fn callback_image(menu: HMENU, mii: &MENUITEMINFOW, px: i32) -> Option<Pixels> {
    let mut mis = MEASUREITEMSTRUCT { CtlType: ODT_MENU, CtlID: 0, itemID: mii.wID, itemWidth: 0, itemHeight: 0, itemData: mii.dwItemData };
    handle_menu_msg(WM_MEASUREITEM, 0, &mut mis as *mut _ as LPARAM)?;
    let (w, h) = (mis.itemWidth as i32, mis.itemHeight as i32);
    if !(1..=128).contains(&w) || !(1..=128).contains(&h) {
        return None;
    }
    let bits = draw_item(menu, mii, w, h, 0)?;
    if bits.iter().all(|p| *p == 0) {
        return None;
    }
    let (dw, dh) = fit(w, h, px);
    Some(Pixels { data: resample(&bits, w as usize, h as usize, dw as usize, dh as usize), w: dw, h: dh })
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
