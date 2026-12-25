//! 細線捲軸（視窗端）：清單、「本機」頁、側欄的捲動位置由主視窗畫在卡片邊緣本來就空著的那一條。
//! Windows 自己的捲軸照舊在（滾輪、鍵盤、螢幕閱讀器照舊），只是把控制項加寬或加高一個捲軸、用區域裁掉，
//! 見 list_window 與 reserve_right。長度、位置、拖曳換算與淡入淡出的狀態在 feather_core::scrollbar。

use super::anim;
use super::app::{self, App, TIMER_SCROLLBAR};
use super::drives;
use super::sys::*;
use super::theme;
use super::util::*;
use feather_core::scrollbar::{self as core, Bar, Range};
use feather_core::view::ViewMode;
use feather_core::workspace::Side;

/// 左右兩欄各一條直的、一條橫的，側欄一條直的
pub(super) const BARS: usize = 5;
pub(super) const TREE_BAR: usize = 4;
/// 詳細資料檢視的橫捲軸出現或不見了：主視窗要重排
pub(super) const WM_APP_HBAR: u32 = WM_APP + 42;

pub(super) fn list_bar(side: Side, horizontal: bool) -> usize {
    side.index() * 2 + horizontal as usize
}

#[derive(Default)]
pub(super) struct Bars {
    bar: [Bar; BARS],
    /// 上次看到的範圍（變了就重畫那一條）
    range: [Option<Range>; BARS],
    /// 畫過的軌道（不用捲了要擦掉）
    strip: [Option<RECT>; BARS],
    /// Windows 打開「一律顯示捲軸」
    always: bool,
}

impl Bars {
    pub(super) fn new() -> Bars {
        Bars { always: always_shown(), ..Bars::default() }
    }
}

/// 目前的顏色比例與寬度（邏輯像素）：平常、滑鼠在上面、拖曳中
fn style(state: &Bar) -> (f32, i32) {
    if state.drag.is_some() {
        (core::MIX_DRAG, core::WIDTH_HOT)
    } else if state.hover {
        (core::MIX_HOT, core::WIDTH_HOT)
    } else {
        (core::MIX, core::WIDTH)
    }
}

/// 一條細線現在的位置（主視窗用戶區座標）
#[derive(Clone, Copy)]
struct Geom {
    range: Range,
    /// 軌道：直的是一直條，橫的是一橫條（寬度是滑鼠移上去時的寬度）
    strip: RECT,
    /// 滑鼠移進來就出現、變粗：空隙加上清單最靠邊的一小段
    hover: RECT,
    /// 按下可以拖或翻頁：只有空隙，不蓋到清單
    press: RECT,
    horizontal: bool,
}

impl Geom {
    fn length(&self) -> i32 {
        if self.horizontal {
            self.strip.width()
        } else {
            self.strip.height()
        }
    }

    fn along(&self, x: i32, y: i32) -> i32 {
        if self.horizontal {
            x - self.strip.left
        } else {
            y - self.strip.top
        }
    }
}

/// Windows 的「一律顯示捲軸」（設定 › 協助工具 › 視覺效果）：沒有這個值當成自動隱藏
fn always_shown() -> bool {
    reg_dword(r"Control Panel\Accessibility", "DynamicScrollbars") == Some(0)
}

/// Windows 捲軸的寬與高（這個 DPI）
pub(super) fn native_size(dpi: u32) -> (i32, i32) {
    unsafe { (GetSystemMetricsForDpi(SM_CXVSCROLL, dpi), GetSystemMetricsForDpi(SM_CYHSCROLL, dpi)) }
}

/// WM_NCCALCSIZE 算完之後（`window` 是算之前的整個視窗）：右邊固定空出一條捲軸寬，有沒有捲軸都一樣，
/// 內容寬度才不會左右跳動
pub(super) unsafe fn reserve_right(lparam: LPARAM, window: RECT, bar: i32) {
    let client = lparam as *mut RECT;
    (*client).right = (*client).right.min(window.right - bar).max((*client).left);
}

/// 只看得到左上角 `visible`（寬, 高）那一塊（捲軸在外面）；None 是不裁
pub(super) fn clip(hwnd: HWND, visible: Option<(i32, i32)>) {
    unsafe {
        let rgn = visible.map_or(0, |(w, h)| CreateRectRgn(0, 0, w, h));
        // 視窗接手區域物件，不用自己刪
        SetWindowRgn(hwnd, rgn, 1);
    }
}

/// 控制項的捲動範圍（Windows 捲軸沒出現時 None）
pub(super) fn window_range(hwnd: HWND, horizontal: bool) -> Option<Range> {
    let bit = if horizontal { WS_HSCROLL } else { WS_VSCROLL };
    if unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & bit == 0 {
        return None;
    }
    let mut info: SCROLLINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SCROLLINFO>() as u32;
    info.fMask = SIF_ALL;
    if unsafe { GetScrollInfo(hwnd, if horizontal { SB_HORZ } else { SB_VERT }, &mut info) } == 0 {
        return None;
    }
    let r = Range { min: info.nMin, max: info.nMax, page: info.nPage as i32, pos: info.nPos };
    r.scrollable().then_some(r)
}

impl App {
    /// 清單的視窗要多大：Windows 捲軸的位置放在看得到的範圍外面。清單檢視只有橫捲軸（加高），
    /// 其他檢視是直捲軸（加寬）；詳細資料檢視欄位比清單寬時橫的也要加高
    pub(super) fn list_window(&self, side: Side, visible: RECT, hbar: bool) -> RECT {
        let (w, h) = native_size(self.theme.dpi);
        let right = if self.view[side.index()] != ViewMode::List { w } else { 0 };
        let bottom = if hbar { h } else { 0 };
        RECT { right: visible.right + right, bottom: visible.bottom + bottom, ..visible }
    }

    /// 這一欄需要橫的細線（清單檢視，或詳細資料檢視的欄位比清單寬）
    pub(super) fn needs_hbar(&self, side: Side) -> bool {
        self.view[side.index()] == ViewMode::List || unsafe { GetWindowLongPtrW(self.lists[side.index()], GWL_STYLE) } as u32 & WS_HSCROLL != 0
    }

    /// 兩欄清單照目前的版面裁掉捲軸
    pub(super) fn clip_lists(&self) {
        for side in [Side::Left, Side::Right] {
            let i = side.index();
            let v = self.layout.lists[i];
            let window = self.list_window(side, v, self.layout.hbar[i]);
            let outside = window.width() > v.width() || window.height() > v.height();
            clip(self.lists[i], outside.then(|| (v.width(), v.height())));
        }
    }

    /// 檢視換了：清單視窗的大小跟著換（讓它重算用戶區）
    pub(super) fn fit_list_window(&self, side: Side) {
        let i = side.index();
        let v = self.layout.lists[i];
        if v.width() <= 0 || v.height() <= 0 {
            return;
        }
        let r = self.list_window(side, v, self.layout.hbar[i]);
        unsafe {
            SetWindowPos(self.lists[i], 0, r.left, r.top, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        self.clip_lists();
    }

    /// 這一條現在的位置（不用捲、沒顯示時 None）
    fn bar_geom(&self, bar: usize) -> Option<Geom> {
        let s = |v: i32| self.theme.s(v);
        let (range, view, card, header, horizontal, corner) = if bar == TREE_BAR {
            if self.rail() {
                return None;
            }
            let range = window_range(self.tree, false)?;
            let card = self.layout.sidebar;
            (range, self.tree_rect(&self.layout, card.bottom - s(12)), card, 0, false, s(12))
        } else {
            let side = Side::from_index(bar / 2);
            let horizontal = bar % 2 == 1;
            let i = side.index();
            if side == Side::Right && !self.ws.dual {
                return None;
            }
            let (range, header) = if self.shows_drives(side) {
                if horizontal {
                    return None;
                }
                (drives::scroll_range(self.drive_views[i])?, 0)
            } else {
                let list = self.lists[i];
                let range = window_range(list, horizontal)?;
                let header = if self.view[i] == ViewMode::Details { client_rect(send(list, LVM_GETHEADER, 0, 0) as HWND).height() } else { 0 };
                (range, header)
            };
            (range, self.layout.lists[i], self.layout.panes[i], header, horizontal, s(10))
        };
        let wide = s(core::WIDTH_HOT);
        let (strip, hover, press) = if horizontal {
            let left = view.left.max(card.left + corner);
            let right = view.right.min(card.right - corner);
            let bottom = view.bottom + s(5);
            let strip = RECT { left, top: bottom - wide, right, bottom };
            (strip, RECT { top: view.bottom - s(6), ..strip }, RECT { top: view.bottom, ..strip })
        } else {
            let top = (view.top + header).max(card.top + corner);
            let bottom = view.bottom.min(card.bottom - corner);
            let right = card.right - s(2);
            let strip = RECT { left: right - wide, top, right, bottom };
            (strip, RECT { left: view.right - s(6), ..strip }, RECT { left: view.right, ..strip })
        };
        (strip.width() > 0 && strip.height() > 0).then_some(Geom { range, strip, hover, press, horizontal })
    }

    /// 寬 `width` 的細線畫在哪裡
    fn thumb_rect(&self, g: &Geom, width: i32) -> Option<RECT> {
        let (off, len) = core::thumb(g.range, g.length(), self.theme.s(core::MIN_LENGTH))?;
        Some(if g.horizontal {
            RECT { left: g.strip.left + off, right: g.strip.left + off + len, top: g.strip.bottom - width, bottom: g.strip.bottom }
        } else {
            RECT { left: g.strip.right - width, right: g.strip.right, top: g.strip.top + off, bottom: g.strip.top + off + len }
        })
    }

    /// 主視窗畫完卡片後畫細線
    pub(super) fn paint_bars(&self, dc: HDC) {
        let now = anim::now();
        let p = &self.theme.pal;
        let mut frames = Vec::new();
        for bar in 0..BARS {
            let Some(g) = self.bar_geom(bar) else { continue };
            let state = &self.bars.bar[bar];
            if state.fading(now) {
                frames.push(g.strip);
            }
            let alpha = if self.bars.always { 1.0 } else { state.alpha(now) };
            if alpha <= 0.0 {
                continue;
            }
            let (ink, ground) = if bar == TREE_BAR { (p.sidebar_muted, p.sidebar) } else { (p.muted, p.surface) };
            let (mix, width) = style(state);
            let width = self.theme.s(width);
            if let Some(r) = self.thumb_rect(&g, width) {
                theme::round_rect(dc, &r, width, Some(theme::blend(theme::blend(ink, ground, mix), ground, alpha)), None);
            }
        }
        anim::request_rects(self.hwnd, frames);
    }

    fn bar_invalidate(&mut self, bar: usize) {
        let strip = self.bar_geom(bar).map(|g| g.strip);
        let old = std::mem::replace(&mut self.bars.strip[bar], strip);
        for r in [old, strip].into_iter().flatten() {
            unsafe {
                InvalidateRect(self.hwnd, &r, 0);
            }
        }
    }

    /// 下一次要開始淡出時叫醒（沒有要淡出的就不留計時器）
    fn bar_arm(&self) {
        let next = self.bars.bar.iter().filter_map(Bar::due).fold(f64::INFINITY, f64::min);
        unsafe {
            if next.is_finite() && !self.bars.always {
                SetTimer(self.hwnd, TIMER_SCROLLBAR, (next - anim::now()).clamp(10.0, 5_000.0) as u32, std::ptr::null());
            } else {
                KillTimer(self.hwnd, TIMER_SCROLLBAR);
            }
        }
    }

    pub(super) fn on_scrollbar_timer(&mut self) {
        let now = anim::now();
        let fade = anim::dur(core::FADE_OUT_MS);
        for bar in 0..BARS {
            let was = self.bars.bar[bar].alpha(now);
            self.bars.bar[bar].tick(now, fade);
            let state = &self.bars.bar[bar];
            if state.fading(now) || state.alpha(now) != was {
                self.bar_invalidate(bar);
            }
        }
        self.bar_arm();
    }

    /// 清單、側欄或「本機」頁重畫、捲動之後：位置變了就讓細線出現，範圍變了就重畫
    pub(super) fn bar_observe(&mut self, bar: usize) {
        if bar != TREE_BAR && self.updating_list {
            return;
        }
        let range = self.bar_geom(bar).map(|g| g.range);
        if range == self.bars.range[bar] {
            return;
        }
        self.bars.range[bar] = range;
        let now = anim::now();
        match range {
            Some(r) => {
                if self.bars.bar[bar].observe(r.pos, now) {
                    self.bars.bar[bar].show(now, anim::dur(core::FADE_IN_MS));
                    self.bar_arm();
                }
            }
            None => {
                self.bars.bar[bar].hide();
                self.bars.bar[bar].reset(None, now);
            }
        }
        self.bar_invalidate(bar);
    }

    /// 換了內容或版面（打開資料夾、切換分頁、重新整理）：只記下位置，不讓細線閃出來
    pub(super) fn bar_reset(&mut self, bar: usize) {
        let range = self.bar_geom(bar).map(|g| g.range);
        self.bars.range[bar] = range;
        if range.is_none() {
            self.bars.bar[bar].hide();
        }
        self.bars.bar[bar].reset(range.map(|r| r.pos), anim::now());
        self.bar_invalidate(bar);
    }

    /// 背景更新了內容：位置跟著記下、不閃出來，也不擋住使用者接著捲（不設安靜期）
    pub(super) fn bar_note(&mut self, bar: usize) {
        let range = self.bar_geom(bar).map(|g| g.range);
        self.bars.range[bar] = range;
        if range.is_none() {
            self.bars.bar[bar].hide();
        }
        self.bars.bar[bar].note(range.map(|r| r.pos));
        self.bar_invalidate(bar);
    }

    pub(super) fn bar_note_side(&mut self, side: Side) {
        self.bar_note(list_bar(side, false));
        self.bar_note(list_bar(side, true));
    }

    pub(super) fn bar_reset_side(&mut self, side: Side) {
        self.bar_reset(list_bar(side, false));
        self.bar_reset(list_bar(side, true));
    }

    /// 滑鼠在主視窗座標 `pt`（None：離開了）
    pub(super) fn bar_pointer(&mut self, pt: Option<POINT>) {
        let now = anim::now();
        let mut changed = false;
        for bar in 0..BARS {
            let on = pt.is_some_and(|p| self.bar_geom(bar).is_some_and(|g| g.hover.contains(p.x, p.y)));
            if on != self.bars.bar[bar].hover {
                self.bars.bar[bar].set_hover(on, now, anim::dur(core::FADE_IN_MS));
                self.bar_invalidate(bar);
                changed = true;
            }
        }
        if changed {
            self.bar_arm();
        }
    }

    /// 清單、側欄、「本機」頁收到的滑鼠移動（`lparam` 是那個視窗的座標）
    pub(super) fn bar_pointer_from(&mut self, child: HWND, lparam: LPARAM) {
        let mut pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        unsafe {
            ClientToScreen(child, &mut pt);
            ScreenToClient(self.hwnd, &mut pt);
        }
        self.bar_pointer(Some(pt));
        // 移出這個視窗時要收得到通知
        if self.bars.bar.iter().any(|b| b.hover) {
            track_mouse_leave(child);
        }
    }

    /// 在空隙按下：按在細線上就開始拖，上方或下方就翻一頁
    pub(super) fn bar_press(&mut self, x: i32, y: i32) -> bool {
        for bar in 0..BARS {
            let Some(g) = self.bar_geom(bar).filter(|g| g.press.contains(x, y)) else { continue };
            let Some((off, len)) = core::thumb(g.range, g.length(), self.theme.s(core::MIN_LENGTH)) else { continue };
            self.bars.bar[bar].show(anim::now(), anim::dur(core::FADE_IN_MS));
            let at = g.along(x, y);
            if at >= off && at < off + len {
                self.bars.bar[bar].drag = Some(at - off);
            } else {
                let to = g.range.page_from(at >= off + len);
                self.bar_scroll(bar, &g, to);
            }
            self.bar_invalidate(bar);
            self.bar_arm();
            return true;
        }
        false
    }

    pub(super) fn bar_dragging(&self) -> bool {
        self.bars.bar.iter().any(|b| b.drag.is_some())
    }

    /// 拖曳中的滑鼠移動
    pub(super) fn bar_drag(&mut self, x: i32, y: i32) -> bool {
        let Some(bar) = (0..BARS).find(|&b| self.bars.bar[b].drag.is_some()) else { return false };
        let Some(g) = self.bar_geom(bar) else { return true };
        let offset = g.along(x, y) - self.bars.bar[bar].drag.unwrap_or(0);
        let to = core::position_at(g.range, g.length(), self.theme.s(core::MIN_LENGTH), offset);
        self.bar_scroll(bar, &g, to);
        true
    }

    /// 放開滑鼠（或被別的視窗搶走）
    pub(super) fn bar_release(&mut self) -> bool {
        let Some(bar) = (0..BARS).find(|&b| self.bars.bar[b].drag.is_some()) else { return false };
        self.bars.bar[bar].release(anim::now());
        self.bar_invalidate(bar);
        self.bar_arm();
        true
    }

    /// 捲到 `to`（和 GetScrollInfo 同樣的單位）。不送 WM_VSCROLL 的拖曳位置：它只有 16 位元
    fn bar_scroll(&mut self, bar: usize, g: &Geom, to: i32) {
        if to == g.range.pos {
            return;
        }
        if bar == TREE_BAR {
            let mut item = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0);
            for _ in g.range.min..to {
                let next = send(self.tree, TVM_GETNEXTITEM, TVGN_NEXTVISIBLE, item);
                if next == 0 {
                    break;
                }
                item = next;
            }
            send(self.tree, TVM_SELECTITEM, TVGN_FIRSTVISIBLE, item);
            unsafe {
                UpdateWindow(self.tree);
            }
        } else {
            let side = Side::from_index(bar / 2);
            if self.shows_drives(side) {
                drives::scroll_to(self.drive_views[side.index()], to);
            } else {
                let list = self.lists[side.index()];
                let delta = (i64::from(to) - i64::from(g.range.pos)) * i64::from(self.scroll_unit(side, g.horizontal));
                let delta = delta.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as isize;
                let (dx, dy) = if g.horizontal { (delta, 0) } else { (0, delta) };
                send(list, LVM_SCROLL, dx as usize, dy);
                unsafe {
                    UpdateWindow(list);
                }
            }
        }
        self.bar_observe(bar);
    }

    /// 捲動單位是幾像素：詳細資料檢視直向是列、清單檢視橫向是欄，其他已經是像素
    fn scroll_unit(&self, side: Side, horizontal: bool) -> i32 {
        let list = self.lists[side.index()];
        match (self.view[side.index()], horizontal) {
            (ViewMode::Details, false) => {
                let mut r = RECT { left: LVIR_BOUNDS, ..RECT::default() };
                send(list, LVM_GETITEMRECT, 0, &mut r as *mut RECT as LPARAM);
                r.height().max(1)
            }
            (ViewMode::List, true) => send(list, LVM_GETCOLUMNWIDTH, 0, 0).max(1) as i32,
            _ => 1,
        }
    }

    /// 系統設定變了：重讀「一律顯示捲軸」
    pub(super) fn bar_settings(&mut self) {
        self.bars.always = always_shown();
        for bar in 0..BARS {
            self.bar_invalidate(bar);
        }
        self.bar_arm();
    }
}

// ---------------------------------------------------------------- 自己捲動的小視窗

/// [`Thin`] 淡出用的計時器編號（主人視窗的 WM_TIMER）
pub(super) const TIMER_THIN: usize = 0xF7B0;

/// 說明、快速鍵清單、批次重新命名用的一條直的細線：畫在主人視窗右邊的空白處，樣子和主視窗的一樣。
/// 範圍與位置由主人告訴它（和 SCROLLINFO 同樣的意思），滑鼠訊息也由主人轉過來（座標是主人視窗的）。
#[derive(Default)]
pub(super) struct Thin {
    bar: Bar,
    /// 不用捲時是 None
    range: Option<Range>,
    /// 軌道（寬度是滑鼠移上去時的寬度）
    track: RECT,
    always: bool,
}

impl Thin {
    pub(super) fn new() -> Thin {
        Thin { always: always_shown(), ..Thin::default() }
    }

    /// 放不下時一直看得到（高度固定的小清單：不捲也要看得出下面還有）
    pub(super) fn keep_visible(mut self) -> Thin {
        self.always = true;
        self
    }

    /// 版面決定軌道：右緣 `right`，從 `top` 到 `bottom`
    pub(super) fn place(&mut self, right: i32, top: i32, bottom: i32) {
        let wide = app::theme().s(core::WIDTH_HOT);
        self.track = RECT { left: right - wide, top, right, bottom };
    }

    /// 使用者捲動之後（滾輪、按鍵、拖曳）：位置真的變了就出現
    pub(super) fn scrolled(&mut self, hwnd: HWND, range: Range) {
        let range = range.scrollable().then_some(range);
        if range == self.range {
            return;
        }
        self.range = range;
        let now = anim::now();
        match range {
            Some(r) => {
                if self.bar.observe(r.pos, now) {
                    self.bar.show(now, anim::dur(core::FADE_IN_MS));
                    self.arm(hwnd);
                }
            }
            None => self.bar.hide(),
        }
        self.invalidate(hwnd);
    }

    /// 換了內容或版面：只記下位置，不閃出來
    pub(super) fn reset(&mut self, hwnd: HWND, range: Range) {
        self.range = range.scrollable().then_some(range);
        if self.range.is_none() {
            self.bar.hide();
        }
        self.bar.reset(self.range.map(|r| r.pos), anim::now());
        self.invalidate(hwnd);
    }

    pub(super) fn paint(&self, hwnd: HWND, dc: HDC, ink: u32, ground: u32) {
        let Some(range) = self.range else { return };
        let now = anim::now();
        if self.bar.fading(now) {
            anim::request_rects(hwnd, vec![self.track]);
        }
        let alpha = if self.always { 1.0 } else { self.bar.alpha(now) };
        if alpha <= 0.0 {
            return;
        }
        let (mix, width) = style(&self.bar);
        let width = app::theme().s(width);
        let Some((off, len)) = core::thumb(range, self.track.height(), app::theme().s(core::MIN_LENGTH)) else { return };
        let r = RECT { left: self.track.right - width, right: self.track.right, top: self.track.top + off, bottom: self.track.top + off + len };
        theme::round_rect(dc, &r, width, Some(theme::blend(theme::blend(ink, ground, mix), ground, alpha)), None);
    }

    /// 滑鼠移動（None：離開了視窗）
    pub(super) fn hover(&mut self, hwnd: HWND, at: Option<(i32, i32)>) {
        let t = self.track;
        let on = self.range.is_some() && at.is_some_and(|(x, y)| x >= t.left - app::theme().s(6) && x < t.right && y >= t.top && y < t.bottom);
        if on != self.bar.hover {
            self.bar.set_hover(on, anim::now(), anim::dur(core::FADE_IN_MS));
            self.arm(hwnd);
            self.invalidate(hwnd);
        }
    }

    /// 在 (x, y) 按下：None 不在軌道上；Some(Some(pos)) 翻一頁到 pos；Some(None) 開始拖（主人要 SetCapture）
    pub(super) fn press(&mut self, hwnd: HWND, x: i32, y: i32) -> Option<Option<i32>> {
        let range = self.range?;
        if !self.track.contains(x, y) {
            return None;
        }
        let (off, len) = core::thumb(range, self.track.height(), app::theme().s(core::MIN_LENGTH))?;
        self.bar.show(anim::now(), anim::dur(core::FADE_IN_MS));
        let at = y - self.track.top;
        let to = if at >= off && at < off + len {
            self.bar.drag = Some(at - off);
            None
        } else {
            Some(range.page_from(at >= off + len))
        };
        self.arm(hwnd);
        self.invalidate(hwnd);
        Some(to)
    }

    pub(super) fn dragging(&self) -> bool {
        self.bar.drag.is_some()
    }

    /// 拖曳中的滑鼠移動：要捲到哪裡
    pub(super) fn drag(&self, y: i32) -> Option<i32> {
        let grab = self.bar.drag?;
        Some(core::position_at(self.range?, self.track.height(), app::theme().s(core::MIN_LENGTH), y - self.track.top - grab))
    }

    /// 放開滑鼠（或被別的視窗搶走）
    pub(super) fn release(&mut self, hwnd: HWND) {
        if self.bar.drag.is_some() {
            self.bar.release(anim::now());
            self.arm(hwnd);
            self.invalidate(hwnd);
        }
    }

    /// WM_TIMER（[`TIMER_THIN`]）
    pub(super) fn timer(&mut self, hwnd: HWND) {
        self.bar.tick(anim::now(), anim::dur(core::FADE_OUT_MS));
        self.invalidate(hwnd);
        self.arm(hwnd);
    }

    /// 系統設定變了：重讀「一律顯示捲軸」
    pub(super) fn settings_changed(&mut self, hwnd: HWND) {
        self.always = always_shown();
        self.invalidate(hwnd);
    }

    fn arm(&self, hwnd: HWND) {
        unsafe {
            match self.bar.due().filter(|_| !self.always) {
                Some(at) => {
                    SetTimer(hwnd, TIMER_THIN, (at - anim::now()).clamp(10.0, 5_000.0) as u32, std::ptr::null());
                }
                None => {
                    KillTimer(hwnd, TIMER_THIN);
                }
            }
        }
    }

    fn invalidate(&self, hwnd: HWND) {
        unsafe {
            InvalidateRect(hwnd, &self.track, 0);
        }
    }
}
