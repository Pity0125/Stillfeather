//! 清單的框選（按住滑鼠拖出方框選取項目）：不碰 Windows 的計算部分。
//!
//! 座標都是「內容座標」：以第一列的左上角為原點，捲動時不變，所以拖到一半捲動清單，起點仍然固定在原本的項目上。
//! 一列的「項目本身」橫向只到 `span`（圖示左邊一點到最後一欄的右緣），左右兩側的空白不算，同檔案總管。

/// 框選和原本的選取怎麼合併（依按下滑鼠時的按鍵，同檔案總管）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// 沒按按鍵：只選方框裡的
    Replace,
    /// Shift：方框裡的加進原本的選取
    Add,
    /// Ctrl：方框裡的反轉（原本選了的取消，沒選的選取）
    Toggle,
}

impl Combine {
    pub fn from_keys(ctrl: bool, shift: bool) -> Combine {
        if ctrl {
            Combine::Toggle
        } else if shift {
            Combine::Add
        } else {
            Combine::Replace
        }
    }

    /// 這一列最後該不該選取：`before` 按下滑鼠前是否選取，`inside` 是否在方框裡
    pub fn wanted(self, before: bool, inside: bool) -> bool {
        match self {
            Combine::Replace => inside,
            Combine::Add => before || inside,
            Combine::Toggle => before != inside,
        }
    }
}

/// 兩點圍成的方框（左、上、右、下；左 ≤ 右、上 ≤ 下）
pub fn span(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// 詳細資料檢視中方框碰到的列（第一列、最後一列，含）。
/// `row_h` 列高，`span` 項目本身的橫向範圍（左含右不含），`count` 列數；
/// 方框只在項目左右兩側的空白、或在所有列的上下方時沒有。
pub fn rows_touched(rect: (i32, i32, i32, i32), row_h: i32, span: (i32, i32), count: usize) -> Option<(usize, usize)> {
    let (left, top, right, bottom) = rect;
    if row_h <= 0 || count == 0 || right < span.0 || left >= span.1 {
        return None;
    }
    let total = row_h as i64 * count as i64;
    let (top, bottom) = (top as i64, bottom as i64);
    if bottom < 0 || top >= total {
        return None;
    }
    let first = top.max(0) / row_h as i64;
    let last = bottom.min(total - 1) / row_h as i64;
    Some((first as usize, last as usize))
}

/// 圖示、並排、清單等檢視的格子：一樣大的格子排成好幾欄，座標以第一個項目的左上角為原點
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    /// 先往下排再換欄（清單檢視）；其他檢視先往右排再換行
    pub down_first: bool,
    /// 一行（`down_first` 時是一欄）排幾個
    pub per: usize,
    /// 相鄰兩格的距離（橫、直）
    pub step: (i32, i32),
    /// 項目本身的大小；比格子小，中間是空白
    pub item: (i32, i32),
    pub count: usize,
}

impl Grid {
    /// 方框碰到的項目，由小到大的區段（頭尾都含）。圖示檢視的名稱行數不一定，項目有高有矮：
    /// 只有方框上緣穿過的那一行有差別，用 `height`（第幾個項目多高）確認
    pub fn touched(&self, rect: (i32, i32, i32, i32), height: impl Fn(usize) -> i32) -> Vec<(usize, usize)> {
        let (left, top, right, bottom) = rect;
        let (dx, dy) = self.step;
        if self.count == 0 || self.per == 0 || dx <= 0 || dy <= 0 {
            return Vec::new();
        }
        let lines = self.count.div_ceil(self.per);
        let (cols, rows) = if self.down_first { (lines, self.per) } else { (self.per, lines) };
        // 第一個右緣（下緣）超過方框起點的，到最後一個左緣（上緣）沒超過方框終點的
        let range = |from: i32, to: i32, step: i32, size: i32, n: usize| {
            let lo = ((from - size).div_euclid(step) + 1).max(0) as usize;
            let hi = to.div_euclid(step);
            (hi >= 0 && lo < n && lo <= hi as usize).then(|| (lo, (hi as usize).min(n - 1)))
        };
        let Some((c0, c1)) = range(left, right, dx, self.item.0.min(dx), cols) else { return Vec::new() };
        let Some((r0, r1)) = range(top, bottom, dy, if self.down_first { self.item.1.min(dy) } else { dy }, rows) else { return Vec::new() };
        let last = self.count - 1;
        let ((l0, l1), (a, b)) = if self.down_first { ((c0, c1), (r0, r1)) } else { ((r0, r1), (c0, c1)) };
        let mut out = Vec::new();
        for line in l0..=l1 {
            let (first, end) = (line * self.per + a, (line * self.per + b).min(last));
            if first > last {
                break;
            }
            if !self.down_first && top > line as i32 * dy {
                out.extend((first..=end).filter(|&i| line as i32 * dy + height(i) > top).map(|i| (i, i)));
            } else {
                out.push((first, end));
            }
        }
        out
    }
}

/// `i` 在不在這些區段裡（由小到大、不重疊）
pub fn contains(ranges: &[(usize, usize)], i: usize) -> bool {
    let after = ranges.partition_point(|r| r.0 <= i);
    after > 0 && i <= ranges[after - 1].1
}

/// 碰到的項目從 `old` 變成 `new` 時，要重新設定選取的項目（在其中一邊、不在另一邊的），由小到大
pub fn changed_rows(old: &[(usize, usize)], new: &[(usize, usize)]) -> Vec<usize> {
    // 每個區段的頭、尾各翻轉一次「不一樣」，兩邊都有的地方翻兩次抵消
    let mut flips: Vec<usize> = old.iter().chain(new).flat_map(|r| [r.0, r.1 + 1]).collect();
    flips.sort_unstable();
    flips.chunks_exact(2).flat_map(|p| p[0]..p[1]).collect()
}

/// 畫面上的長方形（左、上、右、下；右、下不含）
pub type Rect = (i32, i32, i32, i32);

fn empty(r: Rect) -> bool {
    r.0 >= r.2 || r.1 >= r.3
}

/// `a` 扣掉 `b` 剩下的部分，拆成不重疊的長方形（最多 4 個：上、下兩條，中間左、右兩塊）
pub fn subtract(a: Rect, b: Rect) -> Vec<Rect> {
    if empty(a) {
        return Vec::new();
    }
    let (l, t, r, btm) = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    if l >= r || t >= btm {
        return vec![a];
    }
    [(a.0, a.1, a.2, t), (a.0, btm, a.2, a.3), (a.0, t, l, btm), (r, t, a.2, btm)].into_iter().filter(|p| !empty(*p)).collect()
}

/// 方框從 `old` 換成 `new` 時，填色有變化的地方（在其中一個、不在另一個的部分，拆成不重疊的長方形）
pub fn changed_area(old: Option<Rect>, new: Option<Rect>) -> Vec<Rect> {
    match (old, new) {
        (None, None) => Vec::new(),
        (Some(a), None) | (None, Some(a)) => if empty(a) { Vec::new() } else { vec![a] },
        (Some(a), Some(b)) => {
            let mut v = subtract(a, b);
            v.extend(subtract(b, a));
            v
        }
    }
}

/// 方框的外框：上、下、左、右四條寬 `w` 的邊（方框太小時就是整個方框）
pub fn edges(r: Rect, w: i32) -> Vec<Rect> {
    if empty(r) {
        return Vec::new();
    }
    let w = w.max(1);
    if r.2 - r.0 <= 2 * w || r.3 - r.1 <= 2 * w {
        return vec![r];
    }
    vec![(r.0, r.1, r.2, r.1 + w), (r.0, r.3 - w, r.2, r.3), (r.0, r.1 + w, r.0 + w, r.3 - w), (r.2 - w, r.1 + w, r.2, r.3 - w)]
}

/// 拖到清單外面時每次自動捲動多少像素：離邊緣越遠捲得越快（以列為單位，最多一次 8 列）
pub fn scroll_step(outside: i32, row_h: i32) -> i32 {
    if outside <= 0 || row_h <= 0 {
        return 0;
    }
    (1 + outside / row_h).min(8) * row_h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_follows_explorer() {
        assert_eq!(Combine::from_keys(false, false), Combine::Replace);
        assert_eq!(Combine::from_keys(false, true), Combine::Add);
        assert_eq!(Combine::from_keys(true, false), Combine::Toggle);
        assert_eq!(Combine::from_keys(true, true), Combine::Toggle);
        assert!(!Combine::Replace.wanted(true, false));
        assert!(Combine::Replace.wanted(false, true));
        assert!(Combine::Add.wanted(true, false));
        assert!(Combine::Add.wanted(false, true));
        assert!(!Combine::Add.wanted(false, false));
        assert!(!Combine::Toggle.wanted(true, true));
        assert!(Combine::Toggle.wanted(false, true));
        assert!(Combine::Toggle.wanted(true, false));
    }

    #[test]
    fn span_orders_corners() {
        assert_eq!(span((10, 50), (5, 20)), (5, 20, 10, 50));
        assert_eq!(span((1, 2), (3, 4)), (1, 2, 3, 4));
    }

    #[test]
    fn rows_touched_by_rect() {
        // 列高 20、10 列，項目本身橫向 16～300（左邊 16 是圖示左側的空白）
        let span = (16, 300);
        assert_eq!(rows_touched((20, 0, 30, 0), 20, span, 10), Some((0, 0)));
        assert_eq!(rows_touched((20, 19, 30, 20), 20, span, 10), Some((0, 1)));
        assert_eq!(rows_touched((20, 25, 30, 79), 20, span, 10), Some((1, 3)));
        // 從上方拖進來、拖到最後一列下面
        assert_eq!(rows_touched((20, -40, 30, 5), 20, span, 10), Some((0, 0)));
        assert_eq!(rows_touched((20, 150, 30, 900), 20, span, 10), Some((7, 9)));
        // 全在列的上方或下方
        assert_eq!(rows_touched((20, -40, 30, -1), 20, span, 10), None);
        assert_eq!(rows_touched((20, 200, 30, 260), 20, span, 10), None);
        // 只在欄位右側或圖示左側的空白裡上下拖：沒碰到項目
        assert_eq!(rows_touched((300, 0, 400, 50), 20, span, 10), None);
        assert_eq!(rows_touched((2, 0, 15, 50), 20, span, 10), None);
        // 從空白處拖進項目
        assert_eq!(rows_touched((280, 0, 400, 50), 20, span, 10), Some((0, 2)));
        assert_eq!(rows_touched((2, 0, 16, 50), 20, span, 10), Some((0, 2)));
        // 沒有列
        assert_eq!(rows_touched((20, 0, 30, 10), 20, span, 0), None);
        assert_eq!(rows_touched((20, 0, 30, 10), 0, span, 5), None);
    }

    #[test]
    fn changed_rows_between_ranges() {
        assert!(changed_rows(&[], &[]).is_empty());
        assert_eq!(changed_rows(&[], &[(2, 4)]), [2, 3, 4]);
        assert_eq!(changed_rows(&[(2, 4)], &[(2, 6)]), [5, 6]);
        assert_eq!(changed_rows(&[(2, 6)], &[(4, 6)]), [2, 3]);
        assert_eq!(changed_rows(&[(5, 8)], &[(1, 5)]), [1, 2, 3, 4, 6, 7, 8]);
        assert_eq!(changed_rows(&[(0, 1)], &[(8, 9)]), [0, 1, 8, 9]);
        assert!(changed_rows(&[(3, 3), (4, 4)], &[(3, 4)]).is_empty());
        assert_eq!(changed_rows(&[(0, 1), (5, 6)], &[(0, 2), (5, 7)]), [2, 7]);
    }

    #[test]
    fn contains_looks_in_every_range() {
        let r = [(1, 2), (5, 5), (8, 9)];
        assert_eq!((0..11).filter(|&i| contains(&r, i)).collect::<Vec<_>>(), [1, 2, 5, 8, 9]);
        assert!(!contains(&[], 0));
    }

    #[test]
    fn grid_across_first() {
        // 一行 3 個，格子 100 × 100，項目 80 × 60（第 1 個名稱比較長，90 高），共 8 個
        let g = Grid { down_first: false, per: 3, step: (100, 100), item: (80, 60), count: 8 };
        let hit = |r| g.touched(r, |i| if i == 1 { 90 } else { 60 });
        assert_eq!(hit((0, 0, 0, 0)), [(0, 0)]);
        assert_eq!(hit((50, 10, 150, 150)), [(0, 0), (1, 1), (3, 4)]);
        assert_eq!(hit((-20, -20, 150, 150)), [(0, 1), (3, 4)]);
        // 上緣在矮的項目下面、高的項目裡面
        assert_eq!(hit((0, 70, 300, 80)), [(1, 1)]);
        // 只在兩欄之間、格子外面的空白
        assert!(hit((85, 0, 95, 300)).is_empty());
        assert!(hit((400, 0, 500, 300)).is_empty());
        assert!(hit((-50, -50, -10, 300)).is_empty());
        // 最後一行只有 2 個
        assert_eq!(hit((-10, 195, 999, 999)), [(6, 7)]);
        assert!(hit((210, 205, 999, 999)).is_empty());
    }

    #[test]
    fn grid_down_first() {
        // 一欄 4 個，欄距 200、列高 20，共 6 個
        let g = Grid { down_first: true, per: 4, step: (200, 20), item: (190, 20), count: 6 };
        let hit = |r| g.touched(r, |_| 20);
        assert_eq!(hit((10, 25, 20, 999)), [(1, 3)]);
        assert_eq!(hit((10, 5, 250, 25)), [(0, 1), (4, 5)]);
        assert_eq!(hit((10, 45, 250, 65)), [(2, 3)]);
        assert!(hit((192, 0, 198, 80)).is_empty());
        assert!(Grid { count: 0, ..g }.touched((0, 0, 9, 9), |_| 20).is_empty());
    }

    fn area(v: &[Rect]) -> i64 {
        v.iter().map(|r| (r.2 - r.0) as i64 * (r.3 - r.1) as i64).sum()
    }

    fn inside(v: &[Rect], x: i32, y: i32) -> usize {
        v.iter().filter(|r| r.0 <= x && x < r.2 && r.1 <= y && y < r.3).count()
    }

    #[test]
    fn subtract_splits_into_pieces() {
        // 沒有重疊：整個留著；完全蓋住：沒有剩下
        assert_eq!(subtract((0, 0, 10, 10), (20, 20, 30, 30)), vec![(0, 0, 10, 10)]);
        assert_eq!(subtract((0, 0, 10, 10), (0, 0, 10, 10)), Vec::<Rect>::new());
        assert_eq!(subtract((2, 2, 8, 8), (0, 0, 10, 10)), Vec::<Rect>::new());
        // 往下長：只剩下面那條
        assert_eq!(subtract((0, 0, 100, 60), (0, 0, 100, 50)), vec![(0, 50, 100, 60)]);
        // 中間挖洞：上下兩條、左右兩塊，面積對得上
        let v = subtract((0, 0, 100, 100), (40, 40, 60, 60));
        assert_eq!(v.len(), 4);
        assert_eq!(area(&v), 100 * 100 - 20 * 20);
        assert_eq!(subtract((5, 5, 5, 9), (0, 0, 1, 1)), Vec::<Rect>::new());
    }

    #[test]
    fn changed_area_is_the_difference_only() {
        assert_eq!(changed_area(None, None), Vec::<Rect>::new());
        assert_eq!(changed_area(None, Some((1, 2, 3, 4))), vec![(1, 2, 3, 4)]);
        assert_eq!(changed_area(Some((1, 2, 3, 4)), None), vec![(1, 2, 3, 4)]);
        assert_eq!(changed_area(Some((0, 0, 50, 50)), Some((0, 0, 50, 50))), Vec::<Rect>::new());
        // 往右下拉：只有新長出來的 L 形，原本的部分不重畫
        let v = changed_area(Some((10, 10, 200, 300)), Some((10, 10, 210, 305)));
        assert_eq!(area(&v), 200 * 295 - 190 * 290);
        assert_eq!(inside(&v, 100, 100), 0);
        assert_eq!(inside(&v, 205, 100), 1);
        assert_eq!(inside(&v, 100, 302), 1);
        assert_eq!(inside(&v, 207, 303), 1);
        // 起點另一邊（方框翻過去）：舊的、新的都要更新
        let v = changed_area(Some((50, 50, 80, 80)), Some((20, 20, 50, 50)));
        assert_eq!(area(&v), 2 * 30 * 30);
    }

    #[test]
    fn edges_cover_only_the_border() {
        let v = edges((0, 0, 100, 50), 1);
        assert_eq!(v.len(), 4);
        assert_eq!(area(&v), 100 * 50 - 98 * 48);
        for (x, y) in [(0, 0), (99, 0), (0, 49), (99, 49), (50, 0), (0, 25), (99, 25), (50, 49)] {
            assert_eq!(inside(&v, x, y), 1, "{x},{y}");
        }
        assert_eq!(inside(&v, 50, 25), 0);
        // 太小時整個都是邊
        assert_eq!(edges((0, 0, 2, 40), 1), vec![(0, 0, 2, 40)]);
        assert_eq!(edges((0, 0, 0, 40), 1), Vec::<Rect>::new());
    }

    #[test]
    fn scroll_speeds_up_with_distance() {
        assert_eq!(scroll_step(0, 28), 0);
        assert_eq!(scroll_step(-5, 28), 0);
        assert_eq!(scroll_step(1, 28), 28);
        assert_eq!(scroll_step(30, 28), 56);
        assert_eq!(scroll_step(10_000, 28), 8 * 28);
        assert_eq!(scroll_step(10, 0), 0);
    }
}
