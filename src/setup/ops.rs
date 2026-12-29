//! 安裝與解除安裝的實際步驟（不含畫面）：寫入檔案、捷徑、登錄、預設檔案總管、關閉執行中的 Stillfeather，
//! 以及需要時以系統管理員身分重新執行自己。畫面（ui.rs）與靜默模式都呼叫這裡。

use super::ffi::*;
use super::shellreg;
use super::sys::*;
use super::{PAYLOAD, PICKER_PAYLOAD, VERSION};
use feather_core::install::{self, SetupArgs};
use feather_core::paths;
use std::ffi::c_void;
use std::time::{Duration, Instant};

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// 進度回報：(百分比, 說明)
pub type Progress<'a> = &'a mut dyn FnMut(u32, &str);

pub struct InstallOptions {
    pub dir: String,
    /// 設為預設檔案總管（並記下選擇）；None：維持原狀（更新時）
    pub default_fm: Option<bool>,
    /// 其他程式開啟或儲存檔案時也用 Stillfeather；None：維持使用者原本的選擇（沒選過就是開啟，Stillfeather 啟動時處理）
    pub picker: Option<bool>,
    /// 捷徑：Some(true) 建立、Some(false) 拿掉、None 維持原狀（更新時）
    pub desktop: Option<bool>,
    pub start_menu: Option<bool>,
}

pub fn own_exe() -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let n = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
}

fn known_folder(id: &GUID) -> Option<String> {
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        if SHGetKnownFolderPath(id, 0, 0, &mut p) != 0 || p.is_null() {
            return None;
        }
        let s = from_wide_ptr(p);
        CoTaskMemFree(p.cast());
        Some(s)
    }
}

pub fn local_app_data() -> Option<String> {
    known_folder(&FOLDERID_LOCAL_APP_DATA).or_else(|| std::env::var("LOCALAPPDATA").ok())
}

/// 登記過的安裝位置
fn registered_dir() -> Option<String> {
    shellreg::read_string(install::APP_KEY, "InstallDir").filter(|d| !d.trim().is_empty())
}

/// 預設安裝位置：之前裝過就用原本的位置，否則 C:\Program Files\Stillfeather
pub fn default_install_dir() -> String {
    registered_dir().unwrap_or_else(program_files_install_dir)
}

fn program_files_dirs() -> Vec<String> {
    let env = |name: &str| std::env::var(name).ok();
    let main = known_folder(&FOLDERID_PROGRAM_FILES).or_else(|| env("ProgramFiles")).unwrap_or_else(|| r"C:\Program Files".into());
    let x86 = known_folder(&FOLDERID_PROGRAM_FILES_X86).or_else(|| env("ProgramFiles(x86)"));
    std::iter::once(main).chain(x86).collect()
}

/// C:\Program Files\Stillfeather
pub fn program_files_install_dir() -> String {
    install::default_install_dir(&program_files_dirs()[0])
}

/// 裝在 `dir` 的 Stillfeather 要不要先問使用者搬到 Program Files：真的是安裝好的一份、不在 Program Files 裡。
/// `ask_again`：使用者自己執行安裝程式時，之前選過「留在原位置」也再問（可以反悔）；更新時不再問。
pub fn move_offer(dir: &str, ask_again: bool) -> bool {
    let installed = [install::EXE_NAME, install::UNINSTALLER_NAME].iter().all(|n| std::path::Path::new(&paths::join(dir, n)).is_file());
    installed && install::outside_program_files(dir, &program_files_dirs()) && (ask_again || shellreg::read_string(install::APP_KEY, install::KEEP_DIR_VALUE).as_deref() != Some("1"))
}

/// 原本裝在別處、這次要裝進 Program Files（或反過來留在原處時給畫面預填）：目前安裝的位置
pub fn installed_at() -> Option<String> {
    registered_dir().filter(|d| std::path::Path::new(&paths::join(d, install::EXE_NAME)).is_file())
}

/// 使用者選了留在原位置：之後更新不再問
pub fn keep_current_dir() {
    let _ = shellreg::set_string(install::APP_KEY, install::KEEP_DIR_VALUE, "1");
}

/// 這次是把裝在 Program Files 外面的 Stillfeather 搬進去：回傳原本的位置
fn moving_from(dir: &str) -> Option<String> {
    let old = installed_at()?;
    let program_files = program_files_dirs();
    (!install::same_path(&old, dir) && install::outside_program_files(&old, &program_files) && !install::outside_program_files(dir, &program_files)).then_some(old)
}

/// 不能安裝進去的資料夾
pub fn protected_dirs() -> Vec<String> {
    let windows = std::env::var("SystemRoot").or_else(|_| std::env::var("windir")).unwrap_or_else(|_| r"C:\Windows".into());
    vec![windows]
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevated = 0u32;
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TOKEN_ELEVATION_CLASS, (&mut elevated as *mut u32).cast(), 4, &mut len);
        CloseHandle(token);
        ok != 0 && elevated != 0
    }
}

pub enum Access {
    Ok,
    NeedsAdmin,
    Failed(String),
}

/// 能不能在這個資料夾寫入（不存在就建立）。沒有權限時回傳 NeedsAdmin。
pub fn check_writable(dir: &str) -> Access {
    if let Err(e) = std::fs::create_dir_all(dir) {
        return match e.kind() {
            std::io::ErrorKind::PermissionDenied => Access::NeedsAdmin,
            _ => Access::Failed(trf!("無法建立安裝資料夾：{e}", "Couldn't create the install folder: {e}", "インストールフォルダーを作成できませんでした：{e}")),
        };
    }
    let probe = paths::join(dir, &format!(".stillfeather-write-test-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            Access::Ok
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Access::NeedsAdmin,
        Err(e) => Access::Failed(trf!("無法寫入安裝資料夾：{e}", "Couldn't write to the install folder: {e}", "インストールフォルダーに書き込めませんでした：{e}")),
    }
}

// ---------------------------------------------------------------- 執行中的 Stillfeather

/// Stillfeather 的主視窗（與主程式 instance.rs 的類別名稱相同）
fn main_window() -> HWND {
    let class = w(&format!("FeatherFiles.Rust.Main.{}", shellreg::user_tag()));
    unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) }
}

pub fn app_running() -> bool {
    main_window() != 0
}

/// 使用者之前對「其他程式開啟或儲存檔案時也用 Stillfeather」的選擇（沒選過是關閉）：安裝畫面的勾選框照它顯示
pub fn picker_choice() -> bool {
    shellreg::picker_choice()
}

/// 請執行中的 Stillfeather 關閉，等它結束（最多 15 秒）。
pub fn close_app() -> Result<(), String> {
    let hwnd = main_window();
    if hwnd == 0 {
        return Ok(());
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    let process = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if process != 0 && unsafe { WaitForSingleObject(process, 100) } == WAIT_OBJECT_0 {
            unsafe {
                CloseHandle(process);
            }
            return Ok(());
        }
        if process == 0 {
            std::thread::sleep(Duration::from_millis(100));
            if main_window() == 0 {
                std::thread::sleep(Duration::from_millis(500));
                return Ok(());
            }
        }
    }
    if process != 0 {
        unsafe {
            CloseHandle(process);
        }
    }
    Err(tr!("Stillfeather 沒有關閉（可能正在詢問要不要中斷檔案作業）。請先關閉 Stillfeather 再試一次。", "Stillfeather didn't close (it may be asking whether to stop a file operation). Close Stillfeather and try again.", "Stillfeatherが終了しませんでした（ファイル操作を中止するかどうか確認している可能性があります）。Stillfeatherを閉じて、もう一度お試しください。").into())
}

// ---------------------------------------------------------------- 檔案

/// 先寫成 .new 再改名取代，寫到一半失敗也不會留下壞掉的 exe。
fn write_file_atomic(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{path}.new");
    std::fs::write(&tmp, data).map_err(|e| trf!("無法寫入 {path}：{e}", "Couldn't write {path}: {e}", "{path}に書き込めませんでした：{e}"))?;
    replace_file(&tmp, path)
}

fn replace_file(from: &str, to: &str) -> Result<(), String> {
    let (f, t) = (w(from), w(to));
    if unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } != 0 {
        return Ok(());
    }
    let code = unsafe { GetLastError() };
    let _ = std::fs::remove_file(from);
    Err(if code == 5 || code == ERROR_SHARING_VIOLATION {
        trf!("{to} 正在使用中。", "{to} is in use.", "{to} は使用中です。")
    } else {
        trf!("無法寫入 {to}（錯誤 {code}）。", "Couldn't write {to} (error {code}).", "{to}に書き込めませんでした（エラー {code}）。")
    })
}

/// 舊的 exe 還在執行（例如其他程式裡開著的 Stillfeather 選擇器，或剛關閉還沒完全結束的 Stillfeather）：
/// Windows 允許改名執行中的 exe，所以先改名讓出位置（和取代元件的作法相同），再寫入新的。寫入失敗時改回原本的名稱。
fn replace_in_use_exe(exe: &str, data: &[u8]) -> Result<(), String> {
    let old = paths::join(&paths::parent(exe).unwrap_or_default(), &install::old_exe_name(now_ms()));
    let (e, o) = (w(exe), w(&old));
    if unsafe { MoveFileExW(e.as_ptr(), o.as_ptr(), 0) } == 0 {
        return Err(trf!("{exe} 正在使用中。", "{exe} is in use.", "{exe} は使用中です。"));
    }
    write_file_atomic(exe, data).inspect_err(|_| unsafe {
        MoveFileExW(o.as_ptr(), e.as_ptr(), 0);
    })
}

/// 刪掉之前改名讓位的舊 exe（還在執行的刪不掉，下次再試）
fn remove_old_exes(dir: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if install::is_old_exe_name(&e.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// 刪不掉（還在執行）的檔案：移到暫存資料夾（Windows 允許改名執行中的檔案），安裝資料夾才刪得乾淨；
/// 那些程序結束後由系統的磁碟清理處理。暫存資料夾在另一個磁碟時移不過去，就留在原地。
fn delete_or_move_to_temp(path: &str) -> bool {
    if delete_file(path) {
        return true;
    }
    let target = std::env::temp_dir().join(format!("Stillfeather-old-{}-{}", now_ms(), paths::file_name(path)));
    std::fs::rename(path, target).is_ok()
}

fn delete_file(path: &str) -> bool {
    let p = w(path);
    let deleted = unsafe { DeleteFileW(p.as_ptr()) } != 0;
    deleted || !std::path::Path::new(path).exists()
}

/// 建立捷徑（.lnk）
fn create_shortcut(lnk: &str, target: &str, dir: &str) -> Result<(), String> {
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut link);
        if hr < 0 || link.is_null() {
            return Err(trf!("無法建立捷徑（0x{:08X}）。", "Couldn't create the shortcut (0x{:08X}).", "ショートカットを作成できませんでした（0x{:08X}）。", hr as u32));
        }
        let v = vtbl::<IShellLinkWVtbl>(link);
        let (t, d, desc) = (w(target), w(dir), w(tr!("Stillfeather 檔案管理", "Stillfeather file manager", "Stillfeatherファイルマネージャー")));
        (v.SetPath)(link, t.as_ptr());
        (v.SetWorkingDirectory)(link, d.as_ptr());
        (v.SetDescription)(link, desc.as_ptr());
        (v.SetIconLocation)(link, t.as_ptr(), 0);
        let mut file: *mut c_void = std::ptr::null_mut();
        let hr = (v.base.QueryInterface)(link, &IID_IPERSIST_FILE, &mut file);
        let result = if hr >= 0 && !file.is_null() {
            let l = w(lnk);
            let hr = (vtbl::<IPersistFileVtbl>(file).Save)(file, l.as_ptr(), 1);
            release(file);
            if hr >= 0 {
                Ok(())
            } else {
                Err(trf!("無法儲存捷徑 {lnk}（0x{:08X}）。", "Couldn't save the shortcut {lnk} (0x{:08X}).", "ショートカット {lnk} を保存できませんでした（0x{:08X}）。", hr as u32))
            }
        } else {
            Err(tr!("無法儲存捷徑。", "Couldn't save the shortcut.", "ショートカットを保存できませんでした。").into())
        };
        release(link);
        result
    }
}

fn shortcut_paths() -> (Option<String>, Option<String>) {
    let name = format!("{}.lnk", install::APP_NAME);
    (known_folder(&FOLDERID_PROGRAMS).map(|d| paths::join(&d, &name)), known_folder(&FOLDERID_DESKTOP).map(|d| paths::join(&d, &name)))
}

fn today() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut t);
    }
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}

// ---------------------------------------------------------------- 安裝

/// 寫入程式檔案（呼叫前已確認資料夾可以寫入）。裝到需要權限的位置時只有這一步以系統管理員身分執行。
fn write_files(dir: &str, progress: Progress) -> Result<(), String> {
    let exe = paths::join(dir, install::EXE_NAME);
    progress(5, tr!("準備安裝資料夾…", "Preparing the install folder…", "インストールフォルダーを準備しています…"));
    std::fs::create_dir_all(dir).map_err(|e| trf!("無法建立安裝資料夾：{e}", "Couldn't create the install folder: {e}", "インストールフォルダーを作成できませんでした：{e}"))?;

    progress(15, tr!("寫入 Stillfeather…", "Writing Stillfeather…", "Stillfeatherを書き込んでいます…"));
    // 背景攔截 Win+E 執行中會鎖住 exe：先請它結束（裝好後再啟動，見 start_win_e）
    shellreg::stop_win_e(5000);
    // 上次更新改名讓位、現在已經結束的舊 exe
    remove_old_exes(dir);
    if write_file_atomic(&exe, PAYLOAD).is_err() {
        // 正在執行的舊版鎖住了 exe：請它關閉後再寫一次
        if app_running() {
            progress(20, tr!("正在關閉執行中的 Stillfeather…", "Closing the running Stillfeather…", "実行中のStillfeatherを閉じています…"));
            close_app()?;
        }
        // 剛關閉的 Stillfeather（例如更新提醒啟動了這個安裝程式後自己關閉）可能還沒完全結束，exe 仍被占用：稍等再試
        let written = (0..8).any(|_| {
            std::thread::sleep(Duration::from_millis(250));
            write_file_atomic(&exe, PAYLOAD).is_ok()
        });
        // 還是被占用（例如其他程式裡還開著 Stillfeather 的選擇器）：舊的改名讓位，新的照樣裝上
        if !written {
            replace_in_use_exe(&exe, PAYLOAD)?;
        }
    }

    // 「其他程式開啟或儲存檔案時也用 Stillfeather」的取代元件：放在 exe 旁邊。登記的是 Stillfeather 複製到
    // %LOCALAPPDATA% 的那一份（其他程式載入的是它），所以這裡的一份不會被占用，可以直接取代。
    if !PICKER_PAYLOAD.is_empty() {
        progress(32, tr!("寫入開啟檔案視窗元件…", "Writing the file dialog component…", "ファイルダイアログコンポーネントを書き込んでいます…"));
        write_file_atomic(&paths::join(dir, feather_core::picker::DLL_NAME), PICKER_PAYLOAD)?;
    }

    progress(40, tr!("寫入解除安裝程式…", "Writing the uninstaller…", "アンインストーラーを書き込んでいます…"));
    let me = own_exe().ok_or(tr!("找不到安裝程式本身的位置。", "Can't find where the installer itself is.", "インストーラー自体の場所が見つかりません。"))?;
    let uninstaller = paths::join(dir, install::UNINSTALLER_NAME);
    if !install::same_path(&me, &uninstaller) {
        let tmp = format!("{uninstaller}.new");
        let (f, t) = (w(&me), w(&tmp));
        if unsafe { CopyFileW(f.as_ptr(), t.as_ptr(), 0) } == 0 {
            return Err(trf!("無法寫入解除安裝程式（錯誤 {}）。", "Couldn't write the uninstaller (error {}).", "アンインストーラーを書き込めませんでした（エラー {}）。", unsafe { GetLastError() }));
        }
        replace_file(&tmp, &uninstaller)?;
    }
    Ok(())
}

/// 寫入目前使用者的登錄、捷徑與 Windows 整合（不需要系統管理員權限）。
fn register(opts: &InstallOptions, progress: Progress) -> Result<(), String> {
    let dir = &opts.dir;
    let exe = paths::join(dir, install::EXE_NAME);
    let me = own_exe().ok_or(tr!("找不到安裝程式本身的位置。", "Can't find where the installer itself is.", "インストーラー自体の場所が見つかりません。"))?;
    progress(55, tr!("登記到「已安裝的應用程式」…", "Registering in “Installed apps”…", "「インストールされているアプリ」に登録しています…"));
    let size_kb = ((PAYLOAD.len() + PICKER_PAYLOAD.len() + std::fs::metadata(&me).map(|m| m.len() as usize).unwrap_or(0)) / 1024) as u32;
    let entry = install::uninstall_entry(dir, VERSION, size_kb, &today());
    for (name, data) in &entry.strings {
        shellreg::set_string(install::UNINSTALL_KEY, name, data)?;
    }
    for (name, data) in &entry.dwords {
        shellreg::set_dword(install::UNINSTALL_KEY, name, *data)?;
    }
    shellreg::set_string(install::APP_KEY, "InstallDir", dir)?;
    shellreg::set_string(install::APP_KEY, "Version", VERSION)?;

    progress(70, tr!("建立捷徑…", "Creating shortcuts…", "ショートカットを作成しています…"));
    let (start, desktop) = shortcut_paths();
    for (path, wanted) in [(start, opts.start_menu), (desktop, opts.desktop)] {
        let Some(path) = path else { continue };
        match wanted {
            Some(true) => create_shortcut(&path, &exe, dir)?,
            // 這次沒勾選：拿掉之前安裝留下的捷徑
            Some(false) => {
                delete_file(&path);
            }
            // 更新：使用者原本有的捷徑留著（指向同一個位置）
            None => {}
        }
    }

    progress(85, tr!("設定預設檔案總管…", "Setting the default file manager…", "既定のファイルマネージャーを設定中…"));
    match opts.default_fm {
        Some(true) => {
            shellreg::set_default_file_manager(&exe)?;
            let _ = shellreg::set_default_fm_choice(true);
        }
        Some(false) => {
            if shellreg::is_default_file_manager(&exe) {
                shellreg::restore_default_file_manager()?;
            }
            let _ = shellreg::set_default_fm_choice(false);
        }
        // 更新：維持原狀。舊版裝的沒有記下選擇（沒選過時 Stillfeather 啟動會設為預設）：
        // 照目前的狀態記下，使用者當初沒勾就不會被改掉
        None => {
            if shellreg::default_fm_choice().is_none() {
                let _ = shellreg::set_default_fm_choice(shellreg::default_fm_program().is_some());
            }
        }
    }

    // 選用的功能：失敗不影響安裝（Stillfeather 每次啟動會依使用者的選擇再處理一次）
    progress(92, tr!("設定開啟檔案視窗…", "Setting up the file dialogs…", "ファイルダイアログを設定中…"));
    match opts.picker {
        Some(true) => {
            let _ = shellreg::set_picker_choice(true);
            if !PICKER_PAYLOAD.is_empty() {
                if let Ok(dll) = shellreg::deploy_picker(&paths::join(dir, feather_core::picker::DLL_NAME)) {
                    // 另一個程式已經取代了這個視窗時不覆寫
                    let _ = shellreg::enable_picker(&dll, &exe);
                }
            }
        }
        Some(false) => {
            let _ = shellreg::set_picker_choice(false);
            let _ = shellreg::disable_picker();
        }
        None => {}
    }
    // 背景攔截 Win+E（新版 Windows 11 需要；選項預設開啟，只在預設檔案總管是 Stillfeather 時執行）：登入時啟動
    shellreg::sync_win_e_autorun();
    shellreg::notify_assoc_changed();
    progress(100, tr!("完成", "Done", "完了"));
    Ok(())
}

/// 背景攔截 Win+E：要的話（選項開著、預設檔案總管是 Stillfeather）而且還沒執行就啟動，不必等到下次登入。
/// 以系統管理員身分執行時不啟動：它要以一般權限執行（登入或開啟 Stillfeather 時會啟動）。
pub fn start_win_e() {
    if is_elevated() || shellreg::win_e_window() != 0 {
        return;
    }
    let Some(exe) = shellreg::win_e_hook_exe() else { return };
    let dir = paths::parent(&exe).unwrap_or_default();
    if let Some(p) = spawn(&exe, &[feather_core::wine::WIN_E_ARG.to_string()], &dir) {
        close(p);
    }
}

/// 搬到 Program Files 的結果
#[derive(Clone, Copy, Default)]
pub struct Moved {
    /// 原本開著的 Windows 整合（預設檔案總管、開啟／儲存視窗）關掉了
    pub turned_off: bool,
    /// 舊位置還有刪不掉的檔案
    pub leftover: bool,
}

/// 安裝。需要系統管理員權限的位置只把寫檔案交給提升權限的那一份；原本裝在 Program Files 外面、
/// 這次裝進去時一併搬家（回傳 Some）。
pub fn install_with_elevation(opts: &InstallOptions, elevated: bool, progress: Progress) -> Result<Option<Moved>, String> {
    let moved = match moving_from(&opts.dir) {
        Some(old) => Some(move_install(&old, opts, elevated, progress)?),
        None => {
            write_files_with_elevation(&opts.dir, elevated, progress)?;
            register(opts, progress)?;
            None
        }
    };
    start_win_e();
    Ok(moved)
}

fn write_files_with_elevation(dir: &str, elevated: bool, progress: Progress) -> Result<(), String> {
    match check_writable(dir) {
        Access::Ok => write_files(dir, progress),
        Access::Failed(e) => Err(e),
        Access::NeedsAdmin if elevated || is_elevated() => Err(tr!("沒有權限寫入這個資料夾。", "You don't have permission to write to this folder.", "このフォルダーに書き込む権限がありません。").into()),
        Access::NeedsAdmin => {
            progress(10, tr!("這個位置需要系統管理員權限，請在 Windows 的提示中允許…", "This location needs administrator permission. Allow it in the Windows prompt…", "この場所には管理者権限が必要です。Windowsの確認画面で許可してください…"));
            // 提升權限的那一份可能是另一個帳戶，找不到這裡的視窗：鎖住 exe 的先在這裡關掉
            if std::path::Path::new(&paths::join(dir, install::EXE_NAME)).exists() {
                shellreg::stop_win_e(5000);
                close_app()?;
            }
            run_elevated(["--files-only", "--elevated", "/S", "--no-launch", "--dir", dir].map(String::from).into())
        }
    }
}

/// 從使用者資料夾等位置搬進 Program Files。順序：先把新的檔案寫好（取消系統管理員提示的話什麼都沒變）→
/// 把指向舊位置的 Windows 整合改回來 → 登記新位置 → 刪掉舊的程式檔案。
/// 設定、備註、資料夾檢視記錄在 %LOCALAPPDATA%\Stillfeather，不受影響。
/// 沒有指定的整合選項（從更新或建議畫面搬的）一律關閉，由使用者到設定重新打開。
fn move_install(old: &str, opts: &InstallOptions, elevated: bool, progress: Progress) -> Result<Moved, String> {
    let (start, desktop) = shortcut_paths();
    let exists = |p: &Option<String>| p.as_deref().is_some_and(|p| std::path::Path::new(p).exists());
    let opts = InstallOptions {
        dir: opts.dir.clone(),
        default_fm: opts.default_fm.or(Some(false)),
        picker: opts.picker.or(Some(false)),
        desktop: opts.desktop.or(Some(exists(&desktop))),
        start_menu: opts.start_menu.or(Some(exists(&start))),
    };
    let turned_off = (shellreg::default_fm_program().is_some() && opts.default_fm == Some(false)) || ((shellreg::picker_enabled() || shellreg::picker_save_enabled()) && opts.picker == Some(false));
    shellreg::stop_win_e(5000);
    close_app()?;
    write_files_with_elevation(&opts.dir, elevated, progress)?;
    // 舊的檔案刪掉之後，登錄裡不能還有東西指向它
    shellreg::restore_default_file_manager()?;
    shellreg::disable_picker()?;
    let _ = shellreg::set_win_e_autorun(None);
    register(&opts, progress)?;
    retarget_taskbar_pins(&paths::join(old, install::EXE_NAME), &paths::join(&opts.dir, install::EXE_NAME));
    let (later, errors) = remove_program_files(old);
    Ok(Moved { turned_off, leftover: !later.is_empty() || !errors.is_empty() })
}

/// 釘在工作列、指向舊位置的捷徑改指向新的（不然搬家後那個圖示就打不開了）
fn retarget_taskbar_pins(old_exe: &str, new_exe: &str) {
    let Ok(roaming) = std::env::var("APPDATA") else { return };
    let pinned = paths::join(&roaming, r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let Ok(entries) = std::fs::read_dir(pinned) else { return };
    for entry in entries.flatten() {
        let lnk = entry.path().to_string_lossy().to_string();
        if paths::extension_lower(paths::file_name(&lnk)) == "lnk" {
            retarget_shortcut(&lnk, old_exe, new_exe);
        }
    }
}

/// 指向 `old_exe` 的捷徑改指向 `new_exe`
fn retarget_shortcut(lnk: &str, old_exe: &str, new_exe: &str) {
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut link) < 0 || link.is_null() {
            return;
        }
        let v = vtbl::<IShellLinkWVtbl>(link);
        let mut file: *mut c_void = std::ptr::null_mut();
        if (v.base.QueryInterface)(link, &IID_IPERSIST_FILE, &mut file) >= 0 && !file.is_null() {
            let f = vtbl::<IPersistFileVtbl>(file);
            let l = w(lnk);
            let mut target = vec![0u16; 1024];
            if (f.Load)(file, l.as_ptr(), 0 /* STGM_READ */) >= 0 && (v.GetPath)(link, target.as_mut_ptr(), target.len() as i32, std::ptr::null_mut(), 0) == 0 {
                let n = target.iter().position(|c| *c == 0).unwrap_or(target.len());
                if install::same_path(&String::from_utf16_lossy(&target[..n]), old_exe) {
                    let (t, d) = (w(new_exe), w(&paths::parent(new_exe).unwrap_or_default()));
                    (v.SetPath)(link, t.as_ptr());
                    (v.SetWorkingDirectory)(link, d.as_ptr());
                    (v.SetIconLocation)(link, t.as_ptr(), 0);
                    (f.Save)(file, l.as_ptr(), 1);
                }
            }
            release(file);
        }
        release(link);
    }
}

/// 刪掉安裝資料夾裡 Stillfeather 自己的檔案，資料夾空了就一起刪。
/// 回傳（程式結束後才刪得掉的檔案, 錯誤訊息）。
fn remove_program_files(dir: &str) -> (Vec<String>, Vec<String>) {
    let (mut later, mut errors) = (Vec::new(), Vec::new());
    let exe = paths::join(dir, install::EXE_NAME);
    // 還在執行的（例如其他程式裡開著的 Stillfeather 選擇器）刪不掉：移到暫存資料夾
    if !delete_or_move_to_temp(&exe) {
        errors.push(trf!("無法刪除 {exe}。", "Couldn't delete {exe}.", "{exe}を削除できませんでした。"));
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if install::is_old_exe_name(&e.file_name().to_string_lossy()) {
                delete_or_move_to_temp(&e.path().to_string_lossy());
            }
        }
    }
    for name in install::GENERATED_FILES {
        delete_file(&paths::join(dir, name));
    }
    let _ = std::fs::remove_file(paths::join(dir, &format!("{}.new", install::EXE_NAME)));
    delete_file(&paths::join(dir, feather_core::picker::DLL_NAME));
    let uninstaller = paths::join(dir, install::UNINSTALLER_NAME);
    if !delete_file(&uninstaller) {
        later.push(uninstaller);
    }
    if later.is_empty() {
        let d = w(dir);
        unsafe {
            RemoveDirectoryW(d.as_ptr());
        }
    }
    (later, errors)
}

// ---------------------------------------------------------------- 解除安裝

/// 解除安裝（在暫存資料夾的那一份執行）。回傳仍需在程式結束後刪除的檔案（例如還在執行的 Uninstall.exe）。
pub fn uninstall(dir: &str, progress: Progress) -> Result<Vec<String>, String> {
    progress(5, tr!("正在關閉 Stillfeather…", "Closing Stillfeather…", "Stillfeatherを閉じています…"));
    close_app()?;
    // 背景攔截 Win+E：結束它（它鎖住 exe）並拿掉登入時的啟動
    shellreg::stop_win_e(5000);
    let _ = shellreg::set_win_e_autorun(None);

    progress(20, tr!("改回 Windows 檔案總管…", "Switching back to File Explorer…", "エクスプローラーに戻しています…"));
    let mut errors = Vec::new();
    if let Err(e) = shellreg::restore_default_file_manager() {
        errors.push(e);
    }
    // 其他程式改回 Windows 原本的開啟檔案視窗
    if let Err(e) = shellreg::disable_picker() {
        errors.push(e);
    }

    progress(35, tr!("刪除捷徑…", "Deleting shortcuts…", "ショートカットを削除しています…"));
    let (start, desktop) = shortcut_paths();
    for lnk in [start, desktop].into_iter().flatten() {
        delete_file(&lnk);
    }

    progress(50, tr!("刪除設定與記錄…", "Deleting settings and logs…", "設定とログを削除しています…"));
    if let Some(base) = local_app_data() {
        // 目前的資料夾，以及舊版用的 %LOCALAPPDATA%\FeatherFiles（還沒被新版清掉時）
        for data in [install::data_dir(&base), install::old_data_dir(&base)] {
            move_loaded_picker(&data);
            if std::path::Path::new(&data).exists() {
                if let Err(e) = std::fs::remove_dir_all(&data) {
                    errors.push(trf!("無法刪除 {data}：{e}", "Couldn't delete {data}: {e}", "{data}を削除できませんでした：{e}"));
                }
            }
        }
    }
    // 預覽與效能量測留下的暫存資料夾
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            // 快速預覽、效能量測，以及更新提醒下載的安裝程式
            if (name.starts_with("FeatherFiles-preview-") || name.starts_with("FeatherFiles-perf-") || name == "Stillfeather-update") && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    progress(70, tr!("刪除程式檔案…", "Deleting program files…", "プログラムファイルを削除しています…"));
    let (later, file_errors) = remove_program_files(dir);
    errors.extend(file_errors);

    progress(85, tr!("移除登錄項目…", "Removing registry entries…", "レジストリエントリを削除しています…"));
    for key in [install::UNINSTALL_KEY, install::APP_KEY] {
        if let Err(e) = shellreg::delete_tree(key) {
            errors.push(e);
        }
    }
    progress(100, tr!("完成", "Done", "完了"));
    if errors.is_empty() {
        Ok(later)
    } else {
        Err(errors.join("\n"))
    }
}

/// 取代元件可能還載入在其他程式裡（刪不掉，資料夾也就刪不乾淨）：移到暫存資料夾
/// （Windows 允許改名使用中的 DLL），那些程式結束後由系統的磁碟清理處理。
fn move_loaded_picker(data_dir: &str) {
    let dir = paths::join(data_dir, install::PICKER_DIR_NAME);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    for (i, e) in entries.flatten().enumerate() {
        if std::fs::remove_file(e.path()).is_ok() {
            continue;
        }
        let target = std::env::temp_dir().join(format!("Stillfeather-old-{stamp}-{i}-{}", e.file_name().to_string_lossy()));
        let _ = std::fs::rename(e.path(), target);
    }
}

/// 解除安裝前的權限確認：安裝資料夾不能寫入時，以系統管理員身分重新執行。
pub fn uninstall_with_elevation(dir: &str, elevated: bool, progress: Progress) -> Result<Vec<String>, String> {
    let needs_admin = std::path::Path::new(dir).exists() && matches!(check_writable(dir), Access::NeedsAdmin);
    if needs_admin && !elevated && !is_elevated() {
        progress(10, tr!("需要系統管理員權限才能刪除程式檔案，請在 Windows 的提示中允許…", "Administrator permission is needed to delete the program files. Allow it in the Windows prompt…", "プログラムファイルを削除するには管理者権限が必要です。Windowsのプロンプトで許可してください…"));
        close_app()?;
        shellreg::stop_win_e(5000);
        run_elevated(["--uninstall", "--files-only", "--elevated", "/S", "--dir", dir].map(String::from).into())?;
        // 登錄、捷徑、設定屬於目前的使用者：在這裡做（程式檔案已經刪掉了）
    }
    uninstall(dir, progress)
}

/// 從安裝資料夾裡的 Uninstall.exe 啟動：把自己複製到暫存資料夾再執行那一份。
/// 回傳 Some(結束代碼) 表示已交給暫存資料夾的那一份；None 表示複製失敗，就地解除安裝。
pub fn relaunch_from_temp(dir: &str, silent: bool) -> Option<i32> {
    let me = own_exe()?;
    let tmp_dir = paths::join(&std::env::temp_dir().to_string_lossy(), &format!("Stillfeather-uninstall-{}", unsafe { GetTickCount64() }));
    std::fs::create_dir_all(&tmp_dir).ok()?;
    let copy = paths::join(&tmp_dir, install::UNINSTALLER_NAME);
    std::fs::copy(&me, &copy).ok()?;
    let mut args = vec!["--uninstall".to_string(), "--dir".to_string(), dir.to_string()];
    if silent {
        args.push("/S".into());
    }
    let process = spawn(&copy, &args, &tmp_dir)?;
    // 靜默模式：部署工具要等結果；畫面模式：馬上結束，安裝資料夾裡就沒有執行中的檔案
    let code = if silent { wait(process) } else { close(process) };
    Some(code as i32)
}

/// 程式結束後才刪得掉的檔案與資料夾（交給 cmd.exe）。
pub fn delete_after_exit(files: &[String], dirs: &[String]) {
    if files.is_empty() && dirs.is_empty() {
        return;
    }
    let f: Vec<&str> = files.iter().map(String::as_str).collect();
    let d: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let cmd = paths::join(&paths::join(&system, "System32"), "cmd.exe");
    let line = format!("{} {}", install::quoted(&cmd), install::delayed_delete_command(&f, &d));
    unsafe {
        let mut cl = w(&line);
        let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..std::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let app = w(&cmd);
        // 工作資料夾要指定：不指定就跟著這個程式，而暫存的解除安裝程式就在要刪的資料夾裡執行，
        // cmd 占用著它，rmdir 會失敗、留下空資料夾
        let cwd = w(&system);
        if CreateProcessW(app.as_ptr(), cl.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, CREATE_NO_WINDOW, std::ptr::null(), cwd.as_ptr(), &si, &mut pi) != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }
}

/// 暫存資料夾裡的這一份解除安裝程式：結束後刪掉自己與暫存資料夾。
pub fn delete_self_if_temp() {
    let Some(me) = own_exe() else { return };
    let Some(dir) = paths::parent(&me) else { return };
    if paths::file_name(&dir).starts_with("Stillfeather-uninstall-") {
        delete_after_exit(&[me], &[dir]);
    }
}

// ---------------------------------------------------------------- 行程

fn command_line(exe: &str, args: &[String]) -> String {
    let mut line = install::quote_arg(exe);
    for a in args {
        line.push(' ');
        line.push_str(&install::quote_arg(a));
    }
    line
}

fn spawn(exe: &str, args: &[String], cwd: &str) -> Option<HANDLE> {
    unsafe {
        let mut cl = w(&command_line(exe, args));
        let app = w(exe);
        let dir = w(cwd);
        let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..std::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(app.as_ptr(), cl.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, 0, std::ptr::null(), dir.as_ptr(), &si, &mut pi) == 0 {
            return None;
        }
        CloseHandle(pi.hThread);
        Some(pi.hProcess)
    }
}

fn wait(process: HANDLE) -> u32 {
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(process, INFINITE);
        GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
    }
    code
}

fn close(process: HANDLE) -> u32 {
    unsafe {
        CloseHandle(process);
    }
    0
}

/// 以系統管理員身分執行自己（帶 --result=暫存檔），等它結束並讀回結果。
fn run_elevated(mut args: Vec<String>) -> Result<(), String> {
    let me = own_exe().ok_or(tr!("找不到安裝程式本身的位置。", "Can't find where the installer itself is.", "インストーラー自体の場所が見つかりません。"))?;
    let result_file = paths::join(&std::env::temp_dir().to_string_lossy(), &format!("Stillfeather-setup-result-{}-{}.txt", std::process::id(), unsafe { GetTickCount64() }));
    let _ = std::fs::write(&result_file, tr!("未完成：以系統管理員身分執行的安裝程式沒有回報結果。", "Not finished: the installer running as administrator didn't report a result.", "完了していません。管理者として実行されたインストーラーから結果が報告されませんでした。"));
    args.push(format!("--result={result_file}"));
    let params = args.iter().map(|a| install::quote_arg(a)).collect::<Vec<_>>().join(" ");
    let (verb, file, p) = (w("runas"), w(&me), w(&params));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = p.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess == 0 {
        let code = unsafe { GetLastError() };
        let _ = std::fs::remove_file(&result_file);
        return Err(if code == ERROR_CANCELLED { tr!("需要系統管理員權限才能繼續，已取消。可以改裝到你的使用者資料夾（不需要權限）。", "Administrator permission is needed to continue, so this was cancelled. You can install to your user folder instead (no permission needed).", "続行するには管理者権限が必要なため、キャンセルされました。代わりにユーザーフォルダーにインストールできます（権限は不要です）。").into() } else { trf!("無法以系統管理員身分執行（錯誤 {code}）。", "Couldn't run as administrator (error {code}).", "管理者として実行できませんでした（エラー {code}）。") });
    }
    let code = wait(info.hProcess);
    let text = std::fs::read_to_string(&result_file).unwrap_or_default();
    let _ = std::fs::remove_file(&result_file);
    if code == 0 && text.trim().is_empty() {
        Ok(())
    } else if text.trim().is_empty() {
        Err(trf!("以系統管理員身分執行的步驟失敗（代碼 {code}）。", "The step running as administrator failed (code {code}).", "管理者として実行するステップに失敗しました（コード {code}）。"))
    } else {
        Err(text.trim().to_string())
    }
}

/// 以系統管理員身分執行的那一份：把結果寫給等待中的那一份。
pub fn write_result(args: &SetupArgs, result: &Result<(), String>) {
    if let Some(path) = &args.result {
        let _ = std::fs::write(path, result.as_ref().err().map(String::as_str).unwrap_or(""));
    }
}

/// 開啟剛裝好的 Stillfeather。自己是以系統管理員身分執行時，交給檔案總管開啟，Stillfeather 才不會也變成系統管理員。
pub fn launch_app(dir: &str) {
    let exe = paths::join(dir, install::EXE_NAME);
    // 交出前景（ASFW_ANY）：新開的 Stillfeather 才能排到最前面，更新介紹馬上看得到；經檔案總管開啟時行程不是我們直接建的
    unsafe {
        AllowSetForegroundWindow(u32::MAX);
    }
    if is_elevated() {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let explorer = paths::join(&system, "explorer.exe");
        if let Some(p) = spawn(&explorer, &[exe], dir) {
            close(p);
        }
    } else if let Some(p) = spawn(&exe, &[], dir) {
        close(p);
    }
}

// ---------------------------------------------------------------- 靜默模式

/// 不顯示畫面的安裝（/S）：預設設為預設檔案總管（不要的話加 `--no-default-explorer`）、不建桌面捷徑（要的話加參數），結束代碼 0 表示成功。
/// 加上 `--update` 時沒有指定的選項一律維持原狀，並在完成後開啟 Stillfeather（除非 `--no-launch`）。
pub fn silent_install(a: &SetupArgs) -> i32 {
    let result = (|| {
        // 沒有指定位置的全新靜默安裝：沒有系統管理員權限時裝在使用者資料夾，不跳出權限提示
        let raw = a.dir.clone().unwrap_or_else(|| match registered_dir() {
            Some(dir) => dir,
            None if is_elevated() => program_files_install_dir(),
            None => install::user_install_dir(&local_app_data().unwrap_or_else(|| r"C:\Users\Public".into())),
        });
        let prot = protected_dirs();
        let prot: Vec<&str> = prot.iter().map(String::as_str).collect();
        let dir = install::normalize_install_dir(&raw, &prot)?;
        if a.files_only {
            return write_files(&dir, &mut |_, _| {});
        }
        let opts = if a.update {
            InstallOptions { dir: dir.clone(), default_fm: a.default_fm, picker: a.file_picker, desktop: a.desktop, start_menu: a.start_menu }
        } else {
            InstallOptions { dir: dir.clone(), default_fm: Some(a.default_fm.unwrap_or(true)), picker: a.file_picker, desktop: Some(a.desktop.unwrap_or(false)), start_menu: Some(a.start_menu.unwrap_or(true)) }
        };
        install_with_elevation(&opts, a.elevated, &mut |_, _| {})?;
        if a.launch.unwrap_or(a.update) {
            launch_app(&dir);
        }
        Ok(())
    })();
    write_result(a, &result);
    if result.is_ok() {
        0
    } else {
        1
    }
}

pub fn silent_uninstall(a: &SetupArgs, dir: &str) -> i32 {
    let result = if a.files_only {
        let (later, errors) = remove_program_files(dir);
        if errors.is_empty() {
            Ok(later)
        } else {
            Err(errors.join("\n"))
        }
    } else {
        uninstall_with_elevation(dir, a.elevated, &mut |_, _| {})
    };
    let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
    write_result(a, &outcome);
    if let Ok(later) = &result {
        // 安裝資料夾裡的 Uninstall.exe 還在執行（部署工具在等它）：結束後再刪
        let dirs = if later.is_empty() { Vec::new() } else { vec![dir.to_string()] };
        delete_after_exit(later, &dirs);
    }
    if !a.elevated {
        delete_self_if_temp();
    }
    if result.is_ok() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 暫存的解除安裝程式就是在自己的資料夾裡執行（見 relaunch_from_temp）：結束後整個資料夾要不見
    #[test]
    fn cleanup_removes_the_folder_it_was_started_in() {
        let dir = std::env::temp_dir().join(format!("Stillfeather-test-cleanup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Uninstall.exe");
        std::fs::write(&file, b"x").unwrap();
        let before = std::env::current_dir().unwrap();
        std::env::set_current_dir(&dir).unwrap();
        delete_after_exit(&[file.to_string_lossy().into_owned()], &[dir.to_string_lossy().into_owned()]);
        // 相當於解除安裝程式結束：不再占用這個資料夾
        std::env::set_current_dir(before).unwrap();
        for _ in 0..80 {
            if !dir.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let file_left = file.exists();
        let _ = std::fs::remove_dir_all(&dir);
        panic!("資料夾還在（檔案還在：{file_left}）");
    }
}
