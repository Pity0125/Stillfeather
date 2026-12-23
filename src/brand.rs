//! 側欄左上角的圖示與名稱：可以換成自己的圖片，或整個不顯示（設定的 `ShowBrand`、`CustomLogo`）；
//! 也可以只拿掉「Stillfeather」字樣（`ShowBrandName`），圖示調整大小、稍微移動位置（`LogoSize`、`LogoOffsetX`、
//! `LogoOffsetY`，見 [`header`]）。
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
        fit_size(self.width, self.height, mark, max_w)
    }
}

/// 寬 `width`、高 `height` 的圖片放成高 `mark`、最寬 `max_w`（見 [`Logo::fit`]）
fn fit_size(width: u32, height: u32, mark: i32, max_w: i32) -> (i32, i32) {
    if mark <= 0 || max_w <= 0 || width == 0 || height == 0 {
        return (0, 0);
    }
    let w = (mark as f64 * width as f64 / height as f64).round().max(1.0) as i32;
    if w <= max_w {
        (w, mark)
    } else {
        (max_w, ((max_w as f64 * height as f64 / width as f64).round() as i32).max(1))
    }
}

/// 圖示的大小（百分比，原本的高度是 100）：設定裡的 −、＋ 一次 [`SIZE_STEP`]
pub const SIZE_DEFAULT: u32 = 100;
pub const SIZE_MIN: u32 = 50;
pub const SIZE_MAX: u32 = 300;
pub const SIZE_STEP: u32 = 10;
/// 圖示位置的偏移（邏輯像素，往右、往下是正的）：設定裡的箭頭一次移動 [`NUDGE`]。
/// 這是設定檔能存的範圍；實際能移多少看側欄的空間（[`header`] 再收進來）
pub const NUDGE: i32 = 2;
pub const OFFSET_X_MIN: i32 = -16;
pub const OFFSET_X_MAX: i32 = 480;
pub const OFFSET_Y_MIN: i32 = -16;
pub const OFFSET_Y_MAX: i32 = 40;

/// 標頭的樣子：圖示大小（百分比）、位置的偏移、要不要顯示名稱
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub size: u32,
    pub dx: i32,
    pub dy: i32,
    pub name: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { size: SIZE_DEFAULT, dx: 0, dy: 0, name: true }
    }
}

impl Look {
    /// 收進設定檔能存的範圍（手改設定檔寫了太大的值也不會出問題）
    pub fn clamped(self) -> Look {
        Look { size: self.size.clamp(SIZE_MIN, SIZE_MAX), dx: self.dx.clamp(OFFSET_X_MIN, OFFSET_X_MAX), dy: self.dy.clamp(OFFSET_Y_MIN, OFFSET_Y_MAX), name: self.name }
    }

    /// 大小與位置都是原本的
    pub fn is_default_fit(&self) -> bool {
        self.size == SIZE_DEFAULT && self.dx == 0 && self.dy == 0
    }
}

/// 側欄標頭的尺寸。單位由呼叫的人決定：主視窗用實際像素，設定視窗用邏輯像素（見 [`HeaderSpec::for_sidebar`]）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderSpec {
    /// 標頭的寬度（從圖示原本的左緣到說明按鈕前）與原本的高度
    pub width: i32,
    pub height: i32,
    /// 原本圖示的邊長（大小 100% 時的高度）
    pub mark: i32,
    /// 圖示最多可以往左、往上超出標頭多少（不碰到側欄卡片的圓角）
    pub room: i32,
    /// 圖示和名稱之間的空隙；名稱至少要留的寬度（圖示往右移時不再擠它）
    pub gap: i32,
    pub name_min: i32,
}

impl HeaderSpec {
    /// 寬 `sidebar` 的側欄的標頭（和 `sidebar` 同一個單位）。`s` 把邏輯像素換成那個單位（設定視窗用 `|v| v`）。
    /// 標頭在側欄卡片裡左邊、上面各留 16，右邊 52 是說明按鈕；原本高 44，圖示 40
    pub fn for_sidebar(sidebar: i32, s: impl Fn(i32) -> i32) -> HeaderSpec {
        HeaderSpec { width: sidebar - s(16) - s(52), height: s(60) - s(16), mark: s(40), room: s(16) - s(8), gap: s(10), name_min: s(48) }
    }
}

/// 側欄標頭的版面（相對於標頭的左上角）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 圖示的位置與大小
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// 標頭實際的高度：圖示放大或往下移時變高，下面的資料夾樹跟著往下
    pub height: i32,
    /// 名稱與說明按鈕垂直置中的範圍（上緣, 下緣）：跟著圖示上下移
    pub band: (i32, i32),
    /// 名稱的左緣（不顯示名稱時是 None）：緊接在圖示右邊
    pub name_left: Option<i32>,
    /// 實際用的偏移：設定的值收進側欄放得下的範圍（設定視窗存這個，箭頭按了才一定會動）
    pub dx: i32,
    pub dy: i32,
}

/// 側欄標頭的版面：圖示依大小（百分比）放大縮小（自訂圖片照比例，顯示名稱時最寬到標頭的 55%，
/// 不顯示時可以用整個寬度），垂直置中後依偏移移動。往上、往左最多到側欄卡片的圓角前；往右不超出標頭
/// （顯示名稱時還要留給名稱）；往下或放大時標頭變高。大小 100%、沒有偏移、顯示名稱時和以前完全相同。
/// `look` 的偏移和 `spec` 同一個單位（主視窗先換成實際像素），設定檔能存的範圍由呼叫的人先收好（[`Look::clamped`]）
pub fn header(spec: &HeaderSpec, logo: Option<(u32, u32)>, look: Look) -> Header {
    let size = look.size.clamp(SIZE_MIN, SIZE_MAX);
    let width = spec.width.max(1);
    let target = ((spec.mark.max(1) as i64 * size as i64 + 50) / 100).max(1) as i32;
    let max_w = if look.name { (width * 55 / 100).max(target) } else { width }.min(width);
    let (w, h) = match logo {
        Some((lw, lh)) if lw > 0 && lh > 0 => fit_size(lw, lh, target, max_w),
        _ => {
            let side = target.min(max_w);
            (side, side)
        }
    };
    let natural = spec.height.max(h + (spec.height - spec.mark).max(0));
    let top = (natural - h) / 2;
    let dy = look.dy.max(-(top + spec.room.max(0)));
    let x_max = if look.name { width - w - spec.gap - spec.name_min } else { width - w };
    let dx = look.dx.clamp(-spec.room.max(0), x_max.max(0));
    Header { x: dx, y: top + dy, w, h, height: natural + dy.max(0), band: (dy, natural + dy), name_left: look.name.then_some(dx + w + spec.gap), dx, dy }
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

    /// 以前的版面（標頭高 s(60)-s(16)，圖示 s(40) 置中、名稱從圖示右邊 s(10) 開始，自訂圖片最寬 55%）
    fn old_layout(sidebar: i32, s: impl Fn(i32) -> i32, logo: Option<&Logo>) -> Header {
        let (left, right, top, bottom) = (s(16), sidebar - s(52), s(16), s(60));
        let mark = s(40);
        let (lw, lh) = logo.map_or((mark, mark), |l| l.fit(mark, ((right - left) * 55 / 100).max(mark)));
        let y = (top + bottom - lh) / 2 - top;
        Header { x: 0, y, w: lw, h: lh, height: bottom - top, band: (0, bottom - top), name_left: Some(lw + s(10)), dx: 0, dy: 0 }
    }

    #[test]
    fn default_look_is_the_same_as_before() {
        let scales: [fn(i32) -> i32; 5] = [|v| v, |v| (v * 5 + 2) / 4, |v| (v * 3 + 1) / 2, |v| (v * 7 + 2) / 4, |v| v * 2];
        let wide = Logo { width: 400, height: 100, pixels: vec![0; 40_000] };
        let tall = Logo { width: 30, height: 100, pixels: vec![0; 3_000] };
        let odd = Logo { width: 37, height: 23, pixels: vec![0; 37 * 23] };
        for s in scales {
            for sidebar in [130, 160, 200, 240, 333, 500] {
                let px = s(sidebar);
                let spec = HeaderSpec::for_sidebar(px, s);
                for logo in [None, Some(&wide), Some(&tall), Some(&odd)] {
                    let got = header(&spec, logo.map(|l| (l.width, l.height)), Look::default());
                    assert_eq!(got, old_layout(px, s, logo), "側欄 {sidebar}、{:?}", logo.map(|l| (l.width, l.height)));
                }
            }
        }
    }

    #[test]
    fn bigger_and_smaller() {
        let spec = HeaderSpec::for_sidebar(240, |v| v);
        assert_eq!(spec, HeaderSpec { width: 172, height: 44, mark: 40, room: 8, gap: 10, name_min: 48 });
        // 原本的圖示 200%：80×80，標頭跟著變高（上下各留 2），名稱與說明按鈕對齊圖示中間
        let h = header(&spec, None, Look { size: 200, ..Look::default() });
        assert_eq!((h.x, h.y, h.w, h.h, h.height, h.band), (0, 2, 80, 80, 84, (0, 84)));
        assert_eq!(h.name_left, Some(90));
        // 50%：20×20，標頭維持原本的高度，置中
        let h = header(&spec, None, Look { size: 50, ..Look::default() });
        assert_eq!((h.y, h.w, h.h, h.height), (12, 20, 20, 44));
        // 超出範圍的大小收進 50～300%
        assert_eq!(header(&spec, None, Look { size: 1000, ..Look::default() }).h, 120);
        assert_eq!(header(&spec, None, Look { size: 0, ..Look::default() }).h, 20);
        // 方形的圖示放大到比標頭還寬：縮到標頭的寬度
        let narrow = HeaderSpec::for_sidebar(160, |v| v);
        let h = header(&narrow, None, Look { size: 300, ..Look::default() });
        assert_eq!((h.w, h.h), (92, 92));
    }

    #[test]
    fn hiding_the_name_frees_the_width() {
        let spec = HeaderSpec::for_sidebar(240, |v| v);
        // 很寬的圖片（4:1）：有名稱時最寬 55%（94），不顯示名稱時可以用整個寬度（172）
        let with_name = header(&spec, Some((400, 100)), Look::default());
        assert_eq!((with_name.w, with_name.h), (94, 24));
        let alone = header(&spec, Some((400, 100)), Look { name: false, ..Look::default() });
        assert_eq!((alone.w, alone.h), (160, 40));
        assert_eq!(alone.name_left, None);
        let full = header(&spec, Some((400, 100)), Look { size: 300, name: false, ..Look::default() });
        assert_eq!((full.w, full.h), (172, 43));
    }

    #[test]
    fn moving_stays_inside_the_sidebar() {
        let spec = HeaderSpec::for_sidebar(240, |v| v);
        let at = |dx, dy, name| header(&spec, None, Look { dx, dy, name, ..Look::default() });
        // 往右往下一點
        let h = at(6, 4, true);
        assert_eq!((h.x, h.y, h.dx, h.dy, h.height, h.band, h.name_left), (6, 6, 6, 4, 48, (4, 48), Some(56)));
        // 往上、往左最多到卡片的圓角前（上面原本空 2，再加 8）
        let h = at(-16, -16, true);
        assert_eq!((h.x, h.y, h.dx, h.dy, h.height, h.band), (-8, -8, -8, -10, 44, (-10, 34)));
        // 往右：有名稱時留 48 給名稱；沒有名稱時到標頭的右緣
        assert_eq!(at(400, 0, true).x, 172 - 40 - 10 - 48);
        assert_eq!(at(400, 0, false).x, 172 - 40);
        // 往下：標頭跟著變高（設定檔能存的範圍由 Look::clamped 收；這裡是實際像素，高 DPI 時會超過 40）
        let h = at(0, 30, true);
        assert_eq!((h.dy, h.y, h.height, h.band), (30, 32, 74, (30, 74)));
        assert_eq!(at(0, 80, true).dy, 80);
        // 圖示比可以放的空間還寬：至少留在原本的位置，不會被推到左邊
        let narrow = HeaderSpec { width: 30, ..spec };
        assert_eq!(header(&narrow, None, Look { dx: 10, ..Look::default() }).x, 0);
    }

    #[test]
    fn look_is_clamped_to_what_settings_can_store() {
        let l = Look { size: 5, dx: -999, dy: 999, name: false }.clamped();
        assert_eq!(l, Look { size: SIZE_MIN, dx: OFFSET_X_MIN, dy: OFFSET_Y_MAX, name: false });
        assert!(Look::default().is_default_fit());
        assert!(Look { name: false, ..Look::default() }.is_default_fit());
        assert!(!Look { dx: 2, ..Look::default() }.is_default_fit());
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
