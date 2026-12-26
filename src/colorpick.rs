//! 選色視窗（設定 › 個人化 › 主題與顏色 › 自訂顏色的「選色…」）和 Windows 無關的部分：
//! HSV 與 RGB 的換算、色碼的解析、最近用過的顏色。介面在 `src/win/colorpick.rs`。
//!
//! 色相（H）是 0～360 度，飽和度（S）與明度（V）是 0～1 的小數：介面上的色盤每個像素對應一個值，
//! 鍵盤一次只動 1/255，比只能在 0～240 之間跳的 Windows 選色視窗細。

use crate::themes::Rgb;

/// 最近用過的顏色最多記幾個
pub const RECENT_MAX: usize = 16;

/// RGB → (色相 0～360, 飽和度 0～1, 明度 0～1)。灰色（飽和度 0）的色相是 0。
pub fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

/// (色相, 飽和度, 明度) → RGB（四捨五入）
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let q = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (q(r), q(g), q(b))
}

/// 色碼：`#RRGGBB`、`RRGGBB`、`#RGB`、`RGB`（前後的空白不算，大小寫都可以）
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let t = text.trim();
    let hex = t.strip_prefix('#').unwrap_or(t);
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        6 => Some((v(&hex[0..2])?, v(&hex[2..4])?, v(&hex[4..6])?)),
        3 => {
            let d = |i: usize| v(&hex[i..i + 1]).map(|n| n * 17);
            Some((d(0)?, d(1)?, d(2)?))
        }
        _ => None,
    }
}

/// `#RRGGBB`（大寫）
pub fn to_hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

/// 把剛選的顏色放到最近用過的最前面（同一個顏色不重複，最多 RECENT_MAX 個）
pub fn remember(recent: &mut Vec<Rgb>, c: Rgb) {
    recent.retain(|x| *x != c);
    recent.insert(0, c);
    recent.truncate(RECENT_MAX);
}

/// 色盤上的位置（0～1）往某個方向移動 `steps` 格（一格 1/255），不超出範圍
pub fn nudge(value: f32, steps: i32) -> f32 {
    (value + steps as f32 / 255.0).clamp(0.0, 1.0)
}

/// 色相移動 `degrees` 度（繞一圈回來）
pub fn nudge_hue(h: f32, degrees: i32) -> f32 {
    (h + degrees as f32).rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_every_sampled_color() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let c = (r as u8, g as u8, b as u8);
                    let (h, s, v) = rgb_to_hsv(c);
                    assert!((0.0..360.0).contains(&h) && (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&v));
                    assert_eq!(hsv_to_rgb(h, s, v), c, "{c:?} → {h} {s} {v}");
                }
            }
        }
    }

    #[test]
    fn known_values() {
        assert_eq!(rgb_to_hsv((255, 0, 0)), (0.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), (0, 255, 0));
        assert_eq!(hsv_to_rgb(240.0, 1.0, 0.5), (0, 0, 128));
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(-60.0, 1.0, 1.0), (255, 0, 255));
        // 灰色沒有色相
        assert_eq!(rgb_to_hsv((128, 128, 128)).1, 0.0);
        assert_eq!(hsv_to_rgb(200.0, 0.0, 0.0), (0, 0, 0));
        // 陶土橘
        let (h, s, v) = rgb_to_hsv((232, 150, 118));
        assert!((h - 16.8).abs() < 0.5 && (s - 0.49).abs() < 0.01 && (v - 0.91).abs() < 0.01, "{h} {s} {v}");
    }

    #[test]
    fn hex_codes() {
        assert_eq!(parse_hex("#E89676"), Some((232, 150, 118)));
        assert_eq!(parse_hex(" e89676 "), Some((232, 150, 118)));
        assert_eq!(parse_hex("#fa0"), Some((255, 170, 0)));
        assert_eq!(parse_hex("#E8967"), None);
        assert_eq!(parse_hex("#GG0000"), None);
        assert_eq!(parse_hex(""), None);
        assert_eq!(to_hex((232, 150, 118)), "#E89676");
        assert_eq!(parse_hex(&to_hex((1, 2, 3))), Some((1, 2, 3)));
    }

    #[test]
    fn recent_and_nudges() {
        let mut r = vec![(1, 1, 1), (2, 2, 2)];
        remember(&mut r, (2, 2, 2));
        assert_eq!(r, [(2, 2, 2), (1, 1, 1)]);
        for i in 0..40 {
            remember(&mut r, (i, 0, 0));
        }
        assert_eq!(r.len(), RECENT_MAX);
        assert_eq!(r[0], (39, 0, 0));
        assert_eq!(nudge(1.0, 1), 1.0);
        assert_eq!(nudge(0.0, -10), 0.0);
        assert!((nudge(0.5, 1) - (0.5 + 1.0 / 255.0)).abs() < 1e-6);
        assert_eq!(nudge_hue(359.0, 2), 1.0);
        assert_eq!(nudge_hue(0.0, -10), 350.0);
    }
}
