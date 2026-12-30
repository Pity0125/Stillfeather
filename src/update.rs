//! 自動更新的純邏輯：版本比較、更新資訊（update.json）的解析與檢查、何時再檢查、SHA-256。
//! 網路與執行安裝程式在 `src/win/update.rs`。
//!
//! 發佈方式（見 DEVELOPMENT.md「自動更新」）：每個版本在 GitHub Releases 建立 `v<版本>` 的發行版，
//! 上傳 StillfeatherSetup.exe 與 `build.ps1 -Setup` 產生的 update.json。程式讀取
//! `<repository>/releases/latest/download/update.json`（GitHub 會轉到最新正式版的那一份），
//! 有新版就提醒；下載的安裝程式要大小與 SHA-256 都和 update.json 相符才會執行。
//!
//! update.json 本身另外有簽章（`update.json.sig`，和它放在同一個 Release）：以離線保存的私鑰（ECDSA P-256）
//! 對 update.json 的原始位元組簽章，公鑰（`assets/update-signing-key.txt`）建置時嵌進程式。GitHub 帳號被盜時，
//! 攻擊者可以把安裝程式和 update.json 一起換掉（SHA-256 也跟著換），但做不出簽章，Stillfeather 就不會更新。
//! 驗證本身用 Windows 內建的 CNG（`src/win/update.rs`），這裡只處理格式。

use crate::json::{self, Value};

pub const MANIFEST_FILE: &str = "update.json";
/// 自動檢查的間隔：每天開啟時最多檢查一次
pub const CHECK_INTERVAL_SECS: u64 = 20 * 3600;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// 發佈清單（一版約 15 KB）
pub const MAX_RELEASES_BYTES: u64 = 4 * 1024 * 1024;
/// update.json 的簽章檔：網址是 update.json 的網址加上這個字尾
pub const SIGNATURE_SUFFIX: &str = ".sig";
pub const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;
/// 嵌進程式的公鑰（見 [`public_key`]）
pub const PUBLIC_KEY_FILE: &str = include_str!("../assets/update-signing-key.txt");
/// ECDSA P-256 簽章（IEEE P1363：r 與 s 各 32 位元組，大端序；.NET 的 ECDsaCng.SignData 與 CNG 都用這個格式）
pub const SIGNATURE_LEN: usize = 64;
/// BCRYPT_ECCPUBLIC_BLOB：BCRYPT_ECCKEY_BLOB（魔術數字 "ECS1"、金鑰長度 32）＋ X ＋ Y
pub const PUBLIC_KEY_LEN: usize = 72;
const ECDSA_P256_PUBLIC_MAGIC: [u8; 4] = *b"ECS1";
pub const MAX_SETUP_BYTES: u64 = 256 * 1024 * 1024;
const MAX_NOTES_CHARS: usize = 1200;
const MAX_URL_LEN: usize = 2048;

// ---------------------------------------------------------------- 網址

/// GitHub 專案網址（Cargo.toml 的 `repository`）→ 最新正式版的 update.json 網址。不是 GitHub 專案網址時回傳 None。
pub fn manifest_url(repository: &str) -> Option<String> {
    let (owner, repo) = github_repo(repository)?;
    Some(format!("https://github.com/{owner}/{repo}/releases/latest/download/{MANIFEST_FILE}"))
}

/// 收 Beta 版時讀的發佈清單（GitHub API，新的在前面）：Beta 版以 pre-release 發佈，`releases/latest` 不會指到它
pub fn releases_url(repository: &str) -> Option<String> {
    let (owner, repo) = github_repo(repository)?;
    Some(format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=20"))
}

/// 發佈清單裡版本最新的一個（Beta 與正式版都算）的 update.json 網址；沒有附 update.json 的略過。
/// 讀不懂清單時回傳 Err，沒有可用的版本是 Ok(None)
pub fn newest_release(repository: &str, text: &str) -> Result<Option<String>, String> {
    let bad = || tr!("看不懂 GitHub 的發佈清單。", "Couldn't read the release list from GitHub.", "GitHubのリリース一覧を読み取れませんでした。").to_string();
    let (owner, repo) = github_repo(repository).ok_or_else(bad)?;
    let Ok(Value::Arr(releases)) = json::parse(text) else { return Err(bad()) };
    let newest = releases.iter().filter_map(|r| {
        let Some(Value::Str(tag)) = r.get("tag_name") else { return None };
        // 標籤會放進網址
        let safe = tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
        let draft = matches!(r.get("draft"), Some(Value::Bool(true)));
        let Some(Value::Arr(assets)) = r.get("assets") else { return None };
        let ready = assets.iter().any(|a| matches!(a.get("name"), Some(Value::Str(n)) if n == MANIFEST_FILE));
        (safe && !draft && ready).then_some((Version::parse(tag)?, tag))
    });
    Ok(newest.max_by(|a, b| a.0.cmp(&b.0)).map(|(_, tag)| format!("https://github.com/{owner}/{repo}/releases/download/{tag}/{MANIFEST_FILE}")))
}

fn github_repo(repository: &str) -> Option<(&str, &str)> {
    let r = repository.trim().trim_end_matches('/');
    let r = r.strip_suffix(".git").unwrap_or(r);
    let rest = r.strip_prefix("https://github.com/")?;
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    let valid = |s: &str| !s.is_empty() && s.len() <= 100 && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    (parts.next().is_none() && valid(owner) && valid(repo)).then_some((owner, repo))
}

/// update.json 的簽章檔網址（查詢字串之前加上 `.sig`）
pub fn signature_url(manifest_url: &str) -> String {
    match manifest_url.split_once('?') {
        Some((path, query)) => format!("{path}{SIGNATURE_SUFFIX}?{query}"),
        None => format!("{manifest_url}{SIGNATURE_SUFFIX}"),
    }
}

// ---------------------------------------------------------------- 簽章與公鑰的格式

/// 讀 Base64 文字檔：略過 `#` 開頭的說明與空行，取第一行資料
fn base64_payload(text: &str) -> Option<Vec<u8>> {
    let line = text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))?;
    crate::base64::decode(line)
}

/// update.json.sig：一行 Base64 的 64 位元組簽章
pub fn parse_signature(text: &str) -> Option<[u8; SIGNATURE_LEN]> {
    base64_payload(text)?.try_into().ok()
}

/// 公鑰檔：一行 Base64 的 BCRYPT_ECCPUBLIC_BLOB（P-256）
pub fn parse_public_key(text: &str) -> Option<[u8; PUBLIC_KEY_LEN]> {
    let key: [u8; PUBLIC_KEY_LEN] = base64_payload(text)?.try_into().ok()?;
    (key[..4] == ECDSA_P256_PUBLIC_MAGIC && key[4..8] == 32u32.to_le_bytes()).then_some(key)
}

/// 這一版 Stillfeather 嵌入的公鑰。沒有時（還沒產生金鑰的開發版）不接受任何更新。
pub fn public_key() -> Option<[u8; PUBLIC_KEY_LEN]> {
    parse_public_key(PUBLIC_KEY_FILE)
}

/// 拆開 https 網址：（主機, 連接埠, 路徑與查詢字串）。只接受 https，不接受帳號密碼。
pub fn split_https_url(url: &str) -> Option<(String, u16, String)> {
    if url.len() > MAX_URL_LEN || url.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let rest = url.strip_prefix("https://").or_else(|| url.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &url[8..]))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok().filter(|p| *p != 0)?),
        None => (authority, 443),
    };
    if host.is_empty() || host.len() > 253 || !host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) || host.starts_with(['.', '-']) {
        return None;
    }
    // 片段（# 之後）不送給伺服器
    let tail = tail.split('#').next().unwrap_or("");
    let path = if tail.starts_with('/') { tail.to_string() } else { format!("/{tail}") };
    Some((host.to_ascii_lowercase(), port, path))
}

// ---------------------------------------------------------------- 版本

/// 版本號：`1.2.3`、`v1.2`、`1.2.3-beta.2`（正式版比同號的預覽版新；`+` 之後的組建資訊不比較）
#[derive(Clone, Debug)]
pub struct Version {
    parts: Vec<u64>,
    pre: Vec<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let parts: Vec<u64> = core.split('.').map(|p| if !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None }).collect::<Option<_>>()?;
        if parts.is_empty() || parts.len() > 4 {
            return None;
        }
        let pre: Vec<String> = match pre {
            Some(p) => {
                let ids: Vec<&str> = p.split('.').collect();
                if ids.iter().any(|i| i.is_empty() || !i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
                    return None;
                }
                ids.into_iter().map(str::to_string).collect()
            }
            None => Vec::new(),
        };
        Some(Version { parts, pre })
    }
}

/// Beta 版：四段的版本號（`0.2.9.1`）或預覽版（`0.3.0-beta.1`）。三段以內的是大版本
pub fn is_beta(version: &str) -> bool {
    Version::parse(version).is_some_and(|v| v.parts.len() > 3 || !v.pre.is_empty())
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let n = self.parts.len().max(other.parts.len());
        for i in 0..n {
            let (a, b) = (self.parts.get(i).copied().unwrap_or(0), other.parts.get(i).copied().unwrap_or(0));
            if a != b {
                return a.cmp(&b);
            }
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            _ => {}
        }
        for (a, b) in self.pre.iter().zip(&other.pre) {
            let ord = match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                (Ok(_), Err(_)) => Ordering::Less,
                (Err(_), Ok(_)) => Ordering::Greater,
                _ => a.cmp(b),
            };
            if ord != Ordering::Equal {
                return ord;
            }
        }
        self.pre.len().cmp(&other.pre.len())
    }
}

/// `1.2` 與 `1.2.0` 是同一個版本
impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for Version {}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// `candidate` 是不是比 `current` 新（任何一個不是有效版本就當作不是）
pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((Version::parse(candidate), Version::parse(current)), (Some(a), Some(b)) if a > b)
}

// ---------------------------------------------------------------- update.json

/// 一個版本的更新資訊
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    /// 安裝程式的下載網址（https）
    pub url: String,
    pub sha256: [u8; 32],
    pub size: u64,
    /// 這一版的更新說明（可以是空的）
    pub notes: String,
    /// 英文的更新說明（`notes_en`，可以沒有）。0.1.2 以前的版本不認得這個欄位，會直接略過
    pub notes_en: String,
    /// 日文的更新說明（`notes_ja`，可以沒有）。0.2.7.1 以前的版本不認得這個欄位，日文介面看到的是英文的
    pub notes_ja: String,
}

impl Manifest {
    /// 要顯示的更新說明：依介面語言選，那個語言沒有寫就用另一個。简体中文由繁體的說明轉換。
    /// 日文介面先用日文的，沒有時用英文的。
    pub fn notes_for(&self, lang: crate::i18n::Lang) -> String {
        use crate::i18n::Lang;
        if lang == Lang::Japanese && !self.notes_ja.is_empty() {
            return self.notes_ja.clone();
        }
        let english_first = matches!(lang, Lang::English | Lang::Japanese);
        let (first, other) = if english_first { (&self.notes_en, &self.notes) } else { (&self.notes, &self.notes_en) };
        let (text, chinese) = if first.is_empty() { (other, english_first) } else { (first, !english_first) };
        if lang == Lang::Simplified && chinese {
            crate::i18n::zhcn::convert(text)
        } else {
            text.clone()
        }
    }
}

/// 解析並檢查 update.json：
/// `{"version":"0.2.0","url":"https://…/StillfeatherSetup.exe","sha256":"<64 個十六進位字元>","size":1773056,"notes":"…","notes_en":"…","notes_ja":"…"}`
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let bad = |what: &str| trf!("更新資訊格式不正確：{what}。", "The update information is invalid: {what}.", "更新情報が無効です: {what}。");
    if text.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(bad(tr!("檔案太大", "the file is too large", "ファイルが大きすぎます")));
    }
    let root = json::parse(text.trim_start_matches('\u{FEFF}')).map_err(|_| bad(tr!("不是有效的 JSON", "it isn't valid JSON", "有効なJSONではありません")))?;
    let string = |key: &str| match root.get(key) {
        Some(Value::Str(s)) => Ok(s.trim().to_string()),
        _ => Err(bad(&trf!("缺少 {key}", "{key} is missing", "{key} がありません"))),
    };
    let version = string("version")?;
    if Version::parse(&version).is_none() {
        return Err(bad(tr!("version 不是有效的版本號", "version isn't a valid version number", "versionは有効なバージョン番号ではありません")));
    }
    let url = string("url")?;
    if split_https_url(&url).is_none() {
        return Err(bad(tr!("url 必須是 https 網址", "url must be an https address", "urlはhttpsアドレスでなければなりません")));
    }
    let sha256 = parse_hex32(&string("sha256")?).ok_or_else(|| bad(tr!("sha256 必須是 64 個十六進位字元", "sha256 must be 64 hexadecimal characters", "sha256は 64 文字の 16 進数である必要があります")))?;
    let size = match root.get("size") {
        Some(Value::Num(n)) if n.fract() == 0.0 && *n >= 1.0 && *n <= MAX_SETUP_BYTES as f64 => *n as u64,
        _ => return Err(bad(tr!("size 必須是安裝程式的位元組數", "size must be the installer's size in bytes", "sizeはインストーラーのサイズ（バイト単位）である必要があります"))),
    };
    let text_field = |key: &str| match root.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::Str(s)) => Ok(clean_notes(s)),
        Some(_) => Err(bad(&trf!("{key} 必須是文字", "{key} must be text", "{key} はテキストである必要があります"))),
    };
    let notes = text_field("notes")?;
    let notes_en = text_field("notes_en")?;
    let notes_ja = text_field("notes_ja")?;
    Ok(Manifest { version, url, sha256, size, notes, notes_en, notes_ja })
}

/// 更新說明：統一換行、去掉控制字元，太長就截斷
fn clean_notes(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MAX_NOTES_CHARS).collect();
    if s.chars().count() > MAX_NOTES_CHARS {
        out.push('…');
    }
    out.trim().to_string()
}

/// 要不要提醒這個版本
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    UpToDate,
    Newer,
    /// 使用者選過「略過這個版本」（手動檢查時不算）
    Skipped,
}

/// `beta`：使用者要收 Beta 版。沒有的話只提醒大版本（發佈 Beta 時忘了勾 pre-release 也不會跳出來）
pub fn offer(current: &str, m: &Manifest, skipped: Option<&str>, manual: bool, beta: bool) -> Offer {
    if !is_newer(&m.version, current) || (!beta && is_beta(&m.version)) {
        Offer::UpToDate
    } else if !manual && skipped.is_some_and(|s| Version::parse(s) == Version::parse(&m.version)) {
        Offer::Skipped
    } else {
        Offer::Newer
    }
}

/// 啟動新的安裝程式做更新的參數：裝回同一個位置，維持原本的捷徑與預設檔案總管設定，完成後重新開啟
pub fn setup_args(install_dir: &str) -> Vec<String> {
    vec!["--update".into(), "--dir".into(), install_dir.into()]
}

// ---------------------------------------------------------------- 狀態（update-state.json）

/// 上次檢查的時間與略過的版本（和設定檔放在同一個資料夾，Rust 版專用）
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Unix 時間（秒）
    pub last_check: Option<u64>,
    pub skipped: Option<String>,
}

impl State {
    /// 讀不懂的內容一律當作沒有記錄（最壞只是多檢查一次）
    pub fn from_json(text: &str) -> State {
        let Ok(root) = json::parse(text) else { return State::default() };
        let last_check = match root.get("LastCheck") {
            Some(Value::Num(n)) if n.fract() == 0.0 && *n >= 0.0 && *n < 1e12 => Some(*n as u64),
            _ => None,
        };
        let skipped = match root.get("SkippedVersion") {
            Some(Value::Str(s)) if Version::parse(s).is_some() => Some(s.trim().to_string()),
            _ => None,
        };
        State { last_check, skipped }
    }

    pub fn to_json(&self) -> String {
        let last = self.last_check.map_or("null".to_string(), |t| t.to_string());
        let skipped = self.skipped.as_deref().map_or("null".to_string(), json::quote);
        format!("{{\n  \"LastCheck\": {last},\n  \"SkippedVersion\": {skipped}\n}}")
    }

    /// 該自動檢查了嗎（從沒檢查過、超過間隔，或時鐘被調回去）
    pub fn due(&self, now: u64) -> bool {
        match self.last_check {
            None => true,
            Some(t) if t > now.saturating_add(3600) => true,
            Some(t) => now - t.min(now) >= CHECK_INTERVAL_SECS,
        }
    }
}

// ---------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// 可以分段餵資料的 SHA-256
pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    used: usize,
    total: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Sha256 { h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: [0; 64], used: 0, total: 0 }
    }
}

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256::default()
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.used > 0 {
            let n = (64 - self.used).min(data.len());
            self.buf[self.used..self.used + n].copy_from_slice(&data[..n]);
            self.used += n;
            data = &data[n..];
            if self.used < 64 {
                return;
            }
            let block = self.buf;
            self.block(&block);
            self.used = 0;
        }
        let mut chunks = data.chunks_exact(64);
        for c in &mut chunks {
            let mut block = [0u8; 64];
            block.copy_from_slice(c);
            self.block(&block);
        }
        let rest = chunks.remainder();
        self.buf[..rest.len()].copy_from_slice(rest);
        self.used = rest.len();
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.total.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        let len_after = (self.used + 1) % 64;
        pad.resize(1 + if len_after <= 56 { 56 - len_after } else { 120 - len_after }, 0);
        pad.extend_from_slice(&bits.to_be_bytes());
        let total = self.total;
        self.update(&pad);
        self.total = total;
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }

    fn block(&mut self, b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b2, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b2) ^ (a & c) ^ (b2 & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b2;
            b2 = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.h.iter_mut().zip([a, b2, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut s = Sha256::new();
    s.update(data);
    s.finish()
}

#[cfg(test)]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_hex32(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_answers() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        let million = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&million)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        // 分段餵入（跨區塊邊界的各種長度）結果相同
        for len in [0usize, 1, 55, 56, 63, 64, 65, 119, 120, 1000] {
            let data: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            let whole = sha256(&data);
            for split in [0, 1, len / 3, len / 2, len.saturating_sub(1)] {
                let split = split.min(len);
                let mut s = Sha256::new();
                s.update(&data[..split]);
                s.update(&data[split..]);
                assert_eq!(s.finish(), whole, "len {len} split {split}");
            }
        }
    }

    #[test]
    fn versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(is_newer("0.10.0", "0.9.0"), "數字比較，不是字串比較");
        assert!(is_newer("1.0.0", "1.0.0-beta.2"));
        assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.2"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0-beta.9"));
        assert!(is_newer("1.0.0-beta", "1.0.0-alpha.5"));
        assert!(is_newer("1.0.0-alpha.1", "1.0.0-alpha"));
        assert!(!is_newer("1.0", "1.0.0"));
        assert!(!is_newer("1.0.0+build5", "1.0.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        for bad in ["", "abc", "1..2", "1.2.3.4.5", "1.-2", "1.2-", "1.2-beta..1", "１.２"] {
            assert!(Version::parse(bad).is_none(), "{bad}");
            assert!(!is_newer(bad, "0.0.1"));
        }
    }

    fn manifest_json(version: &str, url: &str, sha: &str, size: &str, notes: &str) -> String {
        format!(r#"{{"version":"{version}","url":"{url}","sha256":"{sha}","size":{size}{notes}}}"#)
    }

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn manifest_parsing() {
        let ok = manifest_json("0.2.0", "https://github.com/a/b/releases/download/v0.2.0/StillfeatherSetup.exe", SHA, "1773056", r#","notes":"新增 Office 預覽\r\n修正 Win+E""#);
        let m = parse_manifest(&ok).unwrap();
        assert_eq!(m.version, "0.2.0");
        assert_eq!(m.size, 1773056);
        assert_eq!(hex(&m.sha256), SHA);
        assert_eq!(m.notes, "新增 Office 預覽\n修正 Win+E");
        assert_eq!(parse_manifest(&format!("\u{FEFF}{ok}")).unwrap(), m, "開頭的 BOM 沒關係");
        // 沒有英文說明：英文介面也顯示中文的
        assert_eq!(m.notes_en, "");
        use crate::i18n::Lang;
        assert_eq!(m.notes_for(Lang::English), "新增 Office 預覽\n修正 Win+E");
        // 简体中文：繁體的說明轉成简体
        assert_eq!(m.notes_for(Lang::Simplified), "添加 Office 预览\n修正 Win+E");
        // 有英文說明：依介面語言選
        let both = manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes":"新增 Office 預覽","notes_en":"Office preview\r\nWin+E fix""#);
        let m = parse_manifest(&both).unwrap();
        assert_eq!(m.notes_for(Lang::Traditional), "新增 Office 預覽");
        assert_eq!(m.notes_for(Lang::English), "Office preview\nWin+E fix");
        // 沒有日文說明：日文介面顯示英文的
        assert_eq!(m.notes_ja, "");
        assert_eq!(m.notes_for(Lang::Japanese), "Office preview\nWin+E fix");
        // 有日文說明：只有日文介面用它
        let three = manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes":"新增 Office 預覽","notes_en":"Office preview","notes_ja":"Officeのプレビュー\r\nWin+Eの修正""#);
        let m = parse_manifest(&three).unwrap();
        assert_eq!(m.notes_for(Lang::Japanese), "Officeのプレビュー\nWin+Eの修正");
        assert_eq!(m.notes_for(Lang::English), "Office preview");
        assert_eq!(m.notes_for(Lang::Traditional), "新增 Office 預覽");
        // 只有英文說明：中文介面也顯示英文的（總比沒有好）
        let en_only = parse_manifest(&manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes_en":"Office preview""#)).unwrap();
        assert_eq!(en_only.notes_for(Lang::Traditional), "Office preview");
        assert_eq!(en_only.notes_for(Lang::Simplified), "Office preview");
        let bad = [
            manifest_json("x", "https://a/b", SHA, "1", ""),
            manifest_json("0.2.0", "http://github.com/a.exe", SHA, "1", ""),
            manifest_json("0.2.0", "https://user:pw@github.com/a.exe", SHA, "1", ""),
            manifest_json("0.2.0", "https://a/b", &SHA[..63], "1", ""),
            manifest_json("0.2.0", "https://a/b", &SHA.replace('e', "g"), "1", ""),
            manifest_json("0.2.0", "https://a/b", SHA, "0", ""),
            manifest_json("0.2.0", "https://a/b", SHA, "1.5", ""),
            manifest_json("0.2.0", "https://a/b", SHA, "999999999999", ""),
            manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes":5"#),
            manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes_en":["x"]"#),
            manifest_json("0.2.0", "https://a/b", SHA, "1", r#","notes_ja":1"#),
            r#"{"version":"0.2.0"}"#.to_string(),
            "not json".to_string(),
            "x".repeat(70_000),
        ];
        for b in &bad {
            assert!(parse_manifest(b).is_err(), "{}", &b[..b.len().min(80)]);
        }
        let long = manifest_json("0.2.0", "https://a/b", SHA, "1", &format!(r#","notes":"{}""#, "字".repeat(2000)));
        let notes = parse_manifest(&long).unwrap().notes;
        assert_eq!(notes.chars().count(), MAX_NOTES_CHARS + 1);
        assert!(notes.ends_with('…'));
    }

    #[test]
    fn reads_powershell_output() {
        // build.ps1 用 Windows PowerShell 5.1 的 ConvertTo-Json 寫出 update.json：縮排、冒號後兩個空白、& 與 ' 會跳脫
        let text = "{\r\n    \"version\":  \"0.2.0\",\r\n    \"url\":  \"https://github.com/pity0/stillfeather/releases/download/v0.2.0/StillfeatherSetup.exe\",\r\n    \"sha256\":  \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\",\r\n    \"size\":  1773056,\r\n    \"notes\":  \"新增 Office 預覽\\r\\nWin+E \\u0026 設定\\u0027s\"\r\n}";
        let m = parse_manifest(text).unwrap();
        assert_eq!(m.version, "0.2.0");
        assert_eq!(m.size, 1773056);
        assert_eq!(m.notes, "新增 Office 預覽\nWin+E & 設定's");
        assert_eq!(m.url, "https://github.com/pity0/stillfeather/releases/download/v0.2.0/StillfeatherSetup.exe");
    }

    #[test]
    fn offers() {
        let offer = |current, m, skipped, manual| super::offer(current, m, skipped, manual, false);
        let m = parse_manifest(&manifest_json("0.2.0", "https://a/b", SHA, "1", "")).unwrap();
        assert_eq!(offer("0.1.0", &m, None, false), Offer::Newer);
        assert_eq!(offer("0.2.0", &m, None, false), Offer::UpToDate);
        assert_eq!(offer("0.3.0", &m, None, true), Offer::UpToDate);
        assert_eq!(offer("0.1.0", &m, Some("0.2.0"), false), Offer::Skipped);
        assert_eq!(offer("0.1.0", &m, Some("v0.2"), false), Offer::Skipped, "同一個版本的不同寫法");
        assert_eq!(offer("0.1.0", &m, Some("0.2.0"), true), Offer::Newer, "手動檢查不管略過");
        assert_eq!(offer("0.1.0", &m, Some("0.1.5"), false), Offer::Newer, "略過的是舊的版本");
    }

    #[test]
    fn beta_versions() {
        for v in ["0.2.9.1", "v0.2.9.1", "0.3.0-beta.1"] {
            assert!(is_beta(v), "{v}");
        }
        for v in ["0.2.9", "v0.3.0", "1.0", "abc"] {
            assert!(!is_beta(v), "{v}");
        }
        let manifest = |v| parse_manifest(&manifest_json(v, "https://a/b", SHA, "1", "")).unwrap();
        let (beta, big) = (manifest("0.2.9.1"), manifest("0.2.10"));
        for manual in [false, true] {
            assert_eq!(super::offer("0.2.9", &beta, None, manual, false), Offer::UpToDate, "沒勾就不收 Beta");
            assert_eq!(super::offer("0.2.9", &beta, None, manual, true), Offer::Newer);
            // 用著 Beta 的人取消勾選：等下一個大版本
            assert_eq!(super::offer("0.2.9.1", &big, None, manual, false), Offer::Newer);
            assert_eq!(super::offer("0.2.9.1", &manifest("0.2.9"), None, manual, false), Offer::UpToDate, "不會退回舊的大版本");
        }
    }

    #[test]
    fn newest_of_release_list() {
        let repo = "https://github.com/a/b";
        let release = |tag: &str, draft: bool, asset: &str| format!(r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":true,"assets":[{{"name":"StillfeatherSetup.exe"}},{{"name":"{asset}"}}]}}"#);
        let list = |items: &[String]| newest_release(repo, &format!("[{}]", items.join(",")));
        let url = |tag: &str| Ok(Some(format!("https://github.com/a/b/releases/download/{tag}/update.json")));
        let ok = |tag: &str| release(tag, false, MANIFEST_FILE);
        // 看版本，不看順序；Beta 和大版本一起比
        assert_eq!(list(&[ok("v0.2.9"), ok("v0.2.9.2"), ok("v0.2.9.1")]), url("v0.2.9.2"));
        assert_eq!(list(&[ok("v0.2.9.2"), ok("v0.2.10")]), url("v0.2.10"));
        // 草稿、還沒附上 update.json、標籤不是版本或不能放進網址的略過
        assert_eq!(list(&[ok("v0.2.9"), release("v0.3.0", true, MANIFEST_FILE), release("v0.3.1", false, "x"), ok("nightly"), ok("v0.4.0+/../x")]), url("v0.2.9"));
        assert_eq!(list(&[]), Ok(None));
        assert!(newest_release(repo, "{\"message\":\"rate limit\"}").is_err());
        assert!(newest_release(repo, "nope").is_err());
        assert_eq!(releases_url(repo).as_deref(), Some("https://api.github.com/repos/a/b/releases?per_page=20"));
        assert_eq!(releases_url("https://gitlab.com/a/b"), None);
    }

    /// 以 Python cryptography 產生的測試向量（金鑰只用在這裡，私鑰已丟棄）。Windows 端以 CNG 驗證同一組
    /// （`src/win/update.rs` 的測試），確認 PowerShell／CNG 的格式與這裡一致。
    pub const TEST_PUBLIC_KEY: &str = "RUNTMSAAAAAKIhaqk+jGdemKPYYlgZvYXt5TWX0oE30cuMzkVHQlEqrp+6J1haETlP+qVqzlifHg/kocihCed/nHwiFjX01p";
    pub const TEST_SIGNATURE: &str = "45kBHn6DLlodl/Zqemz8MF3K6iKQi9zsgVldg9DL6xdmQgKSCrjUdviVF4IH8X5IstDnUelVg0dvRCwxMfFvEQ==";
    pub const TEST_MESSAGE: &str = "{\r\n    \"version\":  \"0.2.0\",\r\n    \"url\":  \"https://github.com/Pity0125/Stillfeather/releases/download/v0.2.0/StillfeatherSetup.exe\",\r\n    \"sha256\":  \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\",\r\n    \"size\":  2328064,\r\n    \"notes\":  \"測試向量\"\r\n}";

    #[test]
    fn signature_and_key_formats() {
        let key = parse_public_key(&format!("# 說明\r\n\r\n{TEST_PUBLIC_KEY}\r\n")).unwrap();
        assert_eq!(&key[..8], b"ECS1\x20\0\0\0");
        assert!(parse_signature(TEST_SIGNATURE).is_some());
        assert!(parse_signature(&format!("\u{feff}{TEST_SIGNATURE}\n")).is_some());
        // 長度不對、不是 P-256 公鑰、不是 Base64
        assert!(parse_signature(TEST_PUBLIC_KEY).is_none());
        assert!(parse_public_key(TEST_SIGNATURE).is_none());
        let mut private_magic = crate::base64::decode(TEST_PUBLIC_KEY).unwrap();
        private_magic[3] = b'2';
        assert!(parse_public_key(&crate::base64::encode(&private_magic)).is_none());
        assert!(parse_signature("not base64!").is_none());
        assert!(parse_public_key("# 只有說明\n").is_none());
        // 測試向量就是 update.json 的樣子
        assert!(parse_manifest(TEST_MESSAGE).is_ok());
    }

    #[test]
    fn embedded_key_is_valid_or_missing() {
        // 還沒產生金鑰時檔案只有說明（不接受更新）；有資料的話一定要是有效的 P-256 公鑰
        let has_data = PUBLIC_KEY_FILE.lines().any(|l| !l.trim().is_empty() && !l.trim().starts_with('#'));
        assert_eq!(public_key().is_some(), has_data, "assets/update-signing-key.txt 的公鑰格式不正確");
    }

    #[test]
    fn urls() {
        assert_eq!(manifest_url("https://github.com/pity0/stillfeather").as_deref(), Some("https://github.com/pity0/stillfeather/releases/latest/download/update.json"));
        assert_eq!(signature_url("https://github.com/a/b/releases/latest/download/update.json"), "https://github.com/a/b/releases/latest/download/update.json.sig");
        assert_eq!(signature_url("https://example.com/u.json?x=1"), "https://example.com/u.json.sig?x=1");
        assert_eq!(manifest_url(" https://github.com/pity0/still-feather.git/ ").as_deref(), Some("https://github.com/pity0/still-feather/releases/latest/download/update.json"));
        for bad in ["", "https://gitlab.com/a/b", "http://github.com/a/b", "https://github.com/a", "https://github.com/a/b/c", "https://github.com/../b", "https://github.com/a b/c"] {
            assert_eq!(manifest_url(bad), None, "{bad}");
        }
        assert_eq!(split_https_url("https://github.com/a/b?x=1#frag"), Some(("github.com".into(), 443, "/a/b?x=1".into())));
        assert_eq!(split_https_url("HTTPS://Example.COM:8443"), Some(("example.com".into(), 8443, "/".into())));
        assert_eq!(split_https_url("https://example.com?q"), Some(("example.com".into(), 443, "/?q".into())));
        for bad in ["http://a/b", "https://", "https://a b/", "https://u@h/", "https://h:0/", "https://h:99999/", "https://-h/", "ftp://h/", "https://h/\n"] {
            assert_eq!(split_https_url(bad), None, "{bad:?}");
        }
        assert_eq!(setup_args("C:\\Program Files\\Stillfeather"), ["--update", "--dir", "C:\\Program Files\\Stillfeather"]);
    }

    #[test]
    fn state_and_schedule() {
        let s = State { last_check: Some(1_000_000), skipped: Some("0.2.0".into()) };
        assert_eq!(State::from_json(&s.to_json()), s);
        assert_eq!(State::from_json(&State::default().to_json()), State::default());
        assert_eq!(State::from_json("garbage"), State::default());
        assert_eq!(State::from_json(r#"{"LastCheck":-5,"SkippedVersion":"bad version"}"#), State::default());
        assert!(State::default().due(5));
        assert!(!s.due(1_000_000 + 3600));
        assert!(s.due(1_000_000 + CHECK_INTERVAL_SECS));
        assert!(s.due(10), "時鐘被調回去");
    }
}
