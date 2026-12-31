//! 主視窗的版面：上方各列的高度與寬度、控制項的位置（relayout），以及拖曳分隔線改變寬度。

use super::*;

impl App {
    /// 篩選籤列的內容（作用中分頁的各類型數量與篩選）。
    pub(in crate::win) fn chips_model(&self) -> chips::Model {
        match self.active_tab() {
            Some(t) => chips::Model {
                counts: t.counts,
                filter: t.filter,
                conditions: [t.date.map(|d| d.0.label()), t.size.map(|s| s.label()), t.mark_filter.map(|f| f.label().into())],
                // 沒有任何狀態時不必看清單
                status: t.mark_filter.is_some() || (!self.note_store.statuses.live_is_empty() && t.entries.iter().any(|e| e.status.is_some())),
            },
            None => chips::Model { counts: [0; category::COUNT], filter: Category::All, conditions: [None, None, None], status: false },
        }
    }

    /// 第一列（導覽、路徑列、搜尋）的高度：容得下路徑列最後一段的大字（跟著文字大小放大）
    pub(super) fn top_row_height(&self) -> i32 {
        self.theme.s(40).max(self.theme.fonts.body_heading_height + self.theme.s(14))
    }

    /// 動作列（篩選籤與動作按鈕）的高度（工具列圖示是 `pct`% 時）：容得下篩選籤的字，以及放大的工具列圖示
    /// （圓形按鈕的直徑）
    pub(super) fn action_row_height_at(&self, pct: u32) -> i32 {
        scale(34 * pct as i32 / 100, self.theme.dpi).max(self.theme.fonts.body_height + self.theme.s(12))
    }

    /// 「新增資料夾」與「排序」「檢視」的寬度：工具列圖示放大時，加上圖示（膠囊 22、下拉選單 22 + 箭頭 18）多佔的寬度
    pub(super) fn action_widths_at(&self, labels: ActionLabels, pct: u32) -> (i32, i32) {
        let s = |v: i32| self.theme.s(v);
        let grow = |v: i32| scale(v * pct as i32 / 100, self.theme.dpi) - s(v);
        let pill_w = if labels == ActionLabels::None { self.action_row_height_at(pct) } else { s(126) + grow(22) };
        let menu_w = if labels == ActionLabels::All { s(92) } else { s(54) } + grow(40);
        (pill_w, menu_w)
    }

    /// 動作列右邊（動作按鈕、排序、檢視）的寬度
    pub(super) fn actions_width_at(&self, labels: ActionLabels, pct: u32) -> i32 {
        let s = |v: i32| self.theme.s(v);
        let act = self.action_row_height_at(pct);
        let round_actions = if self.picker_mode() { 0 } else { self.action_buttons.len() as i32 - 1 };
        let (pill_w, menu_w) = self.action_widths_at(labels, pct);
        pill_w + s(10) + round_actions * (act + s(6)) + s(8) + 2 * menu_w + s(6)
    }

    /// 工具列圖示實際用的大小：設定的大小（「工具列圖示大小」）放得下就用它；視窗太窄或側欄太寬時，
    /// 每次縮 5%，直到按鈕不帶文字的動作列放得下、篩選籤還留 140（標準大小時最窄的視窗也至少有這麼多），最小 100%
    pub(super) fn fitting_icon_size(&self, cl: i32, cr: i32) -> u32 {
        let room = cr - cl - self.s(16) - self.s(140);
        let mut pct = self.settings.icon_size.clamp(ICON_SIZE_MIN, ICON_SIZE_MAX);
        while pct > ICON_SIZE_MIN && self.actions_width_at(ActionLabels::None, pct) > room {
            pct = pct.saturating_sub(5).max(ICON_SIZE_MIN);
        }
        pct
    }

    /// 動作列的按鈕能帶多少文字：篩選籤全部放得下為準，
    /// 篩選籤不被省略
    pub(super) fn action_labels_fit(&self, cl: i32, cr: i32) -> ActionLabels {
        self.action_labels_fit_at(cl, cr, self.theme.icon_size)
    }

    pub(super) fn action_labels_fit_at(&self, cl: i32, cr: i32, pct: u32) -> ActionLabels {
        let need = chips::natural_width(self.chips, &self.chips_model());
        let room = cr - cl - self.s(16);
        [ActionLabels::All, ActionLabels::NewFolderOnly].into_iter().find(|l| room - self.actions_width_at(*l, pct) >= need).unwrap_or(ActionLabels::None)
    }

    /// 上方功能列收合起來（選擇器一律顯示）
    pub(super) fn toolbar_hidden(&self) -> bool {
        self.settings.toolbar_collapsed && !self.picker_mode()
    }

    /// 收合或展開上方功能列（篩選籤與動作按鈕），下次開啟照樣
    pub(in crate::win) fn toggle_toolbar(&mut self) {
        if self.picker_mode() {
            return;
        }
        let mut settings = self.settings.clone();
        settings.toolbar_collapsed = !settings.toolbar_collapsed;
        // 存不進設定檔時照樣收合，只是下次開啟回到原本的樣子
        if let Err(e) = write_settings(&settings) {
            self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
        }
        let _fade = self.crossfade_layout(vec![client_rect(self.hwnd)], anim::CROSSFADE_MS);
        self.settings = settings;
        self.sync_toolbar_button();
        self.relayout();
    }

    /// 小箭頭的方向與名稱（提示與螢幕閱讀器）
    pub(in crate::win) fn sync_toolbar_button(&mut self) {
        let (arrow, name) = toolbar_arrow(self.settings.toolbar_collapsed);
        controls::set_edge_glyph(self.toolbar_btn, arrow);
        set_window_text(self.toolbar_btn, name);
        self.set_tooltip(self.toolbar_btn, TTM_UPDATETIPTEXTW);
    }

    /// 新分頁還沒讀到內容：篩選籤的數量都是 0。動作按鈕先維持原本的樣子，現在跟著變的話，
    /// 讀好馬上又變回來，按鈕會疊在一起閃一下
    fn first_loading(&self) -> bool {
        self.active_tab().is_some_and(|t| t.loading && t.path.is_empty() && t.entries.is_empty())
    }

    /// 篩選籤的數量、搜尋狀態變了：動作按鈕要不要帶文字可能跟著變，變了才重排
    pub(super) fn sync_action_labels(&mut self) {
        if self.picker_mode() || self.layout.content_right <= self.layout.content_left {
            return;
        }
        if self.first_loading() {
            return;
        }
        if self.action_labels_fit(self.layout.content_left, self.layout.content_right) != self.layout.action_labels {
            self.relayout();
        }
    }

    /// 開著背景圖時，搬動、顯示或隱藏動作列的子視窗之前先蓋住這一列。它們底下是沒有蓋上底色的原圖，
    /// 搬走後、主視窗重畫之前會露出來（閃一下黑塊）。回傳要交給 [`Self::uncover_toolbar`]：外層已經蓋著時是否
    pub(super) fn cover_toolbar(&self, changing: bool) -> bool {
        // 拖邊框、拖分隔線時每一步都在搬，不能每次都擷取畫面
        if !changing || !self.backdrop.shown() || self.backdrop.sizing() || self.drag.is_some() || self.toolbar_cover.borrow().is_some() || unsafe { IsWindowVisible(self.hwnd) } == 0 || cloaked(self.hwnd) {
            return false;
        }
        let l = &self.layout;
        let row = RECT { left: l.content_left, top: l.top_row.bottom, right: l.content_right, bottom: l.strips[0].top };
        let cover = anim::Crossfade::cover(self.hwnd, row, anim::CROSSFADE_MS);
        unsafe {
            DwmFlush();
        }
        *self.toolbar_cover.borrow_mut() = Some(cover);
        true
    }

    /// 底下全部畫好才淡出（沒開動畫時是直接拿掉，要等畫好的那一格真的顯示出來）
    pub(super) fn uncover_toolbar(&self, covered: bool) {
        if !covered {
            return;
        }
        unsafe {
            RedrawWindow(self.hwnd, std::ptr::null(), 0, RDW_UPDATENOW | RDW_NOCHILDREN);
            for h in self.toolbar_windows() {
                UpdateWindow(h);
            }
            if !anim::enabled() {
                DwmFlush();
            }
        }
        let cover = self.toolbar_cover.borrow_mut().take();
        drop(cover);
    }

    fn toolbar_windows(&self) -> impl Iterator<Item = HWND> + '_ {
        self.action_buttons.iter().copied().chain([self.chips, self.empty_btn, self.sort_btn, self.view_btn])
    }

    /// 重排會不會動到動作列上看得到的東西
    fn toolbar_moves(&self, pos: &[(HWND, RECT, bool)]) -> bool {
        self.toolbar_windows().any(|h| {
            pos.iter().find(|p| p.0 == h).is_some_and(|(_, to, show)| unsafe {
                let shown = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
                let mut r = RECT::default();
                GetWindowRect(h, &mut r);
                let mut at = POINT { x: r.left, y: r.top };
                ScreenToClient(self.hwnd, &mut at);
                shown != *show || (shown && RECT::new(at.x, at.y, r.width(), r.height()) != *to)
            })
        })
    }

    /// 搜尋框的 ×：正在搜尋（取消）、框裡有字（清掉），或正在看搜尋結果、最近使用的檔案（回到資料夾）
    pub(super) fn clear_visible(&self) -> bool {
        self.active_tab().is_some_and(|t| t.working() || !t.query.is_empty() || t.search_mode)
    }

    /// 清除鈕只在搜尋膠囊（大致）展開後出現。
    pub(super) fn clear_shown(&self) -> bool {
        self.search_open.target() > 0.5 && anim::value(&self.search_open) > 0.6 && self.clear_visible()
    }

    /// 搜尋膠囊展開後的寬度：最寬 560（跟著文字大小放大，輸入的字也會放大），最多佔這一列的 55%；
    /// 路徑列跟著讓出寬度，放不下時前段收成「…」
    fn search_full_width(&self, area: &RECT) -> i32 {
        let s = |v: i32| self.theme.s(v);
        self.theme.st(560).min((area.width() - s(12)) * 11 / 20).max(s(40))
    }

    /// 搜尋膠囊展開後，輸入框裡放得下多寬的字（和 [`Self::top_row`] 的位置一致）。還沒排過版面時不限
    pub(super) fn search_text_width(&self) -> i32 {
        let area = self.layout.top_row;
        if area.width() <= 0 {
            return i32::MAX;
        }
        let s = |v: i32| self.theme.s(v);
        let left = s(44);
        let full = self.search_full_width(&area);
        let beside_scope = full - s(40) - self.scope_button_width() - s(4) - left;
        // 輸入框自己左右還有一點邊界
        let room = if beside_scope >= s(120) && !self.scope_hidden { beside_scope } else { full - s(44) - left };
        room - s(6)
    }

    /// 第一列中段：左邊是路徑列，右邊是搜尋。搜尋平常收成一個圓形按鈕，
    /// 展開時往左長成膠囊輸入框，路徑列跟著讓出寬度。
    pub(super) fn top_row(&self, area: RECT) -> TopRow {
        let s = |v: i32| self.theme.s(v);
        let v = anim::value(&self.search_open).clamp(0.0, 1.0);
        let opening = self.search_open.target() > 0.5;
        let round = s(40);
        let row_h = area.height();
        let full = self.search_full_width(&area);
        let w = round + ((full - round) as f32 * v).round() as i32;
        let h = round + ((row_h - round) as f32 * v).round() as i32;
        let top = area.top + (row_h - h) / 2;
        let search = RECT { left: area.right - w, top, right: area.right, bottom: top + h };
        let crumbs = RECT { left: area.left, top: area.top, right: search.left - s(12), bottom: area.bottom };
        let edit_h = self.theme.fonts.body_height + s(2);
        let center_y = |r: &RECT| r.top + (r.height() - edit_h) / 2;
        let query_left = search.left + s(44);
        let cb = s(28);
        // 「範圍 ▾」放在清除鈕左邊；膠囊太窄（輸入框剩不到 120）時不顯示
        let gw = self.scope_button_width();
        let global_left = search.right - s(40) - gw;
        let global_fits = global_left - s(4) - query_left >= s(120) && !self.scope_hidden;
        let global_shown = opening && v > 0.6 && global_fits;
        let query_right = if global_fits && opening { global_left - s(4) } else { search.right - s(44) };
        let windows = vec![
            (self.crumbs, crumbs, !self.address_editing),
            (
                self.address,
                RECT { left: crumbs.left + s(16), top: center_y(&crumbs), right: crumbs.right - s(16), bottom: center_y(&crumbs) + edit_h },
                self.address_editing,
            ),
            // 展開途中輸入框跟著膠囊變寬，所以一按下就能打字
            (self.query, RECT { left: query_left, top: center_y(&search), right: query_right.max(query_left), bottom: center_y(&search) + edit_h }, opening),
            (self.scope_btn, RECT::new(global_left, search.top + (h - s(30)) / 2, gw, s(30)), global_shown),
            (self.clear_btn, RECT::new(search.right - s(8) - cb, search.top + (h - cb) / 2, cb, cb), self.clear_shown()),
            // 收合動畫走完才換回真正的按鈕（途中由主視窗畫出變形中的外框）
            (self.search_btn, RECT::new(area.right - round, area.top + (row_h - round) / 2, round, round), !opening && v <= 0.001),
        ];
        TopRow { crumbs, search, windows }
    }

    /// 動畫途中只移動第一列的路徑列與搜尋，不重排整個視窗。
    pub(super) fn place_top_row(&mut self) {
        let row = self.top_row(self.layout.top_row);
        let crumbs_changed = row.crumbs != self.layout.crumbs;
        self.layout.crumbs = row.crumbs;
        self.layout.search = row.search;
        move_windows(&row.windows);
        // 整段重畫：膠囊的陰影、編輯路徑時的外框都會跟著移動
        let dirty = self.layout.top_row.inflate(self.s(8), self.s(8));
        unsafe {
            InvalidateRect(self.hwnd, &dirty, 0);
        }
        if crumbs_changed {
            invalidate(self.crumbs);
        }
    }

    pub(in crate::win) fn relayout(&mut self) {
        let rc = client_rect(self.hwnd);
        if rc.width() <= 0 || rc.height() <= 0 {
            return;
        }
        let s = |v: i32| self.theme.s(v);
        let w = rc.width();
        let h = rc.height();
        let m = s(10);
        // 自己畫的標題列在用戶區裡：整個版面往下讓（平常是 0）
        let first = self.caption.height + m;
        let mut l = Layout::default();
        let mut pos: Vec<(HWND, RECT, bool)> = Vec::new();

        // ---- 側欄卡片（全高）
        let rail = self.rail();
        let sidebar_w = if rail { s(rail_width(self.settings.rail_icon_size)) } else { s(self.settings.sidebar_width + self.sidebar_extra()).min((w - s(640)).max(s(SIDEBAR_MIN))) };
        l.sidebar = RECT { left: m, top: first, right: m + sidebar_w, bottom: h - m };
        // 不顯示圖示與名稱時標頭沒有高度：資料夾樹往上補滿，說明按鈕改放在右上角。
        // 顯示時標頭的高度看圖示的大小與位置（放大、往下移時變高，資料夾樹跟著往下）
        let brand = self.settings.show_brand;
        if brand && rail {
            // 收合時只放小圖示（自訂圖片照比例縮進方框），不放名稱
            let size = self.rail_badge_px().min(s(36));
            let (iw, ih) = match &self.logo {
                Some(g) if g.width > 0 && g.height > 0 => {
                    let (gw, gh) = (g.width as i32, g.height as i32);
                    if gw >= gh { (size, (size * gh / gw).max(1)) } else { ((size * gw / gh).max(1), size) }
                }
                _ => (size, size),
            };
            let top = l.sidebar.top + s(12);
            l.logo = RECT::new((l.sidebar.left + l.sidebar.right - iw) / 2, top + (size - ih) / 2, iw, ih);
            l.brand = RECT { left: l.sidebar.left, top: l.sidebar.top, right: l.sidebar.right, bottom: top + size };
            l.brand_band = (top, top + size);
        } else if brand {
            let (left, top) = (l.sidebar.left + s(16), l.sidebar.top + s(16));
            let h = self.brand_header(l.sidebar.width());
            l.brand = RECT { left, top, right: l.sidebar.right - s(52), bottom: top + h.height };
            l.logo = RECT::new(left + h.x, top + h.y, h.w, h.h);
            l.brand_band = (top + h.band.0, top + h.band.1);
            if let Some(n) = h.name_left {
                l.brand_name = RECT { left: left + n, top: l.brand_band.0, right: l.brand.right, bottom: l.brand_band.1 };
            }
        } else {
            l.brand = RECT { left: l.sidebar.left + s(16), top: l.sidebar.top, right: l.sidebar.right - s(52), bottom: l.sidebar.top };
            l.brand_band = (l.brand.top, l.brand.bottom);
        }
        // 說明按鈕與圖示垂直置中，靠右但不貼邊
        let help = s(30);
        let pick = self.picker_mode();
        pos.push((self.help_btn, RECT::new(l.sidebar.right - s(14) - help, (l.brand_band.0 + l.brand_band.1 - help) / 2, help, help), !pick && brand && !rail));
        // 側欄樹往右多出一個捲軸寬（裁掉，見 fit_rail_rows）；收合時自己算
        let mut tree = self.tree_rect(&l, l.sidebar.bottom - s(12));
        if !rail {
            tree.right += crate::win::scrollbar::native_size(self.theme.dpi).0;
        }
        pos.push((self.tree, tree, true));
        let gap = if rail { s(16) } else { s(18) };
        l.sidebar_splitter = RECT { left: l.sidebar.right, top: l.sidebar.top, right: l.sidebar.right + gap, bottom: l.sidebar.bottom };
        // 收合、展開的小箭頭：側欄和內容之間、垂直置中。分隔線其他部分照舊可以拖寬度；
        // 拖曳中先藏起來，不擋住拖曳線
        let (handle_w, handle_h) = (s(14), s(44));
        let handle = RECT::new(l.sidebar.right + (gap - handle_w) / 2, (l.sidebar.top + l.sidebar.bottom - handle_h) / 2, handle_w, handle_h);
        pos.push((self.sidebar_btn, handle, self.drag != Some(Drag::Sidebar)));
        let cl = l.sidebar.right + gap;
        let cr = w - m;
        l.content_left = cl;
        l.content_right = cr;

        // ---- 第一列：導覽、路徑列、搜尋膠囊、圓形按鈕。路徑列最後一段（目前資料夾）用較大的字，取代原本的大標題
        let row_top = first;
        let row_h = self.top_row_height();
        let nav = s(34);
        let nav_y = row_top + (row_h - nav) / 2;
        for (i, b) in [self.back_btn, self.forward_btn, self.up_btn, self.refresh_btn].iter().enumerate() {
            pos.push((*b, RECT::new(cl + i as i32 * (nav + s(2)), nav_y, nav, nav), true));
        }
        let round = s(40);
        let mut x = cr - round;
        for b in self.top_buttons.iter().rev() {
            // 右上角的說明按鈕只在側欄放不下時出現（不顯示圖示與名稱、或收合）
            let show = !pick && (*b != self.help_top || !brand || rail);
            pos.push((*b, if show { RECT::new(x, row_top + (row_h - round) / 2, round, round) } else { RECT::default() }, show));
            if show {
                x -= round + s(8);
            }
        }
        let mut top_left = x + round + s(8);
        if let Some(p) = self.picker.as_ref() {
            if p.req.no_system {
                // Stillfeather 自己要選檔案（例如側欄圖示的圖片）：沒有 Windows 的視窗可以改開
                pos.push((p.system_btn, RECT::default(), false));
                top_left = cr;
            } else {
                // 選擇器：右上角只有「使用 Windows 視窗」（圓形按鈕都不需要）
                let sw = s(150);
                pos.push((p.system_btn, RECT::new(cr - sw, row_top + (row_h - s(34)) / 2, sw, s(34)), true));
                top_left = cr - sw;
            }
        }
        l.top_row = RECT { left: cl + 4 * (nav + s(2)) + s(10), top: row_top, right: top_left - s(14), bottom: row_top + row_h };
        let row = self.top_row(l.top_row);
        l.crumbs = row.crumbs;
        l.search = row.search;
        pos.extend(row.windows);

        // ---- 第二列（動作列）：左邊是類型篩選籤，右邊是動作按鈕、排序、檢視。
        // 篩選籤放不下時，「新增資料夾」「排序」「檢視」只顯示圖示（文字仍是提示）。收合功能列時整列藏起來
        let bar_top = row_top + row_h + s(6);
        // 工具列圖示的大小：照設定，放不下時縮小一點（字型在最後換，見下面）
        let fit = self.fitting_icon_size(cl, cr);
        let act = self.action_row_height_at(fit);
        let keep = self.first_loading() && (cl, cr) == (self.layout.content_left, self.layout.content_right);
        let labels = if pick { ActionLabels::All } else if keep { self.layout.action_labels } else { self.action_labels_fit_at(cl, cr, fit) };
        l.action_labels = labels;
        let (pill_w, menu_w) = self.action_widths_at(labels, fit);
        let actions_w = self.actions_width_at(labels, fit);
        let mut ax = cr - actions_w;
        // 資源回收筒：「清空回收筒」換掉「新增資料夾」
        let bin = !pick && self.active_in_recycle();
        let shown = !self.toolbar_hidden();
        pos.push((self.empty_btn, RECT::new(ax, bar_top, pill_w, act), bin && shown));
        for (i, b) in self.action_buttons.iter().enumerate() {
            if pick && i > 0 {
                pos.push((*b, RECT::default(), false));
                continue;
            }
            let bw = if i == 0 { pill_w } else { act };
            pos.push((*b, RECT::new(ax, bar_top, bw, act), shown && (i > 0 || !bin)));
            ax += bw + if i == 0 { s(10) } else { s(6) };
        }
        ax += s(8);
        for b in [self.sort_btn, self.view_btn] {
            pos.push((b, RECT::new(ax, bar_top, menu_w, act), shown));
            ax += menu_w + s(6);
        }
        l.chips = RECT { left: cl, top: bar_top, right: (cr - actions_w - s(16)).max(cl), bottom: bar_top + act };
        pos.push((self.chips, l.chips, !pick && shown && !self.hides_chips(self.active_side())));
        // 收合、展開功能列的小箭頭：功能列下緣（收合時接在第一列下面）、內容中央。選擇器不收合
        let (arrow_w, arrow_h) = (s(44), s(10));
        let arrow_top = if shown { bar_top + act } else { row_top + row_h };
        pos.push((self.toolbar_btn, RECT::new((cl + cr - arrow_w) / 2, arrow_top, arrow_w, arrow_h), !pick));

        // ---- 分頁（選擇器沒有：清單卡片直接接在動作列下）
        let strip_top = if pick { bar_top + act + s(4) } else { arrow_top + arrow_h };
        // 分頁列：標題跟著文字大小放大，列高也跟著加高
        let strip_h = s(36).max(self.theme.fonts.body_height + s(16));

        // ---- 底部的單行狀態列（選擇器是檔名欄、類型與確定／取消）與清單卡片
        // 狀態列的字跟著文字大小放大，高度至少容得下一行
        let status_h = if pick { s(62) } else { s(26).max(self.theme.fonts.body_height + s(8)) };
        l.footer = RECT { left: cl, top: h - m - status_h, right: cr, bottom: h - m };
        l.status_views = self.layout_status_views(l.footer, status_h, &mut pos);
        if pick {
            pos.extend(self.picker_bar_layout(l.footer));
        }
        // 卡片緊接在分頁列下面：選取的分頁（Chrome 樣式）和卡片連成一片
        let cards_top = if pick { bar_top + act + s(10) } else { strip_top + strip_h };
        let mut cards_bottom = l.footer.top - s(if pick { 14 } else { 6 });
        // 「三個小技巧」卡片：狀態列上方、清單卡片下面，關掉後清單補滿
        if self.welcome && !pick {
            let f = &self.theme.fonts;
            let card_h = s(12) + f.body_height + s(8) + f.body_height + s(6) + s(14);
            l.welcome = RECT { left: cl, top: cards_bottom - card_h, right: cr, bottom: cards_bottom };
            cards_bottom = l.welcome.top - s(10);
        }
        // 右側的預覽窗格：清單卡片右邊、寬度可以拖；清單至少留一定寬度，放不下就先收起來（選擇器沒有）
        let mut list_right = cr;
        if self.settings.preview_pane && !pick {
            let gap = s(12);
            let min_list = s(if self.ws.dual { 520 } else { 320 });
            let width = s(self.settings.preview_pane_width).min(cr - cl - gap - min_list);
            if width >= s(PANE_MIN) {
                list_right = cr - width - gap;
                l.inspector = RECT { left: cr - width, top: cards_top, right: cr, bottom: cards_bottom };
                l.inspector_splitter = Some(RECT { left: list_right, top: cards_top, right: cr - width, bottom: cards_bottom });
            }
        }
        if self.ws.dual {
            let gap = s(16);
            let left_w = ((list_right - cl - gap) * self.settings.split_percent / 100).max(1);
            l.panes[0] = RECT { left: cl, top: cards_top, right: cl + left_w, bottom: cards_bottom };
            let split = RECT { left: l.panes[0].right, top: strip_top, right: l.panes[0].right + gap, bottom: cards_bottom };
            l.panes[1] = RECT { left: split.right, top: cards_top, right: list_right, bottom: cards_bottom };
            l.pane_splitter = Some(split);
        } else {
            l.panes[0] = RECT { left: cl, top: cards_top, right: list_right, bottom: cards_bottom };
        }
        l.strips[0] = RECT { left: cl, top: strip_top, right: l.panes[0].right, bottom: strip_top + strip_h };
        l.strips[1] = RECT { left: l.panes[1].left, top: strip_top, right: list_right, bottom: strip_top + strip_h };
        let side_margin = s(crate::win::inspector::SHADOW_SIDE);
        let card = l.inspector;
        let window = RECT { left: card.left - side_margin, top: card.top, right: card.right + side_margin, bottom: card.bottom + s(crate::win::inspector::SHADOW_BOTTOM) };
        pos.push((self.inspector.hwnd, window, card.width() > 0));
        pos.push((self.strips[0], l.strips[0], !pick));
        pos.push((self.strips[1], l.strips[1], self.ws.dual && !pick));
        // 單欄時清單直接填滿卡片（項目數、選取資訊都在底部狀態列）；雙欄時每張卡片底部各有一行自己的狀態
        let pane_status = self.ws.dual && !pick;
        for i in 0..2 {
            let visible = i == 0 || self.ws.dual;
            let pane = l.panes[i];
            let status_h = if pane_status { s(22).max(self.theme.fonts.body_height + s(6)) } else { 0 };
            let mut list = RECT { left: pane.left + s(10), top: pane.top + s(6), right: pane.right - s(10), bottom: pane.bottom - s(6) - status_h };
            let status = RECT { left: pane.left + s(20), top: list.bottom + s(2), right: pane.right - s(20), bottom: pane.bottom - s(4) };
            let side = Side::from_index(i);
            let hbar = self.needs_hbar(side);
            // 橫的細線畫在清單下緣：雙欄時下面緊接著狀態文字，另外讓出空間
            if pane_status && hbar {
                list.bottom -= s(6);
            }
            l.lists[i] = list;
            l.hbar[i] = hbar;
            let cards = self.shows_drives(side);
            // Windows 捲軸放在看得到的範圍外面（移動後在 clip_lists 裁掉）
            pos.push((self.lists[i], self.list_window(side, list, hbar), visible && !cards));
            pos.push((self.drive_views[i], list, visible && cards));
            pos.push((self.pane_status[i], status, visible && pane_status));
        }
        let sidebar_resized = l.sidebar.width() != self.layout.sidebar.width();
        let inspector_toggled = (l.inspector.width() > 0) != (self.layout.inspector.width() > 0);
        let covered = self.backdrop.shown() && self.toolbar_moves(&pos) && self.cover_toolbar(true);
        self.layout = l;
        // 工具列圖示的大小換了（設定改了，或視窗變窄、變寬而放大縮小）：換工具列按鈕的圖示字型，重畫這一列
        if fit != self.theme.icon_size {
            self.theme.set_icon_size(fit);
            for b in self.action_buttons.iter().chain([&self.empty_btn, &self.sort_btn, &self.view_btn]) {
                invalidate(*b);
            }
        }
        move_windows(&pos);
        self.clip_lists();
        self.fit_rail_rows();
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
            // 側欄的寬度變了：樹狀圖只重畫新露出的部分，靠右的剩餘空間、用量條、選取膠囊會留下舊的殘影（像畫面撕裂），整個重畫
            if sidebar_resized {
                InvalidateRect(self.tree, std::ptr::null(), 0);
            }
        }
        for side in [Side::Left, Side::Right] {
            self.fit_columns(side);
        }
        for h in [self.strips[0], self.strips[1], self.chips, self.crumbs] {
            invalidate(h);
        }
        for bar in 0..crate::win::scrollbar::BARS {
            self.bar_reset(bar);
        }
        invalidate(self.inspector.hwnd);
        self.uncover_toolbar(covered);
        // 窗格出現或收起來（視窗拉寬拉窄、單雙欄）：跟上目前的選取
        if inspector_toggled {
            self.sync_inspector();
        }
        // 搜尋框的寬度可能變了：提示換成放得下的寫法
        self.sync_search_cue();
    }

    pub(super) fn splitter_at(&self, x: i32, y: i32) -> Option<Drag> {
        let grow = self.s(2);
        if !self.rail() && self.layout.sidebar_splitter.inflate(grow, 0).contains(x, y) {
            return Some(Drag::Sidebar);
        }
        if self.layout.pane_splitter.is_some_and(|r| r.inflate(grow, 0).contains(x, y)) {
            return Some(Drag::Split);
        }
        if self.layout.inspector_splitter.is_some_and(|r| r.inflate(grow, 0).contains(x, y)) {
            return Some(Drag::Inspector);
        }
        None
    }

    /// 日文側欄的名稱比較長（最近使用したファイル、ローカル ディスク）：文字放大時側欄跟著加寬（150% 多 40px），
    /// 才不會切掉。其他語言和 100% 是 0
    fn sidebar_extra(&self) -> i32 {
        let ja = feather_core::i18n::lang() == feather_core::i18n::Lang::Japanese;
        if ja { (self.settings.text_size as i32 - 100).max(0) * 4 / 5 } else { 0 }
    }

    pub(super) fn drag_to(&mut self, x: i32) {
        match self.drag {
            Some(Drag::Sidebar) => {
                let w = ((x - self.layout.sidebar.left) * 96 / self.theme.dpi as i32 - self.sidebar_extra()).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
                if w != self.settings.sidebar_width {
                    self.settings.sidebar_width = w;
                    self.relayout_while_dragging();
                }
            }
            Some(Drag::Split) => {
                let area_left = self.layout.content_left;
                // 兩欄清單佔的範圍（開著預覽窗格時右緣在窗格左邊）
                let area_w = (self.layout.panes[1].right - area_left).max(1);
                let pct = ((x - area_left) * 100 / area_w).clamp(SPLIT_MIN, SPLIT_MAX);
                if pct != self.settings.split_percent {
                    self.settings.split_percent = pct;
                    self.relayout_while_dragging();
                }
            }
            Some(Drag::Inspector) => {
                // 窗格的右緣固定在內容區右緣，左緣跟著滑鼠（游標在縫的中間）
                let px = self.layout.content_right - x - self.s(6);
                let w = (px * 96 / self.theme.dpi as i32).clamp(PANE_MIN, PANE_MAX);
                if w != self.settings.preview_pane_width {
                    self.settings.preview_pane_width = w;
                    self.relayout_while_dragging();
                }
            }
            None => {}
        }
    }

    /// 拖分隔線時的重新排版：等畫面合成完才移動子視窗，移完立刻把整個視窗畫好。只等 WM_PAINT 的話，
    /// 滑鼠一直移動時主視窗的底圖會落後子視窗，各部分位置對不齊、看起來像果凍一樣晃（Win10 特別明顯）
    pub(super) fn relayout_while_dragging(&mut self) {
        unsafe {
            DwmFlush();
        }
        self.relayout();
        unsafe {
            RedrawWindow(self.hwnd, std::ptr::null(), 0, RDW_UPDATENOW | RDW_ALLCHILDREN);
        }
    }

    pub(super) fn end_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            // 放開後：藏起來的小箭頭放回去、擦掉拖曳線
            if drag == Drag::Sidebar {
                unsafe {
                    ShowWindow(self.sidebar_btn, SW_SHOWNA);
                }
            }
            if drag == Drag::Inspector {
                // 放不下的寬度不記下來（下次從看到的寬度開始拖）
                if self.layout.inspector.width() > 0 {
                    self.settings.preview_pane_width = (self.layout.inspector.width() * 96 / self.theme.dpi as i32).clamp(PANE_MIN, PANE_MAX);
                }
                self.inspector.resized();
                self.sync_inspector();
            }
            invalidate(self.hwnd);
            if let Err(e) = write_settings(&self.settings) {
                self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
            }
        }
    }
}
