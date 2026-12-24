//! 細線捲軸：尺寸、顏色比例、長度與位置的換算、淡入淡出的狀態。畫和滑鼠在 win/scrollbar.rs。
//!
//! 尺寸都是邏輯像素（依 DPI 縮放）。顏色是 `theme::blend(muted, surface, 比例)`。

use crate::anim::Tween;

/// 平常的寬度
pub const WIDTH: i32 = 3;
/// 滑鼠移上去、拖曳中的寬度
pub const WIDTH_HOT: i32 = 6;
/// 細線最短的長度（項目很多時也拖得到）
pub const MIN_LENGTH: i32 = 32;
/// 平常、滑鼠移上去、拖曳中的顏色比例
pub const MIX: f32 = 0.45;
pub const MIX_HOT: f32 = 0.7;
pub const MIX_DRAG: f32 = 0.9;
/// 淡入、淡出的時間（毫秒）
pub const FADE_IN_MS: f64 = 120.0;
pub const FADE_OUT_MS: f64 = 250.0;
/// 停下（或滑鼠離開）多久後淡出
pub const LINGER_MS: f64 = 1000.0;
/// 程式自己換了內容後，這段時間內的位置改變不算捲動
const QUIET_MS: f64 = 300.0;

/// 捲動的範圍（同 Windows 的 SCROLLINFO）：`[min, max]`（含）、一頁 `page`、目前位置 `pos`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    pub min: i32,
    pub max: i32,
    pub page: i32,
    pub pos: i32,
}

impl Range {
    fn content(&self) -> i64 {
        (i64::from(self.max) - i64::from(self.min) + 1).max(0)
    }

    /// 能捲的距離
    fn span(&self) -> i64 {
        (self.content() - i64::from(self.page)).max(0)
    }

    /// 內容超過一頁
    pub fn scrollable(&self) -> bool {
        self.page > 0 && self.span() > 0
    }

    /// 能捲到的最後位置
    pub fn last(&self) -> i32 {
        (i64::from(self.min) + self.span()) as i32
    }

    /// 翻一頁（`forward`：往後）後的位置
    pub fn page_from(&self, forward: bool) -> i32 {
        let step = i64::from(self.page.max(1));
        let to = i64::from(self.pos) + if forward { step } else { -step };
        to.clamp(i64::from(self.min), i64::from(self.last())) as i32
    }
}

/// 細線在長 `track` 的軌道上：（離軌道開頭多遠, 長度）。不用捲、軌道太短時是 None。
pub fn thumb(r: Range, track: i32, min_len: i32) -> Option<(i32, i32)> {
    if !r.scrollable() || track <= 0 {
        return None;
    }
    let len = (i64::from(track) * i64::from(r.page) / r.content()).max(i64::from(min_len)).min(i64::from(track)) as i32;
    let travel = i64::from(track - len);
    let at = (i64::from(r.pos) - i64::from(r.min)).clamp(0, r.span());
    let offset = (travel * at + r.span() / 2) / r.span();
    Some((offset as i32, len))
}

/// 拖曳時細線開頭放在軌道的 `offset`：要捲到哪裡
pub fn position_at(r: Range, track: i32, min_len: i32, offset: i32) -> i32 {
    let Some((_, len)) = thumb(r, track, min_len) else { return r.min };
    let travel = i64::from(track - len);
    if travel <= 0 {
        return r.min;
    }
    let o = i64::from(offset).clamp(0, travel);
    (i64::from(r.min) + (o * r.span() + travel / 2) / travel) as i32
}

/// 圖示類檢視：清單視窗比看得到的範圍寬 `extra`（藏著 Windows 的捲軸），沒有捲軸時 Windows 照整個視窗排欄。
/// 一格寬 `cell`、看得到 `width`：會多排出一欄、右邊被切掉時，回傳加寬到排不下的格子寬度。
pub fn snug_cell(cell: i32, width: i32, extra: i32) -> i32 {
    if cell <= 0 || width < cell {
        return cell;
    }
    let cols = width / cell;
    if (width + extra) / cell <= cols {
        return cell;
    }
    ((width + extra) / (cols + 1) + 1).min(width / cols)
}

/// 一條細線的顯示狀態
#[derive(Debug)]
pub struct Bar {
    /// 不透明度 0～1
    pub fade: Tween,
    /// 到這個時間開始淡出（None：不淡出或已經淡出）
    hide_at: Option<f64>,
    /// 滑鼠在細線那一帶
    pub hover: bool,
    /// 拖曳中：滑鼠抓在細線上的位置（離細線開頭）
    pub drag: Option<i32>,
    /// 上次看到的捲動位置
    pos: Option<i32>,
    quiet_until: f64,
}

impl Default for Bar {
    fn default() -> Self {
        Bar { fade: Tween::new(0.0), hide_at: None, hover: false, drag: None, pos: None, quiet_until: 0.0 }
    }
}

impl Bar {
    /// 看到目前的位置；使用者捲動了（位置真的變了）時回傳 true
    pub fn observe(&mut self, pos: i32, now: f64) -> bool {
        let moved = self.pos.is_some_and(|p| p != pos) && now >= self.quiet_until;
        self.pos = Some(pos);
        moved
    }

    /// 程式自己換了內容（打開資料夾、重新整理…）：目前的位置只記下來，不顯示
    pub fn reset(&mut self, pos: Option<i32>, now: f64) {
        self.pos = pos;
        self.quiet_until = now + QUIET_MS;
    }

    /// 背景更新了內容（監看到變動的局部重新整理、磁碟容量更新）：只記下位置，不設安靜期，
    /// 使用者正在捲的細線不受影響
    pub fn note(&mut self, pos: Option<i32>) {
        self.pos = pos;
    }

    /// 顯示（捲動、滑鼠移到那一帶）。`fade_ms` 是淡入時間（系統關閉動畫時 0）
    pub fn show(&mut self, now: f64, fade_ms: f64) {
        self.fade.retarget(1.0, now, fade_ms);
        self.hide_at = Some(now + LINGER_MS);
    }

    /// 滑鼠進出細線那一帶
    pub fn set_hover(&mut self, on: bool, now: f64, fade_ms: f64) {
        if on {
            self.show(now, fade_ms);
        } else if self.hover {
            self.hide_at = Some(now + LINGER_MS);
        }
        self.hover = on;
    }

    /// 放開拖曳後，停一下再淡出
    pub fn release(&mut self, now: f64) {
        self.drag = None;
        self.hide_at = Some(now + LINGER_MS);
    }

    /// 立刻收起（換版面、不用捲了）
    pub fn hide(&mut self) {
        self.fade.snap(0.0);
        self.hide_at = None;
        self.drag = None;
        self.hover = false;
    }

    /// 計時器到了：該淡出就開始淡出。回傳還要多久再叫一次（None：不用）。
    pub fn tick(&mut self, now: f64, fade_ms: f64) -> Option<f64> {
        let at = self.hide_at?;
        if self.hover || self.drag.is_some() {
            // 滑鼠還在：放開或離開時會重新排時間
            return None;
        }
        if now < at {
            return Some(at - now);
        }
        self.fade.retarget(0.0, now, fade_ms);
        self.hide_at = None;
        None
    }

    /// 下一次要開始淡出的時間（滑鼠在上面、拖曳中不淡出）
    pub fn due(&self) -> Option<f64> {
        self.hide_at.filter(|_| !self.hover && self.drag.is_none())
    }

    pub fn alpha(&self, now: f64) -> f32 {
        self.fade.value_at(now)
    }

    pub fn fading(&self, now: f64) -> bool {
        self.fade.running_at(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(content: i32, page: i32, pos: i32) -> Range {
        Range { min: 0, max: content - 1, page, pos }
    }

    #[test]
    fn thumb_covers_the_track() {
        // 100 列、一頁 20 列：長度 1/5，捲到底時貼著軌道尾端
        assert_eq!(thumb(range(100, 20, 0), 500, 32), Some((0, 100)));
        assert_eq!(thumb(range(100, 20, 80), 500, 32), Some((400, 100)));
        assert_eq!(thumb(range(100, 20, 40), 500, 32), Some((200, 100)));
        // 超出範圍的位置夾回來
        assert_eq!(thumb(range(100, 20, 999), 500, 32), Some((400, 100)));
        // 一頁放得下、沒有內容、軌道沒有長度：沒有細線
        assert_eq!(thumb(range(20, 20, 0), 500, 32), None);
        assert_eq!(thumb(range(0, 20, 0), 500, 32), None);
        assert_eq!(thumb(range(100, 20, 0), 0, 32), None);
        assert_eq!(thumb(range(100, 0, 0), 500, 32), None);
        // 軌道比最短長度還短
        assert_eq!(thumb(range(100, 20, 80), 20, 32), Some((0, 20)));
    }

    #[test]
    fn many_items_stay_draggable() {
        // 超過 16 位元能表示的列數
        let r = range(200_000, 30, 0);
        let (offset, len) = thumb(r, 600, 32).unwrap();
        assert_eq!((offset, len), (0, 32));
        assert_eq!(position_at(r, 600, 32, 0), 0);
        assert_eq!(position_at(r, 600, 32, 600), 199_970);
        assert_eq!(position_at(r, 600, 32, -50), 0);
        let mid = position_at(r, 600, 32, 284);
        assert!((mid - 99_985).abs() < 400, "{mid}");
        // 拖到某個位置後，細線畫在原地附近
        let (back, _) = thumb(Range { pos: mid, ..r }, 600, 32).unwrap();
        assert!((back - 284).abs() <= 1, "{back}");
    }

    #[test]
    fn pages_stop_at_the_ends() {
        let r = range(100, 20, 10);
        assert_eq!(r.page_from(false), 0);
        assert_eq!(r.page_from(true), 30);
        assert_eq!(range(100, 20, 75).page_from(true), 80);
        // 範圍不從 0 開始
        let r = Range { min: 5, max: 104, page: 20, pos: 5 };
        assert_eq!(r.last(), 85);
        assert_eq!(position_at(r, 500, 32, 400), 85);
    }

    #[test]
    fn hidden_scrollbar_never_adds_a_clipped_column() {
        // 大圖示一格 139、看得到 678：整個視窗 695 放得下 5 欄，看得到的只放得下 4 欄
        let cell = snug_cell(139, 678, 17);
        assert_eq!((678 / cell, (678 + 17) / cell), (4, 4));
        // 本來就不會多排的寬度照舊
        assert_eq!(snug_cell(139, 600, 17), 139);
        assert_eq!(snug_cell(139, 100, 17), 139);
        // 各種寬度、格子大小：看得到的欄數不變，整個視窗也排不下更多
        for base in [76, 91, 112, 139, 271, 299] {
            for width in base..2000 {
                let cell = snug_cell(base, width, 17);
                assert!(cell >= base);
                assert_eq!(width / cell, width / base, "{base} {width}");
                assert_eq!((width + 17) / cell, width / base, "{base} {width}");
            }
        }
    }

    #[test]
    fn shows_only_when_the_position_really_moves() {
        let mut b = Bar::default();
        // 第一次看到位置不算捲動
        assert!(!b.observe(0, 1000.0));
        assert!(!b.observe(0, 1100.0));
        assert!(b.observe(3, 1200.0));
        // 打開資料夾：記下位置，之後一小段時間內的改變也不算
        b.reset(Some(0), 2000.0);
        assert!(!b.observe(40, 2100.0));
        assert!(!b.observe(40, 3000.0));
        assert!(b.observe(41, 3100.0));
    }

    #[test]
    fn fades_out_after_the_pointer_leaves() {
        let mut b = Bar::default();
        b.show(0.0, FADE_IN_MS);
        assert!(b.alpha(FADE_IN_MS) > 0.99);
        assert_eq!(b.tick(400.0, FADE_OUT_MS), Some(600.0));
        assert_eq!(b.tick(1000.0, FADE_OUT_MS), None);
        assert!(b.alpha(1000.0 + FADE_OUT_MS) < 0.01);
        // 滑鼠在上面時不淡出，離開 1 秒後才淡出
        b.set_hover(true, 2000.0, FADE_IN_MS);
        assert_eq!(b.tick(9000.0, FADE_OUT_MS), None);
        assert!(b.alpha(9000.0) > 0.99);
        b.set_hover(false, 9000.0, FADE_IN_MS);
        assert_eq!(b.due(), Some(10_000.0));
        // 拖曳中不淡出
        b.drag = Some(4);
        assert_eq!(b.due(), None);
        b.release(9500.0);
        assert_eq!(b.due(), Some(10_500.0));
        // 系統關閉動畫：直接出現和消失
        let mut b = Bar::default();
        b.show(0.0, 0.0);
        assert_eq!(b.alpha(0.0), 1.0);
        b.tick(2000.0, 0.0);
        assert_eq!(b.alpha(2000.0), 0.0);
    }

    #[test]
    fn background_updates_do_not_block_scrolling() {
        let mut bar = Bar::default();
        bar.reset(Some(0), 1_000.0);
        // 背景更新：只記位置，之後使用者一捲就看得到
        bar.note(Some(10));
        assert!(!bar.observe(10, 2_000.0));
        assert!(bar.observe(12, 2_000.0));
        // 換內容（reset）後的一小段時間裡位置變了也不閃出來
        bar.reset(Some(40), 3_000.0);
        assert!(!bar.observe(0, 3_100.0));
    }
}
