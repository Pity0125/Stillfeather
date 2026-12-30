//! 自訂圖示可以直接選的內建圖示：和簡約樣式同一個樣子（淡色圓角方塊裡的單色圖形），圖形都是這裡自己畫的。
//!
//! 圖形由幾個簡單形狀依序加上、挖掉組成，座標是 24 × 24 的格子，要多大就算多大。選好之後存成一般的圖片
//! （見 `customicons`），底色方塊是半透明的，深色、淺色主題都能用。

use crate::brand::Logo;

/// 存下來的邊長：側欄圖示放到最大、螢幕 200% 時也夠
pub const SAVED_EDGE: u32 = 128;
/// 圖形座標的格子
const GRID: f32 = 24.0;
/// 每個像素每一邊取幾個樣本點
const SUB: u32 = 4;
/// 底色方塊的不透明度與圓角（簡約樣式的方塊圓角直徑是邊長的三分之一）
const TILE_ALPHA: f32 = 0.22;
const TILE_RADIUS: f32 = GRID / 6.0;

#[derive(Clone, Copy)]
enum Shape {
    /// 左、上、右、下、圓角半徑
    Rect(f32, f32, f32, f32, f32),
    /// 圓心、橫的半徑、直的半徑
    Oval(f32, f32, f32, f32),
    /// 兩端是圓的線：起點、終點、粗細的一半
    Line(f32, f32, f32, f32, f32),
    Poly(&'static [(f32, f32)]),
    /// 五角星：中心、外圈半徑
    Star(f32, f32, f32),
}

use Shape::{Line, Oval, Poly, Rect, Star};

impl Shape {
    fn contains(&self, x: f32, y: f32) -> bool {
        match *self {
            Rect(l, t, r, b, radius) => {
                if x < l || x > r || y < t || y > b {
                    return false;
                }
                let dx = (l + radius - x).max(x - (r - radius)).max(0.0);
                let dy = (t + radius - y).max(y - (b - radius)).max(0.0);
                dx * dx + dy * dy <= radius * radius || dx == 0.0 || dy == 0.0
            }
            Oval(cx, cy, rx, ry) => ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0,
            Line(x1, y1, x2, y2, half) => {
                let (dx, dy) = (x2 - x1, y2 - y1);
                let along = (((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (x - x1 - along * dx).powi(2) + (y - y1 - along * dy).powi(2) <= half * half
            }
            Poly(points) => in_polygon(points, x, y),
            Star(cx, cy, r) => {
                let points: [(f32, f32); 10] = std::array::from_fn(|i| {
                    let (angle, r) = (i as f32 * std::f32::consts::PI / 5.0, if i % 2 == 0 { r } else { r * 0.45 });
                    (cx + r * angle.sin(), cy - r * angle.cos())
                });
                in_polygon(&points, x, y)
            }
        }
    }
}

fn in_polygon(points: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut last = points[points.len() - 1];
    for &p in points {
        if (p.1 > y) != (last.1 > y) && x < (last.0 - p.0) * (y - p.1) / (last.1 - p.1) + p.0 {
            inside = !inside;
        }
        last = p;
    }
    inside
}

/// 圖形的一步：`true` 加上、`false` 挖掉
type Step = (bool, Shape);

const fn add(s: Shape) -> Step {
    (true, s)
}

const fn cut(s: Shape) -> Step {
    (false, s)
}

const FOLDER_TAB: Step = add(Rect(5.0, 6.4, 11.8, 12.0, 1.5));
const FOLDER_BODY: Step = add(Rect(5.0, 8.4, 19.0, 18.0, 1.7));

/// 圖形，照選圖示的視窗裡的順序
const ART: [&[Step]; 35] = [
    // 資料夾
    &[FOLDER_TAB, FOLDER_BODY],
    // 網路資料夾
    &[add(Rect(6.0, 4.4, 11.4, 9.0, 1.3)), add(Rect(6.0, 6.0, 18.0, 13.8, 1.5)), add(Line(12.0, 13.0, 12.0, 18.0, 0.7)), add(Line(6.2, 18.2, 17.8, 18.2, 0.7)), add(Oval(12.0, 18.2, 1.7, 1.7))],
    // 星號資料夾
    &[FOLDER_TAB, FOLDER_BODY, cut(Star(12.0, 13.4, 3.4))],
    // 愛心資料夾
    &[FOLDER_TAB, FOLDER_BODY, cut(Oval(10.5, 12.2, 1.75, 1.75)), cut(Oval(13.5, 12.2, 1.75, 1.75)), cut(Poly(&[(9.05, 13.2), (12.0, 11.6), (14.95, 13.2), (12.0, 16.4)]))],
    // 封存盒
    &[add(Rect(4.5, 5.5, 19.5, 9.4, 1.2)), add(Rect(5.7, 10.4, 18.3, 18.8, 1.5)), cut(Line(10.2, 13.2, 13.8, 13.2, 0.75))],
    // 公事包
    &[add(Rect(8.6, 5.2, 15.4, 10.0, 1.6)), cut(Rect(10.1, 6.7, 13.9, 10.0, 0.3)), add(Rect(4.5, 8.4, 19.5, 18.6, 1.8)), cut(Line(4.0, 13.2, 20.0, 13.2, 0.45)), add(Rect(10.7, 12.2, 13.3, 14.8, 0.5))],
    // 文件
    &[add(Rect(6.8, 4.5, 17.2, 19.5, 1.7)), cut(Line(9.6, 8.7, 14.4, 8.7, 0.6)), cut(Line(9.6, 12.0, 14.4, 12.0, 0.6)), cut(Line(9.6, 15.3, 12.4, 15.3, 0.6))],
    // 磁碟
    &[add(Rect(4.5, 8.4, 19.5, 15.6, 2.0)), cut(Oval(16.2, 12.0, 1.05, 1.05)), cut(Line(7.8, 12.0, 11.4, 12.0, 0.6))],
    // 網路磁碟
    &[add(Rect(5.0, 5.4, 19.0, 11.8, 1.8)), cut(Oval(15.9, 8.6, 0.95, 0.95)), cut(Line(8.2, 8.6, 11.4, 8.6, 0.55)), add(Line(12.0, 11.8, 12.0, 17.8, 0.7)), add(Line(6.2, 18.0, 17.8, 18.0, 0.7)), add(Oval(12.0, 18.0, 1.7, 1.7))],
    // NAS
    &[add(Rect(6.2, 4.4, 17.8, 19.6, 1.9)), cut(Rect(8.4, 6.8, 15.6, 8.7, 0.5)), cut(Rect(8.4, 10.3, 15.6, 12.2, 0.5)), cut(Oval(12.0, 16.0, 1.15, 1.15))],
    // 伺服器
    &[add(Rect(4.8, 5.2, 19.2, 11.2, 1.7)), add(Rect(4.8, 12.8, 19.2, 18.8, 1.7)), cut(Oval(8.0, 8.2, 0.95, 0.95)), cut(Oval(8.0, 15.8, 0.95, 0.95)), cut(Line(12.6, 8.2, 16.2, 8.2, 0.55)), cut(Line(12.6, 15.8, 16.2, 15.8, 0.55))],
    // 隨身碟
    &[add(Rect(9.2, 4.2, 14.8, 10.0, 0.7)), cut(Rect(10.5, 5.8, 11.5, 7.6, 0.2)), cut(Rect(12.5, 5.8, 13.5, 7.6, 0.2)), add(Rect(7.6, 9.4, 16.4, 19.8, 2.0)), cut(Line(12.0, 13.0, 12.0, 16.2, 0.6))],
    // 光碟
    &[add(Oval(12.0, 12.0, 7.6, 7.6)), cut(Oval(12.0, 12.0, 2.6, 2.6)), add(Oval(12.0, 12.0, 1.0, 1.0))],
    // 雲
    &[add(Oval(8.6, 13.6, 3.8, 3.8)), add(Oval(12.8, 11.0, 4.6, 4.6)), add(Oval(16.4, 14.2, 3.2, 3.2)), add(Rect(8.6, 12.0, 16.4, 17.4, 0.0))],
    // 螢幕
    &[add(Rect(4.4, 5.2, 19.6, 15.6, 1.7)), cut(Rect(6.0, 6.8, 18.0, 14.0, 0.5)), add(Rect(10.9, 15.4, 13.1, 18.4, 0.0)), add(Line(8.8, 18.6, 15.2, 18.6, 0.8))],
    // 筆電
    &[add(Rect(5.8, 6.0, 18.2, 15.4, 1.5)), cut(Rect(7.4, 7.6, 16.6, 13.8, 0.4)), add(Rect(3.8, 16.4, 20.2, 18.4, 1.0))],
    // 手機
    &[add(Rect(7.6, 4.0, 16.4, 20.0, 2.0)), cut(Rect(9.1, 6.2, 14.9, 16.2, 0.4)), cut(Oval(12.0, 18.1, 0.85, 0.85))],
    // 地球
    &[add(Oval(12.0, 12.0, 7.7, 7.7)), cut(Oval(12.0, 12.0, 4.1, 7.8)), add(Oval(12.0, 12.0, 3.0, 7.7)), cut(Line(3.0, 9.4, 21.0, 9.4, 0.5)), cut(Line(3.0, 14.6, 21.0, 14.6, 0.5))],
    // 房子
    &[add(Poly(&[(12.0, 4.2), (20.2, 11.8), (3.8, 11.8)])), add(Rect(6.2, 10.4, 17.8, 19.0, 1.2)), cut(Rect(10.2, 13.6, 13.8, 19.1, 0.4))],
    // 使用者
    &[add(Oval(12.0, 8.4, 3.7, 3.7)), add(Rect(5.4, 13.6, 18.6, 19.4, 2.9))],
    // 相片
    &[add(Rect(4.4, 5.8, 19.6, 18.2, 1.9)), cut(Oval(8.6, 9.6, 1.5, 1.5)), cut(Poly(&[(6.4, 16.4), (10.8, 11.9), (13.0, 14.0), (14.8, 12.4), (17.8, 16.4)]))],
    // 相機
    &[add(Rect(8.8, 5.6, 15.2, 10.0, 1.4)), add(Rect(4.4, 7.8, 19.6, 18.2, 2.0)), cut(Oval(12.0, 12.9, 3.4, 3.4)), add(Oval(12.0, 12.9, 1.9, 1.9))],
    // 音符
    &[add(Oval(8.3, 16.6, 2.6, 2.3)), add(Oval(15.9, 15.0, 2.6, 2.3)), add(Rect(9.4, 7.0, 10.9, 16.6, 0.0)), add(Rect(17.0, 5.6, 18.5, 15.0, 0.0)), add(Poly(&[(9.4, 6.6), (18.5, 4.7), (18.5, 8.0), (9.4, 9.9)]))],
    // 影片
    &[add(Rect(4.4, 6.2, 19.6, 17.8, 2.2)), cut(Poly(&[(10.0, 8.9), (15.4, 12.0), (10.0, 15.1)]))],
    // 遊戲
    &[add(Rect(3.8, 7.4, 20.2, 17.0, 4.6)), cut(Rect(7.8, 9.9, 9.2, 14.5, 0.3)), cut(Rect(6.2, 11.5, 10.8, 12.9, 0.3)), cut(Oval(14.8, 13.6, 1.05, 1.05)), cut(Oval(17.0, 10.9, 1.05, 1.05))],
    // 書
    &[add(Rect(5.8, 4.6, 18.2, 19.4, 1.8)), cut(Rect(8.4, 4.0, 9.3, 20.0, 0.0)), cut(Line(12.0, 8.6, 15.2, 8.6, 0.6))],
    // 程式碼
    &[add(Line(8.4, 8.0, 4.8, 12.0, 0.9)), add(Line(4.8, 12.0, 8.4, 16.0, 0.9)), add(Line(15.6, 8.0, 19.2, 12.0, 0.9)), add(Line(19.2, 12.0, 15.6, 16.0, 0.9)), add(Line(13.4, 6.4, 10.6, 17.6, 0.9))],
    // 下載
    &[add(Line(12.0, 5.4, 12.0, 12.0, 1.1)), add(Poly(&[(7.2, 10.8), (16.8, 10.8), (12.0, 15.8)])), add(Line(6.2, 18.6, 17.8, 18.6, 1.0))],
    // 垃圾桶
    &[add(Rect(9.4, 4.4, 14.6, 8.0, 1.0)), cut(Rect(10.7, 5.6, 13.3, 8.0, 0.2)), add(Line(5.9, 7.2, 18.1, 7.2, 0.8)), add(Rect(6.9, 9.0, 17.1, 19.6, 1.8)), cut(Line(10.3, 11.8, 10.3, 16.8, 0.55)), cut(Line(13.7, 11.8, 13.7, 16.8, 0.55))],
    // 時鐘
    &[add(Oval(12.0, 12.0, 7.7, 7.7)), cut(Line(12.0, 7.6, 12.0, 12.2, 0.8)), cut(Line(12.0, 12.2, 15.0, 14.2, 0.8))],
    // 鎖
    &[add(Oval(12.0, 9.4, 4.4, 4.8)), cut(Oval(12.0, 9.4, 2.8, 3.2)), add(Rect(6.2, 10.6, 17.8, 19.4, 1.9)), cut(Oval(12.0, 14.2, 1.2, 1.2)), cut(Line(12.0, 14.2, 12.0, 16.4, 0.55))],
    // 星星
    &[add(Star(12.0, 12.7, 8.6))],
    // 愛心
    &[add(Oval(8.6, 9.6, 3.9, 3.9)), add(Oval(15.4, 9.6, 3.9, 3.9)), add(Poly(&[(5.55, 12.05), (12.0, 7.6), (18.45, 12.05), (12.0, 19.2)]))],
    // 旗子
    &[add(Line(7.0, 5.2, 7.0, 19.0, 0.85)), add(Poly(&[(7.0, 5.0), (18.8, 5.0), (15.9, 9.1), (18.8, 13.2), (7.0, 13.2)]))],
    // 書籤
    &[add(Poly(&[(7.2, 6.4), (16.8, 6.4), (16.8, 19.6), (12.0, 15.8), (7.2, 19.6)])), add(Rect(7.2, 4.6, 16.8, 9.0, 1.6))],
];

pub const COUNT: usize = ART.len();

/// 顏色（0xRRGGBB）：和位置圖示同一系列
pub const COLORS: [u32; 8] = [0xDAA030, 0xD67634, 0xDE6870, 0xCC609C, 0x8C6CCE, 0x4680C8, 0x2E92BE, 0x707A8C];

/// 圖形的名稱（螢幕閱讀器念的）
pub fn name(art: usize) -> &'static str {
    match art {
        0 => tr!("資料夾", "Folder", "フォルダー"),
        1 => tr!("網路資料夾", "Network folder", "ネットワークフォルダー"),
        2 => tr!("星星資料夾", "Folder with a star", "星付きフォルダー"),
        3 => tr!("愛心資料夾", "Folder with a heart", "ハート付きフォルダー"),
        4 => tr!("收納盒", "Archive box", "収納ボックス"),
        5 => tr!("公事包", "Briefcase", "ブリーフケース"),
        6 => tr!("文件", "Document", "ドキュメント"),
        7 => tr!("磁碟", "Drive", "ドライブ"),
        8 => tr!("網路磁碟", "Network drive", "ネットワークドライブ"),
        9 => "NAS",
        10 => tr!("伺服器", "Server", "サーバー"),
        11 => tr!("隨身碟", "USB stick", "USBメモリ"),
        12 => tr!("光碟", "Disc", "ディスク"),
        13 => tr!("雲", "Cloud", "クラウド"),
        14 => tr!("螢幕", "Monitor", "モニター"),
        15 => tr!("筆電", "Laptop", "ノートPC"),
        16 => tr!("手機", "Phone", "スマートフォン"),
        17 => tr!("地球", "Globe", "地球"),
        18 => tr!("房子", "House", "家"),
        19 => tr!("使用者", "Person", "ユーザー"),
        20 => tr!("相片", "Photo", "写真"),
        21 => tr!("相機", "Camera", "カメラ"),
        22 => tr!("音符", "Music note", "音符"),
        23 => tr!("影片", "Video", "ビデオ"),
        24 => tr!("遊戲", "Game controller", "ゲーム"),
        25 => tr!("書", "Book", "本"),
        26 => tr!("程式碼", "Code", "コード"),
        27 => tr!("下載", "Download", "ダウンロード"),
        28 => tr!("垃圾桶", "Trash can", "ごみ箱"),
        29 => tr!("時鐘", "Clock", "時計"),
        30 => tr!("鎖", "Lock", "鍵"),
        31 => tr!("星星", "Star", "星"),
        32 => tr!("愛心", "Heart", "ハート"),
        33 => tr!("旗子", "Flag", "旗"),
        _ => tr!("書籤", "Bookmark", "ブックマーク"),
    }
}

pub fn color_name(color: usize) -> &'static str {
    match color {
        0 => tr!("黃色", "Yellow", "黄"),
        1 => tr!("橘色", "Orange", "オレンジ"),
        2 => tr!("紅色", "Red", "赤"),
        3 => tr!("粉紅色", "Pink", "ピンク"),
        4 => tr!("紫色", "Purple", "紫"),
        5 => tr!("藍色", "Blue", "青"),
        6 => tr!("青色", "Cyan", "シアン"),
        _ => tr!("灰色", "Gray", "グレー"),
    }
}

/// 最接近 `rgb`（0xRRGGBB）的顏色是第幾個
pub fn nearest_color(rgb: u32) -> usize {
    let part = |c: u32, shift: u32| ((c >> shift) & 0xFF) as i32;
    let far = |c: u32| [16, 8, 0].iter().map(|s| (part(c, *s) - part(rgb, *s)).pow(2)).sum::<i32>();
    (0..COLORS.len()).min_by_key(|i| far(COLORS[*i])).unwrap_or(0)
}

/// 畫出邊長 `edge` 的圖示
pub fn draw(art: usize, color: usize, edge: u32) -> Logo {
    let (steps, rgb) = (ART[art], COLORS[color]);
    let tile = Rect(0.0, 0.0, GRID, GRID, TILE_RADIUS);
    let unit = GRID / (edge * SUB) as f32;
    let mut pixels = Vec::with_capacity((edge * edge) as usize);
    for y in 0..edge {
        for x in 0..edge {
            let (mut on, mut under) = (0u32, 0u32);
            for i in 0..SUB * SUB {
                let (px, py) = (((x * SUB + i % SUB) as f32 + 0.5) * unit, ((y * SUB + i / SUB) as f32 + 0.5) * unit);
                if steps.iter().rev().find(|(_, s)| s.contains(px, py)).is_some_and(|(add, _)| *add) {
                    on += 1;
                } else if tile.contains(px, py) {
                    under += 1;
                }
            }
            let alpha = (on as f32 + under as f32 * TILE_ALPHA) * 255.0 / (SUB * SUB) as f32;
            pixels.push(((alpha.round() as u32) << 24) | rgb);
        }
    }
    Logo { width: edge, height: edge, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::customicons;

    #[test]
    fn every_icon_is_drawn_inside_the_tile() {
        let mut seen = std::collections::HashSet::new();
        for art in 0..COUNT {
            let logo = draw(art, 0, 48);
            let solid = logo.pixels.iter().filter(|p| **p >> 24 == 255).count();
            assert!((150..1400).contains(&solid), "{} 的圖形大小不對：{solid}", name(art));
            // 圖形不碰到方塊的邊
            for i in 0..48 {
                for p in [i, 47 * 48 + i, i * 48, i * 48 + 47] {
                    assert!(logo.pixels[p] >> 24 <= 60, "{} 超出方塊", name(art));
                }
            }
            assert!(seen.insert(logo.pixels), "{} 和別的一樣", name(art));
        }
    }

    #[test]
    fn saved_like_any_other_picture() {
        let logo = draw(0, 3, SAVED_EDGE);
        assert_eq!(customicons::decode(&logo.encode()), Some(logo.clone()));
        // 方塊外面的角落是透明的，方塊是淡的，圖形是實的
        assert_eq!(logo.pixels[0] >> 24, 0);
        assert_eq!(logo.pixels[64], (56 << 24) | COLORS[3]);
        assert_eq!(logo.pixels[72 * 128 + 64], (255 << 24) | COLORS[3]);
    }

    #[test]
    fn names_and_colors() {
        let names: std::collections::HashSet<_> = (0..COUNT).map(name).collect();
        assert_eq!(names.len(), COUNT);
        assert_eq!((0..COLORS.len()).map(color_name).collect::<std::collections::HashSet<_>>().len(), COLORS.len());
        assert_eq!(nearest_color(0x4682CA), 5);
        assert_eq!(nearest_color(0xDAA030), 0);
    }
}
