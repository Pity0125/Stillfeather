//! 反鋸齒的圓角與分頁外形、去掉彩色邊的圖示字（覆蓋率的算法在 `feather_core::smooth`）。
//!
//! 直邊本來就落在整像素上，照舊用 FillRect；只有彎的地方照覆蓋率上色成一張預乘 alpha 的小圖，用
//! AlphaBlend 疊上去。小圖放在每個執行緒一份的暫存 DIB，覆蓋率依大小快取。
//! 邊緣是半透明疊上去的：畫之前要先鋪好底色，不要沒清背景就在同一塊上一直重畫。

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use feather_core::smooth::{self as shape, Mask};

use super::sys::*;
use super::theme::fill;

#[derive(Clone, Copy, PartialEq)]
enum Key {
    Rect { w: i32, h: i32, ew: i32, eh: i32, border: bool },
    Tab { span: i32, height: i32, corner: i32, flare: i32, outline: bool },
    /// `stroke` 是百分之一像素
    Cloud { w: i32, h: i32, stroke: i32 },
    Check { size: i32 },
}

/// 覆蓋率最多快取幾種大小（拖著改視窗寬度時，分頁的寬度一直在變）
const CACHED: usize = 64;

/// 上好色的小圖：32 位元、由上到下的 DIB，選在自己的記憶體 DC 上
struct Scratch {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Scratch {
    fn new(w: i32, h: i32) -> Option<Scratch> {
        unsafe {
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(0, &BITMAPINFO::top_down_32(w, h), DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Scratch { dc, bitmap, old, bits: bits as *mut u32, w, h })
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

thread_local! {
    static SCRATCH: RefCell<Option<Scratch>> = const { RefCell::new(None) };
    static MASKS: RefCell<Vec<(Key, Rc<Mask>)>> = const { RefCell::new(Vec::new()) };
}

/// 這個大小的覆蓋率：算過的直接拿，沒算過的算一次記下來（滿了丟最早的）
fn mask(key: Key) -> Rc<Mask> {
    MASKS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some((_, mask)) = m.iter().find(|(k, _)| *k == key) {
            return mask.clone();
        }
        let mask = Rc::new(match key {
            Key::Rect { w, h, ew, eh, border } => shape::round_rect(w, h, ew, eh, border),
            Key::Tab { span, height, corner, flare, outline } => shape::tab(span, height, corner, flare, outline),
            Key::Cloud { w, h, stroke } => shape::cloud(w, h, stroke as f32 / 100.0),
            Key::Check { size } => shape::check(size, (size as f32 * 0.15).max(1.2)),
        });
        if m.len() >= CACHED {
            m.remove(0);
        }
        m.push((key, mask.clone()));
        mask
    })
}

/// 至少 `w` × `h` 的暫存圖（不夠大才重建）
fn with_scratch(w: i32, h: i32, use_it: impl FnOnce(&mut Scratch)) {
    SCRATCH.with(|s| {
        let mut s = s.borrow_mut();
        if s.as_ref().is_none_or(|s| s.w < w || s.h < h) {
            let (old_w, old_h) = s.as_ref().map_or((64, 64), |s| (s.w, s.h));
            *s = Scratch::new(old_w.max(w), old_h.max(h));
        }
        let Some(s) = s.as_mut() else { return };
        // 上一次的 AlphaBlend 可能還在 GDI 的批次裡，改寫像素前先送出去
        unsafe {
            GdiFlush();
        }
        use_it(s);
    });
}

impl Scratch {
    /// 第 `y` 列的前 `w` 個像素
    fn row(&mut self, y: i32, w: i32) -> &mut [u32] {
        assert!(y >= 0 && y < self.h && w >= 0 && w <= self.w);
        unsafe { std::slice::from_raw_parts_mut(self.bits.add((y * self.w) as usize), w as usize) }
    }
}

/// COLORREF 是 0x00BBGGRR，DIB 的像素是 0x00RRGGBB
fn rgb(c: COLORREF) -> u32 {
    ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// 把 `mask` 上色到暫存圖，再讓 `draw` 從暫存圖的 DC 貼出去。顏色是 COLORREF。
fn painted(mask: &Mask, fill_color: Option<COLORREF>, border: Option<COLORREF>, draw: impl FnOnce(HDC)) {
    let (fill_color, border) = (fill_color.map(rgb), border.map(rgb));
    if mask.w <= 0 || mask.h <= 0 {
        return;
    }
    with_scratch(mask.w, mask.h, |s| {
        for y in 0..mask.h {
            for (x, out) in s.row(y, mask.w).iter_mut().enumerate() {
                *out = shape::pixel(mask.at(x as i32, y), fill_color, border);
            }
        }
        draw(s.dc);
    });
}

/// 圖示字：照 ClearType 畫到暫存圖上，再把紅綠藍三個子像素的覆蓋率平均成一個透明度疊到 `r`——
/// 筆畫的粗細和直接畫上去一樣，但沒有紅藍色的邊。`text` 和 `format` 同 DrawTextW。
pub fn glyph(hdc: HDC, text: &[u16], r: &RECT, font: HFONT, color: COLORREF, format: u32) {
    let (w, h) = (r.width(), r.height());
    if w <= 0 || h <= 0 {
        return;
    }
    let color = rgb(color);
    // 淺色字照「黑底白字」、深色字照「白底黑字」畫，取到的覆蓋率才和原本的粗細一致
    let light = shape::is_light(color);
    let (back, ink) = if light { (0, 0x00FF_FFFF) } else { (0x00FF_FFFF, 0) };
    with_scratch(w, h, |s| {
        for y in 0..h {
            s.row(y, w).fill(back);
        }
        unsafe {
            let old = SelectObject(s.dc, font);
            SetBkMode(s.dc, TRANSPARENT);
            SetTextColor(s.dc, ink);
            let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
            DrawTextW(s.dc, text.as_ptr(), text.len() as i32, &mut rc, format);
            SelectObject(s.dc, old);
            GdiFlush();
        }
        for y in 0..h {
            for pixel in s.row(y, w) {
                let a = shape::glyph_alpha(*pixel, light);
                *pixel = shape::pixel((a, a), Some(color), None);
            }
        }
        blend(hdc, *r, s.dc, (0, 0));
    });
}

/// 把暫存圖從 `(sx, sy)` 起、和 `to` 一樣大的範圍照透明度疊到 `to`
fn blend(hdc: HDC, to: RECT, src: HDC, (sx, sy): (i32, i32)) {
    let (w, h) = (to.right - to.left, to.bottom - to.top);
    if w > 0 && h > 0 {
        let f = BLENDFUNCTION { BlendOp: AC_SRC_OVER, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA };
        unsafe {
            GdiAlphaBlend(hdc, to.left, to.top, w, h, src, sx, sy, w, h, f);
        }
    }
}

/// 圓角矩形（`radius` 是角落橢圓的寬高，同 GDI `RoundRect`）：填色、框線都可以不要
pub fn round_rect(hdc: HDC, r: &RECT, radius: i32, fill_color: Option<COLORREF>, border: Option<COLORREF>) {
    let (w, h) = (r.width(), r.height());
    if w <= 0 || h <= 0 || (fill_color.is_none() && border.is_none()) {
        return;
    }
    let (ew, eh) = (radius.clamp(0, w), radius.clamp(0, h));
    // 角落在左右、上下各佔幾個像素；兩個角碰在一起時（圓形、膠囊）把整個寬高分給它們
    let (cw, ch) = if ew < 2 || eh < 2 { (0, 0) } else { ((ew + 1) / 2, (eh + 1) / 2) };
    let lw = cw.min((w + 1) / 2);
    let rw = cw.min(w - lw);
    let th = ch.min((h + 1) / 2);
    let bh = ch.min(h - th);
    let at = |left: i32, top: i32, right: i32, bottom: i32| RECT { left, top, right, bottom };
    // 直邊和中間
    if let Some(c) = fill_color {
        fill(hdc, &at(r.left + lw, r.top, r.right - rw, r.top + th), c);
        fill(hdc, &at(r.left + lw, r.bottom - bh, r.right - rw, r.bottom), c);
        fill(hdc, &at(r.left, r.top + th, r.right, r.bottom - bh), c);
    }
    if let Some(c) = border {
        fill(hdc, &at(r.left + lw, r.top, r.right - rw, r.top + 1), c);
        fill(hdc, &at(r.left + lw, r.bottom - 1, r.right - rw, r.bottom), c);
        fill(hdc, &at(r.left, r.top + th, r.left + 1, r.bottom - bh), c);
        fill(hdc, &at(r.right - 1, r.top + th, r.right, r.bottom - bh), c);
    }
    if cw == 0 {
        return;
    }
    // 四個角：(lw + rw) × (th + bh) 的小圓角矩形，四個角和這塊的四個角一模一樣
    let m = mask(Key::Rect { w: lw + rw, h: th + bh, ew, eh, border: border.is_some() });
    painted(&m, fill_color, border, |src| {
        blend(hdc, at(r.left, r.top, r.left + lw, r.top + th), src, (0, 0));
        blend(hdc, at(r.right - rw, r.top, r.right, r.top + th), src, (lw, 0));
        blend(hdc, at(r.left, r.bottom - bh, r.left + lw, r.bottom), src, (0, th));
        blend(hdc, at(r.right - rw, r.bottom - bh, r.right, r.bottom), src, (lw, th));
    });
}

/// 分頁外形：`r` 的左右是直邊、上緣在 `top`，底邊開著接到 `bottom`；`corner` 是上緣圓角、`flare` 是底下
/// 喇叭口的半徑（往左右伸出 `r`，位置的算法見 `feather_core::smooth::tab`）
pub fn tab(hdc: HDC, r: &RECT, corner: i32, flare: i32, fill_color: COLORREF, outline: Option<COLORREF>) {
    if r.width() <= 0 || r.height() <= 0 {
        return;
    }
    let m = mask(Key::Tab { span: r.width(), height: r.height(), corner, flare, outline: outline.is_some() });
    let to = RECT { left: r.left - flare, top: r.top, right: r.left - flare + m.w, bottom: r.top + m.h };
    painted(&m, Some(fill_color), outline, |src| blend(hdc, to, src, (0, 0)));
}

/// 寬 `width` 的雲朵畫在 `area` 中央；`stroke` 是外框粗細（相對於寬度，0 是實心）
pub fn cloud(hdc: HDC, area: &RECT, width: i32, stroke: f32, color: COLORREF) {
    let w = width.max(4);
    let h = (w * 2 / 3).max(3);
    let stroke = if stroke > 0.0 { (w as f32 * stroke).max(1.3) } else { 0.0 };
    let m = mask(Key::Cloud { w, h, stroke: (stroke * 100.0) as i32 });
    let left = area.left + (area.width() - w) / 2;
    let top = area.top + (area.height() - h) / 2;
    painted(&m, Some(color), None, |src| blend(hdc, RECT { left, top, right: left + w, bottom: top + h }, src, (0, 0)));
}

/// 打勾，畫滿 `area`（正方形）
pub fn check(hdc: HDC, area: &RECT, color: COLORREF) {
    let size = area.width();
    if size <= 0 {
        return;
    }
    let m = mask(Key::Check { size });
    painted(&m, Some(color), None, |src| blend(hdc, *area, src, (0, 0)));
}
