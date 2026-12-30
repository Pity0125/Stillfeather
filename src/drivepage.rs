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
    /// 第二組從第幾張開始、標題列的高度（沒分組時都是 0，見 [`Grid::grouped`]）
    split: usize,
    header: i32,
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
        Grid { columns: columns as usize, card_w, card_h, gap, count, split: 0, header: 0 }
    }

    /// 分成兩組：前 `split` 張一組、其餘一組，各有一列高 `header` 的標題。只有一組時不分，和沒分組一樣
    pub fn grouped(mut self, split: usize, header: i32) -> Grid {
        if split > 0 && split < self.count {
            (self.split, self.header) = (split, header);
        }
        self
    }

    /// 每一組的 (第一張, 張數)
    fn group(&self, second: bool) -> (usize, usize) {
        match (self.split, second) {
            (0, _) => (0, self.count),
            (split, false) => (0, split),
            (split, true) => (split, self.count - split),
        }
    }

    fn in_second(&self, i: usize) -> bool {
        self.split > 0 && i >= self.split
    }

    /// 這一組第一列卡片的上緣
    fn group_top(&self, second: bool) -> i32 {
        if second {
            // 兩組之間多留一點，看得出是分開的
            self.header * 2 + self.cards_height(self.split) + self.gap * 2
        } else {
            self.header
        }
    }

    fn cards_height(&self, count: usize) -> i32 {
        let rows = count.div_ceil(self.columns) as i32;
        (rows * (self.card_h + self.gap) - self.gap).max(0)
    }

    /// 兩組標題的 (上緣, 張數)；沒分組時是 None
    pub fn headers(&self) -> Option<[(i32, usize); 2]> {
        (self.split > 0).then(|| [false, true].map(|second| (self.group_top(second) - self.header, self.group(second).1)))
    }

    /// 第 `i` 張卡片的 (左, 上, 寬, 高)
    pub fn card(&self, i: usize) -> (i32, i32, i32, i32) {
        let second = self.in_second(i);
        let at = i - self.group(second).0;
        let (column, row) = ((at % self.columns) as i32, (at / self.columns) as i32);
        (column * (self.card_w + self.gap), self.group_top(second) + row * (self.card_h + self.gap), self.card_w, self.card_h)
    }

    /// 捲到看得到第 `i` 張時，上面要露出到哪裡：一組的第一列連標題一起
    pub fn reveal_top(&self, i: usize) -> i32 {
        let first_row = i - self.group(self.in_second(i)).0 < self.columns;
        self.card(i).1 - if first_row { self.header } else { 0 }
    }

    /// 全部內容的高度（捲動用）
    pub fn height(&self) -> i32 {
        let second = self.split > 0;
        self.group_top(second) + self.cards_height(self.group(second).1)
    }

    /// 方向鍵：往下到不滿的最後一列時停在最後一張；上下可以走到另一組
    pub fn step(&self, from: usize, to: Move) -> usize {
        if self.count == 0 {
            return 0;
        }
        let last = self.count - 1;
        let from = from.min(last);
        let second = self.in_second(from);
        let (first, count) = self.group(second);
        let (at, end) = (from - first, count - 1);
        let (column, row) = (at % self.columns, at / self.columns);
        match to {
            Move::Left => from.saturating_sub(1),
            Move::Right => (from + 1).min(last),
            Move::Up if row > 0 => from - self.columns,
            Move::Up if second => {
                // 上一組的最後一列
                let end = self.split - 1;
                (end / self.columns * self.columns + column).min(end)
            }
            Move::Up => from,
            Move::Down if at + self.columns <= end => from + self.columns,
            Move::Down if row < end / self.columns => first + end,
            // 下一組的第一列
            Move::Down if self.split > 0 && !second => (self.split + column).min(last),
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
    fn two_groups_have_headers() {
        // 三欄：0 1 2 ／ 3｜4 5
        let g = Grid::new(1000, 6, 280, 360, 90, 12).grouped(4, 30);
        assert_eq!(g.headers(), Some([(0, 4), (30 + 192 + 24, 2)]));
        assert_eq!(g.card(0), (0, 30, 325, 90));
        assert_eq!(g.card(3), (0, 132, 325, 90));
        assert_eq!(g.card(4), (0, 276, 325, 90));
        assert_eq!(g.card(5), (337, 276, 325, 90));
        assert_eq!(g.height(), 366);
        // 每一組的第一列連標題一起露出來
        assert_eq!((g.reveal_top(1), g.reveal_top(3), g.reveal_top(5)), (0, 132, 246));
        // 只有一種磁碟：和沒分組一樣
        let plain = Grid::new(1000, 6, 280, 360, 90, 12);
        assert_eq!(plain.grouped(6, 30), plain);
        assert_eq!(plain.grouped(0, 30), plain);
        assert_eq!((plain.headers(), plain.card(3).1, plain.reveal_top(1)), (None, 102, 0));
    }

    #[test]
    fn arrow_keys_cross_groups() {
        let g = Grid::new(1000, 6, 280, 360, 90, 12).grouped(4, 30);
        assert_eq!(g.step(0, Move::Down), 3);
        assert_eq!(g.step(2, Move::Down), 3, "同一組不滿的最後一列");
        assert_eq!(g.step(3, Move::Down), 4);
        assert_eq!(g.step(5, Move::Down), 5);
        assert_eq!(g.step(4, Move::Up), 3);
        assert_eq!(g.step(5, Move::Up), 3, "上一組最後一列沒有正上方的那一張");
        assert_eq!((g.step(3, Move::Right), g.step(4, Move::Left)), (4, 3));
        // 第二組比較短：停在最後一張
        let g = Grid::new(1000, 4, 280, 360, 90, 12).grouped(3, 30);
        assert_eq!(g.step(2, Move::Down), 3);
        assert_eq!(g.step(3, Move::Up), 0);
        assert_eq!((g.step(3, Move::Home), g.step(0, Move::End)), (0, 3));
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
