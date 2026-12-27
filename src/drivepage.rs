//! 「本機」頁：所有磁碟的卡片和剩餘空間。畫面在 win/drives.rs，這裡是和視窗無關的版面、方向鍵與文字。

use crate::format::format_size;

/// 卡片排成幾欄、多大（座標相對於內容的左上角）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub columns: usize,
    pub card_w: i32,
    pub card_h: i32,
    pub gap: i32,
    pub count: usize,
}

/// 方向鍵要移到哪一張卡片
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

impl Grid {
    /// 寬 `width` 裡放得下幾欄（每欄至少 `min_w`）。卡片最寬 `max_w`，視窗很寬時不會拉得很長
    pub fn new(width: i32, count: usize, min_w: i32, max_w: i32, card_h: i32, gap: i32) -> Grid {
        let columns = ((width + gap) / (min_w + gap).max(1)).max(1);
        let card_w = ((width - gap * (columns - 1)) / columns).clamp(1, max_w.max(1));
        Grid { columns: columns as usize, card_w, card_h, gap, count }
    }

    /// 第 `i` 張卡片的 (左, 上, 寬, 高)
    pub fn card(&self, i: usize) -> (i32, i32, i32, i32) {
        let (column, row) = ((i % self.columns) as i32, (i / self.columns) as i32);
        (column * (self.card_w + self.gap), row * (self.card_h + self.gap), self.card_w, self.card_h)
    }

    /// 全部卡片的高度（捲動用）
    pub fn height(&self) -> i32 {
        let rows = self.count.div_ceil(self.columns) as i32;
        if rows == 0 {
            0
        } else {
            rows * self.card_h + (rows - 1) * self.gap
        }
    }

    /// 點到哪一張卡片；卡片之間的空隙是 None
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 {
            return None;
        }
        let (step_x, step_y) = ((self.card_w + self.gap).max(1), (self.card_h + self.gap).max(1));
        let (column, row) = ((x / step_x) as usize, (y / step_y) as usize);
        if column >= self.columns || x % step_x >= self.card_w || y % step_y >= self.card_h {
            return None;
        }
        let i = row * self.columns + column;
        (i < self.count).then_some(i)
    }

    /// 方向鍵：往下到不滿的最後一列時停在最後一張
    pub fn step(&self, from: usize, to: Move) -> usize {
        if self.count == 0 {
            return 0;
        }
        let last = self.count - 1;
        let from = from.min(last);
        match to {
            Move::Left => from.saturating_sub(1),
            Move::Right => (from + 1).min(last),
            Move::Up if from >= self.columns => from - self.columns,
            Move::Up => from,
            Move::Down if from + self.columns <= last => from + self.columns,
            Move::Down if from / self.columns < last / self.columns => last,
            Move::Down => from,
            Move::Home => 0,
            Move::End => last,
        }
    }
}

/// 卡片上的剩餘空間：「剩 45.2 GB，共 476.3 GB」
pub fn space_text(free: u64, total: u64) -> String {
    trf!("剩 {}，共 {}", "{} free of {}", "空き {} / {}", format_size(Some(free)), format_size(Some(total)))
}

/// 已使用的比例（0～1）
pub fn used_fraction(free: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        total.saturating_sub(free) as f64 / total as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_the_width() {
        // 1000 寬：三欄（每欄至少 280、間隔 12），卡片不超過 360
        let g = Grid::new(1000, 5, 280, 360, 90, 12);
        assert_eq!((g.columns, g.card_w), (3, 325));
        assert_eq!(g.card(0), (0, 0, 325, 90));
        assert_eq!(g.card(4), (337, 102, 325, 90));
        assert_eq!(g.height(), 90 * 2 + 12);
        // 很窄：一欄，跟著縮
        let g = Grid::new(200, 2, 280, 360, 90, 12);
        assert_eq!((g.columns, g.card_w), (1, 200));
        // 放得下一欄半：卡片停在最寬，不拉長
        let g = Grid::new(500, 2, 280, 360, 90, 12);
        assert_eq!((g.columns, g.card_w), (1, 360));
        // 很寬：多排幾欄，每張仍在最窄和最寬之間
        let g = Grid::new(3000, 2, 280, 360, 90, 12);
        assert!((280..=360).contains(&g.card_w) && g.columns > 2);
        assert_eq!(Grid::new(1000, 0, 280, 360, 90, 12).height(), 0);
        // 寬度還沒有（視窗剛建立）時不除以零、不出現負的
        let g = Grid::new(0, 3, 280, 360, 90, 12);
        assert!(g.columns == 1 && g.card_w >= 1);
    }

    #[test]
    fn clicks_between_cards_hit_nothing() {
        let g = Grid::new(1000, 5, 280, 360, 90, 12);
        assert_eq!(g.hit(10, 10), Some(0));
        assert_eq!(g.hit(337, 102), Some(4));
        assert_eq!(g.hit(330, 10), None, "欄之間的空隙");
        assert_eq!(g.hit(10, 95), None, "列之間的空隙");
        assert_eq!(g.hit(700, 110), None, "最後一列沒有第三張");
        assert_eq!(g.hit(999, 10), None, "右邊空白");
        assert_eq!(g.hit(-1, 10), None);
    }

    #[test]
    fn arrow_keys() {
        let g = Grid::new(1000, 5, 280, 360, 90, 12);
        // 排成：0 1 2 ／ 3 4
        assert_eq!(g.step(0, Move::Right), 1);
        assert_eq!(g.step(4, Move::Right), 4);
        assert_eq!(g.step(0, Move::Left), 0);
        assert_eq!(g.step(1, Move::Down), 4);
        assert_eq!(g.step(2, Move::Down), 4, "下面沒有正下方的那一張：到最後一張");
        assert_eq!(g.step(3, Move::Down), 3);
        assert_eq!(g.step(4, Move::Up), 1);
        assert_eq!(g.step(1, Move::Up), 1);
        assert_eq!(g.step(3, Move::Home), 0);
        assert_eq!(g.step(0, Move::End), 4);
        assert_eq!(Grid::new(1000, 0, 280, 360, 90, 12).step(3, Move::Down), 0);
    }

    #[test]
    fn space_is_described() {
        assert_eq!(space_text(45 * 1_073_741_824, 476 * 1_073_741_824), "剩 45.0 GB，共 476.0 GB");
        assert_eq!(used_fraction(25, 100), 0.75);
        assert_eq!(used_fraction(0, 0), 0.0);
        assert_eq!(used_fraction(200, 100), 0.0);
    }
}
