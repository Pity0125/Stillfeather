//! 更新後第一次開啟時提示新功能（主視窗的狀態列：「已更新到 0.2.0 · 看看新功能」，點下去開說明的「新功能」）。
//! 設定檔記著上次開啟的是哪一版（`Settings::last_version`，設定檔的 `LastVersion`）。

/// 這次開啟要不要提示「已更新到 …」：
/// - 記著的版本比現在舊：更新過了。
/// - 沒有記著，但設定檔已經在：從還沒有這個記錄的版本（0.1.8 以前）更新上來。
/// - 全新安裝（還沒有設定檔）、同一版、退回舊版、版本看不懂：不提示。
pub fn should_show(last: Option<&str>, current: &str, had_settings: bool) -> bool {
    match last {
        Some(v) => crate::update::is_newer(current, v),
        None => had_settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_once_after_an_update() {
        assert!(should_show(Some("0.1.8"), "0.1.9", true));
        assert!(should_show(Some("0.1.9"), "0.2.0", true));
        // 同一版、退回舊版：不提示
        assert!(!should_show(Some("0.1.9"), "0.1.9", true));
        assert!(!should_show(Some("0.2.0"), "0.1.9", true));
        // 看不懂的版本：不提示
        assert!(!should_show(Some("dev"), "0.1.9", true));
    }

    #[test]
    fn unknown_previous_version() {
        // 設定檔已經在、卻沒有記著版本：從 0.1.8 以前更新上來
        assert!(should_show(None, "0.1.9", true));
        // 全新安裝：不提示
        assert!(!should_show(None, "0.1.9", false));
    }
}
