//! 寬字串、錯誤訊息與常用的小型 Win32 包裝。

use super::sys::*;
use std::ffi::c_void;

/// 以 0 結尾的 UTF-16 字串。
/// 目前執行中的 exe 完整路徑
pub fn current_exe_path() -> Option<String> {
    let mut buf = vec![0u16; 1024];
    loop {
        let n = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            return Some(String::from_utf16_lossy(&buf[..n]));
        }
        if buf.len() >= 32 * 1024 {
            return None;
        }
        buf.resize(buf.len() * 2, 0);
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// 從以 0 結尾（或整個）緩衝區取出字串。
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// 讀取以 0 結尾的 UTF-16 指標。
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// 把文字複製到 Windows 提供的固定長度緩衝區（必要時截斷）。
pub unsafe fn copy_to_buffer(text: &str, buf: *mut u16, cap: i32) {
    if buf.is_null() || cap <= 0 {
        return;
    }
    let cap = cap as usize;
    let mut i = 0;
    for u in text.encode_utf16() {
        if i + 1 >= cap {
            break;
        }
        *buf.add(i) = u;
        i += 1;
    }
    *buf.add(i) = 0;
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn loword(v: usize) -> u16 {
    (v & 0xFFFF) as u16
}

pub fn hiword(v: usize) -> u16 {
    ((v >> 16) & 0xFFFF) as u16
}

pub fn get_x_lparam(l: LPARAM) -> i32 {
    (l & 0xFFFF) as i16 as i32
}

pub fn get_y_lparam(l: LPARAM) -> i32 {
    ((l >> 16) & 0xFFFF) as i16 as i32
}

/// Windows 錯誤碼的系統訊息（使用系統語言，繁中系統會是中文）。
pub fn error_text(code: u32) -> String {
    // 網路位置常見的錯誤：Windows 原本的訊息看不出該怎麼辦，補上說明
    match code {
        53 | 67 => {
            return tr!(
                "找不到電腦或共用資料夾。請確認對方電腦開著、在同一個網路、有開啟檔案共用。",
                "Can't find the computer or shared folder. Make sure the other computer is on, on the same network, and has file sharing turned on.",
                "コンピューターまたは共有フォルダーが見つかりません。相手のコンピューターの電源が入っていて、同じネットワーク上にあり、ファイル共有がオンになっていることを確認してください。"
            )
            .into()
        }
        1219 => {
            return tr!(
                "已經用另一組帳號連到這台電腦。Windows 對同一台電腦只能用一組帳號。",
                "You're already connected to this computer with a different account. Windows allows only one account per computer.",
                "このコンピューターには既に別のアカウントで接続しています。Windowsでは、1 台のコンピューターにつき 1 つのアカウントしか使用できません。"
            )
            .into()
        }
        1223 => return tr!("已取消。", "Cancelled.", "キャンセルしました。").into(),
        1272 => {
            return tr!(
                "Windows 的安全性原則封鎖了訪客存取。Windows 11 24H2 之後，很多 NAS 的訪客共用都會遇到，需要在 NAS 上設定帳號。",
                "Windows security policy blocks guest access. Many NAS guest shares hit this on Windows 11 24H2 and later; set up an account on the NAS.",
                "Windowsのセキュリティポリシーにより、ゲストアクセスがブロックされています。Windows 11 24H2以降では、多くのNASのゲスト共有でこの問題が発生します。NASにアカウントを設定してください。"
            )
            .into()
        }
        _ => {}
    }
    let mut buf = [0u16; 512];
    let n = unsafe {
        FormatMessageW(
            FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
            std::ptr::null(),
            code,
            0,
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null(),
        )
    };
    let text = from_wide(&buf[..n as usize]).trim().to_string();
    if text.is_empty() {
        trf!("Windows 錯誤 {code}", "Windows error {code}", "Windowsエラー {code}")
    } else {
        text
    }
}

pub fn last_error_text() -> String {
    error_text(unsafe { GetLastError() })
}

pub fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

pub fn set_window_text(hwnd: HWND, text: &str) {
    if window_text(hwnd) != text {
        let w = wide(text);
        unsafe {
            SetWindowTextW(hwnd, w.as_ptr());
        }
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn message_box(owner: HWND, text: &str, kind: u32) -> i32 {
    let t = wide(text);
    let c = wide("Stillfeather");
    unsafe { MessageBoxW(owner, t.as_ptr(), c.as_ptr(), kind) }
}

/// 把 Stillfeather 的視窗拉到最前面並取得焦點（縮到最小時先還原；開著強制回應的對話方塊時是那個對話方塊）。
///
/// Windows 只讓「前景程式、它啟動的程式、最後收到輸入的程式」把視窗拉到前面，其他時候只讓工作列的按鈕閃。
/// 已經開著的 Stillfeather 收到另一個程式交來的開啟要求時常常不符合這些條件，所以：
/// 1. 先照一般的方式 `SetForegroundWindow`；
/// 2. 沒有成功時，暫時把這個執行緒的輸入佇列接到目前前景視窗的執行緒（`AttachThreadInput`），
///    在同一個輸入佇列裡切換前景是允許的，切完馬上接回來。
///
/// 回傳視窗是否真的到了前面。轉交開啟要求的那個程序（見 instance.rs）也會在交出去之後呼叫，
/// 它通常是剛被前景程式啟動的，第一步就會成功。
pub fn bring_to_front(hwnd: HWND) -> bool {
    unsafe {
        if hwnd == 0 {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        // 開著強制回應的對話方塊（設定、確認…）時拉的是那個對話方塊，和 Alt+Tab 一樣
        let popup = GetLastActivePopup(hwnd);
        let target = if popup != 0 && IsWindowVisible(popup) != 0 && IsWindowEnabled(popup) != 0 { popup } else { hwnd };
        if GetForegroundWindow() == target {
            return true;
        }
        if SetForegroundWindow(target) != 0 && GetForegroundWindow() == target {
            return true;
        }
        let fg = GetForegroundWindow();
        let me = GetCurrentThreadId();
        let other = if fg != 0 { GetWindowThreadProcessId(fg, std::ptr::null_mut()) } else { 0 };
        if other != 0 && other != me && AttachThreadInput(me, other, 1) != 0 {
            BringWindowToTop(target);
            SetForegroundWindow(target);
            AttachThreadInput(me, other, 0);
        } else {
            BringWindowToTop(target);
            SetForegroundWindow(target);
        }
        GetForegroundWindow() == target
    }
}

/// 強制回應的對話方塊開著時點到被停用的視窗：系統預設會發出提示音（DefWindowProc 呼叫 MessageBeep）。
/// 這裡改成安靜地讓對話方塊的標題列閃兩下並移到前面。在 WM_SETCURSOR 呼叫，回傳 true 表示已處理。
pub fn swallow_modal_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let hit = (lparam & 0xFFFF) as u16 as i16 as i32;
    if hit != HTERROR {
        return false;
    }
    let mouse = ((lparam >> 16) & 0xFFFF) as u32;
    unsafe {
        if matches!(mouse, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
            let popup = GetLastActivePopup(GetAncestor(hwnd, GA_ROOT));
            if popup != 0 && popup != hwnd {
                SetForegroundWindow(popup);
                let info = FLASHWINFO {
                    cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                    hwnd: popup,
                    dwFlags: FLASHW_CAPTION,
                    uCount: 2,
                    dwTimeout: 70,
                };
                FlashWindowEx(&info);
            }
        }
        SetCursor(load_cursor(IDC_ARROW));
    }
    true
}

pub fn key_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

pub fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    r
}

pub fn cursor_pos() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

/// 滑鼠在 `hwnd` 用戶區的位置
pub fn cursor_in(hwnd: HWND) -> POINT {
    let mut p = cursor_pos();
    unsafe {
        ScreenToClient(hwnd, &mut p);
    }
    p
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

pub fn send(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { SendMessageW(hwnd, msg, w, l) }
}

pub fn send_ptr<T>(hwnd: HWND, msg: u32, w: WPARAM, p: *const T) -> LRESULT {
    unsafe { SendMessageW(hwnd, msg, w, p as *const c_void as LPARAM) }
}

pub fn move_window(hwnd: HWND, r: RECT) {
    unsafe {
        SetWindowPos(hwnd, 0, r.left, r.top, r.width().max(0), r.height().max(0), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn show(hwnd: HWND, visible: bool) {
    unsafe {
        let now = IsWindowVisible(hwnd) != 0;
        if now != visible {
            ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

/// 以系統時區格式化 FILETIME 為「yyyy/MM/dd HH:mm」。
pub fn format_filetime(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let mut utc = SYSTEMTIME::default();
        let mut local = SYSTEMTIME::default();
        if FileTimeToSystemTime(&f, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 {
            return String::new();
        }
        feather_core::format::format_date(local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute)
    }
}

/// 今天（本地時間）
pub fn local_today() -> feather_core::searchquery::Ymd {
    let mut st = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    feather_core::searchquery::Ymd::new(st.wYear as i32, st.wMonth as u32, st.wDay as u32).unwrap_or(feather_core::searchquery::Ymd { y: 2000, m: 1, d: 1 })
}

/// 使用者地區設定的一週第一天：0 是星期一……6 是星期日（讀不到時用星期一）
pub fn first_day_of_week() -> u32 {
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_IFIRSTDAYOFWEEK, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return 0;
    }
    String::from_utf16_lossy(feather_core::namematch::until_nul(&buf)).trim().parse::<u32>().ok().filter(|d| *d <= 6).unwrap_or(0)
}

/// 本地時間某一天 0 點的 FILETIME（UTC）。日光節約時間由 Windows 依當天的規則換算。
pub fn local_midnight(d: feather_core::searchquery::Ymd) -> u64 {
    let local = SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDayOfWeek: 0, wDay: d.d as u16, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
    let mut utc = SYSTEMTIME::default();
    let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    unsafe {
        if TzSpecificLocalTimeToSystemTime(std::ptr::null(), &local, &mut utc) == 0 || SystemTimeToFileTime(&utc, &mut ft) == 0 {
            return 0;
        }
    }
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

/// 日期條件換算成 FILETIME 範圍（本地的日界線；「本週」從地區設定的一週第一天開始）
pub fn date_range(spec: &feather_core::searchquery::DateSpec) -> feather_core::searchquery::TimeRange {
    let (from, to) = spec.local_days(local_today(), first_day_of_week());
    feather_core::searchquery::TimeRange { from: from.map_or(0, local_midnight), to: to.map_or(u64::MAX, local_midnight) }
}

/// 搜尋框的多個日期條件換算後取交集；沒有日期條件時是 None
pub fn query_time(q: &feather_core::searchquery::Query) -> Option<feather_core::searchquery::TimeRange> {
    q.dates.iter().map(date_range).reduce(|a, b| a.intersect(b))
}

/// 搜尋框的拍攝日期條件（taken:）換算後取交集
pub fn query_taken(q: &feather_core::searchquery::Query) -> Option<feather_core::searchquery::TimeRange> {
    q.taken.iter().map(date_range).reduce(|a, b| a.intersect(b))
}

/// GetFullPathNameW + 展開環境變數 + 去掉引號，對應 C# 的 Path.GetFullPath(ExpandEnvironmentVariables(...))。
pub fn full_path(input: &str) -> Result<String, String> {
    full_path_in(input, None)
}

/// 同 [`full_path`]，但相對路徑（`..`、`子資料夾`、`\Windows`）以 `base`（目前資料夾）為準，
/// 而不是程式的工作目錄（那通常是 exe 或捷徑所在的資料夾，與使用者正在看的地方無關）。
pub fn full_path_in(input: &str, base: Option<&str>) -> Result<String, String> {
    let trimmed = input.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err(tr!("路徑為空白。", "The path is blank.", "パスが空です。").into());
    }
    // 「網路」頁和網路上的裝置是記號，不是路徑
    if trimmed == feather_core::paths::NETWORK_PAGE || feather_core::paths::is_network_device(trimmed) {
        return Ok(trimmed.to_string());
    }
    // 手機等裝置的路徑不是 Windows 的路徑：不展開環境變數、不交給 GetFullPathNameW
    if feather_core::paths::is_device_path(trimmed) {
        return Ok(feather_core::paths::normalize_device(trimmed));
    }
    // 只輸入「C:」時前往磁碟根目錄，而不是該磁碟的目前工作目錄。
    let drive_only;
    let trimmed = if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' && trimmed.as_bytes()[0].is_ascii_alphabetic() {
        drive_only = format!("{trimmed}\\");
        drive_only.as_str()
    } else {
        trimmed
    };
    let expanded = unsafe {
        let w = wide(trimmed);
        let n = ExpandEnvironmentStringsW(w.as_ptr(), std::ptr::null_mut(), 0);
        if n == 0 {
            trimmed.to_string()
        } else {
            let mut buf = vec![0u16; n as usize + 1];
            let m = ExpandEnvironmentStringsW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32);
            if m == 0 {
                trimmed.to_string()
            } else {
                from_wide(&buf)
            }
        }
    };
    let expanded = match base.filter(|b| !b.is_empty()).and_then(|b| feather_core::paths::resolve_relative(b, &expanded)) {
        Some(joined) => joined,
        None => expanded,
    };
    if feather_core::paths::is_device_path(&expanded) {
        return Ok(feather_core::paths::normalize_device(&expanded));
    }
    unsafe {
        let w = wide(&expanded);
        let n = GetFullPathNameW(w.as_ptr(), 0, std::ptr::null_mut(), std::ptr::null_mut());
        if n == 0 {
            return Err(last_error_text());
        }
        let mut buf = vec![0u16; n as usize + 1];
        let m = GetFullPathNameW(w.as_ptr(), buf.len() as u32, buf.as_mut_ptr(), std::ptr::null_mut());
        if m == 0 || m as usize >= buf.len() {
            return Err(last_error_text());
        }
        let full = from_wide(&buf);
        Ok(feather_core::paths::trim_end_sep(&full).to_string())
    }
}

/// 讀取字串登錄值（REG_EXPAND_SZ 會展開環境變數）。
pub fn reg_string(root: HKEY, sub: &str, value: &str) -> Option<String> {
    let s = wide(sub);
    let v = wide(value);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(root, s.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    (rc == 0).then(|| from_wide(&buf)).filter(|v| !v.is_empty())
}

/// 讀取 DWORD 登錄值。
pub fn reg_dword(sub: &str, value: &str) -> Option<u32> {
    let s = wide(sub);
    let v = wide(value);
    let mut data: u32 = 0;
    let mut size: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            s.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    if rc == 0 {
        Some(data)
    } else {
        None
    }
}

/// 暫時把游標換成指定樣式（例如沙漏）。
pub fn load_cursor(id: usize) -> HCURSOR {
    unsafe { LoadCursorW(0, id as *const u16) }
}

/// 滑鼠離開視窗時收到一次 WM_MOUSELEAVE（每次離開後要重新要求）
pub fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe {
        TrackMouseEvent(&mut tme);
    }
}

/// 登記自己畫的控制項／視窗的類別：沒有額外資料、圖示與背景筆刷（WM_ERASEBKGND／WM_PAINT 自己處理）。
/// 已經登記過時 Windows 會回報失敗，不影響已有的類別，所以重複呼叫也沒關係。
pub fn register_class(hinst: HINSTANCE, name: &str, style: u32, proc: WNDPROC, cursor: usize) {
    let class = wide(name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style,
        lpfnWndProc: proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: 0,
        hCursor: load_cursor(cursor),
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: 0,
    };
    unsafe {
        RegisterClassExW(&wc);
    }
}

/// Windows 的組建編號（RtlGetVersion，不受相容性資訊清單影響）；取不到時當成 Windows 11（0 以外的最小值不會誤判成舊版）
pub fn windows_build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        if RtlGetVersion(&mut info) == 0 && info.dwBuildNumber > 0 {
            info.dwBuildNumber
        } else {
            feather_core::winver::WINDOWS_11
        }
    })
}

pub fn scale(v: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(v, dpi as i32, 96) }
}

/// 視窗照常建立、繪製，但不出現在畫面上（DWM 的 cloak）；`false` 是亮出來
pub fn cloak(hwnd: HWND, on: bool) {
    let on = on as BOOL;
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on as *const BOOL as *const std::ffi::c_void, 4);
    }
}

/// 視窗正被 [`cloak`] 藏著（或在別的虛擬桌面）：使用者看不到
pub fn cloaked(hwnd: HWND) -> bool {
    let mut why = 0u32;
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut why as *mut u32 as *mut std::ffi::c_void, 4) >= 0 && why != 0 }
}
