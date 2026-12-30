//! 使用者設定（`%LOCALAPPDATA%\Stillfeather\settings.json`）。欄位格式與 C# 雛形的
//! `%LOCALAPPDATA%\FeatherFiles\settings.json` 相容（舊版用的就是那一份，新版啟動時搬過來）。

use crate::menufilter;
use crate::json::{self, Value};
use crate::paths;
use crate::recent::{self, RecentSearch};
use crate::sidebar::{self, Section};
use crate::sorting;
use crate::view::ViewMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        }
    }

    pub fn parse(s: &str) -> Option<ThemeMode> {
        match s {
            "System" => Some(ThemeMode::System),
            "Light" => Some(ThemeMode::Light),
            "Dark" => Some(ThemeMode::Dark),
            _ => None,
        }
    }
}

/// 介面語言
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// 跟隨 Windows 的顯示語言：简体中文的 Windows 用简体中文，其他中文用繁體中文，
    /// 日本語の Windows 用日本語，其他語言用英文
    #[default]
    System,
    /// 繁體中文
    Chinese,
    /// 简体中文（大陆用語，見 i18n::zhcn）
    SimplifiedChinese,
    English,
    /// 日本語
    Japanese,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Language::System => "System",
            Language::Chinese => "zh-TW",
            Language::SimplifiedChinese => "zh-CN",
            Language::English => "en",
            Language::Japanese => "ja",
        }
    }

    pub fn parse(s: &str) -> Option<Language> {
        match s {
            "System" => Some(Language::System),
            "zh-TW" | "zh" | "zh-Hant" => Some(Language::Chinese),
            "zh-CN" | "zh-Hans" | "zh-SG" => Some(Language::SimplifiedChinese),
            "en" | "en-US" => Some(Language::English),
            "ja" | "ja-JP" => Some(Language::Japanese),
            _ => None,
        }
    }

    /// 實際用的介面語言：`system_langid` 是 Windows 的顯示語言（GetUserDefaultUILanguage）
    pub fn resolve(self, system_langid: u16) -> crate::i18n::Lang {
        use crate::i18n::Lang;
        match self {
            Language::System => crate::i18n::lang_for_langid(system_langid),
            Language::Chinese => Lang::Traditional,
            Language::SimplifiedChinese => Lang::Simplified,
            Language::English => Lang::English,
            Language::Japanese => Lang::Japanese,
        }
    }
}

/// 開啟 Stillfeather 時要開什麼（Rust 版專用；設定 › 起始畫面）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Startup {
    /// 起始資料夾（`Settings::start_folder`）一個分頁
    Home,
    /// 上次關閉時的分頁（見 session.rs）
    #[default]
    Restore,
    /// `Settings::startup_folders` 的每個資料夾各開一個分頁
    Folders,
}

impl Startup {
    pub fn as_str(self) -> &'static str {
        match self {
            Startup::Home => "Home",
            Startup::Restore => "Restore",
            Startup::Folders => "Folders",
        }
    }

    pub fn parse(s: &str) -> Option<Startup> {
        match s {
            "Home" => Some(Startup::Home),
            "Restore" => Some(Startup::Restore),
            "Folders" => Some(Startup::Folders),
            _ => None,
        }
    }
}

/// 按「+」、Ctrl+T 開的新分頁要開哪裡（Rust 版專用；設定 › 起始畫面）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewTab {
    /// 和目前的分頁同一個資料夾
    #[default]
    Current,
    /// 「本機」
    ThisPc,
    /// 起始資料夾（`Settings::start_folder`）
    Start,
}

impl NewTab {
    pub fn as_str(self) -> &'static str {
        match self {
            NewTab::Current => "Current",
            NewTab::ThisPc => "ThisPC",
            NewTab::Start => "Start",
        }
    }

    pub fn parse(s: &str) -> Option<NewTab> {
        match s {
            "Current" => Some(NewTab::Current),
            "ThisPC" => Some(NewTab::ThisPc),
            "Start" => Some(NewTab::Start),
            _ => None,
        }
    }
}

/// 預覽窗格裡可以開關的內容（Rust 版專用；設定 › 預覽視窗），照窗格由上到下的順序
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneItem {
    /// 檔案內容的預覽（圖片、影片、PDF、文字、文件）；關掉時只放大圖示
    Content,
    Type,
    Size,
    Modified,
    Created,
    /// 圖片、影片的尺寸
    Dimensions,
    /// 影片、音樂的長度
    Duration,
    /// 相片的拍攝日期
    Taken,
    /// 所在位置
    Location,
    /// 狀態和到期日（status.rs）
    Status,
    Note,
}

impl PaneItem {
    pub const ALL: [PaneItem; 11] = [
        PaneItem::Content,
        PaneItem::Type,
        PaneItem::Size,
        PaneItem::Modified,
        PaneItem::Created,
        PaneItem::Dimensions,
        PaneItem::Duration,
        PaneItem::Taken,
        PaneItem::Location,
        PaneItem::Status,
        PaneItem::Note,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PaneItem::Content => "Content",
            PaneItem::Type => "Type",
            PaneItem::Size => "Size",
            PaneItem::Modified => "Modified",
            PaneItem::Created => "Created",
            PaneItem::Dimensions => "Dimensions",
            PaneItem::Duration => "Duration",
            PaneItem::Taken => "Taken",
            PaneItem::Location => "Location",
            PaneItem::Status => "Status",
            PaneItem::Note => "Note",
        }
    }

    pub fn parse(s: &str) -> Option<PaneItem> {
        PaneItem::ALL.into_iter().find(|i| i.as_str().eq_ignore_ascii_case(s))
    }
}

/// 整理不顯示的項目：照 [`PaneItem::ALL`] 的順序、不重複
pub fn clean_pane_hidden(items: impl IntoIterator<Item = PaneItem>) -> Vec<PaneItem> {
    let chosen: Vec<PaneItem> = items.into_iter().collect();
    PaneItem::ALL.into_iter().filter(|i| chosen.contains(i)).collect()
}

/// 開啟雙欄時第二欄的位置（Rust 版專用；設定 › 檔案瀏覽）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecondPane {
    /// 沿用收起雙欄時的位置（第一次打開時和左欄相同）
    #[default]
    Last,
    /// 和左欄相同
    Same,
    /// 起始資料夾（`Settings::start_folder`）
    Start,
    /// `Settings::second_pane_folder`（「本機」是 [`paths::DRIVES_PAGE`]）
    Folder,
}

impl SecondPane {
    pub fn as_str(self) -> &'static str {
        match self {
            SecondPane::Last => "Last",
            SecondPane::Same => "Same",
            SecondPane::Start => "Start",
            SecondPane::Folder => "Folder",
        }
    }

    pub fn parse(s: &str) -> Option<SecondPane> {
        match s {
            "Last" => Some(SecondPane::Last),
            "Same" => Some(SecondPane::Same),
            "Start" => Some(SecondPane::Start),
            "Folder" => Some(SecondPane::Folder),
            _ => None,
        }
    }
}

/// 起始畫面最多指定幾個資料夾
pub const MAX_STARTUP_FOLDERS: usize = 20;

/// 起始畫面指定的資料夾：去掉看不懂的與重複的（不分大小寫），最多 [`MAX_STARTUP_FOLDERS`] 個。
/// 一般資料夾、網路上的電腦（`\\nas`）、「本機」、「網路」與手機裡的資料夾都可以
pub fn clean_startup_folders(folders: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in folders {
        let f = f.trim();
        if out.len() >= MAX_STARTUP_FOLDERS {
            break;
        }
        let usable = f == paths::DRIVES_PAGE
            || f == paths::NETWORK_PAGE
            || paths::is_device_path(f)
            || paths::unc_server(f).is_some()
            || paths::is_fully_qualified(f);
        if usable && !out.iter().any(|o| paths::same_path(o, f)) {
            out.push(f.to_string());
        }
    }
    out
}

pub const SIDEBAR_MIN: i32 = 130;
pub const SIDEBAR_MAX: i32 = 500;
pub const SPLIT_MIN: i32 = 25;
pub const SPLIT_MAX: i32 = 75;
/// 預覽窗格的寬度（邏輯像素）
pub const PANE_MIN: i32 = 220;
pub const PANE_MAX: i32 = 900;
pub const PANE_DEFAULT: i32 = 300;
pub const MAX_FAVORITES: usize = 100;
/// 文字大小（百分比）：檔名、欄位、側欄與狀態列的字跟著放大；100 是標準大小（9 點）
pub const TEXT_SIZES: [u32; 4] = [100, 115, 130, 150];
pub const TEXT_SIZE_MIN: u32 = 100;
pub const TEXT_SIZE_MAX: u32 = 200;
/// 工具列（檔案清單上方的動作列）按鈕與圖示的大小（百分比）：設定 › 檔案瀏覽 的四個級距，和文字大小一樣選。
/// 設定檔手改成其他值也接受（收進 [`ICON_SIZE_MIN`]～[`ICON_SIZE_MAX`]）
pub const ICON_SIZES: [u32; 4] = [100, 125, 150, 175];
pub const ICON_SIZE_MIN: u32 = 100;
pub const ICON_SIZE_MAX: u32 = 200;
/// 右鍵選單的大小（百分比）：設定 › 右鍵選單 的四個級距。手改的其他值收進 [`MENU_SIZE_MIN`]～[`MENU_SIZE_MAX`]
pub const MENU_SIZES: [u32; 4] = [100, 115, 130, 150];
pub const MENU_SIZE_MIN: u32 = 80;
pub const MENU_SIZE_MAX: u32 = 200;
/// 收合側欄（只剩圖示）時的圖示大小（百分比）：設定 › 側欄 的四個級距。手改的其他值收進 [`RAIL_SIZE_MIN`]～[`RAIL_SIZE_MAX`]
pub const RAIL_SIZES: [u32; 4] = [100, 125, 150, 175];
pub const RAIL_SIZE_MIN: u32 = 80;
pub const RAIL_SIZE_MAX: u32 = 200;
/// 狀態列右邊最多放幾個檢視按鈕
pub const STATUS_VIEWS_MAX: usize = 4;
/// 狀態列右邊預設的檢視按鈕
pub const STATUS_VIEWS_DEFAULT: [ViewMode; 3] = [ViewMode::Large, ViewMode::List, ViewMode::Details];

/// 整理狀態列的檢視按鈕：去掉重複的、照檢視選單的順序排，最多 [`STATUS_VIEWS_MAX`] 個
pub fn clean_status_views(views: impl IntoIterator<Item = ViewMode>) -> Vec<ViewMode> {
    let chosen: Vec<ViewMode> = views.into_iter().collect();
    crate::view::ALL.into_iter().filter(|m| chosen.contains(m)).take(STATUS_VIEWS_MAX).collect()
}
/// 整理不顯示的欄位：只有清單裡有、可以不顯示的欄位（不含名稱），照欄位順序，不重複
pub fn clean_hidden_columns(columns: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let chosen: Vec<usize> = columns.into_iter().collect();
    OPTIONAL_COLUMNS.iter().copied().filter(|c| chosen.contains(c)).collect()
}

/// 可以不顯示的清單欄位，照清單由左到右的順序
pub const OPTIONAL_COLUMNS: [usize; 10] = [
    sorting::COL_SIZE,
    sorting::COL_TYPE,
    sorting::COL_MODIFIED,
    sorting::COL_TAKEN,
    sorting::COL_DIMENSIONS,
    sorting::COL_DURATION,
    sorting::COL_STATUS,
    sorting::COL_DUE,
    sorting::COL_NOTE,
    sorting::COL_LOCATION,
];

/// 名稱欄手動拉過的寬度的合理範圍（邏輯像素）
pub const NAME_WIDTH_MIN: i32 = 80;
pub const NAME_WIDTH_MAX: i32 = 4000;
/// 名稱、備註以外的欄位手動拉過的寬度最窄（邏輯像素）
pub const COLUMN_WIDTH_MIN: i32 = 40;

/// 手動拉過的欄寬：（欄位, 邏輯像素）。名稱和備註另外記在 `name_width`、`note_width`
pub type ColumnWidths = Vec<(usize, i32)>;

/// 整理手動拉過的欄寬：只留名稱、備註以外的清單欄位，照欄位順序、每欄一個、寬度在合理範圍
pub fn clean_column_widths(widths: impl IntoIterator<Item = (usize, i32)>) -> ColumnWidths {
    let chosen: ColumnWidths = widths.into_iter().collect();
    OPTIONAL_COLUMNS
        .iter()
        .filter(|&&c| c != sorting::COL_NOTE)
        .filter_map(|&c| chosen.iter().find(|(col, w)| *col == c && *w > 0).map(|&(col, w)| (col, w.clamp(COLUMN_WIDTH_MIN, NAME_WIDTH_MAX))))
        .collect()
}
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme_mode: ThemeMode,
    /// 主題（`themes::PRESETS` 的名稱，Rust 版專用）。不認得的名稱照樣保留，畫面用預設主題
    pub theme: String,
    /// 「進階」的自訂重點色、背景色：設了就取代主題的顏色
    pub accent_color: Option<String>,
    pub background_color: Option<String>,
    pub sidebar_width: i32,
    pub split_percent: i32,
    pub compact_rows: bool,
    pub show_extensions: bool,
    /// 圖示上的標記：Windows 的覆蓋圖示（加密軟體、同步狀態等）和 NTFS 加密的鎖頭（Rust 版專用）
    pub icon_marks: bool,
    /// 顯示隱藏的項目（整體設定，Rust 版專用）
    pub show_hidden: bool,
    /// 快速預覽的總開關（Rust 版專用）。關閉時滑鼠停留、空白鍵都不預覽；右鍵選單的「快速預覽」照常
    pub preview: bool,
    /// 以前「快速預覽圖片與影片」「快速預覽 PDF」的個別開關。設定視窗改成只有總開關（[`Settings::preview`]），
    /// 這兩個值不再使用，只為了讀寫 C# 版與舊的設定檔而保留
    pub image_preview: bool,
    pub pdf_preview: bool,
    /// 預覽方式：true 是空白鍵預覽（滑鼠停在項目上不自動預覽，按住空白鍵時才預覽滑鼠下的項目），
    /// false 是懸停預覽（Rust 版專用）
    pub space_preview: bool,
    pub favorites: Vec<String>,
    /// 側欄的自訂標籤（和「常用位置」「磁碟」同一層的大標籤）：名稱與放在裡面的資料夾（資料夾也列在 `favorites`）
    pub bookmark_groups: Vec<(String, Vec<String>)>,
    /// 側欄大標籤由上到下的順序（見 sidebar.rs；Rust 版專用）
    pub sidebar_order: Vec<String>,
    /// 收起來的側欄大標籤（名稱同 `sidebar_order`；Rust 版專用）
    pub collapsed_sections: Vec<String>,
    /// 最近搜尋，最新的在前面（見 recent.rs；Rust 版專用）
    pub recent_searches: Vec<RecentSearch>,
    pub shortcuts: Vec<(String, Vec<String>)>,
    /// 在檔案清單的空白處雙擊左鍵回上一層（設定 › 快速鍵 ›「上一層」旁邊的勾選框；Rust 版專用）
    pub double_click_up: bool,
    /// 以前側欄底部「個人化」卡片是否收合。卡片已經拿掉（設定在右上角的齒輪），只為了讀寫舊的設定檔而保留
    pub personalize_collapsed: bool,
    /// 清單的檢視模式（Rust 版專用）
    pub view_mode: ViewMode,
    /// 有新版本時提醒（Rust 版專用）；設定裡的「啟動時提醒更新」
    pub update_reminders: bool,
    /// 也收 Beta 版（四段的版本號）的更新；沒開就只收大版本
    pub update_beta: bool,
    /// 開啟 Stillfeather 時要開什麼（Rust 版專用；舊版的「RestoreTabs」開著就是上次的分頁）
    pub startup: Startup,
    /// `Startup::Folders` 時要開的資料夾，依分頁順序（見 [`clean_startup_folders`]）
    pub startup_folders: Vec<String>,
    /// 起始資料夾（`Startup::Home`、Win+E 的首頁；Rust 版專用）。None 是使用者資料夾；[`paths::DRIVES_PAGE`] 是「本機」
    pub start_folder: Option<String>,
    /// 側欄收合成只剩圖示（Rust 版專用；工具列左邊的按鈕或 Ctrl+B 切換）
    pub sidebar_collapsed: bool,
    /// 側欄的磁碟名稱下面畫用量條、寫剩餘空間（Rust 版專用）
    pub sidebar_drive_space: bool,
    /// 「側欄緊湊排列」：列高較矮，展開箭頭貼著圖示、每一層只縮排一點（像檔案總管）
    pub sidebar_compact: bool,
    /// 側欄「本機」底下的磁碟和手機收起來（Rust 版專用；按「本機」前面的箭頭切換）
    pub drives_collapsed: bool,
    /// 上方功能列（篩選籤與動作按鈕）收合起來（Rust 版專用；功能列下緣的箭頭切換）
    pub toolbar_collapsed: bool,
    /// 開啟雙欄時第二欄的位置（Rust 版專用）
    pub second_pane: SecondPane,
    /// `SecondPane::Folder` 時的資料夾
    pub second_pane_folder: Option<String>,
    /// 新分頁開哪裡（Rust 版專用）
    pub new_tab: NewTab,
    /// 右側的預覽窗格開著（Rust 版專用）
    pub preview_pane: bool,
    /// 預覽窗格的寬度（邏輯像素）
    pub preview_pane_width: i32,
    /// 預覽窗格裡不顯示的項目
    pub preview_pane_hidden: Vec<PaneItem>,
    /// 網路下載來的檔案也交給 Windows 的預覽元件（預設和檔案總管一樣，不給）
    pub preview_downloaded: bool,
    /// 右鍵只顯示常用的項目（精簡右鍵選單，見 [`crate::menufilter`]；Rust 版專用）
    pub compact_menu: bool,
    /// 精簡選單裡使用者打開、關掉的項目代號（和預設一樣的不記）
    pub compact_show: Vec<String>,
    pub compact_hide: Vec<String>,
    /// 收合側欄的圖示大小（百分比，Rust 版專用；見 [`RAIL_SIZES`]）。只是外觀：看不懂就用預設值
    pub rail_icon_size: u32,
    /// 展開的側欄的圖示大小（百分比，級距同 [`RAIL_SIZES`]）
    pub tree_icon_size: u32,
    /// 側欄、分頁與「本機」頁的位置圖示改用 Windows 的圖示（Rust 版專用；關著是 Stillfeather 自己畫的簡約圖示）。
    /// 只是外觀：看不懂就用預設值
    pub windows_icons: bool,
    /// 位置圖示換成自己的圖片（沒換的照 `windows_icons`，見 [`crate::customicons`]）
    pub custom_icons: bool,
    /// 狀態列右邊的檢視按鈕，由左到右（Rust 版專用；最多 [`STATUS_VIEWS_MAX`] 個，空的就不放）
    pub status_views: Vec<ViewMode>,
    /// 相片資料夾（圖片與影片佔一半以上）沒記住檢視時用大圖示顯示縮圖，和檔案總管相同（Rust 版專用）。
    /// 「套用到所有資料夾」時關掉：之後所有資料夾都用同一個檢視。
    pub media_folder_icons: bool,
    /// 詳細資料檢視的「大小」欄也顯示資料夾的總大小（Rust 版專用；「檢視 › 顯示 › 資料夾大小」，預設關閉）
    pub show_folder_sizes: bool,
    /// 介面語言（Rust 版專用；改了要重新開啟才套用）
    pub language: Language,
    /// 排序時資料夾一律在最前面（Rust 版專用）。關著時和檔案總管相同：遞增在前、遞減在後。
    pub folders_on_top: bool,
    /// 文字大小（百分比，Rust 版專用；見 [`TEXT_SIZES`]）
    pub text_size: u32,
    /// 工具列按鈕與圖示的大小（百分比，Rust 版專用；見 [`ICON_SIZES`]）。只是外觀：看不懂就用預設值
    pub icon_size: u32,
    /// 右鍵選單的大小（百分比，Rust 版專用；見 [`MENU_SIZES`]）。只是外觀：看不懂就用預設值
    pub menu_size: u32,
    /// 名稱欄手動拉過的寬度（邏輯像素，以 100% 文字大小計；0 是自動），單欄與雙欄分開記（Rust 版專用）
    pub name_width: i32,
    pub name_width_dual: i32,
    /// 詳細資料不顯示的欄位（`sorting::COL_*`，不含名稱；Rust 版專用，見設定的「檔案瀏覽」）。
    /// 設定檔裡存欄位的名稱（`sorting::column_key`），不認得的略過
    pub hidden_columns: Vec<usize>,
    /// 備註欄手動拉過的寬度（和名稱欄一樣的記法；0 是自動）
    pub note_width: i32,
    pub note_width_dual: i32,
    /// 其他欄手動拉過的寬度（單欄、雙欄分開記）
    pub column_widths: ColumnWidths,
    pub column_widths_dual: ColumnWidths,
    /// 側欄左上角顯示圖示與程式名稱（Rust 版專用）；關掉時資料夾樹往上補滿，說明按鈕移到右上角
    pub show_brand: bool,
    /// 側欄的圖示換成自己的圖片（存在設定檔旁的 `brand::FILE_NAME`；Rust 版專用）
    pub custom_logo: bool,
    /// 圖示旁邊顯示「Stillfeather」字樣（Rust 版專用）；關掉時只有圖示，自訂圖片可以用整個標頭的寬度
    pub show_brand_name: bool,
    /// 側欄圖示的大小（百分比）與位置的偏移（邏輯像素，往右、往下是正的；Rust 版專用，見 brand::header）。
    /// 只是外觀：設定檔裡看不懂或超出範圍的值不會讓整個設定檔讀不進來，收進範圍內
    pub logo_size: u32,
    pub logo_offset_x: i32,
    pub logo_offset_y: i32,
    /// 自訂背景圖（圖片存在設定檔旁的 `background::FILE_NAME`；Rust 版專用）。和圖示一樣只是外觀：
    /// 看不懂或超出範圍的值收進範圍內
    pub background: crate::background::Look,
    /// 上次開啟的是哪一版（Rust 版專用）：更新後第一次開啟時提示新功能（見 whatsnew.rs）。舊的設定檔沒有
    pub last_version: Option<String>,
    /// 主視窗顯示「三個小技巧」卡片，按 × 關掉後不再顯示（Rust 版專用）。全新安裝是 true；
    /// 舊的設定檔沒有這一項，當成已經看過（已經在用的人不再提示）
    pub welcome_tips: bool,
    /// 預設的資料夾（使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive）已經加進 `favorites`（Rust 版專用；
    /// 見 sidebar::seed_pins）。沒有這一項時（全新安裝、舊的設定檔）開啟時加一次，之後可以自由排序、取消釘選
    pub default_pins: bool,
    /// iCloud 雲碟已經加進過常用位置（之後取消釘選就不再加回來）
    pub icloud_pinned: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme_mode: ThemeMode::System,
            theme: crate::themes::DEFAULT.to_string(),
            accent_color: None,
            background_color: None,
            sidebar_width: 240,
            split_percent: 50,
            compact_rows: false,
            show_extensions: true,
            icon_marks: true,
            show_hidden: false,
            preview: true,
            image_preview: true,
            pdf_preview: true,
            space_preview: false,
            favorites: Vec::new(),
            bookmark_groups: Vec::new(),
            sidebar_order: Vec::new(),
            collapsed_sections: Vec::new(),
            recent_searches: Vec::new(),
            shortcuts: Vec::new(),
            double_click_up: true,
            personalize_collapsed: false,
            view_mode: ViewMode::Details,
            update_reminders: true,
            update_beta: false,
            startup: Startup::Restore,
            startup_folders: Vec::new(),
            start_folder: None,
            sidebar_collapsed: false,
            sidebar_drive_space: true,
            sidebar_compact: false,
            drives_collapsed: false,
            toolbar_collapsed: false,
            second_pane: SecondPane::Last,
            second_pane_folder: None,
            new_tab: NewTab::Current,
            preview_pane: false,
            preview_pane_width: PANE_DEFAULT,
            preview_pane_hidden: Vec::new(),
            preview_downloaded: false,
            compact_menu: false,
            compact_show: Vec::new(),
            compact_hide: Vec::new(),
            rail_icon_size: 100,
            tree_icon_size: 100,
            windows_icons: false,
            custom_icons: false,
            status_views: STATUS_VIEWS_DEFAULT.to_vec(),
            media_folder_icons: true,
            show_folder_sizes: false,
            language: Language::System,
            folders_on_top: false,
            text_size: 100,
            icon_size: 100,
            menu_size: 100,
            name_width: 0,
            name_width_dual: 0,
            hidden_columns: Vec::new(),
            note_width: 0,
            note_width_dual: 0,
            column_widths: Vec::new(),
            column_widths_dual: Vec::new(),
            show_brand: true,
            custom_logo: false,
            show_brand_name: true,
            logo_size: crate::brand::SIZE_DEFAULT,
            logo_offset_x: 0,
            logo_offset_y: 0,
            background: crate::background::Look::default(),
            last_version: None,
            welcome_tips: true,
            default_pins: false,
            icloud_pinned: false,
        }
    }
}

/// `#RRGGBB` → (r, g, b)
pub fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

pub fn color_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn string_lists(root: &Value, key: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let Some(value) = root.get(key) else { return Ok(Vec::new()) };
    let Value::Obj(entries) = value else { return Err(format!("Invalid {key}")) };
    entries.iter().map(|(name, value)| {
        let Value::Arr(list) = value else { return Err(format!("Invalid {key}: {name}")) };
        let strings = list.iter().map(|v| match v {
            Value::Str(s) => Ok(s.clone()),
            _ => Err(format!("Invalid {key}: {name}")),
        }).collect::<Result<Vec<_>, _>>()?;
        Ok((name.clone(), strings))
    }).collect()
}

fn encode_strings(list: &[String]) -> String {
    format!("[{}]", list.iter().map(|v| json::quote(v)).collect::<Vec<_>>().join(", "))
}

/// 精簡選單的項目代號清單：只是外觀，看不懂的部分略過
fn menu_keys(root: &Value, key: &str) -> Vec<String> {
    let Some(Value::Arr(items)) = root.get(key) else { return Vec::new() };
    let keys = items.iter().filter_map(|v| match v {
        Value::Str(v) if !v.is_empty() && v.chars().count() <= menufilter::MAX_LEN + 2 => Some(v.clone()),
        _ => None,
    });
    keys.take(menufilter::MAX_KNOWN).collect()
}

fn encode_lists(entries: &[(String, Vec<String>)]) -> String {
    let fields = entries.iter().map(|(key, values)| {
        let values = values.iter().map(|v| json::quote(v)).collect::<Vec<_>>().join(", ");
        format!("{}: [{values}]", json::quote(key))
    }).collect::<Vec<_>>().join(", ");
    format!("{{{fields}}}")
}

impl Settings {
    fn group_names(&self) -> Vec<&str> {
        self.bookmark_groups.iter().map(|(n, _)| n.as_str()).collect()
    }

    /// 側欄由上到下的大標籤（常用位置、自訂標籤、磁碟）
    pub fn sidebar_sections(&self) -> Vec<Section> {
        sidebar::sections(&self.sidebar_order, &self.group_names())
    }

    pub fn set_sidebar_sections(&mut self, sections: &[Section]) {
        self.sidebar_order = sidebar::order_names(sections, &self.group_names());
    }

    /// 新增自訂標籤，放在 `after` 那個標籤的下面（None：磁碟前面）。名稱有問題時回傳原因。
    pub fn add_group(&mut self, name: &str, after: Option<Section>) -> Result<usize, String> {
        let name = name.trim();
        if self.bookmark_groups.len() >= sidebar::MAX_GROUPS {
            return Err(trf!("側欄最多 {} 個自訂標籤。", "Up to {} custom sections are allowed.", "カスタムセクションは最大 {} 個までです。", sidebar::MAX_GROUPS));
        }
        if let Some(e) = sidebar::name_error(name, &self.group_names(), None) {
            return Err(e);
        }
        let mut sections = self.sidebar_sections();
        let index = self.bookmark_groups.len();
        self.bookmark_groups.push((name.to_string(), Vec::new()));
        let at = match after.and_then(|a| sections.iter().position(|s| *s == a)) {
            Some(i) => i + 1,
            None => sections.iter().position(|s| *s == Section::Drives).unwrap_or(sections.len()),
        };
        sections.insert(at, Section::Group(index));
        self.set_sidebar_sections(&sections);
        Ok(index)
    }

    pub fn rename_group(&mut self, index: usize, name: &str) -> Result<(), String> {
        let name = name.trim();
        if index >= self.bookmark_groups.len() {
            return Ok(());
        }
        if let Some(e) = sidebar::name_error(name, &self.group_names(), Some(index)) {
            return Err(e);
        }
        let sections = self.sidebar_sections();
        let collapsed = self.is_collapsed(Section::Group(index));
        self.set_collapsed(Section::Group(index), false);
        self.bookmark_groups[index].0 = name.to_string();
        self.set_sidebar_sections(&sections);
        self.set_collapsed(Section::Group(index), collapsed);
        Ok(())
    }

    /// 設定檔裡代表這個大標籤的名稱
    fn section_name(&self, section: Section) -> Option<String> {
        sidebar::order_names(&[section], &self.group_names()).into_iter().next()
    }

    /// 這個大標籤收起來了
    pub fn is_collapsed(&self, section: Section) -> bool {
        self.section_name(section).is_some_and(|n| self.collapsed_sections.iter().any(|c| c.to_lowercase() == n.to_lowercase()))
    }

    /// 記下大標籤收起來或展開；回傳有沒有變
    pub fn set_collapsed(&mut self, section: Section, collapsed: bool) -> bool {
        if self.is_collapsed(section) == collapsed {
            return false;
        }
        let Some(name) = self.section_name(section) else { return false };
        if collapsed {
            self.collapsed_sections.push(name);
        } else {
            self.collapsed_sections.retain(|c| c.to_lowercase() != name.to_lowercase());
        }
        true
    }

    /// 刪除自訂標籤：裡面的資料夾移回「常用位置」（資料夾本身與釘選都還在）
    pub fn remove_group(&mut self, index: usize) {
        if index >= self.bookmark_groups.len() {
            return;
        }
        self.set_collapsed(Section::Group(index), false);
        let sections: Vec<Section> = self
            .sidebar_sections()
            .into_iter()
            .filter(|s| *s != Section::Group(index))
            .map(|s| match s {
                Section::Group(i) if i > index => Section::Group(i - 1),
                other => other,
            })
            .collect();
        self.bookmark_groups.remove(index);
        self.set_sidebar_sections(&sections);
    }

    /// 把資料夾放進第 `group` 個自訂標籤（None：移回「常用位置」）；不在常用位置的不動
    pub fn move_bookmark(&mut self, path: &str, group: Option<usize>) {
        for (_, members) in &mut self.bookmark_groups {
            members.retain(|p| !paths::eq_ignore_case(p, path));
        }
        if let Some((_, members)) = group.and_then(|g| self.bookmark_groups.get_mut(g)) {
            members.push(path.to_string());
        }
    }

    /// 把 `folders`（例如檔案總管「快速存取」裡釘選的）照順序加到常用位置的最後面，已經釘選的略過。
    /// 回傳（加進去的, 因為滿了沒加的數目）
    pub fn add_pins(&mut self, folders: &[String]) -> (Vec<String>, usize) {
        let (mut added, mut full) = (Vec::new(), 0);
        for folder in folders {
            let path = paths::trim_end_sep(folder);
            if !(paths::is_fully_qualified(path) || paths::unc_server(path).is_some()) || self.favorites.iter().any(|f| paths::eq_ignore_case(paths::trim_end_sep(f), path)) {
                continue;
            }
            if self.favorites.len() >= MAX_FAVORITES {
                full += 1;
                continue;
            }
            self.favorites.push(path.to_string());
            added.push(path.to_string());
        }
        (added, full)
    }

    /// 側欄把一個資料夾拖到常用位置的另一個釘選上：兩個組成一個新標籤（放在常用位置下面），`target` 在上
    pub fn group_pins(&mut self, name: &str, target: &str, dragged: &str) -> Result<usize, String> {
        if paths::eq_ignore_case(target, dragged) {
            return Err(tr!("要兩個不同的資料夾才能組成標籤。", "A section needs two different folders.", "セクションには異なる2つのフォルダーが必要です。").to_string());
        }
        let mut next = self.clone();
        let index = next.add_group(name, Some(Section::Favorites))?;
        for path in [target, dragged] {
            sidebar::place_pin(&mut next.favorites, &mut next.bookmark_groups, path, Some(index), usize::MAX);
        }
        if next.favorites.len() > MAX_FAVORITES {
            return Err(trf!("常用位置最多 {MAX_FAVORITES} 個。", "Up to {MAX_FAVORITES} favorites are allowed.", "お気に入りは最大 {MAX_FAVORITES} 個までです。"));
        }
        *self = next;
        Ok(index)
    }

    /// 資料夾在哪個自訂標籤裡（None：在「常用位置」或沒有釘選）
    pub fn group_of(&self, path: &str) -> Option<usize> {
        self.bookmark_groups.iter().position(|(_, members)| members.iter().any(|p| paths::eq_ignore_case(p, path)))
    }

    /// 與 C# `SettingsService.Validate` 相同的規則；常用位置會去除重複（不分大小寫）。
    pub fn validate(&mut self) -> Result<(), String> {
        if !(SIDEBAR_MIN..=SIDEBAR_MAX).contains(&self.sidebar_width) {
            return Err(trf!("側欄寬度需介於 {SIDEBAR_MIN} 與 {SIDEBAR_MAX}。", "The sidebar width must be between {SIDEBAR_MIN} and {SIDEBAR_MAX}.", "サイドバーの幅は {SIDEBAR_MIN} から {SIDEBAR_MAX} の間にしてください。"));
        }
        if !(SPLIT_MIN..=SPLIT_MAX).contains(&self.split_percent) {
            return Err(trf!("左欄比例需介於 {SPLIT_MIN}% 與 {SPLIT_MAX}%。", "The left pane ratio must be between {SPLIT_MIN}% and {SPLIT_MAX}%.", "左ペインの割合は {SPLIT_MIN}% から {SPLIT_MAX}% の間にしてください。"));
        }
        for c in [&self.accent_color, &self.background_color].into_iter().flatten() {
            if parse_color(c).is_none() {
                return Err(tr!("自訂顏色必須是 #RRGGBB，或留白使用預設。", "Custom colors must be #RRGGBB, or leave them blank to use the default.", "カスタムカラーは#RRGGBB形式にしてください。空欄の場合は既定値が使用されます。").to_string());
            }
        }
        if !(TEXT_SIZE_MIN..=TEXT_SIZE_MAX).contains(&self.text_size) {
            return Err(trf!("文字大小需介於 {TEXT_SIZE_MIN}% 與 {TEXT_SIZE_MAX}%。", "The text size must be between {TEXT_SIZE_MIN}% and {TEXT_SIZE_MAX}%.", "テキストサイズは {TEXT_SIZE_MIN}% から {TEXT_SIZE_MAX}% の間にしてください。"));
        }
        if self.favorites.len() > MAX_FAVORITES {
            return Err(trf!("常用位置最多 {MAX_FAVORITES} 個。", "Up to {MAX_FAVORITES} favorites are allowed.", "お気に入りは最大 {MAX_FAVORITES} 個までです。"));
        }
        // 網路上的電腦（`\\nas`，列出它分享的資料夾）也能釘選
        if self.favorites.iter().any(|p| p.trim().is_empty() || !(paths::is_fully_qualified(p) || paths::unc_server(p).is_some())) {
            return Err(tr!("常用位置必須是完整資料夾路徑。", "Favorites must be full folder paths.", "Favoritesはフォルダーの完全なパスである必要があります。").to_string());
        }
        let mut unique: Vec<String> = Vec::with_capacity(self.favorites.len());
        for f in self.favorites.drain(..) {
            if !unique.iter().any(|u| paths::eq_ignore_case(u, &f)) {
                unique.push(f);
            }
        }
        self.favorites = unique;
        self.startup_folders = clean_startup_folders(std::mem::take(&mut self.startup_folders));
        Ok(())
    }

    pub fn from_json(text: &str) -> Result<Settings, String> {
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(tr!("設定檔超過大小限制。", "The settings file is larger than the size limit.", "設定ファイルがサイズ制限を超えています。").to_string());
        }
        let root = json::parse(text)?;
        if !matches!(root, Value::Obj(_)) {
            return Err(tr!("設定檔內容必須是 JSON 物件。", "The settings file must contain a JSON object.", "設定ファイルにはJSONオブジェクトが含まれている必要があります。").to_string());
        }
        let mut s = Settings::default();
        if let Some(v) = root.get("ThemeMode") {
            match v {
                Value::Str(m) => {
                    s.theme_mode = ThemeMode::parse(m).ok_or(tr!("主題模式必須為跟隨系統、淺色或深色。", "The theme must be System, Light or Dark.", "テーマは、システム、ライト、ダークのいずれかである必要があります。"))?;
                }
                Value::Null => {}
                _ => return Err(tr!("ThemeMode 必須是字串。", "ThemeMode must be a string.", "ThemeModeは文字列である必要があります。").into()),
            }
        }
        match root.get("Theme") {
            None | Some(Value::Null) => {}
            // 不認得的主題（更新的版本加的）照樣保留，顯示時用預設主題
            Some(Value::Str(t)) if !t.trim().is_empty() => s.theme = t.trim().to_string(),
            Some(Value::Str(_)) => {}
            Some(_) => return Err(tr!("Theme 必須是字串。", "Theme must be a string.", "Themeは文字列である必要があります。").into()),
        }
        s.accent_color = opt_string(&root, "AccentColor")?;
        s.background_color = opt_string(&root, "BackgroundColor")?;
        if let Some(n) = opt_int(&root, "SidebarWidth")? {
            s.sidebar_width = n;
        }
        if let Some(n) = opt_int(&root, "SplitPercent")? {
            s.split_percent = n;
        }
        if let Some(n) = opt_int(&root, "TextSize")? {
            s.text_size = n.max(0) as u32;
        }
        let mut restore_tabs = true;
        for (key, slot) in [
            ("CompactRows", &mut s.compact_rows),
            ("ShowExtensions", &mut s.show_extensions),
            ("IconMarks", &mut s.icon_marks),
            ("ShowHidden", &mut s.show_hidden),
            ("Preview", &mut s.preview),
            ("ImagePreview", &mut s.image_preview),
            ("PdfPreview", &mut s.pdf_preview),
            ("SpacePreview", &mut s.space_preview),
            ("DoubleClickUp", &mut s.double_click_up),
            ("PersonalizeCollapsed", &mut s.personalize_collapsed),
            ("UpdateReminders", &mut s.update_reminders),
            ("UpdateBeta", &mut s.update_beta),
            ("RestoreTabs", &mut restore_tabs),
            ("MediaFolderIcons", &mut s.media_folder_icons),
            ("ShowFolderSizes", &mut s.show_folder_sizes),
            ("FoldersOnTop", &mut s.folders_on_top),
            ("ShowBrand", &mut s.show_brand),
            ("CustomLogo", &mut s.custom_logo),
        ] {
            match root.get(key) {
                None | Some(Value::Null) => {}
                Some(Value::Bool(b)) => *slot = *b,
                Some(_) => return Err(trf!("{key} 必須是 true 或 false。", "{key} must be true or false.", "{key} はtrueまたはfalseである必要があります。")),
            }
        }
        match root.get("Language") {
            None | Some(Value::Null) => {}
            // 不認得的語言（例如更新的版本加的）當成跟隨系統，不讓整個設定檔讀不進來
            Some(Value::Str(l)) => s.language = Language::parse(l).unwrap_or_default(),
            Some(_) => return Err(tr!("Language 必須是字串。", "Language must be a string.", "Languageは文字列でなければなりません。").into()),
        }
        match root.get("ViewMode") {
            None | Some(Value::Null) => {}
            Some(Value::Str(m)) => s.view_mode = ViewMode::parse(m).ok_or(tr!("ViewMode 不是可用的檢視模式。", "ViewMode isn't an available view.", "ViewModeは利用できる表示方法ではありません。"))?,
            Some(_) => return Err(tr!("ViewMode 必須是字串。", "ViewMode must be a string.", "ViewModeは文字列でなければなりません。").into()),
        }
        match root.get("Favorites") {
            None | Some(Value::Null) => {}
            Some(Value::Arr(items)) => {
                for item in items {
                    match item {
                        Value::Str(p) => s.favorites.push(p.clone()),
                        _ => return Err(tr!("常用位置必須是字串陣列。", "Favorites must be an array of strings.", "Favoritesは文字列の配列である必要があります。").into()),
                    }
                }
            }
            Some(_) => return Err(tr!("常用位置必須是字串陣列。", "Favorites must be an array of strings.", "Favoritesは文字列の配列である必要があります。").into()),
        }
        s.bookmark_groups = string_lists(&root, "BookmarkGroups")?;
        match root.get("SidebarOrder") {
            None | Some(Value::Null) => {}
            Some(Value::Arr(items)) => {
                for item in items.iter().take(sidebar::MAX_GROUPS + 2) {
                    if let Value::Str(name) = item {
                        s.sidebar_order.push(name.clone());
                    }
                }
            }
            Some(_) => return Err(tr!("SidebarOrder 必須是字串陣列。", "SidebarOrder must be an array of strings.", "SidebarOrderは文字列の配列である必要があります。").into()),
        }
        // 收起來的標籤只是外觀：看不懂就當成都展開
        if let Some(Value::Arr(items)) = root.get("CollapsedSections") {
            for item in items.iter().take(sidebar::MAX_GROUPS + 2) {
                if let Value::Str(name) = item {
                    s.collapsed_sections.push(name.clone());
                }
            }
        }
        // 最近搜尋只是方便用的紀錄：看不懂的那一筆略過，不讓整個設定檔讀不進來
        s.recent_searches = recent::from_json(root.get("RecentSearches"));
        // 沒有這一項（舊的設定檔）：已經在用的人，不再顯示小技巧
        s.welcome_tips = matches!(root.get("WelcomeTips"), Some(Value::Bool(true)));
        s.default_pins = matches!(root.get("DefaultPins"), Some(Value::Bool(true)));
        s.icloud_pinned = matches!(root.get("ICloudPinned"), Some(Value::Bool(true)));
        // 側欄圖示的名稱、大小與位置：只是外觀，看不懂就用預設值，超出範圍的收進範圍內
        if let Some(Value::Bool(b)) = root.get("ShowBrandName") {
            s.show_brand_name = *b;
        }
        let int = |key: &str| match root.get(key) {
            Some(Value::Num(n)) if n.fract() == 0.0 && n.abs() < 1e9 => Some(*n as i64),
            _ => None,
        };
        if let Some(n) = int("IconSize") {
            s.icon_size = n.clamp(ICON_SIZE_MIN as i64, ICON_SIZE_MAX as i64) as u32;
        }
        if let Some(n) = int("MenuSize") {
            s.menu_size = n.clamp(MENU_SIZE_MIN as i64, MENU_SIZE_MAX as i64) as u32;
        }
        let name_width = |key| int(key).map_or(0, |n| if n <= 0 { 0 } else { n.clamp(NAME_WIDTH_MIN as i64, NAME_WIDTH_MAX as i64) as i32 });
        s.name_width = name_width("NameWidth");
        s.name_width_dual = name_width("NameWidthDual");
        s.note_width = name_width("NoteWidth");
        s.note_width_dual = name_width("NoteWidthDual");
        let column_widths = |key| match root.get(key) {
            Some(Value::Obj(items)) => clean_column_widths(items.iter().filter_map(|(k, v)| match v {
                Value::Num(n) => sorting::column_from_key(k).map(|c| (c, *n as i32)),
                _ => None,
            })),
            _ => Vec::new(),
        };
        s.column_widths = column_widths("ColumnWidths");
        s.column_widths_dual = column_widths("ColumnWidthsDual");
        // 不顯示的欄位只是外觀：看不懂的略過
        if let Some(Value::Arr(items)) = root.get("HiddenColumns") {
            s.hidden_columns = clean_hidden_columns(items.iter().filter_map(|v| match v {
                Value::Str(name) => sorting::column_from_key(name),
                _ => None,
            }));
        }
        if let Some(n) = int("LogoSize") {
            s.logo_size = n.clamp(crate::brand::SIZE_MIN as i64, crate::brand::SIZE_MAX as i64) as u32;
        }
        if let Some(n) = int("LogoOffsetX") {
            s.logo_offset_x = n.clamp(crate::brand::OFFSET_X_MIN as i64, crate::brand::OFFSET_X_MAX as i64) as i32;
        }
        if let Some(n) = int("LogoOffsetY") {
            s.logo_offset_y = n.clamp(crate::brand::OFFSET_Y_MIN as i64, crate::brand::OFFSET_Y_MAX as i64) as i32;
        }
        {
            use crate::background::{self as bg, Align};
            s.background.enabled = matches!(root.get("Background"), Some(Value::Bool(true)));
            if let Some(n) = int("BackgroundOpacity") {
                s.background.opacity = n.clamp(bg::OPACITY_MIN as i64, bg::OPACITY_MAX as i64) as u32;
            }
            if let Some(n) = int("BackgroundBlur") {
                s.background.blur = n.clamp(0, bg::BLUR_MAX as i64) as u32;
            }
            if let Some(Value::Str(k)) = root.get("BackgroundAlign") {
                s.background.align = Align::parse(k);
            }
            s.background.title_bar = !matches!(root.get("BackgroundTitleBar"), Some(Value::Bool(false)));
            s.background.title_blur = int("BackgroundTitleBlur").map(|n| n.clamp(0, bg::BLUR_MAX as i64) as u32);
        }
        // 起始畫面：舊的設定檔只有 RestoreTabs（開著是上次的分頁，關著是起始資料夾）
        s.startup = match root.get("Startup") {
            Some(Value::Str(v)) => Startup::parse(v),
            _ => None,
        }
        .unwrap_or(if restore_tabs { Startup::Restore } else { Startup::Home });
        if let Some(Value::Arr(items)) = root.get("StartupFolders") {
            s.startup_folders = clean_startup_folders(items.iter().filter_map(|v| match v {
                Value::Str(p) => Some(p.clone()),
                _ => None,
            }));
        }
        // 起始資料夾：看不懂就當成沒有指定（使用者資料夾），不讓整個設定檔讀不進來
        if let Some(Value::Str(v)) = root.get("StartFolder") {
            if !v.trim().is_empty() {
                s.start_folder = Some(v.clone());
            }
        }
        // 收合側欄與狀態列的檢視按鈕只是外觀：看不懂就用預設值
        s.sidebar_collapsed = matches!(root.get("SidebarCollapsed"), Some(Value::Bool(true)));
        s.sidebar_drive_space = !matches!(root.get("SidebarDriveSpace"), Some(Value::Bool(false)));
        s.sidebar_compact = matches!(root.get("SidebarCompact"), Some(Value::Bool(true)));
        s.drives_collapsed = matches!(root.get("DrivesCollapsed"), Some(Value::Bool(true)));
        s.toolbar_collapsed = matches!(root.get("ToolbarCollapsed"), Some(Value::Bool(true)));
        // 第二欄的位置：看不懂就沿用上次
        if let Some(Value::Str(v)) = root.get("SecondPane") {
            s.second_pane = SecondPane::parse(v).unwrap_or_default();
        }
        if let Some(Value::Str(v)) = root.get("NewTab") {
            s.new_tab = NewTab::parse(v).unwrap_or_default();
        }
        s.preview_pane = matches!(root.get("PreviewPane"), Some(Value::Bool(true)));
        if let Some(n) = int("PreviewPaneWidth") {
            s.preview_pane_width = n.clamp(PANE_MIN as i64, PANE_MAX as i64) as i32;
        }
        if let Some(Value::Arr(items)) = root.get("PreviewPaneHidden") {
            s.preview_pane_hidden = clean_pane_hidden(items.iter().filter_map(|v| match v {
                Value::Str(v) => PaneItem::parse(v),
                _ => None,
            }));
        }
        s.preview_downloaded = matches!(root.get("PreviewDownloaded"), Some(Value::Bool(true)));
        if let Some(Value::Str(v)) = root.get("SecondPaneFolder") {
            if !v.trim().is_empty() {
                s.second_pane_folder = Some(v.clone());
            }
        }
        s.windows_icons = matches!(root.get("WindowsIcons"), Some(Value::Bool(true)));
        s.custom_icons = matches!(root.get("CustomIcons"), Some(Value::Bool(true)));
        if let Some(n) = int("SidebarOpenIconSize") {
            s.tree_icon_size = n.clamp(RAIL_SIZE_MIN as i64, RAIL_SIZE_MAX as i64) as u32;
        }
        if let Some(n) = int("SidebarIconSize") {
            s.rail_icon_size = n.clamp(RAIL_SIZE_MIN as i64, RAIL_SIZE_MAX as i64) as u32;
        }
        if let Some(Value::Arr(items)) = root.get("StatusViews") {
            s.status_views = clean_status_views(items.iter().filter_map(|v| match v {
                Value::Str(name) => ViewMode::parse(name),
                _ => None,
            }));
        }
        // 上次開啟的版本只用來提示新功能：看不懂就當成沒有
        if let Some(Value::Str(v)) = root.get("LastVersion") {
            if !v.trim().is_empty() {
                s.last_version = Some(v.trim().to_string());
            }
        }
        s.compact_menu = matches!(root.get("CompactMenu"), Some(Value::Bool(true)));
        s.compact_show = menu_keys(&root, "CompactMenuShow");
        s.compact_hide = menu_keys(&root, "CompactMenuHide");
        s.shortcuts = string_lists(&root, "Shortcuts")?;
        s.validate()?;
        Ok(s)
    }

    pub fn to_json(&self) -> String {
        // 沒用過背景圖的人設定檔不變
        let bg = &self.background;
        let background = if *bg == Default::default() {
            String::new()
        } else {
            // 和背景相同時不寫
            let title_blur = bg.title_blur.map_or(String::new(), |n| format!("\n  \"BackgroundTitleBlur\": {n},"));
            format!("\n  \"Background\": {},\n  \"BackgroundOpacity\": {},\n  \"BackgroundBlur\": {},\n  \"BackgroundAlign\": {},\n  \"BackgroundTitleBar\": {},{title_blur}", bg.enabled, bg.opacity, bg.blur, json::quote(bg.align.key()), bg.title_bar)
        };
        // 沒開的人設定檔不變
        let background = if self.update_beta { format!("{background}\n  \"UpdateBeta\": true,") } else { background };
        let startup_folders = format!("[{}]", self.startup_folders.iter().map(|f| json::quote(f)).collect::<Vec<_>>().join(", "));
        let sidebar_order = format!("[{}]", self.sidebar_order.iter().map(|n| json::quote(n)).collect::<Vec<_>>().join(", "));
        let collapsed = format!("[{}]", self.collapsed_sections.iter().map(|n| json::quote(n)).collect::<Vec<_>>().join(", "));
        let views = format!("[{}]", self.status_views.iter().map(|m| json::quote(m.as_str())).collect::<Vec<_>>().join(", "));
        let columns = |w: &ColumnWidths| format!("{{{}}}", w.iter().filter_map(|&(c, w)| sorting::column_key(c).map(|k| format!("{}: {w}", json::quote(k)))).collect::<Vec<_>>().join(", "));
        let hidden = format!("[{}]", self.hidden_columns.iter().filter_map(|c| sorting::column_key(*c)).map(json::quote).collect::<Vec<_>>().join(", "));
        let pane_hidden = format!("[{}]", self.preview_pane_hidden.iter().map(|i| json::quote(i.as_str())).collect::<Vec<_>>().join(", "));
        let opt = |v: &Option<String>| v.as_deref().map(json::quote).unwrap_or_else(|| "null".to_string());
        let favorites = if self.favorites.is_empty() {
            "[]".to_string()
        } else {
            let items: Vec<String> = self.favorites.iter().map(|f| format!("    {}", json::quote(f))).collect();
            format!("[\n{}\n  ]", items.join(",\n"))
        };
        format!(
            "{{\n  \"ThemeMode\": {},\n  \"Theme\": {},\n  \"AccentColor\": {},\n  \"BackgroundColor\": {},\n  \"SidebarWidth\": {},\n  \"SplitPercent\": {},\n  \"CompactRows\": {},\n  \"ShowExtensions\": {},\n  \"IconMarks\": {},\n  \"ShowHidden\": {},\n  \"Preview\": {},\n  \"ImagePreview\": {},\n  \"PdfPreview\": {},\n  \"SpacePreview\": {},\n  \"PersonalizeCollapsed\": {},\n  \"ViewMode\": {},\n  \"UpdateReminders\": {},\n  \"RestoreTabs\": {},\n  \"Startup\": {},\n  \"StartupFolders\": {},\n  \"StartFolder\": {},\n  \"SidebarCollapsed\": {},\n  \"SidebarDriveSpace\": {},\n  \"SidebarCompact\": {},\n  \"DrivesCollapsed\": {},\n  \"ToolbarCollapsed\": {},\n  \"SecondPane\": {},\n  \"SecondPaneFolder\": {},\n  \"NewTab\": {},\n  \"PreviewPane\": {},\n  \"PreviewPaneWidth\": {},\n  \"PreviewPaneHidden\": {},\n  \"PreviewDownloaded\": {},\n  \"SidebarIconSize\": {},\n  \"SidebarOpenIconSize\": {},\n  \"WindowsIcons\": {},\n  \"CustomIcons\": {},\n  \"StatusViews\": {},\n  \"MediaFolderIcons\": {},\n  \"ShowFolderSizes\": {},\n  \"Language\": {},\n  \"FoldersOnTop\": {},\n  \"TextSize\": {},\n  \"IconSize\": {},\n  \"MenuSize\": {},\n  \"NameWidth\": {},\n  \"NameWidthDual\": {},\n  \"HiddenColumns\": {},\n  \"NoteWidth\": {},\n  \"NoteWidthDual\": {},\n  \"ColumnWidths\": {},\n  \"ColumnWidthsDual\": {},\n  \"ShowBrand\": {},\n  \"CustomLogo\": {},\n  \"ShowBrandName\": {},\n  \"LogoSize\": {},\n  \"LogoOffsetX\": {},\n  \"LogoOffsetY\": {},{}\n  \"LastVersion\": {},\n  \"WelcomeTips\": {},\n  \"DefaultPins\": {},\n  \"ICloudPinned\": {},\n  \"BookmarkGroups\": {},\n  \"SidebarOrder\": {},\n  \"CollapsedSections\": {},\n  \"RecentSearches\": {},\n  \"CompactMenu\": {},\n  \"CompactMenuShow\": {},\n  \"CompactMenuHide\": {},\n  \"DoubleClickUp\": {},\n  \"Shortcuts\": {},\n  \"Favorites\": {}\n}}",
            json::quote(self.theme_mode.as_str()),
            json::quote(&self.theme),
            opt(&self.accent_color),
            opt(&self.background_color),
            self.sidebar_width,
            self.split_percent,
            self.compact_rows,
            self.show_extensions,
            self.icon_marks,
            self.show_hidden,
            self.preview,
            self.image_preview,
            self.pdf_preview,
            self.space_preview,
            self.personalize_collapsed,
            json::quote(self.view_mode.as_str()),
            self.update_reminders,
            // 舊版只看得懂這一項
            self.startup == Startup::Restore,
            json::quote(self.startup.as_str()),
            startup_folders,
            opt(&self.start_folder),
            self.sidebar_collapsed,
            self.sidebar_drive_space,
            self.sidebar_compact,
            self.drives_collapsed,
            self.toolbar_collapsed,
            json::quote(self.second_pane.as_str()),
            opt(&self.second_pane_folder),
            json::quote(self.new_tab.as_str()),
            self.preview_pane,
            self.preview_pane_width,
            pane_hidden,
            self.preview_downloaded,
            self.rail_icon_size,
            self.tree_icon_size,
            self.windows_icons,
            self.custom_icons,
            views,
            self.media_folder_icons,
            self.show_folder_sizes,
            json::quote(self.language.as_str()),
            self.folders_on_top,
            self.text_size,
            self.icon_size,
            self.menu_size,
            self.name_width,
            self.name_width_dual,
            hidden,
            self.note_width,
            self.note_width_dual,
            columns(&self.column_widths),
            columns(&self.column_widths_dual),
            self.show_brand,
            self.custom_logo,
            self.show_brand_name,
            self.logo_size,
            self.logo_offset_x,
            self.logo_offset_y,
            background,
            opt(&self.last_version),
            self.welcome_tips,
            self.default_pins,
            self.icloud_pinned,
            encode_lists(&self.bookmark_groups),
            sidebar_order,
            collapsed,
            recent::to_json(&self.recent_searches),
            self.compact_menu,
            encode_strings(&self.compact_show),
            encode_strings(&self.compact_hide),
            self.double_click_up,
            encode_lists(&self.shortcuts),
            favorites
        )
    }
}

fn opt_string(root: &Value, key: &str) -> Result<Option<String>, String> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s.clone())),
        Some(_) => Err(trf!("{key} 必須是字串或 null。", "{key} must be a string or null.", "{key} は文字列またはnullである必要があります。")),
    }
}

impl Settings {
    /// 另一個程序（選擇器）存設定：只把那個程序改過的項目（`next` 和它上次讀到的 `base` 不一樣的）套到
    /// `current`（檔案目前的內容）上，主視窗在這段時間改的其他項目保留
    pub fn merge_changes(base: &Settings, next: &Settings, current: &Settings) -> Result<Settings, String> {
        let items = |s: &Settings| {
            json::parse(&s.to_json()).map(|v| match v {
                Value::Obj(items) => items,
                _ => Vec::new(),
            })
        };
        let (base, next, mut merged) = (items(base)?, items(next)?, items(current)?);
        for (key, value) in next {
            if base.iter().any(|(k, v)| *k == key && *v == value) {
                continue;
            }
            match merged.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => merged.push((key, value)),
            }
        }
        Settings::from_json(&json::write(&Value::Obj(merged)))
    }
}

fn opt_int(root: &Value, key: &str) -> Result<Option<i32>, String> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Num(n)) if n.fract() == 0.0 && n.abs() < 1e9 => Ok(Some(*n as i32)),
        Some(_) => Err(trf!("{key} 必須是整數。", "{key} must be an integer.", "{key} は整数である必要があります。")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_explorer_pins() {
        let mut s = Settings { favorites: vec![r"C:\Users\a\Desktop".into()], ..Settings::default() };
        let (added, full) = s.add_pins(&[r"c:\users\a\desktop".into(), r"C:\Users\a\可憐\".into(), r"D:\".into(), r"\\nas\share".into(), "::{20D04FE0}".into(), r"d:\".into()]);
        assert_eq!(added, [r"C:\Users\a\可憐", r"D:\", r"\\nas\share"]);
        assert_eq!(full, 0);
        assert_eq!(s.favorites.len(), 4);
        // 滿了就不再加，回報沒加幾個
        s.favorites = (0..MAX_FAVORITES - 1).map(|i| format!(r"C:\p{i}")).collect();
        let (added, full) = s.add_pins(&[r"C:\x".into(), r"C:\y".into(), r"C:\z".into()]);
        assert_eq!((added.len(), full), (1, 2));
        assert!(s.validate().is_ok());
    }

    #[test]
    fn dragging_a_pin_onto_another_makes_a_section() {
        let mut s = Settings::default();
        s.favorites = vec![r"C:\a".into(), r"C:\b".into(), r"C:\c".into()];
        s.add_group("舊的", None).unwrap();
        sidebar::place_pin(&mut s.favorites, &mut s.bookmark_groups, r"C:\c", Some(0), usize::MAX);
        // 常用位置的 c（舊的標籤裡）拖到 a 上：新標籤在常用位置下面，a 在上
        let index = s.group_pins("新標籤", r"C:\a", r"C:\c").unwrap();
        assert_eq!(index, 1);
        assert_eq!(s.bookmark_groups[1], ("新標籤".to_string(), vec![r"C:\a".to_string(), r"C:\c".to_string()]));
        assert!(s.bookmark_groups[0].1.is_empty());
        assert_eq!(sidebar::pins_in(&s.favorites, &s.bookmark_groups, Some(1)), [r"C:\a", r"C:\c"]);
        assert_eq!(sidebar::pins_in(&s.favorites, &s.bookmark_groups, None), [r"C:\b"]);
        assert_eq!(s.sidebar_sections()[..2], [Section::Favorites, Section::Group(1)]);
        assert!(s.validate().is_ok());
        // 還沒釘選的資料夾拖上去：一起釘選
        s.group_pins("又一個", r"C:\b", r"C:\new").unwrap();
        assert!(s.favorites.iter().any(|f| f == r"C:\new"));
        // 名稱重複、同一個資料夾：什麼都不改
        let before = s.clone();
        assert!(s.group_pins("新標籤", r"C:\x", r"C:\y").is_err());
        assert!(s.group_pins("第三個", r"C:\x", r"c:\X").is_err());
        assert_eq!(s, before);
    }

    #[test]
    fn defaults_roundtrip() {
        let s = Settings::default();
        let back = Settings::from_json(&s.to_json()).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn full_roundtrip_with_unicode() {
        let s = Settings {
            theme_mode: ThemeMode::Dark,
            theme: "sage".into(),
            accent_color: Some("#60CDFF".into()),
            background_color: None,
            sidebar_width: 260,
            split_percent: 40,
            compact_rows: true,
            show_extensions: false,
            icon_marks: false,
            show_hidden: true,
            preview: false,
            image_preview: false,
            pdf_preview: true,
            space_preview: true,
            double_click_up: false,
            favorites: vec!["C:\\Users\\pity0\\桌面\\專案".into(), "\\\\nas\\共用".into()],
            bookmark_groups: vec![("專案".into(), vec![r"\\nas\共用".into()])],
            sidebar_order: vec!["專案".into(), "::favorites".into(), "::drives".into()],
            collapsed_sections: vec!["::drives".into()],
            recent_searches: vec![crate::recent::RecentSearch {
                text: "報告".into(),
                global: false,
                recursive: false,
                category: crate::category::Category::Document,
                date: Some(crate::searchquery::DateSpec::ThisWeek),
                size: None,
            }],
            shortcuts: vec![("new-tab".into(), vec!["Ctrl+K".into()]), ("refresh".into(), vec![])],
            personalize_collapsed: true,
            view_mode: ViewMode::Tiles,
            update_reminders: false,
            update_beta: true,
            startup: Startup::Folders,
            startup_folders: vec![r"D:\工作".into(), paths::DRIVES_PAGE.into()],
            start_folder: Some(r"D:\工作".into()),
            sidebar_collapsed: true,
            sidebar_drive_space: false,
            sidebar_compact: true,
            drives_collapsed: true,
            toolbar_collapsed: true,
            second_pane: SecondPane::Folder,
            second_pane_folder: Some(paths::DRIVES_PAGE.into()),
            new_tab: NewTab::ThisPc,
            preview_pane: true,
            preview_pane_width: 420,
            preview_pane_hidden: vec![PaneItem::Created, PaneItem::Note],
            preview_downloaded: true,
            compact_menu: true,
            compact_show: vec!["note".into(), "n:\"a\"".into()],
            compact_hide: vec!["copy".into()],
            rail_icon_size: 150,
            tree_icon_size: 125,
            windows_icons: true,
            custom_icons: true,
            status_views: vec![ViewMode::Medium, ViewMode::Tiles],
            media_folder_icons: false,
            show_folder_sizes: true,
            language: Language::English,
            folders_on_top: true,
            text_size: 130,
            icon_size: 150,
            menu_size: 130,
            name_width: 640,
            name_width_dual: 300,
            hidden_columns: vec![sorting::COL_SIZE, sorting::COL_NOTE],
            note_width: 220,
            note_width_dual: 0,
            column_widths: vec![(sorting::COL_SIZE, 96), (sorting::COL_STATUS, 150)],
            column_widths_dual: vec![(sorting::COL_DUE, 88)],
            show_brand: false,
            custom_logo: true,
            show_brand_name: false,
            logo_size: 160,
            logo_offset_x: -6,
            logo_offset_y: 12,
            background: crate::background::Look { enabled: true, opacity: 72, blur: 35, align: crate::background::Align { x: 2, y: 0 }, title_bar: false, title_blur: Some(0) },
            last_version: Some("0.1.9".into()),
            welcome_tips: false,
            default_pins: true,
            icloud_pinned: true,
        };
        let text = s.to_json();
        assert!(text.contains("專案"));
        assert_eq!(Settings::from_json(&text).unwrap(), s);
    }

    #[test]
    fn column_widths_keep_only_real_ones() {
        let s = Settings::from_json("{\"ColumnWidths\": {\"status\": 5, \"Name\": 300, \"Note\": 300, \"Bogus\": 90, \"Size\": \"wide\", \"Due\": 0, \"Type\": 999999}}").unwrap();
        assert_eq!(s.column_widths, [(sorting::COL_TYPE, NAME_WIDTH_MAX), (sorting::COL_STATUS, COLUMN_WIDTH_MIN)]);
        assert!(s.column_widths_dual.is_empty());
        assert!(Settings::from_json("{\"ColumnWidths\": [1]}").unwrap().column_widths.is_empty());
    }

    #[test]
    fn hidden_columns_keep_only_real_ones() {
        let s = Settings::from_json("{\"HiddenColumns\": [\"note\", \"Name\", \"Bogus\", 3, \"Size\", \"Note\"], \"NoteWidth\": 5}").unwrap();
        assert_eq!(s.hidden_columns, [sorting::COL_SIZE, sorting::COL_NOTE]);
        assert_eq!(s.note_width, NAME_WIDTH_MIN);
        assert!(Settings::from_json("{\"HiddenColumns\": \"all\"}").unwrap().hidden_columns.is_empty());
    }

    #[test]
    fn logo_look_is_lenient() {
        // 超出範圍：收進範圍內；看不懂的型別：用預設值，不讓整個設定檔讀不進來
        let s = Settings::from_json("{\"LogoSize\": 5000, \"LogoOffsetX\": -900, \"LogoOffsetY\": 9999, \"ShowBrandName\": false}").unwrap();
        assert_eq!((s.logo_size, s.logo_offset_x, s.logo_offset_y, s.show_brand_name), (300, -16, 40, false));
        let s = Settings::from_json("{\"LogoSize\": \"big\", \"LogoOffsetX\": 1.5, \"LogoOffsetY\": null, \"ShowBrandName\": \"no\"}").unwrap();
        assert_eq!((s.logo_size, s.logo_offset_x, s.logo_offset_y, s.show_brand_name), (100, 0, 0, true));
    }

    #[test]
    fn background_is_lenient() {
        use crate::background::{Align, Look};
        let s = Settings::from_json(r#"{"Background": true, "BackgroundOpacity": 5, "BackgroundBlur": 900, "BackgroundTitleBlur": 900, "BackgroundAlign": "BottomRight"}"#).unwrap();
        assert_eq!(s.background, Look { enabled: true, opacity: 70, blur: 100, align: Align { x: 2, y: 2 }, title_bar: true, title_blur: Some(100) });
        let s = Settings::from_json(r#"{"BackgroundOpacity": 400, "BackgroundBlur": -3}"#).unwrap();
        assert_eq!(s.background, Look { opacity: 100, ..Look::default() });
        // 看不懂的型別：用預設值，不讓整個設定檔讀不進來
        let s = Settings::from_json(r#"{"Background": "yes", "BackgroundOpacity": "x", "BackgroundBlur": null, "BackgroundAlign": 4, "BackgroundTitleBar": 0, "BackgroundTitleBlur": "x"}"#).unwrap();
        assert_eq!(s.background, Look::default());
        // 標題列的模糊沒有另外調過時不寫
        let s = Settings { background: Look { enabled: true, ..Look::default() }, ..Settings::default() };
        assert!(!s.to_json().contains("BackgroundTitleBlur"));
        // 沒用過背景圖的設定檔不多寫東西
        assert!(!Settings::default().to_json().contains("Background\""));
        assert!(!Settings::default().to_json().contains("BackgroundOpacity"));
    }

    #[test]
    fn startup_follows_old_restore_tabs() {
        // 舊版只有 RestoreTabs：開著是上次的分頁，關著是起始資料夾
        assert_eq!(Settings::from_json("{}").unwrap().startup, Startup::Restore);
        assert_eq!(Settings::from_json("{\"RestoreTabs\": true}").unwrap().startup, Startup::Restore);
        assert_eq!(Settings::from_json("{\"RestoreTabs\": false}").unwrap().startup, Startup::Home);
        // 有 Startup 就照 Startup；看不懂時照 RestoreTabs
        assert_eq!(Settings::from_json("{\"RestoreTabs\": true, \"Startup\": \"Folders\"}").unwrap().startup, Startup::Folders);
        assert_eq!(Settings::from_json("{\"RestoreTabs\": false, \"Startup\": 3}").unwrap().startup, Startup::Home);
        // 存檔時仍寫 RestoreTabs 給舊版看
        for startup in [Startup::Home, Startup::Restore, Startup::Folders] {
            let s = Settings { startup, ..Default::default() };
            let text = s.to_json();
            assert!(text.contains(&format!("\"RestoreTabs\": {}", startup == Startup::Restore)), "{text}");
            assert_eq!(Settings::from_json(&text).unwrap().startup, startup);
        }
    }

    #[test]
    fn startup_folders_drop_unusable_and_repeated() {
        let phone = paths::join(paths::DRIVES_PAGE, "Pixel\\DCIM");
        let list = [r"D:\工作", "", "relative", r"d:\工作", r"\\nas", r"\\nas\share", paths::DRIVES_PAGE, paths::NETWORK_PAGE, phone.as_str()];
        let kept = clean_startup_folders(list.map(String::from));
        assert_eq!(kept, [r"D:\工作", r"\\nas", r"\\nas\share", paths::DRIVES_PAGE, paths::NETWORK_PAGE, phone.as_str()]);
        let many = (0..MAX_STARTUP_FOLDERS + 5).map(|i| format!("C:\\f{i}"));
        assert_eq!(clean_startup_folders(many).len(), MAX_STARTUP_FOLDERS);
        let s = Settings::from_json("{\"Startup\": \"Folders\", \"StartupFolders\": [\"C:\\\\a\", 5, \"x\", \"C:\\\\a\"]}").unwrap();
        assert_eq!(s.startup_folders, [r"C:\a"]);
        assert!(Settings::from_json("{\"StartupFolders\": \"C:\\\\a\"}").unwrap().startup_folders.is_empty());
    }

    #[test]
    fn rail_and_status_views_are_lenient() {
        let d = Settings::default();
        assert!(!d.sidebar_collapsed);
        assert_eq!(d.rail_icon_size, RAIL_SIZES[0]);
        assert_eq!(d.tree_icon_size, RAIL_SIZES[0]);
        // 展開、收合的圖示大小各記各的
        let s = Settings::from_json(r#"{"SidebarOpenIconSize": 1}"#).unwrap();
        assert_eq!((s.tree_icon_size, s.rail_icon_size), (RAIL_SIZE_MIN, RAIL_SIZES[0]));
        assert_eq!(d.status_views, STATUS_VIEWS_DEFAULT);
        // 預設值本身就是整理過的樣子（照檢視選單的順序）
        assert_eq!(clean_status_views(STATUS_VIEWS_DEFAULT), STATUS_VIEWS_DEFAULT);
        let s = Settings::from_json(r#"{"SidebarCollapsed": true, "SidebarIconSize": 9999, "StatusViews": ["details", "Nope", 3, "List", "Details"]}"#).unwrap();
        assert!(s.sidebar_collapsed);
        assert_eq!(s.rail_icon_size, RAIL_SIZE_MAX);
        assert_eq!(s.status_views, [ViewMode::List, ViewMode::Details]);
        // 一個都不放
        assert!(Settings::from_json("{\"StatusViews\": []}").unwrap().status_views.is_empty());
        // 看不懂的值用預設
        let s = Settings::from_json(r#"{"SidebarCollapsed": 1, "SidebarIconSize": "big", "StatusViews": "List", "WindowsIcons": "yes"}"#).unwrap();
        assert!(!s.sidebar_collapsed);
        assert!(!s.windows_icons);
        assert_eq!(s.rail_icon_size, RAIL_SIZES[0]);
        assert_eq!(s.status_views, STATUS_VIEWS_DEFAULT);
        // 超過上限的照檢視選單的順序留前面幾個
        let all = clean_status_views(crate::view::ALL);
        assert_eq!(all.len(), STATUS_VIEWS_MAX);
        assert_eq!(all, crate::view::ALL[..STATUS_VIEWS_MAX]);
    }

    #[test]
    fn drives_toolbar_and_second_pane_are_lenient() {
        let d = Settings::default();
        assert!(d.sidebar_drive_space && !d.drives_collapsed && !d.toolbar_collapsed);
        // 側欄緊湊排列：預設關，只有寫 true 才開
        assert!(!d.sidebar_compact);
        assert!(Settings::from_json(r#"{"SidebarCompact": true}"#).unwrap().sidebar_compact);
        assert!(!Settings::from_json(r#"{"SidebarCompact": "yes"}"#).unwrap().sidebar_compact);
        assert_eq!(d.second_pane, SecondPane::Last);
        let s = Settings::from_json(r#"{"SidebarDriveSpace": false, "DrivesCollapsed": true, "ToolbarCollapsed": true, "SecondPane": "Folder", "SecondPaneFolder": "D:\\工作"}"#).unwrap();
        assert!(!s.sidebar_drive_space && s.drives_collapsed && s.toolbar_collapsed);
        assert_eq!((s.second_pane, s.second_pane_folder.as_deref()), (SecondPane::Folder, Some(r"D:\工作")));
        // 看不懂的值用預設
        let s = Settings::from_json(r#"{"SidebarDriveSpace": 0, "DrivesCollapsed": "yes", "ToolbarCollapsed": "yes", "SecondPane": "Nope", "SecondPaneFolder": "  "}"#).unwrap();
        assert!(s.sidebar_drive_space && !s.drives_collapsed && !s.toolbar_collapsed);
        assert_eq!((s.second_pane, s.second_pane_folder), (SecondPane::Last, None));
    }

    #[test]
    fn preview_pane_settings_are_lenient() {
        let s = Settings::from_json("{}").unwrap();
        assert!(!s.preview_pane);
        assert_eq!((s.preview_pane_width, s.preview_pane_hidden.len()), (PANE_DEFAULT, 0));
        let s = Settings::from_json("{\"PreviewPane\": true, \"PreviewPaneWidth\": 5000, \"PreviewPaneHidden\": [\"note\", \"Content\", \"Bogus\", 3, \"Note\"]}").unwrap();
        assert!(s.preview_pane);
        assert_eq!(s.preview_pane_width, PANE_MAX);
        assert_eq!(s.preview_pane_hidden, [PaneItem::Content, PaneItem::Note]);
        let s = Settings::from_json("{\"PreviewPane\": 1, \"PreviewPaneWidth\": 10, \"PreviewPaneHidden\": \"all\"}").unwrap();
        assert!(!s.preview_pane);
        assert_eq!((s.preview_pane_width, s.preview_pane_hidden.len()), (PANE_MIN, 0));
        for item in PaneItem::ALL {
            assert_eq!(PaneItem::parse(item.as_str()), Some(item));
        }
    }

    #[test]
    fn new_tab_setting_is_lenient() {
        // 舊的設定檔沒有這一項：和以前一樣開目前的資料夾
        assert_eq!(Settings::from_json("{}").unwrap().new_tab, NewTab::Current);
        for mode in [NewTab::Current, NewTab::ThisPc, NewTab::Start] {
            assert_eq!(NewTab::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(Settings::from_json(r#"{"NewTab": "ThisPC"}"#).unwrap().new_tab, NewTab::ThisPc);
        assert_eq!(Settings::from_json(r#"{"NewTab": "Nope"}"#).unwrap().new_tab, NewTab::Current);
        assert_eq!(Settings::from_json(r#"{"NewTab": 3}"#).unwrap().new_tab, NewTab::Current);
    }

    #[test]
    fn icon_size_is_lenient() {
        // 四個級距照存；手改的其他值收進 100～200%；看不懂就用標準大小，不讓整個設定檔讀不進來
        for pct in ICON_SIZES {
            assert_eq!(Settings::from_json(&format!("{{\"IconSize\": {pct}}}")).unwrap().icon_size, pct);
        }
        assert_eq!(Settings::from_json("{\"IconSize\": 140}").unwrap().icon_size, 140);
        assert_eq!(Settings::from_json("{\"IconSize\": 10}").unwrap().icon_size, ICON_SIZE_MIN);
        assert_eq!(Settings::from_json("{\"IconSize\": 900}").unwrap().icon_size, ICON_SIZE_MAX);
        assert_eq!(Settings::from_json("{\"IconSize\": \"big\"}").unwrap().icon_size, 100);
        assert_eq!(ICON_SIZES[0], Settings::default().icon_size);
        // 右鍵選單大小也一樣
        for pct in MENU_SIZES {
            assert_eq!(Settings::from_json(&format!("{{\"MenuSize\": {pct}}}")).unwrap().menu_size, pct);
        }
        assert_eq!(Settings::from_json("{\"MenuSize\": 9999}").unwrap().menu_size, MENU_SIZE_MAX);
        assert_eq!(Settings::from_json("{\"MenuSize\": true}").unwrap().menu_size, 100);
        let s = Settings::from_json("{\"NameWidth\": 10, \"NameWidthDual\": -5}").unwrap();
        assert_eq!((s.name_width, s.name_width_dual), (NAME_WIDTH_MIN, 0));
        assert_eq!(Settings::from_json("{\"NameWidth\": 999999}").unwrap().name_width, NAME_WIDTH_MAX);
    }

    #[test]
    fn reads_csharp_file_with_escapes() {
        let text = "{\n  \"ThemeMode\": \"Light\",\n  \"AccentColor\": \"#005FB8\",\n  \"BackgroundColor\": null,\n  \"SidebarWidth\": 200,\n  \"SplitPercent\": 50,\n  \"CompactRows\": false,\n  \"ShowExtensions\": true,\n  \"ImagePreview\": true,\n  \"PdfPreview\": true,\n  \"Favorites\": [\n    \"C:\\\\Users\\\\pity0\\\\Desktop\\\\win11\",\n    \"C:\\\\\\u8CC7\\u6599\",\n    \"c:\\\\users\\\\PITY0\\\\desktop\\\\WIN11\"\n  ]\n}";
        let s = Settings::from_json(text).unwrap();
        assert_eq!(s.theme_mode, ThemeMode::Light);
        assert_eq!(s.favorites, vec!["C:\\Users\\pity0\\Desktop\\win11".to_string(), "C:\\資料".to_string()]);
        // 舊的設定檔沒有這兩個欄位：用預設值（還原分頁、相片資料夾用大圖示都開著）
        assert!(s.startup == Startup::Restore && s.startup_folders.is_empty() && s.media_folder_icons);
        // 舊的設定檔沒有 ShowFolderSizes：清單不顯示資料夾大小
        assert!(!s.show_folder_sizes && !Settings::default().show_folder_sizes);
        // 舊的設定檔沒有 WindowsIcons：用自己畫的簡約圖示
        assert!(!s.windows_icons && !Settings::default().windows_icons);
        assert!(!s.custom_icons && !Settings::default().custom_icons);
        assert_eq!(s.language, Language::System);
        // 舊的設定檔沒有 FoldersOnTop：和檔案總管相同（遞減時資料夾在後面）
        assert!(!s.folders_on_top);
        // 舊的設定檔沒有 TextSize、IconSize：標準大小
        assert_eq!(s.text_size, 100);
        assert_eq!(s.icon_size, 100);
        assert_eq!(s.menu_size, 100);
        // 舊的設定檔沒有 ShowBrand、CustomLogo：顯示原本的圖示與名稱
        assert!(s.show_brand && !s.custom_logo);
        // 舊的設定檔沒有圖示的名稱、大小與位置：顯示名稱、原本的大小與位置
        assert!(s.show_brand_name);
        assert_eq!((s.logo_size, s.logo_offset_x, s.logo_offset_y), (100, 0, 0));
        // 舊的設定檔沒有 LastVersion：不知道上次開的是哪一版
        assert!(s.last_version.is_none());
        // 舊的設定檔沒有 WelcomeTips：已經在用的人，不顯示小技巧；全新安裝才顯示
        assert!(!s.welcome_tips);
        assert!(Settings::default().welcome_tips);
        // 舊的設定檔沒有 DefaultPins：開啟時把預設的資料夾加進常用位置一次
        assert!(!s.default_pins && !Settings::default().default_pins);
        // 舊的設定檔沒有 Theme：預設主題（自訂的重點色照樣保留，在「進階」）
        assert_eq!(s.theme, crate::themes::DEFAULT);
        assert_eq!(s.accent_color.as_deref(), Some("#005FB8"));
    }

    #[test]
    fn sidebar_sections_follow_groups() {
        use crate::sidebar::Section::*;
        let mut s = Settings { favorites: vec![r"C:\工作".into(), r"D:\照片".into()], ..Settings::default() };
        assert_eq!(s.sidebar_sections(), vec![Favorites, Drives]);
        // 從空白處新增：放在磁碟前面；從某個標籤新增：放在它下面
        assert_eq!(s.add_group("工作", None), Ok(0));
        assert_eq!(s.add_group("照片", Some(Favorites)), Ok(1));
        assert_eq!(s.sidebar_sections(), vec![Favorites, Group(1), Group(0), Drives]);
        assert!(s.add_group("照片", None).is_err());
        s.move_bookmark(r"C:\工作", Some(0));
        s.move_bookmark(r"d:\照片", Some(1));
        assert_eq!(s.group_of(r"c:\工作"), Some(0));
        s.move_bookmark(r"C:\工作", Some(1));
        assert_eq!(s.group_of(r"C:\工作"), Some(1));
        // 收起來：存的是名稱，改名時跟著改
        assert!(s.set_collapsed(Group(1), true));
        assert!(!s.set_collapsed(Group(1), true));
        assert!(s.set_collapsed(Drives, true));
        assert!(s.is_collapsed(Group(1)) && s.is_collapsed(Drives) && !s.is_collapsed(Favorites));
        // 改名：順序與收起來的狀態跟著
        s.rename_group(1, "相片").unwrap();
        assert!(s.is_collapsed(Group(1)));
        assert_eq!(s.collapsed_sections, vec!["::drives".to_string(), "相片".into()]);
        assert_eq!(s.sidebar_order, vec!["::favorites".to_string(), "相片".into(), "工作".into(), "::drives".into()]);
        assert!(s.rename_group(1, "工作").is_err());
        // 刪掉第一個：後面的索引往前，裡面的資料夾回到常用位置（還在 favorites）
        s.remove_group(0);
        assert_eq!(s.bookmark_groups.len(), 1);
        assert_eq!(s.sidebar_sections(), vec![Favorites, Group(0), Drives]);
        s.remove_group(0);
        assert_eq!(s.group_of(r"C:\工作"), None);
        // 刪掉的標籤不再記著收起來
        assert_eq!(s.collapsed_sections, vec!["::drives".to_string()]);
        assert_eq!(s.favorites.len(), 2);
        let back = Settings::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
        // 看不懂的最近搜尋略過，不影響其他設定
        let t = Settings::from_json("{\"RecentSearches\": [{\"Text\": 1}, {\"Text\": \"報告\"}], \"SidebarOrder\": [\"::drives\"]}").unwrap();
        assert_eq!(t.recent_searches.len(), 1);
        assert_eq!(t.sidebar_sections(), vec![Favorites, Drives]);
        assert!(Settings::from_json("{\"SidebarOrder\": 3}").is_err());
    }

    #[test]
    fn preview_switch() {
        // 舊的設定檔沒有 Preview：預覽開著，預覽方式照舊
        let s = Settings::from_json("{\"SpacePreview\":true}").unwrap();
        assert!(s.preview && s.space_preview);
        let s = Settings::from_json("{\"Preview\":false}").unwrap();
        assert!(!s.preview && !s.space_preview);
        assert!(Settings::from_json("{\"Preview\":1}").is_err());
    }

    #[test]
    fn themes() {
        assert_eq!(Settings::from_json("{\"Theme\":\"teal\"}").unwrap().theme, "teal");
        // 不認得的主題照樣保留（更新的版本寫的），顯示時用預設主題
        assert_eq!(Settings::from_json("{\"Theme\":\"aurora\"}").unwrap().theme, "aurora");
        assert_eq!(Settings::from_json("{\"Theme\":\"  \"}").unwrap().theme, crate::themes::DEFAULT);
        assert!(Settings::from_json("{\"Theme\":3}").is_err());
    }

    /// 設定視窗的「不要啟用更新提醒」改成正向的「啟動時提醒更新」：存的一直是 UpdateReminders，
    /// 以前勾了「不要啟用」的人（false）在新的勾選方塊上就是沒勾，選擇不會變。
    #[test]
    fn update_reminder_choice_is_kept() {
        assert!(!Settings::from_json("{\"UpdateReminders\": false}").unwrap().update_reminders);
        assert!(Settings::from_json("{\"UpdateReminders\": true}").unwrap().update_reminders);
        // 沒有這個欄位（更早的版本）：提醒
        assert!(Settings::from_json("{}").unwrap().update_reminders);
        let s = Settings { update_reminders: false, ..Settings::default() };
        assert!(!Settings::from_json(&s.to_json()).unwrap().update_reminders);
    }

    #[test]
    fn update_beta_is_off_by_default() {
        assert!(!Settings::from_json("{}").unwrap().update_beta);
        assert!(!Settings::default().to_json().contains("UpdateBeta"));
        let mut s = Settings { update_beta: true, ..Settings::default() };
        assert_eq!(Settings::from_json(&s.to_json()).unwrap(), s);
        s.background.enabled = true;
        assert_eq!(Settings::from_json(&s.to_json()).unwrap(), s);
    }

    #[test]
    fn languages() {
        assert_eq!(Settings::from_json("{\"Language\":\"en\"}").unwrap().language, Language::English);
        assert_eq!(Settings::from_json("{\"Language\":\"zh-TW\"}").unwrap().language, Language::Chinese);
        // 不認得的語言：跟隨系統，設定檔其他部分照常讀
        assert_eq!(Settings::from_json("{\"Language\":\"fr\",\"CompactRows\":true}").unwrap().language, Language::System);
        assert!(Settings::from_json("{\"Language\":1}").is_err());
        assert_eq!(Settings::from_json("{\"Language\":\"zh-CN\"}").unwrap().language, Language::SimplifiedChinese);
        assert_eq!(Settings::from_json("{\"Language\":\"zh-Hans\"}").unwrap().language, Language::SimplifiedChinese);
        assert_eq!(Settings::from_json("{\"Language\":\"ja\"}").unwrap().language, Language::Japanese);
        // 寫回去還是同一個
        for l in [Language::System, Language::Chinese, Language::SimplifiedChinese, Language::English, Language::Japanese] {
            assert_eq!(Language::parse(l.as_str()), Some(l));
        }
        use crate::i18n::Lang;
        assert_eq!(Language::System.resolve(0x0409), Lang::English);
        assert_eq!(Language::System.resolve(0x0404), Lang::Traditional);
        assert_eq!(Language::System.resolve(0x0804), Lang::Simplified);
        assert_eq!(Language::Chinese.resolve(0x0804), Lang::Traditional);
        assert_eq!(Language::SimplifiedChinese.resolve(0x0409), Lang::Simplified);
        assert_eq!(Language::English.resolve(0x0804), Lang::English);
        assert_eq!(Language::Japanese.resolve(0x0409), Lang::Japanese);
        assert_eq!(Language::System.resolve(0x0411), Lang::Japanese);
    }

    #[test]
    fn validation_rules() {
        let bad = [
            "{\"ThemeMode\":\"Blue\"}",
            "{\"SidebarWidth\":100}",
            "{\"SidebarWidth\":501}",
            "{\"SplitPercent\":80}",
            "{\"AccentColor\":\"red\"}",
            "{\"Favorites\":[\"relative\\\\path\"]}",
            "{\"Favorites\":[1]}",
            "{\"CompactRows\":\"yes\"}",
            "{\"ViewMode\":\"Huge\"}",
            "{\"ViewMode\":3}",
            "{\"TextSize\":90}",
            "{\"TextSize\":250}",
            "{\"TextSize\":\"big\"}",
            "[1,2]",
        ];
        for b in bad {
            assert!(Settings::from_json(b).is_err(), "{b} should fail");
        }
        let many: Vec<String> = (0..101).map(|i| format!("\"C:\\\\f{i}\"")).collect();
        assert!(Settings::from_json(&format!("{{\"Favorites\":[{}]}}", many.join(","))).is_err());
        // 空字串顏色視同未設定
        assert_eq!(Settings::from_json("{\"AccentColor\":\"\"}").unwrap().accent_color, None);
        // 未知欄位忽略
        assert!(Settings::from_json("{\"Future\":123}").is_ok());
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#00ff7F"), Some((0, 255, 127)));
        assert_eq!(parse_color("00ff7F"), None);
        assert_eq!(parse_color("#00ff7"), None);
        assert_eq!(color_to_hex(0, 95, 184), "#005FB8");
    }

    #[test]
    fn picker_changes_keep_what_the_main_window_changed() {
        let base = Settings::default();
        // 選擇器裡改了「資料夾一律排在最前面」和隱藏項目
        let picker = Settings { folders_on_top: !base.folders_on_top, show_hidden: true, ..base.clone() };
        // 同一段時間主視窗改了文字大小、釘了一個資料夾
        let main = Settings { text_size: 125, favorites: vec!["D:\\專案".into()], ..base.clone() };
        let merged = Settings::merge_changes(&base, &picker, &main).unwrap();
        assert_eq!(merged.folders_on_top, picker.folders_on_top);
        assert!(merged.show_hidden);
        assert_eq!(merged.text_size, 125);
        assert_eq!(merged.favorites, main.favorites);
        // 什麼都沒改：照檔案目前的內容
        assert_eq!(Settings::merge_changes(&base, &base, &main).unwrap(), main);
    }
}
