//! 設定視窗：左邊是分類導覽，右邊是那一類的設定，開啟時顯示「文字與語言」。
//!
//! - 文字與語言：文字大小、工具列圖示大小（檔案清單上方那一排按鈕）、右鍵選單大小（各是一個下拉選單，附即時預覽）、介面語言
//! - 主題與顏色：深淺色、預先調好的主題（每一組都有淺色與深色，選項上畫出那個主題的小預覽）、
//!   圖示樣式（簡約：Stillfeather 自己畫的；Windows 預設：系統圖示，見 placeicons.rs）、
//!   「自訂顏色（進階）」：勾選後才能填重點色與背景色，取代主題的顏色；兩個顏色各有「重設」，清空改回主題的顏色
//! - 側欄圖示：要不要在側欄上方顯示圖示與名稱（關掉時資料夾樹往上補滿）、只拿掉「Stillfeather」字樣、
//!   把圖示換成自己的圖片（用 Stillfeather 的選擇器選，在另一個程序解碼，存成設定檔旁的 `brand::FILE_NAME`；
//!   按「儲存」才寫入），以及圖示的大小（−、＋）與位置（四個箭頭稍微移動；收進側欄放得下的範圍，見 brand::header）
//! - 背景（個人化的第三頁）：在主視窗與開檔視窗後面鋪一張自己的圖片（見 background.rs）：要不要用、換圖片、移除、
//!   不透明度與模糊的拉桿（slider.rs）、裁切時對齊哪裡（九宮格）
//! - 起始畫面：開啟時顯示起始資料夾、繼續上次的分頁，或開啟指定的幾個資料夾（清單見 startlist.rs；
//!   可以「使用目前開啟的分頁」）；起始資料夾（使用者資料夾、「本機」或自選的資料夾）
//! - 檔案瀏覽：緊湊清單、顯示副檔名、側欄顯示磁碟容量、側欄寬度、雙欄模式的左欄比例、第二欄打開時的位置、
//!   狀態列右下角放哪幾個檢視按鈕
//! - 預覽：啟用快速預覽（總開關），底下是「預覽方式」下拉選單：懸停預覽或按鍵預覽
//! - Windows 整合：設為預設檔案總管、攔截 Win+E（放在它下面，停用時就近說明原因）、
//!   其他程式開啟或儲存檔案時也用 Stillfeather。這三項寫在登錄，不在設定檔（見 [`Integration`]）。
//! - 關於與更新：目前版本、檢查更新、啟動時提醒更新、接收 Beta 版更新
//! - 意見回報：寫下問題或建議按「送出」，在背景直接寄給開發者（不必填 email，見 feather_core::feedback）。
//!   送出後可以直接關掉設定視窗，會繼續寄，寄好時主視窗的狀態列說明；沒寄出的文字下次開啟還在。
//!   右下角的「到 GitHub 回報」是備用管道（說明寫明最好在這裡回報）：開 GitHub 的新增問題頁面，寫好的內容先複製到剪貼簿。
//!   和其他分類無關：不用按「儲存」，這一頁也沒有「還原預設值」
//!
//! 所有分類的控制項一次建立，切換分類只是顯示或隱藏，還沒儲存的修改都留著；底部固定「儲存」「取消」，
//! 一次儲存全部分類。點選會影響外觀的設定（主題、深淺色、文字大小、自訂顏色、側欄、清單…）時，主視窗立刻
//! 套用看效果（`live_preview` → `App::preview_settings`，還沒寫進設定檔），按「取消」或關掉時改回原本的設定，
//! 按「儲存」才寫入。語言要重新開啟才換，不預覽。「還原『某分類』的預設值」只填入目前分類的預設值（一樣先預覽），
//! 按「儲存」才寫入（常用位置不受影響）。
//! 文字大小和「檢視 › 文字大小」是同一個設定（`Settings::text_size`）；這個視窗的文字在開啟時依它放大。

use super::app;
use super::background;
use super::checklist;
use super::customicons;
use super::controls::{self, Kind, Surface};
use super::menu;
use super::modal;
use super::slider;
use super::startlist;
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::background::{self as backdrop, Align};
use feather_core::brand::{self, HeaderSpec, Logo, Look};
use feather_core::feedback::{self, Failure};
use feather_core::menufilter;
use feather_core::paths;
use feather_core::transfer::Package;
use feather_core::settings::{
    color_to_hex, parse_color, Language, NewTab, PaneItem, SecondPane, Settings, Startup, ThemeMode, ICON_SIZES, MENU_SIZES, OPTIONAL_COLUMNS, RAIL_SIZES, SIDEBAR_MAX, SIDEBAR_MIN, SPLIT_MAX, SPLIT_MIN, STATUS_VIEWS_MAX, TEXT_SIZES,
};
use feather_core::sorting;
use feather_core::themes::{self, PRESETS};
use feather_core::view::{self, ViewMode};

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

const CLASS: &str = "FeatherFiles.Settings";

const SEG_SYSTEM: u16 = 10;
const SEG_LIGHT: u16 = 11;
const SEG_DARK: u16 = 12;
/// 圖示樣式：「簡約」「Windows 預設」
const ICONS_SIMPLE: u16 = 56;
const ICONS_WINDOWS: u16 = 57;
/// 「自訂圖示」與「選擇圖示…」
const T_CUSTOM_ICONS: u16 = 210;
const ICONS_PICK: u16 = 211;
/// 起始資料夾：「選擇資料夾…」與「改回使用者資料夾」
const T_START_PICK: u16 = 14;
const T_START_RESET: u16 = 15;
const T_START_DRIVES: u16 = 55;
const T_DRIVE_SPACE: u16 = 58;
const T_SIDEBAR_COMPACT: u16 = 65;
/// 「個人化」上面的三個分頁
const TAB_THEME: u16 = 66;
const TAB_LOGO: u16 = 67;
const TAB_BACKGROUND: u16 = 182;
/// 背景：使用背景圖、換成圖片、移除圖片、兩條拉桿、九宮格（ALIGN_FIRST + 0～8）
const T_BACKDROP: u16 = 183;
const BACKDROP_PICK: u16 = 184;
const BACKDROP_REMOVE: u16 = 185;
const OPACITY_BAR: u16 = 186;
const BLUR_BAR: u16 = 187;
const T_BACKDROP_TITLE: u16 = 188;
/// 標題列模糊的拉桿：最左邊是「和背景相同」，再來是 0～100%
const TITLE_BLUR_BAR: u16 = 189;
const ALIGN_FIRST: u16 = 200;
/// 「雙欄第二欄的位置」下拉選單
const SECOND_PANE: u16 = 59;
/// 「新分頁開啟」下拉選單
const NEW_TAB: u16 = 60;
/// 狀態列的檢視按鈕：VIEW_PILL_FIRST + 0～7（順序同 feather_core::view::ALL）
const VIEW_PILL_FIRST: u16 = 120;
/// 介面語言的下拉選單
const LANG_MENU: u16 = 13;
const ACCENT_EDIT: u16 = 20;
const ACCENT_PICK: u16 = 21;
const BG_EDIT: u16 = 22;
const BG_PICK: u16 = 23;
const SIDEBAR_EDIT: u16 = 24;
const SPLIT_EDIT: u16 = 25;
const T_COMPACT: u16 = 30;
const T_EXT: u16 = 31;
const T_MARKS: u16 = 69;
/// 「啟用快速預覽」與它底下的「預覽方式」下拉選單
const T_PREVIEW: u16 = 32;
const PREVIEW_MODE: u16 = 33;
/// 「顯示預覽窗格」，與窗格裡要顯示哪些項目（PANE_ITEM_FIRST + 依 `PaneItem::ALL`）
const T_PANE: u16 = 39;
const PANE_ITEM_FIRST: u16 = 170;
/// 網路下載來的檔案也用 Windows 的預覽元件
const T_DOWNLOADED: u16 = 68;
const T_DEFAULT_FM: u16 = 35;
const T_REMINDERS: u16 = 36;
const T_BETA: u16 = 212;
const T_PICKER: u16 = 37;
const T_WIN_E: u16 = 38;
const T_IN_USE: u16 = 34;
const RESET: u16 = 40;
const CHECK_UPDATES: u16 = 41;
/// 「自訂顏色（進階）」
const T_CUSTOM: u16 = 42;
/// 自訂重點色、背景色後面的「重設」：清空那一欄，改回主題的顏色
const ACCENT_RESET: u16 = 43;
const BG_RESET: u16 = 44;
/// 文字大小、工具列圖示大小、右鍵選單大小的下拉選單（依 [`SizeKind`] 的順序）
const SIZE_MENU_FIRST: u16 = 50;
/// 分類導覽（依 PAGES 的順序）
const NAV_FIRST: u16 = 150;
/// 起始畫面：三個單選項目（依 [`STARTUPS`] 的順序）、指定資料夾的清單與它下面的兩個按鈕
const STARTUP_FIRST: u16 = 140;
const START_LIST: u16 = 145;
const START_ADD: u16 = 146;
const START_CURRENT: u16 = 147;
/// 主題選項（依 themes::PRESETS 的順序）
const THEME_FIRST: u16 = 70;
const NOTE_ID: u16 = 90;
/// 「匯入與匯出」：匯出設定、匯入設定、複製檔案總管的釘選
const BACKUP_EXPORT: u16 = 92;
const BACKUP_IMPORT: u16 = 93;
const COPY_PINS: u16 = 94;
/// 「右鍵選單」：開關與勾選清單
const T_COMPACT_MENU: u16 = 95;
const MENU_LIST: u16 = 196;
/// 掃描其他程式的右鍵項目
const MENU_SCAN_TIMER: usize = 0x5346;
/// 側欄圖示：顯示圖示與名稱、換成圖片、用原本的圖示
/// 清單欄位：每一欄一個勾選方塊（依 `settings::OPTIONAL_COLUMNS` 的順序）
const COLUMN_FIRST: u16 = 80;
const T_BRAND: u16 = 45;
const LOGO_PICK: u16 = 46;
const LOGO_RESET: u16 = 47;
/// 側欄圖示：顯示「Stillfeather」字樣；大小的 −、＋；位置的四個箭頭；「重設大小與位置」
const T_BRAND_NAME: u16 = 27;
const LOGO_SMALLER: u16 = 28;
const LOGO_BIGGER: u16 = 29;
const LOGO_LEFT: u16 = 16;
const LOGO_RIGHT: u16 = 17;
const LOGO_UP: u16 = 18;
const LOGO_DOWN: u16 = 19;
const LOGO_FIT_RESET: u16 = 91;
/// 意見回報：多行文字框與「送出」
const FEEDBACK_EDIT: u16 = 48;
const FEEDBACK_SEND: u16 = 49;
/// 意見回報的備用管道：開啟 GitHub 的回報頁面
const FEEDBACK_GITHUB: u16 = 26;
/// 意見回報寄出了（或失敗）：結果放在 FEEDBACK_RESULT
const WM_FEEDBACK_DONE: u32 = WM_APP + 40;
/// 意見回報傳送中：每秒更新「傳送中…（N 秒）」（見 feedback_tick）
const FEEDBACK_TIMER: usize = 0xFB01;
const EM_SETREADONLY: u32 = 0x00CF;
/// 多行文字框的樣式（只有意見回報用到）
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_WANTRETURN: u32 = 0x1000;
pub(super) const IDC_WAIT: usize = 32514;

/// 分類
const P_TEXT: usize = 0;
const P_THEME: usize = 1;
pub const P_BRAND: usize = 2;
pub const P_BROWSE: usize = 3;
pub const P_PREVIEW: usize = 4;
const P_WINDOWS: usize = 5;
const P_ABOUT: usize = 6;
const P_SHORTCUTS: usize = 7;
const P_FEEDBACK: usize = 8;
pub const P_COLUMNS: usize = 9;
pub const P_STARTUP: usize = 10;
const P_BACKUP: usize = 11;
const P_MENU: usize = 12;
pub const P_SIDEBAR: usize = 13;
pub const P_BACKGROUND: usize = 14;
pub const PAGES: usize = 15;
/// 左邊導覽由上到下的順序。「左上角圖示」（P_BRAND）、「背景」（P_BACKGROUND）不在導覽上：它們和主題是「個人化」的三個分頁
const NAV_ORDER: [usize; PAGES - 2] = [P_THEME, P_TEXT, P_SIDEBAR, P_BROWSE, P_COLUMNS, P_PREVIEW, P_MENU, P_STARTUP, P_SHORTCUTS, P_WINDOWS, P_BACKUP, P_ABOUT, P_FEEDBACK];
/// 從設定按鈕打開時先顯示的分類
pub const FIRST_PAGE: usize = NAV_ORDER[0];
/// 導覽分組：這些位置前面多留一點空、畫一條線（外觀｜視窗各區｜開啟與操作｜其他）
const NAV_GROUPS: [usize; 3] = [2, 7, 10];

/// 這一頁在導覽上標示哪一項
fn nav_page(page: usize) -> usize {
    if page == P_BRAND || page == P_BACKGROUND {
        P_THEME
    } else {
        page
    }
}
/// 起始畫面的三個選項，依畫面上由上到下的順序
const STARTUPS: [Startup; 3] = [Startup::Home, Startup::Restore, Startup::Folders];
/// 快速鍵的功能分類按鈕（依 keylist::SECTIONS 的順序）與命令清單
const KEY_TAB_FIRST: u16 = 100;
const KEY_LIST: u16 = 110;
/// 主題選項一列幾個
const THEME_COLUMNS: usize = 4;

fn page_title(page: usize) -> &'static str {
    match page {
        P_TEXT => tr!("文字與語言", "Text & language", "テキストと言語"),
        P_SHORTCUTS => tr!("快速鍵", "Shortcuts", "ショートカットキー"),
        P_THEME | P_BRAND | P_BACKGROUND => tr!("個人化", "Personalization", "個人用設定"),
        P_SIDEBAR => tr!("側欄", "Sidebar", "サイドバー"),
        P_STARTUP => tr!("起始畫面", "On startup", "起動時"),
        P_BROWSE => tr!("檔案瀏覽", "Browsing", "参照"),
        P_COLUMNS => tr!("清單欄位", "List columns", "一覧の列"),
        P_PREVIEW => tr!("預覽視窗", "Preview", "プレビュー"),
        P_WINDOWS => tr!("Windows 整合", "Windows integration", "Windowsとの統合"),
        P_BACKUP => tr!("匯入與匯出", "Import & export", "インポートとエクスポート"),
        P_MENU => tr!("右鍵選單", "Right-click menu", "右クリックメニュー"),
        P_FEEDBACK => tr!("意見回報", "Feedback", "フィードバック"),
        _ => tr!("關於與更新", "About & updates", "バージョン情報と更新"),
    }
}

/// 「還原預設值」寫的範圍：「個人化」的三個分頁各還原各的
fn reset_name(page: usize) -> &'static str {
    match page {
        P_THEME => tr!("主題與顏色", "Theme & colors", "テーマと色"),
        P_BRAND => tr!("左上角圖示", "Top-left logo", "左上のロゴ"),
        P_BACKGROUND => tr!("背景", "Background", "背景"),
        _ => page_title(page),
    }
}

fn page_glyph(page: usize) -> char {
    match page {
        P_SIDEBAR => glyph::SIDEBAR,
        P_TEXT => glyph::FONT_SIZE,
        P_THEME => glyph::PALETTE,
        P_BRAND | P_BACKGROUND => glyph::PHOTO,
        P_STARTUP => glyph::HOME,
        P_BROWSE => glyph::FOLDER,
        P_COLUMNS => glyph::VIEW_DETAILS,
        P_PREVIEW => glyph::PREVIEW,
        P_WINDOWS => glyph::LINK,
        P_BACKUP => glyph::COPY_ACROSS,
        P_MENU => glyph::MENU_LIST,
        P_SHORTCUTS => glyph::KEYBOARD,
        P_FEEDBACK => glyph::MAIL,
        _ => glyph::PROPERTIES,
    }
}

fn size_label(i: usize) -> &'static str {
    [tr!("標準", "Standard", "標準"), tr!("大", "Large", "大"), tr!("更大", "Larger", "大きめ"), tr!("最大", "Largest", "最大")][i.min(3)]
}

/// 「清單欄位」的勾選方塊文字（和清單的欄位標題相同）
fn column_label(column: usize) -> &'static str {
    match column {
        sorting::COL_SIZE => tr!("大小", "Size", "サイズ"),
        sorting::COL_TYPE => tr!("類型", "Type", "種類"),
        sorting::COL_MODIFIED => tr!("修改日期", "Date modified", "更新日時"),
        sorting::COL_TAKEN => tr!("拍攝日期", "Date taken", "撮影日時"),
        sorting::COL_DIMENSIONS => tr!("尺寸", "Dimensions", "大きさ"),
        sorting::COL_DURATION => tr!("長度", "Length", "長さ"),
        sorting::COL_STATUS => tr!("狀態", "Status", "状態"),
        sorting::COL_DUE => tr!("到期", "Due", "期限"),
        sorting::COL_NOTE => tr!("備註", "Notes", "メモ"),
        _ => tr!("所在位置", "Location", "場所"),
    }
}

/// 狀態列檢視按鈕的選項文字（比選單上的短，一列放得下四個）
fn view_pill_text(m: ViewMode) -> &'static str {
    match m {
        ViewMode::ExtraLarge => tr!("超大圖示", "Extra large", "特大"),
        ViewMode::Large => tr!("大圖示", "Large", "大"),
        ViewMode::Medium => tr!("中圖示", "Medium", "中アイコン"),
        ViewMode::Small => tr!("小圖示", "Small", "小"),
        ViewMode::List => tr!("清單", "List", "一覧"),
        ViewMode::Details => tr!("詳細資料", "Details", "詳細"),
        ViewMode::Tiles => tr!("並排", "Tiles", "並べて表示"),
        ViewMode::Content => tr!("內容", "Content", "コンテンツ"),
    }
}

/// 五種大小，各有四個級距、一個下拉選單與一塊預覽
#[derive(Clone, Copy, PartialEq, Eq)]
enum SizeKind {
    Text,
    Icon,
    Menu,
    /// 收合側欄的圖示（在「側欄」）
    Rail,
    /// 展開的側欄的圖示（在「側欄」）
    Tree,
}

const SIZE_KINDS: [SizeKind; 5] = [SizeKind::Text, SizeKind::Icon, SizeKind::Menu, SizeKind::Rail, SizeKind::Tree];

impl SizeKind {
    fn steps(self) -> &'static [u32; 4] {
        match self {
            SizeKind::Text => &TEXT_SIZES,
            SizeKind::Icon => &ICON_SIZES,
            SizeKind::Menu => &MENU_SIZES,
            SizeKind::Rail | SizeKind::Tree => &RAIL_SIZES,
        }
    }

    fn of(self, s: &Settings) -> u32 {
        match self {
            SizeKind::Text => s.text_size,
            SizeKind::Icon => s.icon_size,
            SizeKind::Menu => s.menu_size,
            SizeKind::Rail => s.rail_icon_size,
            SizeKind::Tree => s.tree_icon_size,
        }
    }

    /// 選項的文字：「標準（100%）」；設定檔手改成別的值時只寫百分比
    fn label(self, pct: u32) -> String {
        match self.steps().iter().position(|p| *p == pct) {
            Some(i) => {
                let name = size_label(i);
                trf!("{name}（{pct}%）", "{name} ({pct}%)", "{name}（{pct}%）")
            }
            None => format!("{pct}%"),
        }
    }
}

/// 版面的基準大小（邏輯像素，文字大小 100% 時）
const BASE_H: i32 = 630;
/// 視窗寬、左邊分類欄寬；日文的字比較長，加寬才放得下
fn base_w() -> i32 {
    tr!(780, 780, 880)
}
fn nav_w() -> i32 {
    tr!(200, 200, 224)
}
/// 底部「還原預設值、儲存、取消」那一列的高度
const BAR_H: i32 = 68;
/// 右側內容的左右留白、標籤欄寬
const MARGIN: i32 = 32;
fn label_w() -> i32 {
    tr!(150, 150, 196)
}

/// 開著的設定視窗與它的更新狀態文字（背景檢查完成時由主視窗更新）
static DIALOG: AtomicIsize = AtomicIsize::new(0);
static UPDATE_NOTE: AtomicIsize = AtomicIsize::new(0);
/// 意見回報（關掉設定視窗也繼續在背景寄，見 send_feedback）。寄好了 PostMessage 通知，不經過訊息的參數傳指標
static FEEDBACK: std::sync::Mutex<FeedbackState> = std::sync::Mutex::new(FeedbackState { sending: None, result: None, draft: String::new() });

struct FeedbackState {
    /// 正在寄：按下「送出」的時間
    sending: Option<std::time::Instant>,
    /// 寄好了、還沒顯示的結果
    result: Option<Result<(), String>>,
    /// 還沒寄出的文字（關掉設定視窗時記下，下次開啟放回去；寄出了就清掉）
    draft: String,
}
/// 「檢查更新」按鈕；找到新版本後改成「立即更新」
static UPDATE_BUTTON: AtomicIsize = AtomicIsize::new(0);
/// 這次開著的設定已經找到新版本（按鈕是「立即更新」）
static UPDATE_READY: AtomicBool = AtomicBool::new(false);
/// 按了「立即更新」：設定關閉後直接下載更新，不再詢問
static UPDATE_NOW: AtomicBool = AtomicBool::new(false);

/// 和 Windows 整合的選項（不存在 settings.json，由主視窗套用到登錄）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Integration {
    /// 設為預設檔案總管（Win+E 與開啟資料夾）
    pub default_fm: bool,
    /// 攔截 Win+E（新版 Windows 需要；只在設為預設檔案總管時有作用）
    pub win_e: bool,
    /// 其他程式開啟或儲存檔案時也用 Stillfeather
    pub picker: bool,
    /// 桌面與檔案總管的「檔案使用中」也用 Stillfeather 說明是哪個程式（只在設為預設檔案總管時有作用）
    pub in_use: bool,
}

impl Integration {
    /// 「還原預設值」填入的值：和第一次執行時相同（設為預設檔案總管、攔截 Win+E 開啟，開檔視窗關閉）
    const DEFAULT: Integration = Integration { default_fm: true, win_e: true, picker: false, in_use: true };
}

/// 這個視窗用的字型：跟著文字大小放大（視窗太大放不進螢幕時縮小一點），關閉時刪除
struct Fonts {
    normal: HFONT,
    bold: HFONT,
    small: HFONT,
    heading: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in [self.normal, self.bold, self.small, self.heading] {
                if f != 0 {
                    DeleteObject(f);
                }
            }
        }
    }
}

struct State {
    base: Settings,
    result: Option<Settings>,
    /// 按下儲存時的狀態
    integration: Integration,
    done: bool,
    page: usize,
    nav: [HWND; PAGES],
    /// 「個人化」的分頁按鈕（主題與顏色、左上角圖示、背景），三頁共用
    brand_tabs: [HWND; 3],
    /// 導覽分組線的高度
    nav_lines: [i32; 3],
    /// 各分類的控制項（切換分類時顯示或隱藏）
    pages: [Vec<HWND>; PAGES],
    size_menus: [HWND; 5],
    /// 選到的大小（百分比）與各塊預覽的位置（依 [`SizeKind`]）
    size_choice: std::cell::Cell<[u32; 5]>,
    size_previews: [RECT; 5],
    /// 狀態列檢視按鈕的八個選項與下面的說明
    view_pills: [HWND; 8],
    views_note: HWND,
    /// 清單欄位的勾選方塊（依 `OPTIONAL_COLUMNS`）
    columns: [HWND; 10],
    segments: [HWND; 3],
    /// 圖示樣式的兩個選項（簡約、Windows 預設）
    icon_styles: [HWND; 2],
    /// 介面語言：下拉選單按鈕與選到的語言
    language: HWND,
    language_choice: std::cell::Cell<Language>,
    /// 主題選項（依 themes::PRESETS 的順序）
    tiles: [HWND; PRESETS.len()],
    /// 「自訂顏色（進階）」與它控制的文字框、選色按鈕
    custom: HWND,
    custom_parts: Vec<HWND>,
    accent: HWND,
    background: HWND,
    /// 重點色、背景色的「重設」（勾選了自訂顏色、而且那一欄有填時才能按）
    accent_reset: HWND,
    bg_reset: HWND,
    sidebar: HWND,
    split: HWND,
    compact: HWND,
    extensions: HWND,
    marks: HWND,
    /// 起始畫面：三個單選項目、指定資料夾的清單、「新增資料夾…」「使用目前開啟的分頁」
    startup_radios: [HWND; 3],
    start_list: HWND,
    start_add: HWND,
    start_current: HWND,
    /// 起始資料夾：選到的值（None 是使用者資料夾、DRIVES_PAGE 是「本機」）、顯示它的那一行、三個選項
    start_folder: std::cell::RefCell<Option<String>>,
    start_label: HWND,
    start_segments: [HWND; 3],
    /// 「側欄顯示磁碟容量」
    drive_space: HWND,
    /// 「側欄緊湊排列」
    sidebar_compact: HWND,
    /// 雙欄第二欄的位置：下拉選單、下面的說明，以及選到的值
    second_button: HWND,
    second_note: HWND,
    second_pane: std::cell::Cell<SecondPane>,
    second_folder: std::cell::RefCell<Option<String>>,
    new_tab_button: HWND,
    new_tab: std::cell::Cell<NewTab>,
    /// 「啟用快速預覽」
    preview_on: HWND,
    /// 「預覽方式」下拉選單（按鈕上寫目前的方式）、標題與說明（跟著選的方式換）
    preview_mode: HWND,
    preview_label: HWND,
    preview_note: HWND,
    /// 選的是按鍵預覽（否則是懸停預覽）
    preview_space: std::cell::Cell<bool>,
    /// 「顯示預覽窗格」與下面各項目的勾選（依 `PaneItem::ALL`）
    pane_on: HWND,
    pane_items: [HWND; 11],
    downloaded: HWND,
    default_fm: HWND,
    win_e: HWND,
    win_e_note: HWND,
    in_use: HWND,
    in_use_note: HWND,
    picker: HWND,
    reminders: HWND,
    beta: HWND,
    /// 意見回報：文字框、「送出」、狀態（傳送中、已送出、失敗原因）
    feedback: HWND,
    feedback_send: HWND,
    feedback_note: HWND,
    reset: HWND,
    /// 快速鍵：功能分類按鈕、目前的分類、命令清單（見 keylist.rs）
    key_tabs: [HWND; 5],
    key_section: usize,
    keys: HWND,
    /// 文字框的外框（畫在對話方塊上）與所在的分類
    frames: Vec<(RECT, HWND, usize)>,
    /// 文字大小 100% 時的 `k(v)`：版面的縮放比例（百分比）
    percent: u32,
    fonts: Fonts,
    /// 側欄圖示：顯示圖示與名稱、換成圖片、用原本的圖示、預覽的位置
    brand: HWND,
    logo_pick: HWND,
    logo_reset: HWND,
    logo_preview: RECT,
    /// 顯示「Stillfeather」字樣；圖示的大小與位置（邏輯像素，見 brand::Look；name 看 brand_name）；
    /// 目前的大小、位置的文字；調整的按鈕（−、＋、←、→、↑、↓、重設，依 [`adjust_logo`] 的順序）
    brand_name: HWND,
    logo_look: std::cell::Cell<Look>,
    logo_size_text: HWND,
    logo_pos_text: HWND,
    logo_adjust: [HWND; 7],
    /// 開啟設定時已經在用的自訂圖片
    logo_current: Option<Logo>,
    /// 這次要怎麼處理圖示（按「儲存」才寫入）
    logo_choice: std::cell::RefCell<LogoChoice>,
    /// 背景：使用背景圖、換成圖片、移除圖片、不透明度與模糊的拉桿和它們的數字、對齊的九宮格
    backdrop_on: HWND,
    backdrop_pick: HWND,
    backdrop_remove: HWND,
    backdrop_title: HWND,
    title_blur: HWND,
    title_blur_text: HWND,
    opacity: HWND,
    opacity_text: HWND,
    blur: HWND,
    blur_text: HWND,
    align: [HWND; 9],
    /// 開啟設定時有存著的背景圖
    backdrop_saved: bool,
    /// 這次要怎麼處理背景圖（按「儲存」才寫入）
    backdrop_choice: background::Change,
    /// 自訂圖示這次改了哪些（按「儲存」才寫入）；每改一次 `icon_gen` 加一，和上次預覽時的比
    icon_changes: customicons::Changes,
    icon_gen: u32,
    previewed_icons: std::cell::Cell<u32>,
    custom_icons: HWND,
    icons_pick: HWND,
    /// 上次預覽時用的背景圖（見 [`State::backdrop_draft`]）
    previewed_draft: std::cell::RefCell<Option<String>>,
    /// 上次套用到主視窗預覽的設定（一樣就不再套用一次）
    previewed: std::cell::RefCell<Option<Settings>>,
    /// 「匯入與匯出」的兩行狀態文字，以及確認要匯入的內容（關掉設定後套用）
    backup_note: HWND,
    pins_note: HWND,
    /// 「使用精簡右鍵選單」與要顯示哪些項目的清單
    compact_menu: HWND,
    menu_list: HWND,
    /// 正在向各程式問右鍵項目（打開「右鍵選單」分類時做一次）
    menu_scan: Option<super::menuitems::Scan>,
    menu_scanned: bool,
    imported: Option<Box<Package>>,
}

/// 側欄圖示這次要怎麼處理
enum LogoChoice {
    /// 照舊（開啟設定時是什麼就是什麼）
    Keep,
    /// 用原本的圖示（儲存時刪掉自訂的圖片）
    Default,
    /// 換成這張圖片（儲存時寫入）
    New(Logo),
}

impl State {
    fn has_backdrop(&self) -> bool {
        match self.backdrop_choice {
            background::Change::Keep => self.backdrop_saved,
            background::Change::Remove => false,
            background::Change::New(_) => true,
        }
    }

    /// 預覽時主視窗要讀的圖片；None 是存著的那一張
    fn backdrop_draft(&self) -> Option<String> {
        match &self.backdrop_choice {
            background::Change::New(d) => Some(d.path().to_string()),
            _ => None,
        }
    }

    /// 匯出時帶走的背景圖
    fn backdrop_bytes(&self) -> Option<Vec<u8>> {
        if !controls::is_checked(self.backdrop_on) {
            return None;
        }
        match &self.backdrop_choice {
            background::Change::Keep => background::saved(),
            background::Change::Remove => None,
            background::Change::New(d) => d.bytes(),
        }
    }

    /// 這次要用的自訂圖片（None：原本的圖示）。不複製像素
    fn with_logo<R>(&self, f: impl FnOnce(Option<&Logo>) -> R) -> R {
        let choice = self.logo_choice.borrow();
        f(match &*choice {
            LogoChoice::Keep => self.logo_current.as_ref(),
            LogoChoice::Default => None,
            LogoChoice::New(l) => Some(l),
        })
    }

    /// 自訂圖片的寬高（排版用）
    fn logo_dims(&self) -> Option<(u32, u32)> {
        self.with_logo(|l| l.map(|l| (l.width, l.height)))
    }

    /// 側欄圖示的大小、位置與要不要顯示名稱
    fn look(&self) -> Look {
        Look { name: controls::is_checked(self.brand_name), ..self.logo_look.get() }
    }

    /// 預覽與儲存時用的自訂圖片（None：原本的圖示）
    fn effective_logo(&self) -> Option<Logo> {
        match &*self.logo_choice.borrow() {
            LogoChoice::Keep => self.logo_current.clone(),
            LogoChoice::Default => None,
            LogoChoice::New(l) => Some(l.clone()),
        }
    }

    /// 依這個視窗的縮放比例換算（邏輯像素 → 實際像素）
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, app::theme().dpi)
    }

    /// 選到的大小（百分比）
    fn size(&self, k: SizeKind) -> u32 {
        self.size_choice.get()[k as usize]
    }
}

/// 設定開著時，更新狀態文字（例如「已是最新版本」）。設定沒有開著時回傳 false。
pub fn update_status(text: &str) -> bool {
    let h = UPDATE_NOTE.load(Ordering::Relaxed);
    if h == 0 {
        return false;
    }
    set_window_text(h, text);
    true
}

/// 設定開著時，告訴使用者有新版本：「檢查更新」改成「立即更新」，按下就儲存設定、關閉並開始更新。
/// 設定沒有開著時回傳 false。
pub fn update_found(version: &str) -> bool {
    if !update_status(&trf!("有新版本 {version}", "{version} available", "{version} が利用可能です")) {
        return false;
    }
    let button = UPDATE_BUTTON.load(Ordering::Relaxed);
    if button != 0 {
        set_window_text(button, tr!("立即更新", "Update now", "今すぐ更新"));
        controls::set_primary(button);
        unsafe {
            InvalidateRect(button, std::ptr::null(), 0);
        }
    }
    UPDATE_READY.store(true, Ordering::Relaxed);
    true
}

/// 切換了「接收 Beta 版更新」：剛才檢查的結果不算了，「立即更新」變回「檢查更新」
fn beta_changed() {
    update_status("");
    if UPDATE_READY.swap(false, Ordering::Relaxed) {
        let button = UPDATE_BUTTON.load(Ordering::Relaxed);
        if button != 0 {
            set_window_text(button, check_label());
            controls::clear_primary(button);
            unsafe {
                InvalidateRect(button, std::ptr::null(), 0);
            }
        }
    }
    if let Some(a) = app::app_opt() {
        a.beta_toggled();
    }
}

fn check_label() -> &'static str {
    tr!("檢查更新", "Check for updates", "更新を確認")
}

/// 設定關閉後：使用者是不是按了「立即更新」（只回答一次）
pub fn take_update_now() -> bool {
    UPDATE_NOW.swap(false, Ordering::Relaxed)
}

/// 設定開著時，顯示檢查失敗的原因（對話方塊開在設定上方）。設定沒有開著時回傳 false。
pub fn update_failed(error: &str) -> bool {
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg == 0 || !update_status(tr!("檢查失敗", "Check failed", "確認に失敗しました")) {
        return false;
    }
    super::dialog::Spec::new(super::dialog::Icon::Warning, tr!("無法檢查更新", "Couldn't check for updates", "更新を確認できませんでした")).body(error).show(dlg);
    true
}

/// 點選後立即在主視窗預覽：目前填的設定都有效時套用到主視窗（還沒寫進設定檔）；輸入到一半、還不是有效的
/// 值（例如正在打的顏色）就先不動。語言要重新開啟才換，這裡不預覽。
/// 主視窗換了顏色後，這個視窗和裡面的控制項也照新的顏色重畫（它們都用主視窗的主題）。
fn live_preview(dlg: HWND, st: &State) {
    let Ok(mut s) = collect(st) else { return };
    s.language = st.base.language;
    let draft = st.backdrop_draft();
    let same_draft = *st.previewed_draft.borrow() == draft;
    let same_icons = st.previewed_icons.replace(st.icon_gen) == st.icon_gen;
    if same_draft && same_icons && st.previewed.borrow().as_ref() == Some(&s) {
        return;
    }
    // 只改了背景圖（拉桿一直動）：不必把整個主視窗重新套用一次
    let only_backdrop = {
        let last = st.previewed.borrow();
        let last = last.as_ref().unwrap_or(&st.base);
        // 背景圖真的改了才算：只換側欄圖示的圖片時，設定值可能完全一樣
        same_icons && (!same_draft || last.background != s.background) && Settings { background: s.background, ..last.clone() } == s
    };
    *st.previewed_draft.borrow_mut() = draft.clone();
    if only_backdrop {
        if let Some(a) = app::app_opt() {
            a.preview_backdrop(s.background, draft);
        }
        *st.previewed.borrow_mut() = Some(s);
        return;
    }
    let logo = st.effective_logo();
    *st.previewed.borrow_mut() = Some(s.clone());
    if let Some(a) = app::app_opt() {
        a.draft_backdrop(draft);
        a.preview_settings(s, logo);
    }
    unsafe {
        InvalidateRect(dlg, std::ptr::null(), 0);
        let mut child = FindWindowExW(dlg, 0, std::ptr::null(), std::ptr::null());
        while child != 0 {
            InvalidateRect(child, std::ptr::null(), 1);
            child = FindWindowExW(dlg, child, std::ptr::null(), std::ptr::null());
        }
    }
}

/// 「儲存」：檢查輸入，沒問題就記下結果並關閉設定；有誤時切到那個分類、說明原因，留在設定裡
fn save(hwnd: HWND, st: &mut State) -> bool {
    match collect(st) {
        Ok(s) => {
            // 側欄圖示：換了圖片時寫入（寫不進去就不儲存，留在設定裡），改回原本的圖示時刪掉
            let written = match &*st.logo_choice.borrow() {
                LogoChoice::New(l) => app::logo_path().and_then(|p| app::write_atomic_bytes(&p, &l.encode())),
                LogoChoice::Default => {
                    if let Ok(p) = app::logo_path() {
                        let _ = std::fs::remove_file(p);
                    }
                    Ok(())
                }
                LogoChoice::Keep => Ok(()),
            };
            if let Err(e) = written {
                show_page(hwnd, st, P_BRAND);
                super::dialog::error(hwnd, tr!("無法儲存側欄圖示", "Couldn't save the sidebar logo", "サイドバーのロゴを保存できませんでした"), &e);
                return false;
            }
            st.result = Some(s);
            st.integration = Integration {
                default_fm: controls::is_checked(st.default_fm),
                win_e: controls::is_checked(st.win_e),
                picker: controls::is_checked(st.picker),
                in_use: controls::is_checked(st.in_use),
            };
            st.done = true;
            true
        }
        Err((page, e)) => {
            show_page(hwnd, st, page);
            super::dialog::Spec::new(super::dialog::Icon::Warning, tr!("設定有誤", "Invalid setting", "無効な設定")).body(&e).show(hwnd);
            false
        }
    }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

fn static_text(parent: HWND, text: &str, r: RECT, font: HFONT, id: u16, style: u32) -> HWND {
    let class = wide("Static");
    let t = wide(text);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | style,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        h
    }
}

/// 靜態文字樣式：垂直置中、路徑太長時中間省略
const SS_CENTERIMAGE: u32 = 0x0200;
const SS_PATHELLIPSIS: u32 = 0x8000;

/// 設定項目的名稱（垂直置中在一列裡）
fn label(parent: HWND, text: &str, r: RECT, font: HFONT) -> HWND {
    static_text(parent, text, r, font, 0, SS_CENTERIMAGE)
}

/// 說明文字（次要文字色，可以換行）
fn note(parent: HWND, text: &str, r: RECT, font: HFONT) -> HWND {
    static_text(parent, text, r, font, NOTE_ID, 0)
}

fn edit(parent: HWND, cid: u16, frame: RECT, st: &mut State, page: usize) -> HWND {
    let t = app::theme();
    let h_edit = theme::line_height(st.fonts.normal) + t.s(2);
    let r = RECT {
        left: frame.left + st.k(8),
        top: frame.top + (frame.height() - h_edit) / 2,
        right: frame.right - st.k(8),
        bottom: frame.top + (frame.height() - h_edit) / 2 + h_edit,
    };
    let class = wide("Edit");
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            cid as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, st.fonts.normal as WPARAM, 1);
        st.frames.push((frame, h, page));
        h
    }
}

/// 多行文字框（意見回報）：外框畫在對話方塊上（同單行的文字框），Enter 換行、Tab 換到下一個控制項
fn multiline_edit(parent: HWND, cid: u16, frame: RECT, st: &mut State, page: usize) -> HWND {
    let r = RECT { left: frame.left + st.k(10), top: frame.top + st.k(8), right: frame.right - st.k(4), bottom: frame.bottom - st.k(8) };
    let class = wide("Edit");
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            cid as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, st.fonts.normal as WPARAM, 1);
        SendMessageW(h, EM_LIMITTEXT, feedback::MAX_CHARS, 0);
        theme::apply_explorer_theme(h, app::theme().pal.dark);
        st.frames.push((frame, h, page));
        h
    }
}

/// 意見回報的「送出」：在背景寄出（見 feather_core::feedback）。關掉設定視窗也繼續寄；寄好了設定開著時
/// 由 WM_FEEDBACK_DONE 告訴設定視窗，關掉了就由主視窗的狀態列說明（app::WM_APP_FEEDBACK）
unsafe fn send_feedback(dlg: HWND, st: &mut State) {
    if feedback_sending().is_some() {
        return;
    }
    let text = window_text(st.feedback);
    let Some(message) = feedback::clean(&text) else {
        set_window_text(st.feedback_note, tr!("請先寫下問題或建議。", "Write your problem or suggestion first.", "まず問題や提案を入力してください。"));
        SetFocus(st.feedback);
        return;
    };
    if let Ok(mut f) = FEEDBACK.lock() {
        f.sending = Some(std::time::Instant::now());
        f.result = None;
        f.draft = text;
    }
    show_feedback_sending(dlg, st, 0);
    SetTimer(dlg, FEEDBACK_TIMER, 1000, std::ptr::null());
    let main = app::main_hwnd();
    let body = feedback::payload(&message, super::update::VERSION, windows_build(), feather_core::i18n::lang());
    std::thread::spawn(move || {
        let result = match super::update::post_json(feedback::ENDPOINT, &body, feedback::REFERER, feedback::REPLY_WAIT_MS) {
            Err(super::update::PostError::Network(e)) => Err(trf!("意見回報沒有送出：{e}", "Feedback not sent: {e}", "フィードバックは送信されませんでした: {e}")),
            // 內容已經送到：FormSubmit 常常先寄出信、很久才回應，不必等它（實際上信都有寄到）
            Err(super::update::PostError::NoReply) => Ok(()),
            Ok((status, text)) => feedback::outcome(status, &text).map_err(|f| match f {
                Failure::NeedsActivation => tr!(
                    "意見回報沒有送出：回報信箱還沒啟用（開發者要先按啟用信裡的連結），請稍後再試。",
                    "Feedback not sent: the feedback inbox isn't activated yet (the developer needs to click the link in the activation email). Please try again later.",
                    "フィードバックは送信されませんでした: フィードバックの受信箱がまだ有効化されていません（開発者が有効化メールのリンクをクリックする必要があります）。後でもう一度お試しください。"
                )
                .to_string(),
                Failure::Rejected(m) => trf!("意見回報沒有送出：{m}", "Feedback not sent: {m}", "フィードバックは送信されませんでした: {m}"),
            }),
        };
        if let Ok(mut f) = FEEDBACK.lock() {
            // 寄出了：這段文字不必再留
            if result.is_ok() {
                f.draft.clear();
            }
            f.sending = None;
            f.result = Some(result);
        }
        // 設定開著就告訴設定視窗，不然告訴主視窗
        unsafe {
            let open = DIALOG.load(Ordering::Relaxed);
            if open == 0 || PostMessageW(open, WM_FEEDBACK_DONE, 0, 0) == 0 {
                PostMessageW(main, super::app::WM_APP_FEEDBACK, 0, 0);
            }
        }
    });
}

/// 正在寄的那一則是什麼時候按下「送出」的（沒有在寄時是 None）
fn feedback_sending() -> Option<std::time::Instant> {
    FEEDBACK.lock().ok().and_then(|f| f.sending)
}

/// 傳送中：文字框改成唯讀、「送出」不能按，說明可以直接關掉設定視窗
unsafe fn show_feedback_sending(_dlg: HWND, st: &State, secs: u64) {
    SendMessageW(st.feedback, EM_SETREADONLY, 1, 0);
    controls::set_enabled(st.feedback_send, false);
    let text = if secs < 2 {
        tr!(
            "傳送中…可以直接關掉設定視窗，會在背景繼續傳送，送好時狀態列會說明。",
            "Sending… You can close Settings; it keeps sending in the background and the status bar will say when it's done.",
            "送信中…設定を閉じてもかまいません。バックグラウンドで送信が続き、完了するとステータスバーに表示されます。"
        )
        .to_string()
    } else {
        trf!(
            "傳送中…（{secs} 秒）可以直接關掉設定視窗，會在背景繼續傳送，送好時狀態列會說明。",
            "Sending… ({secs} s) You can close Settings; it keeps sending in the background and the status bar will say when it's done.",
            "送信中…（{secs} 秒）設定を閉じてもかまいません。バックグラウンドで送信が続き、完了するとステータスバーに表示されます。"
        )
    };
    set_window_text(st.feedback_note, &text);
}

/// 開啟設定時：放回上次沒寄出的文字；還在寄就顯示傳送中
unsafe fn restore_feedback(dlg: HWND, st: &State) {
    let (draft, sending) = match FEEDBACK.lock() {
        Ok(f) => (f.draft.clone(), f.sending),
        Err(_) => return,
    };
    if !draft.is_empty() {
        set_window_text(st.feedback, &draft);
    }
    if let Some(started) = sending {
        show_feedback_sending(dlg, st, started.elapsed().as_secs());
        SetTimer(dlg, FEEDBACK_TIMER, 1000, std::ptr::null());
    }
}

/// 關閉設定時：記下還沒寄出的文字（下次開啟放回去）；寄好的結果還沒顯示就交給主視窗的狀態列
unsafe fn keep_feedback(owner: HWND, st: &State) {
    let pending = match FEEDBACK.lock() {
        Ok(mut f) => {
            if f.sending.is_none() {
                f.draft = window_text(st.feedback);
            }
            f.result.is_some()
        }
        Err(_) => false,
    };
    if pending {
        PostMessageW(owner, super::app::WM_APP_FEEDBACK, 0, 0);
    }
}

/// 意見回報寄完了（設定開著）：清空文字框（寄出了）或說明原因（文字留著，可以再按一次）
unsafe fn feedback_done(dlg: HWND, st: &mut State) {
    let Some(result) = take_feedback_result() else { return };
    KillTimer(dlg, FEEDBACK_TIMER);
    SendMessageW(st.feedback, EM_SETREADONLY, 0, 0);
    controls::set_enabled(st.feedback_send, true);
    match result {
        Ok(()) => {
            set_window_text(st.feedback, "");
            set_window_text(st.feedback_note, tr!("已送出，謝謝你的回報！", "Sent. Thanks for your feedback!", "送信しました。フィードバックありがとうございます！"));
        }
        Err(e) => set_window_text(
            st.feedback_note,
            &trf!("{e} 可以再按一次「送出」，或改用右下角的「到 GitHub 回報」。", "{e} You can press Send again, or use Report on GitHub at the bottom right.", "{e} もう一度「送信」を押すか、右下の「GitHubで報告」を使用してください。"),
        ),
    }
}

/// 傳送中每秒一次：寫出已經等了幾秒（WinHTTP 的逾時會讓它在一分鐘左右內結束）
unsafe fn feedback_tick(dlg: HWND, st: &mut State) {
    match feedback_sending() {
        Some(started) => show_feedback_sending(dlg, st, started.elapsed().as_secs()),
        None => {
            KillTimer(dlg, FEEDBACK_TIMER);
        }
    }
}

/// 「到 GitHub 回報」（備用管道，擔心信沒寄到時）：在瀏覽器開 GitHub 的新增問題頁面；
/// 文字框裡已經寫了東西就先複製到剪貼簿，到那邊直接貼上
unsafe fn open_issues(dlg: HWND, st: &State) {
    let copied = feedback::clean(&window_text(st.feedback)).is_some_and(|t| super::clipboard::set_text(dlg, &t).is_ok());
    let url = wide(feedback::ISSUES_URL);
    let rc = ShellExecuteW(dlg, std::ptr::null(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    // 傳送中：狀態文字每秒更新，不蓋掉
    if feedback_sending().is_some() {
        return;
    }
    let text = if rc <= 32 {
        tr!("打不開瀏覽器，請自己到 github.com/Pity0125/Stillfeather/issues 回報。", "Couldn't open a browser. Please go to github.com/Pity0125/Stillfeather/issues yourself.", "ブラウザーを開けませんでした。github.com/Pity0125/Stillfeather/issuesに直接アクセスしてください。")
    } else if copied {
        tr!("已開啟 GitHub 的回報頁面，寫好的內容也複製好了，在那邊貼上即可（需要 GitHub 帳號）。", "Opened the GitHub issues page, and copied what you wrote so you can paste it there (needs a GitHub account).", "GitHubのIssuesページを開き、入力した内容を貼り付けられるようにコピーしました（GitHubアカウントが必要です）。")
    } else {
        tr!("已開啟 GitHub 的回報頁面（需要 GitHub 帳號）。", "Opened the GitHub issues page (needs a GitHub account).", "GitHubのIssuesページを開きました（GitHubアカウントが必要です）。")
    };
    set_window_text(st.feedback_note, text);
}

/// 取走寄好的結果（設定視窗或主視窗顯示一次）
pub fn take_feedback_result() -> Option<Result<(), String>> {
    FEEDBACK.lock().ok().and_then(|mut f| f.result.take())
}

/// 主程式結束時：意見回報還在寄就再等一下（最多 `limit`），免得關掉 Stillfeather 就沒寄出去
pub fn wait_for_feedback(limit: std::time::Duration) {
    let start = std::time::Instant::now();
    while feedback_sending().is_some() && start.elapsed() < limit {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn button(parent: HWND, cid: u16, kind: Kind, text: &str, r: RECT, fonts: &Fonts) -> HWND {
    let surface = if matches!(kind, Kind::Nav(_)) { Surface::Sidebar } else { Surface::Card };
    let h = controls::create(parent, cid, kind, text, surface, true);
    controls::set_fonts(h, fonts.normal, fonts.bold);
    move_window(h, r);
    h
}

const LANGUAGES: [Language; 5] = [Language::System, Language::Chinese, Language::SimplifiedChinese, Language::English, Language::Japanese];
const THEMES: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

fn check_one(group: &[HWND], index: Option<usize>) {
    for (i, h) in group.iter().enumerate() {
        controls::set_checked(*h, Some(i) == index);
    }
}

/// 「右鍵選單」清單的內容：Stillfeather 自己的命令（常用的預設勾好），後面是看過的其他程式項目
fn menu_rows(show: &[String], hide: &[String]) -> Vec<checklist::Row> {
    let check = |label: String, keys: Vec<(String, bool)>| checklist::Row::Check { on: keys.iter().any(|(k, default)| menufilter::shown(k, *default, show, hide)), label, keys };
    let mut rows = vec![checklist::Row::Header(tr!("Stillfeather 的項目", "Stillfeather's items", "Stillfeatherの項目").to_string())];
    rows.extend(menufilter::BUILTINS.iter().map(|(key, default)| check(builtin_label(key).to_string(), vec![(key.to_string(), *default)])));
    rows.push(checklist::Row::Header(tr!("其他程式加的項目", "Items added by other apps", "他のアプリが追加した項目").to_string()));
    let mut known = super::menuitems::load();
    known.sort_by_cached_key(|i| i.label.to_lowercase());
    if known.is_empty() {
        rows.push(checklist::Row::Note(tr!("正在向各程式詢問，或還沒有看到任何項目…", "Asking your apps, or nothing has been found yet…", "アプリに問い合わせ中か、まだ何も見つかっていません…").to_string()));
    }
    // 名稱相同的（例如「開啟檔案」有時是子選單、有時是命令）合成一列
    for same in known.chunk_by(|a, b| a.label == b.label) {
        rows.push(check(same[0].label.clone(), same.iter().map(|i| (i.key.clone(), menufilter::shell_default(i))).collect()));
    }
    rows
}

fn builtin_label(key: &str) -> &'static str {
    match key {
        "open" => tr!("開啟", "Open", "開く"),
        "newtab" => tr!("在新分頁中開啟", "Open in new tab", "新しいタブで開く"),
        "powershell" => tr!("在這裡開啟 PowerShell", "Open PowerShell here", "ここでPowerShellを開く"),
        "location" => tr!("開啟檔案位置", "Open file location", "ファイルの場所を開く"),
        "preview" => tr!("快速預覽", "Quick preview", "クイックプレビュー"),
        "cut" => tr!("剪下", "Cut", "切り取り"),
        "copy" => tr!("複製", "Copy", "コピー"),
        "paste" => tr!("貼上", "Paste", "貼り付け"),
        "rename" => tr!("重新命名", "Rename", "名前の変更"),
        "namefrom" => tr!("用裡面的檔名命名", "Name from files inside", "中のファイル名から名前を付ける"),
        "delete" => tr!("刪除", "Delete", "削除"),
        "pin" => tr!("加入／移出常用位置", "Add to / remove from Favorites", "お気に入りに追加／お気に入りから削除"),
        "startmenu" => tr!("在檔案總管固定到開始", "Pin to Start in File Explorer", "エクスプローラーでスタートにピン留め"),
        "note" => tr!("備註", "Note", "メモ"),
        "status" => tr!("狀態", "Status", "状態"),
        "tofolder" => tr!("移到新資料夾", "Move to new folder", "新しいフォルダーへ移動"),
        "copypath" => tr!("複製路徑", "Copy as path", "パスとしてコピー"),
        "properties" => tr!("內容", "Properties", "プロパティ"),
        "view" => tr!("檢視（空白處）", "View (empty space)", "表示（空白部分）"),
        "sort" => tr!("排序方式（空白處）", "Sort by (empty space)", "並べ替え項目（空白部分）"),
        "undo" => tr!("復原", "Undo", "元に戻す"),
        "refresh" => tr!("重新整理", "Refresh", "最新の情報に更新"),
        "newfolder" => tr!("新增資料夾", "New folder", "新しいフォルダー"),
        _ => tr!("全選", "Select all", "すべて選択"),
    }
}

/// 收掃描到的項目；有新的就重畫清單（已經改過的勾選保留）
fn menu_scan_tick(dlg: HWND, st: &mut State) {
    let Some(scan) = st.menu_scan.as_mut() else { return };
    let (added, done) = scan.poll();
    if added || done {
        let (mut show, mut hide) = (st.base.compact_show.clone(), st.base.compact_hide.clone());
        for (key, on, default) in checklist::states(st.menu_list) {
            menufilter::set_shown(&key, on, default, &mut show, &mut hide);
        }
        checklist::set(st.menu_list, menu_rows(&show, &hide));
    }
    if done {
        st.menu_scan = None;
        unsafe {
            KillTimer(dlg, MENU_SCAN_TIMER);
        }
    }
}

/// 把設定值填進某個分類的控制項。
fn fill_page(st: &State, page: usize, s: &Settings, integration: Integration) {
    match page {
        P_TEXT => {
            set_size(st, SizeKind::Text, s.text_size);
            set_language_choice(st, s.language);
        }
        P_SIDEBAR => {
            controls::set_checked(st.drive_space, s.sidebar_drive_space);
            controls::set_checked(st.sidebar_compact, s.sidebar_compact);
            set_window_text(st.sidebar, &s.sidebar_width.to_string());
            set_size(st, SizeKind::Tree, s.tree_icon_size);
            set_size(st, SizeKind::Rail, s.rail_icon_size);
        }
        P_THEME => {
            check_one(&st.segments, THEMES.iter().position(|m| *m == s.theme_mode));
            check_one(&st.tiles, Some(themes::index_of(&s.theme)));
            check_one(&st.icon_styles, Some(s.windows_icons as usize));
            // 選好的圖片留著（「還原預設值」只是不用它們）
            controls::set_checked(st.custom_icons, s.custom_icons);
            controls::set_enabled(st.icons_pick, s.custom_icons);
            set_window_text(st.accent, s.accent_color.as_deref().unwrap_or(""));
            set_window_text(st.background, s.background_color.as_deref().unwrap_or(""));
            controls::set_checked(st.custom, s.accent_color.is_some() || s.background_color.is_some());
            custom_changed(st);
            refresh_swatches(st);
        }
        P_BRAND => {
            controls::set_checked(st.brand, s.show_brand);
            controls::set_checked(st.brand_name, s.show_brand_name);
            st.logo_look.set(Look { size: s.logo_size, dx: s.logo_offset_x, dy: s.logo_offset_y, name: s.show_brand_name });
            *st.logo_choice.borrow_mut() = if s.custom_logo { LogoChoice::Keep } else { LogoChoice::Default };
            brand_changed(st);
        }
        P_BACKGROUND => {
            let b = &s.background;
            // 選好的圖片留著（「還原預設值」只是不用它）
            controls::set_checked(st.backdrop_on, b.enabled && st.has_backdrop());
            slider::set_value(st.opacity, b.opacity);
            slider::set_value(st.blur, b.blur);
            check_one(&st.align, Some(b.align.index()));
            controls::set_checked(st.backdrop_title, b.title_bar);
            slider::set_value(st.title_blur, b.title_blur.map_or(0, |n| n + 1));
            backdrop_changed(st);
        }
        P_BROWSE => {
            controls::set_checked(st.compact, s.compact_rows);
            controls::set_checked(st.extensions, s.show_extensions);
            controls::set_checked(st.marks, s.icon_marks);
            set_size(st, SizeKind::Icon, s.icon_size);
            set_window_text(st.split, &s.split_percent.to_string());
            st.second_pane.set(s.second_pane);
            *st.second_folder.borrow_mut() = s.second_pane_folder.clone();
            second_pane_changed(st);
            for (h, mode) in st.view_pills.iter().zip(view::ALL) {
                controls::set_checked(*h, s.status_views.contains(&mode));
            }
            views_note_changed(st, false);
        }
        P_STARTUP => {
            st.new_tab.set(s.new_tab);
            new_tab_changed(st);
            check_one(&st.startup_radios, STARTUPS.iter().position(|m| *m == s.startup));
            startlist::set(st.start_list, s.startup_folders.clone());
            *st.start_folder.borrow_mut() = s.start_folder.clone();
            start_folder_changed(st);
            startup_changed(st);
        }
        P_MENU => {
            set_size(st, SizeKind::Menu, s.menu_size);
            controls::set_checked(st.compact_menu, s.compact_menu);
            checklist::set(st.menu_list, menu_rows(&s.compact_show, &s.compact_hide));
        }
        P_COLUMNS => {
            for (h, col) in st.columns.iter().zip(OPTIONAL_COLUMNS) {
                controls::set_checked(*h, !s.hidden_columns.contains(&col));
            }
        }
        P_PREVIEW => {
            controls::set_checked(st.preview_on, s.preview);
            st.preview_space.set(s.space_preview);
            preview_changed(st);
            controls::set_checked(st.pane_on, s.preview_pane);
            for (h, item) in st.pane_items.iter().zip(PaneItem::ALL) {
                controls::set_checked(*h, !s.preview_pane_hidden.contains(&item));
            }
            controls::set_checked(st.downloaded, s.preview_downloaded);
            pane_changed(st);
        }
        P_WINDOWS => {
            controls::set_checked(st.default_fm, integration.default_fm);
            controls::set_checked(st.win_e, integration.win_e);
            controls::set_checked(st.in_use, integration.in_use);
            win_e_changed(st);
            controls::set_checked(st.picker, integration.picker);
        }
        P_SHORTCUTS => {
            super::keylist::set_overrides(st.keys, s.shortcuts.clone());
            super::keylist::set_double_up(st.keys, s.double_click_up);
            sync_key_tabs(st);
        }
        _ => {
            controls::set_checked(st.reminders, s.update_reminders);
            if controls::is_checked(st.beta) != s.update_beta {
                controls::set_checked(st.beta, s.update_beta);
                beta_changed();
            }
        }
    }
}

/// 攔截 Win+E、檔案總管的「檔案使用中」只在設為預設檔案總管時有作用：停用時在下面說明原因
fn win_e_changed(st: &State) {
    let on = controls::is_checked(st.default_fm);
    controls::set_enabled(st.win_e, on);
    controls::set_enabled(st.in_use, on);
    set_window_text(
        st.in_use_note,
        if on {
            tr!("桌面上刪除、搬移時檔案被程式開著：列出是哪個程式，可以勾選結束、略過或重試（和攔截 Win+E 同一個背景小程式）。", "When a delete or move on the desktop hits a file that's open: lists the programs so you can close them, skip or try again (the same background helper as Win+E).", "デスクトップでの削除や移動で開いているファイルに当たったとき、プログラムを一覧表示します。閉じる、スキップする、再試行することができます（Win+Eと同じバックグラウンドヘルパーです）。")
        } else {
            tr!("要先勾選上面的「設為預設檔案總管」才能使用。", "Turn on “Set as default file manager” above first.", "まず上にある「既定のファイルマネージャーに設定する」をオンにしてください。")
        },
    );
    set_window_text(
        st.win_e_note,
        if on {
            tr!("新版 Windows 11 需要；開著時會在背景執行一個小程式。", "Needed on newer Windows 11; runs a small helper in the background.", "新しいWindows 11で必要です。有効にすると、小さなヘルパーがバックグラウンドで動作します。")
        } else {
            tr!("要先勾選上面的「設為預設檔案總管」才能使用：Win+E 只會開預設的檔案總管。", "Turn on “Set as default file manager” above first: Win+E only opens the default file manager.", "まず上にある「既定のファイルマネージャーに設定する」をオンにしてください。Win+Eでは既定のファイルマネージャーしか開きません。")
        },
    );
}

/// 主題選項的小預覽跟著目前選的深淺色（跟隨系統時看 Windows 目前的模式）
fn refresh_swatches(st: &State) {
    let mode = st.segments.iter().position(|h| controls::is_checked(*h)).map_or(ThemeMode::System, |i| THEMES[i]);
    let dark = theme::mode_is_dark(mode);
    for (h, preset) in st.tiles.iter().zip(PRESETS.iter()) {
        controls::set_swatch(*h, theme::preset_swatch(preset.colors(dark)));
    }
}

/// 側欄圖示：關掉「顯示圖示與名稱」時其他都不能改；用的是自訂圖片時才能「用原本的圖示」。
/// 大小與位置先收進側欄放得下的範圍（換了圖片、大小、名稱或側欄寬度時也是），按了不會動的按鈕停用。
/// 預覽跟著重畫
fn brand_changed(st: &State) {
    let on = controls::is_checked(st.brand);
    controls::set_enabled(st.logo_pick, on);
    controls::set_enabled(st.logo_reset, on && st.logo_dims().is_some());
    controls::set_enabled(st.brand_name, on);
    let look = st.look().clamped();
    let now = logo_header(st, look);
    let look = Look { dx: now.dx, dy: now.dy, ..look };
    st.logo_look.set(look);
    // 改了看得出差別（位置或大小變了）才能按
    let differs = |l: Look| {
        let h = logo_header(st, l.clamped());
        (h.dx, h.dy, h.w, h.h) != (now.dx, now.dy, now.w, now.h)
    };
    let can = [
        look.size > brand::SIZE_MIN,
        look.size < brand::SIZE_MAX && differs(Look { size: look.size + brand::SIZE_STEP, ..look }),
        differs(Look { dx: look.dx - brand::NUDGE, ..look }),
        differs(Look { dx: look.dx + brand::NUDGE, ..look }),
        differs(Look { dy: look.dy - brand::NUDGE, ..look }),
        differs(Look { dy: look.dy + brand::NUDGE, ..look }),
        !look.is_default_fit(),
    ];
    for (h, c) in st.logo_adjust.iter().zip(can) {
        controls::set_enabled(*h, on && c);
    }
    set_window_text(st.logo_size_text, &format!("{}%", look.size));
    set_window_text(st.logo_pos_text, &position_text(look.dx, look.dy));
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg != 0 {
        unsafe {
            InvalidateRect(dlg, &st.logo_preview, 0);
        }
    }
}

/// 側欄圖示的 −、＋、四個箭頭與「重設大小與位置」（按 brand_changed 收進範圍、更新預覽）
fn adjust_logo(st: &State, cid: u16) {
    let mut look = st.look();
    match cid {
        LOGO_SMALLER => look.size = look.size.saturating_sub(brand::SIZE_STEP).max(brand::SIZE_MIN),
        LOGO_BIGGER => look.size = (look.size + brand::SIZE_STEP).min(brand::SIZE_MAX),
        LOGO_LEFT => look.dx -= brand::NUDGE,
        LOGO_RIGHT => look.dx += brand::NUDGE,
        LOGO_UP => look.dy -= brand::NUDGE,
        LOGO_DOWN => look.dy += brand::NUDGE,
        _ => look = Look { name: look.name, ..Look::default() },
    }
    st.logo_look.set(look);
    brand_changed(st);
}

/// 設定視窗裡算的側欄寬度（邏輯像素）：「檔案瀏覽」填的值，還不是有效的值時用原本的設定
fn dialog_sidebar_width(st: &State) -> i32 {
    window_text(st.sidebar).trim().parse().ok().filter(|w| (SIDEBAR_MIN..=SIDEBAR_MAX).contains(w)).unwrap_or(st.base.sidebar_width)
}

/// 用邏輯像素排的側欄標頭（和主視窗同一個 brand::header）：決定位置能移到哪裡、哪些按鈕按了會動
fn logo_header(st: &State, look: Look) -> brand::Header {
    brand::header(&HeaderSpec::for_sidebar(dialog_sidebar_width(st), |v| v), st.logo_dims(), look)
}

/// 位置的說明：「原本的位置」或「往右 4、往下 2」（邏輯像素）
fn position_text(dx: i32, dy: i32) -> String {
    if dx == 0 && dy == 0 {
        return tr!("原本的位置", "Original position", "元の位置").to_string();
    }
    let mut parts = Vec::new();
    let (x, y) = (dx.abs(), dy.abs());
    match dx.signum() {
        1 => parts.push(trf!("往右 {x}", "{x} right", "右へ {x}")),
        -1 => parts.push(trf!("往左 {x}", "{x} left", "左へ {x}")),
        _ => {}
    }
    match dy.signum() {
        1 => parts.push(trf!("往下 {y}", "{y} down", "下へ {y}")),
        -1 => parts.push(trf!("往上 {y}", "{y} up", "上へ {y}")),
        _ => {}
    }
    parts.join(tr!("、", ", ", "、"))
}

/// 背景：拉桿旁邊的數字跟著換；沒有使用背景圖時其他都不能改，沒有圖片時不能移除
fn backdrop_changed(st: &State) {
    let on = controls::is_checked(st.backdrop_on);
    controls::set_enabled(st.backdrop_pick, on);
    controls::set_enabled(st.backdrop_remove, st.has_backdrop());
    for h in st.align.iter().chain([&st.opacity, &st.blur]) {
        controls::set_enabled(*h, on);
    }
    controls::set_enabled(st.backdrop_title, on);
    controls::set_enabled(st.title_blur, on && controls::is_checked(st.backdrop_title));
    set_window_text(st.opacity_text, &format!("{}%", slider::value(st.opacity)));
    let percent = |blur: u32| if blur == 0 { tr!("不模糊", "Off", "なし").to_string() } else { format!("{blur}%") };
    set_window_text(st.blur_text, &percent(slider::value(st.blur)));
    set_window_text(st.title_blur_text, &title_blur(st).map_or_else(|| tr!("同背景", "Same", "背景と同じ").to_string(), percent));
}

/// 標題列的模糊；None 是和背景相同
fn title_blur(st: &State) -> Option<u32> {
    slider::value(st.title_blur).checked_sub(1)
}

/// 勾選「使用背景圖」：還沒有圖片時直接選一張，沒選就不勾
fn toggle_backdrop(dlg: HWND, st: &mut State) {
    if controls::is_checked(st.backdrop_on) && !st.has_backdrop() && !pick_backdrop(dlg, st) {
        controls::set_checked(st.backdrop_on, false);
    }
    backdrop_changed(st);
}

/// 圖片檔的類型（選擇器的篩選）
fn picture_types() -> Vec<feather_core::picker::FileType> {
    use feather_core::picker::FileType;
    vec![
        FileType { name: tr!("圖片 (PNG、JPG…)", "Images (PNG, JPG…)", "画像 (PNG、JPG…)").into(), spec: "*.png;*.jpg;*.jpeg;*.jfif;*.bmp;*.gif;*.ico;*.webp;*.heic;*.heif;*.tif;*.tiff".into() },
        FileType { name: tr!("所有檔案", "All files", "すべてのファイル").into(), spec: "*.*".into() },
    ]
}

/// 用選擇器選一張圖片
pub fn choose_picture(owner: HWND, title: &str) -> Option<String> {
    let pictures = super::fs::known_folder(&super::fs::FOLDERID_PICTURES).unwrap_or_default();
    super::picker::choose_file(owner, title, tr!("使用這張圖片", "Use this picture", "この画像を使う"), picture_types(), &pictures)
}

/// 選一張背景圖，縮小後先放在暫存檔，按「儲存」才寫到設定檔旁邊。回傳有沒有換
fn pick_backdrop(dlg: HWND, st: &mut State) -> bool {
    let Some(path) = choose_picture(dlg, tr!("選擇背景圖", "Choose a background picture", "背景画像を選択")) else { return false };
    let draft = unsafe {
        let old = SetCursor(LoadCursorW(0, IDC_WAIT as *const u16));
        let r = background::Draft::from_picture(&path);
        SetCursor(old);
        r
    };
    match draft {
        Ok(d) => {
            st.backdrop_choice = background::Change::New(d);
            backdrop_changed(st);
            true
        }
        Err(e) => {
            super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture", "この画像は使用できません"), &e);
            false
        }
    }
}

/// 「換成圖片…」：用 Stillfeather 的選擇器選一張圖片，在另一個程序解碼（第三方的解碼器出錯也不影響），按「儲存」才寫入
fn pick_logo(dlg: HWND, st: &mut State) {
    let Some(path) = choose_picture(dlg, tr!("選擇側欄圖示的圖片", "Choose a picture for the sidebar logo", "サイドバーロゴの画像を選択")) else { return };
    let decoded = unsafe {
        let old = SetCursor(LoadCursorW(0, IDC_WAIT as *const u16));
        let r = super::preview::decode_image(&path, feather_core::brand::MAX_EDGE as i32);
        SetCursor(old);
        r
    };
    let logo = match decoded {
        Ok(img) => Logo::from_decoded(img.width as u32, img.height as u32, img.pixels),
        Err(e) => {
            super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture", "この画像は使用できません"), &e);
            return;
        }
    };
    match logo {
        Some(l) => {
            *st.logo_choice.borrow_mut() = LogoChoice::New(l);
            brand_changed(st);
        }
        None => super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture", "この画像は使用できません"), tr!("圖片的大小不對。", "The picture has an invalid size.", "画像のサイズが無効です。")),
    }
}

fn settings_types() -> Vec<feather_core::picker::FileType> {
    vec![feather_core::picker::FileType { name: tr!("Stillfeather 設定 (*.json)", "Stillfeather settings (*.json)", "Stillfeather設定 (*.json)").into(), spec: "*.json".into() }]
}

/// 「匯出設定…」：目前視窗裡看到的設定（還沒按儲存的也算）
fn export_settings(dlg: HWND, st: &State) {
    let settings = match collect(st) {
        Ok(s) => s,
        Err((_, e)) => return super::dialog::error(dlg, tr!("設定有誤", "Invalid setting", "無効な設定"), &e),
    };
    let documents = super::fs::known_folder(&super::fs::FOLDERID_DOCUMENTS).unwrap_or_default();
    let name = tr!("Stillfeather 設定.json", "Stillfeather settings.json", "Stillfeatherの設定.json");
    let Some(path) = super::picker::save_file(dlg, tr!("匯出設定", "Export settings", "設定をエクスポート"), tr!("匯出", "Export", "エクスポート"), settings_types(), "json", name, &documents) else { return };
    let logo = st.effective_logo().map(|l| l.encode());
    let icons = if settings.custom_icons { customicons::pictures(&st.icon_changes) } else { Default::default() };
    match super::backup::text(&settings, logo, st.backdrop_bytes(), &icons).and_then(|text| app::write_atomic(&path, &text)) {
        Ok(()) => set_window_text(st.backup_note, &trf!("已匯出到 {path}", "Exported to {path}", "{path}にエクスポートしました")),
        Err(e) => super::dialog::error(dlg, tr!("無法匯出設定", "Couldn't export the settings", "設定をエクスポートできませんでした"), &e),
    }
}

/// 「匯入設定…」：讀得懂、使用者確認後關掉設定視窗，由主視窗套用（見 backup.rs）
fn import_settings(dlg: HWND, st: &mut State) {
    let documents = super::fs::known_folder(&super::fs::FOLDERID_DOCUMENTS).unwrap_or_default();
    let Some(path) = super::picker::choose_file(dlg, tr!("匯入設定", "Import settings", "設定をインポート"), tr!("匯入", "Import", "インポート"), settings_types(), &documents) else { return };
    let package = match super::backup::read(&path) {
        Ok(p) => p,
        Err(e) => return super::dialog::error(dlg, tr!("無法匯入設定", "Couldn't import the settings", "設定をインポートできませんでした"), &e),
    };
    let summary = super::backup::summary(&package);
    let before = super::backup::BEFORE_IMPORT;
    let body = trf!(
        "檔案裡有：\n{summary}\n\n目前的設定和釘選會換成檔案裡的；備註、狀態和資料夾檢視是併進去，原有的不會刪。匯入前的設定會另外存成 {before}（和設定檔放在一起）。",
        "The file contains:\n{summary}\n\nYour settings and pinned folders will be replaced; notes, statuses and folder views are merged, and existing ones are kept. Your current settings are saved first as {before}, next to the settings file.",
        "ファイルの内容:\n{summary}\n\n設定とピン留めしたフォルダーは置き換えられます。メモ、状態、フォルダーの表示は統合され、既存のものは保持されます。現在の設定は先に、設定ファイルと同じ場所に {before} として保存されます。"
    );
    if super::dialog::confirm(dlg, super::dialog::Icon::Question, tr!("匯入這些設定？", "Import these settings?", "これらの設定をインポートしますか？"), &body, tr!("匯入", "Import", "インポート")) {
        st.imported = Some(Box::new(package));
        st.done = true;
    }
}

/// 「複製檔案總管的釘選資料夾」：加進常用位置（主視窗跟著預覽，按「儲存」才寫入）
fn copy_explorer_pins(dlg: HWND, st: &mut State) {
    set_window_text(st.pins_note, tr!("正在讀取檔案總管的釘選…", "Reading File Explorer's pins…", "エクスプローラーのピン留めを読み取っています…"));
    let found = match super::quickaccess::read_pins(dlg) {
        Ok(found) => found,
        Err(e) => return set_window_text(st.pins_note, &e),
    };
    let (added, left_out) = st.base.add_pins(&found);
    let mut text = if found.is_empty() {
        tr!("檔案總管沒有釘選的資料夾。", "File Explorer has no pinned folders.", "エクスプローラーにピン留めされたフォルダーはありません。").to_string()
    } else if added.is_empty() && left_out == 0 {
        tr!("檔案總管釘選的資料夾都已經在常用位置了。", "Everything pinned in File Explorer is already in Favorites.", "エクスプローラーでピン留めされているものは、すべてお気に入りにあります。").to_string()
    } else {
        let n = added.len();
        let names = added.iter().map(|p| crate::win::tree::pin_label(p)).collect::<Vec<_>>().join(tr!("、", ", ", "、"));
        trf!("已加入 {n} 個：{names}。按「儲存」保留。", "Added {n}: {names}. Press Save to keep them.", "{n}件追加しました：{names}。保持するには「保存」を押してください。")
    };
    if left_out > 0 {
        text.push_str(&trf!("（常用位置最多 {} 個，有 {left_out} 個沒加入）", " (Favorites holds up to {}; {left_out} weren't added)", "（お気に入りは最大{}件までです。{left_out}件は追加されませんでした）", feather_core::settings::MAX_FAVORITES));
    }
    set_window_text(st.pins_note, &text);
}

/// 側欄圖示的預覽：畫側欄最上面的一小塊（寬度照「檔案瀏覽」的側欄寬度、主視窗的縮放），標頭和主視窗
/// 用同一個 brand::header 排，所以大小、位置、有沒有名稱都和主視窗一樣；放不下時整塊等比縮小。
/// 關掉時說明資料夾樹會往上補滿
unsafe fn paint_logo_preview(hdc: HDC, st: &State) {
    let t = app::theme();
    let p = &t.pal;
    let r = st.logo_preview;
    if !controls::is_checked(st.brand) {
        theme::round_rect(hdc, &r, st.k(18), Some(p.sidebar), Some(p.line));
        let text = tr!("不顯示：資料夾樹往上補滿，說明按鈕在右上角", "Hidden: the folder tree moves up, and Help is at the top right", "非表示: フォルダーツリーが上に移動し、ヘルプは右上に表示されます");
        theme::draw_text(hdc, text, &r.inflate(-st.k(16), 0), st.fonts.small, p.sidebar_muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        return;
    }
    let sidebar = t.s(dialog_sidebar_width(st));
    let look = st.look();
    let dims = st.logo_dims();
    // 縮小 f 倍時的實際像素
    let at = |f: f64| {
        let s = |v: i32| ((t.s(v) as f64) * f).round() as i32;
        let spec = HeaderSpec::for_sidebar((sidebar as f64 * f).round() as i32, s);
        let look = Look { dx: s(look.dx), dy: s(look.dy), ..look };
        (spec, brand::header(&spec, dims, look))
    };
    // 標頭上面留 16，下面留一點（資料夾樹開始的地方）
    let (_, full) = at(1.0);
    let need_h = t.s(16) + full.height + t.s(14);
    let f = (r.width() as f64 / sidebar.max(1) as f64).min(r.height() as f64 / need_h.max(1) as f64).min(1.0);
    let (spec, h) = if f < 1.0 { at(f) } else { at(1.0) };
    let sf = |v: i32| ((t.s(v) as f64) * f).round() as i32;
    let card = RECT { left: r.left, top: r.top, right: r.left + ((sidebar as f64 * f).round() as i32).min(r.width()), bottom: r.bottom };
    theme::round_rect(hdc, &card, sf(24).min(card.height() / 2), Some(p.sidebar), Some(p.line));
    let (left, top) = (card.left + sf(16), card.top + sf(16));
    let icon = st.with_logo(|l| match l {
        Some(l) => super::icons::logo_icon(l, h.w, h.h),
        None => super::icons::brand_icon(h.w),
    });
    if icon != 0 {
        DrawIconEx(hdc, left + h.x, top + h.y, icon, h.w, h.h, 0, 0, DI_NORMAL);
        DestroyIcon(icon);
    }
    if let Some(n) = h.name_left {
        let name_left = left + n;
        let (wm, ww, wh) = super::icons::wordmark_icon(left + spec.width - name_left, spec.height + sf(8), p.sidebar_ink, t.dpi);
        if wm != 0 {
            DrawIconEx(hdc, name_left, (2 * top + h.band.0 + h.band.1 - wh) / 2, wm, ww, wh, 0, 0, DI_NORMAL);
            DestroyIcon(wm);
        }
    }
}

/// 起始資料夾改了：三個選項跟著標示，下面一行寫目前的位置
fn start_folder_changed(st: &State) {
    let chosen = st.start_folder.borrow().clone();
    let (index, text) = match chosen.as_deref() {
        None => (0, tr!("你的使用者資料夾", "Your user folder", "ユーザーフォルダー").to_string()),
        Some(paths::DRIVES_PAGE) => (1, tr!("列出所有磁碟和剩餘空間", "All drives and their free space", "すべてのドライブと空き容量").to_string()),
        Some(path) => (2, path.to_string()),
    };
    check_one(&st.start_segments, Some(index));
    set_window_text(st.start_label, &text);
}

/// 起始畫面的選項改了：清單與它下面的按鈕只在選「開啟指定的資料夾」時出現（也只在這一頁顯示時）
fn startup_changed(st: &State) {
    let show = st.page == P_STARTUP && controls::is_checked(st.startup_radios[2]);
    for h in [st.start_list, st.start_add, st.start_current] {
        unsafe {
            ShowWindow(h, if show { SW_SHOW } else { SW_HIDE });
        }
    }
    controls::set_enabled(st.start_add, !startlist::full(st.start_list));
}

/// 「新增資料夾…」：用 Stillfeather 的選擇器選一個資料夾加到清單最後面
fn add_start_folder(dlg: HWND, st: &State) {
    let start = startlist::folders(st.start_list).pop().filter(|p| !p.starts_with("::")).unwrap_or_else(super::fs::profile_dir);
    if let Some(path) = super::picker::choose_folder(dlg, tr!("新增起始資料夾", "Add startup folder", "起動時のフォルダーを追加"), tr!("加入這個資料夾", "Add this folder", "このフォルダーを追加"), &start) {
        startlist::add(st.start_list, path);
    }
}

/// 「使用目前開啟的分頁」：清單換成現在兩欄分頁開著的資料夾
fn use_open_tabs(st: &State) {
    if let Some(folders) = app::app_opt().map(|a| a.open_tab_folders()).filter(|f| !f.is_empty()) {
        startlist::set(st.start_list, folders);
        startup_changed(st);
    }
}

/// 「其他資料夾…」：用 Stillfeather 的選擇器選起始資料夾。選到使用者資料夾就當作沒有指定
fn pick_start_folder(dlg: HWND, st: &State) {
    let home = super::fs::profile_dir();
    let current = st.start_folder.borrow().clone().filter(|p| p != paths::DRIVES_PAGE).unwrap_or_else(|| home.clone());
    if let Some(path) = super::picker::choose_folder(dlg, tr!("選擇起始資料夾", "Choose the start folder", "起動時のフォルダーを選択"), tr!("使用這個資料夾", "Use this folder", "このフォルダーを使う"), &current) {
        *st.start_folder.borrow_mut() = (!paths::same_path(&path, &home)).then_some(path);
    }
    // 取消時選項回到原本的
    start_folder_changed(st);
}

/// 新分頁開哪裡（下拉選單的按鈕與選項）
fn new_tab_name(mode: NewTab) -> &'static str {
    match mode {
        NewTab::Current => tr!("目前的資料夾", "Current folder", "現在のフォルダー"),
        NewTab::ThisPc => paths::drives_page_title(),
        NewTab::Start => tr!("起始資料夾", "Start folder", "開始フォルダー"),
    }
}

fn new_tab_changed(st: &State) {
    set_window_text(st.new_tab_button, new_tab_name(st.new_tab.get()));
    unsafe {
        InvalidateRect(st.new_tab_button, std::ptr::null(), 0);
    }
}

/// 打開「新分頁開啟」下拉選單
fn pick_new_tab(dlg: HWND, st: &State) {
    const MODES: [NewTab; 3] = [NewTab::Current, NewTab::ThisPc, NewTab::Start];
    let mode = st.new_tab.get();
    let items: Vec<menu::Item> = MODES.iter().enumerate().map(|(i, m)| menu::Item::radio(i as u16 + 1, new_tab_name(*m), *m == mode)).collect();
    let Some(c) = menu::drop_down(dlg, st.new_tab_button, &items) else { return };
    let Some(&m) = MODES.get(c.wrapping_sub(1) as usize) else { return };
    st.new_tab.set(m);
    new_tab_changed(st);
}

/// 雙欄第二欄的位置（下拉選單的按鈕與選項）
fn second_pane_name(mode: SecondPane, folder: Option<&str>) -> &'static str {
    match mode {
        SecondPane::Last => tr!("沿用上次", "Where it was last", "前回の場所"),
        SecondPane::Same => tr!("和左欄相同", "Same as the left pane", "左側のペインと同じ"),
        SecondPane::Start => tr!("起始資料夾", "Start folder", "開始フォルダー"),
        SecondPane::Folder if folder == Some(paths::DRIVES_PAGE) => paths::drives_page_title(),
        SecondPane::Folder => tr!("指定資料夾", "A chosen folder", "指定したフォルダー"),
    }
}

/// 第二欄的位置改了：按鈕寫選到的，下面一行說明（指定資料夾時寫路徑）
fn second_pane_changed(st: &State) {
    let mode = st.second_pane.get();
    let folder = st.second_folder.borrow().clone();
    set_window_text(st.second_button, second_pane_name(mode, folder.as_deref()));
    let note = match mode {
        SecondPane::Last => tr!("收起雙欄時第二欄停在哪，下次打開還在那裡", "Reopens where it was when you closed it", "閉じたときの場所のまま再度開きます").to_string(),
        SecondPane::Same => tr!("每次打開雙欄，都和左欄同一個資料夾", "Always the same folder as the left pane", "常に左ペインと同じフォルダー").to_string(),
        SecondPane::Start => tr!("每次打開雙欄，都開起始資料夾", "Always the start folder (see On startup)", "常に起動時のフォルダー（「起動時」を参照）").to_string(),
        SecondPane::Folder => folder.filter(|f| f != paths::DRIVES_PAGE).unwrap_or_else(|| tr!("列出所有磁碟和剩餘空間", "All drives and their free space", "すべてのドライブと空き容量").to_string()),
    };
    set_window_text(st.second_note, &note);
    unsafe {
        InvalidateRect(st.second_button, std::ptr::null(), 0);
    }
}

/// 打開「雙欄第二欄的位置」下拉選單；「指定資料夾…」用 Stillfeather 的選擇器選
fn pick_second_pane(dlg: HWND, st: &State) {
    let mode = st.second_pane.get();
    let folder = st.second_folder.borrow().clone();
    let drives = folder.as_deref() == Some(paths::DRIVES_PAGE);
    const FIXED: [SecondPane; 3] = [SecondPane::Last, SecondPane::Same, SecondPane::Start];
    let mut items: Vec<menu::Item> = FIXED.iter().enumerate().map(|(i, m)| menu::Item::radio(i as u16 + 1, second_pane_name(*m, None), *m == mode)).collect();
    items.push(menu::Item::radio(4, paths::drives_page_title(), mode == SecondPane::Folder && drives));
    items.push(menu::Item::radio(5, tr!("指定資料夾…", "Choose a folder…", "フォルダーを選択…"), mode == SecondPane::Folder && !drives));
    match menu::drop_down(dlg, st.second_button, &items) {
        Some(c @ 1..=3) => st.second_pane.set(FIXED[c as usize - 1]),
        Some(4) => {
            st.second_pane.set(SecondPane::Folder);
            *st.second_folder.borrow_mut() = Some(paths::DRIVES_PAGE.to_string());
        }
        Some(5) => {
            let current = folder.filter(|f| !f.starts_with("::")).unwrap_or_else(super::fs::profile_dir);
            if let Some(path) = super::picker::choose_folder(dlg, tr!("選擇第二欄的資料夾", "Choose the second pane's folder", "2つ目のペインのフォルダーを選択"), tr!("使用這個資料夾", "Use this folder", "このフォルダーを使う"), &current) {
                st.second_pane.set(SecondPane::Folder);
                *st.second_folder.borrow_mut() = Some(path);
            }
        }
        _ => return,
    }
    second_pane_changed(st);
}

/// 勾了幾個檢視按鈕（依 view::ALL 的順序）
fn checked_views(st: &State) -> Vec<ViewMode> {
    st.view_pills.iter().zip(view::ALL).filter(|(h, _)| controls::is_checked(**h)).map(|(_, m)| m).collect()
}

/// 點了檢視按鈕的選項：加入或拿掉，最多 [`STATUS_VIEWS_MAX`] 個
fn toggle_view_pill(st: &State, i: usize) {
    let on = !controls::is_checked(st.view_pills[i]);
    let full = on && checked_views(st).len() >= STATUS_VIEWS_MAX;
    if !full {
        controls::set_checked(st.view_pills[i], on);
    }
    views_note_changed(st, full);
}

/// 檢視按鈕的說明；已經放滿了又點一個時說明原因
fn views_note_changed(st: &State, full: bool) {
    let text = if full {
        trf!("最多放 {} 個：先點掉一個再加。", "Up to {} buttons: remove one before adding another.", "ボタンは最大 {} 個までです。追加する前に 1 つ削除してください。", STATUS_VIEWS_MAX)
    } else {
        trf!("放在視窗右下角，最多 {} 個；都不勾就不顯示。", "Shown at the bottom right, up to {}. Leave all off to hide them.", "右下に最大 {} 個まで表示されます。すべてオフにすると非表示になります。", STATUS_VIEWS_MAX)
    };
    set_window_text(st.views_note, &text);
}

/// 「自訂顏色（進階）」勾選時才能填重點色與背景色
fn custom_changed(st: &State) {
    let on = controls::is_checked(st.custom);
    for h in &st.custom_parts {
        controls::set_enabled(*h, on);
    }
    reset_buttons_changed(st);
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg != 0 {
        unsafe {
            InvalidateRect(dlg, std::ptr::null(), 0);
        }
    }
}

/// 預覽方式的名稱（下拉選單的按鈕與選項）
fn preview_mode_name(space: bool) -> &'static str {
    if space {
        tr!("按鍵預覽", "Preview with a key", "キーでプレビュー")
    } else {
        tr!("懸停預覽", "Preview on hover", "ホバーでプレビュー")
    }
}

/// 預覽方式的說明（下拉選單底下，跟著選的方式換）；按鍵照目前的快速鍵寫
fn preview_mode_note(space: bool) -> String {
    let key = app::app_opt().and_then(|a| a.preview_combo()).map(|c| c.inline_label());
    match (space, key) {
        (true, Some(k)) => trf!(
            "滑鼠停著不會預覽；按住{k}預覽滑鼠下的項目，放開就關閉，輕點留著。",
            "Hovering doesn't preview; hold {k} to preview the item under the mouse (release to close), or tap to keep it open.",
            "マウスを合わせてもプレビューされません。{k}を押したままにすると、マウスの下の項目がプレビューされます（離すと閉じます）。タップすると開いたままになります。"
        ),
        (true, None) => tr!("還沒有設定快速預覽的快速鍵：到「快速鍵」分類設定後才能按鍵預覽。", "No key is set for quick preview yet: set one under Shortcuts.", "クイックプレビューのキーがまだ設定されていません。ショートカットで設定してください。").to_string(),
        (false, Some(k)) => trf!(
            "滑鼠停在項目上一下就預覽，移開就關閉；按住{k}放大到視窗中央，輕點留著。",
            "Hover over an item to preview it, move away to close; hold {k} to enlarge it, or tap to keep it open.",
            "項目にマウスを合わせるとプレビューされ、離すと閉じます。{k}を押したままにすると拡大し、タップすると開いたままになります。"
        ),
        (false, None) => tr!("滑鼠停在項目上一下就預覽，移開就關閉。", "Hover over an item to preview it, move away to close.", "項目にマウスを合わせるとプレビューされ、離すと閉じます。").to_string(),
    }
}

/// 「啟用快速預覽」或預覽方式換了：下拉選單只在啟用時能用，按鈕文字與說明跟著選的方式
fn pane_item_label(item: PaneItem) -> &'static str {
    match item {
        PaneItem::Content => tr!("檔案內容預覽", "File content", "ファイルの内容"),
        PaneItem::Type => tr!("類型", "Type", "種類"),
        PaneItem::Size => tr!("大小", "Size", "サイズ"),
        PaneItem::Modified => tr!("修改日期", "Date modified", "更新日時"),
        PaneItem::Created => tr!("建立日期", "Date created", "作成日時"),
        PaneItem::Dimensions => tr!("尺寸（圖片、影片）", "Dimensions", "大きさ"),
        PaneItem::Duration => tr!("長度（影片、音樂）", "Length", "長さ"),
        PaneItem::Taken => tr!("拍攝日期（相片）", "Date taken", "撮影日時"),
        PaneItem::Location => tr!("位置", "Location", "場所"),
        PaneItem::Status => tr!("狀態", "Status", "状態"),
        PaneItem::Note => tr!("備註", "Note", "メモ"),
    }
}

/// 窗格沒打開時，下面的項目不能勾（打開就會立刻看到效果）
fn pane_changed(st: &State) {
    let on = controls::is_checked(st.pane_on);
    for h in st.pane_items {
        controls::set_enabled(h, on);
    }
    controls::set_enabled(st.downloaded, on);
}

fn preview_changed(st: &State) {
    let space = st.preview_space.get();
    set_window_text(st.preview_mode, preview_mode_name(space));
    set_window_text(st.preview_note, &preview_mode_note(space));
    controls::set_enabled(st.preview_mode, controls::is_checked(st.preview_on));
    unsafe {
        InvalidateRect(st.preview_mode, std::ptr::null(), 0);
    }
}

/// 打開「預覽方式」下拉選單，選了就更新
/// 快速鍵的功能分類按鈕：選了哪一個，有改過的分類後面標「•」
fn sync_key_tabs(st: &State) {
    check_one(&st.key_tabs, Some(st.key_section));
    for (i, h) in st.key_tabs.iter().enumerate() {
        let section = super::keylist::SECTIONS[i];
        let text = key_tab_label(i);
        let text = if super::keylist::changed_in(st.keys, section) > 0 { format!("{text} •") } else { text.to_string() };
        if window_text(*h) != text {
            set_window_text(*h, &text);
            unsafe {
                InvalidateRect(*h, std::ptr::null(), 0);
            }
        }
    }
}

/// 功能分類按鈕上的字（英文用短一點的名稱，五個按鈕才放得下）
fn key_tab_label(i: usize) -> &'static str {
    match i {
        0 => tr!("分頁與雙欄", "Tabs", "タブ"),
        1 => tr!("檢視", "View", "表示"),
        2 => tr!("移動與搜尋", "Navigation", "移動と検索"),
        3 => tr!("檔案與資料夾", "Files", "ファイル"),
        _ => tr!("其他", "Other", "その他"),
    }
}

fn pick_preview_mode(dlg: HWND, st: &State) {
    let space = st.preview_space.get();
    let items = [menu::Item::radio(1, preview_mode_name(false), !space), menu::Item::radio(2, preview_mode_name(true), space)];
    if let Some(cmd) = menu::drop_down(dlg, st.preview_mode, &items) {
        st.preview_space.set(cmd == 2);
        preview_changed(st);
    }
}

/// 語言選項的名稱：用它自己的文字寫（看不懂目前的語言也找得到）
fn language_name(l: Language) -> &'static str {
    match l {
        Language::System => tr!("跟隨系統", "System", "システム"),
        Language::Chinese => "繁體中文",
        Language::SimplifiedChinese => "简体中文",
        Language::English => "English",
        Language::Japanese => "日本語",
    }
}

/// 記下選到的語言，按鈕上顯示它的名稱（按「儲存」才寫入）
fn set_language_choice(st: &State, l: Language) {
    st.language_choice.set(l);
    set_window_text(st.language, language_name(l));
}

/// 打開「介面語言」下拉選單，選了就更新
fn pick_language(dlg: HWND, st: &State) {
    let now = st.language_choice.get();
    let items: Vec<menu::Item> = LANGUAGES.iter().enumerate().map(|(i, l)| menu::Item::radio(i as u16 + 1, language_name(*l), *l == now)).collect();
    if let Some(l) = menu::drop_down(dlg, st.language, &items).and_then(|cmd| LANGUAGES.get(cmd as usize - 1)) {
        set_language_choice(st, *l);
    }
}

/// 「重設」只在勾選了自訂顏色、而且那一欄有填東西時能按（已經是主題的顏色就不必重設）
fn reset_buttons_changed(st: &State) {
    let on = controls::is_checked(st.custom);
    for (edit, reset) in [(st.accent, st.accent_reset), (st.background, st.bg_reset)] {
        if reset != 0 {
            controls::set_enabled(reset, on && !window_text(edit).trim().is_empty());
        }
    }
}

/// 選了大小：按鈕寫出選到的級距，預覽重畫（主視窗由 live_preview 套用）
fn set_size(st: &State, k: SizeKind, pct: u32) {
    let mut now = st.size_choice.get();
    now[k as usize] = pct;
    st.size_choice.set(now);
    set_window_text(st.size_menus[k as usize], &k.label(pct));
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg != 0 {
        unsafe {
            InvalidateRect(dlg, &st.size_previews[k as usize], 0);
        }
    }
}

/// 打開大小的下拉選單，選了就更新
fn pick_size(dlg: HWND, st: &State, k: SizeKind) {
    let now = st.size(k);
    let names: Vec<String> = k.steps().iter().map(|p| k.label(*p)).collect();
    let items: Vec<menu::Item> = names.iter().enumerate().map(|(i, n)| menu::Item::radio(i as u16 + 1, n, k.steps()[i] == now)).collect();
    if let Some(p) = menu::drop_down(dlg, st.size_menus[k as usize], &items).and_then(|cmd| k.steps().get(cmd as usize - 1)) {
        set_size(st, k, *p);
    }
}

/// 右鍵選單大小的預覽：選單的一列，用選的大小畫
unsafe fn paint_menu_preview(hdc: HDC, st: &State) {
    let t = app::theme();
    let r = st.size_previews[SizeKind::Menu as usize];
    theme::round_rect(hdc, &r, t.s(10), Some(t.pal.surface), Some(t.pal.line));
    super::popup::paint_sample(hdc, &r, st.size(SizeKind::Menu), glyph::COPY, tr!("複製", "Copy", "コピー"), "Ctrl+C");
}

/// 工具列圖示大小的預覽：主視窗動作列的圓形按鈕，用選的大小畫（放不下的不畫）
unsafe fn paint_icon_preview(hdc: HDC, st: &State) {
    let t = app::theme();
    let p = &t.pal;
    let r = st.size_previews[SizeKind::Icon as usize];
    theme::round_rect(hdc, &r, t.s(10), Some(p.background), Some(p.line));
    let pct = st.size(SizeKind::Icon);
    let font = theme::icon_font(t.fonts.icon_face, 11, pct, t.dpi);
    let d = scale(34 * pct as i32 / 100, t.dpi);
    let mut x = r.left + st.k(14);
    for g in [glyph::CUT, glyph::COPY, glyph::PASTE, glyph::RENAME, glyph::DELETE, glyph::COPY_ACROSS, glyph::PROPERTIES] {
        if x + d > r.right - st.k(14) {
            break;
        }
        let b = RECT::new(x, r.top + (r.height() - d) / 2, d, d);
        theme::circle(hdc, &b.inflate(-1, -1), Some(p.surface), Some(p.line));
        theme::draw_text(hdc, &g.to_string(), &b, font, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        x += d + t.s(6);
    }
    DeleteObject(font);
}

/// 各分類的「還原預設值」按鈕文字：寫明只還原這個分類
fn reset_text(page: usize) -> String {
    trf!("還原「{}」的預設值", "Restore “{}” defaults", "「{}」の既定値に戻す", reset_name(page))
}

/// 各處右鍵選單裡直接打開這個分類的項目
pub fn link_text(page: usize) -> &'static str {
    match page {
        P_PREVIEW => tr!("預覽視窗設定…", "Preview settings…", "プレビューの設定…"),
        P_BROWSE => tr!("檔案瀏覽設定…", "Browsing settings…", "参照の設定…"),
        P_COLUMNS => tr!("清單欄位設定…", "List column settings…", "一覧の列の設定…"),
        P_SIDEBAR => tr!("側欄設定…", "Sidebar settings…", "サイドバーの設定…"),
        P_BRAND => tr!("左上角圖示設定…", "Top-left logo settings…", "左上のロゴの設定…"),
        P_STARTUP => tr!("起始畫面設定…", "Startup settings…", "起動時の設定…"),
        P_BACKGROUND => tr!("背景設定…", "Background settings…", "背景の設定…"),
        _ => tr!("設定…", "Settings…", "設定…"),
    }
}

/// 切換到某個分類：只顯示它的控制項，左邊的導覽跟著標示，「還原預設值」換成這個分類的
fn show_page(dlg: HWND, st: &mut State, page: usize) {
    st.page = page.min(PAGES - 1);
    for (i, hs) in st.pages.iter().enumerate() {
        for h in hs {
            unsafe {
                ShowWindow(*h, if i == st.page { SW_SHOW } else { SW_HIDE });
            }
        }
    }
    check_one(&st.nav, Some(nav_page(st.page)));
    let personal = nav_page(st.page) == P_THEME;
    for h in st.brand_tabs {
        unsafe {
            ShowWindow(h, if personal { SW_SHOW } else { SW_HIDE });
        }
    }
    check_one(&st.brand_tabs, [P_THEME, P_BRAND, P_BACKGROUND].iter().position(|p| *p == st.page));
    if st.page == P_STARTUP {
        startup_changed(st);
    }
    // 第一次打開「右鍵選單」：向各程式問一次它們會加哪些右鍵項目
    if st.page == P_MENU && !st.menu_scanned {
        st.menu_scanned = true;
        st.menu_scan = super::menuitems::Scan::start(dlg);
        if st.menu_scan.is_some() {
            unsafe {
                SetTimer(dlg, MENU_SCAN_TIMER, 200, std::ptr::null());
            }
        }
    }
    // 意見回報、匯入與匯出沒有可以還原的設定
    unsafe {
        ShowWindow(st.reset, if st.page == P_FEEDBACK || st.page == P_BACKUP { SW_HIDE } else { SW_SHOW });
    }
    let text = reset_text(st.page);
    set_window_text(st.reset, &text);
    let width = unsafe {
        let hdc = GetDC(st.reset);
        let w = theme::text_width(hdc, &text, st.fonts.normal);
        ReleaseDC(st.reset, hdc);
        w
    } + st.k(36);
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(st.reset, &mut r);
        let mut tl = POINT { x: r.left, y: r.top };
        ScreenToClient(dlg, &mut tl);
        SetWindowPos(st.reset, 0, tl.x, tl.y, width, r.height(), SWP_NOZORDER | SWP_NOACTIVATE);
        InvalidateRect(dlg, std::ptr::null(), 0);
    }
}

/// 讀出所有分類的值。錯誤時回傳是哪個分類與原因。
fn collect(st: &State) -> Result<Settings, (usize, String)> {
    let mut s = st.base.clone();
    s.shortcuts = super::keylist::overrides(st.keys);
    s.double_click_up = super::keylist::double_up(st.keys);
    s.text_size = st.size(SizeKind::Text);
    s.icon_size = st.size(SizeKind::Icon);
    s.menu_size = st.size(SizeKind::Menu);
    s.rail_icon_size = st.size(SizeKind::Rail);
    s.tree_icon_size = st.size(SizeKind::Tree);
    s.status_views = checked_views(st);
    s.hidden_columns = st.columns.iter().zip(OPTIONAL_COLUMNS).filter(|(h, _)| !controls::is_checked(**h)).map(|(_, col)| col).collect();
    s.theme_mode = st.segments.iter().position(|h| controls::is_checked(*h)).map_or(ThemeMode::System, |i| THEMES[i]);
    s.windows_icons = controls::is_checked(st.icon_styles[1]);
    s.custom_icons = controls::is_checked(st.custom_icons);
    // 沒有選任何主題（設定檔裡是更新的版本才有的主題）時保留原本的名稱
    if let Some(i) = st.tiles.iter().position(|h| controls::is_checked(*h)) {
        s.theme = PRESETS[i].id.to_string();
    }
    s.language = st.language_choice.get();
    let color = |h: HWND| -> Result<Option<String>, (usize, String)> {
        let t = window_text(h).trim().to_string();
        if t.is_empty() {
            return Ok(None);
        }
        let t = if t.starts_with('#') { t } else { format!("#{t}") };
        match parse_color(&t) {
            Some((r, g, b)) => Ok(Some(color_to_hex(r, g, b))),
            None => Err((P_THEME, tr!("自訂顏色必須是 #RRGGBB，或留白使用主題的顏色。", "Custom colors must be #RRGGBB, or leave them blank to use the theme's colors.", "カスタムカラーは#RRGGBB形式にしてください。空欄の場合はテーマの色が使用されます。").into())),
        }
    };
    // 沒勾「自訂顏色（進階）」：用主題的顏色（填過的值不保留）
    let custom = controls::is_checked(st.custom);
    s.accent_color = if custom { color(st.accent)? } else { None };
    s.background_color = if custom { color(st.background)? } else { None };
    s.sidebar_width = window_text(st.sidebar)
        .trim()
        .parse()
        .map_err(|_| (P_SIDEBAR, trf!("側欄寬度需介於 {SIDEBAR_MIN} 與 {SIDEBAR_MAX}。", "The sidebar width must be between {SIDEBAR_MIN} and {SIDEBAR_MAX}.", "サイドバーの幅は {SIDEBAR_MIN} から {SIDEBAR_MAX} の間にしてください。")))?;
    s.split_percent = window_text(st.split)
        .trim()
        .trim_end_matches('%')
        .parse()
        .map_err(|_| (P_BROWSE, trf!("左欄比例需介於 {SPLIT_MIN}% 與 {SPLIT_MAX}%。", "The left pane ratio must be between {SPLIT_MIN}% and {SPLIT_MAX}%.", "左ペインの割合は {SPLIT_MIN}% から {SPLIT_MAX}% の間にしてください。")))?;
    s.show_brand = controls::is_checked(st.brand);
    s.custom_logo = st.logo_dims().is_some();
    s.show_brand_name = controls::is_checked(st.brand_name);
    let look = st.logo_look.get().clamped();
    s.logo_size = look.size;
    s.logo_offset_x = look.dx;
    s.logo_offset_y = look.dy;
    s.background = backdrop::Look {
        enabled: controls::is_checked(st.backdrop_on) && st.has_backdrop(),
        opacity: slider::value(st.opacity),
        blur: slider::value(st.blur),
        align: st.align.iter().position(|h| controls::is_checked(*h)).map_or(Align::CENTER, Align::from_index),
        title_bar: controls::is_checked(st.backdrop_title),
        title_blur: title_blur(st),
    };
    s.compact_rows = controls::is_checked(st.compact);
    s.show_extensions = controls::is_checked(st.extensions);
    s.icon_marks = controls::is_checked(st.marks);
    s.sidebar_drive_space = controls::is_checked(st.drive_space);
    s.sidebar_compact = controls::is_checked(st.sidebar_compact);
    s.second_pane = st.second_pane.get();
    s.second_pane_folder = st.second_folder.borrow().clone();
    s.new_tab = st.new_tab.get();
    s.startup = st.startup_radios.iter().position(|h| controls::is_checked(*h)).map_or(s.startup, |i| STARTUPS[i]);
    s.startup_folders = startlist::folders(st.start_list);
    s.start_folder = st.start_folder.borrow().clone();
    s.compact_menu = controls::is_checked(st.compact_menu);
    for (key, on, default) in checklist::states(st.menu_list) {
        menufilter::set_shown(&key, on, default, &mut s.compact_show, &mut s.compact_hide);
    }
    s.preview = controls::is_checked(st.preview_on);
    s.space_preview = st.preview_space.get();
    s.preview_pane = controls::is_checked(st.pane_on);
    s.preview_pane_hidden = st.pane_items.iter().zip(PaneItem::ALL).filter(|(h, _)| !controls::is_checked(**h)).map(|(_, item)| item).collect();
    s.preview_downloaded = controls::is_checked(st.downloaded);
    s.update_reminders = controls::is_checked(st.reminders);
    s.update_beta = controls::is_checked(st.beta);
    // 超出範圍的是側欄寬度（在「側欄」）或左欄比例（在「檔案瀏覽」），其他（文字大小）在「文字與語言」；顏色在上面就檢查過了
    let page = if !(SIDEBAR_MIN..=SIDEBAR_MAX).contains(&s.sidebar_width) {
        P_SIDEBAR
    } else if !(SPLIT_MIN..=SPLIT_MAX).contains(&s.split_percent) {
        P_BROWSE
    } else {
        P_TEXT
    };
    s.validate().map_err(|e| (page, e))?;
    Ok(s)
}

/// 「選色…」：Stillfeather 自己的選色視窗（見 colorpick.rs），下面列出各主題調好的重點色或背景色
fn pick_color(dlg: HWND, target: HWND, fallback: COLORREF, accent: bool) {
    let current = parse_color(window_text(target).trim()).map(|(r, g, b)| rgb(r, g, b)).unwrap_or(fallback);
    let mut presets: Vec<themes::Rgb> = Vec::new();
    for p in PRESETS.iter() {
        for dark in [false, true] {
            let c = p.colors(dark);
            let v = if accent { c.accent } else { c.background };
            if !presets.contains(&v) {
                presets.push(v);
            }
        }
    }
    let heading = if accent { tr!("重點色", "Accent color", "アクセントカラー") } else { tr!("背景色", "Background", "背景") };
    if let Some(c) = super::colorpick::pick(dlg, current, heading, &presets) {
        set_window_text(target, &color_to_hex((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8));
    }
}

/// 設定視窗關掉後要做的事
pub enum Outcome {
    /// 按了「儲存」：新設定、和 Windows 整合的選項要不要開著、背景圖與自訂圖示要怎麼處理（設定存好之後才動圖檔）
    Saved(Box<Settings>, Integration, background::Change, customicons::Changes),
    /// 在「匯入與匯出」確認要匯入
    Import(Box<Package>),
}

/// 顯示對話方塊（強制回應），先開 `page` 那個分類。取消時回傳 None。`integration` 是和 Windows 整合目前的狀態。
pub fn show(owner: HWND, current: &Settings, integration: Integration, page: usize) -> Option<Outcome> {
    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, base_w(), BASE_H);
    let fonts = Fonts {
        normal: theme::ui_font(9, percent, false, t.dpi),
        bold: theme::ui_font(9, percent, true, t.dpi),
        small: theme::ui_font(8, percent, false, t.dpi),
        heading: theme::ui_font(13, percent, true, t.dpi),
    };
    let k = |v: i32| scale(v * percent as i32 / 100, t.dpi);
    let (cw, ch) = (k(base_w()), k(BASE_H));
    // 置中在主視窗上，但不超出螢幕的工作區；依框線補足視窗大小，使內容區正好是 cw×ch
    let dlg = modal::create(owner, CLASS, tr!("設定", "Settings", "設定"), cw, ch, &work);
    if dlg == 0 {
        return None;
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);

    let mut st = Box::new(State {
        base: current.clone(),
        result: None,
        integration,
        done: false,
        page: NAV_ORDER[0],
        nav: [0; PAGES],
        brand_tabs: [0; 3],
        nav_lines: [0; 3],
        pages: Default::default(),
        size_menus: [0; 5],
        size_choice: std::cell::Cell::new(SIZE_KINDS.map(|k| k.of(current))),
        size_previews: [RECT::default(); 5],
        view_pills: [0; 8],
        columns: [0; 10],
        views_note: 0,
        segments: [0; 3],
        icon_styles: [0; 2],
        language: 0,
        language_choice: std::cell::Cell::new(current.language),
        tiles: [0; PRESETS.len()],
        custom: 0,
        custom_parts: Vec::new(),
        accent: 0,
        background: 0,
        accent_reset: 0,
        bg_reset: 0,
        sidebar: 0,
        split: 0,
        compact: 0,
        extensions: 0,
        marks: 0,
        startup_radios: [0; 3],
        start_list: 0,
        start_add: 0,
        start_current: 0,
        start_folder: Default::default(),
        start_label: 0,
        start_segments: [0; 3],
        drive_space: 0,
        sidebar_compact: 0,
        second_button: 0,
        second_note: 0,
        second_pane: Default::default(),
        second_folder: Default::default(),
        new_tab_button: 0,
        new_tab: Default::default(),
        preview_on: 0,
        preview_mode: 0,
        preview_label: 0,
        preview_note: 0,
        preview_space: std::cell::Cell::new(false),
        pane_on: 0,
        pane_items: [0; 11],
        downloaded: 0,
        default_fm: 0,
        win_e: 0,
        win_e_note: 0,
        in_use: 0,
        in_use_note: 0,
        picker: 0,
        reminders: 0,
        beta: 0,
        feedback: 0,
        feedback_send: 0,
        feedback_note: 0,
        reset: 0,
        key_tabs: [0; 5],
        key_section: 0,
        keys: 0,
        frames: Vec::new(),
        percent,
        fonts,
        brand: 0,
        logo_pick: 0,
        logo_reset: 0,
        logo_preview: RECT::default(),
        brand_name: 0,
        logo_look: std::cell::Cell::new(Look::default()),
        logo_size_text: 0,
        logo_pos_text: 0,
        logo_adjust: [0; 7],
        logo_current: if current.custom_logo { app::load_logo(current) } else { None },
        logo_choice: std::cell::RefCell::new(LogoChoice::Keep),
        backdrop_on: 0,
        backdrop_pick: 0,
        backdrop_remove: 0,
        backdrop_title: 0,
        title_blur: 0,
        title_blur_text: 0,
        opacity: 0,
        opacity_text: 0,
        blur: 0,
        blur_text: 0,
        align: [0; 9],
        backdrop_saved: background::path().is_ok_and(|p| std::path::Path::new(&p).is_file()),
        backdrop_choice: background::Change::Keep,
        icon_changes: Default::default(),
        icon_gen: 0,
        previewed_icons: std::cell::Cell::new(0),
        custom_icons: 0,
        icons_pick: 0,
        previewed_draft: std::cell::RefCell::new(None),
        previewed: std::cell::RefCell::new(None),
        backup_note: 0,
        pins_note: 0,
        imported: None,
        compact_menu: 0,
        menu_list: 0,
        menu_scan: None,
        menu_scanned: false,
    });
    let (f_normal, f_small, f_heading) = (st.fonts.normal, st.fonts.small, st.fonts.heading);
    let bar_top = ch - k(BAR_H);

    // 左邊：分類導覽
    let nav_h = k(34);
    // 依導覽的順序建立（Tab 鍵的順序也一樣）
    let mut nav_y = k(14);
    for (at, page) in NAV_ORDER.into_iter().enumerate() {
        if let Some(i) = NAV_GROUPS.iter().position(|g| *g == at) {
            st.nav_lines[i] = nav_y + k(4);
            nav_y += k(11);
        }
        let r = RECT::new(k(12), nav_y, k(nav_w()) - k(24), nav_h);
        st.nav[page] = button(dlg, NAV_FIRST + page as u16, Kind::Nav(page_glyph(page)), page_title(page), r, &st.fonts);
        nav_y += nav_h + k(3);
    }
    debug_assert!(nav_y <= bar_top, "導覽放不下：{nav_y} > {bar_top}");

    // 右邊：各分類的內容
    let x0 = k(nav_w() + MARGIN);
    let right = cw - k(MARGIN);
    let full_w = right - x0;
    let cx = x0 + k(label_w());
    let ctrl_w = right - cx;
    let row_h = k(32);
    let note_h = theme::line_height(f_small) + t.s(2);
    // 勾選方塊的文字從這裡開始（說明文字對齊它）
    let toggle_text = x0 + t.s(34);
    let heading_h = theme::line_height(f_heading) + t.s(4);
    for page in (0..PAGES).filter(|p| nav_page(*p) != P_THEME) {
        let h = label(dlg, page_title(page), RECT::new(x0, k(22), full_w, heading_h), f_heading);
        st.pages[page].push(h);
    }
    let top = k(22) + heading_h + k(18);
    // 「個人化」用分頁按鈕代替標題
    let tab_w = k(tr!(130, 150, 150));
    for (i, (cid, text)) in [(TAB_THEME, reset_name(P_THEME)), (TAB_LOGO, reset_name(P_BRAND)), (TAB_BACKGROUND, reset_name(P_BACKGROUND))].into_iter().enumerate() {
        st.brand_tabs[i] = button(dlg, cid, Kind::Segment, text, RECT::new(x0 + i as i32 * (tab_w + k(6)), k(18), tab_w, row_h), &st.fonts);
    }

    // 大小：標籤、下拉選單、右邊是說明，下面是用選到的大小畫的預覽（放得下最大的級距，切換時框的大小不變）。
    // 回傳下一列的 y
    let combo_w = k(166);
    let line_of = |size: u32| {
        let f = theme::ui_font(9, size, false, t.dpi);
        let h = theme::line_height(f);
        unsafe {
            DeleteObject(f);
        }
        h
    };
    let size_row = |st: &mut State, page: usize, kind: SizeKind, title: &str, icon: char, text: &str, preview_h: i32, y: i32| -> i32 {
        let i = kind as usize;
        let h = label(dlg, title, RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[page].push(h);
        let h = button(dlg, SIZE_MENU_FIRST + i as u16, Kind::Menu(icon), "", RECT::new(cx, y, combo_w, row_h), &st.fonts);
        controls::set_combo(h);
        st.size_menus[i] = h;
        st.pages[page].push(h);
        let nx = cx + combo_w + k(14);
        let h = note(dlg, text, RECT::new(nx, y + (row_h - note_h * 2) / 2, right - nx, note_h * 2), f_small);
        st.pages[page].push(h);
        let y = y + row_h + k(8);
        st.size_previews[i] = RECT::new(cx, y, ctrl_w, preview_h);
        y + preview_h + k(14)
    };

    // 文字與語言
    {
        let p = P_TEXT;
        let y = size_row(
            &mut st,
            p,
            SizeKind::Text,
            tr!("文字大小", "Text size", "テキストサイズ"),
            glyph::FONT_SIZE,
            tr!("檔名、側欄、分頁與視窗的文字，在檢視選單也能切換", "File names, sidebar, tabs and dialogs (also in the View menu)", "ファイル名、サイドバー、タブ、ダイアログ（表示メニューにもあります）"),
            line_of(TEXT_SIZES[3]) + t.s(18),
            top,
        );
        let h = label(dlg, tr!("介面語言", "Language", "言語"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        st.language = button(dlg, LANG_MENU, Kind::Menu(glyph::GLOBE), "", RECT::new(cx, y, combo_w, row_h), &st.fonts);
        controls::set_combo(st.language);
        st.pages[p].push(st.language);
        let nx = cx + combo_w + k(14);
        let h = note(dlg, tr!("重新開啟 Stillfeather 才會套用", "Applies after Stillfeather restarts", "Stillfeatherの再起動後に適用されます"), RECT::new(nx, y + (row_h - note_h) / 2, right - nx, note_h), f_small);
        st.pages[p].push(h);
        debug_assert!(y + row_h <= bar_top, "文字與語言放不下：{} > {bar_top}", y + row_h);
    }

    // 勾選方塊或單選項目，與它下面的說明（回傳下一列的 y）
    let option = |st: &mut State, page: usize, cid: u16, kind: Kind, text: &str, explain: Option<&str>, x: i32, y: i32| -> (HWND, i32) {
        let h = button(dlg, cid, kind, text, RECT::new(x, y, right - x, row_h), &st.fonts);
        st.pages[page].push(h);
        let mut y = y + row_h;
        if let Some(e) = explain {
            // 說明可能要兩行（英文比較長）：依實際寬度量高度
            let nx = x - x0 + toggle_text;
            let lines_h = unsafe {
                let hdc = GetDC(dlg);
                let h = theme::text_height(hdc, e, f_small, right - nx, DT_WORDBREAK);
                ReleaseDC(dlg, hdc);
                h
            }
            .max(note_h);
            let n = note(dlg, e, RECT::new(nx, y + t.s(2), right - nx, lines_h + t.s(2)), f_small);
            st.pages[page].push(n);
            y += lines_h + t.s(4);
        }
        (h, y + k(14))
    };
    let toggle = |st: &mut State, page: usize, cid: u16, text: &str, explain: Option<&str>, x: i32, y: i32| option(st, page, cid, Kind::Toggle, text, explain, x, y);
    // 名稱、文字框與範圍說明（回傳文字框與下一列的 y）
    let number = |st: &mut State, page: usize, cid: u16, name: &str, range: &str, y: i32| -> (HWND, i32) {
        let h = label(dlg, name, RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[page].push(h);
        let e = edit(dlg, cid, RECT::new(cx, y, k(96), row_h), st, page);
        st.pages[page].push(e);
        let n = note(dlg, range, RECT::new(cx + k(108), y + (row_h - note_h) / 2, right - cx - k(108), note_h), f_small);
        st.pages[page].push(n);
        (e, y + row_h + k(14))
    };

    // 主題與顏色
    {
        let p = P_THEME;
        let mut y = top;
        let seg3 = (ctrl_w - k(6) * 2) / 3;
        let h = label(dlg, tr!("深淺色", "Light or dark", "ライト／ダーク"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        for (i, (cid, text)) in [(SEG_SYSTEM, tr!("跟隨系統", "System", "システム")), (SEG_LIGHT, tr!("淺色", "Light", "ライト")), (SEG_DARK, tr!("深色", "Dark", "ダーク"))].into_iter().enumerate() {
            let h = button(dlg, cid, Kind::Segment, text, RECT::new(cx + i as i32 * (seg3 + k(6)), y, seg3, row_h), &st.fonts);
            st.segments[i] = h;
            st.pages[p].push(h);
        }
        y += row_h + k(10);
        let h = label(dlg, tr!("主題", "Theme", "テーマ"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        // 主題選項：四個一列，上面是小視窗預覽、下面是名稱
        let gap = k(8);
        let cols = THEME_COLUMNS as i32;
        let tile_w = (ctrl_w - gap * (cols - 1)) / cols;
        let tile_h = k(66).max(theme::line_height(f_normal) + k(46));
        for (i, preset) in PRESETS.iter().enumerate() {
            let (row, col) = ((i / THEME_COLUMNS) as i32, (i % THEME_COLUMNS) as i32);
            let r = RECT::new(cx + col * (tile_w + gap), y + row * (tile_h + gap), tile_w, tile_h);
            let h = button(dlg, THEME_FIRST + i as u16, Kind::Swatch, preset.name(), r, &st.fonts);
            st.tiles[i] = h;
            st.pages[p].push(h);
        }
        let rows = PRESETS.len().div_ceil(THEME_COLUMNS) as i32;
        y += rows * tile_h + (rows - 1) * gap + k(6);
        let h = note(dlg, tr!("每個主題都有調好的淺色與深色，跟著上面的深淺色切換。", "Each theme has tuned light and dark colors that follow the setting above.", "各テーマのライト／ダークは、上の設定に合わせて切り替わります。"), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
        y += note_h + k(10);
        let h = label(dlg, tr!("圖示樣式", "Icon style", "アイコンのスタイル"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        for (i, (cid, text)) in [(ICONS_SIMPLE, tr!("簡約", "Minimal", "ミニマル")), (ICONS_WINDOWS, tr!("Windows 預設", "Windows default", "Windowsの既定"))].into_iter().enumerate() {
            let h = button(dlg, cid, Kind::Segment, text, RECT::new(cx + i as i32 * (seg3 + k(6)), y, seg3, row_h), &st.fonts);
            st.icon_styles[i] = h;
            st.pages[p].push(h);
        }
        y += row_h + k(4);
        let two = seg3 * 2 + k(6);
        st.custom_icons = button(dlg, T_CUSTOM_ICONS, Kind::Toggle, tr!("自訂圖示", "Custom icons", "カスタムアイコン"), RECT::new(cx, y, two, row_h), &st.fonts);
        st.icons_pick = button(dlg, ICONS_PICK, Kind::Text, tr!("選擇圖示…", "Choose icons…", "アイコンを選択…"), RECT::new(cx + two + k(6), y, seg3, row_h), &st.fonts);
        st.pages[p].extend([st.custom_icons, st.icons_pick]);
        y += row_h + k(4);
        let h = note(dlg, tr!("側欄、分頁和「本機」頁的圖示，沒換的用上面的樣式。", "Sidebar, tabs and This PC. Unchanged icons use the style above.", "サイドバー、タブ、PCで使います。変更しないアイコンは上のスタイルです。"), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
        y += note_h + k(8);
        let (h, mut y) = toggle(
            &mut st,
            p,
            T_CUSTOM,
            tr!("自訂顏色（進階）", "Custom colors (advanced)", "カスタムカラー（高度な設定）"),
            Some(tr!("取代主題的重點色或背景色。背景色也決定深淺，太接近中間亮度時文字會不好讀。", "Replaces the theme's accent or background. The background also decides light or dark; mid-brightness colors make text hard to read.", "テーマのアクセントカラーまたは背景を置き換えます。背景はライト／ダークも決定します。中程度の明るさの色では、文字が読みにくくなります。")),
            x0,
            y,
        );
        st.custom = h;
        let pick_w = k(96);
        let reset_w = k(72);
        let edit_w = (ctrl_w - pick_w - reset_w - k(20)).min(k(180));
        let reset_x = cx + edit_w + k(10) + pick_w + k(10);
        let h = label(dlg, tr!("重點色", "Accent color", "アクセントカラー"), RECT::new(x0 + t.s(34), y, k(label_w()) - k(8) - t.s(34), row_h), f_normal);
        st.pages[p].push(h);
        st.accent = edit(dlg, ACCENT_EDIT, RECT::new(cx, y, edit_w, row_h), &mut st, p);
        st.pages[p].push(st.accent);
        let pick = button(dlg, ACCENT_PICK, Kind::Text, tr!("選色…", "Pick…", "選択…"), RECT::new(cx + edit_w + k(10), y, pick_w, row_h), &st.fonts);
        st.pages[p].push(pick);
        st.custom_parts.extend([st.accent, pick]);
        st.accent_reset = button(dlg, ACCENT_RESET, Kind::Text, tr!("重設", "Reset", "リセット"), RECT::new(reset_x, y, reset_w, row_h), &st.fonts);
        st.pages[p].push(st.accent_reset);
        y += row_h + k(10);
        let h = label(dlg, tr!("背景色", "Background", "背景"), RECT::new(x0 + t.s(34), y, k(label_w()) - k(8) - t.s(34), row_h), f_normal);
        st.pages[p].push(h);
        st.background = edit(dlg, BG_EDIT, RECT::new(cx, y, edit_w, row_h), &mut st, p);
        st.pages[p].push(st.background);
        let pick = button(dlg, BG_PICK, Kind::Text, tr!("選色…", "Pick…", "選択…"), RECT::new(cx + edit_w + k(10), y, pick_w, row_h), &st.fonts);
        st.pages[p].push(pick);
        st.custom_parts.extend([st.background, pick]);
        st.bg_reset = button(dlg, BG_RESET, Kind::Text, tr!("重設", "Reset", "リセット"), RECT::new(reset_x, y, reset_w, row_h), &st.fonts);
        st.pages[p].push(st.bg_reset);
        y += row_h + k(4);
        let h = note(dlg, tr!("留白（或按「重設」）使用主題的顏色；格式為 #RRGGBB。", "Leave blank (or press Reset) to use the theme's color. Format: #RRGGBB", "空欄（または「リセット」）でテーマの色になります。形式：#RRGGBB"), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
        debug_assert!(y + note_h <= bar_top, "個人化放不下：{} > {bar_top}", y + note_h);
    }

    // 側欄圖示
    {
        let p = P_BRAND;
        let y = top;
        let (h, y) = toggle(
            &mut st,
            p,
            T_BRAND,
            tr!("在側欄上方顯示圖示與名稱", "Show the logo and name at the top of the sidebar", "サイドバーの上部にロゴと名前を表示する"),
            Some(tr!(
                "關掉時資料夾樹往上移、補滿上面的空白，說明按鈕改放在右上角（也可以按 F1）。",
                "When off, the folder tree moves up and Help moves to the top right (F1 works too).",
                "オフにするとフォルダーツリーが上に移動し、ヘルプは右上に移動します（F1も使えます）。"
            )),
            x0,
            y,
        );
        st.brand = h;
        // 只拿掉名稱：屬於上面那一項，縮排在它下面（同「攔截 Win+E」）
        let ix = x0 + k(28);
        st.brand_name = button(
            dlg,
            T_BRAND_NAME,
            Kind::Toggle,
            tr!("顯示「Stillfeather」字樣（關掉時圖片可以用整個寬度）", "Show the “Stillfeather” name (when off, a picture can be wider)", "「Stillfeather」の名前を表示する（オフのときは画像をより幅広く表示できます）"),
            RECT::new(ix, y - k(8), right - ix, row_h),
            &st.fonts,
        );
        st.pages[p].push(st.brand_name);
        let y = y - k(8) + row_h + k(12);
        let h = label(dlg, tr!("圖示", "Logo", "ロゴ"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let preview_h = k(72);
        st.logo_preview = RECT::new(cx, y, ctrl_w.min(k(340)), preview_h);
        let mut y = y + preview_h + k(10);
        let pick_w = k(tr!(132, 150, 150));
        st.logo_pick = button(dlg, LOGO_PICK, Kind::Text, tr!("換成圖片…", "Use a picture…", "画像を使う…"), RECT::new(cx, y, pick_w, row_h), &st.fonts);
        st.pages[p].push(st.logo_pick);
        st.logo_reset = button(dlg, LOGO_RESET, Kind::Text, tr!("用原本的圖示", "Use the original logo", "元のロゴを使う"), RECT::new(cx + pick_w + k(10), y, k(tr!(132, 170, 170)), row_h), &st.fonts);
        st.pages[p].push(st.logo_reset);
        y += row_h + k(10);
        // 大小：−、＋ 與目前的百分比，右邊是「重設大小與位置」；位置：四個箭頭與目前的偏移
        let sq = row_h;
        let step = sq + k(6);
        let h = label(dlg, tr!("大小", "Size", "サイズ"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let controls_for = [
            (LOGO_SMALLER, glyph::REMOVE, tr!("縮小", "Smaller", "小さくする")),
            (LOGO_BIGGER, glyph::ADD, tr!("放大", "Bigger", "大きく")),
            (LOGO_LEFT, glyph::BACK, tr!("往左移", "Move left", "左へ移動")),
            (LOGO_RIGHT, glyph::FORWARD, tr!("往右移", "Move right", "右へ移動")),
            (LOGO_UP, glyph::UP, tr!("往上移", "Move up", "上へ移動")),
            (LOGO_DOWN, glyph::DOWN, tr!("往下移", "Move down", "下へ移動")),
        ];
        for (i, (cid, g, text)) in controls_for.into_iter().enumerate() {
            let (row_y, col) = if i < 2 { (y, i as i32) } else { (y + row_h + k(8), i as i32 - 2) };
            let b = button(dlg, cid, Kind::Round(g), text, RECT::new(cx + col * step, row_y, sq, sq), &st.fonts);
            st.logo_adjust[i] = b;
            st.pages[p].push(b);
        }
        st.logo_size_text = label(dlg, "100%", RECT::new(cx + 2 * step + k(4), y, k(64), row_h), f_normal);
        st.pages[p].push(st.logo_size_text);
        let fit_w = k(tr!(150, 176, 176));
        st.logo_adjust[6] = button(dlg, LOGO_FIT_RESET, Kind::Text, tr!("重設大小與位置", "Reset size & position", "サイズと位置をリセット"), RECT::new(right - fit_w, y, fit_w, row_h), &st.fonts);
        st.pages[p].push(st.logo_adjust[6]);
        y += row_h + k(8);
        let h = label(dlg, tr!("位置", "Position", "位置"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let px = cx + 4 * step + k(4);
        st.logo_pos_text = label(dlg, "", RECT::new(px, y, right - px, row_h), f_normal);
        st.pages[p].push(st.logo_pos_text);
        y += row_h + k(10);
        let text = tr!(
            "可以用 PNG、JPG、BMP、GIF、ICO 等圖片，透明背景的 PNG 最好看；會縮小後另外存一份，原本的檔案搬走也沒關係。主視窗會立刻顯示效果，按「儲存」才保留。",
            "PNG, JPG, BMP, GIF, ICO and other pictures work; a PNG with a transparent background looks best. A resized copy is stored, so moving the original is fine. The main window shows changes right away; Save keeps them.",
            "PNG、JPG、BMP、GIF、ICOなどの画像が使えます。背景が透明なPNGが最もきれいに表示されます。サイズを変更したコピーが保存されるため、元のファイルを移動しても問題ありません。変更はメインウィンドウにすぐ表示され、「保存」を押すと保持されます。"
        );
        let lines_h = unsafe {
            let hdc = GetDC(dlg);
            let h = theme::text_height(hdc, text, f_small, ctrl_w, DT_WORDBREAK);
            ReleaseDC(dlg, hdc);
            h
        }
        .max(note_h);
        let n = note(dlg, text, RECT::new(cx, y, ctrl_w, lines_h + t.s(2)), f_small);
        st.pages[p].push(n);
    }

    // 背景
    {
        let p = P_BACKGROUND;
        let (h, y) = toggle(
            &mut st,
            p,
            T_BACKDROP,
            tr!("使用背景圖", "Use a background picture", "背景画像を使う"),
            Some(tr!(
                "鋪在主視窗與開啟、儲存檔案的視窗後面，淺色與深色共用同一張。\n開啟後會比較耗效能（多用一些記憶體和處理器），視窗越大越明顯；覺得變慢時可以關掉。",
                "Shown behind the main window and the open/save windows, in both light and dark.\nUses more memory and CPU, especially in large windows. Turn it off if things feel slow.",
                "メインウィンドウと、ファイルを開く・保存するウィンドウの背景に表示します。ライトとダークで共通です。\nメモリとCPUの使用量が増えます（ウィンドウが大きいほど増えます）。動作が遅く感じるときはオフにしてください。"
            )),
            x0,
            top,
        );
        st.backdrop_on = h;
        let name = |st: &mut State, text: &str, y: i32| {
            let h = label(dlg, text, RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
            st.pages[p].push(h);
        };
        let mut y = y;
        name(&mut st, tr!("圖片", "Picture", "画像"), y);
        let pick_w = k(tr!(132, 150, 150));
        st.backdrop_pick = button(dlg, BACKDROP_PICK, Kind::Text, tr!("換成圖片…", "Use a picture…", "画像を使う…"), RECT::new(cx, y, pick_w, row_h), &st.fonts);
        st.pages[p].push(st.backdrop_pick);
        st.backdrop_remove = button(dlg, BACKDROP_REMOVE, Kind::Text, tr!("移除圖片", "Remove picture", "画像を削除"), RECT::new(cx + pick_w + k(10), y, k(tr!(110, 150, 130)), row_h), &st.fonts);
        st.pages[p].push(st.backdrop_remove);
        y += row_h + k(10);
        // 拉桿右邊是目前的數字，下面一行說明
        let value_w = k(72);
        let bar = |st: &mut State, cid: u16, text: &str, explain: &str, (min, max): (u32, u32), y: &mut i32| {
            name(st, text, *y);
            let h = slider::create(dlg, cid, text, RECT::new(cx, *y, ctrl_w - value_w - k(10), row_h), min, max);
            let v = label(dlg, "", RECT::new(right - value_w, *y, value_w, row_h), f_normal);
            let n = note(dlg, explain, RECT::new(cx, *y + row_h + k(2), ctrl_w, note_h), f_small);
            st.pages[p].extend([h, v, n]);
            *y += row_h + note_h + k(12);
            (h, v)
        };
        (st.opacity, st.opacity_text) = bar(
            &mut st,
            OPACITY_BAR,
            tr!("不透明度", "Opacity", "不透明度"),
            tr!("介面蓋在圖片上的程度，越低圖片越明顯", "How much the interface covers the picture; lower shows more of it", "画面が画像を覆う度合い。低いほど画像がはっきり見えます"),
            (backdrop::OPACITY_MIN, backdrop::OPACITY_MAX),
            &mut y,
        );
        (st.blur, st.blur_text) = bar(
            &mut st,
            BLUR_BAR,
            tr!("模糊", "Blur", "ぼかし"),
            tr!("圖片太花、文字不好讀時調高", "Raise it if a busy picture makes text hard to read", "画像が細かくて文字が読みにくいときに上げてください"),
            (0, backdrop::BLUR_MAX),
            &mut y,
        );
        let (h, next) = toggle(
            &mut st,
            p,
            T_BACKDROP_TITLE,
            tr!("標題列配合背景圖", "Match the title bar to the picture", "タイトルバーを背景画像に合わせる"),
            Some(tr!(
                "圖片一路鋪到視窗最上面，最小化、關閉那一行也看得到。",
                "Extends the picture to the very top of the window, behind the minimize and close buttons.",
                "最小化や閉じるボタンの行まで、画像をウィンドウの一番上まで表示します。"
            )),
            x0,
            y,
        );
        st.backdrop_title = h;
        y = next - k(4);
        (st.title_blur, st.title_blur_text) = bar(
            &mut st,
            TITLE_BLUR_BAR,
            tr!("標題列模糊", "Title bar blur", "タイトルバーのぼかし"),
            tr!("只影響標題列；拉到最左邊就和背景相同", "Only affects the title bar; far left keeps it the same as the picture", "タイトルバーだけに効きます。左端にすると背景と同じになります"),
            (0, backdrop::BLUR_MAX + 1),
            &mut y,
        );
        // 九宮格：圖片和視窗的比例不同時保留哪一部分
        name(&mut st, tr!("對齊", "Alignment", "配置"), y);
        let names = [
            tr!("左上", "Top left", "左上"),
            tr!("上", "Top", "上"),
            tr!("右上", "Top right", "右上"),
            tr!("左", "Left", "左"),
            tr!("正中", "Center", "中央"),
            tr!("右", "Right", "右"),
            tr!("左下", "Bottom left", "左下"),
            tr!("下", "Bottom", "下"),
            tr!("右下", "Bottom right", "右下"),
        ];
        let step = row_h + k(4);
        for (i, text) in names.into_iter().enumerate() {
            let r = RECT::new(cx + (i as i32 % 3) * step, y + (i as i32 / 3) * step, row_h, row_h);
            st.align[i] = button(dlg, ALIGN_FIRST + i as u16, Kind::Place, text, r, &st.fonts);
            st.pages[p].push(st.align[i]);
        }
        let nx = cx + 3 * step + k(12);
        let h = note(
            dlg,
            tr!(
                "圖片會等比放大到填滿視窗，這裡選多出來時保留哪一部分。\n\n圖片會縮小後另外存一份，原本的檔案搬走也沒關係；GIF 只用第一格。",
                "The picture is scaled to fill the window; choose which part to keep when some is cut off.\n\nA resized copy is stored, so moving the original is fine. Only the first frame of a GIF is used.",
                "画像はウィンドウ全体に合わせて拡大されます。はみ出すときに残す部分を選んでください。\n\nサイズを変更したコピーが保存されるため、元のファイルを移動しても問題ありません。GIFは最初のフレームだけを使います。"
            ),
            RECT::new(nx, y, right - nx, bar_top - k(8) - y),
            f_small,
        );
        st.pages[p].push(h);
        debug_assert!(y + 3 * step <= bar_top, "背景放不下：{} > {bar_top}", y + 3 * step);
    }

    // 檔案瀏覽
    {
        let p = P_BROWSE;
        let y = top;
        let (h, y) = toggle(&mut st, p, T_COMPACT, tr!("緊湊清單", "Compact list", "コンパクトリスト"), Some(tr!("列高較矮，一次看得到更多項目。", "Shorter rows, so more items fit on screen.", "行の高さが低くなり、画面により多くの項目が表示されます。")), x0, y);
        st.compact = h;
        // 兩個開關排在同一列（這一頁放不下再多一列）
        let half = full_w / 2;
        st.extensions = button(dlg, T_EXT, Kind::Toggle, tr!("顯示副檔名", "Show file extensions", "ファイルの拡張子を表示"), RECT::new(x0, y, half - k(8), row_h), &st.fonts);
        st.marks = button(dlg, T_MARKS, Kind::Toggle, tr!("顯示加密等圖示標記", "Lock & sync marks", "暗号化などのアイコンマークを表示"), RECT::new(x0 + half, y, full_w - half, row_h), &st.fonts);
        st.pages[p].extend([st.extensions, st.marks]);
        let y = y + row_h + k(14);
        let (h, y) = number(&mut st, p, SPLIT_EDIT, tr!("雙欄模式的左欄比例", "Left pane in dual view", "2ペイン表示での左ペインの割合"), &format!("{SPLIT_MIN}–{SPLIT_MAX} %"), y);
        st.split = h;
        // 打開雙欄時第二欄的位置，下面一行寫選了什麼（指定資料夾時是路徑）
        let h = label(dlg, tr!("雙欄第二欄的位置", "Second pane opens", "2 つ目のペインを開く位置"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        st.second_button = button(dlg, SECOND_PANE, Kind::Menu(glyph::FOLDER), "", RECT::new(cx, y, k(220).min(ctrl_w), row_h), &st.fonts);
        controls::set_combo(st.second_button);
        st.pages[p].push(st.second_button);
        let mut y = y + row_h + k(4);
        st.second_note = static_text(dlg, "", RECT::new(cx, y, ctrl_w, note_h + t.s(2)), f_small, NOTE_ID, SS_CENTERIMAGE | SS_PATHELLIPSIS);
        st.pages[p].push(st.second_note);
        y += note_h + k(12);
        let wrapped = |text: &str, w: i32| unsafe {
            let hdc = GetDC(dlg);
            let h = theme::text_height(hdc, text, f_small, w, DT_WORDBREAK);
            ReleaseDC(dlg, hdc);
            h
        }
        .max(note_h);
        // 狀態列右下角的檢視按鈕：點一下加入或拿掉
        let h = label(dlg, tr!("狀態列的檢視按鈕", "Status bar views", "ステータスバーの表示ボタン"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let pill_w = (ctrl_w - k(6) * 3) / 4;
        for (i, mode) in view::ALL.into_iter().enumerate() {
            let r = RECT::new(cx + (i % 4) as i32 * (pill_w + k(6)), y + (i / 4) as i32 * (row_h + k(6)), pill_w, row_h);
            st.view_pills[i] = button(dlg, VIEW_PILL_FIRST + i as u16, Kind::Segment, view_pill_text(mode), r, &st.fonts);
            // 可以選好幾個：螢幕閱讀器當核取方塊念，不是單選
            super::access::set_role(st.view_pills[i], super::access::ROLE_CHECKBUTTON);
            st.pages[p].push(st.view_pills[i]);
        }
        y += 2 * row_h + k(6) + k(4);
        let h = wrapped(&trf!("放在視窗右下角，最多 {} 個；都不勾就不顯示。", "Shown at the bottom right, up to {}. Leave all off to hide them.", "右下に最大 {} 個まで表示されます。すべてオフにすると非表示になります。", STATUS_VIEWS_MAX), ctrl_w);
        st.views_note = note(dlg, "", RECT::new(cx, y, ctrl_w, h + t.s(2)), f_small);
        st.pages[p].push(st.views_note);
        y += h + k(12);
        let y = size_row(
            &mut st,
            p,
            SizeKind::Icon,
            tr!("工具列圖示大小", "Toolbar icon size", "ツールバーのアイコンサイズ"),
            glyph::VIEW_MEDIUM,
            tr!("檔案清單上方那一排按鈕；視窗太窄時會自動縮小一點", "Buttons above the file list; a bit smaller in narrow windows", "ファイル一覧の上にあるボタンです。ウィンドウが狭い場合は少し小さくなります"),
            scale(34 * ICON_SIZES[3] as i32 / 100, t.dpi) + k(12),
            y,
        );
        debug_assert!(y - k(14) <= bar_top, "檔案瀏覽放不下：{y} > {bar_top}");
    }

    // 側欄
    {
        let p = P_SIDEBAR;
        let (h, y) = toggle(&mut st, p, T_DRIVE_SPACE, tr!("側欄顯示磁碟容量", "Show drive space in the sidebar", "サイドバーにドライブ容量を表示"), Some(tr!("磁碟名稱下面的用量條和剩餘空間。關掉時只列出名稱。", "The usage bar and free space under each drive. When off, only the names are listed.", "各ドライブの下の使用量バーと空き容量です。オフの場合、名前のみが一覧表示されます。")), x0, top);
        st.drive_space = h;
        let (h, y) = toggle(&mut st, p, T_SIDEBAR_COMPACT, tr!("側欄緊湊排列", "Compact sidebar", "コンパクトなサイドバー"), Some(tr!("列高較矮，一次看得到更多項目；展開箭頭貼著圖示、每一層只縮排一點。", "Shorter rows, so more items fit; arrows sit next to the icons and each level indents less.", "行の高さを抑えて、より多くの項目を表示します。矢印はアイコンのすぐ横に配置され、各階層のインデントも小さくなります。")), x0, y);
        st.sidebar_compact = h;
        let (h, y) = number(&mut st, p, SIDEBAR_EDIT, tr!("側欄寬度", "Sidebar width", "サイドバーの幅"), &trf!("{SIDEBAR_MIN}–{SIDEBAR_MAX} 像素", "{SIDEBAR_MIN}–{SIDEBAR_MAX} pixels", "{SIDEBAR_MIN}–{SIDEBAR_MAX} ピクセル"), y);
        st.sidebar = h;
        let sample_h = |px: i32| scale(px * RAIL_SIZES[3] as i32 / 100, t.dpi) + k(12);
        let y = size_row(&mut st, p, SizeKind::Tree, tr!("側欄圖示大小", "Sidebar icon size", "サイドバーのアイコンサイズ"), glyph::SIDEBAR, tr!("側欄展開時的圖示；放大時列高跟著加高", "Icons in the open sidebar; rows grow to fit", "サイドバーを開いているときのアイコン。大きくすると行も高くなります"), sample_h(super::icons::TREE_SLOT), y);
        let toggle_key = app::app_opt().and_then(|a| a.keymap.combos(feather_core::keymap::Cmd::ToggleSidebar).first().map(|c| c.label()));
        let rail_note = match toggle_key {
            Some(key) => trf!("按側欄右緣的小箭頭或 {}，把側欄收合成圖示", "The arrow on the sidebar's edge or {} collapses it to icons", "サイドバーの端の矢印または {} で、サイドバーをアイコン表示に折りたたみます", key),
            None => tr!("按側欄右緣的小箭頭，把側欄收合成圖示", "The arrow on the sidebar's edge collapses it to icons", "サイドバーの端の矢印で、サイドバーをアイコン表示に折りたたみます").to_string(),
        };
        let y = size_row(&mut st, p, SizeKind::Rail, tr!("收合側欄圖示大小", "Collapsed icon size", "折りたたみ時のアイコンサイズ"), glyph::SIDEBAR, &rail_note, sample_h(28), y);
        debug_assert!(y - k(14) <= bar_top, "側欄放不下：{y} > {bar_top}");
    }

    // 起始畫面：開啟時要開什麼（三選一），起始資料夾放在第一個選項底下
    {
        let p = P_STARTUP;
        // 選項底下的內容對齊選項的文字
        let indent = toggle_text;
        let sub_w = right - indent;
        // 「+」、Ctrl+T 開的新分頁
        let h = label(dlg, tr!("新分頁開啟", "New tabs open", "新しいタブを開くとき"), RECT::new(x0, top, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        st.new_tab_button = button(dlg, NEW_TAB, Kind::Menu(glyph::ADD), "", RECT::new(cx, top, k(220).min(ctrl_w), row_h), &st.fonts);
        controls::set_combo(st.new_tab_button);
        st.pages[p].push(st.new_tab_button);
        let y = top + row_h + k(14);
        let (h, mut y) = option(&mut st, p, STARTUP_FIRST, Kind::Radio, tr!("開啟起始資料夾", "Open the start folder", "起動時のフォルダーを開く"), None, x0, y);
        st.startup_radios[0] = h;
        y -= k(10);
        let seg3 = (sub_w - k(6) * 2) / 3;
        for (i, (cid, text)) in [(T_START_RESET, tr!("使用者資料夾", "User folder", "ユーザーフォルダー")), (T_START_DRIVES, paths::drives_page_title()), (T_START_PICK, tr!("其他資料夾…", "Other folder…", "その他のフォルダー…"))].into_iter().enumerate() {
            st.start_segments[i] = button(dlg, cid, Kind::Segment, text, RECT::new(indent + i as i32 * (seg3 + k(6)), y, seg3, row_h), &st.fonts);
            st.pages[p].push(st.start_segments[i]);
        }
        y += row_h + k(4);
        st.start_label = static_text(dlg, "", RECT::new(indent, y, sub_w, note_h + t.s(2)), f_small, NOTE_ID, SS_CENTERIMAGE | SS_PATHELLIPSIS);
        st.pages[p].push(st.start_label);
        y += note_h + k(2);
        let text = tr!("按 Win+E 時也開這個資料夾。資料夾不見了時改開使用者資料夾。", "Win+E opens it too. If the folder is gone, your user folder is opened instead.", "Win+Eでもこのフォルダーが開きます。フォルダーがなくなっている場合は、代わりにユーザーフォルダーが開きます。");
        let lines_h = unsafe {
            let hdc = GetDC(dlg);
            let h = theme::text_height(hdc, text, f_small, sub_w, DT_WORDBREAK);
            ReleaseDC(dlg, hdc);
            h
        }
        .max(note_h);
        let n = note(dlg, text, RECT::new(indent, y, sub_w, lines_h + t.s(2)), f_small);
        st.pages[p].push(n);
        y += lines_h + k(14);
        let (h, y) = option(&mut st, p, STARTUP_FIRST + 1, Kind::Radio, tr!("繼續上次的分頁", "Continue where you left off", "前回開いていたタブから続ける"), Some(tr!("把上次開著的分頁開回來。", "Reopens the tabs that were open last time.", "前回開いていたタブを再度開きます。")), x0, y);
        st.startup_radios[1] = h;
        let (h, mut y) = option(&mut st, p, STARTUP_FIRST + 2, Kind::Radio, tr!("開啟指定的資料夾", "Open specific folders", "指定したフォルダーを開く"), None, x0, y);
        st.startup_radios[2] = h;
        y -= k(10);
        // 清單盡量高一點，下面留一列給按鈕
        let buttons_h = k(10) + row_h;
        let list_h = (bar_top - k(12) - buttons_h - y).clamp(k(96), k(46) * 4 + k(8));
        let fonts = startlist::Fonts { normal: f_normal, small: f_small };
        st.start_list = startlist::create(dlg, START_LIST, RECT::new(indent, y, sub_w, list_h), fonts, percent);
        st.pages[p].push(st.start_list);
        y += list_h + k(10);
        let add_w = k(160);
        st.start_add = button(dlg, START_ADD, Kind::Pill(glyph::ADD), tr!("新增資料夾…", "Add folder…", "フォルダーを追加…"), RECT::new(indent, y, add_w, row_h), &st.fonts);
        st.pages[p].push(st.start_add);
        st.start_current = button(dlg, START_CURRENT, Kind::Text, tr!("使用目前開啟的分頁", "Use open tabs", "開いているタブを使う"), RECT::new(indent + add_w + k(8), y, k(180), row_h), &st.fonts);
        st.pages[p].push(st.start_current);
        debug_assert!(y + row_h <= bar_top, "起始畫面放不下：{} > {bar_top}", y + row_h);
    }

    // 清單欄位
    {
        let p = P_COLUMNS;
        let y = top;
        let text = tr!("詳細資料檢視要顯示哪些欄；名稱欄一定會顯示。", "Columns shown in Details view. Name is always shown.", "詳細表示で表示する列です。名前は常に表示されます。");
        let h = note(dlg, text, RECT::new(x0, y, full_w, note_h + t.s(2)), f_small);
        st.pages[p].push(h);
        let mut y = y + note_h + k(14);
        let col_w = (full_w - k(16)) / 2;
        for (i, col) in OPTIONAL_COLUMNS.into_iter().enumerate() {
            let x = x0 + (i % 2) as i32 * (col_w + k(16));
            let h = button(dlg, COLUMN_FIRST + i as u16, Kind::Toggle, column_label(col), RECT::new(x, y, col_w, row_h), &st.fonts);
            st.columns[i] = h;
            st.pages[p].push(h);
            if i % 2 == 1 {
                y += row_h + k(8);
            }
        }
        y += k(8);
        let text = tr!(
            "拍攝日期、尺寸、長度只在相片和影片資料夾顯示，所在位置只在搜尋結果顯示，狀態、到期只在清單裡有設了的項目時顯示。寬度不夠時，放不下的欄會先收起來。欄寬可以在清單上拖欄位之間的分隔線調整。",
            "Date taken, Dimensions and Length appear only in photo and video folders, Location only in search results, and Status and Due only when items in the list have them. In narrow windows, columns that don't fit are left out. Drag the lines between column headers to resize them.",
            "撮影日時、大きさ、長さは写真とビデオのフォルダーでのみ、場所は検索結果でのみ、状態と期限は設定済みの項目が一覧にある場合にのみ表示されます。ウィンドウが狭い場合、収まらない列は表示されません。列見出しの間の線をドラッグすると列幅を変更できます。"
        );
        let lines_h = unsafe {
            let hdc = GetDC(dlg);
            let h = theme::text_height(hdc, text, f_small, full_w, DT_WORDBREAK);
            ReleaseDC(dlg, hdc);
            h
        }
        .max(note_h);
        let n = note(dlg, text, RECT::new(x0, y, full_w, lines_h + t.s(2)), f_small);
        st.pages[p].push(n);
        debug_assert!(y + lines_h <= bar_top, "清單欄位放不下：{} > {bar_top}", y + lines_h);
    }

    // 預覽
    {
        let p = P_PREVIEW;
        let y = top;
        let (h, y) = toggle(
            &mut st,
            p,
            T_PREVIEW,
            tr!("啟用快速預覽", "Quick preview", "クイックプレビュー"),
            Some(tr!(
                "不必開啟檔案，就能看圖片、影片、PDF、文字與程式碼的內容。關閉後仍可從右鍵選單的「快速預覽」開啟。",
                "See images, videos, PDFs, text and code without opening them. When off, you can still use “Quick preview” in the right-click menu.",
                "画像、動画、PDF、テキスト、コードを開かずに確認できます。オフの場合でも、右クリックメニューの「クイックプレビュー」は使えます。"
            )),
            x0,
            y,
        );
        st.preview_on = h;
        // 預覽方式：縮排在總開關底下的下拉選單
        let indent = t.s(34);
        st.preview_label = label(dlg, tr!("預覽方式", "Preview mode", "プレビューモード"), RECT::new(x0 + indent, y, k(label_w()) - k(8) - indent, row_h), f_normal);
        st.pages[p].push(st.preview_label);
        st.preview_mode = button(dlg, PREVIEW_MODE, Kind::Menu(glyph::PREVIEW), "", RECT::new(cx, y, k(220).min(ctrl_w), row_h), &st.fonts);
        controls::set_combo(st.preview_mode);
        st.pages[p].push(st.preview_mode);
        let y = y + row_h + k(6);
        // 說明可能要兩行（英文比較長）
        st.preview_note = note(dlg, "", RECT::new(cx, y, ctrl_w, note_h * 2 + t.s(4)), f_small);
        st.pages[p].push(st.preview_note);
        // 右側的預覽窗格：開關，下面勾選裡面要顯示什麼
        let y = y + note_h * 2 + t.s(4) + k(14);
        let pane_key = app::app_opt().and_then(|a| a.keymap.combos(feather_core::keymap::Cmd::PreviewPane).first().map(|c| c.label()));
        let text = match pane_key {
            Some(key) => trf!("顯示預覽窗格（{}）", "Show the preview pane ({})", "プレビューウィンドウを表示する（{}）", key),
            None => tr!("顯示預覽窗格", "Show the preview pane", "プレビューウィンドウを表示する").to_string(),
        };
        let explain = tr!(
            "在清單右邊固定顯示選取項目的內容和資訊，拖它左邊的分隔線調整寬度。",
            "Shows the selected item and its details beside the list. Drag its left edge to resize it.",
            "選択した項目とその詳細を一覧の横に表示します。左端をドラッグしてサイズを変更できます。"
        );
        let (h, y) = toggle(&mut st, p, T_PANE, &text, Some(explain), x0, y);
        st.pane_on = h;
        let y = y - k(8);
        let h = label(dlg, tr!("窗格裡顯示", "Shown in the pane", "ウィンドウ内に表示"), RECT::new(x0 + indent, y, right - x0 - indent, row_h), f_normal);
        st.pages[p].push(h);
        let y = y + row_h;
        // 十一個項目排三欄，下面的開關和說明（英文兩行）才放得下
        let col_w = (right - x0 - indent - k(12) * 2) / 3;
        let item_h = k(28);
        for (i, item) in PaneItem::ALL.into_iter().enumerate() {
            let x = x0 + indent + (i % 3) as i32 * (col_w + k(12));
            let row_y = y + (i / 3) as i32 * item_h;
            let h = button(dlg, PANE_ITEM_FIRST + i as u16, Kind::Toggle, pane_item_label(item), RECT::new(x, row_y, col_w, item_h), &st.fonts);
            st.pane_items[i] = h;
            st.pages[p].push(h);
        }
        let y = y + PaneItem::ALL.len().div_ceil(3) as i32 * item_h + k(8);
        let explain = tr!(
            "PDF、Office 文件照原本的版面顯示。沒勾時和檔案總管一樣，只給簡易預覽。",
            "Shows PDFs and Office files with their real layout. When off, they get the simple preview, as in File Explorer.",
            "PDFやOfficeファイルを元のレイアウトで表示します。オフの場合は、エクスプローラーと同じく簡易プレビューになります。"
        );
        let (h, bottom) = toggle(&mut st, p, T_DOWNLOADED, tr!("網路下載的檔案也用完整預覽", "Full preview for downloaded files", "ダウンロードしたファイルも完全なプレビューで表示"), Some(explain), x0 + indent, y);
        st.downloaded = h;
        debug_assert!(bottom - k(14) <= bar_top, "預覽放不下：{bottom} > {bar_top}");
    }

    // Windows 整合
    {
        let p = P_WINDOWS;
        let y = top;
        let (h, y) = toggle(&mut st, p, T_DEFAULT_FM, tr!("設為預設檔案總管（Win+E 與開啟資料夾）", "Set as default file manager (Win+E and opening folders)", "既定のファイルマネージャーに設定する（Win+Eとフォルダーを開く操作）"), None, x0, y);
        st.default_fm = h;
        // 攔截 Win+E：屬於「設為預設檔案總管」，放在它下面、縮排；沒有勾選時停用並說明原因
        let ix = x0 + k(28);
        let h = button(dlg, T_WIN_E, Kind::Toggle, tr!("攔截 Win+E 按鍵，改開 Stillfeather", "Intercept Win+E and open Stillfeather", "Win+Eを横取りしてStillfeatherを開く"), RECT::new(ix, y - k(8), right - ix, row_h), &st.fonts);
        st.win_e = h;
        st.pages[p].push(h);
        let nx = ix + t.s(34);
        st.win_e_note = note(dlg, "", RECT::new(nx, y - k(8) + row_h + t.s(2), right - nx, note_h * 2), f_small);
        st.pages[p].push(st.win_e_note);
        let y = y - k(8) + row_h + note_h * 2 + k(10);
        // 桌面與檔案總管的「檔案使用中」：一樣屬於「設為預設檔案總管」（同一個背景程序）
        let h = button(dlg, T_IN_USE, Kind::Toggle, tr!("桌面的「檔案使用中」也說出是哪個程式", "Name the program in the desktop's “File In Use” too", "デスクトップの「ファイル使用中」でもプログラム名を表示する"), RECT::new(ix, y, right - ix, row_h), &st.fonts);
        st.in_use = h;
        st.pages[p].push(h);
        st.in_use_note = note(dlg, "", RECT::new(nx, y + row_h + t.s(2), right - nx, note_h * 2), f_small);
        st.pages[p].push(st.in_use_note);
        let y = y + row_h + note_h * 2 + k(18);
        let (h, _) = toggle(
            &mut st,
            p,
            T_PICKER,
            tr!("其他程式開啟或儲存檔案時也用 Stillfeather", "Use Stillfeather for other programs' Open and Save dialogs", "他のプログラムの「開く」「保存」ダイアログでもStillfeatherを使う"),
            Some(tr!("例如網頁上傳檔案、另存新檔。", "For example uploading files in a browser, or Save As.", "たとえば、ブラウザーでのファイルのアップロードや、名前を付けて保存などです。")),
            x0,
            y,
        );
        st.picker = h;
    }

    // 右鍵選單：精簡選單的開關，和要顯示哪些項目
    {
        let p = P_MENU;
        let y = size_row(
            &mut st,
            p,
            SizeKind::Menu,
            tr!("右鍵選單大小", "Right-click menu size", "右クリックメニューのサイズ"),
            glyph::VIEW_DETAILS,
            tr!("在檔案、資料夾、分頁與側欄按右鍵時跳出的選單", "Right-click menus for files, folders, tabs and the sidebar", "ファイル、フォルダー、タブ、サイドバーの右クリックメニュー"),
            line_of(MENU_SIZES[3]) + scale(14 * MENU_SIZES[3] as i32 / 100, t.dpi) + t.s(10),
            top,
        );
        let (h, y) = toggle(
            &mut st,
            p,
            T_COMPACT_MENU,
            tr!("使用精簡右鍵選單", "Use the compact right-click menu", "コンパクトな右クリックメニューを使う"),
            Some(tr!("右鍵只顯示下面勾選的項目，最下面的「顯示其他選項」打開完整選單；按住 Shift 再按右鍵會直接開完整的。", "Right-click shows only the checked items below; “Show more options” at the bottom opens the full menu. Shift + right-click opens the full menu directly.", "右クリックでは、下でチェックした項目だけが表示されます。下部の「その他のオプションを表示」で完全なメニューが開きます。Shiftキーを押しながら右クリックすると、完全なメニューが直接開きます。")),
            x0,
            y,
        );
        st.compact_menu = h;
        let list = RECT::new(x0, y, full_w, (bar_top - k(12) - y).max(k(120)));
        let fonts = checklist::Fonts { normal: f_normal, bold: st.fonts.bold, small: f_small };
        st.menu_list = checklist::create(dlg, MENU_LIST, tr!("精簡選單要顯示的項目", "Items in the compact menu", "コンパクトメニューに表示する項目"), list, fonts, percent);
        st.pages[p].push(st.menu_list);
    }

    // 匯入與匯出：換電腦用的設定檔，以及把檔案總管的釘選搬過來
    {
        let p = P_BACKUP;
        let text_h = |text: &str| {
            unsafe {
                let hdc = GetDC(dlg);
                let h = theme::text_height(hdc, text, f_small, full_w, DT_WORDBREAK);
                ReleaseDC(dlg, hdc);
                h
            }
            .max(note_h)
                + t.s(2)
        };
        let mut y = top;
        let sections = [
            (
                tr!("換電腦", "Moving to another PC", "別のPCへ移行"),
                tr!(
                    "把設定、側欄的釘選和標籤、資料夾的檢視方式、備註、狀態、側欄圖片存成一個檔案，在另一台電腦匯入就照樣能用。桌面、文件、下載這些資料夾會自動換成那台電腦的位置。「Windows 整合」的選項要在那台電腦自己開。",
                    "Save your settings, pinned folders and sections, folder views, notes, statuses and sidebar picture to one file, then import it on another PC. Desktop, Documents, Downloads and similar folders are matched to that PC automatically. Turn on the Windows integration options there yourself.",
                    "設定、ピン留めしたフォルダーとセクション、フォルダーの表示方法、メモ、状態、サイドバーの画像を 1 つのファイルに保存して、別のPCでインポートできます。デスクトップ、ドキュメント、ダウンロードなどのフォルダーは、そのPCに合わせて自動的に置き換えられます。「Windowsとの統合」のオプションは、そのPCで自分でオンにしてください。"
                ),
            ),
            (
                tr!("從檔案總管搬過來", "Coming from File Explorer", "エクスプローラーから移行する"),
                tr!(
                    "把檔案總管側欄裡釘選的資料夾加進「常用位置」，已經有的會略過。只是讀取，檔案總管不會改變。",
                    "Adds the folders pinned in File Explorer's sidebar to Favorites, skipping ones you already have. File Explorer isn't changed.",
                    "エクスプローラーのサイドバーにピン留めされたフォルダーをお気に入りに追加します。すでにあるものはスキップされます。エクスプローラーは変更されません。"
                ),
            ),
        ];
        for (i, (heading, explain)) in sections.into_iter().enumerate() {
            let h = label(dlg, heading, RECT::new(x0, y, full_w, row_h), st.fonts.bold);
            st.pages[p].push(h);
            y += row_h + k(2);
            let h_text = text_h(explain);
            let h = note(dlg, explain, RECT::new(x0, y, full_w, h_text), f_small);
            st.pages[p].push(h);
            y += h_text + k(12);
            if i == 0 {
                let w = k(tr!(126, 156, 156));
                let h = button(dlg, BACKUP_EXPORT, Kind::Text, tr!("匯出設定…", "Export settings…", "設定をエクスポート…"), RECT::new(x0, y, w, row_h), &st.fonts);
                st.pages[p].push(h);
                let h = button(dlg, BACKUP_IMPORT, Kind::Text, tr!("匯入設定…", "Import settings…", "設定をインポート…"), RECT::new(x0 + w + k(10), y, w, row_h), &st.fonts);
                st.pages[p].push(h);
            } else {
                let w = k(236);
                let h = button(dlg, COPY_PINS, Kind::Text, tr!("複製檔案總管的釘選資料夾", "Copy File Explorer's pins", "エクスプローラーのピン留めをコピー"), RECT::new(x0, y, w, row_h), &st.fonts);
                st.pages[p].push(h);
            }
            y += row_h + k(8);
            let status = note(dlg, "", RECT::new(x0, y, full_w, note_h * 3), f_small);
            st.pages[p].push(status);
            if i == 0 {
                st.backup_note = status;
            } else {
                st.pins_note = status;
            }
            y += note_h * 3 + k(14);
        }
        debug_assert!(y - k(14) <= bar_top, "匯入與匯出放不下：{y} > {bar_top}");
    }

    // 關於與更新
    let check;
    let update_note;
    // 快速鍵：上面一排功能分類，下面是那個分類的命令；點命令後直接按鍵盤設定
    {
        let p = P_SHORTCUTS;
        let n = st.key_tabs.len() as i32;
        let gap = k(6);
        let seg_w = (full_w - gap * (n - 1)) / n;
        for i in 0..st.key_tabs.len() {
            let h = button(dlg, KEY_TAB_FIRST + i as u16, Kind::Segment, key_tab_label(i), RECT::new(x0 + i as i32 * (seg_w + gap), top, seg_w, row_h), &st.fonts);
            st.key_tabs[i] = h;
            st.pages[p].push(h);
        }
        let note_y = top + row_h + k(10);
        let h = note(
            dlg,
            tr!("點一下命令，再直接按想要的按鍵組合（例如 Ctrl+Shift+K）；Esc 取消。改過的命令前面有小圓點，按「還原」改回預設。", "Click a command, then press the key combination you want (for example Ctrl+Shift+K); Esc cancels. Changed commands have a dot; “Reset” restores the default.", "コマンドをクリックしてから、使用したいキーの組み合わせを押してください（例：Ctrl+Shift+K）。Escでキャンセルします。変更したコマンドにはドットが付き、「リセット」で既定に戻ります。"),
            RECT::new(x0, note_y, full_w, note_h * 2),
            f_small,
        );
        st.pages[p].push(h);
        let list_top = note_y + note_h * 2 + k(8);
        let list = RECT::new(x0, list_top, full_w, (bar_top - k(12) - list_top).max(k(120)));
        let fonts = super::keylist::Fonts { normal: st.fonts.normal, small: st.fonts.small };
        st.keys = super::keylist::create(dlg, KEY_LIST, list, fonts, st.percent, current.shortcuts.clone(), current.double_click_up);
        st.pages[p].push(st.keys);
    }
    {
        let p = P_ABOUT;
        let mut y = top;
        let h = label(dlg, tr!("目前版本", "Version", "バージョン"), RECT::new(x0, y, k(label_w()) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let h = label(dlg, super::update::VERSION, RECT::new(cx, y, ctrl_w, row_h), f_normal);
        st.pages[p].push(h);
        y += row_h + k(10);
        // 英文的「Check for updates」比較長
        let check_w = k(tr!(110, 150, 150));
        check = button(dlg, CHECK_UPDATES, Kind::Text, check_label(), RECT::new(cx, y, check_w, row_h), &st.fonts);
        st.pages[p].push(check);
        update_note = note(dlg, "", RECT::new(cx + check_w + k(12), y + (row_h - note_h) / 2, right - cx - check_w - k(12), note_h), f_small);
        st.pages[p].push(update_note);
        y += row_h + k(18);
        let (h, y) = toggle(
            &mut st,
            p,
            T_REMINDERS,
            tr!("啟動時提醒更新", "Remind me about updates", "更新について通知する"),
            Some(tr!("Stillfeather 開著時在背景檢查，有新版本就提醒；關掉後仍可按「檢查更新」。", "Stillfeather checks in the background while it's open and tells you about new versions. You can still use Check for updates when this is off.", "Stillfeatherは開いている間バックグラウンドで確認し、新しいバージョンをお知らせします。これをオフにしても、「更新を確認」は使用できます。")),
            x0,
            y,
        );
        st.reminders = h;
        let (h, _) = toggle(
            &mut st,
            p,
            T_BETA,
            tr!("接收 Beta 版更新", "Get beta updates", "ベータ版の更新を受け取る"),
            Some(tr!("Beta 版（四段版本號，例如 0.2.9.1）比較早拿到新功能和修正，但可能比較不穩定；沒勾就只收大版本（例如 0.2.9）。", "Beta versions (four-part numbers like 0.2.9.1) bring new features and fixes sooner, but may be less stable. When this is off, you only get full releases (like 0.2.9).", "ベータ版（0.2.9.1のような4つの数字のバージョン）では新機能や修正を早く使えますが、安定性が低いことがあります。オフにすると、正式版（0.2.9など）だけを受け取ります。")),
            x0,
            y,
        );
        st.beta = h;
        controls::set_checked(h, current.update_beta);
    }
    // 意見回報：說明、多行文字框、「送出」與狀態
    {
        let p = P_FEEDBACK;
        let mut y = top;
        let intro_h = note_h * tr!(5, 6, 6);
        let h = note(
            dlg,
            tr!(
                "遇到問題、想要的功能或任何建議，最好直接在這裡回報：寫在下面按「送出」，會直接寄給開發者，不用填 email。除了你寫的內容，只附上 Stillfeather 版本、Windows 版本與介面語言，不會附上帳號、電腦名稱、檔案或資料夾名稱（透過 FormSubmit 服務轉寄）。萬一擔心沒寄到，也可以按右下角的「到 GitHub 回報」（需要 GitHub 帳號）。",
                "The best place to report a problem or suggest a feature is right here: write it below and press Send; it goes straight to the developer, no email address needed. Only the Stillfeather version, Windows version and interface language are added; no account, computer name, files or folder names (delivered through the FormSubmit service). If you're worried it didn't arrive, you can also use Report on GitHub at the bottom right (needs a GitHub account).",
                "問題の報告や機能の提案には、ここが最適です。下に内容を書いて「送信」を押すと、メールアドレスなしで開発者に直接届きます。追加されるのはStillfeatherのバージョン、Windowsのバージョン、インターフェイス言語のみで、アカウント、コンピューター名、ファイル、フォルダー名は含まれません（FormSubmitサービス経由で配信されます）。届かなかったのではないかと心配な場合は、右下の「GitHubで報告」も利用できます（GitHubアカウントが必要です）。"
            ),
            RECT::new(x0, y, full_w, intro_h),
            f_small,
        );
        st.pages[p].push(h);
        y += intro_h + k(10);
        // 底下一列：左邊「送出」、右邊「到 GitHub 回報」；狀態文字在按鈕上面，佔滿整個寬度（傳送中的說明比較長）
        let send_y = bar_top - k(16) - row_h;
        let status_y = send_y - k(8) - note_h * 2;
        let frame = RECT { left: x0, top: y, right, bottom: (status_y - k(8)).max(y + k(120)) };
        let h = multiline_edit(dlg, FEEDBACK_EDIT, frame, &mut st, p);
        st.feedback = h;
        st.pages[p].push(h);
        let fb_note = note(dlg, "", RECT::new(x0, status_y, full_w, note_h * 2), f_small);
        st.feedback_note = fb_note;
        st.pages[p].push(fb_note);
        let send_w = k(tr!(96, 110, 110));
        let send = button(dlg, FEEDBACK_SEND, Kind::Text, tr!("送出", "Send", "送信"), RECT::new(x0, send_y, send_w, row_h), &st.fonts);
        st.feedback_send = send;
        st.pages[p].push(send);
        let gh_w = k(tr!(150, 172, 172));
        let gh = button(dlg, FEEDBACK_GITHUB, Kind::Pill(glyph::LINK), tr!("到 GitHub 回報", "Report on GitHub", "GitHubで報告"), RECT::new(right - gh_w, send_y, gh_w, row_h), &st.fonts);
        st.pages[p].push(gh);
    }
    DIALOG.store(dlg, Ordering::Relaxed);
    unsafe {
        restore_feedback(dlg, &st);
    }
    UPDATE_NOTE.store(update_note, Ordering::Relaxed);
    UPDATE_BUTTON.store(check, Ordering::Relaxed);
    UPDATE_READY.store(false, Ordering::Relaxed);
    UPDATE_NOW.store(false, Ordering::Relaxed);

    // 底部固定：還原這個分類的預設值、儲存、取消
    let by = bar_top + (k(BAR_H) - k(36)) / 2;
    st.reset = button(dlg, RESET, Kind::Text, &reset_text(NAV_ORDER[0]), RECT::new(k(20), by, k(200), k(36)), &st.fonts);
    let cancel = button(dlg, IDCANCEL as u16, Kind::Text, tr!("取消", "Cancel", "キャンセル"), RECT::new(cw - k(MARGIN) - k(96), by, k(96), k(36)), &st.fonts);
    let save_btn = button(dlg, IDOK as u16, Kind::Text, tr!("儲存", "Save", "保存"), RECT::new(cw - k(MARGIN) - k(96) * 2 - k(10), by, k(96), k(36)), &st.fonts);
    controls::set_primary(save_btn);
    let _ = cancel;
    for page in 0..PAGES {
        fill_page(&st, page, current, integration);
    }

    let raw = Box::into_raw(st);
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        show_page(dlg, &mut *raw, page);
        for k in SIZE_KINDS {
            set_size(&*raw, k, (*raw).size(k));
        }
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus((*raw).nav[nav_page(page)]);
        // 對話方塊程序透過同一個指標設定 done；以 volatile 讀取，明確表示它會在迴圈外被改變。
        let quit = modal::run(dlg, || std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)), |msg| nav_key(dlg, &mut *raw, msg.hwnd, msg.wParam as u32));
        DIALOG.store(0, Ordering::Relaxed);
        keep_feedback(owner, &*raw);
        UPDATE_NOTE.store(0, Ordering::Relaxed);
        UPDATE_BUTTON.store(0, Ordering::Relaxed);
        UPDATE_READY.store(false, Ordering::Relaxed);
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        DestroyWindow(dlg);
        // 控制項都銷毀了才刪字型（State 的 Fonts 在這裡 Drop）
        let st = Box::from_raw(raw);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        if let Some(p) = st.imported {
            return Some(Outcome::Import(p));
        }
        let State { result, integration, backdrop_choice, icon_changes, .. } = *st;
        result.map(|r| Outcome::Saved(Box::new(r), integration, backdrop_choice, icon_changes))
    }
}

/// 分類的鍵盤操作：Ctrl+Tab／Ctrl+Shift+Tab、Ctrl+PgDn／PgUp 換分類；焦點在左邊的導覽時 ↑／↓ 也換。
unsafe fn nav_key(dlg: HWND, st: &mut State, target: HWND, vk: u32) -> bool {
    // 快速鍵清單正在等新的按法：Ctrl+Tab 等也是要設定的按鍵，交給清單
    if super::keylist::capturing(st.keys) {
        return false;
    }
    let ctrl = key_down(VK_CONTROL);
    let shift = key_down(VK_SHIFT);
    // 意見回報的文字框：Enter 換行，Ctrl+Enter 送出
    if target == st.feedback && vk == VK_RETURN && ctrl {
        send_feedback(dlg, st);
        return true;
    }
    let on_nav = st.nav.contains(&target);
    let delta: isize = match vk {
        VK_TAB if ctrl => {
            if shift {
                -1
            } else {
                1
            }
        }
        VK_NEXT if ctrl => 1,
        VK_PRIOR if ctrl => -1,
        VK_DOWN if on_nav => 1,
        VK_UP if on_nav => -1,
        _ => return false,
    };
    let at = NAV_ORDER.iter().position(|p| *p == nav_page(st.page)).unwrap_or(0) as isize;
    let page = NAV_ORDER[(at + delta).rem_euclid(NAV_ORDER.len() as isize) as usize];
    show_page(dlg, st, page);
    if on_nav || ctrl {
        SetFocus(st.nav[page]);
    }
    true
}

/// 範例檔名：用選到的文字大小畫一列清單（圖示、檔名、大小），儲存前就看得到效果
unsafe fn paint_preview(hdc: HDC, st: &State) {
    let t = app::theme();
    let p = &t.pal;
    let r = st.size_previews[SizeKind::Text as usize];
    theme::round_rect(hdc, &r, t.s(10), Some(p.background), Some(p.line));
    let pct = st.size(SizeKind::Text);
    let font = theme::ui_font(9, pct, false, t.dpi);
    let icon_x = r.left + st.k(14);
    if let Some(a) = app::app_opt() {
        let index = a.icons.file_index("docx");
        if index >= 0 {
            (comctl().image_list_draw)(a.icons.list, index, hdc, icon_x, r.top + (r.height() - a.icons.row_px) / 2, ILD_TRANSPARENT);
        }
    }
    let icon_w = GetSystemMetrics(SM_CXSMICON).max(16);
    let size_text = "24.5 KB";
    let size_w = theme::text_width(hdc, size_text, font);
    let name_r = RECT { left: icon_x + icon_w + st.k(10), top: r.top, right: r.right - st.k(14) - size_w - st.k(14), bottom: r.bottom };
    // 中英混排、在最大的文字大小下也放得下（不被「…」切掉）
    theme::draw_text(hdc, tr!("會議紀錄 Notes.docx", "Meeting notes.docx", "会議メモ.docx"), &name_r, font, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let size_r = RECT { left: r.right - st.k(14) - size_w, right: r.right - st.k(14), ..r };
    theme::draw_text(hdc, size_text, &size_r, font, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    DeleteObject(font);
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let t = app::theme();
    match msg {
        WM_FEEDBACK_DONE => {
            feedback_done(hwnd, st);
            return 0;
        }
        WM_TIMER if wparam == MENU_SCAN_TIMER => {
            menu_scan_tick(hwnd, st);
            return 0;
        }
        WM_TIMER if wparam == FEEDBACK_TIMER => {
            feedback_tick(hwnd, st);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rect = client_rect(hwnd);
            {
                let buf = theme::Buffered::new(hdc, rect);
                theme::fill(buf.hdc, &rect, t.pal.surface);
                let bar_top = rect.bottom - st.k(BAR_H);
                // 左邊的分類導覽：側欄的底色
                let nav = RECT { left: 0, top: 0, right: st.k(nav_w()), bottom: bar_top };
                theme::fill(buf.hdc, &nav, t.pal.sidebar);
                let focus = GetFocus();
                for (frame, edit, page) in &st.frames {
                    if *page == st.page {
                        // 停用（沒勾「自訂顏色」）時框線淡一點
                        let border = if focus == *edit {
                            t.pal.accent
                        } else if IsWindowEnabled(*edit) == 0 {
                            theme::blend(t.pal.line, t.pal.surface, 0.5)
                        } else {
                            t.pal.line
                        };
                        theme::round_rect(buf.hdc, frame, st.k(8), Some(t.pal.surface), Some(border));
                    }
                }
                if st.page == P_BRAND {
                    paint_logo_preview(buf.hdc, st);
                }
                match st.page {
                    P_TEXT => paint_preview(buf.hdc, st),
                    P_BROWSE => paint_icon_preview(buf.hdc, st),
                    P_MENU => paint_menu_preview(buf.hdc, st),
                    P_SIDEBAR => {
                        super::tree::paint_size_sample(buf.hdc, st.size_previews[SizeKind::Tree as usize], st.size(SizeKind::Tree), false);
                        super::tree::paint_size_sample(buf.hdc, st.size_previews[SizeKind::Rail as usize], st.size(SizeKind::Rail), true);
                    }
                    _ => {}
                }
                for y in st.nav_lines {
                    let line = RECT { left: st.k(24), top: y, right: st.k(nav_w()) - st.k(24), bottom: y + 1 };
                    theme::fill(buf.hdc, &line, t.pal.line);
                }
                let line = RECT { left: 0, top: bar_top, right: rect.right, bottom: bar_top + 1 };
                theme::fill(buf.hdc, &line, t.pal.line);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let is_note = GetWindowLongPtrW(lparam as HWND, -12 /* GWLP_ID */) == NOTE_ID as isize;
            SetTextColor(hdc, if is_note { t.pal.muted } else { t.pal.ink });
            SetBkColor(hdc, t.pal.surface);
            return t.brushes.surface;
        }
        WM_COMMAND => {
            let cid = loword(wparam);
            let code = hiword(wparam) as u32;
            if code == EN_SETFOCUS || code == EN_KILLFOCUS {
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            match cid {
                c if (NAV_FIRST..NAV_FIRST + PAGES as u16).contains(&c) => show_page(hwnd, st, (c - NAV_FIRST) as usize),
                c if (SIZE_MENU_FIRST..SIZE_MENU_FIRST + SIZE_KINDS.len() as u16).contains(&c) => pick_size(hwnd, st, SIZE_KINDS[(c - SIZE_MENU_FIRST) as usize]),
                TAB_THEME => show_page(hwnd, st, P_THEME),
                TAB_LOGO => show_page(hwnd, st, P_BRAND),
                TAB_BACKGROUND => show_page(hwnd, st, P_BACKGROUND),
                T_BACKDROP => toggle_backdrop(hwnd, st),
                T_BACKDROP_TITLE => backdrop_changed(st),
                BACKDROP_PICK => {
                    pick_backdrop(hwnd, st);
                }
                BACKDROP_REMOVE => {
                    st.backdrop_choice = background::Change::Remove;
                    controls::set_checked(st.backdrop_on, false);
                    backdrop_changed(st);
                }
                c if (ALIGN_FIRST..ALIGN_FIRST + 9).contains(&c) => check_one(&st.align, Some((c - ALIGN_FIRST) as usize)),
                c if (VIEW_PILL_FIRST..VIEW_PILL_FIRST + 8).contains(&c) => toggle_view_pill(st, (c - VIEW_PILL_FIRST) as usize),
                SEG_SYSTEM | SEG_LIGHT | SEG_DARK => {
                    check_one(&st.segments, Some((cid - SEG_SYSTEM) as usize));
                    refresh_swatches(st);
                }
                c if (THEME_FIRST..THEME_FIRST + PRESETS.len() as u16).contains(&c) => check_one(&st.tiles, Some((c - THEME_FIRST) as usize)),
                ICONS_SIMPLE | ICONS_WINDOWS => check_one(&st.icon_styles, Some((cid - ICONS_SIMPLE) as usize)),
                T_CUSTOM_ICONS => controls::set_enabled(st.icons_pick, controls::is_checked(st.custom_icons)),
                ICONS_PICK => {
                    if let Some(changes) = super::iconpick::show(hwnd, controls::is_checked(st.icon_styles[1]), &st.icon_changes) {
                        st.icon_changes = changes;
                        st.icon_gen += 1;
                    }
                }
                T_CUSTOM => custom_changed(st),
                T_BRAND | T_BRAND_NAME => brand_changed(st),
                LOGO_SMALLER | LOGO_BIGGER | LOGO_LEFT | LOGO_RIGHT | LOGO_UP | LOGO_DOWN | LOGO_FIT_RESET => adjust_logo(st, cid),
                // 側欄寬度改了：圖示能移到哪裡跟著變
                SIDEBAR_EDIT if code == EN_CHANGE => brand_changed(st),
                LOGO_PICK => pick_logo(hwnd, st),
                LOGO_RESET => {
                    *st.logo_choice.borrow_mut() = LogoChoice::Default;
                    brand_changed(st);
                }
                T_PREVIEW => preview_changed(st),
                T_PANE => pane_changed(st),
                c if (STARTUP_FIRST..STARTUP_FIRST + 3).contains(&c) => {
                    check_one(&st.startup_radios, Some((c - STARTUP_FIRST) as usize));
                    startup_changed(st);
                }
                START_LIST => startup_changed(st),
                START_ADD => add_start_folder(hwnd, st),
                START_CURRENT => use_open_tabs(st),
                T_START_PICK => pick_start_folder(hwnd, st),
                T_START_RESET | T_START_DRIVES => {
                    *st.start_folder.borrow_mut() = (cid == T_START_DRIVES).then(|| paths::DRIVES_PAGE.to_string());
                    start_folder_changed(st);
                }
                // 快速鍵清單改了：分類按鈕上的「•」跟著更新
                KEY_LIST => sync_key_tabs(st),
                c if (KEY_TAB_FIRST..KEY_TAB_FIRST + 5).contains(&c) => {
                    st.key_section = (c - KEY_TAB_FIRST) as usize;
                    super::keylist::set_section(st.keys, super::keylist::SECTIONS[st.key_section]);
                    sync_key_tabs(st);
                }
                SECOND_PANE => pick_second_pane(hwnd, st),
                NEW_TAB => pick_new_tab(hwnd, st),
                PREVIEW_MODE => pick_preview_mode(hwnd, st),
                LANG_MENU => pick_language(hwnd, st),
                ACCENT_PICK => pick_color(hwnd, st.accent, t.pal.accent, true),
                BG_PICK => pick_color(hwnd, st.background, t.pal.background, false),
                // 重設：清空那一欄（改回主題的顏色），焦點移到文字框，按「儲存」才套用
                ACCENT_RESET | BG_RESET => {
                    let target = if cid == ACCENT_RESET { st.accent } else { st.background };
                    set_window_text(target, "");
                    SetFocus(target);
                    reset_buttons_changed(st);
                }
                // 填了或清掉顏色：「重設」跟著能不能按
                ACCENT_EDIT | BG_EDIT if code == EN_CHANGE => reset_buttons_changed(st),
                // 右鍵選單的勾選：按「儲存」才用得到，不必預覽
                T_COMPACT_MENU | MENU_LIST => {}
                BACKUP_EXPORT => export_settings(hwnd, st),
                BACKUP_IMPORT => import_settings(hwnd, st),
                COPY_PINS => copy_explorer_pins(hwnd, st),
                FEEDBACK_SEND => send_feedback(hwnd, st),
                FEEDBACK_GITHUB => open_issues(hwnd, st),
                CHECK_UPDATES => {
                    if UPDATE_READY.load(Ordering::Relaxed) {
                        // 立即更新：和「儲存」一樣先儲存並關閉設定，主視窗接著下載更新
                        if save(hwnd, st) {
                            UPDATE_NOW.store(true, Ordering::Relaxed);
                        }
                    } else {
                        let text = if app::app().check_updates_now(controls::is_checked(st.beta)) { tr!("正在檢查…", "Checking…", "確認中…") } else { tr!("這一版沒有設定更新來源", "This build has no update source", "このビルドには更新元がありません") };
                        update_status(text);
                    }
                }
                RESET => {
                    // 只還原目前這個分類；常用位置等其他設定不動，按「儲存」才套用。指定的起始資料夾清單是使用者
                    // 自己排的，也留著
                    let d = Settings { favorites: st.base.favorites.clone(), startup_folders: startlist::folders(st.start_list), ..Default::default() };
                    fill_page(st, st.page, &d, Integration::DEFAULT);
                }
                // 攔截 Win+E 只在設為預設檔案總管時有作用
                T_DEFAULT_FM => win_e_changed(st),
                T_BETA => beta_changed(),
                c if c == IDOK as u16 => {
                    save(hwnd, st);
                }
                c if c == IDCANCEL as u16 => st.done = true,
                _ => {}
            }
            // 改了會影響外觀的設定：主視窗立刻套用看效果（按「取消」時改回去）。換分類、語言、快速鍵、
            // 檢查更新、Windows 整合不必預覽；文字框只在內容改了時
            let edit_box = matches!(cid, ACCENT_EDIT | BG_EDIT | SIDEBAR_EDIT | SPLIT_EDIT);
            let skip = (NAV_FIRST..NAV_FIRST + PAGES as u16).contains(&cid)
                || (KEY_TAB_FIRST..KEY_TAB_FIRST + 5).contains(&cid)
                || matches!(cid, TAB_THEME | TAB_LOGO | TAB_BACKGROUND | LANG_MENU | SECOND_PANE | NEW_TAB | KEY_LIST | CHECK_UPDATES | T_DEFAULT_FM | T_WIN_E | T_IN_USE | T_PICKER | T_REMINDERS | T_BETA | T_START_PICK | T_START_RESET | T_START_DRIVES | START_LIST | START_ADD | START_CURRENT | FEEDBACK_EDIT | FEEDBACK_SEND | FEEDBACK_GITHUB | BACKUP_EXPORT | BACKUP_IMPORT | T_COMPACT_MENU | MENU_LIST | T_DOWNLOADED)
                || (STARTUP_FIRST..STARTUP_FIRST + 3).contains(&cid)
                || cid == IDOK as u16
                || cid == IDCANCEL as u16
                || (edit_box && code != EN_CHANGE);
            if !skip && !st.done {
                live_preview(hwnd, st);
            }
            return 0;
        }
        // 拉桿：數字跟著換，主視窗立刻看效果
        WM_HSCROLL if lparam != 0 => {
            backdrop_changed(st);
            live_preview(hwnd, st);
            return 0;
        }
        WM_NOTIFY => {
            if let Some(r) = slider::notify(lparam) {
                return r;
            }
        }
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        WM_SETCURSOR => {
            if swallow_modal_click(hwnd, lparam) {
                return 1;
            }
        }
        WM_SYSCOMMAND if wparam & 0xFFF0 == SC_KEYMENU && lparam != b' ' as LPARAM => return 0,
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_shrinks_to_fit_small_screens() {
        let big = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let layout_percent = |text_size, work: &RECT, dpi| modal::layout_percent(text_size, work, dpi, base_w(), BASE_H);
        assert_eq!(layout_percent(100, &big, 96), 100);
        assert_eq!(layout_percent(150, &big, 96), 150);
        // 1366×728 的筆電：150% 放不下，縮到放得下的最大比例
        let small = RECT { left: 0, top: 0, right: 1366, bottom: 728 };
        let p = layout_percent(150, &small, 96);
        assert!((100..150).contains(&p), "{p}");
        assert!(BASE_H * p as i32 / 100 <= 728 * 92 / 100);
        // 再小也不低於 100%
        let tiny = RECT { left: 0, top: 0, right: 800, bottom: 500 };
        assert_eq!(layout_percent(150, &tiny, 96), 100);
    }

    #[test]
    fn reset_button_names_its_scope() {
        for page in 0..PAGES {
            // 「個人化」分三頁（主題與顏色、左上角圖示、背景），按鈕要說清楚還原的是哪一頁
            let scope = match page {
                P_THEME => tr!("主題與顏色", "Theme & colors", "テーマと色"),
                P_BRAND => tr!("左上角圖示", "Top-left logo", "左上のロゴ"),
                P_BACKGROUND => tr!("背景", "Background", "背景"),
                _ => page_title(page),
            };
            assert!(reset_text(page).contains(scope), "{page}");
        }
    }
}
