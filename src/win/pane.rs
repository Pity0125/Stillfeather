//! 檔案清單（每欄一個虛擬化 ListView，分頁切換時只換資料，不另建控制項）。

use super::anim;
use super::shellmenu::{self, Cmd, Part, Pick};
use super::shellworker::Source;

/// 選取項目的 Windows 右鍵選單中，Stillfeather 已經有同樣命令的項目（藏起來，避免重複）。
/// 「固定到開始」那幾個（pintostartscreen 起）Windows 只讓檔案總管執行，別的程式呼叫會回 0x80070005：
/// 藏起來，改給 Stillfeather 的「在檔案總管固定到開始」
pub(super) const ITEM_HIDDEN_VERBS: &[&str] = &["open", "explore", "opennewwindow", "opennewprocess", "opennewtab", "cut", "copy", "paste", "delete", "rename", "properties", "copyaspath", "powershell", "pintostartscreen", "unpinfromstartscreen", "startpin", "startunpin"];
/// 「網路」上的電腦和裝置的 Windows 右鍵選單中不需要的項目：開啟由 Stillfeather 處理，檔案的動作用不上；
/// 「內容」留 Windows 自己的。
pub(super) const NETWORK_HIDDEN_VERBS: &[&str] = &["open", "explore", "opennewwindow", "opennewprocess", "opennewtab", "cut", "copy", "paste", "delete", "rename", "copyaspath", "powershell", "pintohome", "pintostartscreen", "unpinfromstartscreen", "startpin", "startunpin"];
/// 資料夾空白處的 Windows 右鍵選單中，Stillfeather 已經有的項目。
pub(super) const BACKGROUND_HIDDEN_VERBS: &[&str] = &["paste", "properties", "refresh", "powershell"];

/// Stillfeather 的右鍵命令在精簡右鍵選單裡的代號（見 feather_core::menufilter::BUILTINS）
/// 空白處選單最下面的「檔案瀏覽設定」
const BROWSE_SETTINGS: u16 = id::SETTINGS_PAGE + settings_dialog::P_BROWSE as u16;

pub(super) fn menu_key(cmd: u16) -> &'static str {
    match cmd {
        id::OPEN => "open",
        id::OPEN_NEW_TAB => "newtab",
        id::OPEN_POWERSHELL => "powershell",
        id::OPEN_LOCATION => "location",
        id::QUICKLOOK => "preview",
        id::CUT => "cut",
        id::COPY => "copy",
        id::PASTE => "paste",
        id::RENAME => "rename",
        id::NAME_FROM_FILES => "namefrom",
        id::DELETE => "delete",
        id::ADD_FAVORITE | id::REMOVE_FAVORITE => "pin",
        id::ADD_TO_START => "startmenu",
        id::EDIT_NOTE => "note",
        id::MOVE_TO_NEW_FOLDER => "tofolder",
        id::COPY_PATH => "copypath",
        id::PROPERTIES => "properties",
        id::UNDO => "undo",
        id::REFRESH => "refresh",
        id::NEW_FOLDER => "newfolder",
        id::SELECT_ALL => "selectall",
        _ => "",
    }
}
use super::app::{self, id, App, NavKind, TIMER_SELECTION, WM_APP_RENAME, WM_APP_SELECTION};
use super::preview;
use super::settings_dialog;
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::entry::{CloudState, Entry};
use feather_core::fileicons::Badges;
use feather_core::folderviews;
use feather_core::menufilter;
use feather_core::format::format_size;
use feather_core::keymap;
use feather_core::paths;
use feather_core::sorting;
use feather_core::recyclebin;
use feather_core::searchquery::Ymd;
use feather_core::typeahead;
use feather_core::view::{self, ViewMode};
use feather_core::workspace::{Side, TabId};

/// 清單の欄位：（中文標題, 英文標題, 日本語標題, 寬度, 對齊）。拍攝日期、尺寸、長度只在相片資料夾
/// （或依這些欄位排序）時有寬度（見 [`MediaCols`]）；所在位置一律在最後一欄。
/// 名稱以外的欄位可以在設定裡不顯示（`Settings::hidden_columns`）。
const COLUMNS: [(&str, &str, &str, i32, i32); 11] = [
    ("名稱", "Name", "名前", 270, LVCFMT_LEFT),
    ("大小", "Size", "サイズ", 90, LVCFMT_RIGHT),
    ("類型", "Type", "種類", 90, LVCFMT_LEFT),
    ("修改日期", "Date modified", "更新日時", 145, LVCFMT_LEFT),
    ("拍攝日期", "Date taken", "撮影日時", 0, LVCFMT_LEFT),
    ("尺寸", "Dimensions", "大きさ", 0, LVCFMT_LEFT),
    ("長度", "Length", "長さ", 0, LVCFMT_RIGHT),
    ("狀態", "Status", "状態", 0, LVCFMT_LEFT),
    ("到期", "Due", "期限", 0, LVCFMT_LEFT),
    ("備註", "Notes", "メモ", 200, LVCFMT_LEFT),
    ("所在位置", "Location", "場所", 260, LVCFMT_LEFT),
];

/// 「所在位置」欄的文字：搜尋這個資料夾時是相對於搜尋起點的路徑（例如「下載\專案企劃」），比完整路徑短很多；
/// 搜尋整台電腦時是完整路徑。完整位置在滑鼠停著時顯示（見 location_tip_target）。
fn location_text(tab: &app::Tab, e: &Entry) -> String {
    if tab.search_mode && !tab.search_global && !tab.path.is_empty() {
        paths::relative_location(&tab.path, &e.dir)
    } else {
        recyclebin::shown_dir(&e.dir).to_string()
    }
}

/// 清單空著時說明下面的按鈕
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum EmptyButton {
    ClearFilters,
    /// 「網路」頁什麼都沒找到：開 Windows 的進階共用設定（網路探索）
    Sharing,
}

/// 清單空著時在中間顯示的說明，與下面要不要附上按鈕。讀取中、搜尋中、還沒讀取的還原分頁不顯示
/// （狀態列已經說明）。
fn empty_message(tab: &app::Tab) -> Option<(String, Option<EmptyButton>)> {
    if tab.row_count() > 0 || tab.loading || tab.searching || tab.restored || (tab.path.is_empty() && !tab.search_mode) {
        return None;
    }
    // 讀不到（存取被拒、離線…）或取消了：原因直接寫在清單上
    if feather_core::i18n::is_problem_status(&tab.status) {
        return Some((tab.status.clone(), None));
    }
    if (tab.has_conditions() || tab.live.is_some()) && (tab.search_mode || !tab.entries.is_empty()) {
        return Some((trf!("沒有符合「{}」的項目", "Nothing matches “{}”", "「{}」に一致するものはありません", tab.condition_text()), Some(EmptyButton::ClearFilters)));
    }
    if tab.projects && tab.entries.is_empty() {
        return Some((tr!("沒有設了狀態的項目。\n在檔案或資料夾上按右鍵，從「狀態」選一個，就會列在這裡。", "Nothing has a status yet.\nRight-click a file or folder and pick one under Status to list it here.", "状態を設定した項目はありません。\nファイルやフォルダーを右クリックし、「状態」から選ぶとここに表示されます。").to_string(), None));
    }
    if tab.recent {
        return Some((tab.status.clone(), None));
    }
    if tab.search_mode {
        let q = tab.query.trim();
        return Some((if q.is_empty() { tr!("找不到符合的項目", "Nothing matches", "一致するものはありません").to_string() } else { trf!("找不到符合「{}」的項目", "Nothing matches “{}”", "「{}」に一致するものはありません", q) }, None));
    }
    if tab.entries.is_empty() {
        if tab.path == paths::NETWORK_PAGE {
            let text = tr!("沒有找到網路上的電腦或裝置。\n請確認 Windows 的「網路探索」已經開啟。", "No computers or devices were found on your network.\nMake sure network discovery is turned on in Windows.", "ネットワーク上にコンピューターやデバイスが見つかりませんでした。\nWindowsでネットワーク探索がオンになっていることを確認してください。");
            return Some((text.to_string(), Some(EmptyButton::Sharing)));
        }
        return Some((tr!("這個資料夾是空的", "This folder is empty", "このフォルダーは空です").to_string(), None));
    }
    // 選擇器的檔案類型藏起了全部的檔案
    Some((tr!("沒有符合這個檔案類型的項目", "Nothing here matches this file type", "このファイルの種類に一致するものはありません").to_string(), None))
}

/// 重新讀取前後認得同一列的鍵（小寫）：一般是完整路徑；資源回收筒的路徑帶著每次讀取都可能改變的編號，
/// 用那個項目的紀錄檔
fn row_key(tab: &app::Tab, e: &Entry) -> String {
    let record = tab.recycle.as_ref().and_then(|items| feather_core::recyclebin::parse_dir(&e.dir).and_then(|(_, i)| items.get(i)));
    match record {
        Some(b) => b.info.to_lowercase(),
        None => e.full_path().to_lowercase(),
    }
}

mod groups;

const LVIR_LABEL: i32 = 2;

/// 清單各欄對應的排序欄位（feather_core::sorting）
const LIST_SORT: [usize; 11] = [
    sorting::COL_NAME,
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

/// 所在位置欄（最後一欄）
const LOCATION_COL: usize = COLUMNS.len() - 1;
/// 狀態欄、到期欄
const STATUS_COL: usize = 7;
const DUE_COL: usize = 8;
/// 備註欄
const NOTE_COL: usize = 9;

/// 要顯示哪些屬性欄（拍攝日期、尺寸、長度）；見 App::media_sync
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::win) struct MediaCols {
    pub taken: bool,
    pub dims: bool,
    pub duration: bool,
}

impl MediaCols {
    pub fn any(&self) -> bool {
        self.taken || self.dims || self.duration
    }
}

/// 名稱欄自動寬度的上限（邏輯像素，含左邊的縮排）；再寬的空間留白。手動拉寬的照使用者的
const NAME_MAX: i32 = 320;
/// 有備註欄時名稱欄自動寬度的上限（多出來的給備註）
const NAME_MAX_NOTED: i32 = 280;
/// 備註欄（邏輯像素，跟著文字大小放大）：先保留的寬度、最寬，與窄到這樣就不顯示
const NOTE_RESERVE: i32 = 130;
const NOTE_WANT: i32 = 260;
const NOTE_SMALL: i32 = 70;
/// 「狀態」圓角標籤裡文字左右的留白（邏輯像素）
const PILL_PAD: i32 = 8;
/// 清單窄到放不下備註時，名稱欄可以讓到這麼窄（邏輯像素，跟著文字大小放大）
const NAME_MIN_NOTED: i32 = 150;
/// 「狀態」欄最後才收：雙欄這種窄清單，名稱欄可以再讓到這麼窄（邏輯像素，跟著文字大小放大）
const NAME_MIN_MARKED: i32 = 130;
/// 手動拉的名稱欄最窄（邏輯像素）
const NAME_WIDTH_MIN: i32 = 80;
/// 最後一欄右邊至少留多少空白（邏輯像素）；平常留清單寬度的 1/6（見 [`column_widths`]）
const RIGHT_BLANK: i32 = 32;
/// 名稱欄至少要有多寬（邏輯像素，跟著文字大小放大）；不夠時其他欄讓位
const NAME_MIN: i32 = 180;
/// 所在位置欄的寬度（邏輯像素，跟著文字大小放大）。路徑通常比這長：被截斷時滑鼠停上去顯示完整位置
const LOCATION_WANT: i32 = 160;
/// 所在位置欄窄於這個寬度就不顯示（邏輯像素，跟著文字大小放大）
const LOCATION_MIN: i32 = 110;

/// 詳細資料各欄的寬度（實際像素，依欄位順序：名稱、大小、類型、修改日期、拍攝日期、尺寸、長度、狀態、到期、備註、所在位置）。
/// `s` 依 DPI 縮放，`st` 再乘上文字大小。`size_min` 是大小欄的下限（資料夾大小打開時量出來的字寬）。
/// `marks`：清單裡有狀態、到期日時這兩欄要的寬度（量出來最寬的字，沒有是 0）。它們最後才收掉：
/// 放不下時依序拿掉類型、屬性欄、備註、所在位置，再拿掉到期、狀態。
/// `hidden`：設定裡不顯示的欄位（`sorting::COL_*`），寬度一律是 0。
/// 名稱欄優先：放不下時所在位置欄先縮窄，
/// 搜尋時（所在位置有用）再拿掉類型欄換位置，最後才拿掉所在位置；名稱仍不夠寬就拿掉類型欄。
/// 備註欄排在大小、修改日期之後、類型之前：名稱保留 NAME_MIN 之後放不下時，大小欄改窄、名稱欄最少讓到 NAME_MIN_NOTED
/// （日期照樣完整顯示），再放不下就不顯示；
/// 搜尋時放了備註就放不下所在位置的話，以所在位置為先。
/// 屬性欄（`media`）在名稱保留 NAME_MIN 之後放得下才顯示：拍攝日期優先，再來是尺寸、長度（放不下時先拿掉類型欄）；
/// 一般資料夾有屬性欄時不顯示所在位置（都在同一個資料夾）。
/// 欄位不撐滿整個寬度：右邊留下約清單寬度 1/6 的空白（同檔案總管），選取的底色只到最後一欄，
/// 可以從那裡框選、點一下取消選取（見 marquee.rs）。有備註欄時空白留 1/10。名稱欄不夠 NAME_MIN 時才吃掉這段空白（最少留 RIGHT_BLANK）。
#[allow(clippy::too_many_arguments)]
fn column_widths(avail: i32, search: bool, media: MediaCols, marks: (i32, i32), hidden: &[usize], size_min: i32, s: impl Fn(i32) -> i32, st: impl Fn(i32) -> i32) -> [i32; 11] {
    let shows = |col: usize| !hidden.contains(&col);
    let blank_min = s(RIGHT_BLANK);
    // 大小、修改日期欄的寬度（窄的清單用窄的）
    let size_date = |wide: bool| {
        let size = if !shows(sorting::COL_SIZE) { 0 } else { (if wide { st(78) } else { st(62) }).max(size_min) };
        let date = if !shows(sorting::COL_MODIFIED) { 0 } else if wide { st(140) } else { st(112) };
        (size, date)
    };
    let wide_mode = avail >= st(430);
    let (mut size, date) = size_date(wide_mode);
    // 狀態、到期先留位置（名稱最少讓到 NAME_MIN_NOTED、大小欄可以改窄）；留不下的依序拿掉到期、狀態
    let wanted_status = if shows(sorting::COL_STATUS) { marks.0 } else { 0 };
    let wanted_due = if shows(sorting::COL_DUE) { marks.1 } else { 0 };
    let (mut status, mut due) = (wanted_status, wanted_due);
    if status + due > 0 {
        let narrow = if wide_mode { size_date(false).0 } else { size };
        // 名稱欄留 `name` 時放得下的大小欄寬度（先試原本的，再試窄的）
        let room = |status: i32, due: i32, name: i32| [size, narrow].into_iter().find(|&w| avail - w - date - blank_min - name - status - due >= 0);
        match room(status, due, st(NAME_MIN_NOTED)) {
            Some(w) => size = w,
            None => {
                due = 0;
                // 狀態是最後才收的：名稱欄可以再讓一點
                match room(status, 0, st(NAME_MIN_NOTED)).or_else(|| room(status, 0, st(NAME_MIN_MARKED))) {
                    Some(w) => size = w,
                    None => status = 0,
                }
            }
        }
    }
    // 連狀態、到期都放不下了：其他可有可無的欄位一律不放
    let cramped = status < wanted_status || due < wanted_due;
    // 其他欄分剩下的寬度
    let rest = avail - status - due;
    // 名稱欄保留 `name_min` 之後還放得下多寬的備註
    let note_room = |size: i32, name_min: i32| rest - size - date - blank_min - name_min;
    let mut name_min = st(NAME_MIN);
    let mut note_min = 0;
    if shows(sorting::COL_NOTE) && !cramped {
        note_min = note_room(size, name_min).min(st(NOTE_RESERVE));
        if note_min < st(NOTE_SMALL) && wide_mode {
            // 大小欄改窄、名稱欄讓一點（日期不能被截掉）；這樣還是放不下就維持原樣、不放備註
            let narrow = size_date(false).0;
            let room = note_room(narrow, st(NAME_MIN_NOTED)).min(st(NOTE_RESERVE));
            if room >= st(NOTE_SMALL) {
                (size, name_min, note_min) = (narrow, st(NAME_MIN_NOTED), room);
            }
        }
        if note_min < st(NOTE_SMALL) {
            note_min = 0;
        }
    }
    let mut kind_full = if wide_mode && shows(sorting::COL_TYPE) && !cramped { st(118) } else { 0 };
    let want_location = search && avail >= st(600) && shows(sorting::COL_LOCATION) && !cramped;
    // 搜尋結果：備註擠掉所在位置時，備註縮窄或不顯示
    if want_location && note_min > 0 {
        let fits = |note: i32| rest - size - date - (avail / 10).max(blank_min) - note - name_min >= st(LOCATION_MIN);
        if !fits(note_min) {
            if fits(st(NOTE_SMALL)) {
                note_min = st(NOTE_SMALL);
            } else if rest - size - date - (avail / 6).max(blank_min) - name_min >= st(LOCATION_MIN) {
                note_min = 0;
            }
        }
    }
    let blank = (avail / if note_min > 0 { 10 } else { 6 }).max(blank_min);
    // 屬性欄：拍攝日期（和修改日期一樣寬）、尺寸、長度
    let taken_w = if wide_mode { st(140) } else { st(112) };
    let wanted_media = [(media.taken && shows(sorting::COL_TAKEN), taken_w), (media.dims && shows(sorting::COL_DIMENSIONS), st(100)), (media.duration && shows(sorting::COL_DURATION), st(64))];
    let mut media_w = [0; 3];
    let mut used = 0;
    for (i, (want, w)) in wanted_media.into_iter().enumerate() {
        if !want || cramped {
            continue;
        }
        let left = |kind: i32| rest - size - date - note_min - blank - used - kind - w - name_min;
        if left(kind_full) >= 0 || left(0) >= 0 {
            if left(kind_full) < 0 {
                kind_full = 0;
            }
            media_w[i] = w;
            used += w;
        } else {
            // 依優先順序：前面的放不下，後面的也不放
            break;
        }
    }
    let fixed = size + date + note_min + used + blank;
    // 名稱欄保留 `name_min` 之後，還剩多少給所在位置
    let room = |kind: i32| rest - fixed - kind - name_min;
    // 所在位置只在搜尋結果這種跨資料夾的清單才有用；一般資料夾每一列都一樣，不佔一欄
    let wanted = st(LOCATION_WANT);
    let (kind, location) = if !want_location {
        (kind_full, 0)
    } else if room(kind_full) >= st(LOCATION_MIN) {
        (kind_full, wanted.min(room(kind_full)))
    } else if search && room(0) >= st(LOCATION_MIN) {
        (0, wanted.min(room(0)))
    } else {
        (kind_full, 0)
    };
    let kind = if room(kind) < location { 0 } else { kind };
    let others = size + date + kind + location + used;
    let name_max = if note_min > 0 { st(NAME_MAX_NOTED) } else { st(NAME_MAX) };
    let name = (rest - others - note_min - blank).max((rest - others - note_min - blank_min).min(name_min)).min(name_max).max(s(80));
    let note = if note_min == 0 {
        0
    } else {
        (rest - others - name - blank).max((rest - others - name - blank_min).min(note_min)).min(st(NOTE_WANT)).max(st(NOTE_SMALL))
    };
    [name, size, kind, date, media_w[0], media_w[1], media_w[2], status, due, note, location]
}

/// 名稱欄照最長的檔名加寬到 `want`：先用右邊多出來的空白（照樣留下 [`column_widths`] 的 1/6 或 1/10），
/// 不夠再向備註欄借（備註欄最少留 `note_min`）。其他欄不動
fn widen_name(w: &mut [i32; 11], want: i32, avail: i32, note_min: i32, blank_min: i32) {
    let blank = (avail / if w[NOTE_COL] > 0 { 10 } else { 6 }).max(blank_min);
    let spare = (avail - w.iter().sum::<i32>() - blank).max(0);
    let add = (want - w[0]).max(0).min(spare);
    w[0] += add;
    let borrow = (want - w[0]).max(0).min((w[NOTE_COL] - note_min).max(0));
    w[0] += borrow;
    w[NOTE_COL] -= borrow;
}

/// 使用者拉過名稱欄：用他的寬度，但不超過清單（`room`），分隔線一定抓得到、拉得回來
fn name_width(user: i32, room: i32, min: i32) -> i32 {
    user.min(room).max(min)
}

/// 欄位標題（依介面語言）
/// 雲端同步狀態的小圓記號，和檔案總管的意思相同：藍色雲朵＝只在雲端；綠框打勾＝內容在這台電腦上；
/// 實心綠底打勾＝永遠保留在此裝置上
unsafe fn draw_cloud_state(hdc: HDC, p: &theme::Palette, r: RECT, state: CloudState) {
    let size = r.width();
    let green = if p.dark { rgb(92, 196, 122) } else { rgb(24, 134, 66) };
    let blue = if p.dark { rgb(108, 172, 244) } else { rgb(36, 112, 208) };
    let (fill, border) = match state {
        CloudState::Online => (p.surface, blue),
        CloudState::Local => (p.surface, green),
        CloudState::Pinned => (green, green),
    };
    theme::round_rect(hdc, &r, size, Some(fill), Some(border));
    match state {
        CloudState::Online => super::smooth::cloud(hdc, &r, (size * 4 + 2) / 5, 0.0, blue),
        CloudState::Local => super::smooth::check(hdc, &r, green),
        CloudState::Pinned => super::smooth::check(hdc, &r, p.surface),
    }
}

fn column_title(c: &(&'static str, &'static str, &'static str, i32, i32)) -> &'static str {
    tr!(c.0, c.1, c.2)
}

/// 並排與內容檢視在名稱下方顯示的欄位（欄位索引同 COLUMNS）。
fn tile_columns(mode: ViewMode, is_dir: bool) -> &'static [u32] {
    match (mode, is_dir) {
        (ViewMode::Tiles, false) => &[2, 1],
        (ViewMode::Tiles, true) => &[2],
        (ViewMode::Content, false) => &[2, 3, 1],
        (ViewMode::Content, true) => &[2, 3],
        _ => &[],
    }
}

/// 只選取第 `index` 列（也是焦點），並捲到看得見。
pub(super) fn select_only(list: HWND, index: usize) {
    set_item_state(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
    set_item_state(list, index as isize, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    send(list, LVM_SETSELECTIONMARK, 0, index as LPARAM);
    send(list, LVM_ENSUREVISIBLE, index, 0);
}

fn set_item_state(list: HWND, index: isize, state: u32, mask: u32) {
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.stateMask = mask;
    item.state = state;
    send_ptr(list, LVM_SETITEMSTATE, index as usize, &item);
}

fn next_item(list: HWND, start: isize, flags: u32) -> isize {
    send(list, LVM_GETNEXTITEM, start as usize, flags as LPARAM)
}

/// 圖示檢視一格的大小（寬, 高）
fn item_spacing(list: HWND) -> (i32, i32) {
    let v = send(list, LVM_GETITEMSPACING, 0, 0) as u32;
    ((v & 0xFFFF) as i32, (v >> 16) as i32)
}

fn header_of(list: HWND) -> HWND {
    send(list, LVM_GETHEADER, 0, 0)
}

impl App {
    pub(super) fn create_list(&mut self, cid: u16, side: Side) -> HWND {
        let class = wide("SysListView32");
        let name = wide(if side == Side::Left { tr!("左欄檔案清單", "Left pane file list", "左ペインのファイル一覧") } else { tr!("右欄檔案清單", "Right pane file list", "右側のペインのファイル一覧") });
        let list = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                name.as_ptr(),
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS | LVS_REPORT | LVS_SHOWSELALWAYS | LVS_OWNERDATA | LVS_EDITLABELS | LVS_SHAREIMAGELISTS,
                0,
                0,
                10,
                10,
                self.hwnd,
                cid as HMENU,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        send(list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as LPARAM);
        for (i, c) in COLUMNS.iter().enumerate() {
            let (width, fmt) = (&c.3, &c.4);
            let mut text = wide(column_title(c));
            let col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                fmt: *fmt,
                cx: self.s(*width),
                pszText: text.as_mut_ptr(),
                cchTextMax: 0,
                iSubItem: i as i32,
                iImage: 0,
                iOrder: 0,
                cxMin: 0,
                cxDefault: 0,
                cxIdeal: 0,
            };
            send_ptr(list, LVM_INSERTCOLUMNW, i, &col);
        }
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL, self.icons.list);
        unsafe {
            (comctl().set_window_subclass)(list, list_subclass, side.index(), 0);
            (comctl().set_window_subclass)(header_of(list), header_subclass, side.index(), 0);
        }
        list
    }

    /// 兩欄都重新套用目前的檢視模式（圖示類檢視另外準備大圖示）。
    pub(super) fn apply_view(&mut self) {
        for side in [Side::Left, Side::Right] {
            self.apply_view_side(side);
        }
    }

    /// 這一欄的資料夾該用的檢視：有記錄就用記錄，否則用這個資料夾的預設（搜尋結果另外記一份）。
    pub(super) fn desired_view(&self, side: Side) -> ViewMode {
        let default = self.settings.view_mode;
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return default };
        let key = if tab.search_mode { folderviews::SEARCH_KEY } else { tab.path.as_str() };
        self.views.get(key).unwrap_or_else(|| self.folder_default_view(tab))
    }

    /// 資料夾沒記住檢視時用的：相片資料夾用大圖示顯示縮圖（和檔案總管相同），除非預設的檢視本來就有縮圖，
    /// 或使用者在「檢視 › 顯示」關掉了；其餘用預設的檢視。
    pub(super) fn folder_default_view(&self, tab: &app::Tab) -> ViewMode {
        let default = self.settings.view_mode;
        if self.settings.media_folder_icons && tab.media && !tab.search_mode && !default.shows_thumbnails() {
            ViewMode::Large
        } else {
            default
        }
    }

    /// 這一欄顯示縮圖時的方格邊長（目前的檢視不顯示縮圖時是 None）
    pub(super) fn thumb_edge(&self, side: Side) -> Option<i32> {
        self.view[side.index()].big_icon_px().map(|base| view::scaled_icon_px(base, self.theme.dpi))
    }

    /// 收到縮圖後（已合併）：重畫顯示縮圖的清單
    pub(super) fn redraw_thumbnails(&self) {
        for side in [Side::Left, Side::Right] {
            if self.thumb_edge(side).is_some() && (side == Side::Left || self.ws.dual) {
                invalidate(self.lists[side.index()]);
            }
        }
    }

    /// 收到捷徑、程式等的圖示後（已合併）：重畫顯示中的清單。清單每次畫都重新問圖示，
    /// 依檔案找到剛加進影像清單的索引，所以畫到的一定是對的列。
    pub(super) fn redraw_file_icons(&self) {
        for side in [Side::Left, Side::Right] {
            if side == Side::Left || self.ws.dual {
                invalidate(self.lists[side.index()]);
            }
        }
    }

    /// 換了資料夾（或分頁、開始搜尋）時，切成這個資料夾記住的檢視。
    pub(super) fn sync_view(&mut self, side: Side) {
        let want = self.desired_view(side);
        if self.view[side.index()] != want {
            self.view[side.index()] = want;
            self.sync_status_views();
            self.apply_view_side(side);
        }
    }

    pub(super) fn apply_view_side(&mut self, side: Side) {
        let list = self.lists[side.index()];
        if list == 0 {
            return;
        }
        let slot = side.index();
        let mode = self.view[slot];
        self.cancel_marquee(side);
        // 縮圖大小跟著檢視：還沒做的要求作廢，畫面上的項目重畫時再要求
        self.thumbs.forget_queue();
        // 換到沒有大小欄的檢視：原本在算的資料夾大小取消
        if mode == ViewMode::Details {
            self.sizes_touch(false);
        } else {
            self.sizes_drop(side);
        }
        let old_big = mode.big_icon_px().and_then(|base| self.icons.ensure_big(slot, view::scaled_icon_px(base, self.theme.dpi)));
        let lv = match mode {
            ViewMode::ExtraLarge | ViewMode::Large | ViewMode::Medium => LV_VIEW_ICON,
            ViewMode::Small => LV_VIEW_SMALLICON,
            ViewMode::List => LV_VIEW_LIST,
            ViewMode::Details => LV_VIEW_DETAILS,
            ViewMode::Tiles | ViewMode::Content => LV_VIEW_TILE,
        };
        send(list, LVM_SETIMAGELIST, LVSIL_NORMAL, self.icons.big[slot]);
        self.set_list_background(side);
        if self.icons.big[slot] != 0 {
            // 依新的圖示大小重算預設間距
            send(list, LVM_SETICONSPACING, 0, -1);
        }
        self.fit_tiles(side);
        if send(list, LVM_SETVIEW, lv, 0) == -1 && lv == LV_VIEW_TILE {
            send(list, LVM_SETVIEW, LV_VIEW_ICON, 0);
        }
        if lv == LV_VIEW_ICON {
            let (cx, mut cy) = item_spacing(list);
            // 預設的格子高度只夠標準大小的字：文字放大時加高到放得下兩行名稱，不然第二行會被下一排蓋掉
            let need = view::scaled_icon_px(mode.big_icon_px().unwrap_or(0), self.theme.dpi) + 2 * self.theme.fonts.body_height + self.s(9);
            if need > cy {
                cy = need;
                send(list, LVM_SETICONSPACING, 0, ((cy as u32) << 16 | cx as u32) as LPARAM);
            }
            self.icon_cell[slot] = (cx, cy);
        }
        self.list_fx[slot].clear();
        self.list_top[slot] = -1;
        self.unfold_focus(side);
        let focused = next_item(list, -1, LVNI_FOCUSED);
        if focused >= 0 {
            send(list, LVM_ENSUREVISIBLE, focused as usize, 0);
        }
        // 清單檢視加高、其他加寬（藏起捲軸）
        let placed = self.layout.lists[slot].width() > 0;
        if placed {
            self.fit_list_window(side);
        }
        self.fit_columns(side);
        // 橫的細線要不要換了（清單檢視，或欄位比清單寬）：整個重排，雙欄時讓出空間
        if placed && self.layout.hbar[slot] != self.needs_hbar(side) {
            self.relayout();
        }
        self.fold_focus(side);
        invalidate(list);
        self.bar_reset_side(side);
        if let Some(old) = old_big {
            unsafe {
                (comctl().image_list_destroy)(old);
            }
        }
    }

    /// 並排與內容檢視的格子寬度與額外文字列（內容檢視一列佔滿整個寬度）。
    fn fit_tiles(&self, side: Side) {
        let mode = self.view[side.index()];
        if !matches!(mode, ViewMode::Tiles | ViewMode::Content) {
            self.tile_notes[side.index()].set(false);
            self.tile_status[side.index()].set(false);
            return;
        }
        // 清單裡有備註、狀態時每格多留一行
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id));
        let noted = !self.settings.hidden_columns.contains(&sorting::COL_NOTE) && tab.is_some_and(|t| t.entries.iter().any(|e| e.note.is_some()));
        let marked = !self.settings.hidden_columns.contains(&sorting::COL_STATUS) && tab.is_some_and(|t| t.entries.iter().any(|e| e.status.is_some()));
        self.tile_notes[side.index()].set(noted);
        self.tile_status[side.index()].set(marked);
        let list = self.lists[side.index()];
        // 用戶區的寬度不受直捲軸影響（捲軸裁在外面，見 scrollbar.rs），不用替它留位置
        let r = client_rect(list);
        let width = match mode {
            // 磚的寬度就是一格：不讓藏著的捲軸那一段多排出一欄
            ViewMode::Tiles => {
                let (extra, _) = super::scrollbar::native_size(self.theme.dpi);
                feather_core::scrollbar::snug_cell(self.s(270).min(r.width() - self.s(4)).max(self.s(140)), r.width(), extra)
            }
            _ => (r.width() - self.s(4)).max(self.s(140)),
        };
        let info = LVTILEVIEWINFO {
            cbSize: std::mem::size_of::<LVTILEVIEWINFO>() as u32,
            dwMask: LVTVIM_TILESIZE | LVTVIM_COLUMNS | LVTVIM_LABELMARGIN,
            dwFlags: LVTVIF_FIXEDWIDTH,
            sizeTile: SIZE { cx: width, cy: 0 },
            cLines: tile_columns(mode, false).len() as i32 + noted as i32 + marked as i32,
            rcLabelMargin: RECT { left: self.s(8), top: self.s(2), right: self.s(8), bottom: self.s(2) },
        };
        send_ptr(list, LVM_SETTILEVIEWINFO, 0, &info);
    }

    /// 清單自己的底色。詳細資料以外的檢視不設：清單畫圖示、並排的格子之前會先填一次自己的底色，把選取、懸停的
    /// 底色蓋掉。沒有底色時整片由 list_custom_draw 填。
    fn set_list_background(&self, side: Side) {
        let color = if self.view[side.index()] == ViewMode::Details { self.theme.pal.surface } else { CLR_NONE };
        send(self.lists[side.index()], LVM_SETBKCOLOR, 0, color as LPARAM);
    }

    pub(super) fn style_list(&self, side: Side) {
        let list = self.lists[side.index()];
        let p = self.theme.pal;
        theme::apply_explorer_theme(list, p.dark);
        theme::apply_header_theme(header_of(list), p.dark);
        self.set_list_background(side);
        send(list, LVM_SETTEXTBKCOLOR, 0, 0xFFFF_FFFFu32 as LPARAM); // CLR_NONE
        send(list, LVM_SETTEXTCOLOR, 0, p.ink as LPARAM);
        invalidate(list);
        invalidate(header_of(list));
    }

    /// 分頁要離開目前的資料夾（換到 `target`）：記下選取、焦點與最上面那一列，上一頁、下一頁回來時還原。
    /// 顯示中的分頁從清單讀；背景分頁用切走時記下的狀態。搜尋結果、讀取中或同一個資料夾不記。
    pub(super) fn remember_history_view(&mut self, tab_id: TabId, target: &str) {
        let Some(tab) = self.tabs.get(&tab_id) else { return };
        if tab.loading || tab.search_mode || tab.path.is_empty() || paths::same_path(&tab.path, target) {
            return;
        }
        let side = self.ws.side_of(tab_id).filter(|s| self.bound[s.index()] == Some(tab_id));
        let (selected, focused, top) = match side {
            Some(s) => {
                let list = self.lists[s.index()];
                (self.list_selected_indices(list), self.focused_row(s), send(list, LVM_GETTOPINDEX, 0, 0))
            }
            None => (tab.view.selected.clone(), tab.view.focused as isize, tab.view.top as isize),
        };
        let path_of = |i: isize| (i >= 0).then(|| tab.row(i as usize).map(|e| e.full_path())).flatten();
        let view = app::HistoryView {
            reveal: false,
            selected: selected.into_iter().take(app::HISTORY_SELECT_MAX).filter_map(|i| path_of(i as isize)).collect(),
            focused: path_of(focused),
            top: if top > 0 { path_of(top) } else { None },
        };
        let folder = tab.path.clone();
        if let Some(t) = self.tabs.get_mut(&tab_id) {
            t.remember_view(&folder, view);
        }
    }

    fn save_view(&mut self, side: Side, tab: TabId) {
        let list = self.lists[side.index()];
        let selected = self.list_selected_indices(list);
        let focused = self.focused_row(side) as i32;
        let top = send(list, LVM_GETTOPINDEX, 0, 0) as i32;
        if let Some(t) = self.tabs.get_mut(&tab) {
            t.view = app::ViewState { selected, focused, top };
        }
    }

    /// 讓清單顯示該欄目前選取的分頁。
    pub(super) fn bind(&mut self, side: Side) {
        let list = self.lists[side.index()];
        let new_id = self.ws.current(side);
        if self.bound[side.index()] == new_id {
            self.refresh_list(side, false);
            return;
        }
        if let Some(old) = self.bound[side.index()] {
            if self.tabs.contains_key(&old) {
                self.save_view(side, old);
            }
        }
        send(list, LVM_CANCELEDITLABEL, 0, 0);
        self.bound[side.index()] = new_id;
        self.refresh_list(side, true);
        // 背景分頁不掃描：設定變更或檔案作業後標記為過期，切回時才重新讀取。
        if let Some(id) = new_id {
            // 隱藏期間顯示的資料夾被刪除或搬走（見 follow_moved_or_deleted）：說明改顯示哪裡
            if let Some(note) = self.tabs.get_mut(&id).and_then(|t| t.notice.take()) {
                self.set_footer(note);
            }
            // 還原的分頁：第一次顯示時才讀取
            self.load_restored(id);
            if self.tabs.get(&id).is_some_and(|t| t.stale && !t.working() && (!t.search_mode || t.recycle.is_some())) {
                self.refresh_tab(id);
            }
            // 隱藏期間沒有監看：補讀一次，有變才更新
            self.watch_catch_up(id);
        }
    }

    /// 同步清單筆數；reset 時重新套用選取與捲動位置。
    pub(super) fn refresh_list(&mut self, side: Side, reset: bool) {
        self.hide_location_tip();
        self.cancel_marquee(side);
        let list = self.lists[side.index()];
        let Some(id) = self.bound[side.index()] else {
            send(list, LVM_SETITEMCOUNT, 0, 0);
            self.sizes_drop(side);
            return;
        };
        // 每個資料夾記住自己的檢視
        self.sync_view(side);
        // 分組方式或檢視改了而清單內容照舊：重排列、選取跟著項目走
        if !reset && self.regroup(side) {
            return;
        }
        // 換了資料夾、分頁或搜尋：原本在算的資料夾大小取消
        self.sizes_list_changed(side);
        if reset {
            // 內容換了：還沒做的縮圖與圖示要求作廢，另一欄畫面上的項目重畫時再要求
            self.thumbs.forget_queue();
            self.file_icons.forget_queue();
            self.file_icons.refresh_marks();
            if self.thumb_edge(side.other()).is_some() {
                invalidate(self.lists[side.other().index()]);
            }
        }
        if reset {
            self.apply_group(side);
        }
        // 屬性欄（拍攝日期、尺寸、長度）：補上已經讀到的，其他的排進背景讀取
        self.media_sync(side);
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if reset && !tab.loading && !tab.pending_select.is_empty() {
            // 要選取的項目在收合的組裡：先展開
            let wanted: std::collections::HashSet<String> = tab.pending_select.iter().map(|p| paths::path_key(p)).collect();
            tab.reveal(|e| wanted.contains(&paths::path_key(&e.full_path())));
        }
        let n = tab.row_count();
        if !reset {
            send(list, LVM_SETITEMCOUNT, n, (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as LPARAM);
            invalidate(list);
            return;
        }
        self.updating_list = true;
        // 內容整個換掉：列的動畫狀態從頭開始
        self.list_fx[side.index()].clear();
        self.list_top[side.index()] = -1;
        self.folded_focus[side.index()] = None;
        set_item_state(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
        send(list, LVM_SETITEMCOUNT, n, 0);
        let pending = std::mem::take(&mut tab.pending_select);
        let rename = std::mem::replace(&mut tab.pending_rename, false);
        let history = tab.pending_history.take();
        let mut focus_index: Option<usize> = None;
        if let (Some(h), false) = (&history, tab.loading) {
            // 上一頁、下一頁回到這個資料夾：選取、焦點與最上面那一列照離開時的樣子
            let wanted: std::collections::HashSet<String> = pending.iter().map(|p| paths::path_key(p)).collect();
            let focused = h.focused.as_deref().map(paths::path_key);
            let top = h.top.as_deref().map(paths::path_key);
            let (mut focus_row, mut top_row) = (None, None);
            for (i, e) in (0..n).filter_map(|i| tab.row(i).map(|e| (i, e))) {
                let p = paths::path_key(&e.full_path());
                if wanted.contains(&p) {
                    set_item_state(list, i as isize, LVIS_SELECTED, LVIS_SELECTED);
                    focus_index.get_or_insert(i);
                }
                if focused.as_deref() == Some(p.as_str()) {
                    focus_row = Some(i);
                }
                if top.as_deref() == Some(p.as_str()) {
                    top_row = Some(i);
                }
            }
            if let Some(f) = focus_row.or(focus_index) {
                set_item_state(list, f as isize, LVIS_FOCUSED, LVIS_FOCUSED);
                send(list, LVM_SETSELECTIONMARK, 0, f as LPARAM);
                focus_index = Some(f);
            }
            if n > 0 {
                send(list, LVM_ENSUREVISIBLE, 0, 0);
                match top_row {
                    // 先捲到那一頁的最後一列，再捲到它：它就是最上面那一列
                    Some(t) => {
                        let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize;
                        send(list, LVM_ENSUREVISIBLE, (t + page - 1).min(n - 1), 0);
                        send(list, LVM_ENSUREVISIBLE, t, 0);
                    }
                    None => {
                        if let Some(f) = focus_index {
                            send(list, LVM_ENSUREVISIBLE, f, 0);
                        }
                    }
                }
                if h.reveal {
                    if let Some(f) = focus_index {
                        send(list, LVM_ENSUREVISIBLE, f, 0);
                    }
                }
            }
        } else if tab.loading && history.is_some() {
            // 讀取尚未完成：保留到結果回來
            tab.pending_select = pending;
            tab.pending_history = history;
            tab.pending_rename = rename;
        } else if !pending.is_empty() && !tab.loading {
            // 用路徑鍵的集合比對，選取數量很多時也維持線性時間。
            let wanted: std::collections::HashSet<String> = pending.iter().map(|p| paths::path_key(p)).collect();
            for (i, e) in (0..n).filter_map(|i| tab.row(i).map(|e| (i, e))) {
                if wanted.contains(&paths::path_key(&e.full_path())) {
                    set_item_state(list, i as isize, LVIS_SELECTED, LVIS_SELECTED);
                    focus_index.get_or_insert(i);
                }
            }
            if let Some(f) = focus_index {
                set_item_state(list, f as isize, LVIS_FOCUSED, LVIS_FOCUSED);
                send(list, LVM_SETSELECTIONMARK, 0, f as LPARAM);
                send(list, LVM_ENSUREVISIBLE, f, 0);
            }
        } else if tab.loading && !pending.is_empty() {
            // 讀取尚未完成：保留到結果回來
            tab.pending_select = pending;
            tab.pending_rename = rename;
        } else {
            let view = std::mem::take(&mut tab.view);
            for i in &view.selected {
                if *i < n {
                    set_item_state(list, *i as isize, LVIS_SELECTED, LVIS_SELECTED);
                }
            }
            if view.focused >= 0 && (view.focused as usize) < n {
                set_item_state(list, view.focused as isize, LVIS_FOCUSED, LVIS_FOCUSED);
            }
            if n > 0 {
                // 先回到頂端，再捲到先前的位置（新資料夾則停在頂端）。
                send(list, LVM_ENSUREVISIBLE, 0, 0);
                if view.top > 0 {
                    let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize;
                    let last = (view.top as usize + page - 1).min(n - 1);
                    send(list, LVM_ENSUREVISIBLE, last, 0);
                    send(list, LVM_ENSUREVISIBLE, view.top as usize, 0);
                }
            }
            tab.view = view;
        }
        self.updating_list = false;
        self.fold_focus(side);
        let status = self.tabs.get(&id).map(|t| t.status.clone()).unwrap_or_default();
        set_window_text(self.pane_status[side.index()], &status);
        self.update_sort_arrows(side);
        self.fit_columns(side);
        // 列號可能換了項目：懸停的那一列照滑鼠目前的位置重新判斷
        self.list_hot[side.index()] = None;
        self.refresh_list_hot(side);
        invalidate(list);
        self.bar_reset_side(side);
        // 換了內容（選取也重來）：動作按鈕跟著能不能按
        if self.active_side() == side {
            self.update_action_states();
        }
        if rename {
            if let Some(f) = focus_index {
                unsafe {
                    SetFocus(list);
                }
                // 版面先定下來再開改名框（搜尋框收合、類型籤變多後按鈕可能只剩圖示）：
                // 改名框開著時才重排欄寬，改名框會被收掉
                self.update_chrome();
                send(list, LVM_EDITLABELW, f, 0);
            }
        }
    }

    /// 自動重新整理前，記下清單的選取、焦點、捲動位置與滑鼠下的項目（以路徑記，項目增減後仍對得回去）。
    pub(super) fn keep_view(&self, side: Side) -> KeptView {
        let list = self.lists[side.index()];
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id));
        let key = |i: usize| tab.and_then(|t| t.row(i).map(|e| row_key(t, e)));
        let selected = self.list_selected_indices(list).into_iter().filter_map(&key).collect();
        let focused_index = self.focused_row(side);
        let focused = if focused_index >= 0 { key(focused_index as usize) } else { None };
        let hovered = match self.hover.item {
            Some((s, row)) if s == side && row >= 0 => key(row as usize),
            _ => None,
        };
        KeptView { selected, focused, focused_index, top: send(list, LVM_GETTOPINDEX, 0, 0), hovered }
    }

    /// 分頁的項目已換成重新讀取的結果（同一個資料夾）：更新清單筆數，還原選取與焦點，捲動位置不動。
    /// 和 refresh_list(reset) 不同，這裡不回到頂端，也不交叉淡化，畫面只換掉有變的列。
    pub(super) fn restore_view(&mut self, side: Side, kept: KeptView) {
        let list = self.lists[side.index()];
        let cols = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).map(|t| t.media_cols);
        self.media_sync(side);
        // 多了、少了長檔名：名稱欄的自動寬度跟著變。使用者正在拉欄寬（標題列抓著滑鼠）時不動，不然會跳回去
        let dragging = unsafe { GetCapture() } == header_of(list);
        let name_changed = !dragging && self.view[side.index()] == ViewMode::Details && send(list, LVM_GETCOLUMNWIDTH, 0, 0) as i32 != self.fitted_widths(side)[0];
        if name_changed || self.bound[side.index()].and_then(|id| self.tabs.get(&id)).map(|t| t.media_cols) != cols {
            self.fit_columns(side);
        }
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return };
        let n = tab.row_count();
        self.updating_list = true;
        // 列號可能都位移了：選取直接畫成新的狀態，不播放淡入淡出；
        // 懸停跟著滑鼠的位置，保留（不然每次更新，滑鼠下那一列都會重新淡入）
        self.list_fx[side.index()].reset_seen();
        self.folded_focus[side.index()] = None;
        set_item_state(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
        send(list, LVM_SETITEMCOUNT, n, LVSICF_NOSCROLL as LPARAM);
        let mut focus: Option<usize> = None;
        if !kept.selected.is_empty() || kept.focused.is_some() {
            for i in 0..n {
                let Some(e) = tab.row(i) else { continue };
                let p = row_key(tab, e);
                if kept.selected.contains(&p) {
                    set_item_state(list, i as isize, LVIS_SELECTED, LVIS_SELECTED);
                }
                if kept.focused.as_deref() == Some(p.as_str()) {
                    focus = Some(i);
                }
            }
        }
        // 有焦點的項目被移走或刪除了：焦點留在原來的位置附近，鍵盤可以接著操作（不選取）
        if focus.is_none() && kept.focused_index >= 0 && n > 0 {
            focus = tab.item_beside((kept.focused_index as usize).min(n - 1), false);
        }
        if let Some(f) = focus {
            set_item_state(list, f as isize, LVIS_FOCUSED, LVIS_FOCUSED);
            send(list, LVM_SETSELECTIONMARK, 0, f as LPARAM);
        }
        // 項目變少、原本捲到的位置已經超過結尾：捲回最後一列
        if n > 0 && kept.top >= n as isize {
            send(list, LVM_ENSUREVISIBLE, n - 1, 0);
        }
        // 滑鼠下的列換成別的項目了：懸停預覽重新計時，不要繼續顯示原本那個
        let hover_moved = kept.hovered.is_some()
            && match self.hover.item {
                Some((s, row)) if s == side && row >= 0 => tab.row(row as usize).map(|e| row_key(tab, e)) != kept.hovered,
                _ => true,
            };
        let status = tab.status.clone();
        self.updating_list = false;
        self.fold_focus(side);
        set_window_text(self.pane_status[side.index()], &status);
        invalidate(list);
        // 背景的局部重新整理（下載、複製進資料夾時常常發生）：正在捲的細線照常
        self.bar_note_side(side);
        self.sizes_touch(false);
        if hover_moved {
            self.reset_hover();
        }
        if self.active_side() == side {
            self.update_action_states();
        }
    }

    pub(super) fn fit_columns(&self, side: Side) {
        let list = self.lists[side.index()];
        if list == 0 {
            return;
        }
        let widths = self.fitted_widths(side);
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id));
        for (i, w) in widths.iter().enumerate() {
            send(list, LVM_SETCOLUMNWIDTH, i, *w as LPARAM);
        }
        self.fit_tiles(side);
        self.fit_cells(side, &widths);
        // 欄位標題變寬時 Windows 只重畫新露出的部分，底線右端內縮的那一小段會留成缺口
        invalidate(send(list, LVM_GETHEADER, 0, 0) as HWND);
        // 空著時中間的說明跟著清單大小置中：整個重畫，不留下舊位置的字
        if tab.is_some_and(|t| t.row_count() == 0) {
            invalidate(list);
        }
    }

    /// 清單裡最長的檔名完整顯示要多寬（含左邊縮排的一格、圖示與留白）
    fn wanted_name_width(&self, list: HWND, tab: &app::Tab) -> i32 {
        let names = tab.long_names.get_or_init(|| {
            let top = feather_core::entry::widest_names(&tab.entries, 24);
            top.into_iter().map(|i| tab.entries[i].clone()).collect()
        });
        let text = names.iter().map(|e| self.list_text_width(list, e.display_name(self.settings.show_extensions))).max().unwrap_or(0);
        text + 2 * unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) + self.s(16)
    }

    /// 現在各欄該有的寬度
    fn fitted_widths(&self, side: Side) -> [i32; 11] {
        let list = self.lists[side.index()];
        let r = client_rect(list);
        let avail = (r.width() - 2).max(self.s(160));
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id));
        let search = tab.is_some_and(|t| t.search_mode);
        let media = tab.map(|t| t.media_cols).unwrap_or_default();
        // 欄寬跟著文字大小放大（`st`），日期、類型等文字放大後才不會被切掉；判斷視窗寬窄也用同樣的比例
        // 資料夾大小打開時大小欄要放得下「> 999 GB」「計算中」：有些語言的字型比較寬，窄的清單會截掉
        let size_min = if self.sizes_shown(side) {
            feather_core::foldersize::widest_cells().iter().map(|t| self.list_text_width(list, t) + self.s(14)).max().unwrap_or(0)
        } else {
            0
        };
        // 資源回收筒沒有備註，其他欄照原樣（原始位置、刪除日期是它的重點）
        // 「網路」上的電腦和裝置沒有大小、日期和備註
        let network: Vec<usize>;
        let hidden: &[usize] = if tab.is_some_and(|t| t.recycle.is_some()) {
            &[sorting::COL_NOTE]
        } else if tab.is_some_and(|t| t.path == paths::NETWORK_PAGE && !t.search_mode) {
            network = self.settings.hidden_columns.iter().copied().chain([sorting::COL_SIZE, sorting::COL_MODIFIED, sorting::COL_NOTE]).collect();
            &network
        } else {
            &self.settings.hidden_columns
        };
        let marks = self.mark_widths(list, tab);
        let mut widths = column_widths(avail, search, media, marks, hidden, size_min, |v| self.s(v), |v| self.theme.st(v));
        let user = self.user_name_width();
        if user > 0 {
            widths[0] = name_width(self.theme.st(user), avail - self.s(RIGHT_BLANK), self.s(NAME_WIDTH_MIN));
        }
        let user = self.user_note_width();
        if user > 0 && widths[NOTE_COL] > 0 {
            widths[NOTE_COL] = name_width(self.theme.st(user), avail - self.s(RIGHT_BLANK), self.s(NAME_WIDTH_MIN));
        }
        for &(column, user) in self.user_column_widths() {
            // 沒顯示的欄（寬度 0）照樣不顯示
            if let Some(i) = LIST_SORT.iter().position(|&c| c == column).filter(|&i| widths[i] > 0) {
                widths[i] = name_width(self.theme.st(user), avail - self.s(RIGHT_BLANK), self.s(feather_core::settings::COLUMN_WIDTH_MIN));
            }
        }
        // 自動寬度：檔名比較長時加寬。整個資料夾都沒寫備註時，備註欄可以讓到最窄
        if let Some(tab) = tab.filter(|_| self.user_name_width() == 0 && self.view[side.index()] == ViewMode::Details) {
            let note_min = if self.user_note_width() > 0 {
                widths[NOTE_COL]
            } else if tab.entries.iter().any(|e| e.note.is_some()) {
                self.theme.st(NOTE_RESERVE)
            } else {
                self.theme.st(NOTE_SMALL)
            };
            widen_name(&mut widths, self.wanted_name_width(list, tab), avail, note_min, self.s(RIGHT_BLANK));
        }
        widths
    }

    /// 「狀態」「到期」欄要的寬度：清單裡有設了狀態、到期日的項目才要。量最寬的字，不截斷
    fn mark_widths(&self, list: HWND, tab: Option<&app::Tab>) -> (i32, i32) {
        let Some(tab) = tab.filter(|t| t.recycle.is_none()) else { return (0, 0) };
        let today = local_today();
        let (mut any, mut any_due, mut late) = (false, false, 999);
        for m in tab.entries.iter().filter_map(|e| e.status) {
            any = true;
            any_due |= m.due().is_some();
            late = late.max(m.overdue(today).unwrap_or(0));
        }
        if !any {
            return (0, 0);
        }
        let fonts = &self.theme.fonts;
        let measure = |font: HFONT, text: &str| unsafe {
            let hdc = GetDC(list);
            let w = theme::text_width(hdc, text, font);
            ReleaseDC(list, hdc);
            w
        };
        // 欄位標題（含左右留白和排序箭頭）也要放得下
        let header = |col: usize| measure(fonts.body_small_bold, column_title(&COLUMNS[col])) + self.s(40);
        let pill = feather_core::status::State::ALL.iter().map(|s| measure(fonts.body_small, s.label())).max().unwrap_or(0) + self.s(2 * PILL_PAD + 12);
        let status = pill.max(header(STATUS_COL));
        let due = if any_due {
            let samples = [feather_core::status::date_text(Ymd { y: 2028, m: 12, d: 30 }), tr!("今天", "Today", "今日").to_string(), tr!("明天", "Tomorrow", "明日").to_string(), trn!(late; "逾期 {late} 天", "{late} day overdue", "{late} days overdue", "{late}日超過")];
            let widest = samples.iter().map(|t| self.list_text_width(list, t)).max().unwrap_or(0) + self.s(14);
            widest.max(header(DUE_COL))
        } else {
            0
        };
        (status, due)
    }

    /// 清單第 `index` 列的狀態
    fn row_status(&self, side: Side, index: usize) -> Option<feather_core::status::Mark> {
        self.bound[side.index()].and_then(|id| self.tabs.get(&id)).and_then(|t| t.row(index)).and_then(|e| e.status)
    }

    /// 「狀態」格：圓角底色加文字（淡化的列一起變淡）
    unsafe fn draw_status_pill(&self, list: HWND, hdc: HDC, index: usize, mark: feather_core::status::Mark, dim: bool) {
        let mut cell = RECT { left: LVIR_BOUNDS, top: STATUS_COL as i32, right: 0, bottom: 0 };
        if send(list, LVM_GETSUBITEMRECT, index, &mut cell as *mut RECT as LPARAM) == 0 || cell.width() <= self.s(2 * PILL_PAD) {
            return;
        }
        let font = self.theme.fonts.body_small;
        let label = mark.state().label();
        let (mut fill, mut ink) = theme::status_colors(mark.state(), self.theme.pal.dark);
        if dim {
            let surface = self.theme.pal.surface;
            (fill, ink) = (theme::blend(fill, surface, 0.55), theme::blend(ink, surface, 0.55));
        }
        let height = (theme::line_height(font) + self.s(3)).min(cell.height());
        let left = cell.left + self.s(6);
        let top = cell.top + (cell.height() - height) / 2;
        let right = (left + theme::text_width(hdc, label, font) + self.s(2 * PILL_PAD)).min(cell.right - self.s(2));
        let pill = RECT { left, top, right, bottom: top + height };
        theme::round_rect(hdc, &pill, height, Some(fill), None);
        theme::draw_text(hdc, label, &pill, font, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    }

    /// 圖示類檢視沒有捲軸時，Windows 照整個清單視窗排欄（右邊藏著捲軸那一段也算），
    /// 會多排出被切掉的一欄：需要時把格子加寬到排不下（磚在 fit_tiles）。`widths` 是剛設定的欄寬
    fn fit_cells(&self, side: Side, widths: &[i32]) {
        let list = self.lists[side.index()];
        let width = client_rect(list).width();
        let (extra, _) = super::scrollbar::native_size(self.theme.dpi);
        match self.view[side.index()] {
            ViewMode::ExtraLarge | ViewMode::Large | ViewMode::Medium => {
                let (cx, cy) = self.icon_cell[side.index()];
                let cx = feather_core::scrollbar::snug_cell(cx, width, extra);
                if cx > 0 && item_spacing(list).0 != cx {
                    send(list, LVM_SETICONSPACING, 0, ((cy as u32) << 16 | cx as u32) as LPARAM);
                }
            }
            // 小圖示的格子寬度是最後一次設定的欄寬；改欄寬 Windows 不會自己重排
            ViewMode::Small => {
                let Some(&cell) = widths.iter().rev().find(|&&w| w > 0) else { return };
                send(list, LVM_SETCOLUMNWIDTH, 0, feather_core::scrollbar::snug_cell(cell, width, extra) as LPARAM);
                let n = send(list, LVM_GETITEMCOUNT, 0, 0);
                send(list, LVM_SETITEMCOUNT, n as usize, (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as LPARAM);
                invalidate(list);
            }
            _ => {}
        }
    }

    /// 目前版面（單欄或雙欄）記住的名稱欄寬度（邏輯像素，0 是自動）
    pub(super) fn user_name_width(&self) -> i32 {
        if self.ws.dual {
            self.settings.name_width_dual
        } else {
            self.settings.name_width
        }
    }

    /// 實際像素換回邏輯像素（100% 文字大小）：換文字大小、搬到別的螢幕時照比例
    fn width_units(&self, width: i32, min: i32) -> i32 {
        let per_thousand = self.theme.st(1000).max(1);
        let units = ((width as i64 * 1000 + per_thousand as i64 / 2) / per_thousand as i64) as i32;
        units.clamp(min, feather_core::settings::NAME_WIDTH_MAX)
    }

    /// 拖完或雙擊了名稱欄的分隔線：記住這個寬度（實際像素 `width`），兩欄一起套用
    fn remember_name_width(&mut self, width: i32) {
        self.set_name_width(self.width_units(width, feather_core::settings::NAME_WIDTH_MIN));
    }

    /// 目前版面記住的備註欄寬度（邏輯像素，0 是自動）
    pub(super) fn user_note_width(&self) -> i32 {
        if self.ws.dual {
            self.settings.note_width_dual
        } else {
            self.settings.note_width
        }
    }

    /// 拖完或雙擊了備註欄的分隔線
    fn remember_note_width(&mut self, width: i32) {
        self.set_note_width(self.width_units(width, feather_core::settings::NAME_WIDTH_MIN));
    }

    /// 目前版面裡，名稱、備註以外手動拉過的欄寬
    pub(super) fn user_column_widths(&self) -> &[(usize, i32)] {
        if self.ws.dual {
            &self.settings.column_widths_dual
        } else {
            &self.settings.column_widths
        }
    }

    /// 拖完了名稱、備註以外欄位的分隔線：`index` 是清單的第幾欄
    fn remember_column_width(&mut self, index: usize, width: i32) {
        let Some(&column) = LIST_SORT.get(index).filter(|_| width > 0) else { return };
        let units = self.width_units(width, feather_core::settings::COLUMN_WIDTH_MIN);
        if self.user_column_widths().contains(&(column, units)) {
            return;
        }
        self.save_column_width(|s, dual| {
            let widths = if dual { &mut s.column_widths_dual } else { &mut s.column_widths };
            widths.retain(|&(c, _)| c != column);
            widths.push((column, units));
            *widths = feather_core::settings::clean_column_widths(std::mem::take(widths));
        });
    }

    /// 所有欄寬回到自動
    pub(super) fn reset_column_widths(&mut self) {
        self.save_column_width(|s, dual| {
            if dual {
                (s.name_width_dual, s.note_width_dual) = (0, 0);
                s.column_widths_dual.clear();
            } else {
                (s.name_width, s.note_width) = (0, 0);
                s.column_widths.clear();
            }
        });
    }

    /// 改目前版面的名稱欄寬度（0 是回到自動）並存進設定
    pub(super) fn set_name_width(&mut self, units: i32) {
        if units != self.user_name_width() {
            self.save_column_width(|s, dual| if dual { s.name_width_dual = units } else { s.name_width = units });
        }
    }

    /// 備註欄的寬度（0 是自動）
    pub(super) fn set_note_width(&mut self, units: i32) {
        if units != self.user_note_width() {
            self.save_column_width(|s, dual| if dual { s.note_width_dual = units } else { s.note_width = units });
        }
    }

    fn save_column_width(&mut self, change: impl FnOnce(&mut feather_core::settings::Settings, bool)) {
        let mut settings = self.settings.clone();
        change(&mut settings, self.ws.dual);
        // 存不進設定檔時這次執行照樣用
        if let Err(e) = app::write_settings(&settings) {
            self.set_footer(trf!("欄寬已調整，但無法存進設定：{e}", "The column width changed, but it couldn't be saved: {e}", "列幅は変更されましたが、保存できませんでした: {e}"));
        }
        self.settings = settings;
        for side in [Side::Left, Side::Right] {
            self.fit_columns(side);
            invalidate(self.lists[side.index()]);
        }
    }

    fn update_sort_arrows(&self, side: Side) {
        let list = self.lists[side.index()];
        let header = header_of(list);
        let (col, desc, show) = self.bound[side.index()]
            .and_then(|id| self.tabs.get(&id))
            .map(|t| (t.sort_col, t.desc, true))
            .unwrap_or((0, false, false));
        for (i, sort) in LIST_SORT.iter().enumerate() {
            let mut item: HDITEMW = unsafe { std::mem::zeroed() };
            item.mask = HDI_FORMAT;
            send(header, HDM_GETITEMW, i, &mut item as *mut HDITEMW as LPARAM);
            item.fmt &= !(HDF_SORTUP | HDF_SORTDOWN);
            if show && *sort == col {
                item.fmt |= if desc { HDF_SORTDOWN } else { HDF_SORTUP };
            }
            send_ptr(header, HDM_SETITEMW, i, &item);
        }
    }

    pub(super) fn list_selected_indices(&self, list: HWND) -> Vec<usize> {
        let mut out = Vec::new();
        let mut i = -1isize;
        loop {
            i = next_item(list, i, LVNI_SELECTED);
            if i < 0 {
                break;
            }
            out.push(i as usize);
            if out.len() > 1_000_000 {
                break;
            }
        }
        out
    }

    pub(super) fn selected_count(&self, side: Side) -> usize {
        if side == Side::Right && !self.ws.dual {
            return 0;
        }
        send(self.lists[side.index()], LVM_GETSELECTEDCOUNT, 0, 0).max(0) as usize
    }

    pub(super) fn selected_entries(&self, side: Side) -> Vec<Entry> {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return vec![] };
        self.list_selected_indices(self.lists[side.index()]).into_iter().filter_map(|i| tab.row(i).cloned()).collect()
    }

    pub(super) fn selected_paths(&self, side: Side) -> Vec<String> {
        self.selected_entries(side).iter().map(Entry::full_path).collect()
    }

    /// 選取範圍之後第一個沒被選取的項目；選取已到最後就往前找（刪除後要選取的項目）。
    pub(super) fn row_after_selection(&self, side: Side) -> Option<String> {
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        let selected = self.list_selected_indices(self.lists[side.index()]);
        let index = feather_core::view::next_unselected(&selected, tab.row_count())?;
        tab.row(tab.item_beside(index, false)?).map(Entry::full_path)
    }

    /// 若分頁目前顯示在清單上，回傳選取項目的路徑（重新整理後用來還原選取）。
    pub(super) fn bound_selection_paths(&self, tab: TabId) -> Vec<String> {
        match self.ws.side_of(tab) {
            Some(side) if self.bound[side.index()] == Some(tab) => self.selected_paths(side),
            _ => vec![],
        }
    }

    /// 有焦點的列（圖示檢視裡暫時收走的也算），沒有時是 -1
    fn focused_row(&self, side: Side) -> isize {
        let list = self.lists[side.index()];
        match next_item(list, -1, LVNI_FOCUSED) {
            f if f >= 0 => f,
            _ => self.folded_focus[side.index()].filter(|&i| (i as isize) < send(list, LVM_GETITEMCOUNT, 0, 0)).map_or(-1, |i| i as isize),
        }
    }

    /// 圖示檢視裡，清單會把有焦點的項目的名稱整個展開，沒有選取時也一樣：沒有底色的長檔名直接壓在下面的
    /// 圖示上。沒有選取任何項目時收走焦點，名稱就收回去；位置記著，按鍵時放回去（`unfold_focus`）
    fn fold_focus(&mut self, side: Side) {
        let si = side.index();
        let list = self.lists[si];
        let expands = matches!(self.view[si], ViewMode::ExtraLarge | ViewMode::Large | ViewMode::Medium);
        if self.list_keys[si] || !expands || send(list, LVM_GETSELECTEDCOUNT, 0, 0) > 0 || send(list, LVM_GETEDITCONTROL, 0, 0) != 0 {
            return;
        }
        let focused = next_item(list, -1, LVNI_FOCUSED);
        if focused >= 0 {
            self.folded_focus[si] = Some(focused as usize);
            let updating = std::mem::replace(&mut self.updating_list, true);
            set_item_state(list, focused, 0, LVIS_FOCUSED);
            self.updating_list = updating;
        }
    }

    /// 把收走的焦點放回去：方向鍵從原本的項目繼續
    fn unfold_focus(&mut self, side: Side) {
        let list = self.lists[side.index()];
        let row = self.focused_row(side);
        if self.folded_focus[side.index()].take().is_some() && row >= 0 && next_item(list, -1, LVNI_FOCUSED) < 0 {
            let updating = std::mem::replace(&mut self.updating_list, true);
            set_item_state(list, row, LVIS_FOCUSED, LVIS_FOCUSED);
            self.updating_list = updating;
        }
    }

    /// 打字跳到名稱開頭相符的項目（見 App::type_to_find）。
    pub(super) fn list_type_ahead(&mut self, side: Side, query: &str) {
        let list = self.lists[side.index()];
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return };
        let show_ext = self.settings.show_extensions;
        let focused = self.focused_row(side);
        let current = (focused >= 0).then_some(focused as usize);
        let found = typeahead::find(tab.row_count(), current, query, |i| tab.row(i).map(|e| e.display_name(show_ext).to_string()));
        let Some(i) = found else { return };
        set_item_state(list, -1, 0, LVIS_SELECTED);
        set_item_state(list, i as isize, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        send(list, LVM_SETSELECTIONMARK, 0, i as LPARAM);
        send(list, LVM_ENSUREVISIBLE, i, 0);
    }

    pub(super) fn select_all(&self, side: Side) {
        set_item_state(self.lists[side.index()], -1, LVIS_SELECTED, LVIS_SELECTED);
    }

    pub(super) fn focus_list(&self, side: Side) {
        // 「本機」頁沒有清單，焦點放在磁碟卡片
        if self.shows_drives(side) {
            return super::drives::focus(self.drive_view(side));
        }
        unsafe {
            SetFocus(self.lists[side.index()]);
        }
    }

    pub(super) fn begin_rename(&mut self) {
        if self.refuse_in_recycle() {
            return;
        }
        let side = self.active_side();
        if self.active_tab().is_none_or(|t| t.working()) {
            return;
        }
        let list = self.lists[side.index()];
        let sel = self.list_selected_indices(list);
        if self.active_tab().is_some_and(|t| paths::unc_server(&t.path).is_some() && !t.search_mode) {
            self.show_footer(tr!("共用資料夾的名稱要在分享它的那台電腦上修改。", "Rename a shared folder on the computer that shares it.", "共有フォルダーの名前は、共有しているコンピューターで変更してください。"));
            return;
        }
        if self.active_in_network() {
            self.show_footer(tr!("電腦和裝置的名稱要在那台裝置上修改。", "Rename a computer or device on the device itself.", "コンピューターやデバイスの名前は、そのデバイス自体で変更してください。"));
            return;
        }
        // 選了多個：批次重新命名（尋找取代、加編號）
        if sel.len() > 1 {
            self.batch_rename(side, sel);
            return;
        }
        if sel.len() != 1 {
            self.update_chrome();
            self.show_footer(tr!("請選取一個項目再重新命名", "Select one item to rename", "名前を変更する項目を 1 つ選択してください"));
            return;
        }
        if self.active_tab().is_some_and(|t| paths::unc_server(&t.path).is_some()) {
            self.show_footer(tr!("共用資料夾的名稱要在分享它的那台電腦上修改。", "Rename a shared folder on the computer that shares it.", "共有フォルダーの名前は、共有しているコンピューターで変更してください。"));
            return;
        }
        unsafe {
            SetFocus(list);
        }
        send(list, LVM_EDITLABELW, sel[0], 0);
    }

    /// 改名中按 Tab：記下下一個（Shift+Tab：上一個），把焦點移回清單讓目前的名稱存起來
    pub(super) fn rename_step(&mut self, side: Side, back: bool) {
        let Some((id, old)) = self.renaming.clone() else { return };
        self.rename_next = self.tabs.get(&id).and_then(|t| {
            let i = (0..t.row_count()).find(|&i| t.row(i).is_some_and(|e| paths::same_path(&e.full_path(), &old)))?;
            let j = if back { (0..i).rev().find(|&j| t.row(j).is_some())? } else { (i + 1..t.row_count()).find(|&j| t.row(j).is_some())? };
            t.row(j).map(Entry::full_path)
        });
        self.focus_list(side);
        unsafe {
            PostMessageW(self.hwnd, app::WM_APP_RENAME_NEXT, id as WPARAM, 0);
        }
    }

    /// 選取分頁清單上的 `path` 並進入改名；`text`：編輯框先放這段字（上次打的、不能用的名稱）。
    /// 放了字就記下來：沒改就離開時直接放棄改名（見 `finish_rename`），不會一直跳錯誤。
    /// 放的是算出來、可以直接用的名稱時用 [`App::edit_row_with`]
    pub(super) fn edit_row(&mut self, tab: TabId, path: &str, text: Option<&str>) {
        let Some(side) = self.ws.side_of(tab).filter(|s| self.bound[s.index()] == Some(tab)) else { return };
        self.reveal_path(tab, path);
        let Some(t) = self.tabs.get(&tab).filter(|t| !t.working()) else { return };
        let Some((index, is_dir)) = (0..t.row_count()).find_map(|i| t.row(i).filter(|e| paths::same_path(&e.full_path(), path)).map(|e| (i, e.is_dir))) else { return };
        if side != self.active_side() {
            self.activate(side);
        }
        let list = self.lists[side.index()];
        unsafe {
            SetFocus(list);
        }
        select_only(list, index);
        send(list, LVM_EDITLABELW, index, 0);
        let Some(text) = text else { return };
        let edit = send(list, LVM_GETEDITCONTROL, 0, 0);
        if edit != 0 {
            self.rename_rejected = Some((path.to_string(), text.to_string()));
            set_window_text(edit, text);
            let stem = match text.rfind('.') {
                Some(i) if i > 0 && !is_dir && self.settings.show_extensions => &text[..i],
                _ => text,
            };
            // 排在開始改名時「選取主檔名」的後面
            unsafe {
                PostMessageW(edit, EM_SETSEL, 0, stem.encode_utf16().count() as LPARAM);
            }
        }
    }

    /// 改名框先填好算出來的名稱（「用裡面的檔名命名」）：和自己打好的字一樣，點別的地方就套用，按 Esc 才取消
    pub(super) fn edit_row_with(&mut self, tab: TabId, path: &str, name: &str) {
        self.edit_row(tab, path, Some(name));
        self.rename_rejected = None;
    }

    pub(super) fn show_footer(&mut self, text: &str) {
        self.set_footer(text.to_string());
    }

    pub(super) fn finish_rename(&mut self, tab: TabId, old: &str, typed: &str) {
        // 按 Tab 改完接著改下一個
        let next = self.rename_next.take();
        let rejected = self.rename_rejected.take();
        // 剛被拒絕的名稱沒有改、也沒按 Enter 就離開（點別的地方、按 Tab）：放棄改名，名稱照舊
        if !std::mem::take(&mut self.rename_enter) && rejected.is_some_and(|(p, t)| t == typed && paths::same_path(&p, old)) {
            self.history.naming_done(old);
            if let Some(next) = next {
                self.edit_row(tab, &next, None);
            }
            return;
        }
        let old_name = paths::file_name(old).to_string();
        let keep_ext = !self.settings.show_extensions && super::fs::is_file(old);
        let new_name = paths::renamed(typed, &old_name, keep_ext);
        if new_name.as_deref() == Some(old_name.as_str()) {
            self.history.naming_done(old);
            if let Some(next) = next {
                self.edit_row(tab, &next, None);
            }
            return;
        }
        let Some(new_name) = new_name.filter(|n| paths::valid_name(n) && !paths::is_reserved_device_name(n)) else {
            self.show_error(tr!("請輸入有效名稱，且不要在結尾使用空白或句點，也不要使用 \\ / : * ? \" < > | 等字元或 CON、NUL 等保留名稱。", "Enter a valid name. Don't end it with a space or period, and don't use characters such as \\ / : * ? \" < > | or reserved names such as CON and NUL.", "有効な名前を入力してください。末尾にスペースやピリオドを使わず、\\ / : * ? \" < > | などの文字や、CON、NULなどの予約名も使用しないでください。"));
            // 打好的字留著，改一改就能用
            self.edit_row(tab, old, Some(typed).filter(|t| !t.trim().is_empty()));
            return;
        };
        let Some(dir) = paths::parent(old) else { return };
        let target = paths::join(&dir, &new_name);
        // 手機上的項目用殼層改名；不記復原（手機不一定能改回來）
        if paths::is_device_path(old) {
            match super::device::rename(old, &new_name) {
                Ok(()) => {
                    if self.tabs.get(&tab).is_some_and(|t| !t.search_mode && paths::same_path(&t.path, &dir)) {
                        self.navigate(tab, &dir, NavKind::NoHistory, vec![target]);
                    }
                    if let Some(next) = next {
                        self.edit_row(tab, &next, None);
                    }
                }
                Err(e) => self.show_error(&trf!("無法重新命名：{e}", "Couldn't rename: {e}", "名前を変更できませんでした：{e}")),
            }
            return;
        }
        // 還在算它的大小（裡面的資料夾開著）時 Windows 會拒絕改名：先停下來
        self.sizes_stop(&[old]);
        self.inspector.release_file();
        match super::fileops::rename(old, &target) {
            Ok(()) => {
                self.record_rename(old, &target);
                self.sizes_renamed(&[(old.to_string(), target.clone())]);
                self.follow_renames(&[(old.to_string(), target.clone())]);
                // 搜尋結果直接更新那一列（別的分頁、另一欄的搜尋結果也是）
                self.rename_search_rows(&[(old.to_string(), target.clone())]);
                // 放在更新列之後：「專案」頁照新的路徑認得同一列，選取留著
                self.notes_moved(&[(old.to_string(), target.clone())]);
                if self.tabs.get(&tab).is_some_and(|t| t.search_mode) {
                    if let Some(next) = next {
                        // 下一列在剛改名的資料夾裡時，它的路徑也跟著換了
                        let renamed = std::collections::HashMap::from([(paths::path_key(old), new_name.clone())]);
                        let next = paths::after_renames(&next, &renamed).unwrap_or(next);
                        self.edit_row(tab, &next, None);
                    }
                } else if let Some(next) = next {
                    // 重新讀取後選取下一個並改名；捲動位置照舊
                    let top = self.top_row_path(tab);
                    self.navigate(tab, &dir, NavKind::NoHistory, vec![next]);
                    if let Some(t) = self.tabs.get_mut(&tab).filter(|t| t.loading) {
                        t.pending_rename = true;
                        t.pending_history = Some(app::HistoryView { selected: Vec::new(), focused: None, top, reveal: true });
                    }
                } else {
                    self.navigate(tab, &dir, NavKind::NoHistory, vec![target]);
                }
            }
            Err(e) => {
                // 被其他程式開著：說出是哪個程式；關掉後按了重試就再改一次
                match self.resolve_in_use(&[old.to_string()], false) {
                    super::app::InUse::Released => {
                        self.rename_next = next;
                        self.finish_rename(tab, old, typed)
                    }
                    super::app::InUse::Cancelled | super::app::InUse::Skip(_) => self.history.naming_done(old),
                    super::app::InUse::NotLocked => {
                        self.show_error(&trf!("無法重新命名：{e}", "Couldn't rename: {e}", "名前を変更できませんでした：{e}"));
                        self.edit_row(tab, old, Some(typed));
                    }
                }
            }
        }
    }

    /// 按欄位標題：同一欄再按一次就反向。
    fn sort_by(&mut self, side: Side, col: usize) {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return };
        let desc = if tab.sort_col == col { !tab.desc } else { false };
        self.sort_to(side, col, desc);
        self.remember_sort(side);
    }

    pub(super) fn sort_to(&mut self, side: Side, col: usize, desc: bool) {
        let Some(id) = self.bound[side.index()] else { return };
        // 搜尋中也可以換排序（之後的結果依新的排序併進來）；讀資料夾時不行
        let _fade = match self.tabs.get(&id) {
            Some(t) if !t.loading && (t.sort_col != col || t.desc != desc) => {
                self.crossfade(vec![self.layout.panes[side.index()].inflate(self.s(4), self.s(6))], anim::CROSSFADE_MS)
            }
            _ => anim::Crossfade::none(),
        };
        let selected = self.selected_paths(side);
        let folders_on_top = self.settings.folders_on_top;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if tab.loading {
            return;
        }
        tab.desc = desc;
        tab.sort_col = col;
        tab.resort(folders_on_top);
        tab.refilter();
        tab.pending_select = selected;
        tab.view = Default::default();
        self.refresh_list(side, true);
    }

    pub(super) fn list_notify(&mut self, side: Side, code: u32, lparam: LPARAM) -> LRESULT {
        unsafe {
            match code {
                LVN_BEGINDRAG | LVN_BEGINRDRAG => {
                    self.begin_drag(side, code == LVN_BEGINRDRAG);
                    0
                }
                LVN_GETDISPINFOW => {
                    let info = &mut *(lparam as *mut NMLVDISPINFOW);
                    let show_ext = self.settings.show_extensions;
                    let sizes_shown = self.sizes_shown(side);
                    let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return 0 };
                    let idx = info.item.iItem;
                    let Some(e) = (idx >= 0).then(|| tab.row(idx as usize)).flatten() else { return 0 };
                    if info.item.mask & LVIF_TEXT != 0 {
                        let col = usize::try_from(info.item.iSubItem).ok().and_then(|i| LIST_SORT.get(i).copied());
                        let text = match col {
                            Some(sorting::COL_NAME) => e.display_name(show_ext).to_string(),
                            // 資料夾大小（選項打開時的詳細資料檢視，見 app/sizecol.rs）
                            // 「專案」頁還沒讀到、找不到的：大小先空著
                            Some(sorting::COL_SIZE) if tab.projects && e.modified == 0 => String::new(),
                            Some(sorting::COL_SIZE) if e.is_dir && sizes_shown => self.sizes.cell(tab, e),
                            Some(sorting::COL_SIZE) => format_size(e.size()),
                            Some(sorting::COL_TYPE) => super::network::listed(e).map_or_else(|| e.type_label(), |i| i.kind.to_string()),
                            Some(sorting::COL_MODIFIED) => format_filetime(e.modified),
                            Some(sorting::COL_TAKEN) => e.media.as_ref().and_then(|m| m.taken()).map(format_filetime).unwrap_or_default(),
                            Some(sorting::COL_DIMENSIONS) => e.media.as_ref().map(|m| feather_core::media::format_dimensions(m)).unwrap_or_default(),
                            Some(sorting::COL_DURATION) => e.media.as_ref().map(|m| feather_core::media::format_duration(m)).unwrap_or_default(),
                            Some(sorting::COL_NOTE) => e.note.as_deref().unwrap_or_default().to_string(),
                            // 並排、內容檢視的那一行寫狀態和到期日
                            Some(sorting::COL_STATUS) => e.status.map(|m| if matches!(self.view[side.index()], ViewMode::Tiles | ViewMode::Content) {
                                feather_core::status::summary(m, local_today())
                            } else {
                                m.state().label().to_string()
                            }).unwrap_or_default(),
                            Some(sorting::COL_DUE) => e.status.map(|m| feather_core::status::due_text(m, local_today())).unwrap_or_default(),
                            Some(sorting::COL_LOCATION) => location_text(tab, e),
                            _ => String::new(),
                        };
                        copy_to_buffer(&text, info.item.pszText, info.item.cchTextMax);
                    }
                    if info.item.mask & LVIF_INDENT != 0 && info.item.iSubItem == 0 {
                        // 詳細資料檢視：圖示不貼著左緣，左邊留出空白處（框選、點一下取消選取，見 marquee.rs）
                        info.item.iIndent = if self.view[side.index()] == ViewMode::Details { super::marquee::INDENT } else { 0 };
                    }
                    if info.item.mask & LVIF_IMAGE != 0 && info.item.iSubItem == 0 {
                        // 已經有縮圖：圖示用透明的那一格，縮圖在自繪的最後畫上去
                        let thumb = self.thumb_edge(side).is_some_and(|edge| self.thumbs.has(e, edge));
                        // 捷徑、程式等每個檔案各自的圖示：取到前先顯示副檔名的圖示，背景取到後重畫（見 fileicons.rs）
                        info.item.iImage = if thumb {
                            self.icons.blank_index()
                        } else if let Some(sys) = super::network::listed(e).map(|i| i.icon).filter(|i| *i >= 0) {
                            self.icons.system_index(sys)
                        } else {
                            self.file_icons.index(&mut self.icons, self.hwnd, e)
                        };
                    }
                    if info.item.mask & LVIF_COLUMNS != 0 && !info.item.puColumns.is_null() {
                        // 並排／內容檢視：名稱下方顯示的欄位（資料夾不顯示大小），有備註、狀態的多一行（狀態緊接名稱下面）
                        let mode = self.view[side.index()];
                        let mut cols = Vec::new();
                        let mut room = tile_columns(mode, false).len();
                        if self.tile_status[side.index()].get() {
                            room += 1;
                            if e.status.is_some() {
                                cols.push(STATUS_COL as u32);
                            }
                        }
                        cols.extend_from_slice(tile_columns(mode, e.is_dir));
                        if self.tile_notes[side.index()].get() {
                            room += 1;
                            if e.note.is_some() {
                                cols.push(NOTE_COL as u32);
                            }
                        }
                        let cap = if info.item.cColumns > 0 { (info.item.cColumns as usize).min(room) } else { room };
                        let n = cols.len().min(cap);
                        for (k, c) in cols.iter().take(n).enumerate() {
                            *info.item.puColumns.add(k) = *c;
                            if info.item.mask & LVIF_COLFMT != 0 && !info.item.piColFmt.is_null() {
                                *info.item.piColFmt.add(k) = LVCFMT_LEFT;
                            }
                        }
                        info.item.cColumns = n as u32;
                    }
                    0
                }
                LVN_ODFINDITEMW => {
                    let fi = &*(lparam as *const NMLVFINDITEMW);
                    if fi.lvfi.flags & (LVFI_STRING | LVFI_PARTIAL) == 0 || fi.lvfi.psz.is_null() {
                        return -1;
                    }
                    let needle = from_wide_ptr(fi.lvfi.psz).to_lowercase();
                    let show_ext = self.settings.show_extensions;
                    let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return -1 };
                    let n = tab.row_count();
                    if n == 0 || needle.is_empty() {
                        return -1;
                    }
                    let start = (fi.iStart.max(0) as usize).min(n - 1);
                    for k in 0..n {
                        let i = (start + k) % n;
                        if tab.row(i).is_some_and(|e| e.display_name(show_ext).to_lowercase().starts_with(&needle)) {
                            return i as LRESULT;
                        }
                    }
                    // 回傳 -1 會讓清單發出提示音；找不到時停在目前的項目。
                    let focused = self.focused_row(side);
                    focused.max(0) as LRESULT
                }
                NM_CUSTOMDRAW => self.list_custom_draw(side, lparam),
                LVN_MARQUEEBEGIN => {
                    self.builtin_marquee[side.index()] = true;
                    0
                }
                LVN_ITEMCHANGED | LVN_ODSTATECHANGED => {
                    self.selection_changed(side);
                    0
                }
                LVN_ITEMACTIVATE => {
                    self.open_selection(side);
                    0
                }
                LVN_COLUMNCLICK => {
                    let nm = &*(lparam as *const NMLISTVIEW);
                    if let Some(col) = usize::try_from(nm.iSubItem).ok().and_then(|i| LIST_SORT.get(i)) {
                        self.sort_by(side, *col);
                    }
                    0
                }
                NM_SETFOCUS => {
                    self.activate(side);
                    0
                }
                LVN_BEGINLABELEDITW => {
                    let info = &*(lparam as *const NMLVDISPINFOW);
                    let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return 1 };
                    let gone = !tab.gone.is_empty() && tab.row(info.item.iItem.max(0) as usize).is_some_and(|e| tab.gone.contains(&paths::path_key(&e.full_path())));
                    if tab.working() || tab.recycle.is_some() || info.item.iItem < 0 || gone {
                        return 1;
                    }
                    let Some(e) = tab.row(info.item.iItem as usize) else { return 1 };
                    // 預設只選取主檔名（不含副檔名）
                    let shown = e.display_name(self.settings.show_extensions).to_string();
                    let is_dir = e.is_dir;
                    let Some(id) = self.bound[side.index()] else { return 1 };
                    self.renaming = Some((id, e.full_path()));
                    self.rename_rejected = None;
                    self.rename_enter = false;
                    self.rename_shown = shown.clone();
                    self.hide_preview();
                    let end = if !is_dir && self.settings.show_extensions {
                        shown.rfind('.').filter(|i| *i > 0).map(|i| shown[..i].encode_utf16().count()).unwrap_or(shown.encode_utf16().count())
                    } else {
                        shown.encode_utf16().count()
                    };
                    let edit = send(self.lists[side.index()], LVM_GETEDITCONTROL, 0, 0);
                    if edit != 0 {
                        PostMessageW(edit, EM_SETSEL, 0, end as LPARAM);
                        // 清單、小圖示檢視的名稱畫得比清單以為的靠右：輸入框也往右，不蓋住圖示
                        if let Some((_, text)) = self.cell_parts(side, info.item.iItem as usize) {
                            (comctl().set_window_subclass)(edit, rename_edit_proc, RENAME_SUBCLASS, (text.left - self.s(4)).max(0) as usize);
                        }
                    }
                    0
                }
                LVN_ENDLABELEDITW => {
                    let info = &*(lparam as *const NMLVDISPINFOW);
                    // 開始編輯時記下的項目；清單在編輯中重新整理過（背景作業完成、搜尋結果陸續加入），
                    // 這一列可能已經是別的檔案，所以不用列號找項目。
                    let started = self.renaming.take();
                    if info.item.pszText.is_null() || info.item.iItem < 0 {
                        // 取消：剛新增的項目之後再改名另外記一筆
                        if let Some((_, old)) = &started {
                            self.history.naming_done(old);
                        }
                        return 0;
                    }
                    let typed = from_wide_ptr(info.item.pszText);
                    let Some((id, old)) = started else { return 0 };
                    if !self.tabs.contains_key(&id) {
                        return 0;
                    }
                    let data = Box::into_raw(Box::new((id, old, typed)));
                    if PostMessageW(self.hwnd, WM_APP_RENAME, 0, data as LPARAM) == 0 {
                        drop(Box::from_raw(data));
                    }
                    0
                }
                _ => 0,
            }
        }
    }

    /// 清單這一列圖示上的標記。設定關掉時、資源回收筒、網路上的清單和手機上的項目不查。
    fn row_marks(&mut self, side: Side, index: usize) -> Badges {
        let owner = self.hwnd;
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return Badges::default() };
        let Some(e) = tab.row(index) else { return Badges::default() };
        if !self.settings.icon_marks || tab.recycle.is_some() || paths::is_device_path(&e.dir) || paths::is_network_listing_dir(&e.dir) {
            return Badges::default();
        }
        self.file_icons.marks(owner, e)
    }

    /// 這一列要標的雲端同步狀態：只有雲端同步資料夾裡的項目有（和其他圖示標記用同一個設定開關）
    fn row_cloud(&self, side: Side, index: usize) -> Option<CloudState> {
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        let e = tab.row(index)?;
        let shown = self.settings.icon_marks && tab.recycle.is_none() && feather_core::sidebar::in_cloud(&e.dir, super::tree::cloud_roots());
        shown.then_some(e.cloud)
    }

    /// 清單列：選取與懸停改畫成圓角膠囊（淡陶土橘），取代系統的藍色反白；
    /// 選取與懸停的變化以短動畫淡入淡出。
    unsafe fn list_custom_draw(&mut self, side: Side, lparam: LPARAM) -> LRESULT {
        let cd = &mut *(lparam as *mut NMLVCUSTOMDRAW);
        let list = self.lists[side.index()];
        let si = side.index();
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => {
                // 清單沒有自己的底色（見 set_list_background）：先填滿。清單量文字大小時也會送
                // CDDS_PREPAINT（畫到一半也會），那時範圍是空的，不能填，不然會蓋掉已經畫好的
                if cd.nmcd.rc.width() > 0 && self.view[si] != ViewMode::Details {
                    FillRect(cd.nmcd.hdc, &client_rect(list), self.theme.brushes.surface);
                }
                // 捲動後才進入畫面的列直接顯示目前狀態，不播放動畫。
                let top = send(list, LVM_GETTOPINDEX, 0, 0) as isize;
                if top != self.list_top[si] {
                    self.list_top[si] = top;
                    self.list_fx[si].reset_seen();
                }
                // 捲動或改了大小：停下來後換算畫面上資料夾的大小（見 app/sizecol.rs）
                let rows = (top, send(list, LVM_GETCOUNTPERPAGE, 0, 0) as isize);
                if self.sizes.seen_rows[si] != rows {
                    self.sizes.seen_rows[si] = rows;
                    self.sizes_touch(true);
                }
                CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT
            }
            CDDS_ITEMPREPAINT => {
                let index = cd.nmcd.dwItemSpec;
                if self.draw_group_header(side, cd.nmcd.hdc, index) {
                    return CDRF_SKIPDEFAULT;
                }
                let p = self.theme.pal;
                let selected = send(list, LVM_GETITEMSTATE, index, LVIS_SELECTED as LPARAM) as u32 & LVIS_SELECTED != 0;
                // 懸停自己追蹤（見 set_list_hot）；詳細資料檢視中列旁邊的空白處不算（見 marquee.rs）
                let hot = self.list_hot[si] == Some(index);
                // 拖曳選取（框選）時選取直接換上、不播淡入：一次換很多列時每一列都要一直重畫，會跟不上滑鼠
                let row_ms = if self.drag_selecting(side) { 0.0 } else { anim::dur(anim::ROW_MS) };
                let (sv, hv) = self.list_fx[si].observe(index, selected, hot, anim::now(), row_ms, anim::dur(anim::HOVER_MS));
                if self.view[si] == ViewMode::Details {
                    self.clear_row_column_lines(list, cd.nmcd.hdc, index);
                }
                if self.drop_row == Some((side, index)) {
                    // 拖放到這個資料夾：重點色外框
                    if let Some(r) = self.item_capsule(side, index) {
                        theme::round_rect(cd.nmcd.hdc, &r, self.s(12), Some(p.selected_tint), Some(p.accent));
                    }
                } else if sv > 0.001 || hv > 0.001 {
                    if let Some(r) = self.item_capsule(side, index) {
                        let focused = GetFocus() == list;
                        let sel_color = if focused { p.selected_tint } else { theme::blend(p.selected_tint, p.surface, 0.6) };
                        let fill = anim::mix(anim::mix(p.surface, p.hover, hv), sel_color, sv);
                        theme::round_rect(cd.nmcd.hdc, &r, self.s(12), Some(fill), None);
                    }
                }
                cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_HOT | CDIS_FOCUS);
                let dim = self.row_dimmed(side, index);
                cd.clrText = if dim { theme::blend(p.ink, p.surface, 0.55) } else { p.ink };
                cd.clrTextBk = CLR_NONE;
                let color = cd.clrText;
                // 圖示類的檢視：有縮圖就在最後畫上去，還沒有就排進佇列
                let mut result = CDRF_DODEFAULT;
                if !self.row_marks(side, index).is_empty() || self.row_cloud(side, index).is_some() {
                    result = CDRF_NOTIFYPOSTPAINT;
                }
                // 詳細資料檢視、設了狀態的列：狀態格畫圓角標籤、到期格換顏色（其他列照清單原本的畫法）
                let status_row = self.view[si] == ViewMode::Details && self.row_status(side, index).is_some();
                if dim {
                    // 圖示畫完後蓋一層半透明的底色；和圖示下面的底色相同，只有圖示變淡
                    let under = if self.drop_row == Some((side, index)) {
                        p.selected_tint
                    } else if sv > 0.001 || hv > 0.001 {
                        let sel_color = if GetFocus() == list { p.selected_tint } else { theme::blend(p.selected_tint, p.surface, 0.6) };
                        anim::mix(anim::mix(p.surface, p.hover, hv), sel_color, sv)
                    } else {
                        p.surface
                    };
                    self.list_wash[si] = under;
                    result = CDRF_NOTIFYPOSTPAINT;
                }
                if let Some(edge) = self.thumb_edge(side) {
                    let owner = self.hwnd;
                    let thumbs = &mut self.thumbs;
                    if let Some(e) = self.bound[si].and_then(|id| self.tabs.get(&id)).and_then(|t| t.row(index)) {
                        if thumbs.get_or_request(owner, e, edge).is_some() {
                            result = CDRF_NOTIFYPOSTPAINT;
                        }
                    }
                }
                if status_row {
                    result |= CDRF_NOTIFYSUBITEMDRAW;
                }
                if self.draw_compact_item(side, cd.nmcd.hdc, index, color) {
                    return CDRF_SKIPDEFAULT;
                }
                result
            }
            s if s == CDDS_SUBITEM | CDDS_ITEMPREPAINT => {
                let index = cd.nmcd.dwItemSpec;
                let p = self.theme.pal;
                let Some(mark) = self.row_status(side, index) else { return CDRF_DODEFAULT };
                let dim = self.row_dimmed(side, index);
                cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_HOT | CDIS_FOCUS);
                let col = cd.iSubItem.max(0) as usize;
                if col == STATUS_COL && send(list, LVM_GETCOLUMNWIDTH, col, 0) > 0 {
                    self.draw_status_pill(list, cd.nmcd.hdc, index, mark, dim);
                    return CDRF_SKIPDEFAULT;
                }
                // 到期：逾期用紅字，完成的淡色。其他格照整列的顏色（前一格改過的要改回來）
                let mut color = p.ink;
                if col == DUE_COL {
                    if mark.overdue(local_today()).is_some() {
                        color = theme::danger(p.dark);
                    } else if mark.state() == feather_core::status::State::Done {
                        color = p.muted;
                    }
                }
                cd.clrText = if dim { theme::blend(color, p.surface, 0.55) } else { color };
                CDRF_NEWFONT
            }
            CDDS_ITEMPOSTPAINT => {
                let index = cd.nmcd.dwItemSpec;
                self.draw_icon_extras(side, cd.nmcd.hdc, index);
                CDRF_DODEFAULT
            }
            CDDS_POSTPAINT => {
                if self.view[si] == ViewMode::Details {
                    self.clear_beyond_rows(list, cd.nmcd.hdc);
                }
                self.paint_empty_message(side, cd.nmcd.hdc);
                let busy = self.list_fx[si].animating(anim::now());
                let rects: Vec<RECT> = busy
                    .into_iter()
                    .filter_map(|i| {
                        let mut r = RECT { left: LVIR_BOUNDS, ..Default::default() };
                        (send(list, LVM_GETITEMRECT, i, &mut r as *mut RECT as LPARAM) != 0).then_some(r)
                    })
                    .collect();
                anim::request_rects(list, rects);
                CDRF_DODEFAULT
            }
            _ => CDRF_DODEFAULT,
        }
    }

    /// 圖示畫完之後疊上去的：縮圖、標記、同步狀態、淡化
    unsafe fn draw_icon_extras(&mut self, side: Side, hdc: HDC, index: usize) {
        let si = side.index();
        if let Some(edge) = self.thumb_edge(side) {
            let thumbs = &mut self.thumbs;
            let bmp = self.bound[si].and_then(|id| self.tabs.get(&id)).and_then(|t| t.row(index)).and_then(|e| thumbs.cached(e, edge));
            if let Some(bmp) = bmp {
                if let Some(r) = self.icon_rect(side, index) {
                    // 圖示檢視貼齊方格底部（靠近名稱）；並排、內容檢視垂直置中
                    let bottom = matches!(self.view[si], ViewMode::ExtraLarge | ViewMode::Large | ViewMode::Medium);
                    super::thumbs::draw(hdc, &bmp, r, edge, bottom);
                }
            }
        }
        // 圖示上的標記（加密軟體、同步狀態、EFS 鎖頭），淡化的項目一起變淡
        let marks = self.row_marks(side, index);
        if !marks.is_empty() {
            if let Some(r) = self.icon_rect(side, index) {
                let edge = self.thumb_edge(side).unwrap_or(self.icons.icon_px);
                let left = r.left + (r.width() - edge) / 2;
                let top = r.top + (r.height() - edge) / 2;
                self.icons.draw_marks(hdc, RECT { left, top, right: left + edge, bottom: top + edge }, marks);
            }
        }
        // 雲端資料夾裡的同步狀態（圖示右下角；覆蓋圖示在左下、鎖頭在右上）
        if let Some(state) = self.row_cloud(side, index) {
            if let Some(r) = self.icon_rect(side, index) {
                let edge = self.thumb_edge(side).unwrap_or(self.icons.icon_px);
                let size = (edge * 9 / 16).clamp(self.s(9).min(edge), self.s(18));
                let right = r.left + (r.width() - edge) / 2 + edge;
                let bottom = r.top + (r.height() - edge) / 2 + edge;
                draw_cloud_state(hdc, &self.theme.pal, RECT { left: right - size, top: bottom - size, right, bottom }, state);
            }
        }
        if self.row_dimmed(side, index) {
            if let Some(r) = self.icon_rect(side, index) {
                let edge = self.thumb_edge(side).unwrap_or(self.icons.icon_px);
                let left = r.left + (r.width() - edge) / 2;
                let top = r.top + (r.height() - edge) / 2;
                theme::wash(hdc, &RECT { left, top, right: left + edge, bottom: top + edge }, self.list_wash[si], 140);
            }
        }
    }

    /// 清單、小圖示檢視一格裡圖示和名稱的位置。清單自己畫的圖示緊貼格子左緣，選取底色的左邊沒有留白，
    /// 所以這兩種檢視整格自己畫（見 [`Self::draw_compact_item`]），圖示和詳細資料檢視一樣離底色左緣 `ICON_PAD`。
    fn cell_parts(&self, side: Side, index: usize) -> Option<(RECT, RECT)> {
        if !matches!(self.view[side.index()], ViewMode::Small | ViewMode::List) {
            return None;
        }
        let b = super::marquee::item_rect(self.lists[side.index()], index, LVIR_BOUNDS)?;
        let pad = self.s(2 + super::marquee::ICON_PAD);
        let left = b.left + pad;
        let icon = RECT { left, right: left + self.icons.icon_px, ..b };
        Some((icon, RECT { left: icon.right + self.s(6), right: b.right - pad, ..b }))
    }

    /// 這一列的圖示畫在哪裡（清單用戶區座標）
    fn icon_rect(&self, side: Side, index: usize) -> Option<RECT> {
        match self.cell_parts(side, index) {
            Some((icon, _)) => Some(icon),
            None => super::marquee::item_rect(self.lists[side.index()], index, LVIR_ICON),
        }
    }

    /// 清單、小圖示檢視：畫一格的圖示和名稱（底色已經畫好）。其他檢視回傳 false，照清單原本的畫法
    unsafe fn draw_compact_item(&mut self, side: Side, hdc: HDC, index: usize, color: COLORREF) -> bool {
        let Some((icon, text)) = self.cell_parts(side, index) else { return false };
        let list = self.lists[side.index()];
        let Some(e) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).and_then(|t| t.row(index)) else { return false };
        let name = e.display_name(self.settings.show_extensions).to_string();
        let image = self.file_icon_index(side, index);
        if image >= 0 {
            (comctl().image_list_draw)(self.icons.list, image, hdc, icon.left, icon.top + (icon.height() - self.icons.row_px) / 2, ILD_TRANSPARENT);
        }
        // 正在改名的那一格：文字在輸入框裡
        let editing = send(list, LVM_GETEDITCONTROL, 0, 0) != 0 && send(list, LVM_GETITEMSTATE, index, LVIS_FOCUSED as LPARAM) as u32 & LVIS_FOCUSED != 0;
        if !editing {
            let font = send(list, WM_GETFONT, 0, 0) as HFONT;
            let font = if font != 0 { font } else { self.theme.fonts.body };
            theme::draw_text(hdc, &name, &text, font, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
        self.draw_icon_extras(side, hdc, index);
        true
    }

    /// 這一列用影像清單的第幾個圖示。捷徑、程式等每個檔案各自的圖示：取到前先用副檔名的圖示，
    /// 背景取到後重畫（見 fileicons.rs）
    fn file_icon_index(&mut self, side: Side, index: usize) -> i32 {
        let Some(e) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).and_then(|t| t.row(index)) else { return -1 };
        if let Some(sys) = super::network::listed(e).map(|i| i.icon).filter(|i| *i >= 0) {
            self.icons.system_index(sys)
        } else {
            self.file_icons.index(&mut self.icons, self.hwnd, e)
        }
    }

    /// 清單在欄位標題下面的部分（清單用戶區座標）
    fn list_body_rect(&self, list: HWND) -> RECT {
        let mut area = client_rect(list);
        let header = header_of(list);
        if header != 0 && unsafe { IsWindowVisible(header) } != 0 {
            area.top += client_rect(header).height();
        }
        area
    }

    /// 詳細資料檢視：系統的清單主題會在每一列的背景畫上欄位分界的直線（貫穿整個清單，和欄位標題的分隔
    /// 對不齊）。畫這一列的選取底色與文字之前，只把各欄分界那幾個像素（左右各 2）用底色蓋掉——文字離分界
    /// 都有留白，不會蓋到；接著畫的選取、懸停底色會照常蓋過去。分隔只留在欄位標題上，和檔案總管相同。
    /// 不能整列或整片蓋：滑鼠換了懸停的項目時（Stillfeather 是作用中的視窗），清單會直接在畫面上重畫那幾列，
    /// 整片蓋會擦掉其他列、整列蓋會閃一下。
    unsafe fn clear_row_column_lines(&self, list: HWND, hdc: HDC, index: usize) {
        let mut row = RECT { left: LVIR_BOUNDS, ..Default::default() };
        if send(list, LVM_GETITEMRECT, index, &mut row as *mut RECT as LPARAM) == 0 {
            return;
        }
        let surface = self.theme.pal.surface;
        let count = send(header_of(list), HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
        let mut x = row.left;
        for col in 0..count {
            let w = send(list, LVM_GETCOLUMNWIDTH, col, 0) as i32;
            if w <= 0 {
                continue;
            }
            x += w;
            theme::fill(hdc, &RECT { left: x - 2, right: x + 2, ..row }, surface);
        }
    }

    /// 詳細資料檢視畫完項目之後：最後一列下面、最後一欄右邊再用底色蓋一次（系統的清單主題在這兩塊空白
    /// 也會畫欄位分隔線；淺色時最後一欄右邊是一條藍線）。這兩塊一定是空白（沒有項目、選取底色只畫到
    /// 最後一欄的右緣），整塊蓋掉也不會擦到東西。
    unsafe fn clear_beyond_rows(&self, list: HWND, hdc: HDC) {
        let area = self.list_body_rect(list);
        let surface = self.theme.pal.surface;
        let count = send(list, LVM_GETITEMCOUNT, 0, 0) as isize;
        if count <= 0 {
            theme::fill(hdc, &area, surface);
            return;
        }
        let top = send(list, LVM_GETTOPINDEX, 0, 0) as isize;
        let per = send(list, LVM_GETCOUNTPERPAGE, 0, 0) as isize;
        let last = (top + per).clamp(0, count - 1);
        let mut r = RECT { left: LVIR_BOUNDS, ..Default::default() };
        if send(list, LVM_GETITEMRECT, last as usize, &mut r as *mut RECT as LPARAM) == 0 {
            return;
        }
        if r.bottom < area.bottom {
            theme::fill(hdc, &RECT { top: r.bottom.max(area.top), ..area }, surface);
        }
        if r.right < area.right {
            theme::fill(hdc, &RECT { left: r.right.max(area.left), ..area }, surface);
        }
    }

    /// 清單空著時在中間（欄位標題下面、略偏上）畫說明：「這個資料夾是空的」、「沒有符合『圖片』的項目」
    /// 加上「清除篩選」等按鈕（按鈕的位置記在 `empty_clear`，點擊在 list_subclass 處理）。
    unsafe fn paint_empty_message(&mut self, side: Side, hdc: HDC) {
        let si = side.index();
        self.empty_clear[si] = None;
        let Some((text, button)) = self.bound[si].and_then(|id| self.tabs.get(&id)).and_then(empty_message) else { return };
        let clear = button.is_some();
        let area = self.list_body_rect(self.lists[si]);
        let p = self.theme.pal;
        let font = self.theme.fonts.body;
        let width = (area.width() - self.s(48)).max(self.s(80));
        let text_h = theme::text_height(hdc, &text, font, width, DT_WORDBREAK | DT_CENTER).max(theme::line_height(font));
        let button_h = self.s(32);
        let total = text_h + if clear { self.s(14) + button_h } else { 0 };
        // 略偏上：看起來在清單的視覺中心
        let top = area.top + ((area.height() - total) * 2 / 5).max(self.s(24));
        let r = RECT { left: area.left + (area.width() - width) / 2, top, right: area.left + (area.width() - width) / 2 + width, bottom: top + text_h };
        theme::draw_text(hdc, &text, &r, font, p.muted, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        if let Some(button) = button {
            let label = match button {
                EmptyButton::ClearFilters => tr!("清除篩選", "Clear filters", "フィルターをクリア"),
                EmptyButton::Sharing => tr!("開啟進階共用設定", "Open sharing settings", "共有設定を開く"),
            };
            let w = theme::text_width(hdc, label, font) + self.s(36);
            let b = RECT { left: area.left + (area.width() - w) / 2, top: r.bottom + self.s(14), right: area.left + (area.width() - w) / 2 + w, bottom: r.bottom + self.s(14) + button_h };
            theme::round_rect(hdc, &b, button_h, Some(p.surface), Some(p.line));
            theme::draw_text(hdc, label, &b, font, p.accent, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            self.empty_clear[si] = Some((b, button));
        }
    }

    /// 點在清單空著時的按鈕上：回傳是哪一個
    pub(super) fn empty_clear_hit(&self, side: Side, lparam: LPARAM) -> Option<EmptyButton> {
        let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
        let (r, button) = self.empty_clear[side.index()]?;
        (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then_some(button)
    }

    /// 選取改了：狀態列、快速預覽、選擇器的檔名跟著更新。
    ///
    /// 清單一次改很多列時（框選、全選、Shift 點選）每一列都會通知一次，所以不在這裡馬上更新，
    /// 而是貼一個訊息給自己，同一輪訊息裡的通知合併成一次（`on_selection_message`）。
    /// 拖曳選取（框選）時最多每 `SELECTION_EVERY_MS` 更新一次。
    pub(super) fn selection_changed(&mut self, side: Side) {
        if self.updating_list {
            return;
        }
        let si = side.index();
        if std::mem::replace(&mut self.selection_dirty[si], true) {
            return;
        }
        if unsafe { PostMessageW(self.hwnd, WM_APP_SELECTION, si, 0) } == 0 {
            self.flush_selection(side);
        }
    }

    /// 貼給自己的 [`WM_APP_SELECTION`]：拖曳選取（框選）中而且剛更新過就晚一點（計時器），否則馬上更新
    pub(super) fn on_selection_message(&mut self, si: usize) {
        if si > 1 || !self.selection_dirty[si] {
            return;
        }
        let wait = SELECTION_EVERY_MS - (anim::now() - self.selection_flushed);
        if wait >= 1.0 && self.drag_selecting(Side::from_index(si)) {
            unsafe {
                SetTimer(self.hwnd, TIMER_SELECTION, wait.ceil() as u32, std::ptr::null());
            }
            return;
        }
        self.flush_selection(Side::from_index(si));
    }

    pub(super) fn on_selection_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_SELECTION);
        }
        for side in [Side::Left, Side::Right] {
            self.flush_selection(side);
        }
    }

    /// 讓狀態列、快速預覽、選擇器的檔名跟上這一欄的選取（還沒跟上時）
    pub(super) fn flush_selection(&mut self, side: Side) {
        let si = side.index();
        // 分組標題列不能是選取的項目（Ctrl+A、Shift 選取、框選會掃到）
        self.deselect_headers(side);
        if !std::mem::replace(&mut self.selection_dirty[si], false) {
            return;
        }
        self.selection_flushed = anim::now();
        self.fold_focus(side);
        if self.picker_mode() {
            self.picker_selection_changed(side);
        }
        if self.active_side() == side {
            // 有沒有選取：剪下、複製、刪除等按鈕跟著能不能按
            self.update_action_states();
            self.update_selection_footer();
            // 快速預覽開著時跟著換項目
            if preview::is_open(&self.preview) {
                let target = self.quicklook_target(side);
                let owner = self.hwnd;
                preview::follow(&mut self.preview, owner, target);
            }
        }
    }

    pub(super) fn list_context_menu(&mut self, side: Side, pt: POINT, keyboard: bool) {
        self.activate(side);
        self.hide_preview();
        let list = self.lists[side.index()];
        let mut pt = pt;
        if keyboard {
            let focused = self.focused_row(side);
            let mut r = RECT { left: LVIR_BOUNDS, ..Default::default() };
            let mut p = POINT::default();
            if focused >= 0 && send(list, LVM_GETITEMRECT, focused as usize, &mut r as *mut RECT as LPARAM) != 0 {
                p = POINT { x: r.left + self.s(24), y: r.bottom };
            }
            unsafe {
                ClientToScreen(list, &mut p);
            }
            pt = p;
        }
        // 「專案」頁上找不到的項目：只能從專案移除
        if self.selection_gone(side) {
            self.gone_menu(side, pt);
            return;
        }
        // 資源回收筒：只有還原、預覽和開原始位置
        if self.active_in_recycle() {
            self.recycle_menu(side, pt);
            return;
        }
        // 「網路」：開啟、釘選和網路磁碟機
        if self.active_in_network() {
            self.network_list_menu(side, pt);
            return;
        }
        let entries = self.selected_entries(side);
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id));
        let tab_search = tab.is_some_and(|t| t.search_mode);
        let folder = tab.map(|t| t.path.clone()).unwrap_or_default();
        // 「專案」頁不是資料夾：不能貼上
        let can_paste = !tab.is_some_and(|t| t.projects) && (super::clipboard::has_files() || super::clipboard::has_shell_items() || super::clipboard::has_content());
        // 手機等裝置上的資料夾：不能開 PowerShell、釘選、加備註、移到新資料夾、批次改名
        let device = paths::is_device_path(&folder) || entries.iter().any(|e| paths::is_device_path(&e.full_path()));
        // 選取的資料夾中，哪些已釘選在常用位置、哪些還沒有
        let dirs: Vec<String> = entries.iter().filter(|e| e.is_dir).map(Entry::full_path).collect();
        let (pinned, unpinned): (Vec<String>, Vec<String>) = if entries.is_empty() {
            let here = (!tab_search && !folder.is_empty()).then(|| folder.clone()).into_iter();
            here.partition(|p| self.is_pinned(p))
        } else {
            dirs.iter().cloned().partition(|p| self.is_pinned(p))
        };
        // 資料夾空白處的選單最上面是「復原…」（與檔案總管相同）
        let undo_text = self.undo_label().map(|l| format!("{l}\tCtrl+Z"));
        let mut organize: Vec<Cmd> = Vec::new();
        let (pin_text, unpin_text) = if entries.is_empty() {
            (tr!("釘選這個資料夾到常用位置", "Pin this folder to Favorites", "このフォルダーをお気に入りにピン留め"), tr!("從常用位置取消釘選這個資料夾", "Unpin this folder from Favorites", "このフォルダーのお気に入りへのピン留めを外す"))
        } else {
            (tr!("釘選到常用位置", "Pin to Favorites", "お気に入りにピン留め"), tr!("從常用位置取消釘選", "Unpin from Favorites", "お気に入りからピン留めを外す"))
        };
        if !unpinned.is_empty() && !device {
            organize.push(Cmd::new(id::ADD_FAVORITE, pin_text, glyph::PIN));
        }
        if !pinned.is_empty() {
            organize.push(Cmd::new(id::REMOVE_FAVORITE, unpin_text, glyph::UNPIN));
        }
        // 只選了一個程式或捷徑
        if !device && matches!(entries.as_slice(), [e] if !e.is_dir && matches!(paths::extension_lower(&e.name).as_str(), "exe" | "lnk")) {
            organize.push(Cmd::new(id::ADD_TO_START, tr!("在檔案總管固定到開始", "Pin to Start in File Explorer", "エクスプローラーでスタートにピン留め"), glyph::ADD));
        }
        // 「狀態 ▸」排在「整理」那一段最上面
        let status = self.status_menu(&entries);
        // 版面：Stillfeather 的命令分成「開啟／編輯／整理」三段放在上面，
        // 接著是 Windows 與已安裝程式的項目，最後是「內容」。
        let (parts, shell, hide): ([Part; 5], _, &[&str]) = if !entries.is_empty() {
            let mut open = vec![Cmd::new(id::OPEN, tr!("開啟\tEnter", "Open\tEnter", "開く\tEnter"), glyph::OPEN), Cmd::new(id::QUICKLOOK, tr!("快速預覽", "Quick preview", "クイックプレビュー"), glyph::PREVIEW)];
            if !dirs.is_empty() {
                open.push(Cmd::new(id::OPEN_NEW_TAB, tr!("在新分頁開啟", "Open in new tab", "新しいタブで開く"), glyph::OPEN_NEW_TAB));
            }
            // 只選了一個資料夾：在它裡面開 PowerShell（同檔案總管）
            if entries.len() == 1 && entries[0].is_dir && !device {
                open.push(Cmd::new(id::OPEN_POWERSHELL, powershell_text(), glyph::TERMINAL));
            }
            if tab_search {
                open.push(Cmd::new(id::OPEN_LOCATION, tr!("開啟所在位置", "Open file location", "ファイルの場所を開く"), glyph::FOLDER));
            }
            let mut edit = vec![
                Cmd::new(id::CUT, tr!("剪下\tCtrl+X", "Cut\tCtrl+X", "切り取り\tCtrl+X"), glyph::CUT),
                Cmd::new(id::COPY, tr!("複製\tCtrl+C", "Copy\tCtrl+C", "コピー\tCtrl+C"), glyph::COPY),
                Cmd::new(id::PASTE, tr!("貼上\tCtrl+V", "Paste\tCtrl+V", "貼り付け\tCtrl+V"), glyph::PASTE).enabled(can_paste),
                // 選了多個：批次重新命名（尋找取代、加編號）
                if entries.len() > 1 {
                    Cmd::new(id::RENAME, tr!("批次重新命名…\tF2", "Rename all…\tF2", "すべて名前を変更…\tF2"), glyph::RENAME).enabled(!device)
                } else {
                    Cmd::new(id::RENAME, tr!("重新命名\tF2", "Rename\tF2", "名前の変更\tF2"), glyph::RENAME).enabled(entries.len() == 1)
                },
                Cmd::new(id::DELETE, tr!("刪除\tDelete", "Delete\tDelete", "削除\tDelete"), glyph::DELETE),
            ];
            // 選的都是資料夾：用裡面的檔名命名（放在「重新命名」下面）
            if entries.iter().all(|e| e.is_dir) && self.folders_to_name(side).is_some() {
                edit.insert(edit.len() - 1, Cmd::new(id::NAME_FROM_FILES, tr!("用裡面的檔名命名", "Name from files inside", "中のファイル名から名前を付ける"), glyph::RENAME));
            }
            // 備註只記在 Stillfeather 裡（見 app/notes.rs）
            let note_text = if self.any_noted(&entries) { tr!("編輯備註…", "Edit note…", "メモを編集…") } else { tr!("新增備註…", "Add note…", "メモを追加…") };
            if !device {
                organize.push(Cmd::new(id::EDIT_NOTE, note_text, glyph::NOTE));
            }
            // 建一個新資料夾、把選取的項目搬進去，接著幫資料夾取名（搜尋結果的項目不在同一個資料夾）
            if !tab_search && !device {
                organize.push(Cmd::new(id::MOVE_TO_NEW_FOLDER, tr!("移到新資料夾…", "Move to new folder…", "新しいフォルダーへ移動…"), glyph::NEW_FOLDER));
            }
            organize.push(Cmd::new(id::COPY_PATH, tr!("複製路徑\tCtrl+Shift+C", "Copy path\tCtrl+Shift+C", "パスのコピー\tCtrl+Shift+C"), glyph::LINK));
            let paths: Vec<String> = entries.iter().map(Entry::full_path).collect();
            let shell = Some(Source::Items(paths));
            let last = vec![Cmd::new(id::PROPERTIES, tr!("內容\tAlt+Enter", "Properties\tAlt+Enter", "プロパティ\tAlt+Enter"), glyph::PROPERTIES)];
            let organize = match status {
                Some(s) => Part::Custom(s.builder(), organize),
                None => Part::Ours(organize),
            };
            ([Part::Ours(open), Part::Ours(edit), organize, Part::Shell, Part::Ours(last)], shell, ITEM_HIDDEN_VERBS)
        } else {
            let mut view = Vec::new();
            if let Some(text) = undo_text.as_deref() {
                view.push(Cmd::new(id::UNDO, text, glyph::UNDO));
            }
            view.push(Cmd::new(id::REFRESH, tr!("重新整理\tF5", "Refresh\tF5", "最新の情報に更新\tF5"), glyph::REFRESH));
            view.push(Cmd::new(id::SELECT_ALL, tr!("全選\tCtrl+A", "Select all\tCtrl+A", "すべて選択\tCtrl+A"), glyph::SELECT_ALL));
            let edit = vec![
                Cmd::new(id::PASTE, tr!("貼上\tCtrl+V", "Paste\tCtrl+V", "貼り付け\tCtrl+V"), glyph::PASTE).enabled(can_paste),
                Cmd::new(id::NEW_FOLDER, tr!("新增資料夾", "New folder", "新しいフォルダー"), glyph::NEW_FOLDER).enabled(!tab_search),
            ];
            organize.push(Cmd::new(id::COPY_PATH, tr!("複製目前資料夾路徑", "Copy current folder path", "現在のフォルダーのパスをコピー"), glyph::LINK));
            // 在目前的資料夾開 PowerShell（搜尋結果、首頁沒有單一的資料夾）
            if !tab_search && !folder.is_empty() && !device {
                organize.push(Cmd::new(id::OPEN_POWERSHELL, powershell_text(), glyph::TERMINAL));
            }
            let shell = (!tab_search && !folder.is_empty()).then(|| Source::Background(folder.clone()));
            let mut last = vec![Cmd::new(id::PROPERTIES, tr!("內容", "Properties", "プロパティ"), glyph::PROPERTIES)];
            if !self.picker_mode() {
                last.push(Cmd::new(BROWSE_SETTINGS, settings_dialog::link_text(settings_dialog::P_BROWSE), glyph::SETTINGS));
            }
            ([Part::Ours(view), Part::Ours(edit), Part::Ours(organize), Part::Shell, Part::Ours(last)], shell, BACKGROUND_HIDDEN_VERBS)
        };
        let default = (!entries.is_empty()).then_some(id::OPEN);
        // 精簡右鍵選單（按住 Shift 直接開完整的，和檔案總管相同）
        let picked = if self.settings.compact_menu && !key_down(VK_SHIFT) {
            let (show, hidden) = (self.settings.compact_show.clone(), self.settings.compact_hide.clone());
            let compact = self.compact_parts(&parts, !entries.is_empty(), status, &show, &hidden);
            shellmenu::popup_compact(self.hwnd, compact, &parts, (show, hidden), shell, !entries.is_empty(), hide, default, pt)
        } else {
            shellmenu::popup(self.hwnd, &parts, shell, !entries.is_empty(), hide, default, pt)
        };
        match picked {
            None => {}
            Some(Pick::Shell(menu, cmd)) => {
                let targets: Vec<String> = if entries.is_empty() { vec![folder.clone()] } else { entries.iter().map(Entry::full_path).collect() };
                self.run_shell_command(&menu, cmd, targets, &folder, pt);
            }
            Some(Pick::Ours(id::ADD_FAVORITE)) => self.add_favorites(unpinned),
            Some(Pick::Ours(id::REMOVE_FAVORITE)) => self.remove_favorites(&pinned),
            Some(Pick::Ours(cmd)) => unsafe {
                SendMessageW(self.hwnd, WM_COMMAND, cmd as usize, 0);
            },
        }
    }

    /// 精簡右鍵選單：和完整版同樣的分段，只留使用者要的命令。空白處最上面多「檢視」「排序方式」
    /// （接著重新整理），復原移到貼上那一段（和檔案總管相同）
    fn compact_parts<'a>(&self, full: &[Part<'a>], on_items: bool, status: Option<app::StatusMenu>, show: &[String], hidden: &[String]) -> Vec<Part<'a>> {
        let keep = |cmds: &[Cmd<'a>]| {
            let mut kept = shellmenu::keep_cmds(cmds, menu_key, show, hidden);
            // 「檔案瀏覽設定」不在勾選清單裡，一定留著
            kept.extend(cmds.iter().filter(|c| c.id == BROWSE_SETTINGS));
            kept
        };
        let on = |k: &str| menufilter::shown(k, menufilter::builtin_default(k), show, hidden);
        let mut out: Vec<Part> = full
            .iter()
            .map(|p| match p {
                Part::Ours(c) => Part::Ours(keep(c)),
                Part::Shell => Part::Shell,
                // 「狀態 ▸」那一段：精簡選單預設不放
                Part::Custom(_, c) => match status.filter(|_| on("status")) {
                    Some(s) => Part::Custom(s.builder(), keep(c)),
                    None => Part::Ours(keep(c)),
                },
            })
            .collect();
        if let (false, [Part::Ours(view), Part::Ours(edit), ..]) = (on_items, full) {
            let (mut second, rest): (Vec<Cmd>, Vec<Cmd>) = view.iter().copied().partition(|c| c.id == id::UNDO);
            second.extend(edit.iter().copied());
            out[0] = Part::Custom(self.compact_submenus(on("view"), on("sort")), keep(&rest));
            out[1] = Part::Ours(keep(&second));
        }
        out
    }

    /// 快速預覽的對象：清單的焦點項目（若有選取），否則第一個選取的項目。
    pub(super) fn quicklook_target(&self, side: Side) -> Option<preview::Target> {
        let list = self.lists[side.index()];
        let focused = next_item(list, -1, LVNI_FOCUSED);
        let focused_selected = focused >= 0 && send(list, LVM_GETITEMSTATE, focused as usize, LVIS_SELECTED as LPARAM) as u32 & LVIS_SELECTED != 0;
        let index = if focused_selected { focused } else { next_item(list, -1, LVNI_SELECTED) };
        self.target_at(side, index as i32)
    }

    /// 清單第 `index` 列要預覽的項目。
    fn target_at(&self, side: Side, index: i32) -> Option<preview::Target> {
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        let e = (index >= 0).then(|| tab.row(index as usize)).flatten()?;
        // 「網路」上的電腦和裝置不預覽（要連到那台機器才看得到內容）
        if paths::is_network_listing_dir(&e.dir) {
            return None;
        }
        // 資源回收筒：預覽實際的資料檔（$R…），按鈕是「還原」
        let bin = match tab.recycle.as_ref() {
            Some(items) => Some(recyclebin::parse_dir(&e.dir).and_then(|(_, i)| items.get(i))?),
            None => None,
        };
        let mut meta = vec![e.type_label()];
        if !e.is_dir {
            meta.push(format_size(e.size()));
        }
        if e.modified != 0 {
            let date = format_filetime(e.modified);
            meta.push(if bin.is_some() { trf!("刪除於 {}", "Deleted {}", "{}に削除", date) } else { trf!("修改於 {}", "Modified {}", "更新日時 {}", date) });
        }
        if tab.search_mode {
            meta.push(recyclebin::shown_dir(&e.dir).to_string());
        }
        let path = bin.map_or_else(|| e.full_path(), |b| b.data.clone());
        Some(preview::Target { path, name: e.name.clone(), is_dir: e.is_dir, meta: meta.join(" · "), restore: bin.is_some() })
    }

    fn quicklook_area(&self) -> RECT {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r);
        }
        r
    }

    fn preview_opts(&self) -> preview::Opts {
        // 圖片、影片與 PDF 一律預覽：設定只剩總開關與預覽方式（以前的個別開關 image_preview、pdf_preview 不再使用）
        preview::Opts { images: true, pdf: true, space: self.settings.preview && self.settings.space_preview, key: self.preview_combo(), cache_first: false }
    }

    /// 開啟選取項目的快速預覽；`hold` 表示按住預覽鍵開啟（放開就關閉），否則（右鍵選單）維持開著。
    pub(super) fn open_quicklook(&mut self, side: Side, hold: bool) {
        let Some(target) = self.quicklook_target(side) else {
            self.set_footer(tr!("先選取一個項目，或把滑鼠停在項目上預覽", "Select an item first, or hover over an item to preview it", "まず項目を選択するか、項目にマウスを合わせてプレビューしてください").into());
            return;
        };
        let opts = self.preview_opts();
        let area = self.quicklook_area();
        let owner = self.hwnd;
        let mode = if hold { preview::Mode::Hold } else { preview::Mode::Pinned };
        preview::open(&mut self.preview, owner, target, area, POINT::default(), opts, mode);
    }

    /// 懸停中按住預覽鍵：把同一個項目放大成置中的預覽，放開就關閉。
    pub(super) fn enlarge_hover_preview(&mut self) {
        let Some(target) = preview::target(&self.preview).cloned() else { return };
        // 只停止計時；預覽不關，同一個項目已載入的內容直接沿用
        if self.hover.armed {
            self.hover.armed = false;
            unsafe {
                KillTimer(self.hwnd, HOVER_TIMER);
            }
        }
        self.hover.suppressed = true;
        let opts = self.preview_opts();
        let area = self.quicklook_area();
        let owner = self.hwnd;
        preview::open(&mut self.preview, owner, target, area, POINT::default(), opts, preview::Mode::Hold);
    }

    /// 這次放開離按下不久（輕點），不是按住看一下
    pub(super) fn preview_tapped(&self, released_at: u32) -> bool {
        released_at.wrapping_sub(self.preview_down_at) < SPACE_TAP_MS
    }

    /// 快速預覽的快速鍵（沒有設定時是 None）
    pub(super) fn preview_combo(&self) -> Option<keymap::Combo> {
        self.keymap.combos(keymap::Cmd::Preview).into_iter().next()
    }

    /// 目前的預覽改成置中、維持開著（同右鍵選單開的），直到按預覽鍵、Esc 或 ×
    pub(super) fn pin_preview(&mut self) {
        let Some(target) = preview::target(&self.preview).cloned() else { return };
        if self.hover.armed {
            self.hover.armed = false;
            unsafe {
                KillTimer(self.hwnd, HOVER_TIMER);
            }
        }
        self.hover.suppressed = true;
        let opts = self.preview_opts();
        let area = self.quicklook_area();
        let owner = self.hwnd;
        preview::open(&mut self.preview, owner, target, area, POINT::default(), opts, preview::Mode::Pinned);
    }

    // ------------------------------------------------------------ 懸停預覽

    /// 滑鼠（清單用戶區座標）下的列；不在項目上時是 -1。詳細資料檢視中任一欄都算，項目旁邊的空白不算。
    fn hover_row(&self, side: Side, pt: POINT) -> i32 {
        let list = self.lists[side.index()];
        let mut ht = LVHITTESTINFO { pt, flags: 0, iItem: -1, iSubItem: 0, iGroup: 0 };
        let index = send(list, LVM_SUBITEMHITTEST, 0, &mut ht as *mut LVHITTESTINFO as LPARAM) as i32;
        // 詳細資料檢視中項目旁邊的空白不算（見 marquee.rs）
        if index >= 0 && ht.flags & LVHT_ONITEM != 0 && !self.outside_items(side, pt) {
            index
        } else {
            -1
        }
    }

    fn arm_hover(&mut self, delay: u32) {
        self.hover.armed = true;
        unsafe {
            SetTimer(self.hwnd, HOVER_TIMER, delay, std::ptr::null());
        }
    }

    /// 停止等待並關掉懸停的預覽（置中的預覽不受影響）。
    fn stop_hover(&mut self) {
        if self.hover.armed {
            self.hover.armed = false;
            unsafe {
                KillTimer(self.hwnd, HOVER_TIMER);
            }
        }
        if preview::mode(&self.preview) == Some(preview::Mode::Hover) {
            self.hide_preview();
        }
        self.sync_label_tips();
    }

    /// 清單的「完整名稱提示」（名稱被截斷時，滑鼠停上去顯示的小方框，見 location_tip_target）只在沒有預覽時才開。
    ///
    /// 提示會和預覽疊在一起，預覽的標題也顯示完整名稱（太長就折行），所以按住預覽鍵或預覽開著時關掉，
    /// 其他時候都顯示（懸停預覽時是預覽出現之前，還有點擊之後預覽不再出現的時候）。
    pub(super) fn sync_label_tips(&mut self) {
        let want = !self.hover.gate && !preview::is_open(&self.preview);
        if self.hover.label_tips == Some(want) {
            return;
        }
        self.hover.label_tips = Some(want);
        // 已經顯示出來的名稱提示立刻收起
        if !want && self.loc_tip_at.is_some_and(|(_, _, col)| col == 0) {
            self.hide_location_tip();
        }
    }

    /// 滑鼠底下的視窗算不算「在清單上」：清單本身、清單的提示視窗，或滑鼠穿透的預覽視窗。
    fn under_list(&self, list: HWND, under: HWND) -> bool {
        under == list || under == self.preview.popup || (under != 0 && under == self.loc_tip)
    }

    /// 點擊、按鍵等：關掉懸停的預覽，滑鼠移到別的項目之前不再出現。
    pub(super) fn cancel_hover(&mut self) {
        self.stop_hover();
        self.hover.suppressed = true;
    }

    /// 捲動清單：關掉懸停的預覽，滑鼠再移動時依新的項目重新計時。
    pub(super) fn reset_hover(&mut self) {
        self.stop_hover();
        self.hover.item = None;
    }

    /// 中鍵點資料夾（或資料夾的捷徑）：在新分頁開啟（見 `open_from_middle_click`）。點在檔案、空白處時不處理（回傳 false）。
    pub(super) fn list_middle_click(&mut self, side: Side, lparam: LPARAM) -> bool {
        let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        if self.outside_items(side, pt) {
            return false;
        }
        let mut ht = LVHITTESTINFO { pt, flags: 0, iItem: -1, iSubItem: 0, iGroup: 0 };
        let index = send(self.lists[side.index()], LVM_HITTEST, 0, &mut ht as *mut LVHITTESTINFO as LPARAM);
        if index < 0 || ht.flags & LVHT_ONITEM == 0 {
            return false;
        }
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return false };
        if tab.recycle.is_some() {
            return false;
        }
        let Some(path) = tab.row(index as usize).and_then(|e| if e.is_dir { Some(e.full_path()) } else { super::recent::folder_target(&e.full_path()) }) else { return false };
        self.open_from_middle_click(side, &path);
        true
    }

    pub(super) fn on_list_mouse_move(&mut self, side: Side, lparam: LPARAM) {
        let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        // 清單捲動或視窗變動時系統會補發位置沒變的移動訊息，略過，免得用鍵盤時跳出預覽
        if self.hover.last == Some((side, pt.x, pt.y)) {
            return;
        }
        self.hover.last = Some((side, pt.x, pt.y));
        self.track_pointer(side, pt);
        self.update_location_tip(side, pt);
        let list = self.lists[side.index()];
        if !self.hover.tracking[side.index()] {
            track_mouse_leave(list);
            self.hover.tracking[side.index()] = true;
        }
        let row = self.hover_row(side, pt);
        if row < 0 {
            self.reset_hover();
            return;
        }
        let item = Some((side, row));
        // 預覽已經開著，或正按住空白鍵（「按空白鍵預覽」）：很快就換過去
        let quick = self.hover.gate || preview::mode(&self.preview) == Some(preview::Mode::Hover);
        if self.hover.item != item {
            self.hover.item = item;
            self.hover.suppressed = false;
            if self.hover_allowed() {
                self.arm_hover(if quick { HOVER_SWITCH_MS } else { HOVER_DELAY_MS });
            }
        } else if self.hover_allowed() && !self.hover.suppressed && !self.hover.armed && !preview::is_open(&self.preview) {
            self.arm_hover(if quick { HOVER_SWITCH_MS } else { HOVER_DELAY_MS });
        }
    }

    // ------------------------------------------------------------ 所在位置的提示

    /// 所在位置欄被截斷（欄寬放不下整個路徑）時，滑鼠停在那一格就在格子正下方顯示完整位置；
    /// 移到別格、離開清單、捲動、點擊、按鍵時收起。提示在格子下方，不會蓋住滑鼠，懸停預覽照常。
    fn update_location_tip(&mut self, side: Side, pt: POINT) {
        match self.location_tip_target(side, pt) {
            Some((row, col, text, cell)) => {
                if self.loc_tip_at != Some((side, row, col)) {
                    self.show_location_tip(side, row, col, &text, cell);
                }
            }
            None => self.hide_location_tip(),
        }
    }

    /// 滑鼠下是被截斷的格子：回傳列、欄、完整文字與格子的範圍（清單用戶區座標）。
    /// - 所在位置：被截斷，或顯示的是相對位置時，提示完整位置。
    /// - 名稱：被截斷時提示完整名稱（取代清單自己的 LVS_EX_LABELTIP：滑鼠移動不交給清單，見
    ///   set_list_hot）。只在預覽沒開的時候（見 sync_label_tips）。
    fn location_tip_target(&self, side: Side, pt: POINT) -> Option<(usize, usize, String, RECT)> {
        if self.loc_tip == 0 {
            return None;
        }
        let list = self.lists[side.index()];
        let mut ht = LVHITTESTINFO { pt, flags: 0, iItem: -1, iSubItem: 0, iGroup: 0 };
        let index = send(list, LVM_SUBITEMHITTEST, 0, &mut ht as *mut LVHITTESTINFO as LPARAM);
        if index < 0 || ht.flags & LVHT_ONITEM == 0 {
            return None;
        }
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        let e = tab.row(index as usize)?;
        let details = self.view[side.index()] == ViewMode::Details;
        let col = if details { ht.iSubItem.max(0) as usize } else { 0 };
        if col == 0 {
            if self.hover.label_tips != Some(true) {
                return None;
            }
            let text = e.display_name(self.settings.show_extensions).to_string();
            let mut cell = RECT { left: LVIR_LABEL, ..Default::default() };
            if send(list, LVM_GETITEMRECT, index as usize, &mut cell as *mut RECT as LPARAM) == 0 {
                return None;
            }
            let cut = match self.view[side.index()] {
                // 名稱在圖示下面折行：照同樣的寬度排一次，比顯示的高就是有字沒顯示（有焦點的項目會整個展開）
                ViewMode::ExtraLarge | ViewMode::Large | ViewMode::Medium => self.wrapped_height(list, &text, cell.width()) > cell.height() + self.s(4),
                // 名稱左右各留 8（見 fit_tiles）
                ViewMode::Tiles | ViewMode::Content => self.list_text_width(list, &text) + self.s(16) > cell.width(),
                ViewMode::Small | ViewMode::List => self.cell_parts(side, index as usize).is_some_and(|(_, r)| self.list_text_width(list, &text) > r.width()),
                ViewMode::Details => self.list_text_width(list, &text) + self.s(8) > cell.width(),
            };
            return cut.then_some((index as usize, 0, text, cell));
        }
        if col == NOTE_COL && send(list, LVM_GETCOLUMNWIDTH, col, 0) > 0 {
            // 備註被截斷：顯示完整內容
            let text = e.note.as_deref()?.to_string();
            let mut cell = RECT { left: LVIR_BOUNDS, top: col as i32, right: 0, bottom: 0 };
            if send(list, LVM_GETSUBITEMRECT, index as usize, &mut cell as *mut RECT as LPARAM) == 0 {
                return None;
            }
            return (self.list_text_width(list, &text) + self.s(12) > cell.width()).then_some((index as usize, col, text, cell));
        }
        if col == DUE_COL && send(list, LVM_GETCOLUMNWIDTH, col, 0) > 0 {
            // 「今天」「逾期 3 天」這類寫法：提示完整日期
            let due = e.status?.due()?;
            let text = feather_core::status::date_text(due);
            let mut cell = RECT { left: LVIR_BOUNDS, top: col as i32, right: 0, bottom: 0 };
            if send(list, LVM_GETSUBITEMRECT, index as usize, &mut cell as *mut RECT as LPARAM) == 0 {
                return None;
            }
            return (feather_core::status::due_text(e.status?, local_today()) != text).then_some((index as usize, col, text, cell));
        }
        if col != LOCATION_COL || send(list, LVM_GETCOLUMNWIDTH, col, 0) <= 0 {
            return None;
        }
        let text = recyclebin::shown_dir(&e.dir).to_string();
        let shown = location_text(tab, e);
        let mut cell = RECT { left: LVIR_BOUNDS, top: col as i32, right: 0, bottom: 0 };
        if send(list, LVM_GETSUBITEMRECT, index as usize, &mut cell as *mut RECT as LPARAM) == 0 {
            return None;
        }
        // 欄裡顯示的是相對路徑：一律提示完整位置
        if shown != text {
            return Some((index as usize, col, text, cell));
        }
        // 清單左右各留約 6 像素：放得下就沒有被截斷，不必提示
        (self.list_text_width(list, &text) + self.s(12) > cell.width()).then_some((index as usize, col, text, cell))
    }

    /// 清單裡這段文字在 `width` 寬裡折行後的高度（圖示檢視的名稱）
    fn wrapped_height(&self, list: HWND, text: &str, width: i32) -> i32 {
        let buf = wide(text);
        let mut r = RECT { left: 0, top: 0, right: width.max(1), bottom: 0 };
        unsafe {
            let hdc = GetDC(list);
            let font = send(list, WM_GETFONT, 0, 0) as HFONT;
            let old = SelectObject(hdc, if font != 0 { font } else { self.theme.fonts.body });
            DrawTextW(hdc, buf.as_ptr(), -1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
            SelectObject(hdc, old);
            ReleaseDC(list, hdc);
        }
        r.height()
    }

    /// 清單裡這段文字的寬度（清單的字型）
    fn list_text_width(&self, list: HWND, text: &str) -> i32 {
        unsafe {
            let hdc = GetDC(list);
            let font = send(list, WM_GETFONT, 0, 0) as HFONT;
            let w = theme::text_width(hdc, text, if font != 0 { font } else { self.theme.fonts.body });
            ReleaseDC(list, hdc);
            w
        }
    }

    /// 滑鼠下的那一列（或那一格）換了（-1 是不在任何項目上）。懸停由 Stillfeather 自己追蹤，滑鼠沒按著時的
    /// 移動不交給清單（list_subclass）：清單自己換懸停項目時，Stillfeather 是作用中的視窗的話，會先直接在畫面上
    /// 畫一格只有系統懸停底色、沒有文字的列，再等之後重畫才補上，看起來那一列就閃一下（錄影逐格看得到）。
    /// 這裡只把新舊兩列標成要重畫，懸停底色的淡入淡出照常由 list_fx 畫。
    pub(super) fn set_list_hot(&mut self, side: Side, row: i32) {
        let si = side.index();
        let new = (row >= 0).then_some(row as usize);
        if self.list_hot[si] == new {
            return;
        }
        let old = std::mem::replace(&mut self.list_hot[si], new);
        let list = self.lists[si];
        for r in [old, new].into_iter().flatten() {
            let mut rc = RECT { left: LVIR_BOUNDS, ..Default::default() };
            if send(list, LVM_GETITEMRECT, r, &mut rc as *mut RECT as LPARAM) != 0 {
                unsafe {
                    InvalidateRect(list, &rc, 0);
                }
            }
        }
    }

    /// 清單自己的懸停列一律清掉（懸停由 [`App::set_list_hot`] 畫）。滑鼠按著移動、捲動時清單
    /// 還是會記下它，之後收不到滑鼠移動所以一直留著，那一列重畫時只剩底色、沒有圖示和文字。
    /// `LVM_SETHOTITEM` 不一定清得掉（雙擊開資料夾後送 -1，清單照樣記著），那一列會一直蓋著系統主題的藍色：
    /// 這時讓清單自己處理一次「滑鼠離開」。直接交給清單、不經過 list_subclass，只能在 list_subclass 裡呼叫。
    pub(super) fn drop_native_hot(&self, side: Side) {
        let list = self.lists[side.index()];
        if send(list, LVM_GETHOTITEM, 0, 0) as i32 >= 0 {
            send(list, LVM_SETHOTITEM, usize::MAX, 0);
            if send(list, LVM_GETHOTITEM, 0, 0) as i32 >= 0 {
                unsafe {
                    (comctl().def_subclass_proc)(list, WM_MOUSELEAVE, 0, 0);
                }
            }
        }
    }

    /// 依目前的滑鼠位置重新判斷懸停的那一列（捲動、內容換了之後：滑鼠沒動，底下的項目卻換了）
    pub(super) fn refresh_list_hot(&mut self, side: Side) {
        let list = self.lists[side.index()];
        let mut pt = cursor_pos();
        let row = unsafe {
            if WindowFromPoint(pt) != list {
                -1
            } else {
                ScreenToClient(list, &mut pt);
                self.hover_row(side, pt)
            }
        };
        self.set_list_hot(side, row);
    }

    fn show_location_tip(&mut self, side: Side, row: usize, col: usize, text: &str, cell: RECT) {
        let list = self.lists[side.index()];
        let mut buf = wide(text);
        let info = TOOLINFOW {
            cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
            hwnd: self.hwnd,
            uId: 1,
            rect: RECT::default(),
            hinst: 0,
            lpszText: buf.as_mut_ptr(),
            lParam: 0,
            lpReserved: std::ptr::null_mut(),
        };
        unsafe {
            send_ptr(self.loc_tip, TTM_UPDATETIPTEXTW, 0, &info);
            // 貼在格子正下方、和格子左邊對齊；超出螢幕右邊時往左移
            let mut at = POINT { x: cell.left, y: cell.bottom + self.s(2) };
            ClientToScreen(list, &mut at);
            let size = send_ptr(self.loc_tip, TTM_GETBUBBLESIZE, 0, &info) as u32;
            let (w, h) = ((size & 0xFFFF) as i32, (size >> 16) as i32);
            let mon = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let work = mi.rcWork;
                at.x = at.x.min(work.right - w).max(work.left);
                if at.y + h > work.bottom {
                    // 清單最下面一列：改放在格子上方
                    let mut top = POINT { x: cell.left, y: cell.top - self.s(2) };
                    ClientToScreen(list, &mut top);
                    at.y = top.y - h;
                }
            }
            send(self.loc_tip, TTM_TRACKPOSITION, 0, ((at.y as u32 & 0xFFFF) << 16 | (at.x as u32 & 0xFFFF)) as LPARAM);
            send_ptr(self.loc_tip, TTM_TRACKACTIVATE, 1, &info);
        }
        self.loc_tip_at = Some((side, row, col));
    }

    /// 收起所在位置的提示
    pub(super) fn hide_location_tip(&mut self) {
        if self.loc_tip_at.take().is_some() && self.loc_tip != 0 {
            let info = TOOLINFOW {
                cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
                uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
                hwnd: self.hwnd,
                uId: 1,
                rect: RECT::default(),
                hinst: 0,
                lpszText: std::ptr::null_mut(),
                lParam: 0,
                lpReserved: std::ptr::null_mut(),
            };
            send_ptr(self.loc_tip, TTM_TRACKACTIVATE, 0, &info);
        }
    }

    /// 現在可以懸停預覽嗎：懸停預覽是隨時；按鍵預覽只在預覽鍵按著的時候；關閉快速預覽時永遠不行。
    fn hover_allowed(&self) -> bool {
        self.settings.preview && (!self.settings.space_preview || self.hover.gate)
    }

    /// 「按鍵預覽」的預覽鍵是否正按著。
    pub(super) fn space_gate_open(&self) -> bool {
        self.hover.gate
    }

    /// 「按鍵預覽」時這次按下預覽鍵要不要拿來預覽：焦點在清單、資料夾樹或主視窗，或滑鼠在清單上。
    pub(super) fn space_gate_applies(&self, focus: HWND) -> bool {
        if self.side_of_list(focus).is_some() || focus == self.tree || focus == self.hwnd || focus == 0 {
            return true;
        }
        let pt = cursor_pos();
        self.list_under_cursor(pt).is_some()
    }

    /// 滑鼠（螢幕座標）停在哪一欄的清單上；蓋在清單上的名稱提示或預覽視窗也算在清單上。
    fn list_under_cursor(&self, pt: POINT) -> Option<Side> {
        let under = unsafe { WindowFromPoint(pt) };
        if let Some(side) = self.side_of_list(under) {
            return Some(side);
        }
        [Side::Left, Side::Right].into_iter().find(|s| {
            let list = self.lists[s.index()];
            let mut r = RECT::default();
            let visible = unsafe {
                GetWindowRect(list, &mut r);
                IsWindowVisible(list) != 0
            };
            visible && self.under_list(list, under) && pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
        })
    }

    /// 按下預覽鍵（「按鍵預覽」）：按住期間滑鼠停在哪個項目就預覽哪個；滑鼠已經在項目上就馬上顯示。
    pub(super) fn open_space_gate(&mut self) {
        super::crashlog::crumb("按鍵預覽：按下");
        self.hover.gate = true;
        self.hover.suppressed = false;
        // 先收起名稱提示，否則它蓋在滑鼠底下，預覽會以為滑鼠不在清單上
        self.sync_label_tips();
        unsafe {
            SetTimer(self.hwnd, GATE_TIMER, GATE_POLL_MS, std::ptr::null());
        }
        let pt = cursor_pos();
        let Some(side) = self.list_under_cursor(pt) else {
            super::crashlog::crumb("按鍵預覽：滑鼠不在清單上");
            return;
        };
        let list = self.lists[side.index()];
        let mut client = pt;
        unsafe {
            ScreenToClient(list, &mut client);
        }
        let row = self.hover_row(side, client);
        if row >= 0 {
            self.hover.item = Some((side, row));
            self.on_hover_timer();
        } else {
            super::crashlog::crumb("按鍵預覽：滑鼠不在項目上");
        }
    }

    /// 放開預覽鍵（「按鍵預覽」）：關閉預覽。
    pub(super) fn close_space_gate(&mut self) {
        if !self.hover.gate {
            return;
        }
        super::crashlog::crumb("按鍵預覽：放開");
        self.hover.gate = false;
        unsafe {
            KillTimer(self.hwnd, GATE_TIMER);
        }
        self.stop_hover();
    }

    pub(super) fn on_gate_timer(&mut self) {
        if !self.hover.gate || !preview::key_held(self.preview_vk) {
            self.close_space_gate();
            unsafe {
                KillTimer(self.hwnd, GATE_TIMER);
            }
        }
    }

    pub(super) fn on_list_mouse_leave(&mut self, side: Side) {
        self.hide_location_tip();
        self.hover.tracking[side.index()] = false;
        self.hover.last = None;
        if self.hover.item.is_some_and(|(s, _)| s == side) || preview::mode(&self.preview) == Some(preview::Mode::Hover) {
            self.reset_hover();
        }
    }

    /// 滑鼠停夠久了：確認還停在同一個項目上、沒有被其他視窗（例如選單）擋住，就顯示預覽。
    pub(super) fn on_hover_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, HOVER_TIMER);
        }
        self.hover.armed = false;
        let Some((side, row)) = self.hover.item else { return };
        if self.hover.suppressed || !self.hover_allowed() {
            return;
        }
        // 置中的預覽（空白鍵、右鍵選單）開著時不換成懸停
        if preview::mode(&self.preview).is_some_and(|m| m != preview::Mode::Hover) {
            return;
        }
        let list = self.lists[side.index()];
        unsafe {
            if GetForegroundWindow() != self.hwnd
                || GetAsyncKeyState(VK_LBUTTON) < 0
                || GetAsyncKeyState(VK_RBUTTON) < 0
                || GetAsyncKeyState(VK_MBUTTON) < 0
                || send(list, LVM_GETEDITCONTROL, 0, 0) != 0
            {
                super::crashlog::crumb("懸停：略過（Stillfeather 不在前景、按著滑鼠或正在重新命名）");
                return;
            }
        }
        let pt = cursor_pos();
        unsafe {
            let under = WindowFromPoint(pt);
            if !self.under_list(list, under) {
                super::crashlog::crumb("懸停：略過（滑鼠底下是別的視窗）");
                return;
            }
        }
        let mut client = pt;
        unsafe {
            ScreenToClient(list, &mut client);
        }
        if self.hover_row(side, client) != row {
            super::crashlog::crumb("懸停：略過（滑鼠已不在原本那一列）");
            return;
        }
        let Some(target) = self.target_at(side, row) else { return };
        if preview::mode(&self.preview) == Some(preview::Mode::Hover) && preview::target(&self.preview) == Some(&target) {
            return;
        }
        super::crashlog::mark("懸停：預覽");
        let opts = self.preview_opts();
        let area = self.quicklook_area();
        let owner = self.hwnd;
        preview::open(&mut self.preview, owner, target, area, pt, opts, preview::Mode::Hover);
        self.sync_label_tips();
    }

    /// 右鍵選單的「快速預覽」：開著就關閉，否則開啟並維持開著。
    pub(super) fn toggle_quicklook(&mut self, side: Side) {
        if preview::is_open(&self.preview) {
            self.hide_preview();
        } else {
            self.open_quicklook(side, false);
        }
    }

    /// Stillfeather 視窗移動或改變大小時，預覽跟著置中（懸停的預覽直接關掉）。
    pub(super) fn reposition_quicklook(&mut self) {
        if preview::mode(&self.preview) == Some(preview::Mode::Hover) {
            self.reset_hover();
            return;
        }
        let area = self.quicklook_area();
        preview::reposition(&mut self.preview, area);
    }

    /// 預覽視窗的「開啟」：資料夾在目前分頁開啟，檔案用預設程式開啟。
    pub(super) fn open_path(&mut self, path: &str, is_dir: bool) {
        if is_dir {
            let id = self.active_tab_id();
            self.navigate(id, path, NavKind::Normal, vec![]);
        } else if paths::is_device_path(path) {
            self.copy_from_device(vec![path.to_string()], false);
        } else if let Err(e) = super::fileops::shell_open(self.hwnd, path) {
            self.set_footer(trf!("無法開啟：{e}", "Couldn't open: {e}", "開けませんでした：{e}"));
        }
    }
}

impl App {
    /// 欄位標題：與卡片同色、小字次要色，排序欄附上箭頭；不畫系統的灰底與分隔線。
    unsafe fn header_custom_draw(&self, side: Side, header: HWND, cd: &NMCUSTOMDRAW) -> LRESULT {
        let p = &self.theme.pal;
        let f = &self.theme.fonts;
        match cd.dwDrawStage {
            CDDS_PREPAINT => {
                theme::fill(cd.hdc, &client_rect(header), p.surface);
                CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT
            }
            CDDS_ITEMPREPAINT => {
                let col = cd.dwItemSpec;
                let r = cd.rc;
                theme::fill(cd.hdc, &r, p.surface);
                if r.width() > self.s(8) {
                    let (sorted, desc) = self.bound[side.index()]
                        .and_then(|id| self.tabs.get(&id))
                        .map(|t| (LIST_SORT.get(col) == Some(&t.sort_col), t.desc))
                        .unwrap_or((false, false));
                    // 資源回收筒：時間欄是刪除時間，位置欄是原本的資料夾
                    let recycle = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| t.recycle.is_some());
                    let title = match LIST_SORT.get(col) {
                        Some(&sorting::COL_MODIFIED) if recycle => tr!("刪除日期", "Date deleted", "削除日時"),
                        Some(&sorting::COL_LOCATION) if recycle => tr!("原始位置", "Original location", "元の場所"),
                        _ => COLUMNS.get(col).map(column_title).unwrap_or(""),
                    };
                    let right_align = COLUMNS.get(col).is_some_and(|c| c.4 == LVCFMT_RIGHT);
                    // 名稱欄的項目往右縮排了一個圖示寬（見 marquee.rs），標題跟著對齊
                    let indent = if col == 0 { self.icons.icon_px * super::marquee::INDENT } else { 0 };
                    let mut tr = RECT { left: r.left + self.s(12) + indent, right: r.right - self.s(10), ..r };
                    if sorted {
                        let g = if desc { glyph::SORT_DOWN } else { glyph::SORT_UP };
                        let gw = self.s(14);
                        let gr = if right_align {
                            let gr = RECT { left: tr.left, right: tr.left + gw, ..tr };
                            tr.left += gw;
                            gr
                        } else {
                            let tw = theme::text_width(cd.hdc, title, f.body_small_bold).min(tr.width() - gw);
                            RECT { left: tr.left + tw + self.s(4), right: tr.left + tw + self.s(4) + gw, ..tr }
                        };
                        theme::draw_text(cd.hdc, &g.to_string(), &gr, f.icon_small, p.accent, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                    let align = if right_align { DT_RIGHT } else { DT_LEFT };
                    let color = if sorted { p.ink } else { p.muted };
                    theme::draw_text(cd.hdc, title, &tr, f.body_small_bold, color, align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    // 欄位分隔：看得清楚，才找得到可拖曳調整寬度的位置
                    let sep = RECT { left: r.right - 1, top: r.top + r.height() / 4, right: r.right, bottom: r.bottom - r.height() / 4 };
                    theme::fill(cd.hdc, &sep, theme::blend(p.ink, p.surface, 0.25));
                }
                CDRF_SKIPDEFAULT
            }
            CDDS_POSTPAINT => {
                // 最後一欄右側的空白與底線
                let rc = client_rect(header);
                let count = send(header, HDM_GETITEMCOUNT, 0, 0);
                let mut last = RECT::default();
                if count > 0 && send(header, HDM_GETITEMRECT, (count - 1) as usize, &mut last as *mut RECT as LPARAM) != 0 && last.right < rc.right {
                    theme::fill(cd.hdc, &RECT { left: last.right, ..rc }, p.surface);
                }
                let line = RECT { left: rc.left + self.s(6), top: rc.bottom - 1, right: rc.right - self.s(6), bottom: rc.bottom };
                theme::fill(cd.hdc, &line, theme::blend(p.ink, p.surface, 0.08));
                CDRF_DODEFAULT
            }
            _ => CDRF_DODEFAULT,
        }
    }
}

/// 滑鼠停在項目上多久才預覽；預覽開著時移到別的項目，等這麼久就換過去
/// 按著滑鼠拖曳選取時，狀態列等最多多久（毫秒）跟上一次選取
const SELECTION_EVERY_MS: f64 = 100.0;
pub const HOVER_TIMER: usize = 8;
const HOVER_DELAY_MS: u32 = 450;
const HOVER_SWITCH_MS: u32 = 150;
/// 「按鍵預覽」按住期間，定期確認預覽鍵還按著（放開的訊息被輸入法吃掉時也能關閉）
pub const GATE_TIMER: usize = 9;
const GATE_POLL_MS: u32 = 60;
/// 預覽鍵按下到放開不到這麼久算輕點：預覽留著
pub(super) const SPACE_TAP_MS: u32 = 300;

/// 自動重新整理前的清單狀態（見 keep_view／restore_view）
pub(super) struct KeptView {
    /// 選取項目的鍵（[`row_key`]：完整路徑小寫）
    selected: std::collections::HashSet<String>,
    /// 有焦點的項目（小寫路徑）與它原本的列號
    focused: Option<String>,
    focused_index: isize,
    /// 最上面一列的列號（詳細資料與清單檢視）
    top: isize,
    /// 滑鼠下的項目（小寫路徑）
    hovered: Option<String>,
}

/// 懸停預覽的狀態
#[derive(Default)]
pub(super) struct Hover {
    /// 滑鼠下的項目（哪一欄、第幾列）
    item: Option<(Side, i32)>,
    /// 正在計時
    armed: bool,
    /// 點擊或按鍵後：滑鼠移到別的項目之前不再預覽
    suppressed: bool,
    /// 上次的滑鼠位置（略過系統補發、位置沒變的移動訊息）
    last: Option<(Side, i32, i32)>,
    /// 已向系統要求滑鼠離開的通知
    tracking: [bool; 2],
    /// 「按空白鍵預覽」：空白鍵正按著（這段期間才懸停預覽）
    gate: bool,
    /// 現在要不要顯示「截斷名稱的完整名稱提示」；None 表示還沒設定過
    label_tips: Option<bool>,
}

/// 點在分隔線右半邊時，Windows 會當成要拉開右邊那個寬度 0 的欄位（沒有到期日時的「到期」、不在搜尋時的
/// 「所在位置」），那些欄位又不讓拉，結果左邊看得到的欄（狀態、備註、修改日期）拉不動。
/// 碰到這種位置時回傳分隔線左側的 x，讓拉到的是左邊那一欄。
fn visible_divider(header: HWND, x: i32, y: i32) -> Option<i32> {
    let hit = |x: i32| {
        let mut info = HDHITTESTINFO { pt: POINT { x, y }, flags: 0, iItem: -1 };
        send(header, HDM_HITTEST, 0, &mut info as *mut HDHITTESTINFO as LPARAM);
        info
    };
    let item = |index: i32| {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        send(header, HDM_GETITEMRECT, index as usize, &mut r as *mut RECT as LPARAM);
        r
    };
    let at = hit(x);
    if at.iItem < 0 || at.flags & (HHT_ONDIVIDER | HHT_ONDIVOPEN) == 0 {
        return None;
    }
    let hidden = item(at.iItem);
    if hidden.right > hidden.left {
        return None;
    }
    // 寬度 0 的欄位左緣就是那條分隔線
    (1..=8).map(|d| hidden.left - d).find(|&x| {
        let h = hit(x);
        h.iItem >= 0 && h.flags & HHT_ONDIVIDER != 0 && item(h.iItem).right > item(h.iItem).left
    })
}

const RENAME_SUBCLASS: usize = 0x7102;

/// 清單、小圖示檢視的改名框：清單每次擺放時，左緣不早於 `left`（清單用戶區座標）
unsafe extern "system" fn rename_edit_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, left: usize) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING {
        let pos = &mut *(lparam as *mut WINDOWPOS);
        if pos.flags & SWP_NOMOVE == 0 {
            pos.x = pos.x.max(left as i32);
        }
        // 往右推之後不能超出清單右緣，不然打字時看不到名稱的結尾
        if pos.flags & SWP_NOSIZE == 0 {
            let list = GetParent(hwnd);
            let x = if pos.flags & SWP_NOMOVE == 0 {
                pos.x
            } else {
                let mut r = RECT::default();
                GetWindowRect(hwnd, &mut r);
                let mut at = POINT { x: r.left, y: r.top };
                ScreenToClient(list, &mut at);
                at.x
            };
            let room = client_rect(list).right - x;
            if room > 0 {
                pos.cx = pos.cx.min(room);
            }
        }
    }
    (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn header_subclass(hwnd: HWND, msg: u32, wparam: WPARAM, mut lparam: LPARAM, _sub_id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = ((lparam & 0xFFFF) as i16 as i32, ((lparam >> 16) & 0xFFFF) as i16 as i32);
            if let Some(x) = visible_divider(hwnd, x, y) {
                lparam = ((y as u32 & 0xFFFF) << 16 | (x as u32 & 0xFFFF)) as LPARAM;
            }
        }
        // 游標照實際會拉到的欄位顯示
        WM_SETCURSOR if wparam as HWND == hwnd => {
            let pt = cursor_in(hwnd);
            if visible_divider(hwnd, pt.x, pt.y).is_some() {
                SetCursor(load_cursor(IDC_SIZEWE));
                return 1;
            }
        }
        _ => {}
    }
    (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn list_subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, sub_id: usize, _data: usize) -> LRESULT {
    let side = Side::from_index(sub_id);
    if let Some(a) = app::app_opt() {
        // 滑鼠移到右緣、下緣：細線捲軸出現（見 scrollbar.rs）
        if msg == WM_MOUSEMOVE {
            a.bar_pointer_from(hwnd, lparam);
        }
        // Shift、Ctrl、Alt 本身不算
        if msg == WM_KEYDOWN && !(0x10..=0x12).contains(&wparam) {
            a.list_keys[side.index()] = true;
            a.unfold_focus(side);
        } else if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            a.list_keys[side.index()] = false;
        }
        match msg {
            // Windows 捲軸裁在看得到的範圍外面：用戶區固定空出它的寬度，內容不左右跳動
            WM_NCCALCSIZE => {
                let window = *(lparam as *const RECT);
                let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
                if a.view[side.index()] != ViewMode::List {
                    super::scrollbar::reserve_right(lparam, window, super::scrollbar::native_size(a.theme.dpi).0);
                }
                // 詳細資料檢視的橫捲軸出現或不見了（欄位比清單寬）：重排，清單加高、雙欄讓出空間
                if a.view[side.index()] == ViewMode::Details && a.layout.lists[side.index()].width() > 0 && a.needs_hbar(side) != a.layout.hbar[side.index()] {
                    PostMessageW(a.hwnd, super::scrollbar::WM_APP_HBAR, 0, 0);
                }
                return result;
            }
            // 方向鍵停到分組標題上時，再往同一個方向走到項目
            WM_KEYDOWN if a.grouped(side) && matches!(wparam as u32, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END) => {
                a.hide_location_tip();
                let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
                a.skip_group_header(side, wparam as u16);
                a.drop_native_hot(side);
                a.refresh_list_hot(side);
                stop_list_animations(hwnd);
                return result;
            }
            // 捲動、按鍵：格子換了位置，所在位置的提示收起（滑鼠再動一下才重新判斷）
            WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | WM_KEYDOWN => a.hide_location_tip(),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                // 這一下按下之前是不是正在改名（按下去之後改名框就套用、關掉了）
                let renaming = send(hwnd, LVM_GETEDITCONTROL, 0, 0) != 0;
                a.hide_location_tip();
                a.cancel_hover();
                a.activate(side);
                // 分組標題列：收合、選整組（清單不處理）
                if a.group_header_press(side, msg, wparam, lparam) {
                    return 0;
                }
                // 清單空著時中間的「清除篩選」
                if let (WM_LBUTTONDOWN, Some(button)) = (msg, a.empty_clear_hit(side, lparam)) {
                    match button {
                        EmptyButton::ClearFilters => a.clear_filters(),
                        EmptyButton::Sharing => a.open_sharing_settings(),
                    }
                    return 0;
                }
                if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) && a.blank_double_click(side, msg, wparam, lparam, renaming) {
                    return 0;
                }
                // 按在空白處：框選、點一下取消選取；詳細資料檢視的右鍵是空白處的選單（見 marquee.rs）
                if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) && a.marquee_press(side, wparam, lparam) {
                    return 0;
                }
                if msg == WM_RBUTTONDOWN && a.blank_rpress(side, wparam, lparam) {
                    return 0;
                }
            }
            // 欄位標題上按右鍵（清單會當成自己的空白處）：清單欄位的設定
            WM_CONTEXTMENU if wparam as HWND == header_of(hwnd) && lparam != -1 => {
                PostMessageW(a.hwnd, app::WM_APP_SETTINGS_MENU, settings_dialog::P_COLUMNS, lparam);
                return 0;
            }
            WM_RBUTTONUP => {
                if a.group_header_rrelease(side, lparam) {
                    return 0;
                }
                if a.blank_rrelease(side, lparam) {
                    return 0;
                }
            }
            WM_MBUTTONUP => {
                if a.list_middle_click(side, lparam) {
                    return 0;
                }
            }
            WM_XBUTTONDOWN => a.cancel_hover(),
            // 沒有底色的清單會請主視窗填底（顏色不同，會閃）：不用，重畫時自己填（見 set_list_background）
            WM_ERASEBKGND if a.view[side.index()] != ViewMode::Details => return 1,
            // 懸停自己追蹤：清單捲動後自己排的「滑鼠停住」處理不需要（用不到停住就選取）
            WM_MOUSEHOVER => return 0,
            WM_MOUSEMOVE => {
                if a.marquee_move(side, lparam) {
                    return 0;
                }
                a.on_list_mouse_move(side, lparam);
                // 懸停自己追蹤，滑鼠沒按著時的移動不交給清單（見 set_list_hot）。
                // 按著時照常交給清單（拖曳等）
                if wparam as u32 & (MK_LBUTTON | MK_RBUTTON | 0x10 /* MK_MBUTTON */) == 0 {
                    let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                    let row = a.hover_row(side, pt);
                    a.set_list_hot(side, row);
                    a.drop_native_hot(side);
                    return 0;
                }
            }
            WM_LBUTTONUP => {
                if a.marquee_release(side) {
                    return 0;
                }
            }
            WM_CAPTURECHANGED => a.marquee_lost(side),
            WM_TIMER if wparam == super::marquee::SCROLL_TIMER => {
                a.marquee_tick(side);
                return 0;
            }
            WM_MOUSELEAVE => {
                a.on_list_mouse_leave(side);
                a.set_list_hot(side, -1);
                a.bar_pointer(None);
            }
            // 「清除篩選」按鈕上是手形游標
            WM_SETCURSOR if wparam as HWND == hwnd => {
                let pt = cursor_in(hwnd);
                let at = ((pt.y as u32 & 0xFFFF) << 16 | (pt.x as u32 & 0xFFFF)) as LPARAM;
                if a.empty_clear_hit(side, at).is_some() {
                    SetCursor(load_cursor(IDC_HAND));
                    return 1;
                }
            }
            WM_SETFOCUS => a.activate(side),
            // 改名框是清單的子視窗，問顏色的訊息送到清單、不會到主視窗：在這裡跟著主題（不然深色時是白底黑字）
            WM_CTLCOLOREDIT => {
                let hdc = wparam as HDC;
                SetTextColor(hdc, a.theme.pal.ink);
                SetBkColor(hdc, a.theme.pal.surface);
                return a.theme.brushes.surface;
            }
            WM_NOTIFY => {
                // 欄位標題文字顏色跟隨主題（深色時預設是黑字）。
                let hdr = &*(lparam as *const NMHDR);
                if hdr.code == NM_CUSTOMDRAW && hdr.hwndFrom == header_of(hwnd) {
                    return a.header_custom_draw(side, hdr.hwndFrom, &*(lparam as *const NMCUSTOMDRAW));
                }
                // 沒有顯示的欄位（寬度 0）不能從分隔線拉出來、雙擊也不展開：不然拉前一欄時容易抓到它
                if hdr.hwndFrom == header_of(hwnd) && matches!(hdr.code, HDN_BEGINTRACKA | HDN_BEGINTRACKW | HDN_DIVIDERDBLCLICKA | HDN_DIVIDERDBLCLICKW) {
                    let nm = &*(lparam as *const NMHEADERW);
                    if nm.iItem > 0 && send(hwnd, LVM_GETCOLUMNWIDTH, nm.iItem as usize, 0) == 0 {
                        return matches!(hdr.code, HDN_BEGINTRACKA | HDN_BEGINTRACKW) as LRESULT;
                    }
                }
                // 「狀態」「到期」的分隔線雙擊：清單只照文字貼齊，圓角標籤會被切掉，維持原寬
                if hdr.hwndFrom == header_of(hwnd) && matches!(hdr.code, HDN_DIVIDERDBLCLICKA | HDN_DIVIDERDBLCLICKW) {
                    let nm = &*(lparam as *const NMHEADERW);
                    if nm.iItem == STATUS_COL as i32 || nm.iItem == DUE_COL as i32 {
                        return 0;
                    }
                }
                // 使用者拉了欄位的分隔線（或雙擊讓它貼齊內容）：清單先處理完，再記下寬度
                if hdr.hwndFrom == header_of(hwnd) && matches!(hdr.code, HDN_ENDTRACKA | HDN_ENDTRACKW | HDN_DIVIDERDBLCLICKA | HDN_DIVIDERDBLCLICKW) {
                    let nm = &*(lparam as *const NMHEADERW);
                    let col = nm.iItem;
                    if col >= 0 {
                        let dragged = (matches!(hdr.code, HDN_ENDTRACKA | HDN_ENDTRACKW) && !nm.pitem.is_null() && (*nm.pitem).mask & HDI_WIDTH != 0).then(|| (*nm.pitem).cxy);
                        let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
                        let width = dragged.unwrap_or_else(|| send(hwnd, LVM_GETCOLUMNWIDTH, col as usize, 0) as i32);
                        if let Some(a) = app::app_opt() {
                            match col as usize {
                                0 => a.remember_name_width(width),
                                NOTE_COL => a.remember_note_width(width),
                                i => a.remember_column_width(i, width),
                            }
                        }
                        return result;
                    }
                }
            }
            _ => {}
        }
    }
    // 重畫前、滑鼠和捲動的訊息交給清單之後，清掉清單自己記的懸停列（見 drop_native_hot）
    if msg == WM_PAINT {
        if let Some(a) = app::app_opt() {
            a.drop_native_hot(side);
        }
    }
    let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
    if matches!(msg, WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | WM_KEYDOWN | WM_CAPTURECHANGED | WM_TIMER) {
        if let Some(a) = app::app_opt() {
            a.drop_native_hot(side);
        }
    }
    // 不管怎麼捲的（滾輪、鍵盤、打字跳到項目、拖放或框選自動捲動），重畫時看位置變了沒
    if msg == WM_PAINT {
        if let Some(a) = app::app_opt() {
            a.bar_observe(super::scrollbar::list_bar(side, false));
            a.bar_observe(super::scrollbar::list_bar(side, true));
        }
    }
    // 捲動後滑鼠下的項目換了（滑鼠沒動）：重新判斷懸停的那一列
    if matches!(msg, WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | WM_KEYDOWN) {
        if let Some(a) = app::app_opt() {
            a.refresh_list_hot(side);
        }
    }
    if matches!(msg, WM_MOUSEMOVE | WM_MOUSELEAVE | WM_PAINT | WM_TIMER | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_VSCROLL | WM_CAPTURECHANGED | WM_KEYDOWN | WM_SETFOCUS | WM_KILLFOCUS) {
        stop_list_animations(hwnd);
    }
    result
}

thread_local! {
    /// 檢查清單有沒有在播放系統轉場動畫用的記憶體 DC（建立一次就一直用）
    static PROBE_DC: std::cell::Cell<HDC> = const { std::cell::Cell::new(0) };
    /// 正在停轉場、重畫（重畫時又會收到 WM_PAINT，不再檢查一次，免得一直重畫下去）
    static STOPPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 清單主題自己的懸停、選取轉場（例如滑鼠離開一列時的淡出）一開始就停掉，並立刻照常重畫。
/// Stillfeather 是作用中的視窗時，系統會播放這些轉場：第一格只畫一條底色、沒有文字（項目的文字與
/// Stillfeather 自己的選取、懸停底色要等轉場結束才畫回來），看起來就是那一列閃一下。懸停與選取的
/// 淡入淡出本來就由 Stillfeather 自己畫（list_fx），系統的轉場用不到。
/// 在可能開始轉場的訊息（滑鼠、按鍵、焦點、重畫、計時器）處理完之後檢查；重畫是同步的，閃的那一格
/// 來不及顯示到畫面上。
unsafe fn stop_list_animations(list: HWND) {
    let probe = PROBE_DC.with(|c| {
        if c.get() == 0 {
            c.set(CreateCompatibleDC(0));
        }
        c.get()
    });
    if probe == 0 || STOPPING.with(|f| f.get()) {
        return;
    }
    // 有動畫在播放時才傳回 TRUE（畫進這個看不到的 DC，不影響畫面）
    if BufferedPaintRenderAnimation(list, probe) != 0 {
        BufferedPaintStopAllAnimations(list);
        STOPPING.with(|f| f.set(true));
        InvalidateRect(list, std::ptr::null(), 0);
        UpdateWindow(list);
        STOPPING.with(|f| f.set(false));
    }
}

/// 右鍵選單的「在這裡開啟 PowerShell 視窗」（和檔案總管的同名項目相同；資料夾樹的選單也用）
pub(super) fn powershell_text() -> &'static str {
    tr!("在這裡開啟 PowerShell 視窗", "Open PowerShell window here", "ここでPowerShellウィンドウを開く")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_NOTES: &[usize] = &[sorting::COL_NOTE];

    /// 沒有屬性欄、不顯示備註時的五欄：名稱、大小、類型、修改日期、所在位置
    fn widths(avail: i32, search: bool, pct: i32) -> [i32; 5] {
        let w = column_widths(avail, search, MediaCols::default(), (0, 0), NO_NOTES, 0, |v| v, |v| v * pct / 100);
        assert_eq!(w[4..10], [0; 6]);
        [w[0], w[1], w[2], w[3], w[10]]
    }

    #[test]
    fn media_columns_fit_after_the_name() {
        let all = MediaCols { taken: true, dims: true, duration: true };
        // 1280×720 視窗：三欄都放得下，名稱欄仍至少 NAME_MIN，不顯示所在位置
        let w = column_widths(945, false, all, (0, 0), NO_NOTES, 0, |v| v, |v| v);
        assert!(w[4] > 0 && w[5] > 0 && w[6] > 0 && w[10] == 0, "{w:?}");
        assert!(w[0] >= NAME_MIN, "{w:?}");
        // 雙欄（約 460 像素）：放不下就不放，名稱欄不被擠窄
        for pct in [100, 115, 130, 150] {
            for avail in (200..2400).step_by(41) {
                for search in [false, true] {
                    let w = column_widths(avail, search, all, (0, 0), NO_NOTES, 0, |v| v, |v| v * pct / 100);
                    if w[4] > 0 || w[5] > 0 || w[6] > 0 {
                        assert!(w[0] >= NAME_MIN * pct / 100, "{avail} {search} {pct} {w:?}");
                        assert!(w.iter().sum::<i32>() + 32 <= avail, "{avail} {search} {pct} {w:?}");
                    }
                    // 有拍攝日期才有尺寸（依優先順序）
                    assert!(w[4] > 0 || w[5] == 0, "{avail} {pct} {w:?}");
                }
            }
        }
        // 只要長度（音樂資料夾）
        let w = column_widths(945, false, MediaCols { duration: true, ..Default::default() }, (0, 0), NO_NOTES, 0, |v| v, |v| v);
        assert!(w[4] == 0 && w[5] == 0 && w[6] > 0, "{w:?}");
    }

    #[test]
    fn size_column_has_a_minimum() {
        // 雙欄、文字 150%：量出來的字寬比預設寬時用字寬，名稱欄讓出來；沒有下限時和原本一樣
        let at = |min| column_widths(460, false, MediaCols::default(), (0, 0), NO_NOTES, min, |v| v, |v| v * 150 / 100);
        assert_eq!(at(0)[1], 93);
        assert_eq!(at(80)[1], 93);
        assert_eq!(at(117)[1], 117);
        assert!(at(117)[0] <= at(0)[0]);
    }

    #[test]
    fn standard_layout_leaves_blank_space() {
        // 100%、1280×720 視窗的清單寬度：所在位置欄窄一點，右邊留約 1/6 的空白
        assert_eq!(widths(945, true, 100), [292, 78, 118, 140, 160]);
        // 一般資料夾不顯示所在位置（每一列都一樣），空出來的給名稱欄
        let w = widths(945, false, 100);
        assert_eq!(w[4], 0);
        assert!(w[0] > 292, "{w:?}");
        assert_eq!(widths(700, false, 100), [248, 78, 118, 140, 0]);
        for avail in (300..3000).step_by(61) {
            assert_eq!(widths(avail, false, 100)[4], 0, "{avail}");
        }
        // 夠寬時右邊一定留下至少 1/6 的空白，可以點空白處取消選取、框選
        for pct in [100, 115, 130, 150] {
            for avail in (800..2400).step_by(53) {
                for search in [false, true] {
                    let w = widths(avail, search, pct);
                    let blank = avail - w.iter().sum::<i32>();
                    assert!(blank >= avail / 6, "{avail} {search} {pct} {w:?} blank {blank}");
                }
            }
        }
    }

    #[test]
    fn name_column_has_priority_when_text_is_large() {
        // 150% 搜尋：類型欄讓位給所在位置，名稱欄不會被擠到只剩幾個字
        let [name, _, kind, _, location] = widths(945, true, 150);
        assert!(name >= 270, "{name}");
        assert_eq!(kind, 0);
        assert!(location >= LOCATION_MIN * 150 / 100, "{location}");
        // 150% 一般資料夾：保留類型欄
        let [name, _, kind, _, location] = widths(945, false, 150);
        assert!(name >= 270 && kind > 0 && location == 0, "{name} {kind} {location}");
    }

    #[test]
    fn narrow_pane_drops_type_before_squeezing_name() {
        // 雙欄時每欄約 460 像素
        let [name, _, kind, _, _] = widths(460, false, 100);
        assert_eq!(kind, 0);
        assert!(name >= 180, "{name}");
        for pct in [100, 115, 130, 150] {
            for avail in (200..2000).step_by(37) {
                for search in [false, true] {
                    let w = widths(avail, search, pct);
                    let used: i32 = w.iter().sum::<i32>() + 32;
                    // 有放類型或所在位置時，名稱欄一定至少有 NAME_MIN
                    if w[2] > 0 || w[4] > 0 {
                        assert!(w[0] >= NAME_MIN * pct / 100, "{avail} {search} {pct} {w:?}");
                        assert!(used <= avail, "{avail} {search} {pct} {w:?}");
                    }
                }
            }
        }
    }

    /// 不顯示備註時各欄的寬度
    fn widths_of(avail: i32) -> [i32; 11] {
        column_widths(avail, false, MediaCols::default(), (0, 0), NO_NOTES, 0, |v| v, |v| v)
    }

    #[test]
    fn notes_column_gets_the_spare_room() {
        let at = |avail, search, pct| column_widths(avail, search, MediaCols::default(), (0, 0), &[], 0, |v| v, |v| v * pct / 100);
        // 1280×720 視窗：名稱少一點，備註放在修改日期後面
        let w = at(945, false, 100);
        assert_eq!(w, [280, 78, 118, 140, 0, 0, 0, 0, 0, 235, 0]);
        // 搜尋結果：所在位置照樣有
        let w = at(945, true, 100);
        assert!(w[9] >= NOTE_SMALL && w[10] >= LOCATION_MIN, "{w:?}");
        // 雙欄（約 460、480）：日期照樣完整，大小欄改窄、名稱欄讓一點
        for avail in [460, 480] {
            let w = at(avail, false, 100);
            assert!(w[0] >= NAME_MIN_NOTED && w[9] >= NOTE_SMALL && w[1] == 62 && w[3] == 140, "{avail} {w:?}");
        }
        // 放不下備註時不要白白把名稱、大小欄弄窄
        assert_eq!(at(430, false, 100), widths_of(430));
        for pct in [100, 115, 130, 150] {
            for avail in (200..2400).step_by(29) {
                for search in [false, true] {
                    let w = at(avail, search, pct);
                    if w[9] > 0 {
                        assert!(w[9] >= NOTE_SMALL * pct / 100, "{avail} {search} {pct} {w:?}");
                        assert!(w[0] >= NAME_MIN_NOTED * pct / 100, "{avail} {search} {pct} {w:?}");
                        assert!(w.iter().sum::<i32>() + 32 <= avail, "{avail} {search} {pct} {w:?}");
                    }
                    // 清單夠寬時日期不因為備註而變窄
                    if avail >= 430 * pct / 100 {
                        assert_eq!(w[3], 140 * pct / 100, "{avail} {search} {pct} {w:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn long_names_widen_the_name_column() {
        let wide = |avail, note: bool, want, note_min| {
            let hidden: &[usize] = if note { &[] } else { NO_NOTES };
            let before = column_widths(avail, false, MediaCols::default(), (0, 0), hidden, 0, |v| v, |v| v);
            let mut w = before;
            widen_name(&mut w, want, avail, note_min, RIGHT_BLANK);
            assert_eq!((w[1], w[2], w[3]), (before[1], before[2], before[3]));
            assert!(w[0] >= before[0]);
            (w, before)
        };
        // 名稱不長：和原本一樣
        let (w, before) = wide(945, true, 200, NOTE_SMALL);
        assert_eq!(w, before);
        // 沒有備註：備註欄讓到最窄；有備註的留 NOTE_RESERVE
        assert_eq!(wide(945, true, 900, NOTE_SMALL).0[..1], [445]);
        assert_eq!(wide(945, true, 900, NOTE_RESERVE).0[NOTE_COL], NOTE_RESERVE);
        // 夠用就停，不會無謂加寬
        assert_eq!(wide(945, true, 350, NOTE_SMALL).0[0], 350);
        for avail in (200..3000).step_by(37) {
            for note in [false, true] {
                let (w, before) = wide(avail, note, 5000, NOTE_SMALL);
                let blank = avail - w.iter().sum::<i32>();
                // 右邊的空白照樣留著（本來就不夠的不會更少）
                assert!(blank >= (avail / 10).min(avail - before.iter().sum::<i32>()), "{avail} {w:?}");
            }
        }
    }

    #[test]
    fn hidden_columns_take_no_room() {
        let hidden = [sorting::COL_SIZE, sorting::COL_TYPE, sorting::COL_MODIFIED, sorting::COL_LOCATION, sorting::COL_TAKEN];
        let all = MediaCols { taken: true, dims: true, duration: true };
        for search in [false, true] {
            let w = column_widths(945, search, all, (0, 0), &hidden, 90, |v| v, |v| v);
            assert_eq!([w[1], w[2], w[3], w[4], w[10]], [0; 5], "{w:?}");
            assert!(w[0] > 0 && w[5] > 0 && w[6] > 0 && w[9] > 0, "{w:?}");
        }
    }

    #[test]
    fn status_and_due_are_dropped_last() {
        let all = MediaCols { taken: true, dims: true, duration: true };
        let at = |avail, search, pct: i32, media| column_widths(avail, search, media, (80 * pct / 100, 96 * pct / 100), &[], 0, |v| v, |v| v * pct / 100);
        // 1280×720 視窗：兩欄都有，名稱欄照樣夠寬
        let w = at(945, false, 100, MediaCols::default());
        assert!(w[7] == 80 && w[8] == 96 && w[0] >= NAME_MIN, "{w:?}");
        // 雙欄（約 460）：到期先收掉，狀態留著，沒有其他可有可無的欄位
        let w = at(460, false, 100, MediaCols::default());
        assert!(w[7] == 80 && w[2] == 0 && w[9] == 0, "{w:?}");
        for pct in [100, 115, 130, 150] {
            for avail in (200..2400).step_by(31) {
                for search in [false, true] {
                    let w = at(avail, search, pct, all);
                    let (status, due) = (w[7], w[8]);
                    // 到期只在狀態也放得下時出現
                    assert!(due == 0 || status > 0, "{avail} {search} {pct} {w:?}");
                    // 到期、狀態收掉之前，類型、屬性欄、備註、所在位置都先收掉了
                    if due == 0 || status == 0 {
                        assert_eq!([w[2], w[4], w[5], w[6], w[9], w[10]], [0; 6], "{avail} {search} {pct} {w:?}");
                    }
                    // 不會超出清單
                    if status > 0 {
                        assert!(w.iter().sum::<i32>() + 32 <= avail, "{avail} {search} {pct} {w:?}");
                        let floor = if due > 0 { NAME_MIN_NOTED } else { NAME_MIN_MARKED };
                        assert!(w[0] >= floor * pct / 100, "{avail} {search} {pct} {w:?}");
                        assert_eq!(status, 80 * pct / 100);
                    }
                }
            }
        }
        // 設定裡關掉的欄位不留位置
        let w = column_widths(945, false, MediaCols::default(), (80, 96), &[sorting::COL_DUE], 0, |v| v, |v| v);
        assert!(w[7] == 80 && w[8] == 0, "{w:?}");
        // 沒有狀態的清單和原本一樣
        assert_eq!(column_widths(945, true, all, (0, 0), &[], 0, |v| v, |v| v), column_widths(945, true, all, (80, 96), &[sorting::COL_STATUS, sorting::COL_DUE], 0, |v| v, |v| v));
    }
}
