//! 設定 › 意見回報：使用者寫下問題或建議，按「送出」直接寄給開發者。
//!
//! 透過 FormSubmit（<https://formsubmit.co>）的 AJAX 端點寄出：POST 一份 JSON，它轉寄到 [`ENDPOINT`] 裡的信箱，
//! 不需要帳號或金鑰，使用者也不必填自己的 email（不送 `email`、`_replyto` 欄位，所以信上沒有使用者的地址）。
//! 第一次送出時 FormSubmit 會寄一封啟用信給開發者，按信裡的「Activate Form」之後才開始轉寄（[`Failure::NeedsActivation`]）；
//! 啟用後可以把 [`ENDPOINT`] 的信箱換成 FormSubmit 給的隨機代碼，原始碼裡就看不到信箱。
//!
//! 信裡只有使用者寫的內容，加上 Stillfeather 版本、Windows 組建編號與介面語言（方便重現問題）；
//! 不附帳號名稱、電腦名稱、檔案或資料夾路徑。實際送出在 win/settings_dialog.rs（背景執行緒，用 WinHTTP）。

use crate::json;

/// 寄到哪裡（FormSubmit 的 AJAX 端點，最後一段是收件信箱或啟用後拿到的代碼）
pub const ENDPOINT: &str = "https://formsubmit.co/ajax/pity0125@gmail.com";
/// 備用的回報管道：GitHub 的新增問題頁面（擔心信沒寄到時；需要 GitHub 帳號）
pub const ISSUES_URL: &str = "https://github.com/Pity0125/Stillfeather/issues/new";
/// 送出時的 Referer：FormSubmit 拒收沒有來源網頁的送出，用 Stillfeather 的專案頁
pub const REFERER: &str = "https://github.com/Pity0125/Stillfeather";
/// 一次最多幾個字
pub const MAX_CHARS: usize = 4000;
/// 內容送出後等回應最多幾毫秒。FormSubmit 收到後先寄信，常常要 20 秒以上才回應；時間到還沒回應就當成送到了
/// （內容已經整個送到伺服器，實際上信都有寄到），使用者不必一直等。在這段時間內回應「要啟用」或錯誤時照樣說明
pub const REPLY_WAIT_MS: u32 = 8_000;

/// 整理要送出的內容：去掉前後空白、換行統一成 `\n`；空的回傳 None，太長的截到 [`MAX_CHARS`] 個字
pub fn clean(text: &str) -> Option<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    Some(t.chars().take(MAX_CHARS).collect())
}

/// 送出的 JSON：信的主旨、內容，以及版本、Windows 組建編號、介面語言
pub fn payload(message: &str, version: &str, windows_build: u32, lang: crate::i18n::Lang) -> String {
    use crate::i18n::Lang;
    let fields = [
        ("_subject", format!("Stillfeather 意見回報（{version}）")),
        ("_template", "table".to_string()),
        ("_captcha", "false".to_string()),
        ("message", message.to_string()),
        ("version", version.to_string()),
        ("windows", format!("Windows build {windows_build}")),
        ("language", match lang {
            Lang::Traditional => "繁體中文",
            Lang::Simplified => "简体中文",
            Lang::English => "English",
            Lang::Japanese => "日本語",
        }
        .to_string()),
    ];
    let body = fields.iter().map(|(k, v)| format!("{}:{}", json::quote(k), json::quote(v))).collect::<Vec<_>>().join(",");
    format!("{{{body}}}")
}

/// 沒有送出的原因
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// 回報信箱還沒啟用（開發者要先按啟用信裡的連結）
    NeedsActivation,
    /// 服務回了錯誤：它的說明，或 HTTP 狀態碼
    Rejected(String),
}

/// 看 FormSubmit 的回應：`{"success":"true", ...}`（字串或布林）是送出了
pub fn outcome(status: u32, body: &str) -> Result<(), Failure> {
    let value = json::parse(body).ok();
    let field = |k: &str| value.as_ref().and_then(|v| v.get(k)).cloned();
    let success = match field("success") {
        Some(json::Value::Bool(b)) => Some(b),
        Some(json::Value::Str(s)) => Some(s.eq_ignore_ascii_case("true")),
        _ => None,
    };
    let message = match field("message") {
        Some(json::Value::Str(s)) => s,
        _ => String::new(),
    };
    if (200..300).contains(&status) && success != Some(false) && (success == Some(true) || value.is_some()) {
        return Ok(());
    }
    if message.to_ascii_lowercase().contains("activat") {
        return Err(Failure::NeedsActivation);
    }
    if !message.is_empty() {
        return Err(Failure::Rejected(message));
    }
    Err(Failure::Rejected(format!("HTTP {status}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_what_the_user_typed() {
        assert_eq!(clean("  \r\n  "), None);
        assert_eq!(clean("第一行\r\n第二行\r\n").as_deref(), Some("第一行\n第二行"));
        assert_eq!(clean(&"字".repeat(MAX_CHARS + 50)).map(|s| s.chars().count()), Some(MAX_CHARS));
    }

    #[test]
    fn payload_is_json_without_the_users_address() {
        use crate::i18n::Lang;
        let p = payload("希望可以 \"批次\" 改名\n謝謝", "0.2.2", 26100, Lang::Traditional);
        let v = json::parse(&p).expect("要是合法的 JSON");
        let get = |k: &str| match v.get(k) {
            Some(json::Value::Str(s)) => s.clone(),
            other => panic!("{k}: {other:?}"),
        };
        assert_eq!(get("message"), "希望可以 \"批次\" 改名\n謝謝");
        assert_eq!(get("version"), "0.2.2");
        assert_eq!(get("windows"), "Windows build 26100");
        assert_eq!(get("language"), "繁體中文");
        assert!(get("_subject").contains("0.2.2"));
        // 不送使用者的 email：FormSubmit 會把 email／_replyto 當成回信地址
        assert!(v.get("email").is_none() && v.get("_replyto").is_none());
        assert!(payload("x", "1.0.0", 1, Lang::English).contains("English"));
        // 使用者寫的內容照原樣，不轉成简体
        let p = payload("資料夾", "1.0.0", 1, Lang::Simplified);
        assert!(p.contains("简体中文") && p.contains("資料夾"));
    }

    #[test]
    fn reads_formsubmit_responses() {
        assert_eq!(outcome(200, r#"{"success":"true","message":"The form was submitted successfully."}"#), Ok(()));
        assert_eq!(outcome(200, r#"{"success":true}"#), Ok(()));
        assert_eq!(
            outcome(200, r#"{"success":"false","message":"This form needs Activation. We've sent you an email containing an 'Activate Form' link."}"#),
            Err(Failure::NeedsActivation)
        );
        assert_eq!(outcome(200, r#"{"success":"false","message":"Too many requests"}"#), Err(Failure::Rejected("Too many requests".into())));
        assert_eq!(outcome(500, "<html>oops</html>"), Err(Failure::Rejected("HTTP 500".into())));
        // 200 但看不懂的回應：不當成送出了（免得使用者以為寄到了）
        assert_eq!(outcome(200, "<html>ok</html>"), Err(Failure::Rejected("HTTP 200".into())));
    }
}
