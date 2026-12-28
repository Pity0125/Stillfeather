//! 「檔案正在使用中」的對話方塊（列出開著檔案的程式、勾選要結束的、略過、重試），兩個地方用：
//!
//! 1. Stillfeather 自己的刪除、搬移、改名（App::resolve_in_use，app/fileactions.rs）：開始之前先檢查。
//! 2. 桌面與檔案總管（Windows 自己的檔案作業）：背景程序（`--win-e`，見 wine.rs）用 WinEvent 看到檔案總管跳出
//!    「檔案使用中」「資料夾使用中」時，啟動 `Stillfeather.exe --in-use=<那個視窗>`（[`run_helper`]）：
//!    用無障礙介面（msaa.rs）讀出檔名、在桌面找到那個檔案，查出是哪些程式（locks.rs），
//!    把 Stillfeather 的對話方塊蓋在檔案總管的對話方塊上；選了什麼就替使用者按檔案總管的「重試」「略過」「取消」。
//!    檔案總管的對話方塊一直都在（不隱藏、不停用），Stillfeather 這邊出了任何問題，照樣可以用它；
//!    它自己關掉了（例如程式關檔後自動重試成功），Stillfeather 的也跟著關。找不到檔案、查不到程式時什麼都不做。
//!    設定的「Windows 整合」可以關掉（登錄的 `ExplorerInUse`，見 shellreg::in_use_choice）。

use super::dialog::{self, Button, Field, FieldValue, Icon};
use super::locks::{self, Kind, Locker};
use super::msaa;
use super::sys::*;
use super::util::*;
use feather_core::paths;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const SWITCH: i32 = 1;
const END: i32 = 2;
const SKIP: i32 = 3;
const SKIP_ALL: i32 = 4;
const RETRY: i32 = 5;
const CANCEL: i32 = 6;
/// 對話方塊最多列幾個程式（其他的寫在下面）
const LIST: usize = 8;

/// 要問的內容
pub struct Ask<'a> {
    pub files: &'a [String],
    /// 資料夾太大，沒有檢查完
    pub partial: bool,
    pub lockers: &'a [Locker],
    /// 有「略過」按鈕；內文的說明
    pub skip: Option<String>,
    /// 另有「全部略過」按鈕
    pub skip_all: bool,
    /// 上一次勾選的程式（重試、結束之後再問時保留）
    pub ticked: &'a [String],
    /// 擁有者是別的程式的視窗（檔案總管的對話方塊）：不停用它
    pub foreign_owner: bool,
}

/// 使用者的選擇
pub enum Answer {
    /// 切換到那個程式（主視窗、名稱）
    Switch(HWND, String),
    /// 結束勾選的程式（已經確認過、也請它們結束了；全部都結束了是 true）
    Ended(bool),
    /// 按了「結束勾選的程式」但沒有勾選、或確認時取消：再問一次
    Again,
    Skip,
    SkipAll,
    Retry,
    Cancel,
}

fn label(l: &Locker) -> String {
    let mut text = l.name.clone();
    if l.count > 1 {
        text += &trf!("（{} 個）", " ({})", "（{}）", l.count);
    }
    let note = match l.kind {
        _ if l.ours => Some(tr!("Stillfeather 自己", "Stillfeather itself", "Stillfeather自体")),
        Kind::Service => Some(tr!("Windows 服務，不能從這裡結束", "Windows service; can't be closed here", "Windowsサービスのため、ここでは終了できません")),
        Kind::Explorer => Some(tr!("Windows 檔案總管，不能從這裡結束", "File Explorer; can't be closed here", "エクスプローラー。ここでは閉じられません")),
        Kind::Critical => Some(tr!("系統程序，不能結束", "system process; can't be closed", "システムプロセスのため終了できません")),
        Kind::Console => Some(tr!("命令列視窗", "console window", "コンソールウィンドウ")),
        Kind::App | Kind::Other => None,
    };
    if let Some(n) = note {
        text += &trf!(" · {}", " · {}", " · {}", n);
    }
    text
}

/// 顯示對話方塊。第二個值是這次勾選的程式名稱（下一次再問時傳回 `ticked`）。
pub fn ask(owner: HWND, a: &Ask) -> (Answer, Vec<String>) {
    let heading = if a.files.len() == 1 && !a.partial {
        trf!("「{}」正在被其他程式使用", "“{}” is open in another program", "「{}」は別のプログラムで開かれています", paths::file_name(&a.files[0]))
    } else {
        trf!("{} 個檔案正在被其他程式使用", "{} files are open in another program", "{} 個のファイルが別のプログラムで開かれています", if a.partial { format!("{}+", a.files.len()) } else { a.files.len().to_string() })
    };
    let shown: Vec<&Locker> = a.lockers.iter().take(LIST).collect();
    let endable = shown.iter().filter(|l| l.can_end()).count();
    // 只有一個可以結束的程式時預設勾選；好幾個時照上一次的勾選（一開始都不勾，免得一次關掉不相干的程式）
    let fields: Vec<Field> = shown
        .iter()
        .map(|l| Field::Check { label: label(l), checked: l.can_end() && (endable == 1 || a.ticked.contains(&l.name)), enabled: l.can_end() })
        .collect();
    let names: Vec<&str> = a.files.iter().take(3).map(|f| paths::file_name(f)).collect();
    let more = if a.files.len() > 3 { trf!(" 等 {} 個", " and {} more", " ほか{}件", a.files.len() - 3) } else { String::new() };
    let mut footnote = trf!("被佔用的檔案：{}{more}", "Files in use: {}{more}", "使用中のファイル: {}{more}", names.join(tr!("、", ", ", "、")));
    if a.lockers.len() > LIST {
        footnote += &trf!("\n還有 {} 個程式沒有列出。", "\n{} more programs aren't listed.", "\n他に{}個のプログラムが表示されていません。", a.lockers.len() - LIST);
    }
    let mut body = tr!("勾選要結束的程式，或在程式裡關閉檔案後按「重試」。", "Tick the programs to close, or close the files in them and then choose Try again.", "閉じるプログラムにチェックを入れるか、プログラムでファイルを閉じてから「再試行」を選んでください。").to_string();
    if let Some(note) = &a.skip {
        body += note;
    }
    let mut buttons = Vec::new();
    let single = (a.lockers.len() == 1).then(|| &a.lockers[0]);
    if let Some(l) = single.filter(|l| l.window != 0) {
        buttons.push(Button::normal(SWITCH, &trf!("切換到「{}」", "Switch to “{}”", "「{}」に切り替える", l.name)));
    }
    if endable > 0 {
        buttons.push(Button::normal(END, tr!("結束勾選的程式", "Close ticked programs", "チェックしたプログラムを終了")));
    }
    if a.skip.is_some() {
        buttons.push(Button::normal(SKIP, tr!("略過", "Skip", "スキップ")));
    }
    if a.skip_all {
        buttons.push(Button::normal(SKIP_ALL, tr!("全部略過", "Skip all", "すべてスキップ")));
    }
    buttons.push(Button::primary(RETRY, tr!("重試", "Try again", "再試行")));
    buttons.push(Button::normal(CANCEL, tr!("取消", "Cancel", "キャンセル")));
    let mut spec = dialog::Spec::new(Icon::Warning, &heading).body(&body).fields(fields).footnote(&footnote).buttons(buttons, CANCEL).focus(RETRY).width(480);
    if a.foreign_owner {
        spec = spec.keep_owner_enabled();
    }
    let (choice, values) = spec.show_form(owner);
    let checked: Vec<&Locker> = shown.iter().zip(&values).filter(|(l, v)| l.can_end() && matches!(v, FieldValue::Check(true))).map(|(l, _)| *l).collect();
    let ticked: Vec<String> = checked.iter().map(|l| l.name.clone()).collect();
    let answer = match choice {
        SWITCH => match single {
            Some(l) => Answer::Switch(l.window, l.name.clone()),
            None => Answer::Cancel,
        },
        END => {
            if checked.is_empty() {
                // 沒勾選任何程式：再問一次
                return (Answer::Again, ticked);
            }
            let list: Vec<&str> = checked.iter().map(|l| l.name.as_str()).collect();
            let ok = dialog::confirm_danger(
                owner,
                &trf!("要結束「{}」嗎？", "Close “{}”?", "「{}」を終了しますか？", list.join(tr!("」「", "”, “", "」、「"))),
                tr!("會請程式自己關閉，就像登出時一樣。還沒儲存的內容，程式可能會先問你要不要儲存；不回應的程式不會被強制結束。", "Each program is asked to close, as when you sign out. A program may ask whether to save unsaved work first; programs that don't respond aren't forced to close.", "サインアウト時と同様に、各プログラムに終了が求められます。未保存の作業がある場合、プログラムが保存するかどうかを確認することがあります。応答しないプログラムは強制終了されません。"),
                tr!("結束程式", "Close programs", "プログラムを終了"),
            );
            if !ok {
                return (Answer::Again, ticked);
            }
            super::crashlog::crumb("使用中：結束勾選的程式");
            let wait = unsafe { SetCursor(LoadCursorW(0, IDC_WAIT_CURSOR as *const u16)) };
            let all = locks::shut_down(&checked);
            unsafe {
                SetCursor(wait);
            }
            return (Answer::Ended(all), Vec::new());
        }
        SKIP => Answer::Skip,
        SKIP_ALL => Answer::SkipAll,
        RETRY => Answer::Retry,
        _ => Answer::Cancel,
    };
    (answer, ticked)
}

const IDC_WAIT_CURSOR: usize = 32514;

// ---------------------------------------------------------------- 檔案總管的對話方塊（--in-use）

/// 這些字當成按鈕的名稱（檔案總管的按鈕名稱後面可能有「(R)」這類快速鍵）
fn named(item: &msaa::Item, words: &[&str]) -> bool {
    let n = item.name.to_lowercase();
    words.iter().any(|w| n.contains(&w.to_lowercase()))
}

/// 檔案總管的對話方塊裡寫的檔名：在桌面（自己的與「公用」的）找得到的那一個。路徑裡不能有冒號，
/// 「類型: …」「修改日期: …」這類文字自然不算
fn find_path(items: &[msaa::Item]) -> Option<String> {
    let folders: Vec<String> = [&super::fs::FOLDERID_DESKTOP, &super::fs::FOLDERID_PUBLIC_DESKTOP].into_iter().filter_map(super::fs::known_folder).collect();
    for item in items.iter().filter(|i| matches!(i.role, msaa::ROLE_STATICTEXT | msaa::ROLE_TEXT)) {
        let name = item.name.trim();
        if name.is_empty() || name.len() > 255 || !paths::valid_name(name) {
            continue;
        }
        for dir in &folders {
            let path = paths::join(dir, name);
            if std::fs::symlink_metadata(paths::to_long_path(&path)).is_ok() {
                return Some(path);
            }
        }
    }
    None
}

struct Found<'a> {
    retry: Option<&'a msaa::Item>,
    skip: Option<&'a msaa::Item>,
    cancel: Option<&'a msaa::Item>,
    all: Option<&'a msaa::Item>,
}

fn buttons(items: &[msaa::Item]) -> Found<'_> {
    let button = |words: &[&str]| items.iter().find(|i| i.role == msaa::ROLE_PUSHBUTTON && i.usable() && named(i, words));
    Found {
        // 繁體中文、简体中文與英文的 Windows
        retry: button(&["重試", "再試一次", "重试", "再试一次", "try again", "retry"]),
        skip: button(&["略過", "跳过", "skip"]),
        cancel: button(&["取消", "cancel"]),
        all: items.iter().find(|i| i.role == msaa::ROLE_CHECKBUTTON && i.usable()),
    }
}

/// 檔案總管的對話方塊關掉時，把 Stillfeather 這邊的對話方塊（這個執行緒的）也關掉
fn close_with(target: HWND, thread: u32, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if unsafe { IsWindow(target) } == 0 {
                unsafe extern "system" fn close(hwnd: HWND, _: LPARAM) -> BOOL {
                    let mut class = [0u16; 64];
                    let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
                    if String::from_utf16_lossy(&class[..n]) == dialog::CLASS {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    1
                }
                unsafe {
                    EnumThreadWindows(thread, close, 0);
                }
                return;
            }
        }
    });
}

/// `Stillfeather.exe --in-use=<視窗代碼>` 的進入點：在檔案總管的「檔案使用中」對話方塊上補充說明是哪個程式
pub fn run_helper(arg: &str) -> i32 {
    let Ok(target) = arg.trim().parse::<isize>() else { return 2 };
    unsafe {
        if IsWindow(target) == 0 {
            return 0;
        }
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    super::crashlog::install();
    super::crashlog::crumb("檔案總管的檔案使用中：補充說明");
    super::app::init_standalone_theme();
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    super::controls::register(hinst);
    super::dialog::register(hinst);
    super::anim::register(hinst);
    let thread = unsafe { GetCurrentThreadId() };
    let mut ticked: Vec<String> = Vec::new();
    // 同一個對話方塊最多處理幾輪（重試、略過後檔案總管換成下一個檔案）
    for _ in 0..50 {
        if unsafe { IsWindow(target) } == 0 {
            return 0;
        }
        let items = msaa::items(target);
        let Some(path) = find_path(&items) else {
            super::crashlog::crumb("檔案使用中：找不到檔案（不在桌面），交給檔案總管");
            return 0;
        };
        let (files, partial) = locks::locked_files(std::slice::from_ref(&path));
        if files.is_empty() {
            return 0;
        }
        let lockers = locks::lockers(&files);
        if lockers.is_empty() {
            return 0;
        }
        let found = buttons(&items);
        let skip_note = found.skip.map(|_| {
            if found.all.is_some() {
                tr!("「略過」跳過這個檔案，「全部略過」跳過所有被佔用的檔案，其他照常。", " Skip leaves this file alone; Skip all leaves every file in use alone; the rest are handled.", "「スキップ」を選ぶとこのファイルはそのままに、「すべてスキップ」を選ぶと使用中のすべてのファイルはそのままにして、残りを処理します。").to_string()
            } else {
                tr!("按「略過」就不處理這個檔案，其他照常。", " Skip leaves this file alone and handles the rest.", "「スキップ」を選ぶと、このファイルはそのままにして、残りを処理します。").to_string()
            }
        });
        let a = Ask { files: &files, partial, lockers: &lockers, skip: skip_note, skip_all: found.skip.is_some() && found.all.is_some(), ticked: &ticked, foreign_owner: true };
        let stop = Arc::new(AtomicBool::new(false));
        close_with(target, thread, stop.clone());
        let (answer, t) = ask(target, &a);
        stop.store(true, Ordering::Relaxed);
        if unsafe { IsWindow(target) } == 0 {
            return 0;
        }
        // 按下之前重新讀一次（使用者在對話方塊開著時，檔案總管的對話方塊可能換了內容）
        let items = msaa::items(target);
        let found = buttons(&items);
        let press = |item: Option<&msaa::Item>| item.is_some_and(|i| i.press());
        match answer {
            Answer::Switch(window, _) => {
                bring_to_front(window);
                return 0;
            }
            Answer::Again => {
                ticked = t;
                continue;
            }
            Answer::Ended(_) | Answer::Retry => {
                ticked = t;
                if !press(found.retry) {
                    return 0;
                }
            }
            Answer::Skip => {
                if !press(found.skip) {
                    return 0;
                }
            }
            Answer::SkipAll => {
                if let Some(all) = found.all.filter(|a| !a.checked()) {
                    all.press();
                }
                if !press(found.skip) {
                    return 0;
                }
            }
            Answer::Cancel => {
                if !press(found.cancel) {
                    unsafe {
                        PostMessageW(target, WM_CLOSE, 0, 0);
                    }
                }
                return 0;
            }
        }
        // 等檔案總管處理：對話方塊關掉了就結束；還在（還是被佔用，或換成下一個檔案）就再看一次
        std::thread::sleep(std::time::Duration::from_millis(900));
    }
    0
}

// ---------------------------------------------------------------- 背景程序：看檔案總管有沒有跳出「檔案使用中」

const EVENT_OBJECT_SHOW: u32 = 0x8002;
const WINEVENT_OUTOFCONTEXT: u32 = 0;
const WINEVENT_SKIPOWNPROCESS: u32 = 2;

type WinEventProc = unsafe extern "system" fn(isize, u32, HWND, i32, i32, u32, u32);

#[cfg_attr(windows, link(name = "user32", kind = "raw-dylib"))]
extern "system" {
    fn SetWinEventHook(min: u32, max: u32, module: HINSTANCE, proc_: WinEventProc, pid: u32, thread: u32, flags: u32) -> isize;
    fn UnhookWinEvent(hook: isize) -> BOOL;
    fn InternalGetWindowText(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
}

thread_local! {
    /// 已經在處理的對話方塊與處理它的程序
    static HELPERS: RefCell<Vec<(HWND, std::process::Child)>> = const { RefCell::new(Vec::new()) };
}

/// 開始看（背景程序的介面執行緒呼叫；回傳的代碼交給 [`stop_watch`]）。0 表示沒有成功
pub fn start_watch() -> isize {
    unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, 0, on_show, 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) }
}

pub fn stop_watch(hook: isize) {
    if hook != 0 {
        unsafe {
            UnhookWinEvent(hook);
        }
    }
}

fn is_explorer(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process == 0 {
            return false;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        ok && paths::file_name(&String::from_utf16_lossy(&buf[..len as usize])).eq_ignore_ascii_case("explorer.exe")
    }
}

unsafe extern "system" fn on_show(_hook: isize, _event: u32, hwnd: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
    // 只看最上層的視窗本身（系統裡每個物件出現都會通知，這裡要很快）
    if hwnd == 0 || object != 0 || child != 0 || GetAncestor(hwnd, GA_ROOT) != hwnd {
        return;
    }
    // 不送訊息給那個視窗（它所在的程式忙碌時也不會卡住）
    let mut buf = [0u16; 64];
    let n = InternalGetWindowText(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    if !feather_core::wine::is_in_use_title(&String::from_utf16_lossy(&buf[..n])) || !is_explorer(hwnd) {
        return;
    }
    HELPERS.with(|h| {
        let mut h = h.borrow_mut();
        h.retain_mut(|(w, c)| IsWindow(*w) != 0 && matches!(c.try_wait(), Ok(None)));
        if h.iter().any(|(w, _)| *w == hwnd) {
            return;
        }
        let Some(exe) = current_exe_path() else { return };
        let arg = format!("{}{}", feather_core::wine::IN_USE_ARG, hwnd);
        let child = std::process::Command::new(exe).arg(arg).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        if let Ok(c) = child {
            // 讓它的對話方塊可以跳到前面（檔案總管的對話方塊在前景）
            AllowSetForegroundWindow(c.id());
            h.push((hwnd, c));
        }
    });
}
