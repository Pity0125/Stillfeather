//! 設定、視窗位置、工作階段與資料夾檢視的檔案讀寫（寫入時先寫暫存檔再換上；多個視窗一起開著時合併彼此的修改）。

use super::*;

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

pub(super) fn load_settings() -> (Settings, Option<String>) {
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
pub(in crate::win) fn write_atomic(path: &str, text: &str) -> Result<(), String> {
    write_atomic_bytes(path, text.as_bytes())
}

/// 同 [`write_atomic`]，寫入的是位元組（例如自訂的側欄圖示）
pub(in crate::win) fn write_atomic_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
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
pub(super) static LAST_SETTINGS: std::sync::Mutex<Option<Settings>> = std::sync::Mutex::new(None);

pub(super) static LAST_VIEWS: std::sync::Mutex<Option<FolderViews>> = std::sync::Mutex::new(None);

/// 寫設定類的檔案前先鎖住（多個視窗、選擇器是不同的程序）；回傳的檔案關掉就解鎖
pub(super) fn lock_shared(path: &str) -> Result<std::fs::File, String> {
    let dir = std::path::Path::new(path).parent().ok_or("Invalid settings path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(format!("{path}.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    Ok(lock)
}

/// 選擇器用（主視窗可能同時開著，整份蓋回去會弄丟主視窗剛改的）：鎖住、讀檔案目前的內容，
/// `merge`（上次讀到的版本、目前的內容）只把在這個程序改過的部分併進去再寫。檔案讀不懂時不寫
pub(super) fn save_changes<T: Clone + Default>(path: &str, last: &std::sync::Mutex<Option<T>>, next: &T,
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

pub(super) fn save_shared<T: Clone + Default + PartialEq>(path: &str, last: &std::sync::Mutex<Option<T>>, next: &T,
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
    if crate::win::picker::internal() {
        return Ok(());
    }
    let mut copy = settings.clone();
    copy.validate()?;
    // 其他程式的開檔視窗：在裡面改的（隱藏項目、欄寬、釘選…）下次照樣，只併入改過的項目
    if crate::win::picker::active() {
        return save_changes(&settings_path()?, &LAST_SETTINGS, &copy, Settings::from_json, |base, current| Settings::merge_changes(base, &copy, &current).map(|s| s.to_json()));
    }
    save_shared(&settings_path()?, &LAST_SETTINGS, &copy, Settings::from_json, &copy.to_json())
}

/// 上次關閉時的分頁（見 feather_core::session）：和設定檔放在同一個資料夾
/// 自訂的側欄圖示（在設定檔旁邊，見 feather_core::brand）
pub(in crate::win) fn logo_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, feather_core::brand::FILE_NAME))
}

/// 設定選了自訂圖示時讀出來（讀不到或格式不對就用原本的圖示）
pub(in crate::win) fn load_logo(s: &Settings) -> Option<feather_core::brand::Logo> {
    if !s.custom_logo {
        return None;
    }
    let bytes = std::fs::read(logo_path().ok()?).ok()?;
    feather_core::brand::Logo::decode(&bytes)
}

pub(super) fn window_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, placement::FILE_NAME))
}

pub(super) fn load_placement() -> Option<Placement> {
    let path = window_path().ok()?;
    if std::fs::metadata(&path).ok()?.len() > placement::MAX_FILE_BYTES {
        return None;
    }
    Placement::from_json(&std::fs::read_to_string(path).ok()?)
}

/// 螢幕工作區與它左上角相對於螢幕的位移（WINDOWPLACEMENT 的座標是相對於主螢幕工作區的）
pub(in crate::win) fn monitor_info(mon: HMONITOR) -> MONITORINFO {
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    unsafe { GetMonitorInfoW(mon, &mut mi) };
    mi
}

pub(super) fn workspace_offset() -> (i32, i32) {
    let mi = monitor_info(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) });
    (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top)
}

pub(super) fn area(r: RECT) -> placement::Area {
    placement::Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

pub(super) fn session_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, feather_core::session::FILE_NAME))
}

/// 這個獨立視窗自己的分頁記錄（見 feather_core::session）
pub(super) fn window_session_path() -> Result<String, String> {
    let main = session_path()?;
    let dir = paths::parent(&main).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, &feather_core::session::window_file_name(std::process::id())))
}

/// 讀出一份分頁記錄並刪掉：這次正常關閉時會再寫，當掉的話下次就不會再開回可能讓它當掉的分頁。
/// 本機硬碟上已經不在的資料夾不還原（網路與抽取式磁碟不檢查，避免啟動時等它們回應）。
pub(super) fn take_session_file(path: &str) -> Option<Session> {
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

pub(super) fn take_session() -> Option<Session> {
    take_session_file(&session_path().ok()?)
}

/// 上次獨立視窗留下的分頁記錄（讀完就刪掉）；`keep` 是 false 時只刪掉（起始畫面不是「繼續上次的分頁」）
pub(super) fn take_window_sessions(keep: bool) -> Vec<Session> {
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
pub(in crate::win) fn other_windows_open(hwnd: HWND) -> bool {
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
pub(super) fn on_fixed_drive(path: &str) -> bool {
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

pub(super) fn load_folder_views() -> (FolderViews, Option<String>) {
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
pub(in crate::win) fn default_sort(path: &str) -> folderviews::Sort {
    static DOWNLOADS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let downloads = DOWNLOADS.get_or_init(|| fs::known_folder(&fs::FOLDERID_DOWNLOADS));
    if downloads.as_deref().is_some_and(|d| paths::same_path(d, path)) {
        (sorting::COL_MODIFIED, true)
    } else {
        (sorting::COL_NAME, false)
    }
}

pub fn write_folder_views(views: &FolderViews) -> Result<(), String> {
    if crate::win::picker::internal() {
        return Ok(());
    }
    // 開檔視窗裡改的排序、檢視也記住（和主視窗共用）
    if crate::win::picker::active() {
        return save_changes(&folder_views_path()?, &LAST_VIEWS, views, FolderViews::from_json, |base, mut current| {
            current.apply_changes(base, views);
            Ok(current.to_json())
        });
    }
    save_shared(&folder_views_path()?, &LAST_VIEWS, views, FolderViews::from_json, &views.to_json())
}
