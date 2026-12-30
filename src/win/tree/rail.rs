//! 收合的側欄：只剩一直行圖示（Ctrl+B 或側欄右緣的小箭頭切換，設定裡可以調圖示大小）。
//! 用的還是同一棵樹狀圖（鍵盤、拖放、右鍵選單都照舊），只是子資料夾不展開、每列只畫置中的圖示：
//! 磁碟在右下角標代號，一般的釘選資料夾標名稱的第一個字，游標停著顯示名稱（磁碟另外顯示剩餘空間）。

use super::*;

/// 圖示方塊的邊長（邏輯像素）：100% 是 28
fn badge(percent: u32) -> i32 {
    (28 * percent as i32 + 50) / 100
}

/// 自訂圖片與 Windows 樣式的圖示邊長（實際像素）：沒有底色方塊，佔方塊的七分之五（100% 是 20）
fn windows_px(badge: i32) -> i32 {
    (badge * 5 + 3) / 7
}

/// 位置圖示的主色（深色模式稍微提亮）
fn place_color(t: &theme::Theme, place: Place) -> COLORREF {
    let (_, base) = place.style(t.pal.accent);
    if t.pal.dark {
        theme::blend(rgb(255, 255, 255), base, 0.2)
    } else {
        base
    }
}

/// 收合時側欄卡片的寬度（邏輯像素）。多留一點空間，項目多到出現捲軸時圖示也不會被蓋住
pub(in crate::win) fn rail_width(percent: u32) -> i32 {
    badge(percent) + 32
}

/// 收合時的圖示：淡色圓角方塊裡的彩色圖形（`background` 是底下的顏色）。回傳圖形的顏色
unsafe fn draw_badge(hdc: HDC, t: &theme::Theme, icon: &RECT, place: Place, background: COLORREF, font: HFONT) -> COLORREF {
    let p = &t.pal;
    let glyph = place.style(p.accent).0;
    let color = place_color(t, place);
    theme::round_rect(hdc, icon, icon.width() / 3, Some(theme::blend(color, background, if p.dark { 0.26 } else { 0.18 })), None);
    if let Some(stroke) = super::cloud_stroke(place) {
        super::super::smooth::cloud(hdc, icon, icon.width() * 3 / 5, stroke, color);
    } else {
        theme::draw_text(hdc, &glyph.to_string(), icon, font, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    color
}

/// 圖示右下角的小標籤：磁碟代號、資料夾名稱的第一個字
unsafe fn draw_tag(hdc: HDC, t: &theme::Theme, icon: &RECT, tag: &str, color: COLORREF) {
    let p = &t.pal;
    let f = &t.fonts;
    let h = theme::text_width(hdc, "國", f.small_bold) + t.s(3);
    let w = (theme::text_width(hdc, tag, f.small_bold) + t.s(6)).max(h);
    let r = RECT::new(icon.right - w + t.s(5), icon.bottom - h + t.s(4), w, h);
    theme::round_rect(hdc, &r, t.s(7), Some(p.sidebar), Some(theme::blend(color, p.sidebar, 0.45)));
    theme::draw_text(hdc, tag, &r, f.small_bold, p.sidebar_ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

/// 設定裡圖示大小的預覽：常用位置、資料夾、磁碟各一個，和側欄上一樣大。`rail`：收合的側欄（有小標籤），否則是展開的
pub(in crate::win) unsafe fn paint_size_sample(hdc: HDC, area: RECT, percent: u32, rail: bool) {
    let t = app::theme();
    let p = &t.pal;
    theme::round_rect(hdc, &area, t.s(10), Some(p.sidebar), Some(p.line));
    let size = t.s(if rail { badge(percent) } else { crate::win::icons::TREE_SLOT * percent as i32 / 100 });
    let font = theme::icon_font_px(t.fonts.icon_face, size * 52 / 100);
    let mut x = area.left + t.s(14);
    let y = (area.top + area.bottom - size) / 2;
    for (place, tag) in [(Place::Home, None), (Place::Folder, Some("A")), (Place::Documents, None), (Place::SystemDrive, Some("C")), (Place::Removable, Some("D"))] {
        // 放不下的不畫
        if x + size > area.right - t.s(10) {
            break;
        }
        let icon = RECT::new(x, y, size, size);
        let drawn = placeicons::look(place, &sample_path(place), false).is_some_and(|l| placeicons::draw(hdc, &icon, &l, windows_px(size)));
        let color = if drawn { p.sidebar_muted } else { draw_badge(hdc, t, &icon, place, p.sidebar, font) };
        if let Some(tag) = tag.filter(|_| rail) {
            draw_tag(hdc, t, &icon, tag, color);
        }
        x += size + t.s(14);
    }
    DeleteObject(font);
}

/// 設定「自訂圖示」裡的一格：換過的畫使用者的圖片，沒換的畫底（`windows`：Windows 的圖示，否則簡約的）
pub(in crate::win) unsafe fn paint_place_sample(hdc: HDC, icon: &RECT, place: Place, background: COLORREF, windows: bool) {
    let size = icon.width();
    if crate::win::customicons::draw(hdc, icon, placeicons::kind(place), size) || (windows && placeicons::draw_windows(hdc, icon, place, &sample_path(place), size)) {
        return;
    }
    let t = app::theme();
    let font = theme::icon_font_px(t.fonts.icon_face, size * 52 / 100);
    draw_badge(hdc, t, icon, place, background, font);
    DeleteObject(font);
}

/// 設定裡預覽用的路徑：常用資料夾、系統磁碟（其他種類用不到路徑）
fn sample_path(place: Place) -> String {
    match place {
        Place::Desktop => fs::known_folder(&fs::FOLDERID_DESKTOP).unwrap_or_default(),
        Place::Documents => fs::known_folder(&fs::FOLDERID_DOCUMENTS).unwrap_or_default(),
        Place::Downloads => fs::known_folder(&fs::FOLDERID_DOWNLOADS).unwrap_or_default(),
        Place::Pictures => fs::known_folder(&fs::FOLDERID_PICTURES).unwrap_or_default(),
        Place::Music => fs::known_folder(&fs::FOLDERID_MUSIC).unwrap_or_default(),
        Place::Videos => fs::known_folder(&fs::FOLDERID_VIDEOS).unwrap_or_default(),
        Place::Cloud => fs::known_folder(&fs::FOLDERID_SKYDRIVE).unwrap_or_default(),
        Place::SystemDrive => std::env::var("SystemDrive").map(|d| format!("{d}\\")).unwrap_or_default(),
        _ => String::new(),
    }
}

impl App {
    /// 側欄是收合的
    pub(in crate::win) fn rail(&self) -> bool {
        self.settings.sidebar_collapsed
    }

    /// 圖示方塊的邊長（實際像素）
    pub(in crate::win) fn rail_badge_px(&self) -> i32 {
        self.s(badge(self.settings.rail_icon_size))
    }

    /// 樹狀圖的列高：收合時跟著圖示大小（要是偶數）
    pub(super) fn rail_row_height(&self) -> i32 {
        (self.rail_badge_px() + self.s(12) + 1) & !1
    }

    /// 收合時圖示放大後，整排可能比視窗高：先把列距縮緊（最少留 4 點），放得下就不用捲。
    /// 還是放不下時不顯示捲軸（會把圖示擠歪）：側欄樹往右加寬、把捲軸那一塊裁掉，滾輪照常捲。
    pub(in crate::win) fn fit_rail_rows(&self) {
        if self.tree == 0 {
            return;
        }
        let base = self.tree_rect(&self.layout, self.layout.sidebar.bottom - self.s(12));
        if !self.rail() {
            self.fit_tree_rows(base);
            return;
        }
        let first = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0) as HTREEITEM;
        if first == 0 || base.width() <= 0 || base.height() <= 0 {
            unsafe {
                SetWindowRgn(self.tree, 0, 1);
            }
            return;
        }
        let next = |item: HTREEITEM| send(self.tree, TVM_GETNEXTITEM, TVGN_NEXTVISIBLE, item) as HTREEITEM;
        let (mut item, mut rows) = (first, 0);
        while item != 0 {
            rows += 1;
            item = next(item);
        }
        let second = next(first);
        // 第一個標籤展開時，它那一列是空的（收合的側欄只在收起的標籤上畫箭頭）
        let blank_top = second != 0 && send(self.tree, TVM_GETNEXTITEM, TVGN_PARENT, second) as HTREEITEM == first;
        let height = (base.height() / rows).clamp(self.rail_badge_px() + self.s(4), self.rail_row_height()) & !1;
        if send(self.tree, TVM_GETITEMHEIGHT, 0, 0) as i32 != height {
            send(self.tree, TVM_SETITEMHEIGHT, height as usize, 0);
        }
        let place = |width: i32| unsafe {
            SetWindowPos(self.tree, 0, base.left, base.top, width, base.height(), SWP_NOZORDER | SWP_NOACTIVATE);
        };
        place(base.width());
        let fits = height * rows <= base.height();
        let bar = if fits { 0 } else { base.width() - client_rect(self.tree).width() };
        if bar > 0 {
            place(base.width() + bar);
        }
        unsafe {
            // 視窗接手區域物件，不用自己刪
            let visible = if bar > 0 { CreateRectRgn(0, 0, base.width(), base.height()) } else { 0 };
            SetWindowRgn(self.tree, visible, 1);
        }
        if fits {
            send(self.tree, TVM_SELECTITEM, TVGN_FIRSTVISIBLE, first);
        } else if blank_top && height * (rows - 1) <= base.height() {
            // 只差那一列空白：從第一個圖示開始顯示
            send(self.tree, TVM_SELECTITEM, TVGN_FIRSTVISIBLE, second);
        }
        invalidate(self.tree);
    }

    /// 展開的側欄：往右多出一個捲軸寬、裁掉（畫面上的捲動位置是主視窗畫的細線，見 scrollbar.rs）
    fn fit_tree_rows(&self, base: RECT) {
        if base.width() <= 0 || base.height() <= 0 {
            return;
        }
        let bar = crate::win::scrollbar::native_size(self.theme.dpi).0;
        unsafe {
            SetWindowPos(self.tree, 0, base.left, base.top, base.width() + bar, base.height(), SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        crate::win::scrollbar::clip(self.tree, Some((base.width(), base.height())));
    }

    /// 收合、展開側欄，下次開啟照舊
    pub(in crate::win) fn toggle_sidebar(&mut self) {
        let mut settings = self.settings.clone();
        settings.sidebar_collapsed = !settings.sidebar_collapsed;
        // 存不進設定檔時照樣收合，只是下次開啟回到原本的樣子
        if let Err(e) = app::write_settings(&settings) {
            self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
        }
        let _fade = self.crossfade_layout(vec![client_rect(self.hwnd)], anim::CROSSFADE_MS);
        self.settings = settings;
        self.apply_rail_mode();
        self.relayout();
    }

    /// 收合、展開或收合時的圖示大小換了：列高與樹的內容、按鈕的提示跟著換
    pub(in crate::win) fn apply_rail_mode(&mut self) {
        self.hide_rail_tip();
        self.style_tree();
        self.build_tree();
        self.sync_sidebar_button();
    }

    /// 小箭頭的方向與名稱（提示與螢幕閱讀器）
    pub(in crate::win) fn sync_sidebar_button(&mut self) {
        crate::win::controls::set_edge_glyph(self.sidebar_btn, if self.rail() { glyph::CHEVRON_RIGHT } else { glyph::CHEVRON_LEFT });
        set_window_text(self.sidebar_btn, if self.rail() { tr!("展開側欄", "Expand the sidebar", "サイドバーを展開") } else { tr!("收合側欄", "Collapse the sidebar", "サイドバーを折りたたむ") });
        self.set_tooltip(self.sidebar_btn, TTM_UPDATETIPTEXTW);
    }

    /// 收合時的一列
    pub(super) unsafe fn draw_rail_row(&mut self, hdc: HDC, item: HTREEITEM, row: RECT, hot: bool) {
        let p = self.theme.pal;
        theme::fill(hdc, &row, p.sidebar);
        let kind = self.nodes.get(&item).map(|n| n.kind);
        let state = send(self.tree, TVM_GETITEMSTATE, item as usize, (TVIS_SELECTED | TVIS_EXPANDED | TVIS_DROPHILITED) as LPARAM) as u32;
        let selected = state & TVIS_SELECTED != 0;
        let expanded = state & TVIS_EXPANDED != 0;
        let drop_target = state & TVIS_DROPHILITED != 0;

        if kind == Some(NodeKind::Header) {
            self.draw_rail_header(hdc, item, row, hot, expanded, drop_target);
            return;
        }
        if kind == Some(NodeKind::Info) {
            return;
        }

        let badge = self.rail_badge_px();
        let cx = (row.left + row.right) / 2;
        let cy = (row.top + row.bottom) / 2;
        let side = (badge + self.s(8)).min(row.height());
        let pill = RECT::new(cx - side / 2, cy - side / 2, side, side);
        let (sv, hv) = self.tree_fx.observe(item, selected, hot, anim::now(), anim::dur(anim::ROW_MS), anim::dur(anim::HOVER_MS));
        let fill = anim::mix(anim::mix(p.sidebar, p.sidebar_hover, hv), p.sidebar_selected, sv);
        if drop_target || self.pin_merging(item) {
            theme::round_rect(hdc, &pill, self.s(14), Some(theme::blend(p.accent, p.sidebar, 0.16)), Some(p.accent));
        } else if fill != p.sidebar {
            let border = (!p.dark && sv > 0.0).then(|| theme::blend(p.sidebar_ink, fill, 0.08 * sv));
            theme::round_rect(hdc, &pill, self.s(14), Some(fill), border);
        }

        let Some(place) = self.nodes.get(&item).and_then(place_of) else { return };
        let icon = RECT::new(cx - badge / 2, cy - badge / 2, badge, badge);
        let drawn = self.nodes.get(&item).is_some_and(|n| {
            let pinned = matches!(n.kind, NodeKind::Favorite { .. });
            placeicons::look(place, &n.path, pinned).is_some_and(|l| placeicons::draw(hdc, &icon, &l, windows_px(badge)))
        });
        let color = if drawn {
            p.sidebar_muted
        } else {
            let font = self.rail_font(badge * 52 / 100);
            draw_badge(hdc, &self.theme, &icon, place, fill, font)
        };
        if let Some(tag) = self.rail_tag(item) {
            draw_tag(hdc, &self.theme, &icon, &tag, color);
        }
    }

    /// 大標籤在收合時是一條分隔線（收起來的標籤是「›」，點一下展開）
    unsafe fn draw_rail_header(&mut self, hdc: HDC, item: HTREEITEM, row: RECT, hot: bool, expanded: bool, drop_target: bool) {
        let p = self.theme.pal;
        let group = self.nodes.get(&item).is_some_and(|n| n.path.starts_with(GROUP_PREFIX));
        let pin_here = self.drop_pin && self.nodes.get(&item).is_some_and(|n| n.path == FAVORITES_KEY);
        let dragging = self.section_drag.as_ref().is_some_and(|d| d.active && d.item == item);
        let lit = pin_here || (group && drop_target) || self.pin_drop_header() == Some(item) || dragging;
        let inset = RECT { left: row.left + self.s(6), top: row.top + self.s(4), right: row.right - self.s(6), bottom: row.bottom - self.s(4) };
        if lit {
            theme::round_rect(hdc, &inset, self.s(12), Some(theme::blend(p.accent, p.sidebar, 0.14)), Some(p.accent));
        }
        if !expanded {
            let color = if hot || lit { p.sidebar_ink } else { p.sidebar_muted };
            theme::draw_text(hdc, &glyph::CHEVRON_RIGHT.to_string(), &row, self.theme.fonts.icon_small, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            return;
        }
        // 第一個標籤上面不畫線
        if !lit && self.section_headers().first() != Some(&item) {
            let y = (row.top + row.bottom) / 2;
            let line = RECT { left: row.left + self.s(12), top: y, right: row.right - self.s(12), bottom: y + self.s(1).max(1) };
            theme::fill(hdc, &line, theme::blend(p.sidebar_muted, p.sidebar, if hot { 0.7 } else { 0.35 }));
        }
    }

    fn rail_font(&mut self, px: i32) -> HFONT {
        if self.rail_font.0 != px || self.rail_font.1 == 0 {
            if self.rail_font.1 != 0 {
                unsafe {
                    DeleteObject(self.rail_font.1);
                }
            }
            self.rail_font = (px, theme::icon_font_px(self.theme.fonts.icon_face, px));
        }
        self.rail_font.1
    }

    /// 圖示上的小標籤：磁碟代號；沒有專屬圖示的釘選資料夾用名稱的第一個字（一整排一樣的資料夾分得開）
    fn rail_tag(&self, item: HTREEITEM) -> Option<String> {
        let node = self.nodes.get(&item)?;
        let drive_letter = |p: &str| {
            let mut c = p.chars();
            match (c.next(), c.next()) {
                (Some(a), Some(':')) if a.is_ascii_alphabetic() => Some(a.to_ascii_uppercase().to_string()),
                _ => None,
            }
        };
        match node.kind {
            NodeKind::Drive => drive_letter(&node.path),
            NodeKind::Favorite { .. } if paths::is_drive_root(&node.path) => drive_letter(&node.path),
            NodeKind::Favorite { .. } if matches!(place_of(node), Some(Place::Folder | Place::Computer)) => self.tree_item_text(item).chars().next().map(|c| c.to_uppercase().collect()),
            _ => None,
        }
    }

    fn rail_tip_text(&self, item: HTREEITEM) -> Option<String> {
        let node = self.nodes.get(&item)?;
        let label = self.tree_item_text(item);
        match node.kind {
            NodeKind::Info => None,
            NodeKind::Header => {
                let expanded = send(self.tree, TVM_GETITEMSTATE, item as usize, TVIS_EXPANDED as LPARAM) as u32 & TVIS_EXPANDED != 0;
                Some(if expanded { label } else { trf!("{label}（已收起）", "{label} (collapsed)", "{label}（折りたたみ）") })
            }
            NodeKind::Drive => {
                let space = paths::drive_root(&node.path).and_then(|r| self.drive_space.get(&r).copied()).filter(|_| self.settings.sidebar_drive_space);
                Some(match space {
                    Some((free, total)) => format!("{label}\n{}", feather_core::drivepage::space_text(free, total)),
                    None => label,
                })
            }
            _ => Some(label),
        }
    }

    /// 游標在收合的側欄上移動：在那一列右邊顯示名稱
    pub(super) fn rail_hover(&mut self, x: i32, y: i32) {
        if !self.rail() || self.loc_tip == 0 {
            return;
        }
        let mut ht = TVHITTESTINFO { pt: POINT { x, y }, flags: 0, hItem: 0 };
        let item = send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM) as HTREEITEM;
        if item == self.rail_tip {
            return;
        }
        self.hide_rail_tip();
        if item == 0 || self.pin_drag.is_some() || self.section_drag.as_ref().is_some_and(|d| d.active) {
            return;
        }
        let (Some(text), Some(row)) = (self.rail_tip_text(item), self.tree_row_rect(item)) else { return };
        let mut buf = wide(&text);
        let info = self.rail_tip_info(buf.as_mut_ptr());
        send_ptr(self.loc_tip, TTM_UPDATETIPTEXTW, 0, &info);
        let size = send_ptr(self.loc_tip, TTM_GETBUBBLESIZE, 0, &info) as u32;
        let mut at = POINT { x: client_rect(self.tree).right + self.s(10), y: row.top + (row.height() - (size >> 16) as i32) / 2 };
        unsafe {
            ClientToScreen(self.tree, &mut at);
        }
        send(self.loc_tip, TTM_TRACKPOSITION, 0, ((at.y as u32 & 0xFFFF) << 16 | (at.x as u32 & 0xFFFF)) as LPARAM);
        send_ptr(self.loc_tip, TTM_TRACKACTIVATE, 1, &info);
        self.rail_tip = item;
    }

    pub(in crate::win) fn hide_rail_tip(&mut self) {
        if std::mem::take(&mut self.rail_tip) != 0 && self.loc_tip != 0 {
            let info = self.rail_tip_info(std::ptr::null_mut());
            send_ptr(self.loc_tip, TTM_TRACKACTIVATE, 0, &info);
        }
    }

    /// 和清單的所在位置提示共用同一個提示視窗（滑鼠一次只會在一個地方）
    fn rail_tip_info(&self, text: *mut u16) -> TOOLINFOW {
        TOOLINFOW {
            cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
            hwnd: self.hwnd,
            uId: 1,
            rect: RECT::default(),
            hinst: 0,
            lpszText: text,
            lParam: 0,
            lpReserved: std::ptr::null_mut(),
        }
    }

    /// 樹狀圖上算「點到這一列」的位置：收合時圖示在中間，整列都算
    pub(super) fn tree_hit_flags(&self) -> u32 {
        let flags = TVHT_ONITEMICON | TVHT_ONITEMLABEL | TVHT_ONITEMRIGHT;
        if self.rail() {
            flags | TVHT_ONITEMINDENT | TVHT_ONITEMBUTTON
        } else {
            flags
        }
    }
}
