//! 設定視窗：左邊是分類導覽，右邊是那一類的設定，開啟時顯示「文字與語言」。
//!
//! - 文字與語言：文字大小（附範例檔名即時預覽）、介面語言
//! - 主題與顏色：深淺色、預先調好的主題（每一組都有淺色與深色，選項上畫出那個主題的小預覽）、
//!   「自訂顏色（進階）」：勾選後才能填重點色與背景色，取代主題的顏色；兩個顏色各有「重設」，清空改回主題的顏色
//! - 側欄圖示：要不要在側欄上方顯示圖示與名稱（關掉時資料夾樹往上補滿）、把圖示換成自己的圖片
//!   （用 Stillfeather 的選擇器選，在另一個程序解碼，存成設定檔旁的 `brand::FILE_NAME`；按「儲存」才寫入）
//! - 檔案瀏覽：緊湊清單、顯示副檔名、側欄寬度、雙欄模式的左欄比例、還原上次的分頁
//! - 預覽：啟用快速預覽（總開關），底下是「預覽方式」下拉選單：懸停預覽或空白鍵預覽
//! - Windows 整合：設為預設檔案總管、攔截 Win+E（放在它下面，停用時就近說明原因）、
//!   其他程式開啟或儲存檔案時也用 Stillfeather。這三項寫在登錄，不在設定檔（見 [`Integration`]）。
//! - 關於與更新：目前版本、檢查更新、啟動時提醒更新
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
use super::controls::{self, Kind, Surface};
use super::menu;
use super::modal;
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::brand::Logo;
use feather_core::feedback::{self, Failure};
use feather_core::settings::{color_to_hex, parse_color, Language, Settings, ThemeMode, SIDEBAR_MAX, SIDEBAR_MIN, SPLIT_MAX, SPLIT_MIN, TEXT_SIZES};
use feather_core::themes::{self, PRESETS};

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

const CLASS: &str = "FeatherFiles.Settings";

const SEG_SYSTEM: u16 = 10;
const SEG_LIGHT: u16 = 11;
const SEG_DARK: u16 = 12;
const LANG_SYSTEM: u16 = 13;
const LANG_CHINESE: u16 = 14;
const LANG_ENGLISH: u16 = 15;
const ACCENT_EDIT: u16 = 20;
const ACCENT_PICK: u16 = 21;
const BG_EDIT: u16 = 22;
const BG_PICK: u16 = 23;
const SIDEBAR_EDIT: u16 = 24;
const SPLIT_EDIT: u16 = 25;
const T_COMPACT: u16 = 30;
const T_EXT: u16 = 31;
/// 「啟用快速預覽」與它底下的「預覽方式」下拉選單
const T_PREVIEW: u16 = 32;
const PREVIEW_MODE: u16 = 33;
const T_DEFAULT_FM: u16 = 35;
const T_REMINDERS: u16 = 36;
const T_PICKER: u16 = 37;
const T_WIN_E: u16 = 38;
const T_IN_USE: u16 = 34;
const T_RESTORE: u16 = 39;
const RESET: u16 = 40;
const CHECK_UPDATES: u16 = 41;
/// 「自訂顏色（進階）」
const T_CUSTOM: u16 = 42;
/// 自訂重點色、背景色後面的「重設」：清空那一欄，改回主題的顏色
const ACCENT_RESET: u16 = 43;
const BG_RESET: u16 = 44;
/// 文字大小的四個級距（依 TEXT_SIZES 的順序）
const SIZE_FIRST: u16 = 50;
/// 分類導覽（依 PAGES 的順序）
const NAV_FIRST: u16 = 60;
/// 主題選項（依 themes::PRESETS 的順序）
const THEME_FIRST: u16 = 70;
const NOTE_ID: u16 = 90;
/// 側欄圖示：顯示圖示與名稱、換成圖片、用原本的圖示
const T_BRAND: u16 = 45;
const LOGO_PICK: u16 = 46;
const LOGO_RESET: u16 = 47;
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
const IDC_WAIT: usize = 32514;

/// 分類
const P_TEXT: usize = 0;
const P_THEME: usize = 1;
const P_BRAND: usize = 2;
const P_BROWSE: usize = 3;
const P_PREVIEW: usize = 4;
const P_WINDOWS: usize = 5;
const P_ABOUT: usize = 6;
const P_SHORTCUTS: usize = 7;
const P_FEEDBACK: usize = 8;
const PAGES: usize = 9;
/// 快速鍵的功能分類按鈕（依 keylist::SECTIONS 的順序）與命令清單
const KEY_TAB_FIRST: u16 = 100;
const KEY_LIST: u16 = 110;
/// 主題選項一列幾個
const THEME_COLUMNS: usize = 4;

fn page_title(page: usize) -> &'static str {
    match page {
        P_TEXT => tr!("文字與語言", "Text & language"),
        P_SHORTCUTS => tr!("快速鍵", "Shortcuts"),
        P_THEME => tr!("主題與顏色", "Theme & colors"),
        P_BRAND => tr!("側欄圖示", "Sidebar logo"),
        P_BROWSE => tr!("檔案瀏覽", "Browsing"),
        P_PREVIEW => tr!("預覽", "Preview"),
        P_WINDOWS => tr!("Windows 整合", "Windows integration"),
        P_FEEDBACK => tr!("意見回報", "Feedback"),
        _ => tr!("關於與更新", "About & updates"),
    }
}

fn page_glyph(page: usize) -> char {
    match page {
        P_TEXT => glyph::FONT_SIZE,
        P_THEME => glyph::PALETTE,
        P_BRAND => glyph::PHOTO,
        P_BROWSE => glyph::FOLDER,
        P_PREVIEW => glyph::PREVIEW,
        P_WINDOWS => glyph::LINK,
        P_SHORTCUTS => glyph::KEYBOARD,
        P_FEEDBACK => glyph::MAIL,
        _ => glyph::PROPERTIES,
    }
}

fn size_label(i: usize) -> &'static str {
    [tr!("標準", "Standard"), tr!("大", "Large"), tr!("更大", "Larger"), tr!("最大", "Largest")][i.min(3)]
}

/// 版面的基準大小（邏輯像素，文字大小 100% 時）
const BASE_W: i32 = 780;
const BASE_H: i32 = 560;
const NAV_W: i32 = 200;
/// 底部「還原預設值、儲存、取消」那一列的高度
const BAR_H: i32 = 68;
/// 右側內容的左右留白、標籤欄寬
const MARGIN: i32 = 32;
const LABEL_W: i32 = 150;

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
    /// 各分類的控制項（切換分類時顯示或隱藏）
    pages: [Vec<HWND>; PAGES],
    sizes: [HWND; 4],
    size_note: HWND,
    /// 範例檔名的預覽（只在「文字與語言」顯示）
    preview: RECT,
    segments: [HWND; 3],
    languages: [HWND; 3],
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
    restore_tabs: HWND,
    /// 「啟用快速預覽」
    preview_on: HWND,
    /// 「預覽方式」下拉選單（按鈕上寫目前的方式）、標題與說明（跟著選的方式換）
    preview_mode: HWND,
    preview_label: HWND,
    preview_note: HWND,
    /// 選的是空白鍵預覽（否則是懸停預覽）
    preview_space: std::cell::Cell<bool>,
    default_fm: HWND,
    win_e: HWND,
    win_e_note: HWND,
    in_use: HWND,
    in_use_note: HWND,
    picker: HWND,
    reminders: HWND,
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
    /// 開啟設定時已經在用的自訂圖片
    logo_current: Option<Logo>,
    /// 這次要怎麼處理圖示（按「儲存」才寫入）
    logo_choice: std::cell::RefCell<LogoChoice>,
    /// 上次套用到主視窗預覽的設定（一樣就不再套用一次）
    previewed: std::cell::RefCell<Option<Settings>>,
}

/// 側欄圖示這次要怎麼處理
enum LogoChoice {
    /// 照舊（開啟設定時是什麼就是什麼）
    Keep,
    /// 用原本的羽毛圖示（儲存時刪掉自訂的圖片）
    Default,
    /// 換成這張圖片（儲存時寫入）
    New(Logo),
}

impl State {
    /// 預覽與儲存時用的自訂圖片（None：原本的羽毛圖示）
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

    /// 選了哪個文字大小（都沒選時用原本的設定值，例如設定檔裡寫了 120）
    fn text_size(&self) -> u32 {
        self.sizes.iter().position(|h| controls::is_checked(*h)).map_or(self.base.text_size, |i| TEXT_SIZES[i])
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
    if !update_status(&trf!("有新版本 {version}", "{version} available")) {
        return false;
    }
    let button = UPDATE_BUTTON.load(Ordering::Relaxed);
    if button != 0 {
        set_window_text(button, tr!("立即更新", "Update now"));
        controls::set_primary(button);
        unsafe {
            InvalidateRect(button, std::ptr::null(), 0);
        }
    }
    UPDATE_READY.store(true, Ordering::Relaxed);
    true
}

/// 設定關閉後：使用者是不是按了「立即更新」（只回答一次）
pub fn take_update_now() -> bool {
    UPDATE_NOW.swap(false, Ordering::Relaxed)
}

/// 設定開著時，顯示檢查失敗的原因（對話方塊開在設定上方）。設定沒有開著時回傳 false。
pub fn update_failed(error: &str) -> bool {
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg == 0 || !update_status(tr!("檢查失敗", "Check failed")) {
        return false;
    }
    super::dialog::Spec::new(super::dialog::Icon::Warning, tr!("無法檢查更新", "Couldn't check for updates")).body(error).show(dlg);
    true
}

/// 點選後立即在主視窗預覽：目前填的設定都有效時套用到主視窗（還沒寫進設定檔）；輸入到一半、還不是有效的
/// 值（例如正在打的顏色）就先不動。語言要重新開啟才換，這裡不預覽。
/// 主視窗換了顏色後，這個視窗和裡面的控制項也照新的顏色重畫（它們都用主視窗的主題）。
fn live_preview(dlg: HWND, st: &State) {
    let Ok(mut s) = collect(st) else { return };
    s.language = st.base.language;
    if st.previewed.borrow().as_ref() == Some(&s) {
        return;
    }
    let logo = st.effective_logo();
    *st.previewed.borrow_mut() = Some(s.clone());
    if let Some(a) = app::app_opt() {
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
                super::dialog::error(hwnd, tr!("無法儲存側欄圖示", "Couldn't save the sidebar logo"), &e);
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
            super::dialog::Spec::new(super::dialog::Icon::Warning, tr!("設定有誤", "Invalid setting")).body(&e).show(hwnd);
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

fn static_text(parent: HWND, text: &str, r: RECT, font: HFONT, id: u16, center: bool) -> HWND {
    let class = wide("Static");
    let t = wide(text);
    unsafe {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | if center { 0x0200 /* SS_CENTERIMAGE */ } else { 0 },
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

/// 設定項目的名稱（垂直置中在一列裡）
fn label(parent: HWND, text: &str, r: RECT, font: HFONT) -> HWND {
    static_text(parent, text, r, font, 0, true)
}

/// 說明文字（次要文字色，可以換行）
fn note(parent: HWND, text: &str, r: RECT, font: HFONT) -> HWND {
    static_text(parent, text, r, font, NOTE_ID, false)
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
        set_window_text(st.feedback_note, tr!("請先寫下問題或建議。", "Write your problem or suggestion first."));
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
    let body = feedback::payload(&message, super::update::VERSION, windows_build(), feather_core::i18n::english());
    std::thread::spawn(move || {
        let result = match super::update::post_json(feedback::ENDPOINT, &body, feedback::REFERER, feedback::REPLY_WAIT_MS) {
            Err(super::update::PostError::Network(e)) => Err(trf!("意見回報沒有送出：{e}", "Feedback not sent: {e}")),
            // 內容已經送到：FormSubmit 常常先寄出信、很久才回應，不必等它（實際上信都有寄到）
            Err(super::update::PostError::NoReply) => Ok(()),
            Ok((status, text)) => feedback::outcome(status, &text).map_err(|f| match f {
                Failure::NeedsActivation => tr!(
                    "意見回報沒有送出：回報信箱還沒啟用（開發者要先按啟用信裡的連結），請稍後再試。",
                    "Feedback not sent: the feedback inbox isn't activated yet (the developer needs to click the link in the activation email). Please try again later."
                )
                .to_string(),
                Failure::Rejected(m) => trf!("意見回報沒有送出：{m}", "Feedback not sent: {m}"),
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
            "Sending… You can close Settings; it keeps sending in the background and the status bar will say when it's done."
        )
        .to_string()
    } else {
        trf!(
            "傳送中…（{secs} 秒）可以直接關掉設定視窗，會在背景繼續傳送，送好時狀態列會說明。",
            "Sending… ({secs} s) You can close Settings; it keeps sending in the background and the status bar will say when it's done."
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
            set_window_text(st.feedback_note, tr!("已送出，謝謝你的回報！", "Sent. Thanks for your feedback!"));
        }
        Err(e) => set_window_text(
            st.feedback_note,
            &trf!("{e} 可以再按一次「送出」，或改用右下角的「到 GitHub 回報」。", "{e} You can press Send again, or use Report on GitHub at the bottom right."),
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
        tr!("打不開瀏覽器，請自己到 github.com/Pity0125/Stillfeather/issues 回報。", "Couldn't open a browser. Please go to github.com/Pity0125/Stillfeather/issues yourself.")
    } else if copied {
        tr!("已開啟 GitHub 的回報頁面，寫好的內容也複製好了，在那邊貼上即可（需要 GitHub 帳號）。", "Opened the GitHub issues page, and copied what you wrote so you can paste it there (needs a GitHub account).")
    } else {
        tr!("已開啟 GitHub 的回報頁面（需要 GitHub 帳號）。", "Opened the GitHub issues page (needs a GitHub account).")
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

const LANGUAGES: [Language; 3] = [Language::System, Language::Chinese, Language::English];
const THEMES: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

fn check_one(group: &[HWND], index: Option<usize>) {
    for (i, h) in group.iter().enumerate() {
        controls::set_checked(*h, Some(i) == index);
    }
}

/// 把設定值填進某個分類的控制項。
fn fill_page(st: &State, page: usize, s: &Settings, integration: Integration) {
    match page {
        P_TEXT => {
            check_one(&st.sizes, TEXT_SIZES.iter().position(|p| *p == s.text_size));
            check_one(&st.languages, LANGUAGES.iter().position(|l| *l == s.language));
            size_changed(st);
        }
        P_THEME => {
            check_one(&st.segments, THEMES.iter().position(|m| *m == s.theme_mode));
            check_one(&st.tiles, Some(themes::index_of(&s.theme)));
            set_window_text(st.accent, s.accent_color.as_deref().unwrap_or(""));
            set_window_text(st.background, s.background_color.as_deref().unwrap_or(""));
            controls::set_checked(st.custom, s.accent_color.is_some() || s.background_color.is_some());
            custom_changed(st);
            refresh_swatches(st);
        }
        P_BRAND => {
            controls::set_checked(st.brand, s.show_brand);
            *st.logo_choice.borrow_mut() = if s.custom_logo { LogoChoice::Keep } else { LogoChoice::Default };
            brand_changed(st);
        }
        P_BROWSE => {
            controls::set_checked(st.compact, s.compact_rows);
            controls::set_checked(st.extensions, s.show_extensions);
            set_window_text(st.sidebar, &s.sidebar_width.to_string());
            set_window_text(st.split, &s.split_percent.to_string());
            controls::set_checked(st.restore_tabs, s.restore_tabs);
        }
        P_PREVIEW => {
            controls::set_checked(st.preview_on, s.preview);
            st.preview_space.set(s.space_preview);
            preview_changed(st);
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
            sync_key_tabs(st);
        }
        _ => controls::set_checked(st.reminders, s.update_reminders),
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
            tr!("桌面上刪除、搬移時檔案被程式開著：列出是哪個程式，可以勾選結束、略過或重試（和攔截 Win+E 同一個背景小程式）。", "When a delete or move on the desktop hits a file that's open: lists the programs so you can close them, skip or try again (the same background helper as Win+E).")
        } else {
            tr!("要先勾選上面的「設為預設檔案總管」才能使用。", "Turn on “Set as default file manager” above first.")
        },
    );
    set_window_text(
        st.win_e_note,
        if on {
            tr!("新版 Windows 11 需要；開著時會在背景執行一個小程式。", "Needed on newer Windows 11; runs a small helper in the background.")
        } else {
            tr!("要先勾選上面的「設為預設檔案總管」才能使用：Win+E 只會開預設的檔案總管。", "Turn on “Set as default file manager” above first: Win+E only opens the default file manager.")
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

/// 側欄圖示：關掉「顯示圖示與名稱」時不能換圖片；用的是自訂圖片時才能「用原本的圖示」。預覽跟著重畫
fn brand_changed(st: &State) {
    let on = controls::is_checked(st.brand);
    controls::set_enabled(st.logo_pick, on);
    controls::set_enabled(st.logo_reset, on && st.effective_logo().is_some());
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg != 0 {
        unsafe {
            InvalidateRect(dlg, &st.logo_preview, 0);
        }
    }
}

/// 「換成圖片…」：用 Stillfeather 的選擇器選一張圖片，在另一個程序解碼（第三方的解碼器出錯也不影響），按「儲存」才寫入
fn pick_logo(dlg: HWND, st: &mut State) {
    use feather_core::picker::FileType;
    let types = vec![
        FileType { name: tr!("圖片", "Images").into(), spec: "*.png;*.jpg;*.jpeg;*.jfif;*.bmp;*.gif;*.ico;*.webp;*.heic;*.heif;*.tif;*.tiff".into() },
        FileType { name: tr!("所有檔案", "All files").into(), spec: "*.*".into() },
    ];
    let pictures = super::fs::known_folder(&super::fs::FOLDERID_PICTURES).unwrap_or_default();
    let Some(path) = super::picker::choose_file(dlg, tr!("選擇側欄圖示的圖片", "Choose a picture for the sidebar logo"), tr!("使用這張圖片", "Use this picture"), types, &pictures) else { return };
    let decoded = unsafe {
        let old = SetCursor(LoadCursorW(0, IDC_WAIT as *const u16));
        let r = super::preview::decode_image(&path, feather_core::brand::MAX_EDGE as i32);
        SetCursor(old);
        r
    };
    let logo = match decoded {
        Ok(img) => Logo::from_decoded(img.width as u32, img.height as u32, img.pixels),
        Err(e) => {
            super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture"), &e);
            return;
        }
    };
    match logo {
        Some(l) => {
            *st.logo_choice.borrow_mut() = LogoChoice::New(l);
            brand_changed(st);
        }
        None => super::dialog::error(dlg, tr!("無法使用這張圖片", "Can't use this picture"), tr!("圖片的大小不對。", "The picture has an invalid size.")),
    }
}

/// 側欄圖示的預覽：側欄的底色上畫圖示與名稱，和主視窗看起來一樣；關掉時說明資料夾樹會往上補滿
unsafe fn paint_logo_preview(hdc: HDC, st: &State) {
    let t = app::theme();
    let p = &t.pal;
    let r = st.logo_preview;
    theme::round_rect(hdc, &r, st.k(18), Some(p.sidebar), Some(p.line));
    if !controls::is_checked(st.brand) {
        let text = tr!("不顯示：資料夾樹往上補滿，說明按鈕在右上角", "Hidden: the folder tree moves up, and Help is at the top right");
        theme::draw_text(hdc, text, &r.inflate(-st.k(16), 0), st.fonts.small, p.sidebar_muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        return;
    }
    let mark = t.s(40).min(r.height() - st.k(12));
    let logo = st.effective_logo();
    let inner = r.inflate(-st.k(16), 0);
    let (lw, lh) = logo.as_ref().map_or((mark, mark), |l| l.fit(mark, (inner.width() * 55 / 100).max(mark)));
    let icon = match &logo {
        Some(l) => super::icons::logo_icon(l, lw, lh),
        None => super::icons::brand_icon(mark),
    };
    let y = r.top + (r.height() - lh) / 2;
    if icon != 0 {
        DrawIconEx(hdc, inner.left, y, icon, lw, lh, 0, 0, DI_NORMAL);
        DestroyIcon(icon);
    }
    let name_left = inner.left + lw + t.s(10);
    let (wm, ww, wh) = super::icons::wordmark_icon(inner.right - name_left, (t.s(52)).min(r.height()), p.sidebar_ink, t.dpi);
    if wm != 0 {
        DrawIconEx(hdc, name_left, r.top + (r.height() - wh) / 2, wm, ww, wh, 0, 0, DI_NORMAL);
        DestroyIcon(wm);
    }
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
        tr!("空白鍵預覽", "Preview with Space")
    } else {
        tr!("懸停預覽", "Preview on hover")
    }
}

/// 預覽方式的說明（下拉選單底下，跟著選的方式換）
fn preview_mode_note(space: bool) -> &'static str {
    if space {
        tr!(
            "滑鼠停著不會預覽；按住空白鍵時預覽滑鼠下的項目，放開就關閉。",
            "Hovering doesn't preview; hold Space to preview the item under the mouse, release to close."
        )
    } else {
        tr!(
            "滑鼠停在項目上一下就預覽，移開就關閉；按住空白鍵可以放大到視窗中央。",
            "Hover over an item to preview it, move away to close; hold Space to enlarge it in the middle of the window."
        )
    }
}

/// 「啟用快速預覽」或預覽方式換了：下拉選單只在啟用時能用，按鈕文字與說明跟著選的方式
fn preview_changed(st: &State) {
    let space = st.preview_space.get();
    set_window_text(st.preview_mode, preview_mode_name(space));
    set_window_text(st.preview_note, preview_mode_note(space));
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
        0 => tr!("分頁與雙欄", "Tabs"),
        1 => tr!("檢視", "View"),
        2 => tr!("移動與搜尋", "Navigation"),
        3 => tr!("檔案與資料夾", "Files"),
        _ => tr!("其他", "Other"),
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

/// 「重設」只在勾選了自訂顏色、而且那一欄有填東西時能按（已經是主題的顏色就不必重設）
fn reset_buttons_changed(st: &State) {
    let on = controls::is_checked(st.custom);
    for (edit, reset) in [(st.accent, st.accent_reset), (st.background, st.bg_reset)] {
        if reset != 0 {
            controls::set_enabled(reset, on && !window_text(edit).trim().is_empty());
        }
    }
}

/// 選了別的文字大小：說明文字與範例檔名跟著換
fn size_changed(st: &State) {
    let pct = st.text_size();
    set_window_text(
        st.size_note,
        &trf!(
            "{pct}%：檔名與欄位、側欄、分頁、狀態列和這個視窗的文字都會跟著調整（也可以從「檢視 › 文字大小」切換）。",
            "{pct}%: file names, columns, the sidebar, tabs, the status bar and this window (also View › Text size)."
        ),
    );
    let dlg = DIALOG.load(Ordering::Relaxed);
    if dlg != 0 {
        unsafe {
            InvalidateRect(dlg, &st.preview, 0);
        }
    }
}

/// 各分類的「還原預設值」按鈕文字：寫明只還原這個分類
fn reset_text(page: usize) -> String {
    trf!("還原「{}」的預設值", "Restore “{}” defaults", page_title(page))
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
    check_one(&st.nav, Some(st.page));
    // 意見回報沒有可以還原的設定
    unsafe {
        ShowWindow(st.reset, if st.page == P_FEEDBACK { SW_HIDE } else { SW_SHOW });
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
    s.text_size = st.text_size();
    s.theme_mode = st.segments.iter().position(|h| controls::is_checked(*h)).map_or(ThemeMode::System, |i| THEMES[i]);
    // 沒有選任何主題（設定檔裡是更新的版本才有的主題）時保留原本的名稱
    if let Some(i) = st.tiles.iter().position(|h| controls::is_checked(*h)) {
        s.theme = PRESETS[i].id.to_string();
    }
    s.language = st.languages.iter().position(|h| controls::is_checked(*h)).map_or(Language::System, |i| LANGUAGES[i]);
    let color = |h: HWND| -> Result<Option<String>, (usize, String)> {
        let t = window_text(h).trim().to_string();
        if t.is_empty() {
            return Ok(None);
        }
        let t = if t.starts_with('#') { t } else { format!("#{t}") };
        match parse_color(&t) {
            Some((r, g, b)) => Ok(Some(color_to_hex(r, g, b))),
            None => Err((P_THEME, tr!("自訂顏色必須是 #RRGGBB，或留白使用主題的顏色。", "Custom colors must be #RRGGBB, or leave them blank to use the theme's colors.").into())),
        }
    };
    // 沒勾「自訂顏色（進階）」：用主題的顏色（填過的值不保留）
    let custom = controls::is_checked(st.custom);
    s.accent_color = if custom { color(st.accent)? } else { None };
    s.background_color = if custom { color(st.background)? } else { None };
    s.sidebar_width = window_text(st.sidebar)
        .trim()
        .parse()
        .map_err(|_| (P_BROWSE, trf!("側欄寬度需介於 {SIDEBAR_MIN} 與 {SIDEBAR_MAX}。", "The sidebar width must be between {SIDEBAR_MIN} and {SIDEBAR_MAX}.")))?;
    s.split_percent = window_text(st.split)
        .trim()
        .trim_end_matches('%')
        .parse()
        .map_err(|_| (P_BROWSE, trf!("左欄比例需介於 {SPLIT_MIN}% 與 {SPLIT_MAX}%。", "The left pane ratio must be between {SPLIT_MIN}% and {SPLIT_MAX}%.")))?;
    s.show_brand = controls::is_checked(st.brand);
    s.custom_logo = st.effective_logo().is_some();
    s.compact_rows = controls::is_checked(st.compact);
    s.show_extensions = controls::is_checked(st.extensions);
    s.restore_tabs = controls::is_checked(st.restore_tabs);
    s.preview = controls::is_checked(st.preview_on);
    s.space_preview = st.preview_space.get();
    s.update_reminders = controls::is_checked(st.reminders);
    // 超出範圍的是側欄寬度或左欄比例（在「檔案瀏覽」），其他（文字大小）在「文字與語言」；顏色在上面就檢查過了
    let page = if !(SIDEBAR_MIN..=SIDEBAR_MAX).contains(&s.sidebar_width) || !(SPLIT_MIN..=SPLIT_MAX).contains(&s.split_percent) { P_BROWSE } else { P_TEXT };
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
    let heading = if accent { tr!("重點色", "Accent color") } else { tr!("背景色", "Background") };
    if let Some(c) = super::colorpick::pick(dlg, current, heading, &presets) {
        set_window_text(target, &color_to_hex((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8));
    }
}

/// 顯示對話方塊（強制回應）；按「儲存」且驗證通過時回傳新設定，以及和 Windows 整合的選項要不要開著。
/// `integration` 是目前的狀態。
pub fn show(owner: HWND, current: &Settings, integration: Integration) -> Option<(Settings, Integration)> {
    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let fonts = Fonts {
        normal: theme::ui_font(9, percent, false, t.dpi),
        bold: theme::ui_font(9, percent, true, t.dpi),
        small: theme::ui_font(8, percent, false, t.dpi),
        heading: theme::ui_font(13, percent, true, t.dpi),
    };
    let k = |v: i32| scale(v * percent as i32 / 100, t.dpi);
    let (cw, ch) = (k(BASE_W), k(BASE_H));
    // 置中在主視窗上，但不超出螢幕的工作區；依框線補足視窗大小，使內容區正好是 cw×ch
    let dlg = modal::create(owner, CLASS, tr!("設定", "Settings"), cw, ch, &work);
    if dlg == 0 {
        return None;
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);

    let mut st = Box::new(State {
        base: current.clone(),
        result: None,
        integration,
        done: false,
        page: P_TEXT,
        nav: [0; PAGES],
        pages: Default::default(),
        sizes: [0; 4],
        size_note: 0,
        preview: RECT::default(),
        segments: [0; 3],
        languages: [0; 3],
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
        restore_tabs: 0,
        preview_on: 0,
        preview_mode: 0,
        preview_label: 0,
        preview_note: 0,
        preview_space: std::cell::Cell::new(false),
        default_fm: 0,
        win_e: 0,
        win_e_note: 0,
        in_use: 0,
        in_use_note: 0,
        picker: 0,
        reminders: 0,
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
        logo_current: if current.custom_logo { app::load_logo(current) } else { None },
        logo_choice: std::cell::RefCell::new(LogoChoice::Keep),
        previewed: std::cell::RefCell::new(None),
    });
    let (f_normal, f_small, f_heading) = (st.fonts.normal, st.fonts.small, st.fonts.heading);
    let bar_top = ch - k(BAR_H);

    // 左邊：分類導覽
    let nav_h = k(40);
    for page in 0..PAGES {
        let r = RECT::new(k(12), k(16) + page as i32 * (nav_h + k(4)), k(NAV_W) - k(24), nav_h);
        st.nav[page] = button(dlg, NAV_FIRST + page as u16, Kind::Nav(page_glyph(page)), page_title(page), r, &st.fonts);
    }

    // 右邊：各分類的內容
    let x0 = k(NAV_W + MARGIN);
    let right = cw - k(MARGIN);
    let full_w = right - x0;
    let cx = x0 + k(LABEL_W);
    let ctrl_w = right - cx;
    let row_h = k(32);
    let note_h = theme::line_height(f_small) + t.s(2);
    // 勾選方塊的文字從這裡開始（說明文字對齊它）
    let toggle_text = x0 + t.s(34);
    let heading_h = theme::line_height(f_heading) + t.s(4);
    for page in 0..PAGES {
        let h = label(dlg, page_title(page), RECT::new(x0, k(22), full_w, heading_h), f_heading);
        st.pages[page].push(h);
    }
    let top = k(22) + heading_h + k(18);

    // 文字與語言
    {
        let p = P_TEXT;
        let mut y = top;
        let h = label(dlg, tr!("文字大小", "Text size"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let seg_w = (ctrl_w - k(6) * 3) / 4;
        for i in 0..TEXT_SIZES.len() {
            let h = button(dlg, SIZE_FIRST + i as u16, Kind::Segment, size_label(i), RECT::new(cx + i as i32 * (seg_w + k(6)), y, seg_w, row_h), &st.fonts);
            st.sizes[i] = h;
            st.pages[p].push(h);
        }
        y += row_h + k(8);
        // 範例檔名：放得下最大的文字（150%），切換級距時框的大小不變
        let biggest = theme::ui_font(9, TEXT_SIZES[TEXT_SIZES.len() - 1], false, t.dpi);
        let preview_h = (theme::line_height(biggest) + t.s(18)).max(k(44));
        unsafe {
            DeleteObject(biggest);
        }
        st.preview = RECT::new(cx, y, ctrl_w, preview_h);
        y += preview_h + k(6);
        st.size_note = note(dlg, "", RECT::new(cx, y, ctrl_w, note_h * 2), f_small);
        st.pages[p].push(st.size_note);
        y += note_h * 2 + k(14);
        let h = label(dlg, tr!("介面語言", "Language"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        // 語言名稱用它自己的文字寫（看不懂目前的語言也找得到）
        let seg3 = (ctrl_w - k(6) * 2) / 3;
        for (i, (cid, text)) in [(LANG_SYSTEM, tr!("跟隨系統", "System")), (LANG_CHINESE, "繁體中文"), (LANG_ENGLISH, "English")].into_iter().enumerate() {
            let h = button(dlg, cid, Kind::Segment, text, RECT::new(cx + i as i32 * (seg3 + k(6)), y, seg3, row_h), &st.fonts);
            st.languages[i] = h;
            st.pages[p].push(h);
        }
        y += row_h + k(4);
        let h = note(dlg, tr!("換了語言要重新開啟 Stillfeather 才會套用。", "A new language applies after Stillfeather restarts."), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
    }

    // 勾選方塊與它下面的說明（回傳下一列的 y）
    let toggle = |st: &mut State, page: usize, cid: u16, text: &str, explain: Option<&str>, x: i32, y: i32| -> (HWND, i32) {
        let h = button(dlg, cid, Kind::Toggle, text, RECT::new(x, y, right - x, row_h), &st.fonts);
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
    // 名稱、文字框與範圍說明（回傳文字框與下一列的 y）
    let number = |st: &mut State, page: usize, cid: u16, name: &str, range: &str, y: i32| -> (HWND, i32) {
        let h = label(dlg, name, RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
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
        let h = label(dlg, tr!("深淺色", "Light or dark"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        for (i, (cid, text)) in [(SEG_SYSTEM, tr!("跟隨系統", "System")), (SEG_LIGHT, tr!("淺色", "Light")), (SEG_DARK, tr!("深色", "Dark"))].into_iter().enumerate() {
            let h = button(dlg, cid, Kind::Segment, text, RECT::new(cx + i as i32 * (seg3 + k(6)), y, seg3, row_h), &st.fonts);
            st.segments[i] = h;
            st.pages[p].push(h);
        }
        y += row_h + k(14);
        let h = label(dlg, tr!("主題", "Theme"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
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
        let h = note(dlg, tr!("每個主題都有調好的淺色與深色，跟著上面的深淺色切換。", "Each theme has tuned light and dark colors that follow the setting above."), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
        y += note_h + k(16);
        let (h, mut y) = toggle(
            &mut st,
            p,
            T_CUSTOM,
            tr!("自訂顏色（進階）", "Custom colors (advanced)"),
            Some(tr!("取代主題的重點色或背景色。背景色也決定深淺，太接近中間亮度時文字會不好讀。", "Replaces the theme's accent or background. The background also decides light or dark; mid-brightness colors make text hard to read.")),
            x0,
            y,
        );
        st.custom = h;
        let pick_w = k(96);
        let reset_w = k(72);
        let edit_w = (ctrl_w - pick_w - reset_w - k(20)).min(k(180));
        let reset_x = cx + edit_w + k(10) + pick_w + k(10);
        let h = label(dlg, tr!("重點色", "Accent color"), RECT::new(x0 + t.s(34), y, k(LABEL_W) - k(8) - t.s(34), row_h), f_normal);
        st.pages[p].push(h);
        st.accent = edit(dlg, ACCENT_EDIT, RECT::new(cx, y, edit_w, row_h), &mut st, p);
        st.pages[p].push(st.accent);
        let pick = button(dlg, ACCENT_PICK, Kind::Text, tr!("選色…", "Pick…"), RECT::new(cx + edit_w + k(10), y, pick_w, row_h), &st.fonts);
        st.pages[p].push(pick);
        st.custom_parts.extend([st.accent, pick]);
        st.accent_reset = button(dlg, ACCENT_RESET, Kind::Text, tr!("重設", "Reset"), RECT::new(reset_x, y, reset_w, row_h), &st.fonts);
        st.pages[p].push(st.accent_reset);
        y += row_h + k(10);
        let h = label(dlg, tr!("背景色", "Background"), RECT::new(x0 + t.s(34), y, k(LABEL_W) - k(8) - t.s(34), row_h), f_normal);
        st.pages[p].push(h);
        st.background = edit(dlg, BG_EDIT, RECT::new(cx, y, edit_w, row_h), &mut st, p);
        st.pages[p].push(st.background);
        let pick = button(dlg, BG_PICK, Kind::Text, tr!("選色…", "Pick…"), RECT::new(cx + edit_w + k(10), y, pick_w, row_h), &st.fonts);
        st.pages[p].push(pick);
        st.custom_parts.extend([st.background, pick]);
        st.bg_reset = button(dlg, BG_RESET, Kind::Text, tr!("重設", "Reset"), RECT::new(reset_x, y, reset_w, row_h), &st.fonts);
        st.pages[p].push(st.bg_reset);
        y += row_h + k(4);
        let h = note(dlg, tr!("留白（或按「重設」）使用主題的顏色；格式為 #RRGGBB。", "Leave blank (or press Reset) to use the theme's color. Format: #RRGGBB"), RECT::new(cx, y, ctrl_w, note_h), f_small);
        st.pages[p].push(h);
    }

    // 側欄圖示
    {
        let p = P_BRAND;
        let y = top;
        let (h, y) = toggle(
            &mut st,
            p,
            T_BRAND,
            tr!("在側欄上方顯示圖示與名稱", "Show the logo and name at the top of the sidebar"),
            Some(tr!(
                "關掉時資料夾樹往上移、補滿上面的空白，說明按鈕改放在右上角（也可以按 F1）。",
                "When off, the folder tree moves up to fill the space, and Help moves to the top right (F1 works too)."
            )),
            x0,
            y,
        );
        st.brand = h;
        let h = label(dlg, tr!("圖示", "Logo"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        st.logo_preview = RECT::new(cx, y, ctrl_w.min(k(340)), k(64));
        let mut y = y + k(64) + k(12);
        let pick_w = k(tr!(132, 150));
        st.logo_pick = button(dlg, LOGO_PICK, Kind::Text, tr!("換成圖片…", "Use a picture…"), RECT::new(cx, y, pick_w, row_h), &st.fonts);
        st.pages[p].push(st.logo_pick);
        st.logo_reset = button(dlg, LOGO_RESET, Kind::Text, tr!("用原本的圖示", "Use the original logo"), RECT::new(cx + pick_w + k(10), y, k(tr!(132, 170)), row_h), &st.fonts);
        st.pages[p].push(st.logo_reset);
        y += row_h + k(8);
        let text = tr!(
            "可以用 PNG、JPG、BMP、GIF、ICO 等圖片，透明背景的 PNG 最好看；寬的圖片照比例放。會縮小後另外存一份，原本的檔案搬走或刪掉也沒關係。按「儲存」才會換上。",
            "PNG, JPG, BMP, GIF, ICO and other pictures work; a PNG with a transparent background looks best, and wide pictures keep their shape. A resized copy is stored, so moving or deleting the original is fine. It changes when you press Save."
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

    // 檔案瀏覽
    {
        let p = P_BROWSE;
        let y = top;
        let (h, y) = toggle(&mut st, p, T_COMPACT, tr!("緊湊清單", "Compact list"), Some(tr!("列高較矮，一次看得到更多項目。", "Shorter rows, so more items fit on screen.")), x0, y);
        st.compact = h;
        let (h, y) = toggle(&mut st, p, T_EXT, tr!("顯示副檔名", "Show file extensions"), None, x0, y);
        st.extensions = h;
        let (h, y) = number(&mut st, p, SIDEBAR_EDIT, tr!("側欄寬度", "Sidebar width"), &trf!("{SIDEBAR_MIN}–{SIDEBAR_MAX} 像素", "{SIDEBAR_MIN}–{SIDEBAR_MAX} pixels"), y);
        st.sidebar = h;
        let (h, y) = number(&mut st, p, SPLIT_EDIT, tr!("雙欄模式的左欄比例", "Left pane in dual view"), &format!("{SPLIT_MIN}–{SPLIT_MAX} %"), y);
        st.split = h;
        let (h, _) = toggle(&mut st, p, T_RESTORE, tr!("還原上次的分頁", "Restore last tabs"), Some(tr!("開啟 Stillfeather 時，把上次開著的分頁開回來。", "Reopen the tabs from last time when Stillfeather starts.")), x0, y);
        st.restore_tabs = h;
    }

    // 預覽
    {
        let p = P_PREVIEW;
        let y = top;
        let (h, y) = toggle(
            &mut st,
            p,
            T_PREVIEW,
            tr!("啟用快速預覽", "Quick preview"),
            Some(tr!(
                "不必開啟檔案，就能看圖片、影片、PDF、文字與程式碼的內容。關閉後仍可從右鍵選單的「快速預覽」開啟。",
                "See images, videos, PDFs, text and code without opening them. When off, you can still use “Quick preview” in the right-click menu."
            )),
            x0,
            y,
        );
        st.preview_on = h;
        // 預覽方式：縮排在總開關底下的下拉選單
        let indent = t.s(34);
        st.preview_label = label(dlg, tr!("預覽方式", "Preview mode"), RECT::new(x0 + indent, y, k(LABEL_W) - k(8) - indent, row_h), f_normal);
        st.pages[p].push(st.preview_label);
        st.preview_mode = button(dlg, PREVIEW_MODE, Kind::Menu(glyph::PREVIEW), "", RECT::new(cx, y, k(220).min(ctrl_w), row_h), &st.fonts);
        st.pages[p].push(st.preview_mode);
        let y = y + row_h + k(6);
        // 說明可能要兩行（英文比較長）
        st.preview_note = note(dlg, "", RECT::new(cx, y, ctrl_w, note_h * 2 + t.s(4)), f_small);
        st.pages[p].push(st.preview_note);
    }

    // Windows 整合
    {
        let p = P_WINDOWS;
        let y = top;
        let (h, y) = toggle(&mut st, p, T_DEFAULT_FM, tr!("設為預設檔案總管（Win+E 與開啟資料夾）", "Set as default file manager (Win+E and opening folders)"), None, x0, y);
        st.default_fm = h;
        // 攔截 Win+E：屬於「設為預設檔案總管」，放在它下面、縮排；沒有勾選時停用並說明原因
        let ix = x0 + k(28);
        let h = button(dlg, T_WIN_E, Kind::Toggle, tr!("攔截 Win+E 按鍵，改開 Stillfeather", "Intercept Win+E and open Stillfeather"), RECT::new(ix, y - k(8), right - ix, row_h), &st.fonts);
        st.win_e = h;
        st.pages[p].push(h);
        let nx = ix + t.s(34);
        st.win_e_note = note(dlg, "", RECT::new(nx, y - k(8) + row_h + t.s(2), right - nx, note_h * 2), f_small);
        st.pages[p].push(st.win_e_note);
        let y = y - k(8) + row_h + note_h * 2 + k(10);
        // 桌面與檔案總管的「檔案使用中」：一樣屬於「設為預設檔案總管」（同一個背景程序）
        let h = button(dlg, T_IN_USE, Kind::Toggle, tr!("桌面的「檔案使用中」也說出是哪個程式", "Name the program in the desktop's “File In Use” too"), RECT::new(ix, y, right - ix, row_h), &st.fonts);
        st.in_use = h;
        st.pages[p].push(h);
        st.in_use_note = note(dlg, "", RECT::new(nx, y + row_h + t.s(2), right - nx, note_h * 2), f_small);
        st.pages[p].push(st.in_use_note);
        let y = y + row_h + note_h * 2 + k(18);
        let (h, _) = toggle(
            &mut st,
            p,
            T_PICKER,
            tr!("其他程式開啟或儲存檔案時也用 Stillfeather", "Use Stillfeather for other programs' Open and Save dialogs"),
            Some(tr!("例如網頁上傳檔案、另存新檔。", "For example uploading files in a browser, or Save As.")),
            x0,
            y,
        );
        st.picker = h;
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
        let h = label(
            dlg,
            tr!("點一下命令，再直接按想要的按鍵組合（例如 Ctrl+Shift+K）；Esc 取消。改過的命令前面有小圓點，按「還原」改回預設。", "Click a command, then press the key combination you want (for example Ctrl+Shift+K); Esc cancels. Changed commands have a dot; “Reset” restores the default."),
            RECT::new(x0, note_y, full_w, note_h * 2),
            f_small,
        );
        st.pages[p].push(h);
        let list_top = note_y + note_h * 2 + k(8);
        let list = RECT::new(x0, list_top, full_w, (bar_top - k(12) - list_top).max(k(120)));
        let fonts = super::keylist::Fonts { normal: st.fonts.normal, small: st.fonts.small };
        st.keys = super::keylist::create(dlg, KEY_LIST, list, fonts, st.percent, current.shortcuts.clone());
        st.pages[p].push(st.keys);
    }
    {
        let p = P_ABOUT;
        let mut y = top;
        let h = label(dlg, tr!("目前版本", "Version"), RECT::new(x0, y, k(LABEL_W) - k(8), row_h), f_normal);
        st.pages[p].push(h);
        let h = label(dlg, super::update::VERSION, RECT::new(cx, y, ctrl_w, row_h), f_normal);
        st.pages[p].push(h);
        y += row_h + k(10);
        // 英文的「Check for updates」比較長
        let check_w = k(tr!(110, 150));
        check = button(dlg, CHECK_UPDATES, Kind::Text, tr!("檢查更新", "Check for updates"), RECT::new(cx, y, check_w, row_h), &st.fonts);
        st.pages[p].push(check);
        update_note = note(dlg, "", RECT::new(cx + check_w + k(12), y + (row_h - note_h) / 2, right - cx - check_w - k(12), note_h), f_small);
        st.pages[p].push(update_note);
        y += row_h + k(18);
        let (h, _) = toggle(
            &mut st,
            p,
            T_REMINDERS,
            tr!("啟動時提醒更新", "Remind me about updates"),
            Some(tr!("Stillfeather 開著時在背景檢查，有新版本就提醒；關掉後仍可按「檢查更新」。", "Stillfeather checks in the background while it's open and tells you about new versions. You can still use Check for updates when this is off.")),
            x0,
            y,
        );
        st.reminders = h;
    }
    // 意見回報：說明、多行文字框、「送出」與狀態
    {
        let p = P_FEEDBACK;
        let mut y = top;
        let intro_h = note_h * tr!(5, 6);
        let h = note(
            dlg,
            tr!(
                "遇到問題、想要的功能或任何建議，最好直接在這裡回報：寫在下面按「送出」，會直接寄給開發者，不用填 email。除了你寫的內容，只附上 Stillfeather 版本、Windows 版本與介面語言，不會附上帳號、電腦名稱、檔案或資料夾名稱（透過 FormSubmit 服務轉寄）。萬一擔心沒寄到，也可以按右下角的「到 GitHub 回報」（需要 GitHub 帳號）。",
                "The best place to report a problem or suggest a feature is right here: write it below and press Send; it goes straight to the developer, no email address needed. Only the Stillfeather version, Windows version and interface language are added; no account, computer name, files or folder names (delivered through the FormSubmit service). If you're worried it didn't arrive, you can also use Report on GitHub at the bottom right (needs a GitHub account)."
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
        let send_w = k(tr!(96, 110));
        let send = button(dlg, FEEDBACK_SEND, Kind::Text, tr!("送出", "Send"), RECT::new(x0, send_y, send_w, row_h), &st.fonts);
        st.feedback_send = send;
        st.pages[p].push(send);
        let gh_w = k(tr!(150, 172));
        let gh = button(dlg, FEEDBACK_GITHUB, Kind::Pill(glyph::LINK), tr!("到 GitHub 回報", "Report on GitHub"), RECT::new(right - gh_w, send_y, gh_w, row_h), &st.fonts);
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
    st.reset = button(dlg, RESET, Kind::Text, &reset_text(P_TEXT), RECT::new(k(20), by, k(200), k(36)), &st.fonts);
    let cancel = button(dlg, IDCANCEL as u16, Kind::Text, tr!("取消", "Cancel"), RECT::new(cw - k(MARGIN) - k(96), by, k(96), k(36)), &st.fonts);
    let save_btn = button(dlg, IDOK as u16, Kind::Text, tr!("儲存", "Save"), RECT::new(cw - k(MARGIN) - k(96) * 2 - k(10), by, k(96), k(36)), &st.fonts);
    controls::set_primary(save_btn);
    let _ = cancel;
    for page in 0..PAGES {
        fill_page(&st, page, current, integration);
    }

    let raw = Box::into_raw(st);
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        show_page(dlg, &mut *raw, P_TEXT);
        size_changed(&*raw);
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus((*raw).nav[P_TEXT]);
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
        st.result.map(|r| (r, st.integration))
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
    let page = (st.page as isize + delta).rem_euclid(PAGES as isize) as usize;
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
    let r = st.preview;
    theme::round_rect(hdc, &r, t.s(10), Some(p.background), Some(p.line));
    let pct = st.text_size();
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
    theme::draw_text(hdc, tr!("會議紀錄 Notes.docx", "Meeting notes.docx"), &name_r, font, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let size_r = RECT { left: r.right - st.k(14) - size_w, right: r.right - st.k(14), ..r };
    theme::draw_text(hdc, size_text, &size_r, font, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    DeleteObject(font);
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // 「預覽方式」下拉選單的項目是自己畫的（字型跟著文字大小）
    if let Some(r) = menu::owner_draw(msg, wparam, lparam) {
        return r;
    }
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let t = app::theme();
    match msg {
        WM_FEEDBACK_DONE => {
            feedback_done(hwnd, st);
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
                let nav = RECT { left: 0, top: 0, right: st.k(NAV_W), bottom: bar_top };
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
                if st.page == P_TEXT {
                    paint_preview(buf.hdc, st);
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
                c if (SIZE_FIRST..SIZE_FIRST + TEXT_SIZES.len() as u16).contains(&c) => {
                    check_one(&st.sizes, Some((c - SIZE_FIRST) as usize));
                    size_changed(st);
                }
                SEG_SYSTEM | SEG_LIGHT | SEG_DARK => {
                    check_one(&st.segments, Some((cid - SEG_SYSTEM) as usize));
                    refresh_swatches(st);
                }
                c if (THEME_FIRST..THEME_FIRST + PRESETS.len() as u16).contains(&c) => check_one(&st.tiles, Some((c - THEME_FIRST) as usize)),
                T_CUSTOM => custom_changed(st),
                T_BRAND => brand_changed(st),
                LOGO_PICK => pick_logo(hwnd, st),
                LOGO_RESET => {
                    *st.logo_choice.borrow_mut() = LogoChoice::Default;
                    brand_changed(st);
                }
                T_PREVIEW => preview_changed(st),
                // 快速鍵清單改了：分類按鈕上的「•」跟著更新
                KEY_LIST => sync_key_tabs(st),
                c if (KEY_TAB_FIRST..KEY_TAB_FIRST + 5).contains(&c) => {
                    st.key_section = (c - KEY_TAB_FIRST) as usize;
                    super::keylist::set_section(st.keys, super::keylist::SECTIONS[st.key_section]);
                    sync_key_tabs(st);
                }
                PREVIEW_MODE => pick_preview_mode(hwnd, st),
                LANG_SYSTEM | LANG_CHINESE | LANG_ENGLISH => check_one(&st.languages, Some((cid - LANG_SYSTEM) as usize)),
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
                FEEDBACK_SEND => send_feedback(hwnd, st),
                FEEDBACK_GITHUB => open_issues(hwnd, st),
                CHECK_UPDATES => {
                    if UPDATE_READY.load(Ordering::Relaxed) {
                        // 立即更新：和「儲存」一樣先儲存並關閉設定，主視窗接著下載更新
                        if save(hwnd, st) {
                            UPDATE_NOW.store(true, Ordering::Relaxed);
                        }
                    } else {
                        let text = if super::update::start_check(true) { tr!("正在檢查…", "Checking…") } else { tr!("這一版沒有設定更新來源", "This build has no update source") };
                        update_status(text);
                    }
                }
                RESET => {
                    // 只還原目前這個分類；常用位置等其他設定不動，按「儲存」才套用
                    let d = Settings { favorites: st.base.favorites.clone(), ..Default::default() };
                    fill_page(st, st.page, &d, Integration::DEFAULT);
                }
                // 攔截 Win+E 只在設為預設檔案總管時有作用
                T_DEFAULT_FM => win_e_changed(st),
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
                || matches!(cid, LANG_SYSTEM | LANG_CHINESE | LANG_ENGLISH | KEY_LIST | CHECK_UPDATES | T_DEFAULT_FM | T_WIN_E | T_IN_USE | T_PICKER | T_REMINDERS | T_RESTORE | FEEDBACK_EDIT | FEEDBACK_SEND | FEEDBACK_GITHUB)
                || cid == IDOK as u16
                || cid == IDCANCEL as u16
                || (edit_box && code != EN_CHANGE);
            if !skip && !st.done {
                live_preview(hwnd, st);
            }
            return 0;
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
        WM_SYSCOMMAND => {
            if wparam & 0xFFF0 == SC_KEYMENU && lparam != b' ' as LPARAM {
                return 0;
            }
        }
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
        let layout_percent = |text_size, work: &RECT, dpi| modal::layout_percent(text_size, work, dpi, BASE_W, BASE_H);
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
            assert!(reset_text(page).contains(page_title(page)));
        }
    }
}
