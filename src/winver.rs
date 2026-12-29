//! 依 Windows 版本（組建編號）決定要用哪些系統功能。不呼叫 Win32，取得組建編號的部分在 `win::util::windows_build`。

/// 第一個支援 `DWMWA_USE_IMMERSIVE_DARK_MODE` = 20 的組建（Windows 10 20H1 的測試版）
const DARK_MODE_ATTR_20: u32 = 18985;
/// Windows 10 1809：標題列深色模式第一次出現，當時屬性編號是 19（沒有公開文件）
const DARK_MODE_ATTR_19: u32 = 17763;
/// Windows 11：自訂標題列與外框顏色（`DWMWA_CAPTION_COLOR` 等）、改了屬性後標題列自己會重畫
pub const WINDOWS_11: u32 = 22000;

/// 標題列深色模式的 DWM 屬性編號：20（18985 以後）、19（1809～1909），更舊的 Windows 10 沒有（None）。
/// 用錯編號時 DwmSetWindowAttribute 只會失敗，標題列維持淺色。
pub fn dark_mode_attribute(build: u32) -> Option<u32> {
    if build >= DARK_MODE_ATTR_20 {
        Some(20)
    } else if build >= DARK_MODE_ATTR_19 {
        Some(19)
    } else {
        None
    }
}

/// uxtheme 未公開的深色模式函式（以序數取得）從 1809 才有；更舊的版本同一個序數可能是別的函式，不能呼叫
pub fn has_dark_mode_api(build: u32) -> bool {
    build >= DARK_MODE_ATTR_19
}

/// uxtheme 序數 #135 從 1903 起是 SetPreferredAppMode(模式)；1809 同一個序數是 AllowDarkModeForApp(BOOL)
const APP_MODE_IS_ENUM: u32 = 18362;

/// 傳給 uxtheme #135 的值，None 是不能呼叫（1809 以前）。
/// 1903 以後：2 = ForceDark，3 = ForceLight。1809：1 = 允許深色（實際深淺跟著 Windows 的設定）、0 = 不允許；
/// 在那裡傳 3 會被當成「允許」，淺色主題反而可能跳出深色選單。
pub fn app_mode_value(build: u32, dark: bool) -> Option<i32> {
    if build >= APP_MODE_IS_ENUM {
        Some(if dark { 2 } else { 3 })
    } else if has_dark_mode_api(build) {
        Some(dark as i32)
    } else {
        None
    }
}

/// Windows 10 改了深淺色後，標題列要等視窗重新啟用（或改變大小）才重畫：需要自己觸發重畫
pub fn caption_needs_nudge(build: u32) -> bool {
    build < WINDOWS_11
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_mode_value_by_build() {
        assert_eq!(app_mode_value(17134, false), None); // 1803
        for build in [17763, 18361] {
            assert_eq!(app_mode_value(build, true), Some(1)); // 1809：BOOL
            assert_eq!(app_mode_value(build, false), Some(0));
        }
        for build in [18362, 19045, 22000, 26200] {
            assert_eq!(app_mode_value(build, true), Some(2));
            assert_eq!(app_mode_value(build, false), Some(3));
        }
    }

    #[test]
    fn dark_title_bar_attribute_by_build() {
        assert_eq!(dark_mode_attribute(26100), Some(20)); // Windows 11 24H2
        assert_eq!(dark_mode_attribute(22000), Some(20));
        assert_eq!(dark_mode_attribute(19045), Some(20)); // Windows 10 22H2
        assert_eq!(dark_mode_attribute(18985), Some(20));
        assert_eq!(dark_mode_attribute(18363), Some(19)); // Windows 10 1909
        assert_eq!(dark_mode_attribute(17763), Some(19)); // Windows 10 1809
        assert_eq!(dark_mode_attribute(17134), None); // Windows 10 1803
        assert!(has_dark_mode_api(17763));
        assert!(!has_dark_mode_api(17134));
        assert!(caption_needs_nudge(19045));
        assert!(!caption_needs_nudge(22631));
    }
}
