//! 側欄左上角的圖示與名稱：可以換成自己的圖片，或整個不顯示（設定的 `ShowBrand`、`CustomLogo`）。
//!
//! 選好的圖片在另一個程序解碼（快速預覽的工作程序，第三方的解碼器出錯也不影響 Stillfeather），
//! 縮到邊長 [`MAX_EDGE`] 以內，存成設定檔旁邊的 [`FILE_NAME`]（下面的簡單格式）：之後啟動時直接讀，
//! 不必再解碼，原本的圖片搬走或刪掉也不影響。這裡是和 Windows 無關的部分：檔案格式、透明度的整理、
//! 在側欄上的大小。

/// 自訂圖示的檔名（在設定檔旁邊）
pub const FILE_NAME: &str = "sidebar-logo.bin";
/// 存下來的圖片最長邊
pub const MAX_EDGE: u32 = 384;
const MAGIC: &[u8; 4] = b"SFL1";

/// 自訂圖示：寬、高與 0xAARRGGBB 像素（未預乘，由上而下）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logo {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl Logo {
    /// 解碼器給的像素整理成可以存的樣子：沒有透明資訊（Alpha 全為 0，例如 JPEG）的當成不透明；
    /// 看起來是預乘過的（每個顏色都不超過 Alpha）就換回未預乘（圖示用的是未預乘的顏色）。
    pub fn from_decoded(width: u32, height: u32, mut pixels: Vec<u32>) -> Option<Logo> {
        if width == 0 || height == 0 || width > MAX_EDGE * 4 || height > MAX_EDGE * 4 || pixels.len() != (width * height) as usize {
            return None;
        }
        let any_alpha = pixels.iter().any(|p| p >> 24 != 0);
        if !any_alpha {
            for p in pixels.iter_mut() {
                *p |= 0xFF00_0000;
            }
        } else {
            let partial = pixels.iter().any(|p| (1..255).contains(&(p >> 24)));
            let premultiplied = pixels.iter().all(|p| {
                let a = p >> 24;
                (p & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && ((p >> 16) & 0xFF) <= a
            });
            if partial && premultiplied {
                for p in pixels.iter_mut() {
                    let a = *p >> 24;
                    if a == 0 {
                        *p = 0;
                        continue;
                    }
                    let un = |c: u32| (c * 255 + a / 2) / a;
                    *p = (a << 24) | (un((*p >> 16) & 0xFF).min(255) << 16) | (un((*p >> 8) & 0xFF).min(255) << 8) | un(*p & 0xFF).min(255);
                }
            }
        }
        Some(Logo { width, height, pixels })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + self.pixels.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        for p in &self.pixels {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Logo> {
        if bytes.len() < 12 || &bytes[0..4] != MAGIC {
            return None;
        }
        let u32_at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let (width, height) = (u32_at(4), u32_at(8));
        if width == 0 || height == 0 || width > MAX_EDGE * 4 || height > MAX_EDGE * 4 || bytes.len() != 12 + (width * height * 4) as usize {
            return None;
        }
        let pixels = bytes[12..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Some(Logo { width, height, pixels })
    }

    /// 在側欄上的大小：高度是 `mark`（和原本的圖示一樣高），寬度照圖片的比例，最寬 `max_w`
    /// （很寬的圖片放不下時整張等比縮小）。回傳（寬, 高）。
    pub fn fit(&self, mark: i32, max_w: i32) -> (i32, i32) {
        if mark <= 0 || max_w <= 0 {
            return (0, 0);
        }
        let w = (mark as f64 * self.width as f64 / self.height as f64).round().max(1.0) as i32;
        if w <= max_w {
            (w, mark)
        } else {
            (max_w, ((max_w as f64 * self.height as f64 / self.width as f64).round() as i32).max(1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let l = Logo { width: 2, height: 1, pixels: vec![0xFF11_2233, 0x8000_0000] };
        assert_eq!(Logo::decode(&l.encode()), Some(l.clone()));
        let mut bad = l.encode();
        bad.pop();
        assert_eq!(Logo::decode(&bad), None);
        assert_eq!(Logo::decode(b"XXXX\x01\0\0\0\x01\0\0\0\0\0\0\0"), None);
        assert_eq!(Logo::decode(b""), None);
    }

    #[test]
    fn decoded_pixels_are_tidied() {
        // JPEG：沒有 Alpha → 不透明
        let l = Logo::from_decoded(2, 1, vec![0x0012_3456, 0x0000_0000]).unwrap();
        assert_eq!(l.pixels, [0xFF12_3456, 0xFF00_0000]);
        // 預乘過的半透明 → 未預乘
        let l = Logo::from_decoded(2, 1, vec![0x8040_4040, 0xFF20_3040]).unwrap();
        assert_eq!(l.pixels[0], 0x8080_8080);
        assert_eq!(l.pixels[1], 0xFF20_3040);
        // 大小不符
        assert!(Logo::from_decoded(2, 2, vec![0; 3]).is_none());
        assert!(Logo::from_decoded(0, 1, vec![]).is_none());
    }

    #[test]
    fn fits_in_the_sidebar() {
        let square = Logo { width: 100, height: 100, pixels: vec![0; 10_000] };
        assert_eq!(square.fit(40, 200), (40, 40));
        let wide = Logo { width: 400, height: 100, pixels: vec![0; 40_000] };
        assert_eq!(wide.fit(40, 200), (160, 40));
        assert_eq!(wide.fit(40, 120), (120, 30));
        let tall = Logo { width: 50, height: 100, pixels: vec![0; 5_000] };
        assert_eq!(tall.fit(40, 200), (20, 40));
        assert_eq!(square.fit(0, 200), (0, 0));
    }
}
