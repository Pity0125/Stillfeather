//! 反鋸齒的圓角與分頁外形：算每個像素被形狀蓋住多少（0～255），再照顏色合成。GDI 的 `RoundRect` 和
//! `FillPath` 不做反鋸齒，圓形按鈕、藥丸和分頁的邊看起來有毛邊；Windows 端（`src/win/smooth.rs`）
//! 直邊照舊用 GDI 填，彎的地方照這裡算的結果疊上去。
//!
//! 座標是連續的：像素 (x, y) 佔 [x, x+1] × [y, y+1]。圓角矩形的外緣就是整個矩形，1 像素的框線往內。

/// 一塊形狀每個像素的覆蓋率，由左到右、由上到下：`.0` 是整個形狀，`.1` 是框線以內（沒有框線時兩者相同）
#[derive(Debug)]
pub struct Mask {
    pub w: i32,
    pub h: i32,
    pub px: Vec<(u8, u8)>,
}

impl Mask {
    fn new(w: i32, h: i32, mut at: impl FnMut(i32, i32) -> (u8, u8)) -> Mask {
        let (w, h) = (w.max(0), h.max(0));
        let mut px = Vec::with_capacity(w as usize * h as usize);
        for y in 0..h {
            for x in 0..w {
                px.push(at(x, y));
            }
        }
        Mask { w, h, px }
    }

    pub fn at(&self, x: i32, y: i32) -> (u8, u8) {
        self.px[(y * self.w + x) as usize]
    }
}

/// 每個像素每一邊取幾個樣本點
const SUB: u32 = 8;

/// 像素 (px, py) 裡有多少比例的樣本點在形狀內（0～255）
fn coverage(px: i32, py: i32, inside: impl Fn(f32, f32) -> bool) -> u8 {
    let mut n = 0;
    for sy in 0..SUB {
        for sx in 0..SUB {
            let x = px as f32 + (sx as f32 + 0.5) / SUB as f32;
            let y = py as f32 + (sy as f32 + 0.5) / SUB as f32;
            n += inside(x, y) as u32;
        }
    }
    ((n * 255 + SUB * SUB / 2) / (SUB * SUB)) as u8
}

fn within(dx: f32, dy: f32, r: f32) -> bool {
    dx * dx + dy * dy <= r * r
}

/// 圓角矩形 `l, t, r, b`，四角是半徑 `rx`、`ry` 的橢圓弧
#[derive(Clone, Copy)]
struct Rounded {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    rx: f32,
    ry: f32,
}

impl Rounded {
    fn contains(&self, x: f32, y: f32) -> bool {
        if x < self.l || x > self.r || y < self.t || y > self.b {
            return false;
        }
        let dx = (self.l + self.rx - x).max(x - (self.r - self.rx)).max(0.0);
        let dy = (self.t + self.ry - y).max(y - (self.b - self.ry)).max(0.0);
        if dx == 0.0 || dy == 0.0 {
            return true;
        }
        (dx / self.rx).powi(2) + (dy / self.ry).powi(2) <= 1.0
    }

    /// 凸形：像素的四個角都在裡面就是整格都在裡面，不必取樣
    fn coverage(&self, x: i32, y: i32) -> u8 {
        let (fx, fy) = (x as f32, y as f32);
        if self.contains(fx, fy) && self.contains(fx + 1.0, fy) && self.contains(fx, fy + 1.0) && self.contains(fx + 1.0, fy + 1.0) {
            return 255;
        }
        coverage(x, y, |px, py| self.contains(px, py))
    }
}

/// 圓角矩形：`w` × `h`，四角橢圓的寬高 `ew`、`eh`（和 GDI `RoundRect` 最後兩個參數的意思一樣）。
/// `border` 為真時另外算往內 1 像素的範圍。
pub fn round_rect(w: i32, h: i32, ew: i32, eh: i32, border: bool) -> Mask {
    let (ew, eh) = (ew.clamp(0, w.max(0)), eh.clamp(0, h.max(0)));
    let (rx, ry) = (ew as f32 / 2.0, eh as f32 / 2.0);
    let outer = Rounded { l: 0.0, t: 0.0, r: w as f32, b: h as f32, rx, ry };
    let inner = Rounded { l: 1.0, t: 1.0, r: w as f32 - 1.0, b: h as f32 - 1.0, rx: (rx - 1.0).max(0.0), ry: (ry - 1.0).max(0.0) };
    Mask::new(w, h, |x, y| {
        let o = outer.coverage(x, y);
        let i = if !border {
            o
        } else if o == 0 || inner.r <= inner.l || inner.b <= inner.t {
            0
        } else {
            inner.coverage(x, y)
        };
        (o, i)
    })
}

/// 分頁的外形：上緣兩個圓角，底下兩側往外彎成喇叭口，底邊開著（接到下面的卡片）。
///
/// 遮罩的第 0 欄是左喇叭口的最外側：左側直邊在第 `flare` 欄，右側直邊（有框線時）在第 `flare + span` 欄，
/// 寬 `span + 2 * flare + 1`、高 `height`。和原本用 GDI 路徑畫的位置相同：有框線時框線的像素中心就是路徑，
/// 沒有框線時右邊少一欄（GDI 的填滿不含右邊界）。喇叭口的最下面一列在遮罩的下一列（分頁列外面）。
pub fn tab(span: i32, height: i32, corner: i32, flare: i32, outline: bool) -> Mask {
    let (rc, rf) = (corner.max(0) as f32, flare.max(0) as f32);
    let d = if outline { 0.5 } else { 0.0 };
    let l = rf;
    let r = rf + span.max(0) as f32 + if outline { 1.0 } else { 0.0 };
    let h = height.max(0) as f32;
    // 喇叭口挖掉的圓（圓心在分頁外側）
    let fy = h - rf + d;
    let (lx, rx) = (l - rf + d, r + rf - d);
    // 上緣圓角
    let cr = rc + d;
    let outer = move |x: f32, y: f32| {
        if y < 0.0 || y > h {
            return false;
        }
        if x < l {
            return y >= fy && x >= l - rf && !within(x - lx, y - fy, rf - d);
        }
        if x > r {
            return y >= fy && x <= r + rf && !within(x - rx, y - fy, rf - d);
        }
        if y < cr {
            if x < l + cr {
                return within(x - (l + cr), y - cr, cr);
            }
            if x > r - cr {
                return within(x - (r - cr), y - cr, cr);
            }
        }
        true
    };
    // 框線以內：上、左、右往內 1 像素，喇叭口的弧往外 1 像素
    let ir = (cr - 1.0).max(0.0);
    let inner = move |x: f32, y: f32| {
        if y < 1.0 || y > h {
            return false;
        }
        if x < l + 1.0 {
            return y >= fy && x >= l - rf && !within(x - lx, y - fy, rf - d + 1.0);
        }
        if x > r - 1.0 {
            return y >= fy && x <= r + rf && !within(x - rx, y - fy, rf - d + 1.0);
        }
        if y < 1.0 + ir {
            if x < l + 1.0 + ir {
                return within(x - (l + 1.0 + ir), y - (1.0 + ir), ir);
            }
            if x > r - 1.0 - ir {
                return within(x - (r - 1.0 - ir), y - (1.0 + ir), ir);
            }
        }
        true
    };
    let w = span.max(0) + 2 * flare.max(0) + 1;
    Mask::new(w, height, |x, y| {
        // 中間那一大塊整格都在裡面，不必取樣
        let (fx, fy) = (x as f32, y as f32);
        if fx >= l + 1.0 && fx + 1.0 <= r - 1.0 && fy >= rc + 1.0 {
            return (255, 255);
        }
        let o = coverage(x, y, outer);
        let i = if !outline {
            o
        } else if o == 0 {
            0
        } else {
            coverage(x, y, inner)
        };
        (o, i)
    })
}

/// 雲朵：寬 `w`、高 `h`，一大一小兩個圓加下面的長圓底。`stroke` 是 0 時是實心的，大於 0 時只留這麼粗的外框
///（側欄的 OneDrive 是實心、iCloud 是空心；清單上「只在雲端」的記號也用它）。
pub fn cloud(w: i32, h: i32, stroke: f32) -> Mask {
    let (wf, hf) = (w as f32, h as f32);
    // 以寬 1、高 0.66 的形狀放大
    let (sx, sy) = (wf, hf / 0.66);
    let k = sx.min(sy);
    let base = Rounded { l: 0.0, t: 0.34 * sy, r: wf, b: hf, rx: 0.16 * k, ry: 0.16 * k };
    let filled = move |x: f32, y: f32| {
        base.contains(x, y) || within(x - 0.56 * sx, y - 0.28 * sy, 0.27 * k) || within(x - 0.29 * sx, y - 0.39 * sy, 0.18 * k)
    };
    // 外框：在形狀裡、但往某個方向走 `stroke` 就出去了
    let ring = move |x: f32, y: f32| {
        filled(x, y)
            && (0..16).any(|i| {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                !filled(x + stroke * a.cos(), y + stroke * a.sin())
            })
    };
    Mask::new(w, h, |x, y| {
        let c = if stroke > 0.0 { coverage(x, y, ring) } else { coverage(x, y, filled) };
        (c, c)
    })
}

/// 打勾：`size` 見方，筆畫粗 `stroke`，兩端和轉角是圓的
pub fn check(size: i32, stroke: f32) -> Mask {
    let s = size as f32;
    let points = [(0.26 * s, 0.52 * s), (0.43 * s, 0.69 * s), (0.75 * s, 0.34 * s)];
    let near = move |x: f32, y: f32| {
        points.windows(2).any(|p| {
            let ((ax, ay), (bx, by)) = (p[0], p[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            within(x - (ax + t * dx), y - (ay + t * dy), stroke / 2.0)
        })
    };
    Mask::new(size, size, |x, y| {
        let c = coverage(x, y, near);
        (c, c)
    })
}

/// 照覆蓋率上色，回傳預乘 alpha 的 0xAARRGGBB。`fill`、`border` 是 0x00RRGGBB。
pub fn pixel((outer, inner): (u8, u8), fill: Option<u32>, border: Option<u32>) -> u32 {
    let (o, i) = (outer as u32, inner.min(outer) as u32);
    let (alpha, fill_part, border_part) = match (fill, border) {
        (Some(_), Some(_)) => (o, i, o - i),
        (Some(_), None) => (o, o, 0),
        (None, Some(_)) => (o - i, 0, o - i),
        (None, None) => return 0,
    };
    let (f, b) = (fill.unwrap_or(0), border.unwrap_or(0));
    let channel = |shift: u32| ((((f >> shift) & 0xFF) * fill_part + ((b >> shift) & 0xFF) * border_part + 127) / 255) << shift;
    (alpha << 24) | channel(16) | channel(8) | channel(0)
}

/// 圖示字：私用區的單一字元（Segoe Fluent Icons、Segoe MDL2 Assets）
pub fn is_icon_glyph(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some('\u{E000}'..='\u{F8FF}'), None))
}

/// 這個顏色（0x00RRGGBB）算淺色嗎（依看起來的亮度）
pub fn is_light(rgb: u32) -> bool {
    let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
    r * 299 + g * 587 + b * 114 >= 128_000
}

/// ClearType 畫在黑底（白字，`light`）或白底（黑字）上的像素換成透明度：紅綠藍三個子像素覆蓋率的平均
pub fn glyph_alpha(pixel: u32, light: bool) -> u8 {
    let sum = ((pixel >> 16) & 0xFF) + ((pixel >> 8) & 0xFF) + (pixel & 0xFF);
    let a = ((sum + 1) / 3) as u8;
    if light {
        a
    } else {
        255 - a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clouds_are_solid_or_hollow_and_checks_are_drawn() {
        let solid = cloud(32, 21, 0.0);
        let hollow = cloud(32, 21, 2.0);
        // 中間：實心蓋滿、空心是透的；角落兩種都沒蓋到
        assert_eq!(solid.at(17, 12).0, 255);
        assert_eq!(hollow.at(17, 12).0, 0);
        assert_eq!(solid.at(0, 0).0, 0);
        assert_eq!(hollow.at(31, 0).0, 0);
        // 底邊：兩種都有
        assert_eq!(solid.at(16, 20).0, 255);
        assert_eq!(hollow.at(16, 20).0, 255);
        // 左右不超出、空心的一定比實心的少
        let sum = |m: &Mask| m.px.iter().map(|p| p.0 as u32).sum::<u32>();
        assert!(sum(&hollow) < sum(&solid) && sum(&hollow) > 0);
        let tick = check(16, 2.0);
        assert!(tick.at(6, 10).0 > 200, "轉角");
        assert_eq!(tick.at(0, 0).0, 0);
    }

    #[test]
    fn icon_glyphs_are_single_private_use_characters() {
        assert!(is_icon_glyph("\u{E72B}"));
        assert!(is_icon_glyph("\u{F8FF}"));
        for text in ["", "a", "資", "\u{E72B}\u{E72A}", "\u{E72B} ", "\u{1F4C1}"] {
            assert!(!is_icon_glyph(text), "{text:?}");
        }
    }

    #[test]
    fn glyph_coverage_averages_the_subpixels() {
        // 黑底白字：沒蓋到是 0、蓋滿是 255，紅藍邊平均掉
        assert_eq!(glyph_alpha(0x000000, true), 0);
        assert_eq!(glyph_alpha(0xFFFFFF, true), 255);
        assert_eq!(glyph_alpha(0xFF8000, true), 128);
        // 白底黑字反過來
        assert_eq!(glyph_alpha(0xFFFFFF, false), 0);
        assert_eq!(glyph_alpha(0x000000, false), 255);
        assert_eq!(glyph_alpha(0x0080FF, false), 127);
        assert!(is_light(0xFFFFFF) && is_light(0xD9D6D2));
        assert!(!is_light(0x000000) && !is_light(0x2E2A27) && !is_light(0x0000FF));
    }

    fn area(m: &Mask, pick: impl Fn((u8, u8)) -> u8) -> f64 {
        m.px.iter().map(|&p| pick(p) as f64 / 255.0).sum()
    }

    #[test]
    fn circle_has_soft_edges_and_the_right_area() {
        for d in [8, 17, 24, 36, 48] {
            let m = round_rect(d, d, d, d, true);
            let r = d as f64 / 2.0;
            assert!((area(&m, |p| p.0) - std::f64::consts::PI * r * r).abs() < 0.02 * r * r, "直徑 {d}");
            let ring = std::f64::consts::PI * (r * r - (r - 1.0) * (r - 1.0));
            assert!((area(&m, |p| p.0 - p.1) - ring).abs() < 0.06 * ring, "直徑 {d} 的框線");
            // 邊緣有中間值（反鋸齒），四個角落是空的，中間是滿的
            assert!(m.px.iter().any(|p| p.0 > 0 && p.0 < 255));
            assert_eq!(m.at(0, 0), (0, 0));
            assert_eq!(m.at(d / 2, d / 2), (255, 255));
        }
    }

    #[test]
    fn round_rect_is_symmetric_and_keeps_straight_edges_sharp() {
        let (w, h) = (40, 26);
        let m = round_rect(w, h, 14, 14, true);
        for y in 0..h {
            for x in 0..w {
                assert_eq!(m.at(x, y), m.at(w - 1 - x, y), "左右對稱 ({x}, {y})");
                assert_eq!(m.at(x, y), m.at(x, h - 1 - y), "上下對稱 ({x}, {y})");
                assert!(m.at(x, y).1 <= m.at(x, y).0);
            }
        }
        // 直邊上的像素：框線整格是滿的，往內一格就全是底色
        for x in 7..w - 7 {
            assert_eq!(m.at(x, 0), (255, 0));
            assert_eq!(m.at(x, 1), (255, 255));
        }
        for y in 7..h - 7 {
            assert_eq!(m.at(0, y), (255, 0));
            assert_eq!(m.at(1, y), (255, 255));
        }
    }

    /// Windows 端只算四個角（拼成一張小圖），其他直接填：小圖的角要和整塊的角一模一樣
    #[test]
    fn corners_do_not_depend_on_the_rect_size() {
        for (ew, border) in [(6, false), (12, true), (18, true), (19, false)] {
            let c = (ew + 1) / 2;
            let small = round_rect(2 * c, 2 * c, ew, ew, border);
            let big = round_rect(120, 60, ew, ew, border);
            for y in 0..c {
                for x in 0..c {
                    assert_eq!(small.at(x, y), big.at(x, y), "左上 ew={ew}");
                    assert_eq!(small.at(c + x, y), big.at(120 - c + x, y), "右上 ew={ew}");
                    assert_eq!(small.at(x, c + y), big.at(x, 60 - c + y), "左下 ew={ew}");
                    assert_eq!(small.at(c + x, c + y), big.at(120 - c + x, 60 - c + y), "右下 ew={ew}");
                }
            }
        }
    }

    #[test]
    fn tiny_and_square_shapes() {
        assert_eq!(round_rect(0, 10, 4, 4, true).px.len(), 0);
        assert_eq!(round_rect(-3, -3, 4, 4, false).px.len(), 0);
        for m in [round_rect(1, 1, 8, 8, true), round_rect(2, 30, 8, 8, true), round_rect(5, 3, 8, 8, false)] {
            assert!(m.px.iter().all(|p| p.1 <= p.0));
        }
        // 沒有圓角就是整塊矩形
        let square = round_rect(6, 4, 0, 0, true);
        assert!(square.px.iter().all(|p| p.0 == 255));
        assert_eq!(square.at(0, 0), (255, 0));
        assert_eq!(square.at(1, 1), (255, 255));
    }

    #[test]
    fn tab_has_rounded_top_flared_bottom_and_open_base() {
        let (span, height, rc, rf) = (120, 31, 8, 7);
        let m = tab(span, height, rc, rf, true);
        assert_eq!((m.w, m.h), (span + 2 * rf + 1, height));
        assert!(m.px.iter().all(|p| p.1 <= p.0));
        for y in 0..m.h {
            for x in 0..m.w {
                assert_eq!(m.at(x, y), m.at(m.w - 1 - x, y), "左右對稱 ({x}, {y})");
            }
        }
        // 上緣和側邊是框線，裡面是底色
        assert_eq!(m.at(m.w / 2, 0), (255, 0));
        assert_eq!(m.at(m.w / 2, 1), (255, 255));
        assert_eq!(m.at(rf, height / 2), (255, 0));
        assert_eq!(m.at(rf + 1, height / 2), (255, 255));
        assert_eq!(m.at(rf + span, height / 2), (255, 0));
        // 側邊外面是空的，上面兩個角落是圓的
        assert_eq!(m.at(0, height / 2), (0, 0));
        assert_eq!(m.at(rf, 0), (0, 0));
        // 底邊開著：最下面一列中間沒有框線；喇叭口往外伸
        assert_eq!(m.at(m.w / 2, height - 1), (255, 255));
        assert!(m.at(rf - 1, height - 1).0 == 255);
        assert!(m.at(1, height - 1).0 > 0);
        // 沒有框線時右邊少一欄
        let plain = tab(span, height, rc, rf, false);
        assert_eq!(plain.at(rf + span - 1, height / 2), (255, 255));
        assert_eq!(plain.at(rf + span, height / 2), (0, 0));
        assert!(plain.px.iter().all(|p| p.0 == p.1));
    }

    #[test]
    fn colours_are_premultiplied() {
        let fill = 0x0012_80F0;
        let border = 0x00FF_FFFF;
        assert_eq!(pixel((255, 255), Some(fill), Some(border)), 0xFF12_80F0);
        assert_eq!(pixel((255, 0), Some(fill), Some(border)), 0xFFFF_FFFF);
        assert_eq!(pixel((0, 0), Some(fill), Some(border)), 0);
        assert_eq!(pixel((128, 128), Some(fill), None), 0x8009_4078);
        assert_eq!(pixel((255, 255), None, Some(border)), 0);
        assert_eq!(pixel((200, 50), None, Some(border)), 0x9696_9696);
        assert_eq!(pixel((200, 200), None, None), 0);
        for o in 0..=255u8 {
            for i in [0, o / 3, o / 2, o] {
                let p = pixel((o, i), Some(fill), Some(border));
                let a = p >> 24;
                assert!([16, 8, 0].iter().all(|s| (p >> s) & 0xFF <= a), "o={o} i={i}");
            }
        }
    }
}
