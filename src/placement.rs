//! 主視窗上次的大小、位置與是否最大化（`window.json`，和設定檔放在同一個資料夾）。
//!
//! 只記「還原」狀態的位置與大小（最大化、最小化時記它還原後的樣子），另外記是不是最大化。
//! 開啟時先確認標題列還在某個螢幕上（拔掉外接螢幕、改了解析度之後可能不在了），
//! 不在的話只沿用大小，位置照預設（置中在滑鼠所在的螢幕）。

use crate::json::{self, Value};

pub const FILE_NAME: &str = "window.json";
pub const MAX_FILE_BYTES: u64 = 4 * 1024;
/// 可以還原的最小寬高（像素）
pub const MIN_WIDTH: i32 = 400;
pub const MIN_HEIGHT: i32 = 300;
/// 標題列至少要露出這麼寬才拉得回來
const GRIP_WIDTH: i32 = 100;
/// 判斷標題列在哪個螢幕用的高度
pub const TITLE_HEIGHT: i32 = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

/// 螢幕的工作區（不含工作列）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Placement {
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"Version\": 1,\n  \"X\": {},\n  \"Y\": {},\n  \"Width\": {},\n  \"Height\": {},\n  \"Maximized\": {}\n}}",
            self.x, self.y, self.width, self.height, self.maximized
        )
    }

    /// 讀不懂或數字不合理時回傳 None（用預設）
    pub fn from_json(text: &str) -> Option<Placement> {
        let root = json::parse(text).ok()?;
        let number = |key: &str, lo: i32, hi: i32| match root.get(key) {
            Some(Value::Num(n)) if n.fract() == 0.0 && *n >= lo as f64 && *n <= hi as f64 => Some(*n as i32),
            _ => None,
        };
        Some(Placement {
            x: number("X", -100_000, 100_000)?,
            y: number("Y", -100_000, 100_000)?,
            width: number("Width", 100, 20_000)?,
            height: number("Height", 100, 20_000)?,
            maximized: matches!(root.get("Maximized"), Some(Value::Bool(true))),
        })
    }

    /// 只沿用大小時用的寬高：不超過工作區
    pub fn size_in(&self, work: Area) -> (i32, i32) {
        let w = self.width.max(MIN_WIDTH).min((work.right - work.left).max(MIN_WIDTH));
        let h = self.height.max(MIN_HEIGHT).min((work.bottom - work.top).max(MIN_HEIGHT));
        (w, h)
    }

    /// 在工作區 `work` 的螢幕上還原：標題列抓得到時回傳 (x, y, 寬, 高)，否則 None。
    /// 視窗比螢幕大時縮小並挪進工作區；只是一部分超出螢幕的照原樣（使用者故意拖出去的）。
    pub fn fit(&self, work: Area) -> Option<(i32, i32, i32, i32)> {
        let visible = (self.x.saturating_add(self.width)).min(work.right) - self.x.max(work.left);
        if visible < GRIP_WIDTH.min(self.width) || self.y < work.top - 8 || self.y > work.bottom - TITLE_HEIGHT {
            return None;
        }
        let (w, h) = self.size_in(work);
        let mut x = self.x;
        let mut y = self.y;
        if w < self.width {
            x = x.min(work.right - w).max(work.left);
        }
        if h < self.height {
            y = y.min(work.bottom - h).max(work.top);
        }
        Some((x, y, w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area { left: 0, top: 0, right: 1920, bottom: 1040 };

    fn p(x: i32, y: i32, width: i32, height: i32) -> Placement {
        Placement { x, y, width, height, maximized: false }
    }

    #[test]
    fn roundtrip() {
        let a = Placement { x: -1800, y: 12, width: 1500, height: 900, maximized: true };
        assert_eq!(Placement::from_json(&a.to_json()), Some(a));
        assert_eq!(Placement::from_json("{}"), None);
        assert_eq!(Placement::from_json("nonsense"), None);
        assert_eq!(Placement::from_json(r#"{"X":0,"Y":0,"Width":5,"Height":900}"#), None);
        assert_eq!(Placement::from_json(r#"{"X":0.5,"Y":0,"Width":800,"Height":600}"#), None);
    }

    #[test]
    fn on_screen_is_restored_as_is() {
        assert_eq!(p(100, 50, 1280, 800).fit(WORK), Some((100, 50, 1280, 800)));
        // 一部分拖出畫面外：照原樣
        assert_eq!(p(-600, 300, 1280, 800).fit(WORK), Some((-600, 300, 1280, 800)));
        // 左邊的螢幕（座標是負的）
        let left = Area { left: -2560, top: 0, right: 0, bottom: 1400 };
        assert_eq!(p(-2000, 100, 1600, 900).fit(left), Some((-2000, 100, 1600, 900)));
    }

    #[test]
    fn unreachable_title_bar_is_rejected() {
        // 整個在畫面外（拔掉的螢幕）
        assert_eq!(p(2500, 100, 1280, 800).fit(WORK), None);
        // 只露出一點點
        assert_eq!(p(1900, 100, 1280, 800).fit(WORK), None);
        // 標題列在畫面上方或下方
        assert_eq!(p(100, -200, 1280, 800).fit(WORK), None);
        assert_eq!(p(100, 1030, 1280, 800).fit(WORK), None);
    }

    #[test]
    fn larger_than_screen_shrinks_into_it() {
        assert_eq!(p(300, 100, 2400, 1300).fit(WORK), Some((0, 0, 1920, 1040)));
        assert_eq!(p(300, 100, 1280, 1300).size_in(WORK), (1280, 1040));
        assert_eq!(p(0, 0, 200, 150).size_in(WORK), (MIN_WIDTH, MIN_HEIGHT));
    }
}
