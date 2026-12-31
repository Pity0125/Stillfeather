//! 主視窗：左側全高的側欄卡片（程式名稱、資料夾樹），
//! 右側依序是麵包屑與搜尋膠囊、底線分頁、篩選籤與動作按鈕、檔案清單卡片、底部狀態列。
//!
//! 這個檔案是主視窗本體：全域存取、`App` 的欄位、建立控制項與套用主題、路徑輸入框、工具列狀態同步、
//! 命令（WM_COMMAND）與說明。其他部分依功能放在子模組（多半是 `impl App`）：
//! `startup`（啟動與訊息迴圈）、`persist`（設定、工作階段與資料夾檢視的檔案）、`layout`（版面與分隔線）、
//! `paint`（繪製）、`footer`（狀態列與磁碟空間）、`welcome`（歡迎畫面與更新說明）、`crumbcmd`（麵包屑選單）、
//! `tab`（分頁的狀態）、`nav`（導覽）、`search`（搜尋與篩選條件）、`tabmgr`（分頁、雙欄與還原分頁）、
//! `fileactions`（檔案操作）、`config`（設定與系統變更）、`keys`（鍵盤）、`winproc`（視窗程序）等。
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

// 依功能拆開的部分（多半是 `impl App`；這裡是主視窗本體：欄位、建立控制項、狀態同步與命令）
mod config;
mod fileactions;
pub(in crate::win) use fileactions::InUse;
mod keys;
mod mediacols;
mod nav;
mod network;
mod projects;
pub(super) use network::computer_names;
mod notes;
mod sizecol;
mod status;
pub(in crate::win) use status::StatusMenu;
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
mod persist;
pub use persist::*;
mod crumbcmd;
mod footer;
mod layout;
mod paint;
mod startup;
mod welcome;
pub(super) use startup::run;
use startup::run_window;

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
/// 在螢幕座標 lParam 顯示只有「…設定」的右鍵選單，wParam 是設定的分類（見 `App::settings_menu`）
pub const WM_APP_SETTINGS_MENU: u32 = WM_APP + 49;
/// 設定 › 意見回報關掉設定視窗後才寄好：在狀態列說明結果（見 settings_dialog::send_feedback）
pub const WM_APP_FEEDBACK: u32 = WM_APP + 24;
/// 改名時按 Tab：上一個存完（或沒有改）之後改下一個
pub const WM_APP_RENAME_NEXT: u32 = WM_APP + 25;
/// 點了路徑列建議清單的一列（wparam＝第幾列）
pub const WM_APP_SUGGEST: u32 = WM_APP + 26;
/// 側欄兩個釘選組成新標籤：問名稱（見 tree.rs）
pub const WM_APP_PIN_GROUP: u32 = WM_APP + 29;
/// 「用裡面的檔名命名」背景讀完了（lparam：Box<FolderName>）
pub const WM_APP_FOLDER_NAME: u32 = WM_APP + 46;
/// 背景查完設了狀態的項目（lparam：Box<Vec<filekey::Found>>）
pub const WM_APP_TRACKED: u32 = WM_APP + 47;
/// 清單空白處雙擊：回上一層（wparam：分頁代號，見 `App::blank_click`）
pub const WM_APP_BLANK_UP: u32 = WM_APP + 48;

/// 快速前往的來源：最近去過的（新到舊）、釘選的（路徑, 名稱）
type QuickSources = (Vec<String>, Vec<(String, String)>);

/// 背景讀完的「用裡面的檔名命名」（見 [`App::folder_name_ready`]）
pub struct FolderName {
    pub(super) tab: TabId,
    pub(super) path: String,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) name: Result<String, super::foldernames::Why>,
}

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
/// 把鎖定的分頁先寫進 session.json（見 `App::remember_locked_later`）
pub const TIMER_LOCKED: usize = 30;
/// 啟動時等背景圖的上限（毫秒，見 startup::reveal）
const REVEAL_MS: u64 = 250;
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
    /// 拖放到側欄「資源回收筒」後，稍後刪除（見 dragdrop.rs）
    pub const DELETE_DROPPED: u16 = 142;
    /// 右鍵選單的「在這裡開啟 PowerShell 視窗」
    pub const OPEN_POWERSHELL: u16 = 208;
    /// 右鍵選單的「移到新資料夾…」
    pub const MOVE_TO_NEW_FOLDER: u16 = 209;
    pub const NAME_FROM_FILES: u16 = 218;
    /// 右鍵「在檔案總管固定到開始」（程式、捷徑）
    pub const ADD_TO_START: u16 = 219;
    /// 「專案」頁上找不到的項目：清掉它的狀態
    pub const REMOVE_PROJECT: u16 = 279;
    /// 右鍵「狀態 ▸」：進行中、等待中、未開始、完成（STATUS_FIRST + 0～3，順序同 feather_core::status::State）、
    /// 到期日…、清除狀態
    pub const STATUS_FIRST: u16 = 226;
    pub const STATUS_DUE: u16 = 230;
    pub const STATUS_CLEAR: u16 = 231;
    /// 篩選籤「狀態」選單：不限、未完成、逾期、四個狀態（STATUS_IS_FIRST + 0～3）
    pub const STATUS_ANY: u16 = 232;
    pub const STATUS_OPEN: u16 = 233;
    pub const STATUS_OVERDUE: u16 = 234;
    pub const STATUS_IS_FIRST: u16 = 235;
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
    /// 右鍵選單的「…設定」：SETTINGS_PAGE + settings_dialog 的分類編號
    pub const SETTINGS_PAGE: u16 = 340;
    pub const TAB_NEW: u16 = 220;
    pub const TAB_DUPLICATE: u16 = 221;
    pub const TAB_MOVE_LEFT: u16 = 222;
    pub const TAB_MOVE_RIGHT: u16 = 223;
    pub const TAB_CLOSE: u16 = 224;
    /// 分頁右鍵的「複製路徑」：複製那個分頁的資料夾（不掛 Ctrl+Shift+C，那個快速鍵複製的是選取的項目）
    pub const TAB_COPY_PATH: u16 = 225;
    /// 分頁右鍵的「鎖定分頁」「解除鎖定」
    pub const TAB_LOCK: u16 = 143;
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
    pub const SORT_STATUS: u16 = 277;
    pub const SORT_DUE: u16 = 278;
    /// 分組方式（GroupBy::ALL 的順序，310…315）與方向
    pub const GROUP_FIRST: u16 = 310;
    pub const GROUP_ASC: u16 = 316;
    pub const GROUP_DESC: u16 = 317;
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
    /// 「檢視 › 欄寬回到自動」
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
    /// 「專案」頁上一批項目讀到的大小、修改時間（見 projects.rs）
    Projects { tab: TabId, generation: u64, found: Vec<projects::Found> },
    /// 資源回收筒讀好了（見 recyclebin.rs）：清單項目、每一項的紀錄、是否超過上限
    Recycle { tab: TabId, generation: u64, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool },
    /// 資源回收筒自動重新讀取的結果（有變才換掉清單，見 watch.rs）
    RecycleAuto { tab: TabId, generation: u64, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool },
    /// 一個資料夾的大小算好了（清單「大小」欄或狀態列，見 win/foldersize.rs）
    FolderSize(crate::win::foldersize::Done),
    /// 一個磁碟的剩餘空間讀好了；這一輪（本機或網路磁碟）都讀完了（見 refresh_drive_space）
    DriveSpace { root: String, space: Option<(u64, u64)>, label: Option<String> },
    DriveSpaceDone { remote: bool },
    /// 背景圖讀好了（見 win/background.rs）
    Backdrop(crate::win::background::Loaded),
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
    /// 「新增網路位置」加的位置（見 scan_net_places）
    NetPlaces(Vec<super::netplaces::NetPlace>),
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
                Some(t) if t.projects => tr!("專案", "Projects", "プロジェクト").to_string(),
                Some(t) => a.location_title(&t.display_path()),
                None => String::new(),
            })
            .collect(),
        locked: g.tabs.iter().map(|id| a.tabs.get(id).is_some_and(|t| t.locked)).collect(),
        icons: g.tabs.iter().map(|id| tab_icon(a.tabs.get(id))).collect(),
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

/// 分頁標題前面的圖示
fn tab_icon(tab: Option<&Tab>) -> tabs::TabIcon {
    use super::tree::Place;
    let (glyph, place) = match tab {
        Some(t) if t.display_path() == paths::DRIVES_PAGE && !t.search_mode => (glyph::THIS_PC, Some(Place::ThisPc)),
        Some(t) if t.display_path() == paths::NETWORK_PAGE && !t.search_mode => (glyph::NETWORK, Some(Place::Network)),
        Some(t) if paths::unc_server(&t.display_path()).is_some() && !t.search_mode => (glyph::MONITOR, Some(Place::Computer)),
        Some(t) if t.recent => (glyph::HISTORY, Some(Place::Recent)),
        Some(t) if t.projects => (glyph::STATUS, Some(Place::Projects)),
        Some(t) if t.recycle.is_some() => (glyph::DELETE, Some(Place::RecycleBin)),
        // 搜尋結果不是某個位置：兩種樣式都是放大鏡
        Some(t) if t.search_mode => (glyph::SEARCH, None),
        Some(_) => (glyph::FOLDER, Some(Place::Folder)),
        None => (glyph::FOLDER, None),
    };
    let look = place.and_then(|place| {
        let path = tab.map(Tab::display_path).unwrap_or_default();
        let place = if place == Place::Folder { super::tree::folder_place(&path) } else { place };
        super::placeicons::look(place, &path, false)
    });
    tabs::TabIcon { glyph, look }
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
    /// 「專案」（有項目設了狀態才有）
    Projects,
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
#[derive(Default, PartialEq)]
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
    /// 正在蓋住動作列（見 cover_toolbar）
    toolbar_cover: std::cell::RefCell<Option<anim::Crossfade>>,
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
    pub(super) settings_backup: Option<Settings>,
    /// 側欄標頭的草書字樣（圖示）、它的寬高，以及產生時的（可用寬, 可用高, 墨色）
    wordmark: (HICON, i32, i32),
    wordmark_key: (i32, i32, u32),
    tooltip: HWND,
    /// 所在位置被截斷時，在那一格下方顯示完整位置的提示（見 pane.rs 的 `update_location_tip`）
    pub(super) loc_tip: HWND,
    /// 提示目前顯示的是哪一欄的哪一列
    pub(super) loc_tip_at: Option<(Side, usize, usize)>,
    /// 滑鼠下的那一列（各欄）。懸停由 Stillfeather 自己追蹤、不讓清單知道（見 pane.rs 的
    /// `set_list_hot`）：清單自己換懸停項目時，會先在畫面上畫一格只有底色、沒有文字的列，看起來會閃一下
    pub(super) list_hot: [Option<usize>; 2],
    /// 圖示檢視裡收走焦點的項目（見 fold_focus）
    pub(super) folded_focus: [Option<usize>; 2],
    /// 上一個動作是按鍵：焦點要看得到，不收
    pub(super) list_keys: [bool; 2],
    /// 清單空著時中間的按鈕（「清除篩選」…；各欄，沒有顯示時是 None，見 pane.rs 的 paint_empty_message）
    pub(super) empty_clear: [Option<(RECT, super::pane::EmptyButton)>; 2],
    pub(super) icons: Icons,
    pub(super) nodes: HashMap<HTREEITEM, Node>,
    pub(super) node_token: u64,
    pub(super) show_hidden: bool,
    /// 每個資料夾記住的檢視模式
    pub(super) views: FolderViews,
    /// 並排、內容檢視每格要不要多一行備註、狀態（見 pane.rs 的 fit_tiles）
    pub(super) tile_notes: [std::cell::Cell<bool>; 2],
    pub(super) tile_status: [std::cell::Cell<bool>; 2],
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
    /// 上一次換掉之前的內容：馬上又換回來時（例如重新整理）不播淡入
    footer_prev: FooterInfo,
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
    /// 清單內建的框選開始了（圖示等檢視用右鍵拖曳；見 `drag_selecting`）
    pub(super) builtin_marquee: [bool; 2],
    /// 剛剛按在清單空白處的那一下（哪一欄、哪個分頁）：第二下也在同一處的空白才回上一層
    pub(super) blank_click: Option<(Side, feather_core::workspace::TabId)>,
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
    /// 樹狀圖自己決定的縮排比圖示格寬多少（平常的縮排用）
    pub(super) tree_indent_extra: i32,
    /// 側欄圖示的字型（一般、小）與它們的大小（百分比、DPI 合成一個數）；圖示大小是 100% 時用 `Fonts` 的，不建立
    pub(super) tree_fonts: (u64, [HFONT; 2]),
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
    /// 左鍵的框選（按下後到放開；見 marquee.rs）
    pub(super) marquee: Option<super::marquee::Marquee>,
    pub(super) drop_pane: Option<Side>,
    pub(super) drop_pin: bool,
    /// 右鍵拖曳取消時滑鼠右鍵還按著：接下來那次放開不要跳右鍵選單
    pub(super) swallow_context_menu: bool,
    pub(super) pending_pins: Vec<(Vec<String>, Option<String>)>,
    /// 拖到側欄「資源回收筒」、還沒開始刪除的項目
    pub(super) pending_deletes: Vec<String>,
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
    /// 「用裡面的檔名命名」正在背景讀的那一次：取消旗標（新的一次或開對照表時換掉）
    pub(super) naming: Option<Arc<AtomicBool>>,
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
    /// 「新增網路位置」加的位置（背景讀，見 scan_net_places）
    pub(super) net_places: Vec<super::netplaces::NetPlace>,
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
    /// 自訂背景圖（見 win/background.rs）
    pub(super) backdrop: super::background::Backdrop,
    /// 自己畫的標題列（見 win/caption.rs）
    pub(super) caption: super::caption::Caption,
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

        self.tooltip = super::tooltip::create(hwnd, super::tooltip::KEY_HINT);
        // 所在位置的提示：位置由程式決定（貼在那一格下方），不是滑鼠停著就自己出現
        self.loc_tip = super::tooltip::create(hwnd, 0);
        unsafe {
            SendMessageW(self.tooltip, TTM_SETMAXTIPWIDTH, 0, self.s(400) as LPARAM);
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
        let mut text = wide(&name.replace('\t', super::tooltip::HINT_SEPARATOR));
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

    /// 提示框的外觀（換主題、換縮放時重新套一次）：按鈕、清單的名稱與所在位置
    pub(super) fn style_tips(&self) {
        super::tooltip::attach(self.tooltip, super::tooltip::KEY_HINT);
        super::tooltip::attach(self.loc_tip, 0);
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
        theme::style_caption(self.hwnd, &p, self.caption_color());
        // 開著的對話方塊（例如跟著 Windows 換深淺色時開著的設定）標題列也跟著換
        theme::restyle_thread_captions(self.hwnd, &p);
        theme::apply_app_mode(p.dark);
        for side in [Side::Left, Side::Right] {
            self.style_list(side);
        }
        self.style_tree();
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
        self.style_tips();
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

    // ------------------------------------------------------------ 輸入框與焦點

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
        // 「專案」頁不是資料夾：不能新增、貼上
        let projects = self.active_tab().is_some_and(|t| t.projects);
        let paste = !share_list && !projects && !path.is_empty() && (super::clipboard::has_files() || super::clipboard::has_shell_items() || super::clipboard::has_content());
        // 順序同 create_children：新增資料夾、剪下、複製、貼上、重新命名、刪除、複製到另一欄、內容
        let states = [!share_list && !projects && !path.is_empty(), selected && !share_list, selected && !share_list, paste, selected && !share_list, selected && !share_list, selected && !share_list, selected];
        // 資源回收筒：只有「刪除」能按（永久刪除選取的項目），「新增資料夾」換成「清空回收筒」；還原在右鍵選單
        let recycle = self.active_in_recycle();
        for (i, (b, on)) in self.action_buttons.iter().zip(states).enumerate() {
            controls::set_enabled(*b, if recycle { i == DELETE_BUTTON && selected } else { on });
        }
        let covered = self.cover_toolbar(self.bin_toolbar.get() != recycle);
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
        self.uncover_toolbar(covered);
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
        let chips = !self.hides_chips(side) && !self.toolbar_hidden();
        let chips_changed = self.picker.is_none() && chips != (unsafe { GetWindowLongPtrW(self.chips, GWL_STYLE) } as u32 & WS_VISIBLE != 0);
        let covered = self.cover_toolbar(chips_changed);
        if self.picker.is_none() {
            unsafe {
                ShowWindow(self.chips, if chips { SW_SHOWNA } else { SW_HIDE });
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
        self.uncover_toolbar(covered);
        // 顯示的資料夾換了（導覽、切換分頁、雙欄、搜尋）：自動重新整理改監看新的資料夾
        self.sync_watches();
        self.sync_crumb_menu();
        self.sync_inspector();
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
            c if (id::GROUP_FIRST..=id::GROUP_DESC).contains(&c) => self.group_command(c),
            id::NEW_FOLDER => self.new_folder(),
            id::EMPTY_BIN => self.empty_recycle_bin(),
            id::EDIT_NOTE => self.edit_note(),
            c if (id::STATUS_FIRST..=id::STATUS_CLEAR).contains(&c) => self.status_command(c),
            id::MOVE_TO_NEW_FOLDER => self.move_to_new_folder(),
            id::NAME_FROM_FILES => self.name_from_files(),
            id::ADD_TO_START => self.pin_to_start_in_explorer(),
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
            id::SETTINGS => self.open_settings(settings_dialog::FIRST_PAGE),
            c if (id::SETTINGS_PAGE..id::SETTINGS_PAGE + settings_dialog::PAGES as u16).contains(&c) => self.open_settings((c - id::SETTINGS_PAGE) as usize),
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
            id::DELETE_DROPPED => {
                let files = std::mem::take(&mut self.pending_deletes);
                self.delete_paths(files, false);
            }
            _ => {}
        }
        self.update_chrome();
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
