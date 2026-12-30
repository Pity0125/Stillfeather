//! 自訂背景圖（設定 › 個人化 › 背景）：主視窗與開檔視窗後面的圖片。這裡是和 Windows 無關的部分：
//! 設定值的範圍、存下來的圖片檔格式檢查、填滿視窗的裁切位置與模糊；讀圖與繪製在 win/background.rs。
//!
//! 選好的圖片縮到長邊 [`MAX_EDGE`] 以內，存成設定檔旁邊的 [`FILE_NAME`]（JPEG）：不記原本的路徑，
//! 原圖搬走或刪掉都不影響。存的是模糊前的圖，要顯示時才照設定的程度模糊。

/// 背景圖的檔名（在設定檔旁邊）
pub const FILE_NAME: &str = "background.jpg";
/// 存下來的圖片最長邊
pub const MAX_EDGE: u32 = 3840;
/// 存下來的圖片檔最大多少：連同備註（最多 32 MB）、狀態（16 MB）、資料夾檢視（4 MB）一起匯出也不會超過匯出檔的上限（transfer::MAX_FILE_BYTES）
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// 不透明度（百分比）：介面蓋在圖片上的程度，越低圖片越明顯
pub const OPACITY_MIN: u32 = 70;
pub const OPACITY_MAX: u32 = 100;
pub const OPACITY_DEFAULT: u32 = 85;
/// 模糊程度（百分比）：0 是不模糊
pub const BLUR_MAX: u32 = 100;
/// 模糊 100% 時，半徑是視窗長邊的幾分之一（視窗大小不同，看起來一樣模糊）
const BLUR_EDGE_DIVISOR: f32 = 25.0;

/// 裁切時保留圖片的哪一部分：九宮格，由左到右、由上到下
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Align {
    /// 0 左、1 中、2 右
    pub x: u8,
    /// 0 上、1 中、2 下
    pub y: u8,
}

const ALIGN_KEYS: [&str; 9] = ["TopLeft", "Top", "TopRight", "Left", "Center", "Right", "BottomLeft", "Bottom", "BottomRight"];

impl Align {
    pub const CENTER: Align = Align { x: 1, y: 1 };

    /// 九宮格的第幾格（0～8）；超出範圍當成正中
    pub fn from_index(i: usize) -> Align {
        if i < 9 {
            Align { x: (i % 3) as u8, y: (i / 3) as u8 }
        } else {
            Align::CENTER
        }
    }

    pub fn index(self) -> usize {
        self.y.min(2) as usize * 3 + self.x.min(2) as usize
    }

    /// 寫進設定檔的名稱
    pub fn key(self) -> &'static str {
        ALIGN_KEYS[self.index()]
    }

    /// 看不懂的名稱當成正中
    pub fn parse(key: &str) -> Align {
        ALIGN_KEYS.iter().position(|k| *k == key).map_or(Align::CENTER, Align::from_index)
    }
}

/// 設定檔裡和背景圖有關的值
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub enabled: bool,
    pub opacity: u32,
    pub blur: u32,
    pub align: Align,
    /// 圖片鋪到標題列（自己畫標題列，見 win/caption.rs）
    pub title_bar: bool,
    /// 標題列那一條另外的模糊程度；None 是和 `blur` 相同
    pub title_blur: Option<u32>,
}

impl Default for Look {
    fn default() -> Self {
        Look { enabled: false, opacity: OPACITY_DEFAULT, blur: 0, align: Align::CENTER, title_bar: true, title_blur: None }
    }
}

impl Look {
    /// 子視窗的不透明度（0～255，`SetLayeredWindowAttributes` 用）
    pub fn alpha(&self) -> u8 {
        (self.opacity.clamp(OPACITY_MIN, OPACITY_MAX) * 255 / 100) as u8
    }
}

/// 標題列的模糊和背景不同時：最上面 `strip` 列換成 `band`，再往下到 `band` 結束之間慢慢變回原來的圖，不留硬邊
pub fn mix_top(pixels: &mut [u32], band: &[u32], width: usize, strip: usize) {
    if width == 0 {
        return;
    }
    let rows = (band.len() / width).min(pixels.len() / width);
    let fade = rows.saturating_sub(strip) as f32;
    for (y, (row, over)) in pixels.chunks_exact_mut(width).zip(band.chunks_exact(width)).enumerate() {
        if y < strip {
            row.copy_from_slice(over);
            continue;
        }
        let t = 1.0 - (y - strip + 1) as f32 / (fade + 1.0);
        let t = (t * t * (3.0 - 2.0 * t) * 256.0).round() as u32;
        for (a, b) in row.iter_mut().zip(over) {
            let mix = |shift: u32| (((*a >> shift & 0xFF) * (256 - t) + (*b >> shift & 0xFF) * t) >> 8) << shift;
            *a = 0xFF00_0000 | mix(16) | mix(8) | mix(0);
        }
    }
}

/// 標題列取色的高度：貼著標題列的這幾列像素
const TOP_ROWS: usize = 8;

/// 圖片最上緣的平均顏色（像素是 0x??RRGGBB，由上而下）。標題列只能是單一顏色，用它和圖片接得最自然
pub fn top_color(pixels: &[u32], width: usize) -> Option<(u8, u8, u8)> {
    let top = &pixels[..pixels.len().min(width.saturating_mul(TOP_ROWS))];
    if top.is_empty() {
        return None;
    }
    let mean = |shift: u32| ((top.iter().map(|p| (p >> shift & 0xFF) as u64).sum::<u64>() + top.len() as u64 / 2) / top.len() as u64) as u8;
    Some((mean(16), mean(8), mean(0)))
}

/// 等比填滿 `win` 大小的範圍：圖片縮放後的大小，與裁切時左上角要略過多少（像素）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

pub fn cover(image: (u32, u32), win: (u32, u32), align: Align) -> Option<Cover> {
    let ((iw, ih), (ww, wh)) = (image, win);
    if iw == 0 || ih == 0 || ww == 0 || wh == 0 {
        return None;
    }
    // 寬、高各自要放大多少才蓋滿，取大的那一個；不要因為四捨五入少一條邊
    let scaled = |other: u32, side: u32, base: u32| ((other as u64 * side as u64).div_ceil(base as u64)).min(u32::MAX as u64) as u32;
    let (width, height) = if iw as u64 * wh as u64 > ih as u64 * ww as u64 { (scaled(iw, wh, ih).max(ww), wh) } else { (ww, scaled(ih, ww, iw).max(wh)) };
    let skip = |extra: u32, at: u8| (extra as u64 * at.min(2) as u64 / 2) as u32;
    Some(Cover { width, height, x: skip(width - ww, align.x), y: skip(height - wh, align.y) })
}

/// 模糊的做法：先縮成 `1/scale`，在小圖上用半徑 `radius` 模糊，再平滑放大回來（大視窗也很快）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blur {
    pub scale: u32,
    pub radius: u32,
}

/// 視窗長邊是 `edge` 像素、設定 `percent`% 時怎麼模糊；0 是不模糊
pub fn blur(percent: u32, edge: u32) -> Option<Blur> {
    let percent = percent.min(BLUR_MAX);
    if percent == 0 || edge == 0 {
        return None;
    }
    let radius = (edge as f32 / BLUR_EDGE_DIVISOR * percent as f32 / 100.0).max(1.0);
    // 小圖上的半徑留 3 以上，放大回來才平滑
    let scale = ((radius / 3.0) as u32).clamp(1, 8);
    Some(Blur { scale, radius: ((radius / scale as f32).round() as u32).max(1) })
}

/// 模糊一張不透明的圖（0xRRGGBB，由上而下）：橫、直各做三次移動平均，接近高斯模糊。邊緣延伸最外側的像素
pub fn box_blur(pixels: &mut [u32], width: usize, height: usize, radius: u32) {
    if width == 0 || height == 0 || radius == 0 || pixels.len() != width * height {
        return;
    }
    let mut line = vec![0u32; width.max(height)];
    for _ in 0..3 {
        for row in pixels.chunks_exact_mut(width) {
            line[..width].copy_from_slice(row);
            average(&line[..width], radius as usize, |i, v| row[i] = v);
        }
    }
    for _ in 0..3 {
        for x in 0..width {
            for (y, slot) in line[..height].iter_mut().enumerate() {
                *slot = pixels[y * width + x];
            }
            average(&line[..height], radius as usize, |i, v| pixels[i * width + x] = v);
        }
    }
}

fn average(line: &[u32], radius: usize, mut put: impl FnMut(usize, u32)) {
    let channels = |p: u32| [p & 0xFF, (p >> 8) & 0xFF, (p >> 16) & 0xFF];
    let last = line.len() - 1;
    let count = (2 * radius + 1) as u32;
    let mut sum = [0u32; 3];
    let add = |p: u32, sum: &mut [u32; 3]| channels(p).iter().zip(sum.iter_mut()).for_each(|(c, s)| *s += c);
    for i in 0..=2 * radius {
        add(line[i.saturating_sub(radius).min(last)], &mut sum);
    }
    for i in 0..line.len() {
        let v = sum.map(|s| (s + count / 2) / count);
        put(i, v[0] | (v[1] << 8) | (v[2] << 16));
        let out = channels(line[i.saturating_sub(radius)]);
        for (s, c) in sum.iter_mut().zip(out) {
            *s -= c;
        }
        add(line[(i + radius + 1).min(last)], &mut sum);
    }
}

/// 平滑放大（雙線性）：把縮小後模糊的圖放回視窗的大小
pub fn enlarge(small: &[u32], (sw, sh): (usize, usize), out: &mut [u32], (w, h): (usize, usize)) {
    if sw == 0 || sh == 0 || w == 0 || h == 0 || small.len() != sw * sh || out.len() != w * h {
        return;
    }
    // 目標的第 i 個像素落在來源的哪兩個像素之間，以及靠後面那一個多少（0～256）
    let place = |i: usize, from: usize, to: usize| {
        let at = (((2 * i + 1) * from * 128 / to) as i64 - 128).max(0) as usize;
        let first = (at >> 8).min(from - 1);
        (first, (first + 1).min(from - 1), (at & 0xFF) as u32)
    };
    // 兩個顏色依比例混合：紅藍、綠分開算
    let mix = |a: u32, b: u32, t: u32| {
        let rb = ((a & 0xFF00FF) * (256 - t) + (b & 0xFF00FF) * t) >> 8 & 0xFF00FF;
        let g = ((a & 0x00FF00) * (256 - t) + (b & 0x00FF00) * t) >> 8 & 0x00FF00;
        rb | g
    };
    let columns: Vec<_> = (0..w).map(|x| place(x, sw, w)).collect();
    let mut row = vec![0u32; sw];
    for (y, line) in out.chunks_exact_mut(w).enumerate() {
        let (top, bottom, t) = place(y, sh, h);
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = mix(small[top * sw + x], small[bottom * sw + x], t);
        }
        for (slot, (left, right, t)) in line.iter_mut().zip(&columns) {
            *slot = 0xFF00_0000 | mix(row[*left], row[*right], *t);
        }
    }
}

/// 解碼器給的像素變成不透明的 0xFFRRGGBB：透明的部分疊在白色上（沒有透明資訊時 Alpha 全是 0，當成不透明）
pub fn flatten(pixels: &mut [u32]) {
    if pixels.iter().all(|p| p >> 24 == 255) {
        return;
    }
    if pixels.iter().all(|p| p >> 24 == 0) {
        pixels.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        return;
    }
    let premultiplied = pixels.iter().all(|p| (0..3).all(|c| (p >> (c * 8)) & 0xFF <= p >> 24));
    for p in pixels.iter_mut() {
        let a = *p >> 24;
        let mut out = 0xFF00_0000;
        for shift in [0, 8, 16] {
            let c = (*p >> shift) & 0xFF;
            let v = if premultiplied { c + 255 - a } else { (c * a + 255 * (255 - a)) / 255 };
            out |= v.min(255) << shift;
        }
        *p = out;
    }
}

/// 長寬各縮成一半（存成 JPEG 還是太大的圖片用）
pub fn halve(pixels: &[u32], width: usize, height: usize) -> (Vec<u32>, usize, usize) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let at = |dx: usize, dy: usize| pixels[(y * 2 + dy).min(height - 1) * width + (x * 2 + dx).min(width - 1)];
            let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let mut v = 0xFF00_0000;
            for shift in [0, 8, 16] {
                v |= (four.iter().map(|p| (p >> shift) & 0xFF).sum::<u32>() / 4) << shift;
            }
            out.push(v);
        }
    }
    (out, w, h)
}

/// 檔案是不是可以用的背景圖（JPEG、大小在範圍內）：回傳寬、高。匯入的檔案先過這一關才交給解碼器
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > MAX_BYTES || !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    loop {
        if *bytes.get(i)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(i + 1)?;
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let length = u16::from_be_bytes([*bytes.get(i + 2)?, *bytes.get(i + 3)?]) as usize;
        match marker {
            // 影像資料開始了還沒看到大小、或已經結束
            0xD9 | 0xDA => return None,
            // SOF0～SOF15（C4、C8、CC 是別的區段）
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let at = |n: usize| bytes.get(i + n).copied().map(u32::from);
                let (h, w) = ((at(5)? << 8) | at(6)?, (at(7)? << 8) | at(8)?);
                return (w > 0 && h > 0 && w <= MAX_EDGE && h <= MAX_EDGE).then_some((w, h));
            }
            _ if length < 2 => return None,
            _ => i += 2 + length,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn title_blur_fades_into_the_picture() {
        // 原圖全黑、標題列那一條全白：4 列標題列、4 列過渡，之後不動
        let mut p = vec![0xFF00_0000; 2 * 12];
        mix_top(&mut p, &[0xFFFF_FFFF; 2 * 8], 2, 4);
        let rows: Vec<u32> = p.chunks(2).map(|r| r[0] & 0xFF).collect();
        assert!(rows[..4].iter().all(|v| *v == 255) && rows[8..].iter().all(|v| *v == 0), "{rows:?}");
        assert!(rows[3..9].windows(2).all(|w| w[0] > w[1]), "{rows:?}");
        // 視窗比標題列還矮、沒有寬度：不出錯
        mix_top(&mut p[..2], &[0; 16], 2, 4);
        mix_top(&mut [], &[], 0, 4);
    }

    #[test]
    fn title_bar_takes_the_top_edge() {
        // 上緣左半紅、右半藍，下面全白：只看上緣
        let mut p = vec![0xFFFF_FFFF; 4 * 20];
        for (i, c) in p[..4 * TOP_ROWS].iter_mut().enumerate() {
            *c = if i % 4 < 2 { 0xFFFF_0000 } else { 0xFF00_00FF };
        }
        assert_eq!(top_color(&p, 4), Some((128, 0, 128)));
        // 比取色高度還矮的圖、沒有像素
        assert_eq!(top_color(&[0xFF10_2030; 4], 4), Some((0x10, 0x20, 0x30)));
        assert_eq!(top_color(&[], 4), None);
        assert_eq!(top_color(&[0], 0), None);
    }

    /// 只有檔頭的 JPEG：測試大小檢查用
    pub(crate) fn jpeg_header(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC0, 0, 11, 8];
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.extend([1, 1, 0x11, 0]);
        b
    }

    #[test]
    fn covers_the_window() {
        let c = |i, w, a| cover(i, w, Align::from_index(a)).unwrap();
        // 比視窗寬的圖：高度剛好，左右裁掉
        assert_eq!(c((2000, 1000), (1000, 1000), 4), Cover { width: 2000, height: 1000, x: 500, y: 0 });
        assert_eq!(c((2000, 1000), (1000, 1000), 3).x, 0);
        assert_eq!(c((2000, 1000), (1000, 1000), 5).x, 1000);
        // 比視窗高的圖：寬度剛好，上下裁掉
        assert_eq!(c((100, 400), (200, 200), 7), Cover { width: 200, height: 800, x: 0, y: 600 });
        assert_eq!(c((100, 400), (200, 200), 1).y, 0);
        // 除不盡時也要蓋滿
        for win in [(1279, 733), (3, 1000), (1000, 3), (1, 1)] {
            for image in [(1920, 1200), (7, 3), (3, 7)] {
                let c = cover(image, win, Align { x: 2, y: 2 }).unwrap();
                assert!(c.width >= win.0 && c.height >= win.1, "{image:?} {win:?} {c:?}");
                assert_eq!((c.x + win.0, c.y + win.1), (c.width, c.height));
            }
        }
        assert_eq!(cover((0, 5), (5, 5), Align::CENTER), None);
        assert_eq!(cover((5, 5), (5, 0), Align::CENTER), None);
    }

    #[test]
    fn align_names() {
        for i in 0..9 {
            let a = Align::from_index(i);
            assert_eq!((a.index(), Align::parse(a.key())), (i, a));
        }
        assert_eq!(Align::parse("?"), Align::CENTER);
        assert_eq!(Align::from_index(9), Align::CENTER);
    }

    #[test]
    fn opacity_to_alpha() {
        let alpha = |opacity| Look { opacity, ..Look::default() }.alpha();
        assert_eq!((alpha(100), alpha(85), alpha(70), alpha(0), alpha(500)), (255, 216, 178, 178, 255));
    }

    #[test]
    fn blurring() {
        assert_eq!(blur(0, 1280), None);
        assert_eq!(blur(1, 1280), Some(Blur { scale: 1, radius: 1 }));
        let (small, big) = (blur(100, 1280).unwrap(), blur(100, 3840).unwrap());
        assert!(small.scale * small.radius >= 45 && big.scale * big.radius >= 140, "{small:?} {big:?}");
        // 純色不變
        let mut flat = vec![0x204060; 12 * 5];
        box_blur(&mut flat, 12, 5, 4);
        assert!(flat.iter().all(|p| *p == 0x204060));
        // 一條邊界變成漸層，兩端差不多還是原本的顏色
        let mut edge: Vec<u32> = (0..40 * 3).map(|i| if i % 40 < 20 { 0 } else { 0xFF }).collect();
        box_blur(&mut edge, 40, 3, 2);
        assert!(edge[..40].windows(2).all(|w| w[0] <= w[1]));
        assert!(edge[0] == 0 && edge[39] == 0xFF && (100..156).contains(&((edge[19] + edge[20]) / 2)));
        // 半徑比圖片大也不會出錯
        let mut tiny = vec![0, 0xFF];
        box_blur(&mut tiny, 2, 1, 50);
        assert!(tiny.iter().all(|p| (100..156).contains(p)));
    }

    #[test]
    fn enlarging() {
        let mut out = vec![0; 8 * 4];
        enlarge(&[0x102030; 6], (3, 2), &mut out, (8, 4));
        assert!(out.iter().all(|p| *p == 0xFF10_2030));
        // 兩端是原本的顏色，中間漸變
        let mut out = vec![0; 8];
        enlarge(&[0, 0xFF00FF], (2, 1), &mut out, (8, 1));
        assert_eq!((out[0], out[7]), (0xFF00_0000, 0xFFFF_00FF));
        assert!(out.windows(2).all(|w| w[0] <= w[1]) && (100..156).contains(&(out[4] & 0xFF).midpoint(out[3] & 0xFF)));
    }

    #[test]
    fn transparent_parts_become_white() {
        let mut jpeg = vec![0x0012_3456];
        flatten(&mut jpeg);
        assert_eq!(jpeg, [0xFF12_3456]);
        let mut straight = vec![0x0000_0000, 0xFF00_00FF, 0x80FF_0000];
        flatten(&mut straight);
        assert_eq!(straight, [0xFFFF_FFFF, 0xFF00_00FF, 0xFFFF_7F7F]);
        let mut premultiplied = vec![0x0000_0000, 0x8080_0000];
        flatten(&mut premultiplied);
        assert_eq!(premultiplied, [0xFFFF_FFFF, 0xFFFF_7F7F]);
    }

    #[test]
    fn halving() {
        assert_eq!(halve(&[0, 4, 9, 4, 8, 9], 3, 2), (vec![0xFF00_0004], 1, 1));
        assert_eq!(halve(&[7], 1, 1), (vec![0xFF00_0007], 1, 1));
    }

    #[test]
    fn checks_the_file() {
        assert_eq!(jpeg_size(&jpeg_header(3840, 2160)), Some((3840, 2160)));
        assert_eq!(jpeg_size(&jpeg_header(3841, 10)), None);
        assert_eq!(jpeg_size(&jpeg_header(0, 10)), None);
        assert_eq!(jpeg_size(b"\x89PNG\r\n"), None);
        for n in 0..jpeg_header(10, 10).len() - 4 {
            assert_eq!(jpeg_size(&jpeg_header(10, 10)[..n]), None);
        }
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0]), None);
        let mut huge = jpeg_header(10, 10);
        huge.resize(MAX_BYTES + 1, 0);
        assert_eq!(jpeg_size(&huge), None);
    }
}
