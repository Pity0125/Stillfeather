//! 剪貼簿裡沒有檔案、卻有圖片或文字時，Ctrl+V 直接存成檔案（見 win/app/fileactions.rs 的 `paste_content`）：
//! 圖片存成「螢幕擷取畫面 2026-12-06 160212.png」，文字存成 .txt，一行網址存成網際網路捷徑（.url）。
//! 這裡是不碰 Windows 的部分：判斷文字是不是網址、取檔名、檔案內容，以及把剪貼簿的 DIB 轉成像素。

/// 剪貼簿的文字要存成什麼
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextKind {
    /// 只有一個 http(s) 網址（前後的空白不算）：存成 .url 捷徑
    Url(String),
    /// 其他文字：存成 .txt
    Text,
}

/// 文字是不是一個網址。整段只有一個 http:// 或 https:// 開頭、中間沒有空白的網址才算；
/// 一段文章裡夾著網址仍存成文字檔。
pub fn classify_text(text: &str) -> TextKind {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return TextKind::Text;
    };
    if t.len() <= scheme || t.len() > 2048 || t.chars().any(char::is_whitespace) {
        return TextKind::Text;
    }
    TextKind::Url(t.to_string())
}

/// 檔名不能用的字元（`\ / : * ? " < > |` 與控制字元）換成底線，去掉結尾的點與空白（Windows 會自己拿掉）
pub fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    s.trim_end_matches(['.', ' ']).trim_start().to_string()
}

/// 網址捷徑的檔名（不含 .url）：網址的主機名稱，拿掉開頭的 www.，例如 `https://www.youtube.com/watch?v=1` → `youtube.com`
pub fn url_base_name(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    // 連接埠（[IPv6] 的冒號不算）
    let host = if host.starts_with('[') { host } else { host.split(':').next().unwrap_or(host) };
    let host = host.strip_prefix("www.").unwrap_or(host);
    let name = sanitize(host);
    if name.is_empty() {
        "Link".to_string()
    } else if crate::paths::is_reserved_device_name(&name) {
        // 「con.example.com.url」在 Windows 會被當成主控台裝置，寫進去什麼檔案都不會出現
        format!("_{name}")
    } else {
        name
    }
}

/// .url 檔的內容（Windows 的網際網路捷徑，雙擊用預設瀏覽器開啟）
pub fn url_file(url: &str) -> String {
    format!("[InternetShortcut]\r\nURL={url}\r\n")
}

/// 文字檔的內容：UTF-8（不加 BOM，記事本預設就是 UTF-8），換行統一成 Windows 的 CRLF
pub fn text_file(text: &str) -> Vec<u8> {
    let unix = text.replace("\r\n", "\n").replace('\r', "\n");
    unix.replace('\n', "\r\n").into_bytes()
}

/// 帶時間的名稱，和 Windows 的截圖相同：`螢幕擷取畫面 2026-12-06 160212`
pub fn stamped(prefix: &str, year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> String {
    format!("{prefix} {year:04}-{month:02}-{day:02} {hour:02}{minute:02}{second:02}")
}

/// 第 `n` 個候選檔名：1 是原本的名稱，之後是「名稱 (2).png」「名稱 (3).png」…
pub fn candidate(base: &str, ext: &str, n: u32) -> String {
    if n <= 1 {
        format!("{base}.{ext}")
    } else {
        format!("{base} ({n}).{ext}")
    }
}

/// 剪貼簿的 DIB（CF_DIB 或 CF_DIBV5：資訊標頭加像素）轉成的圖片：由上到下、每個像素 4 位元組（B、G、R、A）
#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// 有透明度（32 位元而且 Alpha 不是全 0 或全 255）
    pub alpha: bool,
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// DIB 轉成像素。支援 24 與 32 位元（BI_RGB，或遮罩是標準 BGRA 順序的 BI_BITFIELDS）；調色盤、壓縮的格式不支援（None）。
/// 32 位元的 Alpha 全是 0 時當成不透明：大多數程式複製的截圖如此，照原樣存會變成全透明的圖。
pub fn dib_to_bgra(dib: &[u8]) -> Option<Pixels> {
    let header = u32_at(dib, 0)? as usize;
    if header < 40 || header > dib.len() {
        return None;
    }
    let width = i32::from_le_bytes(dib.get(4..8)?.try_into().ok()?);
    let height = i32::from_le_bytes(dib.get(8..12)?.try_into().ok()?);
    let bits = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let colors_used = u32_at(dib, 32)? as usize;
    if width <= 0 || height == 0 || width > 32_768 || height.unsigned_abs() > 32_768 {
        return None;
    }
    if bits != 24 && bits != 32 {
        return None;
    }
    let mut offset = header;
    match compression {
        BI_RGB => {}
        BI_BITFIELDS if bits == 32 => {
            // 40 位元組的標頭後面接三個遮罩；V4、V5 的遮罩在標頭裡面
            let masks = if header == 40 { offset } else { 40 };
            let (r, g, b) = (u32_at(dib, masks)?, u32_at(dib, masks + 4)?, u32_at(dib, masks + 8)?);
            if (r, g, b) != (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) {
                return None;
            }
            if header == 40 {
                offset += 12;
            }
        }
        _ => return None,
    }
    offset += colors_used * 4;
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let stride = (w * bits as usize).div_ceil(32) * 4;
    let data = dib.get(offset..offset + stride * h)?;
    let bottom_up = height > 0;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let src_row = if bottom_up { h - 1 - y } else { y };
        let row = &data[src_row * stride..src_row * stride + stride];
        let dst = &mut out[y * w * 4..(y + 1) * w * 4];
        if bits == 32 {
            dst.copy_from_slice(&row[..w * 4]);
        } else {
            for x in 0..w {
                dst[x * 4..x * 4 + 3].copy_from_slice(&row[x * 3..x * 3 + 3]);
                dst[x * 4 + 3] = 255;
            }
        }
    }
    let mut alpha = false;
    if bits == 32 {
        if out.chunks_exact(4).all(|p| p[3] == 0) {
            for p in out.chunks_exact_mut(4) {
                p[3] = 255;
            }
        } else {
            alpha = out.chunks_exact(4).any(|p| p[3] != 255);
        }
    }
    Some(Pixels { width: w as u32, height: h as u32, bgra: out, alpha })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_text() {
        assert_eq!(classify_text("  https://example.com/a?b=1 \r\n"), TextKind::Url("https://example.com/a?b=1".into()));
        assert_eq!(classify_text("HTTP://Example.com"), TextKind::Url("HTTP://Example.com".into()));
        // 夾在文章裡、有空白、只有開頭、其他協定：文字
        assert_eq!(classify_text("看這個 https://example.com"), TextKind::Text);
        assert_eq!(classify_text("https://a.com https://b.com"), TextKind::Text);
        assert_eq!(classify_text("https://"), TextKind::Text);
        assert_eq!(classify_text("ftp://example.com"), TextKind::Text);
        assert_eq!(classify_text("hello"), TextKind::Text);
    }

    #[test]
    fn url_names() {
        assert_eq!(url_base_name("https://www.youtube.com/watch?v=1"), "youtube.com");
        assert_eq!(url_base_name("http://user:pw@example.org:8080/x"), "example.org");
        assert_eq!(url_base_name("https://docs.rs#top"), "docs.rs");
        assert_eq!(url_base_name("https://[::1]:8080/"), "[__1]_8080");
        assert_eq!(url_base_name("https:///path"), "Link");
        assert_eq!(url_base_name("https://con.example.com/"), "_con.example.com");
        assert_eq!(url_base_name("https://console.example.com/"), "console.example.com");
        assert_eq!(url_file("https://a.com"), "[InternetShortcut]\r\nURL=https://a.com\r\n");
    }

    #[test]
    fn names() {
        assert_eq!(stamped("螢幕擷取畫面", 2026, 12, 6, 16, 2, 12), "螢幕擷取畫面 2026-12-06 160212");
        assert_eq!(candidate("a", "png", 1), "a.png");
        assert_eq!(candidate("a", "png", 3), "a (3).png");
        assert_eq!(sanitize("a:b*c?. "), "a_b_c_");
        assert_eq!(text_file("a\nb\r\nc\rd"), b"a\r\nb\r\nc\r\nd".to_vec());
    }

    fn header(w: i32, h: i32, bits: u16, compression: u32) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&40u32.to_le_bytes());
        v.extend_from_slice(&w.to_le_bytes());
        v.extend_from_slice(&h.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(&compression.to_le_bytes());
        v.extend_from_slice(&[0u8; 20]);
        v
    }

    #[test]
    fn dib_24_bottom_up() {
        // 2×2，24 位元一列 6 位元組補到 8；由下往上存
        let mut d = header(2, 2, 24, BI_RGB);
        d.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0, 0]); // 下面那一列
        d.extend_from_slice(&[7, 8, 9, 10, 11, 12, 0, 0]); // 上面那一列
        let p = dib_to_bgra(&d).unwrap();
        assert_eq!((p.width, p.height, p.alpha), (2, 2, false));
        assert_eq!(p.bgra, vec![7, 8, 9, 255, 10, 11, 12, 255, 1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn dib_32_alpha() {
        // 由上往下（高度是負的），Alpha 全是 0：當成不透明
        let mut d = header(1, -2, 32, BI_RGB);
        d.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        let p = dib_to_bgra(&d).unwrap();
        assert_eq!(p.bgra, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(!p.alpha);
        // 有一半透明：保留 Alpha
        let mut d = header(1, -2, 32, BI_RGB);
        d.extend_from_slice(&[1, 2, 3, 255, 4, 5, 6, 0]);
        let p = dib_to_bgra(&d).unwrap();
        assert_eq!(p.bgra, vec![1, 2, 3, 255, 4, 5, 6, 0]);
        assert!(p.alpha);
        // BI_BITFIELDS 的標準遮罩接在 40 位元組的標頭後面
        let mut d = header(1, 1, 32, BI_BITFIELDS);
        d.extend_from_slice(&0x00FF_0000u32.to_le_bytes());
        d.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
        d.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
        d.extend_from_slice(&[9, 8, 7, 255]);
        assert_eq!(dib_to_bgra(&d).unwrap().bgra, vec![9, 8, 7, 255]);
    }

    #[test]
    fn dib_rejects() {
        assert!(dib_to_bgra(&header(2, 2, 8, BI_RGB)).is_none());
        // 像素不夠
        let mut d = header(2, 2, 24, BI_RGB);
        d.extend_from_slice(&[0; 4]);
        assert!(dib_to_bgra(&d).is_none());
        assert!(dib_to_bgra(&[1, 2, 3]).is_none());
    }
}
