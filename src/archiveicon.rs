//! Stillfeather 自己畫的壓縮檔圖示：霧玫瑰色摺角紙張，中間一條拉鍊。
//!
//! 沒裝壓縮軟體的電腦上，Windows 給 .zip 的是「有拉鍊的資料夾」，小圖示看起來就像一般資料夾；
//! 沒有程式認得的格式則是空白檔案。這兩種情況改用這個圖示（判斷見 [`replaces`]），
//! 壓縮軟體自己的圖示和光碟映像的圖示照用。

use crate::category;

/// 紙張、外框、摺角、拉鍊齒、拉鍊布帶（0xRRGGBB）。紙張是「壓縮檔」分類小圓點的顏色（見 theme.rs 的 `category_dot`）。
const FILL: u32 = 0xCC84AC;
const EDGE: u32 = 0xA66089;
const FLAP: u32 = 0xEDCBDD;
const ZIP: u32 = 0xFFFFFF;
const TAPE: u32 = 0xB36F95;

/// 這種副檔名（小寫、不含點）要不要改用自己的圖示。
/// `blank`：Windows 給的是空白檔案圖示（沒有程式認得這種格式）。
/// `source`：登錄的圖示來源，例如 `%SystemRoot%\system32\zipfldr.dll`。
pub fn replaces(ext: &str, blank: bool, source: Option<&str>) -> bool {
    category::is_archive_ext(ext) && (blank || source.is_some_and(is_folder_like))
}

/// Windows 內建的壓縮資料夾圖示（zipfldr.dll、cabview.dll）
fn is_folder_like(source: &str) -> bool {
    let s = source.trim();
    let s = match s.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => path,
        _ => s,
    };
    let name = s.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or_default();
    name.eq_ignore_ascii_case("zipfldr.dll") || name.eq_ignore_ascii_case("cabview.dll")
}

/// size×size 的圖示像素（0xAARRGGBB，未預乘）。
pub fn pixels(size: usize) -> Vec<u32> {
    let n = size as f32;
    let u = n / 16.0;
    // 直的邊緣對齊整數像素，小尺寸才不會糊
    let snap = |v: f32| (v * u).round();
    // 紙張比例跟 Windows 的文件圖示差不多，排在一起大小才一致
    let side = (u * 2.75).floor();
    let (left, right) = (side, n - side);
    let (top, bottom) = (snap(1.0), n - snap(1.0));
    let fold = (u * 3.5).floor().max(2.0);
    let line = (u * 0.5).round().max(1.0);
    let radius = u * 1.2;

    // 點是否在紙張裡（往內縮 inset 像素）；右上角沿斜線摺掉
    let paper = |x: f32, y: f32, inset: f32| {
        let (l, t, r, b) = (left + inset, top + inset, right - inset, bottom - inset);
        if x < l || x > r || y < t || y > b {
            return false;
        }
        let rad = (radius - inset).max(0.0).min((r - l) / 2.0).min((b - t) / 2.0);
        let (dx, dy) = (x - x.clamp(l + rad, r - rad), y - y.clamp(t + rad, b - rad));
        dx * dx + dy * dy <= rad * rad && (x - (right - fold)) - (y - top) <= -inset * std::f32::consts::SQRT_2
    };

    // 拉鍊：中間一條深色布帶、左右交錯的齒，下面是拉鏈頭（滑塊加一片有孔的拉片）
    let mid = (n / 2.0).round();
    let tooth = u.round().max(1.0);
    let reach = snap(1.5).max(1.0);
    let start = top + line;
    let teeth_end = start + ((snap(9.0) - start) / tooth).round() * tooth;
    let slider = (mid - reach, teeth_end, mid + reach, teeth_end + tooth * 2.0);
    let half = (reach * 0.6).round().max(1.0);
    let tab = (mid - half, slider.3, mid + half, snap(13.5));
    let gap = (half - line).max(1.0);
    let hole = (mid - gap, tab.3 - line - tooth * 1.5, mid + gap, tab.3 - line);
    let within = |x: f32, y: f32, r: (f32, f32, f32, f32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
    let zipper = |x: f32, y: f32| {
        if within(x, y, slider) || (within(x, y, tab) && !(size >= 32 && within(x, y, hole))) {
            return Some(ZIP);
        }
        if y < start || y >= teeth_end || x < mid - reach || x >= mid + reach {
            return None;
        }
        let row = ((y - start) / tooth) as u32;
        Some(if (row & 1 == 0) == (x < mid) { ZIP } else { TAPE })
    };

    let color_at = |x: f32, y: f32| {
        if !paper(x, y, 0.0) {
            return None;
        }
        let edge = !paper(x, y, line);
        if x >= right - fold && y <= top + fold && x - (right - fold) <= y - top {
            return Some(if edge || x < right - fold + line || y > top + fold - line { EDGE } else { FLAP });
        }
        Some(if edge { EDGE } else { zipper(x, y).unwrap_or(FILL) })
    };

    // 每個像素取 4×4 個點平均（邊緣平滑）
    const N: u32 = 4;
    (0..size * size)
        .map(|i| {
            let (px, py) = ((i % size) as f32, (i / size) as f32);
            let (mut count, mut rgb) = (0u32, [0u32; 3]);
            for sy in 0..N {
                for sx in 0..N {
                    let at = |p: f32, s: u32| p + (s as f32 + 0.5) / N as f32;
                    if let Some(c) = color_at(at(px, sx), at(py, sy)) {
                        count += 1;
                        for (k, sum) in rgb.iter_mut().enumerate() {
                            *sum += (c >> (16 - 8 * k)) & 0xFF;
                        }
                    }
                }
            }
            if count == 0 {
                return 0;
            }
            let [r, g, b] = rgb.map(|v| (v + count / 2) / count);
            let alpha = (count * 255 + N * N / 2) / (N * N);
            (alpha << 24) | (r << 16) | (g << 8) | b
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_folder_like_and_blank_icons_only() {
        let zipfldr = Some(r"%SystemRoot%\system32\zipfldr.dll");
        assert!(replaces("zip", false, zipfldr));
        assert!(replaces("7z", false, Some(r#""C:\Windows\System32\ZIPFLDR.DLL",-101"#)));
        assert!(replaces("cab", false, Some(r"%SystemRoot%\system32\cabview.dll,0")));
        assert!(replaces("xz", true, None));
        // 壓縮軟體自己的圖示、光碟映像、查不到來源但有圖示：照用系統的
        assert!(!replaces("zip", false, Some(r#""C:\Program Files\Bandizip\icons\zip.ico""#)));
        assert!(!replaces("iso", false, Some(r"%SystemRoot%\System32\imageres.dll,-72")));
        assert!(!replaces("rar", false, None));
        // 不是壓縮檔
        assert!(!replaces("docx", true, None));
        assert!(!replaces("", true, None));
        assert!(!replaces("zipx.bak", false, zipfldr));
    }

    #[test]
    fn draws_a_page_with_a_zipper() {
        for size in [16, 20, 24, 32, 48, 96, 256] {
            let p = pixels(size);
            assert_eq!(p.len(), size * size);
            let at = |x: usize, y: usize| p[y * size + x];
            // 四個角透明，左邊中間是紙張
            assert_eq!(at(0, 0) >> 24, 0, "{size}");
            assert_eq!(at(size - 1, size - 1) >> 24, 0, "{size}");
            assert_eq!(at(size / 4, size / 2), 0xFF00_0000 | FILL, "{size}");
            // 中線上有拉鍊（白色）
            assert!((0..size).any(|y| at(size / 2, y) == 0xFF00_0000 | ZIP), "{size}");
        }
        assert!(pixels(0).is_empty());
        assert_eq!(pixels(1).len(), 1);
    }
}
