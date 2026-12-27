//! 主視窗：左側全高的側欄卡片（程式名稱、資料夾樹），
//! 右側依序是麵包屑與搜尋膠囊、底線分頁、篩選籤與動作按鈕、檔案清單卡片、底部狀態列。
//!
//! 這個檔案是主視窗本體：全域存取、`App` 的欄位、設定與工作階段檔、建立控制項、布局、繪製、狀態同步、
//! 命令（WM_COMMAND）、麵包屑選單與說明。其他部分依功能放在子模組（都是 `impl App`）：
//! `tab`（分頁的狀態）、`nav`（導覽）、`search`（搜尋與篩選條件）、`tabmgr`（分頁、雙欄與還原分頁）、
//! `fileactions`（檔案操作）、`config`（設定與系統變更）、`keys`（鍵盤）、`winproc`（視窗程序）。
//! 子模組看得到這裡的私有欄位與方法；子模組裡給這裡或其他子模組用的方法標 `pub(super)`，給 win 的其他模組用的標
//! `pub(in crate::win)`。

use super::anim;
use super::chips;
use super::controls::{self, Kind, Surface};
use super::crumbmenu;
use super::crumbs;
use feather_core::keymap;
use super::dialog::{self, Icon};
use super::dragdrop;
use super::fileops::{self, OpReport};
use super::fs::{self, FolderListing, FsError, Listing, MenuFolders, SearchSummary};
use super::icons::{self, Icons};
use super::instance;
use super::menu;
use super::preview;
use super::settings_dialog;
use super::shellreg;
use super::sys::*;
use super::tabs;
use super::theme::{self, glyph, Theme};
use super::tree::rail_width;
use super::util::*;
use feather_core::anim::{RowFx, Tween};
use feather_core::category::{self, filter_rows, Category, Summary};
use feather_core::entry::Entry;
use feather_core::folderviews::{self, FolderViews};
use feather_core::format::{format_size, group_digits};
use feather_core::install;
use feather_core::paths;
use feather_core::placement::{self, Placement};
use feather_core::plan::OpKind;
use feather_core::recent::{self, RecentSearch};
use feather_core::recyclebin::BinItem;
use feather_core::runline;
use feather_core::searchquery::{format_bytes, parse_size, DateSpec, Filter, Query, Scorer, SizeRange, TimeRange, DATE_PRESETS, SIZE_PRESETS};
use feather_core::sorting;
use feather_core::session::{Session, SideTabs};
use feather_core::typeahead::TypeAhead;
use feather_core::settings::{clean_startup_folders, NewTab, SecondPane, Settings, Startup, ICON_SIZE_MAX, ICON_SIZE_MIN, PANE_MAX, PANE_MIN, SIDEBAR_MAX, SIDEBAR_MIN, SPLIT_MAX, SPLIT_MIN};
use feather_core::view::ViewMode;
use feather_core::workspace::{CloseResult, DualChange, Side, TabId, Workspace};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, Ordering};
use std::sync::Arc;

// 依功能拆開的部分（都是 `impl App` 或分頁的狀態；這裡是主視窗本體：建立、布局、繪製、狀態同步與命令）
mod config;
mod fileactions;
pub(in crate::win) use fileactions::InUse;
mod keys;
mod mediacols;
mod nav;
mod network;
pub(super) use network::computer_names;
mod notes;
mod sizecol;
pub(in crate::win) use sizecol::{changed_folders, transfer_changes, SizeColumn};
mod search;
mod recycle;
mod suggest;
mod tab;
mod tabmgr;
mod detach;
pub(super) use detach::run_detached;
mod drivespage;
mod inspect;
mod winproc;

pub(super) use tab::{Baked, HistoryView, Tab, ViewState, HISTORY_SELECT_MAX};
use keys::pretranslate;
use winproc::main_proc;

pub const WM_APP_WORKER: u32 = WM_APP + 1;
pub const WM_APP_OPEN: u32 = WM_APP + 2;
pub const WM_APP_TREE_RESET: u32 = WM_APP + 3;
pub const WM_APP_RENAME: u32 = WM_APP + 4;
/// 搜尋框得到或失去焦點後，焦點轉移完成時再決定要不要收合。
pub const WM_APP_SEARCH: u32 = WM_APP + 5;
/// 選取剛建立的項目並進入改名（「新增資料夾」、Windows 的「新增 ▸」）。`lparam` 是 `Box<NewItem>`。
/// 用貼出去的訊息：在按鈕或選單的點擊處理裡直接開始編輯，滑鼠放開、焦點轉移時編輯框會馬上被收掉。
pub const WM_APP_BEGIN_RENAME: u32 = WM_APP + 18;
/// 清單的選取改了（`wparam` 是哪一欄）：同一輪訊息裡的多次通知合併成一次再更新狀態列等（見 `App::selection_changed`）
pub const WM_APP_SELECTION: u32 = WM_APP + 19;
/// 另一個 Stillfeather 視窗拖過來的分頁收下了（見 detach.rs）
pub const WM_APP_MERGE: u32 = WM_APP + 23;
/// 設定 › 意見回報關掉設定視窗後才寄好：在狀態列說明結果（見 settings_dialog::send_feedback）
pub const WM_APP_FEEDBACK: u32 = WM_APP + 24;
/// 改名時按 Tab：上一個存完（或沒有改）之後改下一個
pub const WM_APP_RENAME_NEXT: u32 = WM_APP + 25;
/// 點了路徑列建議清單的一列（wparam＝第幾列）
pub const WM_APP_SUGGEST: u32 = WM_APP + 26;
/// 側欄兩個釘選組成新標籤：問名稱（見 tree.rs）
pub const WM_APP_PIN_GROUP: u32 = WM_APP + 29;

/// 快速前往的來源：最近去過的（新到舊）、釘選的（路徑, 名稱）
type QuickSources = (Vec<String>, Vec<(String, String)>);

/// [`WM_APP_BEGIN_RENAME`] 的內容
pub struct NewItem {
    /// 項目所在的分頁；None：畫面上正顯示它所在資料夾的分頁（作用中的那一欄優先）
    pub tab: Option<TabId>,
    pub path: String,
    /// 進入改名（否則只選取）
    pub edit: bool,
    /// Windows「新增 ▸」剛建立的：記成可以用 Ctrl+Z 刪掉的操作
    pub created: bool,
}
pub const TIMER_DRIVES: usize = 2;
/// 執行 Windows 右鍵選單的命令後，稍後再重新整理一次（有些命令在背景完成）。
pub const TIMER_SHELL_REFRESH: usize = 3;
/// 搜尋按鈕展開／收合動畫
pub const TIMER_SEARCH: usize = 5;
/// 狀態列的「Ctrl+Z 可復原」提示用重點色顯示一段時間，時間到換回一般顏色
pub const TIMER_FOOTER_HOT: usize = 18;
/// 按著滑鼠拖曳選取（框選）時，狀態列等隔一下才跟上選取
pub const TIMER_SELECTION: usize = 19;
/// 更新後跳出「已更新到 …」視窗：主視窗顯示、沒有在忙時才跳（見 `on_whats_new_timer`）
pub const TIMER_WHATS_NEW: usize = 21;
/// 視窗在最前面時定時讀磁碟的剩餘空間（見 `refresh_drive_space`）
pub const TIMER_SPACE: usize = 22;
/// 細線捲軸淡出（見 scrollbar.rs）
pub const TIMER_SCROLLBAR: usize = 25;
/// 拖放交給 Windows 後，等它搬完才讓備註跟過去（見 app/notes.rs）
pub const TIMER_NOTES: usize = 26;
/// 「網路」頁開著時隔一陣子重讀（裝置是陸續找到的）
pub const TIMER_NETWORK: usize = 27;
/// 背景的 Windows 右鍵命令太久沒回報（見 app/config.rs 的 `run_shell_command`）
pub const TIMER_SHELL_HOLD: usize = 28;
const SHELL_HOLD_MS: u32 = 60_000;
const SPACE_MS: u32 = 3000;
/// 網路磁碟的剩餘空間最多隔這麼久讀一次
const REMOTE_SPACE_SECS: u64 = 30;

/// 一輪背景讀取磁碟空間的狀態
#[derive(Default)]
struct SpaceRead {
    busy: bool,
    /// 讀完再讀一次（讀取中檔案作業剛好完成）
    again: bool,
    at: Option<std::time::Instant>,
}

/// 「已更新到 …」視窗最多介紹幾版、幾項（多的按「看所有新功能」看）
const WHATS_NEW_RELEASES: usize = 3;
const WHATS_NEW_ITEMS: usize = 12;
/// 「Ctrl+Z 可復原」用重點色顯示多久（毫秒）：刪除、移動不再確認，提示要夠顯眼
const FOOTER_HOT_MS: u32 = 8000;
/// 最多記住幾個剛關掉的分頁
const CLOSED_TABS_MAX: usize = 20;

/// 剛關掉的分頁：Ctrl+Shift+T 重新開啟時放回原處
struct ClosedTab {
    side: Side,
    index: usize,
    path: String,
    back: Vec<String>,
    forward: Vec<String>,
    select: Vec<String>,
}

pub mod id {
    pub const BACK: u16 = 100;
    pub const FORWARD: u16 = 101;
    pub const UP: u16 = 102;
    pub const REFRESH: u16 = 103;
    pub const ADDRESS: u16 = 104;
    pub const QUERY: u16 = 105;
    pub const CLEAR: u16 = 108;
    pub const SEARCH: u16 = 109;
    /// 收合、展開側欄
    pub const SIDEBAR: u16 = 110;
    /// 上方功能列下緣的收合小箭頭
    pub const TOOLBAR: u16 = 111;
    pub const NEW_FOLDER: u16 = 120;
    pub const CUT: u16 = 121;
    pub const COPY: u16 = 122;
    pub const PASTE: u16 = 123;
    pub const RENAME: u16 = 124;
    pub const DELETE: u16 = 125;
    pub const DUAL: u16 = 126;
    pub const COPY_ACROSS: u16 = 127;
    pub const HIDDEN: u16 = 128;
    pub const PROPERTIES: u16 = 129;
    pub const SETTINGS: u16 = 130;
    pub const HELP: u16 = 131;
    /// 標題列右側的「排序」「檢視」下拉選單按鈕
    pub const SORT_MENU: u16 = 133;
    pub const VIEW_MENU: u16 = 134;
    /// 復原（Ctrl+Z）
    pub const UNDO: u16 = 135;
    /// 快速預覽（空白鍵）
    pub const QUICKLOOK: u16 = 136;
    /// 搜尋膠囊裡的「範圍」選單（只搜這個資料夾／含子資料夾／整台電腦）
    pub const SEARCH_SCOPE: u16 = 137;
    pub const SCOPE_HERE: u16 = 138;
    pub const SCOPE_SUBFOLDERS: u16 = 139;
    pub const SCOPE_COMPUTER: u16 = 140;
    /// 右上角的「預覽窗格」按鈕（Alt+P），也在「檢視 › 顯示」裡
    pub const PREVIEW_PANE: u16 = 141;
    pub const LIST_LEFT: u16 = 150;
    pub const LIST_RIGHT: u16 = 151;
    pub const TREE: u16 = 152;
    pub const OPEN: u16 = 200;
    pub const OPEN_NEW_TAB: u16 = 201;
    pub const OPEN_LOCATION: u16 = 202;
    pub const COPY_PATH: u16 = 203;
    pub const ADD_FAVORITE: u16 = 204;
    pub const REMOVE_FAVORITE: u16 = 205;
    pub const SELECT_ALL: u16 = 206;
    /// 拖放到側欄「常用位置」後，稍後加入（見 dragdrop.rs）
    pub const PIN_DROPPED: u16 = 207;
    /// 右鍵選單的「在這裡開啟 PowerShell 視窗」
    pub const OPEN_POWERSHELL: u16 = 208;
    /// 右鍵選單的「移到新資料夾…」
    pub const MOVE_TO_NEW_FOLDER: u16 = 209;
    /// 資源回收筒右鍵選單的「還原」（見 recycle.rs）
    pub const RESTORE: u16 = 211;
    /// 「清空資源回收筒」：回收筒畫面的按鈕與右鍵選單、側欄的右鍵選單
    pub const EMPTY_BIN: u16 = 212;
    /// 右鍵選單的「新增備註／編輯備註」
    pub const EDIT_NOTE: u16 = 213;
    /// 「網路」的右鍵選單：對應、中斷網路磁碟機，Windows 的進階共用設定
    pub const MAP_DRIVE: u16 = 214;
    pub const DISCONNECT_DRIVE: u16 = 215;
    pub const SHARING_SETTINGS: u16 = 216;
    /// 精簡右鍵選單的「顯示其他選項」
    pub const MORE_OPTIONS: u16 = 217;
    pub const TAB_NEW: u16 = 220;
    pub const TAB_DUPLICATE: u16 = 221;
    pub const TAB_MOVE_LEFT: u16 = 222;
    pub const TAB_MOVE_RIGHT: u16 = 223;
    pub const TAB_CLOSE: u16 = 224;
    /// 分頁右鍵的「複製路徑」：複製那個分頁的資料夾（不掛 Ctrl+Shift+C，那個快速鍵複製的是選取的項目）
    pub const TAB_COPY_PATH: u16 = 225;
    /// 檢視模式：VIEW_FIRST + 0～7（順序同 feather_core::view::ALL）
    pub const VIEW_FIRST: u16 = 240;
    pub const SORT_NAME: u16 = 250;
    pub const SORT_SIZE: u16 = 251;
    pub const SORT_TYPE: u16 = 252;
    pub const SORT_DATE: u16 = 253;
    pub const SORT_LOCATION: u16 = 254;
    pub const SORT_ASC: u16 = 255;
    pub const SORT_DESC: u16 = 256;
    /// 排序選單的「資料夾一律排在最前面」
    pub const SORT_FOLDERS_ON_TOP: u16 = 257;
    pub const SORT_RELEVANCE: u16 = 258;
    /// 排序選單的屬性欄：拍攝日期、尺寸、長度
    pub const SORT_TAKEN: u16 = 259;
    pub const SORT_DIMENSIONS: u16 = 268;
    pub const SORT_DURATION: u16 = 269;
    pub const SORT_NOTE: u16 = 276;
    /// 篩選籤「日期」選單：不限、DATE_PRESETS（281…）、自訂範圍
    pub const DATE_ANY: u16 = 280;
    pub const DATE_FIRST: u16 = 281;
    pub const DATE_CUSTOM: u16 = 287;
    /// 篩選籤「大小」選單：不限、SIZE_PRESETS（291…）、自訂
    pub const SIZE_ANY: u16 = 290;
    pub const SIZE_FIRST: u16 = 291;
    pub const SIZE_CUSTOM: u16 = 296;
    pub const SHOW_COMPACT: u16 = 260;
    pub const SHOW_EXTENSIONS: u16 = 261;
    /// 把目前的檢視設為所有資料夾的檢視（清掉個別資料夾的記錄）
    pub const VIEW_APPLY_ALL: u16 = 262;
    /// 「檢視 › 名稱欄回到自動寬度」
    pub const NAME_WIDTH_AUTO: u16 = 210;
    /// 「檢視 › 顯示 › 相片資料夾用大圖示」
    pub const SHOW_MEDIA_ICONS: u16 = 263;
    /// 「檢視 › 文字大小」：TEXT_SIZE_FIRST + 0～3（順序同 feather_core::settings::TEXT_SIZES）
    pub const TEXT_SIZE_FIRST: u16 = 264;
    /// 選擇器（見 picker.rs）：確定、取消、改用 Windows 視窗、檔案類型選單、檔名欄
    pub const PICK_OK: u16 = 270;
    pub const PICK_CANCEL: u16 = 271;
    pub const PICK_SYSTEM: u16 = 272;
    pub const PICK_TYPE: u16 = 273;
    pub const PICK_NAME: u16 = 274;
    /// 「檢視 › 顯示 › 資料夾大小」
    pub const SHOW_FOLDER_SIZES: u16 = 275;
    /// 檔案類型選單的項目：PICK_TYPE_FIRST + 第幾個類型
    pub const PICK_TYPE_FIRST: u16 = 300;
}

// ---------------------------------------------------------------- 全域存取

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
/// 第一個資料夾已經顯示（啟動時間只記一次）
static FIRST_FOLDER_SHOWN: AtomicBool = AtomicBool::new(false);
static MAIN: AtomicIsize = AtomicIsize::new(0);

/// UI 執行緒專用。Win32 訊息會重入，所以以原始指標保存唯一的 App。
pub(super) fn app_opt() -> Option<&'static mut App> {
    unsafe { APP.load(Ordering::Acquire).as_mut() }
}

pub(super) fn app() -> &'static mut App {
    app_opt().expect("App 尚未建立")
}

/// 按鈕提示文字的視窗（沒有主視窗時是 0）
pub(super) fn tooltip() -> HWND {
    app_opt().map_or(0, |a| a.tooltip)
}

pub(super) fn shortcut_command(id: u16) -> Option<keymap::Cmd> {
    use keymap::Cmd::*;
    Some(match id {
        id::TAB_NEW => NewTab, id::TAB_CLOSE => CloseTab, id::TAB_MOVE_LEFT => MoveTabLeft, id::TAB_MOVE_RIGHT => MoveTabRight,
        id::SIDEBAR => ToggleSidebar, id::TOOLBAR => ToggleToolbar, id::BACK => Back, id::FORWARD => Forward, id::UP => Up, id::REFRESH => Refresh, id::SEARCH => Search, id::DUAL => ToggleDual,
        id::SETTINGS => Settings, id::UNDO => Undo, id::OPEN => Open, id::COPY => Copy, id::CUT => Cut, id::PASTE => Paste,
        id::DELETE => Delete, id::RENAME => Rename, id::NEW_FOLDER => NewFolder, id::COPY_PATH => CopyPath,
        id::PROPERTIES => Properties, id::SELECT_ALL => SelectAll, id::HELP => Help, id::QUICKLOOK => Preview, id::PREVIEW_PANE => PreviewPane,
        c if (id::VIEW_FIRST..id::VIEW_FIRST + 8).contains(&c) => View((c - id::VIEW_FIRST + 1) as u8),
        _ => return None,
    })
}

pub fn main_hwnd() -> HWND {
    MAIN.load(Ordering::Acquire)
}

pub fn theme() -> &'static Theme {
    theme_opt().expect("App 尚未建立")
}

/// 沒有主視窗的程序（例如檔案總管的「檔案使用中」補充對話方塊，見 inuse.rs）用的主題
static STANDALONE_THEME: AtomicPtr<Theme> = AtomicPtr::new(std::ptr::null_mut());

/// 沒有主視窗的程序：依設定建立主題，之後的對話方塊（dialog.rs）照樣跟著主題與文字大小
pub(super) fn init_standalone_theme() {
    let (settings, _) = load_settings();
    let theme = Theme::new(&settings, unsafe { GetDpiForSystem() });
    STANDALONE_THEME.store(Box::into_raw(Box::new(theme)), Ordering::Release);
}

/// 主視窗建立前（例如啟動失敗）沒有主題可用。
pub fn theme_opt() -> Option<&'static Theme> {
    app_opt().map(|a| &a.theme).or_else(|| unsafe { STANDALONE_THEME.load(Ordering::Acquire).as_ref() })
}

/// 工具列「刪除」在 action_buttons 裡的位置（順序同 create_children）
const DELETE_BUTTON: usize = 5;

/// 功能列小箭頭的圖示與名稱（展開時朝上、收合時朝下）
fn toolbar_arrow(collapsed: bool) -> (char, &'static str) {
    if collapsed {
        (glyph::SORT_DOWN, tr!("展開功能列", "Show the toolbar", "ツールバーを表示する"))
    } else {
        (glyph::SORT_UP, tr!("收合功能列", "Hide the toolbar", "ツールバーを非表示"))
    }
}

/// 工具列「刪除」的提示；在資源回收筒裡是永久刪除
fn delete_tip(in_bin: bool) -> &'static str {
    if in_bin {
        tr!("永久刪除", "Delete permanently", "完全に削除")
    } else {
        tr!("刪除到資源回收筒；按住 Shift 永久刪除", "Delete to Recycle Bin; hold Shift to delete permanently", "ごみ箱へ削除します。Shiftキーを押しながら操作すると完全に削除されます")
    }
}

/// Windows 的資源回收筒設定「顯示刪除確認對話方塊」有沒有勾（SHELLSTATE 的 fNoConfirmRecycle 是 0）。
/// Windows 10／11 預設不勾：丟資源回收筒不再先問。
fn recycle_needs_confirm() -> bool {
    // SHELLSTATE 前面是一串 BOOL 位元欄位：fShowAllObjects、fShowExtensions、fNoConfirmRecycle…
    // 結構實際大小約 36 位元組，給足夠大的緩衝區
    let mut state = [0u32; 16];
    unsafe {
        SHGetSetSettings(state.as_mut_ptr() as *mut std::ffi::c_void, SSF_NOCONFIRMRECYCLE, 0);
    }
    state[0] & (1 << 2) == 0
}

/// 資料夾清單的狀態文字（項目數、無法讀取的項目數）。
pub(super) fn folder_status(count: usize, skipped: usize) -> String {
    trn!(count; "{} 個項目", "{} item", "{} items", "{} 件", group_digits(count as u64)) + &if skipped > 0 { trf!("  ·  {} 個無法讀取", "  ·  {} unreadable", "  · {}件読み取り不可", skipped) } else { String::new() }
}

/// 背景工作把結果交回 UI 執行緒。
pub enum WorkerMsg {
    Detached(TabId, u64, Result<(), String>),
    /// `gone_to`：讀不到而且資料夾已經不在了，最近一個還在的上層（見 on_dir）
    Dir { tab: TabId, generation: u64, path: String, kind: NavKind, result: Result<Listing, FsError>, gone_to: Option<String> },
    /// [`App::navigate_or_reveal`] 要開的位置其實是檔案：改開它所在的資料夾並選取它
    NotFolder { tab: TabId, generation: u64, path: String, kind: NavKind },
    /// 自動重新整理的重新讀取（見 watch.rs）；`gone_to`：資料夾已不在時，還在的上一層
    AutoDir { tab: TabId, generation: u64, path: String, result: Result<Listing, FsError>, gone_to: Option<String> },
    SearchBatch { tab: TabId, generation: u64, entries: Vec<Entry>, scanned: usize, skipped: usize },
    SearchDone { tab: TabId, generation: u64, result: Result<SearchSummary, FsError> },
    /// 最近使用的檔案讀好了（由新到舊，見 recent.rs）
    Recent { tab: TabId, generation: u64, entries: Vec<Entry> },
    /// 資源回收筒讀好了（見 recyclebin.rs）：清單項目、每一項的紀錄、是否超過上限
    Recycle { tab: TabId, generation: u64, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool },
    /// 資源回收筒自動重新讀取的結果（有變才換掉清單，見 watch.rs）
    RecycleAuto { tab: TabId, generation: u64, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool },
    /// 一個資料夾的大小算好了（清單「大小」欄或狀態列，見 win/foldersize.rs）
    FolderSize(crate::win::foldersize::Done),
    /// 一個磁碟的剩餘空間讀好了；這一輪（本機或網路磁碟）都讀完了（見 refresh_drive_space）
    DriveSpace { root: String, space: Option<(u64, u64)>, label: Option<String> },
    DriveSpaceDone { remote: bool },
    Tree { item: HTREEITEM, token: u64, result: Result<FolderListing, FsError> },
    /// 側欄的資料夾有沒有子資料夾（決定畫不畫展開箭頭）
    TreeArrows { show_hidden: bool, found: Vec<(String, bool)> },
    /// 麵包屑的子資料夾選單讀好了（見 crumbmenu.rs）
    CrumbMenu { token: u64, result: Result<MenuFolders, FsError> },
    Preview { generation: u64, path: String, result: Result<preview::Loaded, FsError> },
    FileOp(OpReport),
    /// 資源回收筒的「還原」做完了（`created` 是放回原位置的項目）
    Restored(OpReport),
    /// 資源回收筒的「永久刪除」做完了
    Purged(OpReport),
    /// 「清空資源回收筒」做完了（HRESULT）
    Emptied(i32),
    /// 目前接著的手機、相機等（見 scan_devices）
    Devices(Vec<super::device::Device>),
    /// 手機上的檔案複製到電腦了（開啟或選取用，見 copy_from_device）
    DeviceCopied { result: Result<Vec<String>, String>, pick: bool },
    Update(super::update::Event),
}

pub fn post(msg: WorkerMsg) {
    let hwnd = main_hwnd();
    let p = Box::into_raw(Box::new(msg));
    unsafe {
        if hwnd == 0 || PostMessageW(hwnd, WM_APP_WORKER, 0, p as LPARAM) == 0 {
            drop(Box::from_raw(p));
        }
    }
}

pub fn tab_model(side: Side) -> tabs::Model {
    let a = app();
    let g = a.ws.group(side);
    tabs::Model {
        titles: g
            .tabs
            .iter()
            .map(|id| match a.tabs.get(id) {
                Some(t) if t.recycle.is_some() => tr!("資源回收筒", "Recycle Bin", "ごみ箱").to_string(),
                Some(t) if t.recent => tr!("最近使用", "Recent", "最近").to_string(),
                Some(t) => a.location_title(&t.display_path()),
                None => String::new(),
            })
            .collect(),
        icons: g.tabs.iter().map(|id| tab_icon(a.tabs.get(id), a.theme.windows_icons)).collect(),
        selected: g.selected,
        outline: a.card_border(side.index()),
    }
}

/// 分頁列（拖曳分頁到另一欄時找目標）。單欄時右欄的分頁列不算（回傳 0）。
/// 這個視窗的分頁可以拖到另一個 Stillfeather 視窗（見 tabs::peer_at）：獨立視窗都可以（移走最後一個就關掉），
/// 主視窗要有兩個以上的分頁（唯一的分頁拖走就是移動視窗）；選擇器沒有分頁
pub fn tab_can_leave() -> bool {
    app_opt().is_some_and(|a| !a.picker_mode() && (a.detached || a.ws.tab_count() > 1))
}

/// 單欄而且只有一個分頁：拖出視窗是移動視窗（見 detach.rs 的 detach_tab）
pub fn sole_tab() -> bool {
    app_opt().is_some_and(|a| a.ws.group(Side::Left).tabs.len() == 1 && !a.ws.dual)
}

pub fn tab_strip(side: Side) -> HWND {
    match app_opt() {
        Some(a) if side == Side::Left || a.ws.dual => a.strips[side.index()],
        _ => 0,
    }
}

/// 分頁標題前面的圖示：`windows` 是圖示樣式用 Windows 的
fn tab_icon(tab: Option<&Tab>, windows: bool) -> tabs::TabIcon {
    use super::tree::Place;
    let (glyph, place) = match tab {
        Some(t) if t.display_path() == paths::DRIVES_PAGE && !t.search_mode => (glyph::THIS_PC, Some(Place::ThisPc)),
        Some(t) if t.display_path() == paths::NETWORK_PAGE && !t.search_mode => (glyph::NETWORK, Some(Place::Network)),
        Some(t) if paths::unc_server(&t.display_path()).is_some() && !t.search_mode => (glyph::MONITOR, Some(Place::Computer)),
        Some(t) if t.recent => (glyph::HISTORY, Some(Place::Recent)),
        Some(t) if t.recycle.is_some() => (glyph::DELETE, Some(Place::RecycleBin)),
        // 搜尋結果不是某個位置：兩種樣式都是放大鏡
        Some(t) if t.search_mode => (glyph::SEARCH, None),
        Some(_) => (glyph::FOLDER, Some(Place::Folder)),
        None => (glyph::FOLDER, None),
    };
    let system = place.filter(|_| windows).map(|place| {
        let path = tab.map(Tab::display_path).unwrap_or_default();
        let place = if place == Place::Folder { super::tree::folder_place(&path) } else { place };
        super::placeicons::source(place, &path, false)
    });
    tabs::TabIcon { glyph, system }
}

pub fn chip_model() -> chips::Model {
    app().chips_model()
}

pub fn crumb_model() -> Vec<(String, String)> {
    let path = app().active_tab().map(Tab::display_path).unwrap_or_default();
    if path == paths::DRIVES_PAGE {
        return vec![(paths::drives_page_title().into(), path)];
    }
    paths::segments(&path)
}

/// 麵包屑哪一段的子資料夾選單開著（那一段的箭頭朝下）
pub fn crumb_menu_segment() -> Option<usize> {
    app_opt().and_then(|a| crumbmenu::segment(&a.crumb_menu))
}

// ---------------------------------------------------------------- 分頁狀態

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavKind {
    Normal,
    NoHistory,
    /// 上一頁、下一頁走幾步（按鈕與快速鍵是 1；按右鍵從清單挑可以一次走好幾步）
    Back(u16),
    Forward(u16),
}

// ---------------------------------------------------------------- 樹狀節點

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum NodeKind {
    Header,
    Favorite { custom: bool },
    Drive,
    /// 手機等沒有磁碟代號的裝置（見 win/device.rs）
    Device,
    Folder,
    Info,
    /// 「最近使用的檔案」（Windows 的最近清單；見 recent.rs）
    Recent,
    /// 「資源回收筒」（見 recyclebin.rs）
    Recycle,
    /// 「本機」：所有磁碟和剩餘空間（見 app/drivespage.rs）
    ThisPc,
    /// 「網路」：區域網路上的電腦和裝置（見 win/network.rs）
    Network,
}

pub(super) struct Node {
    pub path: String,
    pub kind: NodeKind,
    pub loaded: bool,
    pub token: u64,
}

// ---------------------------------------------------------------- 布局

#[derive(Default, Clone)]
pub(super) struct Layout {
    /// 左側全高的側欄卡片
    pub sidebar: RECT,
    pub brand: RECT,
    /// 側欄標頭裡的圖示、名稱（不顯示名稱時是空的）與它們垂直置中的範圍（見 feather_core::brand::header）
    pub logo: RECT,
    pub brand_name: RECT,
    pub brand_band: (i32, i32),
    pub sidebar_splitter: RECT,
    pub content_left: i32,
    pub content_right: i32,
    /// 第一列中段：路徑列與搜尋共用的範圍
    pub top_row: RECT,
    pub crumbs: RECT,
    /// 搜尋膠囊目前的外框（收合時是圓形按鈕的位置）
    pub search: RECT,
    pub strips: [RECT; 2],
    pub chips: RECT,
    /// 動作列哪些按鈕顯示文字；篩選籤放不下時依序拿掉
    pub action_labels: ActionLabels,
    /// 檔案清單卡片
    pub panes: [RECT; 2],
    /// 兩欄清單看得到的範圍，以及有沒有留橫的捲軸（見 scrollbar.rs）
    pub lists: [RECT; 2],
    pub hbar: [bool; 2],
    pub pane_splitter: Option<RECT>,
    /// 右側的預覽窗格（卡片，沒開或放不下時是空的）和它左邊可以拖寬度的縫
    pub inspector: RECT,
    pub inspector_splitter: Option<RECT>,
    /// 底部的單行狀態列（選擇器是檔名欄與按鈕）
    pub footer: RECT,
    /// 狀態列右邊的檢視按鈕（沒有要顯示的按鈕時是空的；「本機」頁上收起來）
    pub status_views: RECT,
    /// 第一次開啟時狀態列上方的「三個小技巧」卡片（沒有顯示時是空的）
    pub welcome: RECT,
}

/// 動作列的按鈕要不要帶文字。空間不夠時先拿掉「排序」「檢視」的文字（圖示和箭頭就認得出來），
/// 再拿掉「新增資料夾」的；文字仍是提示與螢幕閱讀器名稱。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ActionLabels {
    #[default]
    All,
    NewFolderOnly,
    None,
}

/// 第一列中段的計算結果：路徑列、搜尋外框，以及要搬動的子視窗。
struct TopRow {
    crumbs: RECT,
    search: RECT,
    windows: Vec<(HWND, RECT, bool)>,
}

/// 一次搬動多個子視窗（同時決定顯示或隱藏）。
fn move_windows(pos: &[(HWND, RECT, bool)]) {
    unsafe {
        let mut hdwp = BeginDeferWindowPos(pos.len() as i32);
        for (hwnd, r, visible) in pos {
            if *hwnd == 0 {
                continue;
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | if *visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            if hdwp != 0 {
                hdwp = DeferWindowPos(hdwp, *hwnd, 0, r.left, r.top, r.width().max(0), r.height().max(0), flags);
            } else {
                SetWindowPos(*hwnd, 0, r.left, r.top, r.width().max(0), r.height().max(0), flags);
            }
        }
        if hdwp != 0 {
            EndDeferWindowPos(hdwp);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Sidebar,
    Split,
    /// 預覽窗格左邊的分隔線
    Inspector,
}

/// 底部狀態列左側：主要文字（項目數或「已選取 N 個項目」）與細節。
#[derive(Default)]
struct FooterInfo {
    title: String,
    detail: String,
    /// 細節後面接一個「清除篩選」連結（有篩選條件時）
    link: bool,
}

// ---------------------------------------------------------------- App

pub struct App {
    pub hwnd: HWND,
    pub theme: Theme,
    pub settings: Settings,
    pub(super) ws: Workspace,
    pub(super) tabs: HashMap<TabId, Tab>,
    pub(super) bound: [Option<TabId>; 2],
    pub(super) lists: [HWND; 2],
    /// 「本機」頁的磁碟卡片：和清單同一個位置，二選一顯示（見 app/drivespage.rs）
    pub(super) drive_views: [HWND; 2],
    /// 「網路」頁自動重讀到第幾次（見 app/network.rs）
    network_step: usize,
    pub(super) pane_status: [HWND; 2],
    pub(super) strips: [HWND; 2],
    pub(super) crumbs: HWND,
    chips: HWND,
    pub(super) tree: HWND,
    pub(super) address: HWND,
    pub(super) query: HWND,
    pub(super) sidebar_btn: HWND,
    /// 狀態列右邊的檢視按鈕（順序同 feather_core::view::ALL；顯示哪幾個照設定）
    pub(super) status_view_btns: [HWND; 8],
    back_btn: HWND,
    /// 收合側欄的圖示字型（邊長、字型），見 tree/rail.rs
    pub(super) rail_font: (i32, HFONT),
    /// 收合側欄上正在顯示名稱提示的那一列（0 是沒有）
    pub(super) rail_tip: HTREEITEM,
    forward_btn: HWND,
    up_btn: HWND,
    refresh_btn: HWND,
    clear_btn: HWND,
    /// 搜尋膠囊裡的「範圍 ▾」選單按鈕（文字是目前的範圍，見 `sync_search_cue`）
    scope_btn: HWND,
    /// 範圍選了「整台電腦」（新的搜尋都套用；「含子資料夾」記在各分頁的 `recursive`）
    search_global: bool,
    /// 搜尋框目前的淡色提示（跟著搜尋範圍變，見 `sync_search_cue`）
    search_cue: String,
    /// 搜尋框裡的「範圍 ▾」收起來了（資源回收筒裡只有篩選，沒有範圍可選）
    scope_hidden: bool,
    /// 收合時代表搜尋的圓形按鈕
    search_btn: HWND,
    /// 右上角的圓形按鈕（雙欄、隱藏項目、深淺色、設定）
    top_buttons: Vec<HWND>,
    /// 標題列右側的動作（新增資料夾、剪下、複製…）
    action_buttons: Vec<HWND>,
    /// 資源回收筒畫面的「清空回收筒」：放在「新增資料夾」的位置，兩個只顯示一個
    empty_btn: HWND,
    /// 上方功能列下緣中間的小箭頭：收合、展開功能列（選擇器沒有）
    toolbar_btn: HWND,
    /// 工具列目前是不是資源回收筒的樣子（刪除鈕的提示跟著換，見 update_action_states）
    bin_toolbar: std::cell::Cell<bool>,
    dual_btn: HWND,
    /// 「排序」「檢視」下拉選單按鈕
    pub(super) sort_btn: HWND,
    pub(super) view_btn: HWND,
    help_btn: HWND,
    /// 不顯示側欄的圖示與名稱時，說明按鈕改放在右上角（`top_buttons` 的第一個）
    help_top: HWND,
    /// 側欄標頭的圖示（貓頭鷹或自訂的圖片）與產生時的（寬, 高, 自訂圖片的版本）；大小或圖片換了才重建
    brand_icon: HICON,
    brand_icon_key: (i32, i32, u32),
    /// 自訂的側欄圖示（設定的 CustomLogo，見 feather_core::brand）與它的版本（換圖片時加一）
    logo: Option<feather_core::brand::Logo>,
    logo_gen: u32,
    /// 設定視窗開著、已經預覽過時：開啟設定前原本的設定（取消時改回去，見 config.rs 的 `preview_settings`）
    settings_backup: Option<Settings>,
    /// 側欄標頭的草書字樣（圖示）、它的寬高，以及產生時的（可用寬, 可用高, 墨色）
    wordmark: (HICON, i32, i32),
    wordmark_key: (i32, i32, u32),
    tooltip: HWND,
    /// 所在位置被截斷時，在那一格下方顯示完整位置的提示（見 pane.rs 的 `update_location_tip`）
    pub(super) loc_tip: HWND,
    /// 提示目前顯示的是哪一欄的哪一列
    pub(super) loc_tip_at: Option<(Side, usize, usize)>,
    /// 詳細資料檢視中滑鼠下的那一列（各欄）。懸停由 Stillfeather 自己追蹤、不讓清單知道（見 pane.rs 的
    /// `set_list_hot`）：清單自己換懸停項目時，會先在畫面上畫一格只有底色、沒有文字的列，看起來會閃一下
    pub(super) list_hot: [Option<usize>; 2],
    /// 清單空著時中間的按鈕（「清除篩選」…；各欄，沒有顯示時是 None，見 pane.rs 的 paint_empty_message）
    pub(super) empty_clear: [Option<(RECT, super::pane::EmptyButton)>; 2],
    pub(super) icons: Icons,
    pub(super) nodes: HashMap<HTREEITEM, Node>,
    pub(super) node_token: u64,
    pub(super) show_hidden: bool,
    /// 每個資料夾記住的檢視模式
    pub(super) views: FolderViews,
    /// 並排、內容檢視每格要不要多一行備註（見 pane.rs 的 fit_tiles）
    pub(super) tile_notes: [std::cell::Cell<bool>; 2],
    /// 使用者寫的備註（清單的「備註」欄，見 app/notes.rs）
    pub(in crate::win) note_store: notes::NoteStore,
    /// 兩欄目前套用的檢視模式（依各自顯示的資料夾）
    pub(super) view: [ViewMode; 2],
    pub(super) op_busy: bool,
    footer: String,
    footer_sticky: bool,
    /// 狀態列提示用重點色顯示到這個時候（anim::now()，毫秒）
    footer_hot_until: f64,
    footer_info: FooterInfo,
    /// 狀態列上「清除篩選」的位置（畫的時候記下，按下時判斷）
    footer_link: Option<RECT>,
    /// 更新後第一次開啟：狀態列右邊顯示「已更新到 0.2.0 · 看看新功能」（版本號；見 `check_whats_new`），
    /// 點「看看新功能」開說明的「新功能」後收起
    whats_new: Option<String>,
    /// 「看看新功能」的位置（畫出來時才有）
    whats_new_link: Option<RECT>,
    /// 更新後要跳出「已更新到 …」視窗：上次開的版本（裡面的 None：不知道，0.1.8 以前）
    whats_new_popup: Option<Option<String>>,
    /// 顯示「三個小技巧」卡片（主視窗、設定的 `WelcomeTips`；按 × 關掉，見 `dismiss_welcome`）
    welcome: bool,
    /// 小技巧卡片的 × 的位置（畫出來時才有）
    welcome_close: Option<RECT>,
    /// 狀態列正在算大小的資料夾（路徑鍵與取消旗標；換了選取就取消）
    folder_size_job: Option<(String, Arc<AtomicBool>)>,
    /// 這次算狀態列時有選取一個資料夾（沒有時取消正在算的大小）
    folder_size_touched: bool,
    /// 清單「大小」欄的資料夾大小，以及算好的結果（狀態列共用，見 app/sizecol.rs）
    pub(in crate::win) sizes: SizeColumn,
    /// 各磁碟的剩餘空間與總容量（`C:\` → (剩餘, 總共)；側欄的用量條與狀態列）
    pub(super) drive_space: HashMap<String, (u64, u64)>,
    /// 磁碟區名稱（根目錄 → 名稱；背景和剩餘空間一起讀），顯示成「Windows (C:)」
    pub(super) drive_labels: HashMap<String, String>,
    /// 背景讀磁碟空間的狀態：[本機, 網路磁碟]
    space_reads: [SpaceRead; 2],
    pub(super) layout: Layout,
    drag: Option<Drag>,
    pub(super) preview: preview::State,
    /// 右側的預覽窗格（見 inspector.rs、app/inspect.rs）
    pub(super) inspector: super::inspector::Inspector,
    /// 右上角的「預覽窗格」按鈕
    pane_btn: HWND,
    /// 麵包屑的子資料夾選單
    pub(super) crumb_menu: crumbmenu::State,
    /// 更新提醒（上次檢查、略過的版本、等待提醒的新版本）
    pub(super) updates: super::update::Ui,
    /// 滑鼠停在清單項目上的預覽
    pub(super) hover: super::pane::Hover,
    suppress_query_change: bool,
    /// 快速預覽的鍵按下的時間（訊息時間）與是哪個鍵（放開時分辨輕點）
    pub(super) preview_down_at: u32,
    pub(super) preview_vk: u32,
    /// 「雙擊空白鍵」的判斷
    pub(super) space_tap: keymap::DoubleTap,
    /// 路徑列的建議清單（第一次用到時建立）
    suggest: Option<super::suggest::List>,
    /// 路徑列是 Ctrl+P 的快速前往：打開時讀到的最近去過與釘選的資料夾
    quick_go: Option<QuickSources>,
    pub(super) updating_list: bool,
    /// 細線捲軸（見 scrollbar.rs）
    pub(super) bars: super::scrollbar::Bars,
    /// 這一欄的選取改了，狀態列等還沒跟上（見 `selection_changed`）
    pub(super) selection_dirty: [bool; 2],
    /// 上次讓狀態列等跟上選取的時間（`anim::now`）
    pub(super) selection_flushed: f64,
    /// 清單內建的框選開始了（圖示等檢視；見 `drag_selecting`）
    pub(super) builtin_marquee: [bool; 2],
    /// 視窗失去作用時記住焦點，切回來時還原（一般視窗沒有對話方塊管理員代勞）。
    last_focus: HWND,
    /// 路徑列目前是可輸入的文字框（否則顯示麵包屑）。
    address_editing: bool,
    /// 在清單或樹狀圖打字跳到項目（取代內建搜尋，找不到時不發出提示音）。
    typeahead: TypeAhead,
    /// 清單列的選取與懸停動畫；捲動位置變了就不替新出現的列播放動畫。
    pub(super) list_fx: [RowFx<usize>; 2],
    pub(super) list_top: [isize; 2],
    /// 大、中圖示檢視預設的格子大小（寬, 高）；藏著捲軸時可能加寬，見 `fit_cells`
    pub(super) icon_cell: [(i32, i32); 2],
    /// 淡化的那一列圖示下面的底色（畫完圖示後蓋上，見 list_custom_draw）
    pub(super) list_wash: [COLORREF; 2],
    pub(super) tree_fx: RowFx<HTREEITEM>,
    pub(super) tree_top: HTREEITEM,
    /// 樹狀圖自己決定的縮排比圖示格寬多少（關掉「側欄緊湊排列」時還原用）
    pub(super) tree_indent_extra: i32,
    /// 樹狀圖現在是緊湊排列的縮排
    pub(super) tree_compacted: bool,
    /// 查過沒有子資料夾、拿掉了展開箭頭的節點（見 `apply_arrows`）
    pub(super) tree_leaves: std::collections::HashSet<HTREEITEM>,
    /// 側欄反白目前對齊的位置（資料夾路徑或最近使用的檔案；見 `sync_sidebar_selection`）
    pub(super) sidebar_key: Option<String>,
    /// 最後一次在側欄的操作是用鍵盤（用鍵盤瀏覽側欄時，展開節點不把游標拉走）
    pub(super) tree_keyboard: bool,
    /// 程式自己在展開側欄的節點（不改記住的收合狀態，見 `expand_quietly`）
    pub(super) tree_auto: bool,
    /// 底部狀態列內容更新時淡入
    footer_fx: Tween,
    footer_changed: f64,
    /// 拖放中標示的放置位置：清單的資料夾列、整欄、側欄「常用位置」
    pub(super) drop_row: Option<(Side, usize)>,
    /// 詳細資料檢視的框選（按下後到放開；見 marquee.rs）
    pub(super) marquee: Option<super::marquee::Marquee>,
    pub(super) drop_pane: Option<Side>,
    pub(super) drop_pin: bool,
    /// 右鍵拖曳取消時滑鼠右鍵還按著：接下來那次放開不要跳右鍵選單
    pub(super) swallow_context_menu: bool,
    pub(super) pending_pins: Vec<(Vec<String>, Option<String>)>,
    /// 從側欄刪除的資料夾節點：刪除完成後若資料夾已不在就移除節點
    pub(super) pending_tree_delete: Option<(HTREEITEM, String)>,
    /// 側欄大標籤的拖曳排序（見 tree.rs）
    pub(super) section_drag: Option<super::tree::SectionDrag>,
    /// 在側欄拖曳資料夾釘選或換位置（見 tree.rs）
    pub(super) pin_drag: Option<super::tree::PinDrag>,
    /// 側欄拖到另一個釘選上、等著問新標籤名稱的兩個資料夾（目標, 拖的）
    pub(super) pin_group_request: Option<(String, String)>,
    /// 復原紀錄（Ctrl+Z）
    pub(super) history: feather_core::undo::History,
    /// 進行中的移動／刪除：完成後依結果寫入復原紀錄
    pub(super) op_pending: Option<super::undo::Pending>,
    /// 復原完成後要選取的項目（還原到的位置）
    pub(super) undo_select: Vec<String>,
    /// 正在就地重新命名的項目（開始編輯時記下完整路徑；清單在編輯中被重新整理或重排時，
    /// 列號會指到別的項目，結束時一律以這裡記下的路徑為準）
    pub(super) renaming: Option<(TabId, String)>,
    /// 改名時按了 Tab：接著要改的項目（完整路徑）
    pub(super) rename_next: Option<String>,
    /// 背景執行緒上還沒做完的 Windows 右鍵命令：（編號, 做完要放開、重算資料夾大小的範圍）
    shell_running: Vec<(u64, Option<feather_core::foldersize::Affected>)>,
    shell_token: u64,
    /// 名稱被拒絕、重新打開編輯框時的（原路徑, 打的字）：沒改就離開時直接放棄改名，不再跳錯誤
    pub(super) rename_rejected: Option<(String, String)>,
    /// 改名編輯框是按 Enter 結束的
    pub(super) rename_enter: bool,
    /// 改名框打開時放的字（和現在的比，判斷使用者打字了沒有）
    pub(super) rename_shown: String,
    /// 由「剪下」貼上的檔案：移動完成後清空剪貼簿（與檔案總管相同），避免再貼一次全部失敗
    pub(super) paste_cut: Option<Vec<String>>,
    /// 複製、移動開始時顯示目的地的分頁和它當時選取的項目：完成時選取沒變過，才改成選取剛貼上的項目
    paste_guard: Vec<(TabId, Vec<String>)>,
    /// 剪貼簿裡「剪下」的項目（小寫完整路徑）：清單上淡一點（見 `read_cut_files`）
    pub(super) cut_paths: HashSet<String>,
    /// 刪除完成後要選取的項目（被刪項目的下一個，鍵盤可以接著操作）
    pub(super) after_delete: Option<(TabId, String)>,
    /// 進行中的移動／刪除的來源（完成後把搜尋結果裡已不在的項目拿掉）
    op_sources: Vec<String>,
    /// 進行中的移動的目的資料夾（完成後讓顯示被搬走資料夾的分頁跟過去）
    op_dest: Option<String>,
    /// 剛關掉的分頁（最多 CLOSED_TABS_MAX 個，Ctrl+Shift+T 由後往前重新開啟）
    closed_tabs: Vec<ClosedTab>,
    detached: bool,
    detaching: Vec<TabId>,
    /// 載入中、載入完才套用篩選與搜尋的分頁：從另一個視窗移來的（bool：完成後要不要回報給啟動這個獨立視窗的程序）
    incoming_tabs: Vec<(TabId, detach::Transfer, bool)>,
    /// 另一個 Stillfeather 視窗拖過來的分頁，WM_COPYDATA 收下後在 WM_APP_MERGE 處理
    merges: Vec<detach::Transfer>,
    /// 搜尋框取得焦點時外框淡入重點色
    search_fx: Tween,
    /// 搜尋的展開程度：0 = 圓形按鈕、1 = 膠囊輸入框
    search_open: Tween,
    /// 自動重新整理：顯示中資料夾的變更通知與重新讀取排程
    pub(super) watch: super::watch::Watches,
    /// 磁碟增減通知的註冊代號（見 watch::register_drive_events）
    drive_events: u32,
    /// 插拔裝置後還要再檢查幾次磁碟清單（磁碟代號可能晚一點才指派）
    pub(super) drive_checks: u8,
    /// 接著的手機、相機等（背景找，見 scan_devices）
    pub(super) devices: Vec<super::device::Device>,
    /// 側欄上次照著排的磁碟和手機（收合的側欄收起磁碟時也記著，插拔才知道有變；見 refresh_drives）
    pub(super) tree_drives: Vec<String>,
    /// 正在找裝置；這期間又有要求時找完再找一次
    pub(super) device_scan: bool,
    pub(super) device_rescan: bool,
    /// 清單縮圖（見 thumbs.rs）
    pub(super) thumbs: super::thumbs::Thumbs,
    /// 捷徑、程式等每個檔案各自的圖示（見 fileicons.rs）
    pub(super) file_icons: super::fileicons::FileIcons,
    /// 屬性欄（拍攝日期、尺寸、長度）的背景讀取與快取（見 media.rs）
    pub(super) media_props: super::media::Loader,
    /// 選擇器模式（其他程式要開啟檔案時）；一般視窗是 None
    pub(super) picker: Option<super::picker::Picker>,
    /// 快速鍵表（預設按法加上設定檔的自訂綁定）
    pub(super) keymap: keymap::Keymap,
}

pub fn settings_path() -> Result<String, String> {
    if let Ok(custom) = std::env::var("FEATHER_SETTINGS_PATH") {
        if !custom.trim().is_empty() {
            if !paths::is_fully_qualified(&custom) {
                return Err(tr!("設定檔位置必須是完整路徑。", "The settings file location must be a full path.", "設定ファイルの場所はフルパスで指定してください。").into());
            }
            return Ok(custom);
        }
    }
    let base = std::env::var("LOCALAPPDATA").map_err(|_| tr!("找不到 %LOCALAPPDATA%。", "Can't find %LOCALAPPDATA%.", "%LOCALAPPDATA%が見つかりません。").to_string())?;
    Ok(paths::join(&feather_core::install::data_dir(&base), "settings.json"))
}

/// 啟動時（建立任何視窗之前）依設定的語言切換介面語言。讀不到設定檔時跟隨 Windows 的顯示語言。
pub fn apply_language() {
    let language = settings_path().ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| Settings::from_json(&t).ok()).map(|s| s.language).unwrap_or_default();
    feather_core::i18n::set_language(language.resolve(system_ui_langid()));
}

fn load_settings() -> (Settings, Option<String>) {
    let path = match settings_path() {
        Ok(p) => p,
        Err(e) => return (Settings::default(), Some(e)),
    };
    let error = match std::fs::read_to_string(&path) {
        Ok(text) => match Settings::from_json(&text) {
            Ok(s) => return (s, None),
            Err(e) => e,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => e.to_string(),
    };
    // 讀不懂的設定檔先備份：之後任何一次儲存都會用預設值覆寫它，常用位置等內容就找不回來了。
    let backup = format!("{path}.bak");
    let note = match std::fs::copy(&path, &backup) {
        Ok(_) => trf!("（原檔已備份為 {}）", " (the original file was backed up as {})", "（元のファイルは{}としてバックアップされました）", paths::file_name(&backup)),
        Err(_) => String::new(),
    };
    (Settings::default(), Some(trf!("設定讀取失敗，使用預設值{note}：{error}", "Couldn't read the settings, so the defaults are used{note}: {error}", "設定を読み取れなかったため、既定値を使用します{note}：{error}")))
}

/// 先寫入同資料夾的暫存檔並清空緩衝，再以改名取代，避免寫到一半損毀舊檔。
pub(super) fn write_atomic(path: &str, text: &str) -> Result<(), String> {
    write_atomic_bytes(path, text.as_bytes())
}

/// 同 [`write_atomic`]，寫入的是位元組（例如自訂的側欄圖示）
pub(super) fn write_atomic_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let dir = paths::parent(path).ok_or(tr!("檔案位置無效。", "Invalid file location.", "ファイルの場所が無効です。"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = paths::join(&dir, &format!(".feather-{}-{}.tmp", std::process::id(), unsafe { GetTickCount64() }));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|e| e.to_string())
}

// Compare the snapshot originally read by this process while holding a cross-process lock.
static LAST_SETTINGS: std::sync::Mutex<Option<Settings>> = std::sync::Mutex::new(None);
static LAST_VIEWS: std::sync::Mutex<Option<FolderViews>> = std::sync::Mutex::new(None);

/// 寫設定類的檔案前先鎖住（多個視窗、選擇器是不同的程序）；回傳的檔案關掉就解鎖
fn lock_shared(path: &str) -> Result<std::fs::File, String> {
    let dir = std::path::Path::new(path).parent().ok_or("Invalid settings path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(format!("{path}.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    Ok(lock)
}

/// 選擇器用（主視窗可能同時開著，整份蓋回去會弄丟主視窗剛改的）：鎖住、讀檔案目前的內容，
/// `merge`（上次讀到的版本、目前的內容）只把在這個程序改過的部分併進去再寫。檔案讀不懂時不寫
fn save_changes<T: Clone + Default>(path: &str, last: &std::sync::Mutex<Option<T>>, next: &T,
    parse: fn(&str) -> Result<T, String>, merge: impl FnOnce(&T, T) -> Result<String, String>) -> Result<(), String> {
    let _lock = lock_shared(path)?;
    let current = match std::fs::read_to_string(path) {
        Ok(text) => parse(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(e) => return Err(e.to_string()),
    };
    let mut previous = last.lock().unwrap();
    let base = previous.clone().unwrap_or_default();
    write_atomic(path, &merge(&base, current)?)?;
    *previous = Some(next.clone());
    Ok(())
}

fn save_shared<T: Clone + Default + PartialEq>(path: &str, last: &std::sync::Mutex<Option<T>>, next: &T,
    parse: fn(&str) -> Result<T, String>, encoded: &str) -> Result<(), String> {
    let _lock = lock_shared(path)?;
    let current = match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).unwrap_or_default(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(e) => return Err(e.to_string()),
    };
    let mut previous = last.lock().unwrap();
    if previous.as_ref().is_some_and(|old| old != &current) && current != *next {
        return Err(tr!("另一個視窗已更新設定。切回此視窗後請重試。", "Another window updated the settings. Switch back to this window and retry.", "別のウィンドウで設定が更新されました。このウィンドウに戻って再試行してください。").into());
    }
    write_atomic(path, encoded)?;
    // 記下「重新讀回來」的樣子。記憶體裡的版本有讀回來不會一樣的欄位（資料夾檢視記錄的先後編號），
    // 直接拿它比，同一個資料夾改到第三次就會被誤認成別的視窗改過，之後都存不進去
    *previous = Some(parse(encoded).unwrap_or_else(|_| next.clone()));
    Ok(())
}

pub fn write_settings(settings: &Settings) -> Result<(), String> {
    // Stillfeather 自己開的選擇器（設定視窗正開著）：不寫，免得那個設定視窗按儲存時以為設定被別的視窗改過
    if super::picker::internal() {
        return Ok(());
    }
    let mut copy = settings.clone();
    copy.validate()?;
    // 其他程式的開檔視窗：在裡面改的（隱藏項目、欄寬、釘選…）下次照樣，只併入改過的項目
    if super::picker::active() {
        return save_changes(&settings_path()?, &LAST_SETTINGS, &copy, Settings::from_json, |base, current| Settings::merge_changes(base, &copy, &current).map(|s| s.to_json()));
    }
    save_shared(&settings_path()?, &LAST_SETTINGS, &copy, Settings::from_json, &copy.to_json())
}

/// 上次關閉時的分頁（見 feather_core::session）：和設定檔放在同一個資料夾
/// 自訂的側欄圖示（在設定檔旁邊，見 feather_core::brand）
pub(super) fn logo_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, feather_core::brand::FILE_NAME))
}

/// 設定選了自訂圖示時讀出來（讀不到或格式不對就用原本的圖示）
pub(super) fn load_logo(s: &Settings) -> Option<feather_core::brand::Logo> {
    if !s.custom_logo {
        return None;
    }
    let bytes = std::fs::read(logo_path().ok()?).ok()?;
    feather_core::brand::Logo::decode(&bytes)
}

fn window_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, placement::FILE_NAME))
}

fn load_placement() -> Option<Placement> {
    let path = window_path().ok()?;
    if std::fs::metadata(&path).ok()?.len() > placement::MAX_FILE_BYTES {
        return None;
    }
    Placement::from_json(&std::fs::read_to_string(path).ok()?)
}

/// 螢幕工作區與它左上角相對於螢幕的位移（WINDOWPLACEMENT 的座標是相對於主螢幕工作區的）
fn monitor_info(mon: HMONITOR) -> MONITORINFO {
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    unsafe { GetMonitorInfoW(mon, &mut mi) };
    mi
}

fn workspace_offset() -> (i32, i32) {
    let mi = monitor_info(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) });
    (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top)
}

fn area(r: RECT) -> placement::Area {
    placement::Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn session_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, feather_core::session::FILE_NAME))
}

/// 這個獨立視窗自己的分頁記錄（見 feather_core::session）
fn window_session_path() -> Result<String, String> {
    let main = session_path()?;
    let dir = paths::parent(&main).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, &feather_core::session::window_file_name(std::process::id())))
}

/// 讀出一份分頁記錄並刪掉：這次正常關閉時會再寫，當掉的話下次就不會再開回可能讓它當掉的分頁。
/// 本機硬碟上已經不在的資料夾不還原（網路與抽取式磁碟不檢查，避免啟動時等它們回應）。
fn take_session_file(path: &str) -> Option<Session> {
    let text = std::fs::read_to_string(path).ok();
    let _ = std::fs::remove_file(path);
    let mut session = Session::from_json(&text?).ok()?;
    for side in [&mut session.left, &mut session.right] {
        let selected = side.tabs.get(side.selected).cloned();
        side.tabs.retain(|p| !on_fixed_drive(p) || fs::is_dir(p));
        side.selected = selected.and_then(|s| side.tabs.iter().position(|p| *p == s)).unwrap_or(0);
    }
    let session = session.sanitize();
    (!session.is_empty()).then_some(session)
}

fn take_session() -> Option<Session> {
    take_session_file(&session_path().ok()?)
}

/// 上次獨立視窗留下的分頁記錄（讀完就刪掉）；`keep` 是 false 時只刪掉（起始畫面不是「繼續上次的分頁」）
fn take_window_sessions(keep: bool) -> Vec<Session> {
    let Some(dir) = session_path().ok().and_then(|p| paths::parent(&p)) else { return Vec::new() };
    let Ok(read) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut files: Vec<String> = read
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| feather_core::session::is_window_file(n))
        .map(|n| paths::join(&dir, &n))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        if keep {
            out.extend(take_session_file(&f));
        } else {
            let _ = std::fs::remove_file(&f);
        }
    }
    out
}

/// 除了 `hwnd` 之外，還有沒有別的 Stillfeather 視窗開著（主視窗或其他獨立視窗；選擇器不算）
pub(super) fn other_windows_open(hwnd: HWND) -> bool {
    let main = wide(&instance::main_class());
    let detached = wide(&format!("{}.Detached", instance::main_class()));
    unsafe {
        let m = FindWindowW(main.as_ptr(), std::ptr::null());
        if m != 0 && m != hwnd {
            return true;
        }
        let mut h = 0;
        loop {
            h = FindWindowExW(0, h, detached.as_ptr(), std::ptr::null());
            if h == 0 {
                return false;
            }
            if h != hwnd {
                return true;
            }
        }
    }
}

/// 本機硬碟（不是網路、抽取式或光碟）上的路徑
fn on_fixed_drive(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return false;
    }
    let root = wide(&path[..3]);
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
}

/// 每個資料夾的檢視記錄：和設定檔放在同一個資料夾（Rust 版專用，C# 版不讀）。
pub fn folder_views_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, "folder-views.json"))
}

fn load_folder_views() -> (FolderViews, Option<String>) {
    let Ok(path) = folder_views_path() else { return (FolderViews::default(), None) };
    match std::fs::metadata(&path) {
        Ok(m) if m.len() > folderviews::MAX_FILE_BYTES => return (FolderViews::default(), Some(tr!("資料夾檢視記錄太大，已改用預設檢視。", "The folder view record is too large, so the default views are used.", "フォルダー表示レコードが大きすぎるため、既定の表示を使用します。").into())),
        Err(_) => return (FolderViews::default(), None),
        Ok(_) => {}
    }
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| FolderViews::from_json(&t)) {
        Ok(v) => (v, None),
        Err(e) => (FolderViews::default(), Some(trf!("資料夾檢視記錄讀取失敗，改用預設檢視：{e}", "Couldn't read the folder view record, so the default views are used: {e}", "フォルダー表示の記録を読み取れなかったため、既定の表示を使用します：{e}"))),
    }
}

/// 資料夾沒記住排序時用的：「下載」最新的在最上面，其他依名稱
pub(super) fn default_sort(path: &str) -> folderviews::Sort {
    static DOWNLOADS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let downloads = DOWNLOADS.get_or_init(|| fs::known_folder(&fs::FOLDERID_DOWNLOADS));
    if downloads.as_deref().is_some_and(|d| paths::same_path(d, path)) {
        (sorting::COL_MODIFIED, true)
    } else {
        (sorting::COL_NAME, false)
    }
}

pub fn write_folder_views(views: &FolderViews) -> Result<(), String> {
    if super::picker::internal() {
        return Ok(());
    }
    // 開檔視窗裡改的排序、檢視也記住（和主視窗共用）
    if super::picker::active() {
        return save_changes(&folder_views_path()?, &LAST_VIEWS, views, FolderViews::from_json, |base, mut current| {
            current.apply_changes(base, views);
            Ok(current.to_json())
        });
    }
    save_shared(&folder_views_path()?, &LAST_VIEWS, views, FolderViews::from_json, &views.to_json())
}

/// 建立主視窗並執行訊息迴圈。`pick` 有值時是選擇器模式（見 picker.rs）：精簡的介面、蓋在要求的程式上，
/// 回傳值是交給取代元件的結束代碼。
pub(super) fn run(paths_in: Vec<String>, pick: Option<super::picker::Picker>) -> i32 {
    run_window(paths_in, pick, None)
}

fn run_window(paths_in: Vec<String>, pick: Option<super::picker::Picker>, incoming: Option<detach::Transfer>) -> i32 {
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    // 選擇器用不同的視窗類別：單一實例與安裝程式找主視窗時不會找到它
    let class_name = if pick.is_some() { format!("{}.Picker", instance::main_class()) } else if incoming.is_some() { format!("{}.Detached", instance::main_class()) } else { instance::main_class() };
    let class = wide(&class_name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: main_proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icons::app_icon(unsafe { GetSystemMetrics(SM_CXICON) }),
        hCursor: load_cursor(IDC_ARROW),
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: icons::app_icon(unsafe { GetSystemMetrics(SM_CXSMICON) }),
    };
    unsafe {
        RegisterClassExW(&wc);
    }
    controls::register(hinst);
    anim::register(hinst);
    dialog::register(hinst);
    super::help::register(hinst);
    tabs::register(hinst);
    chips::register(hinst);
    crumbs::register(hinst);
    crumbmenu::register(hinst);
    super::drives::register(hinst);
    preview::register(hinst);
    super::inspector::register(hinst);
    settings_dialog::register(hinst);
    super::batchrename::register(hinst);
    super::colorpick::register(hinst);

    // 設定檔原本在不在：分得出全新安裝和從 0.1.8 以前更新上來（見 whatsnew.rs）
    let had_settings = settings_path().is_ok_and(|p| std::path::Path::new(&p).is_file());
    let (mut settings, settings_error) = load_settings();
    // 第一次開啟（或從還沒有預設釘選的版本更新上來）：使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive 加進常用位置，
    // 之後和自己釘選的一樣可以拖曳排序、移到其他標籤、取消釘選。設定檔讀不懂時不動它
    if settings_error.is_none() && !settings.default_pins && pick.is_none() {
        let mut seeded = settings.clone();
        seeded.favorites = feather_core::sidebar::seed_pins(&settings.favorites, &super::tree::default_pin_paths(), feather_core::settings::MAX_FAVORITES);
        seeded.default_pins = true;
        if write_settings(&seeded).is_ok() {
            settings = seeded;
        }
    }
    let dpi = unsafe { GetDpiForSystem() };
    let keymap = keymap::Keymap::with_overrides(&settings.shortcuts).0;
    let theme = Theme::new(&settings, dpi);
    theme::apply_app_mode(theme.pal.dark);

    // 選擇器：蓋在要求的程式的視窗上（它的視窗是擁有者），置中在那個視窗上
    let owner = pick.as_ref().map(|p| p.req.owner).filter(|o| *o != 0 && unsafe { IsWindow(*o) } != 0).unwrap_or(0);
    // 上次關閉時的大小、位置與是否最大化（選擇器不沿用）
    let remembered = if pick.is_none() { load_placement() } else { None };
    let maximized = incoming.is_none() && remembered.is_some_and(|p| p.maximized);
    // 視窗大小：沿用上次的；沒有記錄時 1280×800（選擇器 1100×720，依 DPI 縮放），不超過游標（或擁有者）所在螢幕的工作區。
    let (x, y, w, h) = unsafe {
        let mut or = RECT::default();
        let anchor = if let Some(t) = &incoming { POINT { x: t.x, y: t.y } } else if owner != 0 && GetWindowRect(owner, &mut or) != 0 { POINT { x: or.left + or.width() / 2, y: or.top + or.height() / 2 } } else { cursor_pos() };
        let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let work = mi.rcWork;
        let (base_w, base_h) = if pick.is_some() { (1100, 720) } else { (1280, 800) };
        let w = scale(base_w, dpi).min(work.width() - 40).max(400);
        let h = scale(base_h, dpi).min(work.height() - 40).max(300);
        // 拖出去的分頁放在放開的位置，大小照上次的
        let (w, h) = remembered.map_or((w, h), |p| p.size_in(area(work)));
        let w = w.min((work.right - work.left).max(400));
        let h = h.min((work.bottom - work.top).max(300));
        let x = (if incoming.is_some() { anchor.x } else { anchor.x - w / 2 }).clamp(work.left, (work.right - w).max(work.left));
        let y = (if incoming.is_some() { anchor.y } else { anchor.y - h / 2 }).clamp(work.top, (work.bottom - h).max(work.top));
        // 上次的位置還在某個螢幕上（標題列抓得到）才放回那裡
        let restored = remembered.filter(|_| incoming.is_none()).and_then(|p| {
            let title = RECT { left: p.x, top: p.y, right: p.x.saturating_add(p.width), bottom: p.y.saturating_add(placement::TITLE_HEIGHT) };
            let mon = MonitorFromRect(&title, MONITOR_DEFAULTTONULL);
            (mon != 0).then(|| p.fit(area(monitor_info(mon).rcWork))).flatten()
        });
        restored.unwrap_or((x, y, w, h))
    };
    let title = wide(&pick.as_ref().map(|p| p.req.window_title()).unwrap_or_else(|| "Stillfeather".into()));
    // 選擇器像對話方塊：沒有最小化（擁有者在它關閉前不能操作）
    let style = if pick.is_some() { (WS_OVERLAPPEDWINDOW & !WS_MINIMIZEBOX) | WS_CLIPCHILDREN } else { WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN };
    let hwnd = unsafe { CreateWindowExW(WS_EX_CONTROLPARENT, class.as_ptr(), title.as_ptr(), style, x, y, w, h, owner, 0, hinst, std::ptr::null()) };
    if hwnd == 0 {
        message_box(0, &trf!("無法建立主視窗：{}", "Couldn't create the main window: {}", "メインウィンドウを作成できませんでした：{}", last_error_text()), MB_OK | MB_ICONERROR);
        return 1;
    }
    MAIN.store(hwnd, Ordering::Release);
    let real_dpi = unsafe { GetDpiForWindow(hwnd) };
    let mut theme = theme;
    if real_dpi != dpi && real_dpi != 0 {
        theme.set_dpi(real_dpi);
    }
    theme::style_caption(hwnd, &theme.pal, theme.pal.background);
    // 依視窗所在螢幕的縮放比例設定清晰的圖示（類別圖示是以系統 DPI 建立的）
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, icons::app_icon(scale(32, theme.dpi)) as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icons::app_icon(scale(16, theme.dpi)) as LPARAM);
    }

    let (ws, first) = Workspace::new();
    let mut tabs_map = HashMap::new();
    tabs_map.insert(first, Tab::new());
    let icons = Icons::new(theme.dpi, settings.compact_rows, theme.fonts.body_height);
    // 程式要求一律顯示隱藏的項目（FOS_FORCESHOWHIDDEN）
    let show_hidden = settings.show_hidden || pick.as_ref().is_some_and(|p| p.req.show_hidden);
    let default_view = settings.view_mode;
    let (views, views_error) = load_folder_views();
    let (note_store, notes_error) = notes::NoteStore::load();
    *LAST_SETTINGS.lock().unwrap() = Some(settings.clone());
    // 自訂的側欄圖示（設定選了才讀）
    let logo = load_logo(&settings);
    *LAST_VIEWS.lock().unwrap() = Some(views.clone());
    let boxed = Box::new(App {
        hwnd,
        theme,
        settings,
        ws,
        tabs: tabs_map,
        bound: [None, None],
        lists: [0, 0],
        drive_views: [0, 0],
        network_step: 0,
        pane_status: [0, 0],
        strips: [0, 0],
        crumbs: 0,
        chips: 0,
        tree: 0,
        address: 0,
        query: 0,
        sidebar_btn: 0,
        status_view_btns: [0; 8],
        back_btn: 0,
        rail_font: (0, 0),
        rail_tip: 0,
        forward_btn: 0,
        up_btn: 0,
        refresh_btn: 0,
        clear_btn: 0,
        scope_btn: 0,
        search_global: false,
        search_cue: String::new(),
        scope_hidden: false,
        search_btn: 0,
        top_buttons: Vec::new(),
        action_buttons: Vec::new(),
        empty_btn: 0,
        toolbar_btn: 0,
        bin_toolbar: Default::default(),
        dual_btn: 0,
        sort_btn: 0,
        view_btn: 0,
        help_btn: 0,
        help_top: 0,
        brand_icon: 0,
        brand_icon_key: (0, 0, 0),
        logo,
        logo_gen: 0,
        settings_backup: None,
        wordmark: (0, 0, 0),
        wordmark_key: (0, 0, 0),
        tooltip: 0,
        loc_tip: 0,
        loc_tip_at: None,
        list_hot: [None; 2],
        empty_clear: [None; 2],
        icons,
        nodes: HashMap::new(),
        node_token: 0,
        show_hidden,
        views,
        note_store,
        tile_notes: Default::default(),
        view: [default_view; 2],
        op_busy: false,
        footer: tr!("就緒", "Ready", "準備完了").into(),
        footer_sticky: false,
        footer_hot_until: 0.0,
        footer_info: FooterInfo::default(),
        footer_link: None,
        whats_new: None,
        whats_new_link: None,
        whats_new_popup: None,
        welcome: false,
        welcome_close: None,
        folder_size_job: None,
        folder_size_touched: false,
        sizes: Default::default(),
        drive_space: HashMap::new(),
        drive_labels: HashMap::new(),
        space_reads: Default::default(),
        layout: Layout::default(),
        drag: None,
        preview: preview::State::new(),
        inspector: super::inspector::Inspector::new(),
        pane_btn: 0,
        crumb_menu: crumbmenu::State::new(0),
        updates: super::update::Ui::load(),
        hover: Default::default(),
        suppress_query_change: false,
        preview_down_at: 0,
        preview_vk: VK_SPACE,
        space_tap: Default::default(),
        suggest: None,
        quick_go: None,
        updating_list: false,
        bars: super::scrollbar::Bars::new(),
        selection_dirty: [false, false],
        selection_flushed: 0.0,
        builtin_marquee: [false, false],
        last_focus: 0,
        address_editing: false,
        typeahead: TypeAhead::default(),
        list_fx: [RowFx::default(), RowFx::default()],
        list_top: [-1, -1],
        icon_cell: [(0, 0); 2],
        list_wash: [0; 2],
        tree_fx: RowFx::default(),
        tree_top: 0,
        tree_indent_extra: 0,
        tree_compacted: false,
        tree_leaves: Default::default(),
        sidebar_key: None,
        tree_keyboard: false,
        tree_auto: false,
        footer_fx: Tween::new(1.0),
        footer_changed: 0.0,
        drop_row: None,
        marquee: None,
        drop_pane: None,
        drop_pin: false,
        swallow_context_menu: false,
        pending_pins: Vec::new(),
        pending_tree_delete: None,
        section_drag: None,
        pin_drag: None,
        pin_group_request: None,
        history: feather_core::undo::History::default(),
        op_pending: None,
        undo_select: Vec::new(),
        renaming: None,
        rename_next: None,
        shell_running: Vec::new(),
        shell_token: 0,
        rename_rejected: None,
        rename_enter: false,
        rename_shown: String::new(),
        paste_cut: None,
        paste_guard: Vec::new(),
        cut_paths: HashSet::new(),
        after_delete: None,
        op_sources: Vec::new(),
        op_dest: None,
        closed_tabs: Vec::new(),
        detached: incoming.is_some(),
        detaching: Vec::new(),
        incoming_tabs: Vec::new(),
        merges: Vec::new(),
        search_fx: Tween::new(0.0),
        search_open: Tween::new(0.0),
        watch: Default::default(),
        drive_events: 0,
        drive_checks: 0,
        devices: Vec::new(),
        tree_drives: Vec::new(),
        device_scan: false,
        device_rescan: false,
        thumbs: Default::default(),
        file_icons: Default::default(),
        media_props: Default::default(),
        picker: pick,
        keymap,
    });
    APP.store(Box::into_raw(boxed), Ordering::Release);
    let a = app();
    a.create_children();
    a.create_picker_controls();
    dragdrop::register(a.lists[0], dragdrop::DropWindow::List(Side::Left));
    dragdrop::register(a.lists[1], dragdrop::DropWindow::List(Side::Right));
    dragdrop::register(a.tree, dragdrop::DropWindow::Tree);
    dragdrop::register(a.crumbs, dragdrop::DropWindow::Crumbs);
    dragdrop::register(a.strips[0], dragdrop::DropWindow::Tabs(Side::Left));
    dragdrop::register(a.strips[1], dragdrop::DropWindow::Tabs(Side::Right));
    // 剪貼簿換了內容時收到 WM_CLIPBOARDUPDATE：「貼上」跟著能不能按（不必自己輪詢）
    unsafe {
        AddClipboardFormatListener(a.hwnd);
    }
    // 開啟前就剪下的檔案（例如在檔案總管裡）
    a.read_cut_files();
    // 插拔隨身碟時更新側欄的磁碟
    a.drive_events = super::watch::register_drive_events(a.hwnd);
    // 手機等裝置在背景找；順便清掉幾天前從手機複製來開啟的暫存檔
    a.scan_devices();
    std::thread::spawn(super::device::clean_temp);
    a.apply_view();
    a.sync_label_tips();
    a.apply_theme_to_controls();
    a.build_tree();
    a.relayout();
    a.bind(Side::Left);
    // 起始畫面的分頁（上次的分頁或指定的資料夾；選擇器與獨立視窗不開）：在顯示視窗之前，畫面一出現就是最後的樣子
    let restored = !a.detached && !a.picker_mode() && a.open_startup_tabs();
    a.update_chrome();
    unsafe {
        ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED as i32 } else { SW_SHOWNORMAL });
        UpdateWindow(hwnd);
    }
    super::crashlog::crumb_value("效能：主視窗顯示（啟動後毫秒）", super::since_start_ms());
    a.focus_list(Side::Left);
    if a.picker_mode() {
        // 選擇器：不開指定的路徑、不檢查更新；從程式指定（或上次用）的資料夾開始
        let _ = (settings_error, views_error, notes_error);
        a.picker_start();
    } else if let Some(transfer) = incoming {
        a.receive_tab(transfer);
    } else {
        a.open_paths(paths_in, true, restored);
        let settings_ok = settings_error.is_none();
        if let Some(e) = settings_error.or(views_error).or(notes_error) {
            a.set_footer(e);
        }
        if settings_ok {
            a.check_whats_new(had_settings);
            // 全新安裝：狀態列上方一張可以關掉的「三個小技巧」卡片（不是好幾步的導覽，見 paint_welcome）
            if a.settings.welcome_tips {
                a.welcome = true;
                a.relayout();
            }
        }
        a.schedule_update_check();
        // 「設為預設檔案總管」（預設開啟）：沒選過時設為預設
        maintain_default_file_manager();
        // 「在資料夾中顯示」（瀏覽器的下載等）找得到這個視窗並選取檔案（見 shellwin.rs）；
        // 是不是預設檔案總管會影響要不要登記，所以放在上一行之後
        super::shellwin::start(a.hwnd);
        // 「攔截 Win+E」（預設開啟）：新版 Windows 11 的 Win+E 不看登錄，在背景攔截按鍵改開 Stillfeather
        super::wine::maintain();
        // 「其他程式開啟或儲存檔案時也用 Stillfeather」（預設關閉）：依使用者的選擇登記或取消，並更新登記的取代元件
        super::picker::maintain();
        // 舊版的資料夾（%LOCALAPPDATA%\FeatherFiles）：設定已經搬走、取代元件也換到新資料夾之後刪掉
        super::rescue::remove_old_data_dir();
        // 更新時還在執行而改名讓位的舊 exe（見 install::old_exe_name）：結束後就刪得掉
        std::thread::spawn(remove_old_exes);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if pretranslate(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    msg.wParam as i32
}

/// 刪掉 exe 旁邊改名讓位的舊 exe（還在執行的刪不掉，下次啟動再試）
fn remove_old_exes() {
    let Some(dir) = current_exe_path().and_then(|p| paths::parent(&p)) else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        if feather_core::install::is_old_exe_name(&e.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// 主程式啟動時依使用者對「設為預設檔案總管」的選擇處理（沒選過時預設開啟，見 install::default_fm_on_start）。
/// 失敗時不記下選擇，下次啟動再試。
fn maintain_default_file_manager() {
    let registered = shellreg::default_fm_program().map(|p| std::path::Path::new(&p).is_file());
    match install::default_fm_on_start(shellreg::default_fm_choice().as_deref(), registered) {
        install::DefaultFmStart::Keep => {}
        install::DefaultFmStart::Remember => {
            let _ = shellreg::set_default_fm_choice(true);
        }
        install::DefaultFmStart::Take => {
            if current_exe_path().is_some_and(|exe| shellreg::set_default_file_manager(&exe).is_ok()) {
                let _ = shellreg::set_default_fm_choice(true);
            }
        }
    }
    // 0.2.1 之前設的預設檔案總管沒有接手 explore 動詞（GitHub Desktop 等 Electron 程式開資料夾用它，原本會開 Windows 檔案總管），
    // 或只接手了 Directory、Drive 底下的（Electron 指定類別 folder，只看 Folder 底下的，見 install::explore_keys）：
    // 補上，用登記的那一份（不搶另一份的）
    if shellreg::default_fm_choice().as_deref() != Some("0") && !shellreg::explore_registered() {
        if let Some(program) = shellreg::default_fm_program().filter(|p| std::path::Path::new(p).is_file()) {
            let done = shellreg::set_default_file_manager(&program).is_ok() && shellreg::explore_registered();
            super::crashlog::crumb(if done { "預設檔案總管：補上 explore 動詞" } else { "預設檔案總管：沒能補上 explore 動詞" });
        }
    }
}

impl App {
    pub fn s(&self, v: i32) -> i32 {
        self.theme.s(v)
    }

    pub(super) fn active_side(&self) -> Side {
        if self.ws.dual {
            self.ws.active
        } else {
            Side::Left
        }
    }

    pub(super) fn active_tab_id(&self) -> TabId {
        self.ws.current(self.active_side()).unwrap_or_else(|| self.ws.active_tab())
    }

    pub(super) fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(&self.active_tab_id())
    }

    pub(super) fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active_tab_id();
        self.tabs.get_mut(&id)
    }

    pub(super) fn side_of_list(&self, hwnd: HWND) -> Option<Side> {
        if hwnd == self.lists[0] {
            Some(Side::Left)
        } else if hwnd == self.lists[1] {
            Some(Side::Right)
        } else {
            None
        }
    }

    // ------------------------------------------------------------ 建立控制項

    fn create_children(&mut self) {
        let hwnd = self.hwnd;
        self.strips = [tabs::create(hwnd, Side::Left), tabs::create(hwnd, Side::Right)];
        self.crumbs = crumbs::create(hwnd);
        self.chips = chips::create(hwnd);
        let icon = |id: u16, g: char, text: &str, surface: Surface| controls::create(hwnd, id, Kind::Icon(g), text, surface, false);
        let round = |id: u16, g: char, text: &str| controls::create(hwnd, id, Kind::Round(g), text, Surface::Page, false);
        let sidebar_name = if self.settings.sidebar_collapsed { tr!("展開側欄", "Expand the sidebar", "サイドバーを展開") } else { tr!("收合側欄", "Collapse the sidebar", "サイドバーを折りたたむ") };
        // 側欄收合、展開：側欄右緣中間的小箭頭（位置見 relayout）
        let chevron = if self.settings.sidebar_collapsed { glyph::CHEVRON_RIGHT } else { glyph::CHEVRON_LEFT };
        self.sidebar_btn = controls::create(hwnd, id::SIDEBAR, Kind::Edge(chevron), sidebar_name, Surface::Page, false);
        // 功能列收合、展開：功能列下緣中間的小箭頭
        let (arrow, toolbar_name) = toolbar_arrow(self.settings.toolbar_collapsed);
        self.toolbar_btn = controls::create(hwnd, id::TOOLBAR, Kind::Edge(arrow), toolbar_name, Surface::Page, false);
        self.back_btn = icon(id::BACK, glyph::BACK, tr!("上一頁", "Back", "戻る"), Surface::Page);
        self.forward_btn = icon(id::FORWARD, glyph::FORWARD, tr!("下一頁", "Forward", "進む"), Surface::Page);
        self.up_btn = icon(id::UP, glyph::UP, tr!("上一層", "Up", "上へ"), Surface::Page);
        self.refresh_btn = icon(id::REFRESH, glyph::REFRESH, tr!("重新整理", "Refresh", "最新の情報に更新"), Surface::Page);
        self.address = create_edit(hwnd, id::ADDRESS, tr!("資料夾路徑", "Folder path", "フォルダーのパス"));
        self.query = create_edit(hwnd, id::QUERY, tr!("檔名搜尋", "File name search", "ファイル名検索"));
        let cue = wide(tr!("搜尋檔名…", "Search file names…", "ファイル名を検索…"));
        send_ptr(self.query, EM_SETCUEBANNER, 1, cue.as_ptr());
        self.clear_btn = icon(id::CLEAR, glyph::CLOSE, tr!("清除或取消搜尋", "Clear or cancel search", "検索をクリアまたはキャンセル"), Surface::Card);
        // 不搶焦點：選好範圍後游標仍在搜尋框裡。文字是目前的範圍（sync_search_cue 跟著換）
        self.scope_btn = controls::create(hwnd, id::SEARCH_SCOPE, Kind::Menu(glyph::FOLDER), tr!("含子資料夾", "Subfolders", "サブフォルダー"), Surface::Card, false);
        self.search_btn = round(id::SEARCH, glyph::SEARCH, tr!("搜尋檔名", "Search file names", "ファイル名を検索"));

        // 右上角的圓形按鈕：雙欄、設定（深淺色與主題在設定裡）。不顯示側欄的圖示與名稱時，說明按鈕也放在這裡
        self.help_top = round(id::HELP, glyph::HELP_CIRCLE, tr!("使用說明", "Help", "ヘルプ"));
        self.dual_btn = round(id::DUAL, glyph::DUAL, tr!("切換雙欄", "Toggle dual pane", "2 ペイン表示の切り替え"));
        self.pane_btn = round(id::PREVIEW_PANE, glyph::PREVIEW_PANE, tr!("預覽窗格", "Preview pane", "プレビューウィンドウ"));
        let settings = round(id::SETTINGS, glyph::SETTINGS, tr!("設定", "Settings", "設定"));
        self.top_buttons = vec![self.help_top, self.pane_btn, self.dual_btn, settings];

        // 標題列右側：主要動作是膠囊按鈕，其餘是圓形圖示按鈕
        let new_folder = controls::create(hwnd, id::NEW_FOLDER, Kind::Pill(glyph::NEW_FOLDER), tr!("新增資料夾", "New folder", "新しいフォルダー"), Surface::Page, false);
        self.action_buttons = vec![new_folder];
        self.empty_btn = controls::create(hwnd, id::EMPTY_BIN, Kind::Pill(glyph::DELETE), tr!("清空回收筒", "Empty bin", "ごみ箱を空にする"), Surface::Page, false);
        // 進到資源回收筒才顯示（見 layout 與 update_action_states）
        unsafe { ShowWindow(self.empty_btn, SW_HIDE) };
        for (cid, g, text) in [
            (id::CUT, glyph::CUT, tr!("剪下", "Cut", "切り取り")),
            (id::COPY, glyph::COPY, tr!("複製", "Copy", "コピー")),
            (id::PASTE, glyph::PASTE, tr!("貼上", "Paste", "貼り付け")),
            (id::RENAME, glyph::RENAME, tr!("重新命名", "Rename", "名前の変更")),
            (id::DELETE, glyph::DELETE, delete_tip(false)),
            (id::COPY_ACROSS, glyph::COPY_ACROSS, tr!("複製到另一欄", "Copy to the other pane", "もう一方のペインにコピー")),
            (id::PROPERTIES, glyph::PROPERTIES, tr!("內容", "Properties", "プロパティ")),
        ] {
            self.action_buttons.push(round(cid, g, text));
        }
        // 最右邊：排序與檢視（顯示隱藏項目、副檔名在「檢視 › 顯示」裡）
        self.status_view_btns = self.create_status_views();
        self.sort_btn = controls::create(hwnd, id::SORT_MENU, Kind::Menu(glyph::SORT), tr!("排序", "Sort", "並べ替え"), Surface::Page, false);
        self.view_btn = controls::create(hwnd, id::VIEW_MENU, Kind::Menu(glyph::VIEW_DETAILS), tr!("檢視", "View", "表示"), Surface::Page, false);
        // 這一列的圖示跟著「工具列圖示大小」（設定 › 檔案瀏覽）
        for b in self.action_buttons.iter().chain([&self.empty_btn, &self.sort_btn, &self.view_btn]) {
            controls::set_toolbar(*b);
        }

        // 側欄
        self.help_btn = icon(id::HELP, glyph::HELP_CIRCLE, tr!("使用說明", "Help", "ヘルプ"), Surface::Sidebar);
        controls::set_subtle(self.help_btn);
        self.tree = self.create_tree();
        self.lists = [self.create_list(id::LIST_LEFT, Side::Left), self.create_list(id::LIST_RIGHT, Side::Right)];
        self.drive_views = [super::drives::create(hwnd, Side::Left), super::drives::create(hwnd, Side::Right)];
        self.pane_status = [create_static(hwnd), create_static(hwnd)];
        self.preview.popup = preview::create_popup(hwnd);
        self.inspector.hwnd = super::inspector::create(hwnd);
        self.crumb_menu.popup = crumbmenu::create_popup(hwnd);

        unsafe {
            let class = wide("tooltips_class32");
            self.tooltip = CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                0,
                0,
                0,
                0,
                hwnd,
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            SendMessageW(self.tooltip, TTM_SETMAXTIPWIDTH, 0, self.s(400) as LPARAM);
            // 所在位置的提示：位置由程式決定（貼在那一格下方），不是滑鼠停著就自己出現
            self.loc_tip = CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                0,
                0,
                0,
                0,
                hwnd,
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            let mut empty = [0u16; 1];
            let info = TOOLINFOW {
                cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
                // 滑鼠移到提示上時穿過去：清單不會以為滑鼠離開了（懸停預覽照常換項目）
                uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
                hwnd,
                uId: 1,
                rect: RECT::default(),
                hinst: 0,
                lpszText: empty.as_mut_ptr(),
                lParam: 0,
                lpReserved: std::ptr::null_mut(),
            };
            SendMessageW(self.loc_tip, TTM_ADDTOOLW, 0, &info as *const TOOLINFOW as LPARAM);
            SendMessageW(self.loc_tip, TTM_SETMAXTIPWIDTH, 0, self.s(640) as LPARAM);
        }
        self.sync_shortcut_tips(TTM_ADDTOOLW);
        self.apply_fonts();
    }

    fn sync_shortcut_tips(&self, message: u32) {
        let mut tipped: Vec<HWND> = vec![self.sidebar_btn, self.toolbar_btn, self.back_btn, self.forward_btn, self.up_btn, self.refresh_btn, self.clear_btn, self.search_btn, self.help_btn];
        tipped.extend(self.top_buttons.iter().copied());
        tipped.extend(self.action_buttons.iter().skip(1).copied());
        tipped.extend([self.sort_btn, self.view_btn]);
        tipped.extend(self.status_view_btns);
        for b in tipped {
            self.set_tooltip(b, message);
        }
    }

    pub(super) fn set_tooltip(&self, target: HWND, message: u32) {
        let mut name = window_text(target);
        let id = unsafe { GetWindowLongPtrW(target, -12 /* GWLP_ID */) } as u16;
        if let Some(cmd) = shortcut_command(id) {
            let title = name.split('\t').next().unwrap_or(&name);
            name = self.keymap.with_hint(title, cmd, "\t");
            set_window_text(target, &name);
        }
        let mut text = wide(&name.replace('\t', " · "));
        let info = TOOLINFOW {
            cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.hwnd,
            uId: target as usize,
            rect: RECT::default(),
            hinst: 0,
            lpszText: text.as_mut_ptr(),
            lParam: 0,
            lpReserved: std::ptr::null_mut(),
        };
        send_ptr(self.tooltip, message, 0, &info);
    }

    fn apply_fonts(&self) {
        let ui = self.theme.fonts.ui as WPARAM;
        if self.loc_tip != 0 {
            // 所在位置的提示是清單內容的一部分：用內容文字（跟著文字大小）
            send(self.loc_tip, WM_SETFONT, self.theme.fonts.body as WPARAM, 1);
        }
        if self.tooltip != 0 {
            send(self.tooltip, WM_SETFONT, ui, 1);
        }
        // 路徑與搜尋輸入框：同麵包屑、篩選籤，跟著文字大小放大
        for h in [self.address, self.query] {
            if h != 0 {
                send(h, WM_SETFONT, self.theme.fonts.body as WPARAM, 1);
            }
        }
        // 檔名、欄位與側欄用內容文字（跟著「檢視 › 文字大小」放大）；欄位標題的高度跟著清單的字型
        let body = self.theme.fonts.body as WPARAM;
        for h in [self.tree, self.lists[0], self.lists[1]] {
            if h != 0 {
                send(h, WM_SETFONT, body, 1);
            }
        }
        for h in self.pane_status {
            if h != 0 {
                send(h, WM_SETFONT, self.theme.fonts.body_small as WPARAM, 1);
            }
        }
        if let Some(p) = self.picker.as_ref() {
            send(p.name_edit, WM_SETFONT, ui, 1);
        }
    }

    pub(super) fn apply_theme_to_controls(&mut self) {
        let p = self.theme.pal;
        theme::style_caption(self.hwnd, &p, p.background);
        // 開著的對話方塊（例如跟著 Windows 換深淺色時開著的設定）標題列也跟著換
        theme::restyle_thread_captions(self.hwnd, &p);
        theme::apply_app_mode(p.dark);
        for side in [Side::Left, Side::Right] {
            self.style_list(side);
        }
        self.style_tree();
        unsafe {
            for tip in [self.tooltip, self.loc_tip] {
                if p.dark {
                    let name = wide("DarkMode_Explorer");
                    SetWindowTheme(tip, name.as_ptr(), std::ptr::null());
                } else {
                    SetWindowTheme(tip, std::ptr::null(), std::ptr::null());
                }
            }
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
        let mut all: Vec<HWND> = vec![
            self.address,
            self.query,
            self.sidebar_btn,
            self.toolbar_btn,
            self.back_btn,
            self.forward_btn,
            self.up_btn,
            self.refresh_btn,
            self.clear_btn,
            self.scope_btn,
            self.search_btn,
            self.help_btn,
            self.crumbs,
            self.chips,
            self.strips[0],
            self.strips[1],
            self.pane_status[0],
            self.pane_status[1],
        ];
        all.extend(self.top_buttons.iter().copied());
        all.extend(self.action_buttons.iter().copied());
        all.extend([self.empty_btn, self.sort_btn, self.view_btn]);
        all.extend(self.status_view_btns);
        if let Some(p) = self.picker.as_ref() {
            all.extend([p.name_edit, p.type_btn, p.ok_btn, p.cancel_btn, p.system_btn]);
        }
        for h in all {
            invalidate(h);
        }
        for view in self.drive_views {
            super::drives::repaint(view);
        }
    }

    // ------------------------------------------------------------ 布局

    /// 篩選籤列的內容（作用中分頁的各類型數量與篩選）。
    pub(super) fn chips_model(&self) -> chips::Model {
        match self.active_tab() {
            Some(t) => chips::Model { counts: t.counts, filter: t.filter, conditions: [t.date.map(|d| d.0.label()), t.size.map(|s| s.label())] },
            None => chips::Model { counts: [0; category::COUNT], filter: Category::All, conditions: [None, None] },
        }
    }

    /// 第一列（導覽、路徑列、搜尋）的高度：容得下路徑列最後一段的大字（跟著文字大小放大）
    fn top_row_height(&self) -> i32 {
        self.theme.s(40).max(self.theme.fonts.body_heading_height + self.theme.s(14))
    }

    /// 動作列（篩選籤與動作按鈕）的高度（工具列圖示是 `pct`% 時）：容得下篩選籤的字，以及放大的工具列圖示
    /// （圓形按鈕的直徑）
    fn action_row_height_at(&self, pct: u32) -> i32 {
        scale(34 * pct as i32 / 100, self.theme.dpi).max(self.theme.fonts.body_height + self.theme.s(12))
    }

    /// 「新增資料夾」與「排序」「檢視」的寬度：工具列圖示放大時，加上圖示（膠囊 22、下拉選單 22 + 箭頭 18）多佔的寬度
    fn action_widths_at(&self, labels: ActionLabels, pct: u32) -> (i32, i32) {
        let s = |v: i32| self.theme.s(v);
        let grow = |v: i32| scale(v * pct as i32 / 100, self.theme.dpi) - s(v);
        let pill_w = if labels == ActionLabels::None { self.action_row_height_at(pct) } else { s(126) + grow(22) };
        let menu_w = if labels == ActionLabels::All { s(92) } else { s(54) } + grow(40);
        (pill_w, menu_w)
    }

    /// 動作列右邊（動作按鈕、排序、檢視）的寬度
    fn actions_width_at(&self, labels: ActionLabels, pct: u32) -> i32 {
        let s = |v: i32| self.theme.s(v);
        let act = self.action_row_height_at(pct);
        let round_actions = if self.picker_mode() { 0 } else { self.action_buttons.len() as i32 - 1 };
        let (pill_w, menu_w) = self.action_widths_at(labels, pct);
        pill_w + s(10) + round_actions * (act + s(6)) + s(8) + 2 * menu_w + s(6)
    }

    /// 工具列圖示實際用的大小：設定的大小（「工具列圖示大小」）放得下就用它；視窗太窄或側欄太寬時，
    /// 每次縮 5%，直到按鈕不帶文字的動作列放得下、篩選籤還留 140（標準大小時最窄的視窗也至少有這麼多），最小 100%
    fn fitting_icon_size(&self, cl: i32, cr: i32) -> u32 {
        let room = cr - cl - self.s(16) - self.s(140);
        let mut pct = self.settings.icon_size.clamp(ICON_SIZE_MIN, ICON_SIZE_MAX);
        while pct > ICON_SIZE_MIN && self.actions_width_at(ActionLabels::None, pct) > room {
            pct = pct.saturating_sub(5).max(ICON_SIZE_MIN);
        }
        pct
    }

    /// 動作列的按鈕能帶多少文字：篩選籤全部放得下為準，
    /// 篩選籤不被省略
    fn action_labels_fit(&self, cl: i32, cr: i32) -> ActionLabels {
        self.action_labels_fit_at(cl, cr, self.theme.icon_size)
    }

    fn action_labels_fit_at(&self, cl: i32, cr: i32, pct: u32) -> ActionLabels {
        let need = chips::natural_width(self.chips, &self.chips_model());
        let room = cr - cl - self.s(16);
        [ActionLabels::All, ActionLabels::NewFolderOnly].into_iter().find(|l| room - self.actions_width_at(*l, pct) >= need).unwrap_or(ActionLabels::None)
    }

    /// 上方功能列收合起來（選擇器一律顯示）
    fn toolbar_hidden(&self) -> bool {
        self.settings.toolbar_collapsed && !self.picker_mode()
    }

    /// 收合或展開上方功能列（篩選籤與動作按鈕），下次開啟照樣
    pub(super) fn toggle_toolbar(&mut self) {
        if self.picker_mode() {
            return;
        }
        let mut settings = self.settings.clone();
        settings.toolbar_collapsed = !settings.toolbar_collapsed;
        // 存不進設定檔時照樣收合，只是下次開啟回到原本的樣子
        if let Err(e) = write_settings(&settings) {
            self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
        }
        let _fade = self.crossfade(vec![client_rect(self.hwnd)], anim::CROSSFADE_MS);
        self.settings = settings;
        self.sync_toolbar_button();
        self.relayout();
    }

    /// 小箭頭的方向與名稱（提示與螢幕閱讀器）
    pub(super) fn sync_toolbar_button(&mut self) {
        let (arrow, name) = toolbar_arrow(self.settings.toolbar_collapsed);
        controls::set_edge_glyph(self.toolbar_btn, arrow);
        set_window_text(self.toolbar_btn, name);
        self.set_tooltip(self.toolbar_btn, TTM_UPDATETIPTEXTW);
    }

    /// 篩選籤的數量、搜尋狀態變了：動作按鈕要不要帶文字可能跟著變，變了才重排
    fn sync_action_labels(&mut self) {
        if self.picker_mode() || self.layout.content_right <= self.layout.content_left {
            return;
        }
        if self.action_labels_fit(self.layout.content_left, self.layout.content_right) != self.layout.action_labels {
            self.relayout();
        }
    }

    /// 搜尋框的 ×：正在搜尋（取消）、框裡有字（清掉），或正在看搜尋結果、最近使用的檔案（回到資料夾）
    fn clear_visible(&self) -> bool {
        self.active_tab().is_some_and(|t| t.working() || !t.query.is_empty() || t.search_mode)
    }

    /// 清除鈕只在搜尋膠囊（大致）展開後出現。
    fn clear_shown(&self) -> bool {
        self.search_open.target() > 0.5 && anim::value(&self.search_open) > 0.6 && self.clear_visible()
    }

    /// 第一列中段：左邊是路徑列，右邊是搜尋。搜尋平常收成一個圓形按鈕，
    /// 展開時往左長成膠囊輸入框，路徑列跟著讓出寬度。
    fn top_row(&self, area: RECT) -> TopRow {
        let s = |v: i32| self.theme.s(v);
        let v = anim::value(&self.search_open).clamp(0.0, 1.0);
        let opening = self.search_open.target() > 0.5;
        let round = s(40);
        let row_h = area.height();
        // 展開後最寬 560（跟著文字大小放大，輸入的字也會放大），最多佔這一列的 55%；
        // 路徑列跟著讓出寬度，放不下時前段收成「…」
        let full = self.theme.st(560).min((area.width() - s(12)) * 11 / 20).max(round);
        let w = round + ((full - round) as f32 * v).round() as i32;
        let h = round + ((row_h - round) as f32 * v).round() as i32;
        let top = area.top + (row_h - h) / 2;
        let search = RECT { left: area.right - w, top, right: area.right, bottom: top + h };
        let crumbs = RECT { left: area.left, top: area.top, right: search.left - s(12), bottom: area.bottom };
        let edit_h = self.theme.fonts.body_height + s(2);
        let center_y = |r: &RECT| r.top + (r.height() - edit_h) / 2;
        let query_left = search.left + s(44);
        let cb = s(28);
        // 「範圍 ▾」放在清除鈕左邊；膠囊太窄（輸入框剩不到 120）時不顯示
        let gw = self.scope_button_width();
        let global_left = search.right - s(40) - gw;
        let global_fits = global_left - s(4) - query_left >= s(120) && !self.scope_hidden;
        let global_shown = opening && v > 0.6 && global_fits;
        let query_right = if global_fits && opening { global_left - s(4) } else { search.right - s(44) };
        let windows = vec![
            (self.crumbs, crumbs, !self.address_editing),
            (
                self.address,
                RECT { left: crumbs.left + s(16), top: center_y(&crumbs), right: crumbs.right - s(16), bottom: center_y(&crumbs) + edit_h },
                self.address_editing,
            ),
            // 展開途中輸入框跟著膠囊變寬，所以一按下就能打字
            (self.query, RECT { left: query_left, top: center_y(&search), right: query_right.max(query_left), bottom: center_y(&search) + edit_h }, opening),
            (self.scope_btn, RECT::new(global_left, search.top + (h - s(30)) / 2, gw, s(30)), global_shown),
            (self.clear_btn, RECT::new(search.right - s(8) - cb, search.top + (h - cb) / 2, cb, cb), self.clear_shown()),
            // 收合動畫走完才換回真正的按鈕（途中由主視窗畫出變形中的外框）
            (self.search_btn, RECT::new(area.right - round, area.top + (row_h - round) / 2, round, round), !opening && v <= 0.001),
        ];
        TopRow { crumbs, search, windows }
    }

    /// 動畫途中只移動第一列的路徑列與搜尋，不重排整個視窗。
    fn place_top_row(&mut self) {
        let row = self.top_row(self.layout.top_row);
        let crumbs_changed = row.crumbs != self.layout.crumbs;
        self.layout.crumbs = row.crumbs;
        self.layout.search = row.search;
        move_windows(&row.windows);
        // 整段重畫：膠囊的陰影、編輯路徑時的外框都會跟著移動
        let dirty = self.layout.top_row.inflate(self.s(8), self.s(8));
        unsafe {
            InvalidateRect(self.hwnd, &dirty, 0);
        }
        if crumbs_changed {
            invalidate(self.crumbs);
        }
    }

    /// 點在不會自己取得焦點的地方（視窗底、標題、分頁列、篩選籤、麵包屑、狀態列）時，
    /// 讓路徑或搜尋輸入框失去焦點，就像在網頁上點空白處；搜尋沒在進行就跟著收回。
    fn blur_inputs_on_click(&mut self, target: HWND) {
        let focus = unsafe { GetFocus() };
        if focus != self.query && focus != self.address {
            return;
        }
        let passive = target == self.hwnd
            || target == self.chips
            || target == self.crumbs
            || self.strips.contains(&target)
            || self.pane_status.contains(&target);
        if passive {
            self.focus_list(self.active_side());
        }
    }

    pub(super) fn relayout(&mut self) {
        let rc = client_rect(self.hwnd);
        if rc.width() <= 0 || rc.height() <= 0 {
            return;
        }
        let s = |v: i32| self.theme.s(v);
        let w = rc.width();
        let h = rc.height();
        let m = s(10);
        let mut l = Layout::default();
        let mut pos: Vec<(HWND, RECT, bool)> = Vec::new();

        // ---- 側欄卡片（全高）
        let rail = self.rail();
        let sidebar_w = if rail { s(rail_width(self.settings.rail_icon_size)) } else { s(self.settings.sidebar_width).min((w - s(640)).max(s(SIDEBAR_MIN))) };
        l.sidebar = RECT { left: m, top: m, right: m + sidebar_w, bottom: h - m };
        // 不顯示圖示與名稱時標頭沒有高度：資料夾樹往上補滿，說明按鈕改放在右上角。
        // 顯示時標頭的高度看圖示的大小與位置（放大、往下移時變高，資料夾樹跟著往下）
        let brand = self.settings.show_brand;
        if brand && rail {
            // 收合時只放小圖示（自訂圖片照比例縮進方框），不放名稱
            let size = self.rail_badge_px().min(s(36));
            let (iw, ih) = match &self.logo {
                Some(g) if g.width > 0 && g.height > 0 => {
                    let (gw, gh) = (g.width as i32, g.height as i32);
                    if gw >= gh { (size, (size * gh / gw).max(1)) } else { ((size * gw / gh).max(1), size) }
                }
                _ => (size, size),
            };
            let top = l.sidebar.top + s(12);
            l.logo = RECT::new((l.sidebar.left + l.sidebar.right - iw) / 2, top + (size - ih) / 2, iw, ih);
            l.brand = RECT { left: l.sidebar.left, top: l.sidebar.top, right: l.sidebar.right, bottom: top + size };
            l.brand_band = (top, top + size);
        } else if brand {
            let (left, top) = (l.sidebar.left + s(16), l.sidebar.top + s(16));
            let h = self.brand_header(l.sidebar.width());
            l.brand = RECT { left, top, right: l.sidebar.right - s(52), bottom: top + h.height };
            l.logo = RECT::new(left + h.x, top + h.y, h.w, h.h);
            l.brand_band = (top + h.band.0, top + h.band.1);
            if let Some(n) = h.name_left {
                l.brand_name = RECT { left: left + n, top: l.brand_band.0, right: l.brand.right, bottom: l.brand_band.1 };
            }
        } else {
            l.brand = RECT { left: l.sidebar.left + s(16), top: l.sidebar.top, right: l.sidebar.right - s(52), bottom: l.sidebar.top };
            l.brand_band = (l.brand.top, l.brand.bottom);
        }
        // 說明按鈕與圖示垂直置中，靠右但不貼邊
        let help = s(30);
        let pick = self.picker_mode();
        pos.push((self.help_btn, RECT::new(l.sidebar.right - s(14) - help, (l.brand_band.0 + l.brand_band.1 - help) / 2, help, help), !pick && brand && !rail));
        // 側欄樹往右多出一個捲軸寬（裁掉，見 fit_rail_rows）；收合時自己算
        let mut tree = self.tree_rect(&l, l.sidebar.bottom - s(12));
        if !rail {
            tree.right += super::scrollbar::native_size(self.theme.dpi).0;
        }
        pos.push((self.tree, tree, true));
        let gap = if rail { s(16) } else { s(18) };
        l.sidebar_splitter = RECT { left: l.sidebar.right, top: l.sidebar.top, right: l.sidebar.right + gap, bottom: l.sidebar.bottom };
        // 收合、展開的小箭頭：側欄和內容之間、垂直置中。分隔線其他部分照舊可以拖寬度；
        // 拖曳中先藏起來，不擋住拖曳線
        let (handle_w, handle_h) = (s(14), s(44));
        let handle = RECT::new(l.sidebar.right + (gap - handle_w) / 2, (l.sidebar.top + l.sidebar.bottom - handle_h) / 2, handle_w, handle_h);
        pos.push((self.sidebar_btn, handle, self.drag != Some(Drag::Sidebar)));
        let cl = l.sidebar.right + gap;
        let cr = w - m;
        l.content_left = cl;
        l.content_right = cr;

        // ---- 第一列：導覽、路徑列、搜尋膠囊、圓形按鈕。路徑列最後一段（目前資料夾）用較大的字，取代原本的大標題
        let row_top = m;
        let row_h = self.top_row_height();
        let nav = s(34);
        let nav_y = row_top + (row_h - nav) / 2;
        for (i, b) in [self.back_btn, self.forward_btn, self.up_btn, self.refresh_btn].iter().enumerate() {
            pos.push((*b, RECT::new(cl + i as i32 * (nav + s(2)), nav_y, nav, nav), true));
        }
        let round = s(40);
        let mut x = cr - round;
        for b in self.top_buttons.iter().rev() {
            // 右上角的說明按鈕只在側欄放不下時出現（不顯示圖示與名稱、或收合）
            let show = !pick && (*b != self.help_top || !brand || rail);
            pos.push((*b, if show { RECT::new(x, row_top + (row_h - round) / 2, round, round) } else { RECT::default() }, show));
            if show {
                x -= round + s(8);
            }
        }
        let mut top_left = x + round + s(8);
        if let Some(p) = self.picker.as_ref() {
            if p.req.no_system {
                // Stillfeather 自己要選檔案（例如側欄圖示的圖片）：沒有 Windows 的視窗可以改開
                pos.push((p.system_btn, RECT::default(), false));
                top_left = cr;
            } else {
                // 選擇器：右上角只有「使用 Windows 視窗」（圓形按鈕都不需要）
                let sw = s(150);
                pos.push((p.system_btn, RECT::new(cr - sw, row_top + (row_h - s(34)) / 2, sw, s(34)), true));
                top_left = cr - sw;
            }
        }
        l.top_row = RECT { left: cl + 4 * (nav + s(2)) + s(10), top: row_top, right: top_left - s(14), bottom: row_top + row_h };
        let row = self.top_row(l.top_row);
        l.crumbs = row.crumbs;
        l.search = row.search;
        pos.extend(row.windows);

        // ---- 第二列（動作列）：左邊是類型篩選籤，右邊是動作按鈕、排序、檢視。
        // 篩選籤放不下時，「新增資料夾」「排序」「檢視」只顯示圖示（文字仍是提示）。收合功能列時整列藏起來
        let bar_top = row_top + row_h + s(6);
        // 工具列圖示的大小：照設定，放不下時縮小一點（字型在最後換，見下面）
        let fit = self.fitting_icon_size(cl, cr);
        let act = self.action_row_height_at(fit);
        let labels = if pick { ActionLabels::All } else { self.action_labels_fit_at(cl, cr, fit) };
        l.action_labels = labels;
        let (pill_w, menu_w) = self.action_widths_at(labels, fit);
        let actions_w = self.actions_width_at(labels, fit);
        let mut ax = cr - actions_w;
        // 資源回收筒：「清空回收筒」換掉「新增資料夾」
        let bin = !pick && self.active_in_recycle();
        let shown = !self.toolbar_hidden();
        pos.push((self.empty_btn, RECT::new(ax, bar_top, pill_w, act), bin && shown));
        for (i, b) in self.action_buttons.iter().enumerate() {
            if pick && i > 0 {
                pos.push((*b, RECT::default(), false));
                continue;
            }
            let bw = if i == 0 { pill_w } else { act };
            pos.push((*b, RECT::new(ax, bar_top, bw, act), shown && (i > 0 || !bin)));
            ax += bw + if i == 0 { s(10) } else { s(6) };
        }
        ax += s(8);
        for b in [self.sort_btn, self.view_btn] {
            pos.push((b, RECT::new(ax, bar_top, menu_w, act), shown));
            ax += menu_w + s(6);
        }
        l.chips = RECT { left: cl, top: bar_top, right: (cr - actions_w - s(16)).max(cl), bottom: bar_top + act };
        pos.push((self.chips, l.chips, !pick && shown && !self.hides_chips(self.active_side())));
        // 收合、展開功能列的小箭頭：功能列下緣（收合時接在第一列下面）、內容中央。選擇器不收合
        let (arrow_w, arrow_h) = (s(44), s(12));
        let arrow_top = if shown { bar_top + act + s(1) } else { row_top + row_h + s(2) };
        pos.push((self.toolbar_btn, RECT::new((cl + cr - arrow_w) / 2, arrow_top, arrow_w, arrow_h), !pick));

        // ---- 分頁（選擇器沒有：清單卡片直接接在動作列下）
        let strip_top = if pick { bar_top + act + s(4) } else { arrow_top + arrow_h + if shown { s(1) } else { s(2) } };
        // 分頁列：標題跟著文字大小放大，列高也跟著加高
        let strip_h = s(32).max(self.theme.fonts.body_height + s(14));

        // ---- 底部的單行狀態列（選擇器是檔名欄、類型與確定／取消）與清單卡片
        // 狀態列的字跟著文字大小放大，高度至少容得下一行
        let status_h = if pick { s(62) } else { s(26).max(self.theme.fonts.body_height + s(8)) };
        l.footer = RECT { left: cl, top: h - m - status_h, right: cr, bottom: h - m };
        l.status_views = self.layout_status_views(l.footer, status_h, &mut pos);
        if pick {
            pos.extend(self.picker_bar_layout(l.footer));
        }
        // 卡片緊接在分頁列下面：選取的分頁（Chrome 樣式）和卡片連成一片
        let cards_top = if pick { bar_top + act + s(10) } else { strip_top + strip_h };
        let mut cards_bottom = l.footer.top - s(if pick { 14 } else { 6 });
        // 「三個小技巧」卡片：狀態列上方、清單卡片下面，關掉後清單補滿
        if self.welcome && !pick {
            let f = &self.theme.fonts;
            let card_h = s(12) + f.body_height + s(8) + f.body_height + s(6) + s(14);
            l.welcome = RECT { left: cl, top: cards_bottom - card_h, right: cr, bottom: cards_bottom };
            cards_bottom = l.welcome.top - s(10);
        }
        // 右側的預覽窗格：清單卡片右邊、寬度可以拖；清單至少留一定寬度，放不下就先收起來（選擇器沒有）
        let mut list_right = cr;
        if self.settings.preview_pane && !pick {
            let gap = s(12);
            let min_list = s(if self.ws.dual { 520 } else { 320 });
            let width = s(self.settings.preview_pane_width).min(cr - cl - gap - min_list);
            if width >= s(PANE_MIN) {
                list_right = cr - width - gap;
                l.inspector = RECT { left: cr - width, top: cards_top, right: cr, bottom: cards_bottom };
                l.inspector_splitter = Some(RECT { left: list_right, top: cards_top, right: cr - width, bottom: cards_bottom });
            }
        }
        if self.ws.dual {
            let gap = s(16);
            let left_w = ((list_right - cl - gap) * self.settings.split_percent / 100).max(1);
            l.panes[0] = RECT { left: cl, top: cards_top, right: cl + left_w, bottom: cards_bottom };
            let split = RECT { left: l.panes[0].right, top: strip_top, right: l.panes[0].right + gap, bottom: cards_bottom };
            l.panes[1] = RECT { left: split.right, top: cards_top, right: list_right, bottom: cards_bottom };
            l.pane_splitter = Some(split);
        } else {
            l.panes[0] = RECT { left: cl, top: cards_top, right: list_right, bottom: cards_bottom };
        }
        l.strips[0] = RECT { left: cl, top: strip_top, right: l.panes[0].right, bottom: strip_top + strip_h };
        l.strips[1] = RECT { left: l.panes[1].left, top: strip_top, right: list_right, bottom: strip_top + strip_h };
        let side_margin = s(super::inspector::SHADOW_SIDE);
        let card = l.inspector;
        let window = RECT { left: card.left - side_margin, top: card.top, right: card.right + side_margin, bottom: card.bottom + s(super::inspector::SHADOW_BOTTOM) };
        pos.push((self.inspector.hwnd, window, card.width() > 0));
        pos.push((self.strips[0], l.strips[0], !pick));
        pos.push((self.strips[1], l.strips[1], self.ws.dual && !pick));
        // 單欄時清單直接填滿卡片（項目數、選取資訊都在底部狀態列）；雙欄時每張卡片底部各有一行自己的狀態
        let pane_status = self.ws.dual && !pick;
        for i in 0..2 {
            let visible = i == 0 || self.ws.dual;
            let pane = l.panes[i];
            let status_h = if pane_status { s(22).max(self.theme.fonts.body_height + s(6)) } else { 0 };
            let mut list = RECT { left: pane.left + s(10), top: pane.top + s(6), right: pane.right - s(10), bottom: pane.bottom - s(6) - status_h };
            let status = RECT { left: pane.left + s(20), top: list.bottom + s(2), right: pane.right - s(20), bottom: pane.bottom - s(4) };
            let side = Side::from_index(i);
            let hbar = self.needs_hbar(side);
            // 橫的細線畫在清單下緣：雙欄時下面緊接著狀態文字，另外讓出空間
            if pane_status && hbar {
                list.bottom -= s(6);
            }
            l.lists[i] = list;
            l.hbar[i] = hbar;
            let cards = self.shows_drives(side);
            // Windows 捲軸放在看得到的範圍外面（移動後在 clip_lists 裁掉）
            pos.push((self.lists[i], self.list_window(side, list, hbar), visible && !cards));
            pos.push((self.drive_views[i], list, visible && cards));
            pos.push((self.pane_status[i], status, visible && pane_status));
        }
        let sidebar_resized = l.sidebar.width() != self.layout.sidebar.width();
        let inspector_toggled = (l.inspector.width() > 0) != (self.layout.inspector.width() > 0);
        self.layout = l;
        // 工具列圖示的大小換了（設定改了，或視窗變窄、變寬而放大縮小）：換工具列按鈕的圖示字型，重畫這一列
        if fit != self.theme.icon_size {
            self.theme.set_icon_size(fit);
            for b in self.action_buttons.iter().chain([&self.empty_btn, &self.sort_btn, &self.view_btn]) {
                invalidate(*b);
            }
        }
        move_windows(&pos);
        self.clip_lists();
        self.fit_rail_rows();
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
            // 側欄的寬度變了：樹狀圖只重畫新露出的部分，靠右的剩餘空間、用量條、選取膠囊會留下舊的殘影（像畫面撕裂），整個重畫
            if sidebar_resized {
                InvalidateRect(self.tree, std::ptr::null(), 0);
            }
        }
        for side in [Side::Left, Side::Right] {
            self.fit_columns(side);
        }
        for h in [self.strips[0], self.strips[1], self.chips, self.crumbs] {
            invalidate(h);
        }
        for bar in 0..super::scrollbar::BARS {
            self.bar_reset(bar);
        }
        invalidate(self.inspector.hwnd);
        // 窗格出現或收起來（視窗拉寬拉窄、單雙欄）：跟上目前的選取
        if inspector_toggled {
            self.sync_inspector();
        }
    }

    /// 顯示操作結果；直到下一次選取或導覽前都不會被摘要覆蓋。
    pub(super) fn set_footer(&mut self, text: String) {
        self.footer = text;
        self.footer_sticky = true;
        self.invalidate_footer();
    }

    /// 狀態列提示，並用重點色顯示幾秒（刪除、移動完成後的「Ctrl+Z 可復原」）
    fn set_footer_hot(&mut self, text: String) {
        self.footer_hot_until = anim::now() + FOOTER_HOT_MS as f64;
        unsafe {
            SetTimer(self.hwnd, TIMER_FOOTER_HOT, FOOTER_HOT_MS, std::ptr::null());
        }
        self.set_footer(text);
    }

    pub(super) fn clear_footer_message(&mut self) {
        self.footer_sticky = false;
    }

    fn invalidate_footer(&self) {
        unsafe {
            InvalidateRect(self.hwnd, &self.layout.footer.inflate(self.s(4), self.s(8)), 0);
        }
    }

    /// 路徑列切換成可輸入的文字框。
    pub(super) fn begin_address_edit(&mut self) {
        let _fade = if self.address_editing {
            anim::Crossfade::none()
        } else {
            self.crossfade(vec![self.layout.crumbs.inflate(self.s(4), self.s(8))], anim::HOVER_MS)
        };
        let path = self.active_tab().map(|t| t.display_path()).unwrap_or_default();
        let path = if path == paths::DRIVES_PAGE { paths::drives_page_title().into() } else { paths::friendly(&path) };
        set_window_text(self.address, &path);
        self.address_editing = true;
        self.relayout();
        unsafe {
            SetFocus(self.address);
        }
        self.reset_suggestions();
    }

    /// 回到麵包屑顯示。
    pub(super) fn end_address_edit(&mut self) {
        self.close_suggestions();
        self.quick_go = None;
        if self.address_editing {
            let _fade = self.crossfade(vec![self.layout.crumbs.inflate(self.s(4), self.s(8))], anim::HOVER_MS);
            self.address_editing = false;
            self.relayout();
        }
    }

    /// 沒有選取時狀態列的文字（主要文字、細節）：資料夾的項目總數與摘要（資料夾、檔案數與大小）；
    /// 搜尋時是搜尋的字與進度；讀取中、讀不到、取消時是那個狀態。原本放在大標題底下。
    /// 有篩選條件時第三個值是 true：細節後面接「清除篩選」。
    fn folder_status_line(&self) -> (String, String, bool) {
        let Some(t) = self.active_tab() else { return (String::new(), String::new(), false) };
        let filtered = t.has_chip_conditions() || t.live.is_some();
        if t.search_mode {
            let q = t.query.trim();
            let title = match (t.search_global, q.is_empty()) {
                _ if t.recent => tr!("最近使用的檔案", "Recent files", "最近使用したファイル").into(),
                _ if t.recycle.is_some() => tr!("資源回收筒", "Recycle Bin", "ごみ箱").into(),
                (true, false) => trf!("在整台電腦搜尋「{}」", "Searching the whole PC for “{}”", "PC全体で「{}」を検索中", q),
                (false, false) => trf!("搜尋「{}」", "Search “{}”", "「{}」を検索", q),
                (true, true) => tr!("在整台電腦依篩選條件搜尋", "Searching the whole PC by filters", "フィルターでPC全体を検索中").into(),
                (false, true) => tr!("依篩選條件搜尋", "Search by filters", "フィルターで検索").into(),
            };
            // 搜尋完成、有篩選條件：「找到 86 個 · 篩選：文件、本週、> 10 MB · 清除篩選」
            if filtered && !t.searching && !feather_core::i18n::is_problem_status(&t.status) {
                let n = t.row_count();
                let mut parts =
                    vec![if n == 0 { tr!("找不到符合的項目", "Nothing matches", "一致するものはありません").to_string() } else { trn!(n; "找到 {} 個", "Found {}", "Found {}", "{}件見つかりました", group_digits(n as u64)) }];
                if t.truncated {
                    parts.push(tr!("結果已達上限（未完整搜尋）", "Result limit reached (search incomplete)", "結果の上限に達しました（検索は完了していません）").into());
                }
                parts.push(trf!("篩選：{}", "Filters: {}", "フィルター: {}", t.condition_text()));
                return (title, parts.join(" · "), true);
            }
            return (title, t.status.clone(), false);
        }
        if t.loading || t.restored || t.path.is_empty() || feather_core::i18n::is_problem_status(&t.status) {
            return (t.status.clone(), String::new(), false);
        }
        let s = &t.summary;
        let total = s.folders + s.files;
        let title = trn!(total; "{} 個項目", "{} item", "{} items", "{} 件", group_digits(total as u64));
        if t.path == paths::NETWORK_PAGE && !filtered {
            return (title, self.network_summary(&t.entries), false);
        }
        let mut parts = vec![trn!(s.folders; "{} 個資料夾", "{} folder", "{} folders", "{} 個のフォルダー", group_digits(s.folders as u64)), trn!(s.files; "{} 個檔案", "{} file", "{} files", "{} ファイル", group_digits(s.files as u64))];
        if s.files > 0 {
            parts.push(format_size(Some(s.bytes)));
        }
        // 目前磁碟的剩餘空間（「Windows (C:) 剩 45 GB」）
        if let Some((root, (free, _))) = paths::drive_root(&t.path).and_then(|r| self.drive_space.get(&r).map(|s| (r, *s))) {
            parts.push(format!("{} {}", self.location_title(&root), feather_core::format::free_space(free)));
        }
        if t.skipped > 0 {
            parts.push(trf!("{} 個無法讀取", "{} unreadable", "{} 件を読み取れません", group_digits(t.skipped as u64)));
        }
        if filtered {
            let n = t.row_count();
            parts.push(trf!("篩選：{}", "Filters: {}", "フィルター: {}", t.condition_text()));
            parts.push(if n == 0 { tr!("沒有符合的項目", "Nothing matches", "一致するものはありません").into() } else { trf!("顯示 {} 項", "Showing {}", "{} を表示中", group_digits(n as u64)) });
            // 邊打邊篩時提示 Enter 會搜尋到哪裡
            if t.live.is_some() {
                let hint = match self.search_scope() {
                    Some(search::ScopeChoice::Here) => Some(tr!("按 Enter 搜尋這個資料夾", "Press Enter to search this folder", "Enterキーを押してこのフォルダーを検索")),
                    Some(search::ScopeChoice::Subfolders) => Some(tr!("按 Enter 搜尋子資料夾", "Press Enter to search subfolders", "Enterキーを押してサブフォルダーを検索")),
                    Some(search::ScopeChoice::Computer) => Some(tr!("按 Enter 搜尋整台電腦", "Press Enter to search this PC", "Enterキーを押してこのPCを検索")),
                    None => None,
                };
                parts.extend(hint.map(String::from));
            }
            return (title, parts.join(" · "), true);
        }
        if t.pick.as_ref().is_some_and(|p| !p.is_all()) {
            // 選擇器的檔案類型藏起了一些檔案
            parts.push(trf!("顯示 {} 項", "Showing {}", "{} を表示中", group_digits(t.row_count() as u64)));
        }
        (title, parts.join(" · "), false)
    }

    // ------------------------------------------------------------ 繪製主視窗

    fn paint(&mut self) {
        // 側欄標頭的圖示：大小在版面裡算好（依 DPI 與設定的大小；自訂圖片照比例，見 relayout），
        // 第一次畫、大小改變或換了自訂圖片時才重建
        let show_brand = self.settings.show_brand;
        let show_name = self.settings.show_brand_name && !self.rail();
        let (logo_w, logo_h) = (self.layout.logo.width(), self.layout.logo.height());
        let key = (logo_w, logo_h, self.logo_gen);
        if show_brand && self.brand_icon_key != key {
            unsafe {
                if self.brand_icon != 0 {
                    DestroyIcon(self.brand_icon);
                }
            }
            self.brand_icon = match &self.logo {
                Some(l) => icons::logo_icon(l, logo_w, logo_h),
                None => icons::brand_icon(logo_w),
            };
            self.brand_icon_key = key;
        }
        let brand_icon = (self.brand_icon, logo_w, logo_h);
        // 草書字樣：可用寬度（圖示右側到說明按鈕前）或墨色改變時才重畫。高度和原本的標頭一樣
        // （圖示放大時字樣不跟著變大）；不顯示名稱時不必準備
        let avail = (self.layout.brand_name.width(), self.theme.s(60) - self.theme.s(16) + self.theme.s(8), self.theme.pal.sidebar_ink);
        if show_brand && show_name && self.wordmark_key != avail {
            unsafe {
                if self.wordmark.0 != 0 {
                    DestroyIcon(self.wordmark.0);
                }
            }
            self.wordmark = icons::wordmark_icon(avail.0, avail.1, avail.2, self.theme.dpi);
            self.wordmark_key = avail;
        }
        let wordmark = self.wordmark;
        let mut footer_link: Option<RECT> = None;
        let mut whats_new_link: Option<RECT> = None;
        let mut welcome_close: Option<RECT> = None;
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let rect = client_rect(self.hwnd);
            // 只重畫需要的範圍（例如只有狀態列換了內容、在淡入）：緩衝區只開那麼大
            let dirty = RECT { left: ps.rcPaint.left.max(rect.left), top: ps.rcPaint.top.max(rect.top), right: ps.rcPaint.right.min(rect.right), bottom: ps.rcPaint.bottom.min(rect.bottom) };
            let dirty = if dirty.width() > 0 && dirty.height() > 0 { dirty } else { rect };
            {
                let buf = theme::Buffered::part(hdc, dirty);
                let dc = buf.hdc;
                let p = self.theme.pal;
                let f = &self.theme.fonts;
                let dpi = self.theme.dpi;
                let l = &self.layout;
                let s = |v: i32| self.theme.s(v);
                theme::fill(dc, &rect, p.background);

                // ---- 側欄卡片
                theme::card(dc, &l.sidebar, s(24), p.sidebar, None, &p, dpi);
                // 程式名稱前面是 Stillfeather 自己的圖示（與工作列同一個，或換成的圖片），直接放在側欄上，不另外墊色塊。
                // 設定成不顯示時整個標頭都不畫（資料夾樹往上補滿）
                if show_brand {
                    let (lw, lh) = (brand_icon.1, brand_icon.2);
                    let logo = l.logo;
                    if brand_icon.0 != 0 {
                        DrawIconEx(dc, logo.left, logo.top, brand_icon.0, lw, lh, 0, 0, DI_NORMAL);
                    }
                    // 程式名稱：沾水筆草書字樣，與圖示垂直置中（產生失敗時退回一般文字）；可以設定成不顯示
                    if show_name {
                        let name = l.brand_name;
                        if wordmark.0 != 0 {
                            let y = (name.top + name.bottom - wordmark.2) / 2;
                            DrawIconEx(dc, name.left, y, wordmark.0, wordmark.1, wordmark.2, 0, 0, DI_NORMAL);
                        } else if name.width() > s(24) {
                            theme::draw_text(dc, "Stillfeather", &name, f.brand, p.sidebar_ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                        }
                    }
                }
                // ---- 搜尋：收合時是圓形按鈕（子視窗自己畫），展開途中與展開後由這裡畫膠囊
                let focus = GetFocus();
                anim::to(&mut self.search_fx, (focus == self.query) as u8 as f32, anim::HOVER_MS);
                let sv = anim::value(&self.search_fx);
                if anim::running(&self.search_fx) {
                    anim::request_rects(self.hwnd, vec![l.search.inflate(s(4), s(8))]);
                }
                let ov = anim::value(&self.search_open).clamp(0.0, 1.0);
                if self.search_open.target() > 0.5 || ov > 0.001 {
                    // 圓形按鈕的細框隨展開淡去；有焦點時換成重點色
                    let border = anim::mix(anim::mix(p.line, p.surface, ov), p.accent, sv);
                    let shape = if ov < 0.5 { l.search.inflate(-1, -1) } else { l.search };
                    if ov > 0.2 {
                        theme::card(dc, &shape, shape.height(), p.surface, Some(border), &p, dpi);
                    } else {
                        theme::round_rect(dc, &shape, shape.height(), Some(p.surface), Some(border));
                    }
                    // 放大鏡從圓心滑到膠囊左側
                    let collapsed_cx = l.search.left + l.search.height() / 2;
                    let cx = collapsed_cx + ((l.search.left + s(27) - collapsed_cx) as f32 * ov).round() as i32;
                    let sg = RECT { left: cx - s(14), right: cx + s(14), ..l.search };
                    let font = if ov < 0.5 { f.icon } else { f.icon_small };
                    theme::draw_text(dc, &glyph::SEARCH.to_string(), &sg, font, anim::mix(p.ink, p.muted, ov), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                if self.address_editing {
                    theme::card(dc, &l.crumbs, l.crumbs.height(), p.surface, Some(p.accent), &p, dpi);
                }

                // ---- 清單卡片（雙欄時作用中的一欄以重點色描邊）
                for i in 0..2 {
                    if i == 1 && !self.ws.dual {
                        continue;
                    }
                    theme::card(dc, &l.panes[i], s(20), p.surface, Some(self.card_border(i)), &p, dpi);
                    // 選取的分頁（Chrome 樣式，見 tabs.rs）和卡片連成一片：擦掉它底下那一段上框
                    if !self.picker_mode() {
                        if let Some((a, b)) = tabs::active_span(self.strips[i]) {
                            let sr = l.strips[i];
                            let edge = RECT { left: sr.left + a + 1, top: l.panes[i].top, right: (sr.left + b - 1).min(l.panes[i].right - s(10)), bottom: l.panes[i].top + 1 };
                            if edge.right > edge.left {
                                theme::fill(dc, &edge, p.surface);
                            }
                        }
                    }
                }
                if l.welcome.width() > 0 {
                    welcome_close = Some(self.paint_welcome(dc, l.welcome));
                }
                if let Some(sp) = l.pane_splitter {
                    if self.drag == Some(Drag::Split) {
                        let c = sp.left + sp.width() / 2;
                        let bar = RECT { left: c - s(2), top: l.panes[0].top + s(20), right: c + s(2), bottom: l.panes[0].bottom - s(20) };
                        theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                    }
                }
                if let Some(sp) = l.inspector_splitter.filter(|_| self.drag == Some(Drag::Inspector)) {
                    let c = sp.left + sp.width() / 2;
                    let bar = RECT { left: c - s(2), top: sp.top + s(20), right: c + s(2), bottom: sp.bottom - s(20) };
                    theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                }
                if self.drag == Some(Drag::Sidebar) {
                    let c = l.sidebar_splitter.left + l.sidebar_splitter.width() / 2;
                    let bar = RECT { left: c - s(2), top: l.sidebar.top + s(40), right: c + s(2), bottom: l.sidebar.bottom - s(40) };
                    theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                }

                // ---- 清單、側欄的細線捲軸（畫在卡片邊緣的空隙，見 scrollbar.rs）
                self.paint_bars(dc);

                // ---- 選擇器：檔名欄與按鈕（取代浮動狀態列）
                if self.picker_mode() {
                    self.paint_picker_bar(dc, l.footer);
                } else {
                // ---- 底部狀態列：單行。左邊是作用中欄的項目數或選取資訊（粗體的主要文字＋淡色的細節），
                // 右邊是操作結果、分頁數。高度固定，選取改變時清單不會移動。
                let ft = l.footer;
                let info = &self.footer_info;
                let fv = anim::value(&self.footer_fx).clamp(0.0, 1.0);
                if anim::running(&self.footer_fx) {
                    anim::request_rects(self.hwnd, vec![ft]);
                }
                let right_w = (ft.width() / 3).min(s(360));
                // 右邊的檢視按鈕（「本機」頁上收起來）
                let right_edge = if l.status_views.width() > 0 && !self.shows_drives(self.active_side()) { l.status_views.left - s(8) } else { ft.right - s(12) };
                let rr = RECT { left: right_edge - right_w, right: right_edge, ..ft };
                // 右邊只是分頁數這類短字時，空出來的寬度讓給左邊（有操作結果、進度、更新提示時維持固定寬度，左邊才不會跳動）
                let idle = !self.op_busy && !self.footer_sticky && self.whats_new.is_none();
                let right_used = if idle { theme::text_width(dc, &self.footer, f.body).min(right_w) } else { right_w };
                let text_right = rr.right - right_used - s(16);
                let x = ft.left + s(12);
                let main_w = theme::text_width(dc, &info.title, f.body_bold).min((text_right - x).max(0));
                let t1 = RECT { left: x, right: x + main_w, ..ft };
                theme::draw_text(dc, &info.title, &t1, f.body_bold, anim::mix(p.background, p.ink, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                // 有篩選條件時細節後面接「清除篩選」（重點色，可以按），細節太長時先省略細節
                let link_text = tr!("清除篩選", "Clear filters", "フィルターをクリア");
                let link_w = if info.link { theme::text_width(dc, link_text, f.body) } else { 0 };
                let link_room = if info.link { link_w + s(24) } else { 0 };
                let mut end = t1.right;
                if !info.detail.is_empty() && t1.right + s(24) < text_right - link_room {
                    let detail = format!("  ·  {}", info.detail);
                    let w = theme::text_width(dc, &detail, f.body).min(text_right - link_room - t1.right);
                    let t2 = RECT { left: t1.right, right: t1.right + w, ..ft };
                    theme::draw_text(dc, &detail, &t2, f.body, anim::mix(p.background, p.muted, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    end = t2.right;
                }
                if info.link && end + link_room <= text_right {
                    let sep = RECT { left: end, right: end + s(24), ..ft };
                    theme::draw_text(dc, "·", &sep, f.body, anim::mix(p.background, p.muted, fv), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    let lr = RECT { left: sep.right, right: sep.right + link_w, ..ft };
                    theme::draw_text(dc, link_text, &lr, f.body, anim::mix(p.background, p.accent, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    footer_link = Some(lr.inflate(s(4), 0));
                }
                let hot = self.footer_sticky && anim::now() < self.footer_hot_until;
                let color = if self.op_busy || hot { p.accent } else { p.muted };
                // 更新後第一次開啟：「已更新到 0.2.0 · 看看新功能」取代分頁數（操作結果、進度照常優先）
                match self.whats_new.as_deref().filter(|_| !self.op_busy && !self.footer_sticky) {
                    Some(version) => {
                        let lead = trf!("已更新到 {}", "Updated to {}", "{} に更新しました", version);
                        let link = tr!("看看新功能", "See what's new", "新機能を見る");
                        let lw = theme::text_width(dc, link, f.body);
                        let lr = RECT { left: rr.right - lw, ..rr };
                        let sep = RECT { left: lr.left - s(24), right: lr.left, ..rr };
                        let tw = theme::text_width(dc, &lead, f.body).min((sep.left - rr.left).max(0));
                        let tr_ = RECT { left: sep.left - tw, right: sep.left, ..rr };
                        theme::draw_text(dc, &lead, &tr_, f.body, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                        theme::draw_text(dc, "·", &sep, f.body, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        theme::draw_text(dc, link, &lr, f.body, p.accent, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                        whats_new_link = Some(lr.inflate(s(4), 0));
                    }
                    None => theme::draw_text(dc, &self.footer, &rr, if hot { f.body_bold } else { f.body }, color, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS),
                }
                }
            }
            EndPaint(self.hwnd, &ps);
        }
        self.footer_link = footer_link;
        self.whats_new_link = whats_new_link;
        self.welcome_close = welcome_close;
    }

    /// 「三個小技巧」卡片：第一次開啟（全新安裝）時在狀態列上方，只寫三個最有特色的操作——按住預覽鍵（空白鍵）預覽、
    /// 編輯路徑（Ctrl+E，照自訂的快速鍵）輸入路徑或指令、中鍵在新分頁開啟。一張卡片、一次看完，按 × 關掉就
    /// 不再顯示（不做好幾步的導覽，那種很容易被直接跳過）。回傳 × 的位置。
    unsafe fn paint_welcome(&self, dc: HDC, r: RECT) -> RECT {
        let p = &self.theme.pal;
        let f = &self.theme.fonts;
        let s = |v: i32| self.theme.s(v);
        theme::card(dc, &r, s(16), p.surface, Some(p.line), p, self.theme.dpi);
        let pad = s(18);
        let close = RECT::new(r.right - s(10) - s(28), r.top + s(6), s(28), s(28));
        theme::draw_text(dc, &glyph::CLOSE.to_string(), &close, f.icon_small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let title = RECT { left: r.left + pad, top: r.top + s(12), right: close.left - s(8), bottom: r.top + s(12) + f.body_height };
        theme::draw_text(dc, tr!("三個小技巧", "Three quick tips", "3 つのヒント"), &title, f.body_bold, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        // 編輯路徑照目前的快速鍵（可以自訂；沒有快速鍵時寫「路徑列」）
        let edit_key = self.keymap.combos(feather_core::keymap::Cmd::EditPath).first().map(|c| c.display_label()).unwrap_or_else(|| tr!("路徑列", "Path bar", "パスバー").to_string());
        let preview_tip = match self.preview_combo() {
            Some(c) => (c.display_label(), tr!("按住預覽檔案，輕點留著", "Hold to preview; tap to keep it open", "押したままプレビュー、タップして開いたままにする")),
            None => (tr!("懸停", "Hover", "ホバー").to_string(), tr!("滑鼠停在檔案上就預覽", "Rest the pointer on a file to preview it", "ファイルにポインターを合わせるとプレビューできます")),
        };
        let tips = [
            preview_tip,
            (edit_key, tr!("輸入路徑或指令", "Type a path or a command", "パスまたはコマンドを入力してください")),
            (tr!("中鍵", "Middle-click", "中クリック").to_string(), tr!("在新分頁開啟資料夾", "Open a folder in a new tab", "フォルダーを新しいタブで開く")),
        ];
        let gap = s(20);
        let col_w = ((r.width() - pad * 2 - gap * 2) / 3).max(1);
        let chip_h = f.body_height + s(6);
        let top = title.bottom + s(8);
        for (i, (key, text)) in tips.iter().enumerate() {
            let x = r.left + pad + i as i32 * (col_w + gap);
            let chip_w = (theme::text_width(dc, key, f.body_small) + s(18)).min(col_w);
            let chip = RECT::new(x, top, chip_w, chip_h);
            theme::round_rect(dc, &chip, s(8), Some(p.background), Some(p.line));
            theme::draw_text(dc, key, &chip, f.body_small, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            let tr_ = RECT { left: chip.right + s(10), top, right: x + col_w, bottom: top + chip_h };
            if tr_.right > tr_.left {
                theme::draw_text(dc, text, &tr_, f.body, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        close
    }

    /// 小技巧卡片的 ×：不再顯示（記進設定檔；記不進去時這次先收起，下次開啟還會出現）
    pub(super) fn dismiss_welcome(&mut self) {
        self.welcome = false;
        self.welcome_close = None;
        if self.settings.welcome_tips {
            let mut s = self.settings.clone();
            s.welcome_tips = false;
            if write_settings(&s).is_ok() {
                self.settings = s;
            }
        }
        self.relayout();
    }

    /// 更新後第一次開啟（主視窗，不是選擇器或拖出去的視窗）：記下這一版，比上次開的版本新就跳出「已更新到 …」視窗，
    /// 介紹這次加了什麼（依介面語言，見 feather_core::whatsnew）；這一版沒寫新功能時改在狀態列提示「看看新功能」。
    /// 記不進設定檔時不提示，免得每次開啟都提示一次。
    fn check_whats_new(&mut self, had_settings: bool) {
        let current = super::update::VERSION;
        let last = self.settings.last_version.clone();
        if last.as_deref() == Some(current) {
            return;
        }
        // 要跳出視窗：等真的跳出來了才記下這一版（還沒跳就關掉、或一直開著設定，下次開啟會再跳一次）
        if feather_core::whatsnew::should_show(last.as_deref(), current, had_settings)
            && !feather_core::whatsnew::since(last.as_deref(), current, WHATS_NEW_RELEASES).is_empty()
        {
            self.whats_new_popup = Some(last);
            unsafe {
                // 主視窗畫好就跳（WM_TIMER 排在重畫之後）
                SetTimer(self.hwnd, TIMER_WHATS_NEW, 30, std::ptr::null());
            }
            return;
        }
        let mut s = self.settings.clone();
        s.last_version = Some(current.to_string());
        if write_settings(&s).is_err() {
            return;
        }
        self.settings = s;
        if feather_core::whatsnew::should_show(last.as_deref(), current, had_settings) {
            self.whats_new = Some(current.to_string());
            unsafe {
                InvalidateRect(self.hwnd, &self.layout.footer, 0);
            }
        }
    }

    /// 跳出「已更新到 …」的時機：主視窗沒有縮小、沒有在改名、拖曳或跳出其他視窗；還不行就晚一點再試。
    /// 不等主視窗拿到前景、也不等滑鼠鍵盤停下來（和更新提醒不同）：剛按完「更新」的人就在等這個視窗
    pub(super) fn on_whats_new_timer(&mut self) {
        if self.whats_new_popup.is_none() {
            unsafe {
                KillTimer(self.hwnd, TIMER_WHATS_NEW);
            }
            return;
        }
        if unsafe { IsIconic(self.hwnd) != 0 } || !self.idle_for_prompt() {
            unsafe {
                SetTimer(self.hwnd, TIMER_WHATS_NEW, 300, std::ptr::null());
            }
            return;
        }
        unsafe {
            KillTimer(self.hwnd, TIMER_WHATS_NEW);
        }
        let Some(last) = self.whats_new_popup.take() else { return };
        let current = super::update::VERSION;
        let releases = feather_core::whatsnew::since(last.as_deref(), current, WHATS_NEW_RELEASES);
        // 跳出來的這一刻才記下這一版；記不進設定檔就不跳（免得每次開啟都跳一次）
        let mut s = self.settings.clone();
        s.last_version = Some(current.to_string());
        if releases.is_empty() || write_settings(&s).is_err() {
            return;
        }
        self.settings = s;
        let (body, hidden) = feather_core::whatsnew::popup_text(&releases, feather_core::i18n::lang(), WHATS_NEW_ITEMS);
        let foot = if hidden > 0 {
            trn!(hidden; "還有 {hidden} 項，按「看所有新功能」查看。", "{hidden} more item: see All new features.", "{hidden} more items: see All new features.", "あと {hidden} 件：すべての新機能をご覧ください。")
        } else {
            tr!("之後也可以在說明（F1）的「新功能」再看一次。", "You can see this again under What's new in Help (F1).", "ヘルプ（F1）の「新機能」で、後からもう一度確認できます。").to_string()
        };
        self.hide_preview();
        crate::win::crashlog::crumb("更新後：介紹新功能");
        // Windows 允許時（安裝程式交出前景）拉到最前面；不允許只會在工作列閃一下
        unsafe {
            SetForegroundWindow(self.hwnd);
        }
        let choice = dialog::Spec::new(Icon::Info, &trf!("已更新到 {current}", "Updated to {current}", "{current} に更新しました"))
            .body(&body)
            .footnote(&foot)
            .buttons(vec![dialog::Button::primary(1, tr!("好", "OK", "OK")), dialog::Button::normal(2, tr!("看所有新功能", "All new features", "すべての新機能"))], 1)
            .width(520)
            .show(self.hwnd);
        if choice == 2 {
            self.open_whats_new();
        }
    }

    /// 狀態列的「看看新功能」：開說明的「新功能」，提示收起
    pub(super) fn open_whats_new(&mut self) {
        self.hide_preview();
        self.whats_new = None;
        self.whats_new_link = None;
        unsafe {
            InvalidateRect(self.hwnd, &self.layout.footer, 0);
        }
        super::help::open(self.hwnd, super::help::pages(&self.settings, &self.keymap), super::help::Topic::WhatsNew);
    }

    // ------------------------------------------------------------ 狀態同步

    /// 標題列右側的動作按鈕依情況變灰：沒有選取時剪下、複製、重新命名、刪除、複製到另一欄、內容不能按；
    /// 剪貼簿沒有檔案、也沒有可以貼成檔案的圖片或文字時不能貼上。共用資料夾清單（`\\nas`）不是真的資料夾：不能新增資料夾、貼上，選了共用資料夾也只能看內容。
    /// 選取改變（flush_selection）、換作用中的欄、剪貼簿改變（WM_CLIPBOARDUPDATE）時呼叫。
    pub(super) fn update_action_states(&self) {
        let side = self.active_side();
        let path = self.active_tab().map(|t| t.path.as_str()).unwrap_or("");
        // 共用資料夾清單（`\\nas`）和「網路」頁
        let share_list = paths::is_virtual_list(path);
        let selected = send(self.lists[side.index()], LVM_GETSELECTEDCOUNT, 0, 0) > 0;
        // 剪貼簿有檔案，或可以貼成檔案的圖片、文字
        let paste = !share_list && !path.is_empty() && (super::clipboard::has_files() || super::clipboard::has_shell_items() || super::clipboard::has_content());
        // 順序同 create_children：新增資料夾、剪下、複製、貼上、重新命名、刪除、複製到另一欄、內容
        let states = [!share_list && !path.is_empty(), selected && !share_list, selected && !share_list, paste, selected && !share_list, selected && !share_list, selected && !share_list, selected];
        // 資源回收筒：只有「刪除」能按（永久刪除選取的項目），「新增資料夾」換成「清空回收筒」；還原在右鍵選單
        let recycle = self.active_in_recycle();
        for (i, (b, on)) in self.action_buttons.iter().zip(states).enumerate() {
            controls::set_enabled(*b, if recycle { i == DELETE_BUTTON && selected } else { on });
        }
        // 直接用 ShowWindow（視窗縮小時 IsWindowVisible 一律是否，util::show 會以為已經藏好了）
        if let Some(new_folder) = self.action_buttons.first() {
            let shown = !self.toolbar_hidden();
            unsafe {
                ShowWindow(*new_folder, if recycle || !shown { SW_HIDE } else { SW_SHOWNA });
                ShowWindow(self.empty_btn, if recycle && shown { SW_SHOWNA } else { SW_HIDE });
            }
        }
        controls::set_enabled(self.empty_btn, recycle && self.active_tab().is_some_and(|t| !t.searching && !t.entries.is_empty()));
        let drives = self.shows_drives(side);
        controls::set_enabled(self.sort_btn, !drives);
        controls::set_enabled(self.view_btn, !drives);
        if self.bin_toolbar.replace(recycle) != recycle {
            if let Some(delete) = self.action_buttons.get(DELETE_BUTTON) {
                set_window_text(*delete, delete_tip(recycle));
                self.set_tooltip(*delete, TTM_UPDATETIPTEXTW);
            }
        }
    }

    /// 讓共用的導覽、搜尋與動作列反映作用中欄位的分頁。
    pub(super) fn update_chrome(&mut self) {
        let side = self.active_side();
        let tab_id = self.active_tab_id();
        let (path, can_back, can_fwd, can_up, query) = match self.tabs.get(&tab_id) {
            // 資源回收筒：上一頁、上一層都回到原本的資料夾
            Some(t) => (t.path.clone(), !t.back.is_empty() || t.recycle.is_some(), !t.forward.is_empty(), paths::up_target(&t.path).is_some() || self.up_to_drives(&t.path) || t.recycle.is_some(), t.query.clone()),
            None => (String::new(), false, false, false, String::new()),
        };
        if self.address_editing && unsafe { GetFocus() } != self.address {
            set_window_text(self.address, &paths::friendly(&path));
        }
        if window_text(self.query) != query {
            self.suppress_query_change = true;
            set_window_text(self.query, &query);
            self.suppress_query_change = false;
        }
        controls::set_enabled(self.back_btn, can_back);
        controls::set_enabled(self.forward_btn, can_fwd);
        controls::set_enabled(self.up_btn, can_up);
        controls::set_enabled(self.refresh_btn, !path.is_empty() || self.shows_drives(side));
        // 「本機」和「網路」頁沒有東西可以依類型、日期、大小篩選
        if self.picker.is_none() {
            unsafe {
                ShowWindow(self.chips, if self.hides_chips(side) || self.toolbar_hidden() { SW_HIDE } else { SW_SHOWNA });
            }
        }
        self.sync_drive_views();
        self.sync_status_views();
        self.update_action_states();
        // 殼層視窗清單登記的位置：作用中分頁顯示的資料夾（讀取新資料夾時 path 還是舊的，讀好才換）；搜尋結果、首頁不登記
        if self.picker.is_none() {
            let location = self.tabs.get(&tab_id).filter(|t| !t.search_mode && !t.path.is_empty()).map(|t| t.path.as_str());
            super::shellwin::set_location(location);
        }
        self.sync_search();
        self.sync_search_cue();
        self.sync_sidebar_selection();
        show(self.clear_btn, self.clear_shown());
        controls::set_checked(self.dual_btn, self.ws.dual);
        controls::set_checked(self.pane_btn, self.settings.preview_pane);
        if !self.op_busy && !self.footer_sticky {
            let where_ = if !self.ws.dual {
                tr!("單欄", "Single pane", "シングルペイン")
            } else if side == Side::Left {
                tr!("左欄", "Left pane", "左ペイン")
            } else {
                tr!("右欄", "Right pane", "右側のペイン")
            };
            self.footer = trn!(self.ws.tab_count(); "{} 個分頁 · {}", "{} tab · {}", "{} tabs · {}", "{} タブ · {}", self.ws.tab_count(), where_);
        }
        let info = self.compute_footer_info(side);
        self.set_footer_info(info);
        for i in 0..2 {
            if let Some(t) = self.bound[i].and_then(|id| self.tabs.get(&id)) {
                set_window_text(self.pane_status[i], &t.status);
            }
        }
        for h in [self.strips[0], self.strips[1], self.chips, self.crumbs] {
            invalidate(h);
        }
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
        // 篩選籤可能變多或變少（換了資料夾）：動作按鈕要不要帶文字跟著重新判斷
        self.sync_action_labels();
        // 顯示的資料夾換了（導覽、切換分頁、雙欄、搜尋）：自動重新整理改監看新的資料夾
        self.sync_watches();
        self.sync_crumb_menu();
        self.sync_inspector();
    }

    /// 清單卡片的外框顏色（分頁列上選取的分頁也用同一個顏色描邊）：拖放到這一欄、或雙欄時作用中的一欄是重點色
    pub(super) fn card_border(&self, i: usize) -> COLORREF {
        let p = &self.theme.pal;
        let dropping = self.drop_pane.is_some_and(|d| d.index() == i);
        if dropping || (self.ws.dual && self.active_side().index() == i) {
            p.accent
        } else {
            theme::blend(p.ink, p.surface, 0.05)
        }
    }

    /// 浮動狀態列左側：選取一個項目時顯示其圖示、名稱與細節；多選時顯示數量與合計大小。
    /// 底部狀態列的文字。沒有選取時是資料夾的項目總數與摘要（見 folder_status_line）；
    /// 選取時是「已選取 N 個項目」與大小等資訊（一個項目時是它的名稱、類型、大小與修改日期）。
    /// 換上狀態列左邊的內容；內容換了時回傳 true（文字淡入並稍微上浮。連續快速變化，
    /// 例如按住方向鍵、框選時不重播，避免文字一直閃）
    fn set_footer_info(&mut self, info: FooterInfo) -> bool {
        let changed = info.title != self.footer_info.title || info.detail != self.footer_info.detail || info.link != self.footer_info.link;
        if changed {
            let now = anim::now();
            if now - self.footer_changed > 350.0 {
                self.footer_fx.restart(0.25, 1.0, now, anim::dur(anim::TOGGLE_MS));
            }
            self.footer_changed = now;
        }
        self.footer_info = info;
        changed
    }

    /// 選取改了：只重算狀態列左邊的選取資訊、只重畫狀態列。`update_chrome` 會重畫整個主視窗與分頁列等，
    /// 框選、按住方向鍵時每次都那樣做會卡。狀態列右邊原本顯示著操作結果時，換回分頁數要整個重新整理。
    pub(super) fn update_selection_footer(&mut self) {
        if self.footer_sticky {
            self.clear_footer_message();
            self.update_chrome();
            return;
        }
        let info = self.compute_footer_info(self.active_side());
        if self.set_footer_info(info) {
            self.invalidate_footer();
        }
        self.sync_inspector();
    }

    fn compute_footer_info(&mut self, side: Side) -> FooterInfo {
        // 選取不再是那個資料夾：不用算它的大小了
        self.folder_size_touched = false;
        let info = self.footer_info_for(side);
        if !self.folder_size_touched {
            self.cancel_folder_size();
        }
        info
    }

    fn footer_info_for(&mut self, side: Side) -> FooterInfo {
        if let Some(info) = self.drive_footer(side) {
            return info;
        }
        let count = self.selected_count(side);
        if count == 0 {
            let (title, detail, link) = self.folder_status_line();
            return FooterInfo { title, detail, link };
        }
        if self.active_in_network() {
            return self.network_footer(side, count);
        }
        if count == 1 {
            if let Some(e) = self.selected_entries(side).into_iter().next() {
                let mut parts = vec![e.name.clone(), e.type_label()];
                // 資源回收筒的資料夾：大小用刪除時記下的（裡面的不再重算）
                if !e.is_dir || (self.active_in_recycle() && e.size > 0) {
                    parts.push(format_size(Some(e.size)));
                } else if let Some(text) = self.folder_size_text(&e) {
                    // 資料夾：在背景算裡面所有檔案的大小（見 request_folder_size）
                    parts.push(text);
                }
                let date = format_filetime(e.modified);
                if !date.is_empty() {
                    parts.push(date);
                }
                // 備註欄藏起來、或視窗太窄放不下時，選取後在這裡看得到
                if let Some(note) = &e.note {
                    parts.push(trf!("備註：{}", "Note: {}", "メモ：{}", note));
                }
                return FooterInfo { title: tr!("已選取 1 個項目", "1 item selected", "1個の項目を選択中").to_string(), detail: parts.join(" · "), link: false };
            }
        }
        let detail = self.selection_detail(side, count);
        FooterInfo { title: trn!(count; "已選取 {} 個項目", "{} item selected", "{} items selected", "{} 件を選択中", group_digits(count as u64)), detail, link: false }
    }

    /// 選了好幾個時的說明（狀態列和預覽窗格）：幾個資料夾、幾個檔案、合計大小
    fn selection_detail(&self, side: Side, count: usize) -> String {
        if count > 5_000 {
            return tr!("大小未計算（選取項目過多）", "Size not calculated (too many items selected)", "サイズは計算されていません（選択項目が多すぎます）").to_string();
        }
        // 直接看清單上的項目，不複製（框選時每 0.1 秒就算一次）
        let (mut bytes, mut folders, mut files) = (0u64, 0usize, 0usize);
        if let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) {
            for i in self.list_selected_indices(self.lists[side.index()]) {
                match tab.row(i) {
                    Some(e) if e.is_dir => folders += 1,
                    Some(e) => {
                        files += 1;
                        bytes += e.size;
                    }
                    None => {}
                }
            }
        }
        trf!("{} 個資料夾 · {} 個檔案 · {}", "{} folders · {} files · {}", "{} 個のフォルダー · {} ファイル · {}", folders, files, format_size(Some(bytes)))
    }

    /// 選取一個資料夾時狀態列的大小：算好的（一分鐘內、之後沒有檔案作業改過）直接用，否則在背景算
    /// （等選取停 0.2 秒才開始，按住方向鍵經過的資料夾不會每個都算），先顯示「正在計算大小…」。
    /// 連結、網路上的資料夾不算。
    fn folder_size_text(&mut self, e: &Entry) -> Option<String> {
        let path = e.full_path();
        if e.is_link || !fs::on_local_drive(&path) {
            return None;
        }
        self.folder_size_touched = true;
        let key = paths::path_key(&path);
        let now = unsafe { GetTickCount64() };
        if let Some(r) = self.sizes.results.get(&key).filter(|r| feather_core::foldersize::status_fresh(r, now)) {
            // 有算好的：之前選的那個不用再算了
            self.cancel_folder_size();
            return Some(feather_core::foldersize::status_text(&r.size));
        }
        let calculating = tr!("正在計算大小…", "Calculating size…", "サイズを計算中…").to_string();
        if self.folder_size_job.as_ref().is_some_and(|(k, c)| *k == key && !c.load(Ordering::Relaxed)) {
            return Some(calculating);
        }
        self.cancel_folder_size();
        // 拖放中、或檔案作業正在動它：做完再算
        if !self.sizes.queue.holding(&key) {
            let cancel = self.sizes.queue.start_status(key.clone(), path, e.modified);
            self.folder_size_job = Some((key, cancel));
        }
        Some(calculating)
    }

    /// 可能有磁碟增減（WM_DEVICECHANGE、殼層的磁碟通知）：稍等一下再看磁碟清單；沒變的話之後再看幾次，
    /// 因為裝置插上後要一點時間才指派磁碟代號。
    pub(super) fn schedule_drive_check(&mut self) {
        self.drive_checks = 4;
        unsafe {
            SetTimer(self.hwnd, TIMER_DRIVES, 400, std::ptr::null());
        }
    }

    /// TIMER_DRIVES：看磁碟清單有沒有變；沒變而且還有次數時一秒後再看
    pub(super) fn on_drive_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_DRIVES);
        }
        self.scan_devices();
        if self.refresh_drives() || self.drive_checks <= 1 {
            self.drive_checks = 0;
            return;
        }
        self.drive_checks -= 1;
        unsafe {
            SetTimer(self.hwnd, TIMER_DRIVES, 1000, std::ptr::null());
        }
    }

    pub(super) fn stop_drive_events(&mut self) {
        super::watch::unregister_drive_events(std::mem::take(&mut self.drive_events));
    }

    fn cancel_folder_size(&mut self) {
        if let Some((_, cancel)) = self.folder_size_job.take() {
            cancel.store(true, Ordering::Relaxed);
            // 畫面上還看得到它的話，清單那邊接著算
            self.sizes_touch(false);
        }
    }

    /// 重算狀態列左邊（背景的結果到了：資料夾大小、磁碟空間），內容換了就重畫，不重播淡入
    fn refresh_footer_quietly(&mut self) {
        let info = self.compute_footer_info(self.active_side());
        let changed = info.title != self.footer_info.title || info.detail != self.footer_info.detail || info.link != self.footer_info.link;
        self.footer_info = info;
        if changed {
            self.invalidate_footer();
        }
    }

    /// 在背景讀各磁碟的剩餘空間（側欄的用量條、狀態列）；光碟機不讀（光碟沒有剩餘空間可言）。
    ///
    /// 本機磁碟馬上讀；網路磁碟另外讀（斷線時可能要等很久，不能拖住本機的），`force` 為 false 時最多每
    /// [`REMOTE_SPACE_SECS`] 秒一次。`force` 用在檔案作業完成、按 F5、磁碟清單變了；切回視窗與計時器用 false。
    pub(super) fn refresh_drive_space(&mut self, force: bool) {
        unsafe {
            SetTimer(self.hwnd, TIMER_SPACE, SPACE_MS, std::ptr::null());
        }
        for remote in [false, true] {
            let r = &mut self.space_reads[remote as usize];
            // 上一輪卡住（例如斷線的網路磁碟）一分鐘以上：不再等它
            if r.busy && r.at.is_none_or(|t| t.elapsed().as_secs() < 60) {
                // 正在讀的可能是變更前的數字：讀完再讀一次
                r.again |= force;
                continue;
            }
            if remote && !force && r.at.is_some_and(|t| t.elapsed().as_secs() < REMOTE_SPACE_SECS) {
                continue;
            }
            *r = SpaceRead { busy: true, again: false, at: Some(std::time::Instant::now()) };
            std::thread::spawn(move || {
                for (root, kind) in fs::drives() {
                    if kind != DRIVE_CDROM && (kind == DRIVE_REMOTE) == remote {
                        let space = fs::disk_space(&root);
                        let label = fs::volume_label(&root);
                        post(WorkerMsg::DriveSpace { root, space, label });
                    }
                }
                post(WorkerMsg::DriveSpaceDone { remote });
            });
        }
    }

    pub(super) fn on_drive_space_done(&mut self, remote: bool) {
        let r = &mut self.space_reads[remote as usize];
        r.busy = false;
        if std::mem::take(&mut r.again) {
            self.refresh_drive_space(true);
        }
    }

    /// 視窗在最前面時每隔幾秒讀一次（別的程式也會寫入檔案）；切走或縮小就停，切回來時 WM_ACTIVATE 會再開始
    pub(super) fn on_space_timer(&mut self) {
        if unsafe { GetForegroundWindow() } == self.hwnd {
            self.refresh_drive_space(false);
        } else {
            unsafe {
                KillTimer(self.hwnd, TIMER_SPACE);
            }
        }
    }

    /// 起始資料夾：開啟時（沒有還原分頁時）與 Win+E 的首頁，也是沒有資料夾可沿用時開的地方。
    /// 沒有指定、或指定的資料夾不在了（例如拔掉隨身碟）時是使用者資料夾；網路位置不先檢查（離線時會卡很久）
    pub(super) fn start_folder(&self) -> String {
        if let Some(f) = self.settings.start_folder.as_deref() {
            if f == paths::DRIVES_PAGE || f == paths::NETWORK_PAGE {
                // 選擇器要從資料夾開始
                return if self.picker_mode() { fs::profile_dir() } else { f.into() };
            }
            if self.can_open_folder(f) {
                return f.to_string();
            }
        }
        fs::profile_dir()
    }

    /// 設定裡指定的位置現在能不能開。網路位置和手機不先檢查（離線或鎖定時會卡很久）
    pub(super) fn can_open_folder(&self, f: &str) -> bool {
        if f == paths::DRIVES_PAGE || f == paths::NETWORK_PAGE || paths::is_device_path(f) {
            return true;
        }
        let network = paths::is_unc(f) || paths::drive_root(f).is_some_and(|r| matches!(fs::drive_kind(&r), paths::DriveKind::Network));
        network || fs::is_dir(f)
    }

    /// 磁碟根目錄顯示「Windows (C:)」，其他位置照資料夾名稱
    pub(super) fn location_title(&self, path: &str) -> String {
        if paths::is_drive_root(path) {
            let label = paths::drive_root(path).and_then(|r| self.drive_labels.get(&r));
            if let Some(name) = paths::drive_name(path, label.map_or("", String::as_str), fs::drive_kind(path)) {
                return name;
            }
        }
        paths::tab_title(path)
    }

    pub(super) fn on_drive_space(&mut self, root: String, space: Option<(u64, u64)>, label: Option<String>) {
        let Some(key) = paths::drive_root(&root) else { return };
        let renamed = match label {
            Some(l) => self.drive_labels.insert(key.clone(), l.clone()).as_ref() != Some(&l),
            None => self.drive_labels.remove(&key).is_some(),
        };
        if renamed {
            self.rename_drive_nodes();
            for h in [self.strips[0], self.strips[1]] {
                invalidate(h);
            }
            self.sync_search_cue();
        }
        let changed = match space {
            Some(s) => self.drive_space.insert(key, s).is_none_or(|old| !feather_core::format::same_space(old, s)),
            None => self.drive_space.remove(&key).is_some(),
        };
        if changed {
            invalidate(self.tree);
            self.refresh_footer_quietly();
        }
        if renamed || changed {
            self.sync_drive_views();
            // 預覽窗格上「本機」選到的磁碟：容量或名稱換了
            self.sync_inspector();
        }
    }

    /// 剪貼簿換了內容：重新讀「剪下」的項目，有變就重畫清單
    pub(super) fn read_cut_files(&mut self) {
        let cut: HashSet<String> = super::clipboard::cut_files(self.hwnd).iter().map(|p| paths::path_key(p)).collect();
        if cut != self.cut_paths {
            self.cut_paths = cut;
            for side in [Side::Left, Side::Right] {
                invalidate(self.lists[side.index()]);
            }
        }
    }

    /// 清單上要淡一點：隱藏的項目、剪下還沒貼上的項目
    pub(super) fn dimmed(&self, e: &feather_core::entry::Entry) -> bool {
        e.hidden || (!self.cut_paths.is_empty() && self.cut_paths.contains(&paths::path_key(&e.full_path())))
    }

    pub(super) fn activate(&mut self, side: Side) {
        if side == Side::Right && !self.ws.dual {
            return;
        }
        if self.ws.active != side {
            self.ws.active = side;
            self.footer_sticky = false;
            self.update_chrome();
            // 資料夾大小：作用中的那一欄先算
            self.sizes_touch(false);
        }
    }

    /// 側欄標頭的版面（寬 `sidebar` 像素的側欄）：圖示的大小、位置與要不要顯示名稱照設定
    fn brand_header(&self, sidebar: i32) -> feather_core::brand::Header {
        use feather_core::brand::{self, HeaderSpec, Look};
        let spec = HeaderSpec::for_sidebar(sidebar, |v| self.theme.s(v));
        let st = &self.settings;
        let look = Look { size: st.logo_size, dx: self.theme.s(st.logo_offset_x), dy: self.theme.s(st.logo_offset_y), name: st.show_brand_name };
        brand::header(&spec, self.logo.as_ref().map(|l| (l.width, l.height)), look)
    }

    pub(super) fn tree_rect(&self, l: &Layout, bottom: i32) -> RECT {
        // 不顯示圖示與名稱時，資料夾樹從側欄卡片上緣開始（只留圓角的空間）
        let gap = if self.rail() { self.s(8) } else if self.settings.show_brand { self.s(16) } else { self.s(14) };
        let inset = if self.rail() { self.s(4) } else { self.s(8) };
        RECT { left: l.sidebar.left + inset, top: l.brand.bottom + gap, right: l.sidebar.right - inset, bottom }
    }

    // ------------------------------------------------------------ 交叉淡化

    /// 某一欄內容切換時要交叉淡化的範圍：清單卡片；作用中的欄另外加上大標題與底部狀態列。
    pub(super) fn content_fade_areas(&self, side: Side) -> Vec<RECT> {
        let l = &self.layout;
        let mut v = vec![l.panes[side.index()].inflate(self.s(4), self.s(6))];
        if side == self.active_side() {
            v.push(l.crumbs.inflate(self.s(4), self.s(4)));
            v.push(l.footer.inflate(self.s(4), self.s(4)));
        }
        v
    }

    /// 分頁列以下整個內容區（雙欄切換、關閉分頁可能改變欄數）。
    fn whole_content_area(&self) -> RECT {
        let l = &self.layout;
        RECT { left: l.content_left, top: l.strips[0].top, right: l.content_right, bottom: l.footer.bottom }.inflate(self.s(6), self.s(8))
    }

    /// 擷取目前畫面並蓋上；回傳值離開作用域時淡出，呈現舊內容淡成新內容。
    pub(super) fn crossfade(&self, areas: Vec<RECT>, ms: f64) -> anim::Crossfade {
        anim::Crossfade::begin(self.hwnd, &areas, ms)
    }






    // ------------------------------------------------------------ 命令

    fn command(&mut self, cmd: u16, code: u16, ctl: HWND) {
        // 清單的改名框取得焦點、打字時，清單會把它的通知轉送過來。那不是命令：當成命令更新工具列的話，
        // 版面一重排（欄寬重設）改名框就被收掉
        if ctl != 0 && self.lists.contains(&unsafe { GetParent(ctl) }) {
            return;
        }
        if ctl == self.query && code as u32 == EN_CHANGE {
            if !self.suppress_query_change {
                let text = window_text(self.query);
                if let Some(t) = self.active_tab_mut() {
                    t.query = text;
                }
                self.live_filter();
                show(self.clear_btn, self.clear_shown());
                unsafe {
                    InvalidateRect(self.hwnd, &self.layout.search, 0);
                }
            }
            return;
        }
        if ctl == self.address && code as u32 == EN_CHANGE {
            self.address_changed();
            return;
        }
        if (ctl == self.address || ctl == self.query) && (code as u32 == EN_SETFOCUS || code as u32 == EN_KILLFOCUS) {
            if code as u32 == EN_SETFOCUS {
                post_select_all(ctl);
            }
            if ctl == self.address && code as u32 == EN_KILLFOCUS {
                self.end_address_edit();
            }
            unsafe {
                if ctl == self.query {
                    // 焦點轉移完成後再判斷（此時 GetFocus 還不一定是新的視窗）
                    PostMessageW(self.hwnd, WM_APP_SEARCH, 0, 0);
                }
                InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
            return;
        }
        if ctl == self.address || ctl == self.query {
            return;
        }
        if self.picker_command(cmd, code, ctl) {
            return;
        }
        match cmd {
            id::SIDEBAR => self.toggle_sidebar(),
            id::TOOLBAR => self.toggle_toolbar(),
            id::BACK => self.go_back(),
            id::FORWARD => self.go_forward(),
            id::UP => self.go_up(),
            id::REFRESH => {
                let id = self.active_tab_id();
                self.sizes_recompute();
                self.refresh_tab(id);
                self.refresh_drive_space(true);
            }
            id::CLEAR => {
                let cancelling = self.active_tab().is_some_and(|t| t.working());
                self.clear_or_cancel();
                if !cancelling {
                    // 清掉搜尋就回到清單，搜尋收回成按鈕
                    self.focus_list(self.active_side());
                    self.sync_search();
                }
            }
            id::SEARCH => self.open_search(),
            id::SORT_MENU => self.sort_menu(),
            id::UNDO => self.undo(),
            id::SEARCH_SCOPE => self.scope_menu(),
            id::QUICKLOOK => {
                let side = self.active_side();
                self.toggle_quicklook(side);
            }
            id::VIEW_MENU => self.view_menu(),
            id::SHOW_COMPACT => self.toggle_compact(),
            id::SHOW_EXTENSIONS => self.toggle_extensions(),
            c if (id::VIEW_FIRST..id::VIEW_FIRST + 8).contains(&c) => {
                if let Some(mode) = feather_core::view::ViewMode::from_digit((c - id::VIEW_FIRST + 1) as u8) {
                    self.set_view_mode(mode);
                }
            }
            c if (id::SORT_NAME..=id::SORT_DESC).contains(&c) => self.sort_command(c),
            id::NEW_FOLDER => self.new_folder(),
            id::EMPTY_BIN => self.empty_recycle_bin(),
            id::EDIT_NOTE => self.edit_note(),
            id::MOVE_TO_NEW_FOLDER => self.move_to_new_folder(),
            id::CUT => self.clipboard_files(true),
            id::COPY => self.clipboard_files(false),
            id::PASTE => self.paste(),
            id::RENAME => self.begin_rename(),
            // 按住 Shift 點「刪除」（按鈕或右鍵選單）是永久刪除，和檔案總管相同
            id::DELETE => self.delete_selection(key_down(VK_SHIFT)),
            id::DUAL => self.toggle_dual(),
            id::PREVIEW_PANE => self.toggle_preview_pane(),
            id::COPY_ACROSS => self.copy_across(),
            id::HIDDEN => self.toggle_hidden(),
            id::PROPERTIES => self.properties(),
            id::SETTINGS => self.open_settings(),
            id::HELP => self.show_help(),
            id::OPEN => self.open_selection(self.active_side()),
            id::OPEN_NEW_TAB => self.open_in_new_tab(),
            id::OPEN_LOCATION => self.open_location(),
            id::RESTORE => self.restore_selected(),
            id::OPEN_POWERSHELL => self.open_powershell_here(),
            id::COPY_PATH => self.copy_path(),
            id::SELECT_ALL => self.select_all(self.active_side()),
            id::PIN_DROPPED => {
                for (dirs, group) in std::mem::take(&mut self.pending_pins) {
                    self.pin_to_group(dirs, group.as_deref());
                }
            }
            _ => {}
        }
        self.update_chrome();
    }

    /// 麵包屑箭頭：開啟或關閉那一段的子資料夾選單（見 crumbmenu.rs）。
    /// `hover`：只是滑鼠移到這個箭頭，另一段的選單開著時才換成這一段的。
    fn crumb_menu_action(&mut self, index: usize, hover: bool) {
        let open = crumbmenu::segment(&self.crumb_menu);
        if hover && (open.is_none() || open == Some(index)) {
            return;
        }
        if !hover && open == Some(index) {
            self.close_crumb_menu();
            return;
        }
        let segments = crumb_model();
        let Some((_, path)) = segments.get(index) else { return };
        let Some(anchor) = crumbs::arrow_rect(self.crumbs, index) else { return };
        let tab = self.active_tab_id();
        // 順序與清單相同：分頁目前的排序
        let (sort_col, desc) = self.tabs.get(&tab).map(|t| (t.sort_col, t.desc)).unwrap_or((0, false));
        self.cancel_hover();
        crumbmenu::open(
            &mut self.crumb_menu,
            crumbmenu::Request {
                segment: index,
                tab,
                path: path.clone(),
                current: segments.get(index + 1).map(|s| s.0.clone()),
                anchor,
                show_hidden: self.show_hidden,
                sort_col,
                desc,
            },
        );
        invalidate(self.crumbs);
    }

    /// 關閉麵包屑的子資料夾選單（沒開著時什麼都不做）。
    pub(super) fn close_crumb_menu(&mut self) {
        if crumbmenu::close(&mut self.crumb_menu) {
            invalidate(self.crumbs);
        }
    }

    /// 子資料夾選單選了一個資料夾：在選單所屬的分頁開啟（一般的導覽，可以按上一頁回來）。
    /// 選的是目前位置經過的資料夾時，到了那一層選取原本所在的子資料夾（同點麵包屑的名稱）。
    pub(super) fn pick_crumb_menu(&mut self, path: String) {
        let Some((tab, _)) = crumbmenu::target(&self.crumb_menu) else { return };
        self.close_crumb_menu();
        if tab != self.active_tab_id() {
            return;
        }
        let segments = crumb_model();
        let select = segments
            .iter()
            .position(|s| paths::same_path(&s.1, &path))
            .and_then(|k| segments.get(k + 1))
            .map(|s| vec![s.1.clone()])
            .unwrap_or_default();
        self.navigate(tab, &path, NavKind::Normal, select);
        self.update_chrome();
    }

    /// 換了分頁或資料夾：子資料夾選單列的已經不是麵包屑上的那一層，關掉。
    fn sync_crumb_menu(&mut self) {
        let Some((tab, path)) = crumbmenu::target(&self.crumb_menu) else { return };
        let still = tab == self.active_tab_id()
            && crumbmenu::segment(&self.crumb_menu).and_then(|i| crumb_model().get(i).map(|s| paths::same_path(&s.1, path))).unwrap_or(false);
        if !still {
            self.close_crumb_menu();
        }
    }

    /// 點了滑鼠（含標題列、邊框）：點在選單外面就關閉選單。點的是麵包屑的箭頭時交給麵包屑（換選單或關閉）。
    fn crumb_menu_click(&mut self, msg: &MSG) {
        if !crumbmenu::is_open(&self.crumb_menu) || msg.hwnd == self.crumb_menu.popup {
            return;
        }
        if msg.hwnd == self.crumbs && crumbs::arrow_at(self.crumbs, msg.pt).is_some() {
            return;
        }
        self.close_crumb_menu();
    }

    /// 麵包屑：前往上層資料夾（並選取原本所在的子資料夾），或切換成輸入模式。
    /// `new_tab`：中鍵點的，在新分頁開啟（見 `open_in_background_tab`）
    fn crumb_action(&mut self, index: usize, new_tab: bool) {
        if index == crumbs::EDIT {
            self.begin_address_edit();
            return;
        }
        let segments = crumb_model();
        let Some((_, target)) = segments.get(index) else { return };
        if new_tab {
            let target = target.clone();
            self.open_in_background_tab(self.active_side(), &target);
            return;
        }
        let select: Vec<String> = segments.get(index + 1).map(|s| vec![s.1.clone()]).unwrap_or_default();
        let id = self.active_tab_id();
        self.navigate(id, &target.clone(), NavKind::Normal, select);
    }

    /// 路徑列按右鍵：複製那一層的路徑；按在空白處或「…」時是目前的資料夾
    pub(super) fn crumb_context_menu(&mut self, pt: POINT) {
        self.close_crumb_menu();
        // 「最近使用的檔案」「資源回收筒」沒有資料夾路徑
        if self.active_tab().is_none_or(|t| t.recent || t.recycle.is_some()) {
            return;
        }
        let segments = crumb_model();
        let pointed = crumbs::segment_at(self.crumbs, pt).and_then(|i| segments.get(i));
        let Some(path) = pointed.or_else(|| segments.last()).map(|s| s.1.clone()).filter(|p| has_folder_path(p)) else { return };
        if popup_menu(self.hwnd, &[(id::COPY_PATH, tr!("複製路徑", "Copy path", "パスのコピー"), true)], pt).is_some() {
            self.copy_folder_path(&path);
        }
    }

    /// 路徑列、分頁右鍵的「複製路徑」
    pub(super) fn copy_folder_path(&mut self, path: &str) {
        match super::clipboard::set_text(self.hwnd, &paths::friendly(path)) {
            Ok(()) => self.set_footer(tr!("已複製路徑", "Path copied", "パスをコピーしました").into()),
            Err(e) => self.show_error(&e),
        }
    }

    /// 說明頁（? 按鈕、F1）：獨立的視窗，快速鍵一覽從快速鍵表產生（見 help.rs）。
    /// 正在搜尋（搜尋框開著或顯示搜尋結果）時直接開在「搜尋」那一頁。
    pub(super) fn show_help(&mut self) {
        self.hide_preview();
        let searching = self.search_open.target() > 0.5 || self.active_tab().is_some_and(|t| t.search_mode);
        let topic = if searching { super::help::Topic::Search } else { super::help::Topic::Shortcuts };
        super::help::open(self.hwnd, super::help::pages(&self.settings, &self.keymap), topic);
    }

    pub(super) fn show_error(&mut self, text: &str) {
        self.set_footer(tr!("無法完成操作", "Couldn't complete the operation", "操作を完了できませんでした").into());
        dialog::error(self.hwnd, tr!("無法完成操作", "Couldn't complete the operation", "操作を完了できませんでした"), text);
    }

    fn restore_focus(&self) {
        let target = if self.last_focus != 0 && unsafe { IsWindow(self.last_focus) != 0 && IsWindowVisible(self.last_focus) != 0 && IsChild(self.hwnd, self.last_focus) != 0 } {
            self.last_focus
        } else {
            self.lists[self.active_side().index()]
        };
        unsafe {
            SetFocus(target);
        }
    }

    pub(super) fn hide_preview(&mut self) {
        let owner = self.hwnd;
        preview::close(&mut self.preview, owner);
        self.sync_label_tips();
    }

    // ------------------------------------------------------------ 分隔線拖曳

    fn splitter_at(&self, x: i32, y: i32) -> Option<Drag> {
        let grow = self.s(2);
        if !self.rail() && self.layout.sidebar_splitter.inflate(grow, 0).contains(x, y) {
            return Some(Drag::Sidebar);
        }
        if self.layout.pane_splitter.is_some_and(|r| r.inflate(grow, 0).contains(x, y)) {
            return Some(Drag::Split);
        }
        if self.layout.inspector_splitter.is_some_and(|r| r.inflate(grow, 0).contains(x, y)) {
            return Some(Drag::Inspector);
        }
        None
    }

    fn drag_to(&mut self, x: i32) {
        match self.drag {
            Some(Drag::Sidebar) => {
                let w = ((x - self.layout.sidebar.left) * 96 / self.theme.dpi as i32).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
                if w != self.settings.sidebar_width {
                    self.settings.sidebar_width = w;
                    self.relayout_while_dragging();
                }
            }
            Some(Drag::Split) => {
                let area_left = self.layout.content_left;
                // 兩欄清單佔的範圍（開著預覽窗格時右緣在窗格左邊）
                let area_w = (self.layout.panes[1].right - area_left).max(1);
                let pct = ((x - area_left) * 100 / area_w).clamp(SPLIT_MIN, SPLIT_MAX);
                if pct != self.settings.split_percent {
                    self.settings.split_percent = pct;
                    self.relayout_while_dragging();
                }
            }
            Some(Drag::Inspector) => {
                // 窗格的右緣固定在內容區右緣，左緣跟著滑鼠（游標在縫的中間）
                let px = self.layout.content_right - x - self.s(6);
                let w = (px * 96 / self.theme.dpi as i32).clamp(PANE_MIN, PANE_MAX);
                if w != self.settings.preview_pane_width {
                    self.settings.preview_pane_width = w;
                    self.relayout_while_dragging();
                }
            }
            None => {}
        }
    }

    /// 拖分隔線時的重新排版：等畫面合成完才移動子視窗，移完立刻把整個視窗畫好。只等 WM_PAINT 的話，
    /// 滑鼠一直移動時主視窗的底圖會落後子視窗，各部分位置對不齊、看起來像果凍一樣晃（Win10 特別明顯）
    fn relayout_while_dragging(&mut self) {
        unsafe {
            DwmFlush();
        }
        self.relayout();
        unsafe {
            RedrawWindow(self.hwnd, std::ptr::null(), 0, RDW_UPDATENOW | RDW_ALLCHILDREN);
        }
    }

    fn end_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            // 放開後：藏起來的小箭頭放回去、擦掉拖曳線
            if drag == Drag::Sidebar {
                unsafe {
                    ShowWindow(self.sidebar_btn, SW_SHOWNA);
                }
            }
            if drag == Drag::Inspector {
                // 放不下的寬度不記下來（下次從看到的寬度開始拖）
                if self.layout.inspector.width() > 0 {
                    self.settings.preview_pane_width = (self.layout.inspector.width() * 96 / self.theme.dpi as i32).clamp(PANE_MIN, PANE_MAX);
                }
                self.inspector.resized();
                self.sync_inspector();
            }
            invalidate(self.hwnd);
            if let Err(e) = write_settings(&self.settings) {
                self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
            }
        }
    }


}

fn post_select_all(edit: HWND) {
    unsafe {
        PostMessageW(edit, EM_SETSEL, 0, -1);
    }
}

pub(super) fn create_edit(parent: HWND, cid: u16, name: &str) -> HWND {
    let class = wide("Edit");
    let n = wide(name);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            0,
            0,
            10,
            10,
            parent,
            cid as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        // 可及性名稱：Edit 沒有標籤時，以視窗文字以外的方式不易提供；改用提示文字。
        let _ = n;
        SendMessageW(h, EM_LIMITTEXT, 32_767, 0);
        h
    }
}

fn create_static(parent: HWND) -> HWND {
    let class = wide("Static");
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | SS_ENDELLIPSIS | 0x0200, /* SS_CENTERIMAGE */
            0,
            0,
            10,
            10,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    }
}

/// 顯示右鍵選單，回傳選取的命令。id 為 0 的項目是分隔線。
/// 簡單的右鍵選單（分頁的選單）：(命令, 文字, 可用)，命令 0 是分隔線。字型跟著文字大小（見 menu.rs）。
pub(super) fn popup_menu(owner: HWND, items: &[(u16, &str, bool)], pt: POINT) -> Option<u16> {
    let items: Vec<menu::Item> = items
        .iter()
        .map(|(cid, text, enabled)| {
            if *cid == 0 {
                menu::Item::Separator
            } else {
                menu::Item::Command { id: *cid, text, glyph: None, mark: menu::Mark::None, on: false, enabled: *enabled }
            }
        })
        .collect();
    menu::popup_at(owner, pt, &items)
}

/// 有路徑可以複製的位置：「本機」「網路」這類總覽頁不是資料夾
pub(super) fn has_folder_path(path: &str) -> bool {
    !path.is_empty() && path != paths::DRIVES_PAGE && path != paths::NETWORK_PAGE
}

// ---------------------------------------------------------------- 視窗程序

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一個資料夾連改幾次檢視，每次都要存得進去（不能被誤認成別的視窗改過）
    #[test]
    fn repeated_view_changes_are_saved() {
        let file = std::env::temp_dir().join(format!("stillfeather-views-test-{}.json", std::process::id()));
        let path = file.to_string_lossy().into_owned();
        let last = std::sync::Mutex::new(Some(FolderViews::default()));
        let mut views = FolderViews::default();
        for mode in [ViewMode::Large, ViewMode::List, ViewMode::Details, ViewMode::Large, ViewMode::List] {
            views.set("C:\\a", mode, ViewMode::Details);
            save_shared(&path, &last, &views, FolderViews::from_json, &views.to_json()).unwrap();
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{path}.lock"));
    }
}
