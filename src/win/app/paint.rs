//! 主視窗的繪製：側欄與卡片、麵包屑與狀態列，以及切換內容時淡入的範圍。

use super::*;

impl App {
    pub(super) fn paint(&mut self) {
        // 側欄標頭的圖示：大小在版面裡算好（依 DPI 與設定的大小；自訂圖片照比例，見 relayout），
        // 第一次畫、大小改變或換了自訂圖片時才重建
        let show_brand = self.settings.show_brand;
        let show_name = self.settings.show_brand_name && !self.rail();
        let (logo_w, logo_h) = (self.layout.logo.width(), self.layout.logo.height());
        let key = (logo_w, logo_h, self.logo_gen);
        if show_brand && self.brand_icon_key != key {
            unsafe {
                if self.brand_icon != 0 {
                    DestroyIcon(self.brand_icon);
                }
            }
            self.brand_icon = match &self.logo {
                Some(l) => icons::logo_icon(l, logo_w, logo_h),
                None => icons::brand_icon(logo_w),
            };
            self.brand_icon_key = key;
        }
        let brand_icon = (self.brand_icon, logo_w, logo_h);
        // 草書字樣：可用寬度（圖示右側到說明按鈕前）或墨色改變時才重畫。高度和原本的標頭一樣
        // （圖示放大時字樣不跟著變大）；不顯示名稱時不必準備
        let avail = (self.layout.brand_name.width(), self.theme.s(60) - self.theme.s(16) + self.theme.s(8), self.theme.pal.sidebar_ink);
        if show_brand && show_name && self.wordmark_key != avail {
            unsafe {
                if self.wordmark.0 != 0 {
                    DestroyIcon(self.wordmark.0);
                }
            }
            self.wordmark = icons::wordmark_icon(avail.0, avail.1, avail.2, self.theme.dpi);
            self.wordmark_key = avail;
        }
        let wordmark = self.wordmark;
        let mut footer_link: Option<RECT> = None;
        let mut whats_new_link: Option<RECT> = None;
        let mut welcome_close: Option<RECT> = None;
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let rect = client_rect(self.hwnd);
            // 只重畫需要的範圍（例如只有狀態列換了內容、在淡入）：緩衝區只開那麼大
            let dirty = RECT { left: ps.rcPaint.left.max(rect.left), top: ps.rcPaint.top.max(rect.top), right: ps.rcPaint.right.min(rect.right), bottom: ps.rcPaint.bottom.min(rect.bottom) };
            let dirty = if dirty.width() > 0 && dirty.height() > 0 { dirty } else { rect };
            self.backdrop.fit((rect.width(), rect.height()));
            {
                let buf = theme::Buffered::part(hdc, dirty);
                let dc = buf.hdc;
                let p = self.theme.pal;
                let f = &self.theme.fonts;
                let dpi = self.theme.dpi;
                let l = &self.layout;
                let s = |v: i32| self.theme.s(v);
                theme::fill(dc, &rect, p.background);

                // ---- 側欄卡片
                theme::card(dc, &l.sidebar, s(24), p.sidebar, None, &p, dpi);
                // ---- 搜尋：收合時是圓形按鈕（子視窗自己畫），展開途中與展開後由這裡畫膠囊
                let focus = GetFocus();
                anim::to(&mut self.search_fx, (focus == self.query) as u8 as f32, anim::HOVER_MS);
                let sv = anim::value(&self.search_fx);
                if anim::running(&self.search_fx) {
                    anim::request_rects(self.hwnd, vec![l.search.inflate(s(4), s(8))]);
                }
                let ov = anim::value(&self.search_open).clamp(0.0, 1.0);
                if self.search_open.target() > 0.5 || ov > 0.001 {
                    // 圓形按鈕的細框隨展開淡去；有焦點時換成重點色
                    let border = anim::mix(anim::mix(p.line, p.surface, ov), p.accent, sv);
                    let shape = if ov < 0.5 { l.search.inflate(-1, -1) } else { l.search };
                    if ov > 0.2 {
                        theme::card(dc, &shape, shape.height(), p.surface, Some(border), &p, dpi);
                    } else {
                        theme::round_rect(dc, &shape, shape.height(), Some(p.surface), Some(border));
                    }
                }
                if self.address_editing {
                    theme::card(dc, &l.crumbs, l.crumbs.height(), p.surface, Some(p.accent), &p, dpi);
                }

                // ---- 清單卡片（雙欄時作用中的一欄以重點色描邊）
                for i in 0..2 {
                    if i == 1 && !self.ws.dual {
                        continue;
                    }
                    theme::card(dc, &l.panes[i], s(20), p.surface, Some(self.card_border(i)), &p, dpi);
                    // 選取的分頁（Chrome 樣式，見 tabs.rs）和卡片連成一片：擦掉它底下那一段上框
                    if !self.picker_mode() {
                        if let Some((a, b)) = tabs::active_span(self.strips[i]) {
                            let sr = l.strips[i];
                            let edge = RECT { left: sr.left + a + 1, top: l.panes[i].top, right: (sr.left + b - 1).min(l.panes[i].right - s(10)), bottom: l.panes[i].top + 1 };
                            if edge.right > edge.left {
                                theme::fill(dc, &edge, p.surface);
                            }
                        }
                    }
                }
                if l.welcome.width() > 0 {
                    self.paint_welcome_card(dc, l.welcome);
                }
                if self.picker_mode() {
                    self.paint_picker_card(dc, l.footer);
                }

                // ---- 自訂背景圖：疊在底色與卡片上，圖示與文字在它之後畫才清楚（沒有開時什麼都不做，見 background.rs）
                self.backdrop.blend(dc, &dirty);
                self.paint_caption(dc);

                // 程式名稱前面是 Stillfeather 自己的圖示（與工作列同一個，或換成的圖片），直接放在側欄上，不另外墊色塊。
                // 設定成不顯示時整個標頭都不畫（資料夾樹往上補滿）
                if show_brand {
                    let (lw, lh) = (brand_icon.1, brand_icon.2);
                    let logo = l.logo;
                    if brand_icon.0 != 0 {
                        DrawIconEx(dc, logo.left, logo.top, brand_icon.0, lw, lh, 0, 0, DI_NORMAL);
                    }
                    // 程式名稱：沾水筆草書字樣，與圖示垂直置中（產生失敗時退回一般文字）；可以設定成不顯示
                    if show_name {
                        let name = l.brand_name;
                        if wordmark.0 != 0 {
                            let y = (name.top + name.bottom - wordmark.2) / 2;
                            DrawIconEx(dc, name.left, y, wordmark.0, wordmark.1, wordmark.2, 0, 0, DI_NORMAL);
                        } else if name.width() > s(24) {
                            theme::draw_text(dc, "Stillfeather", &name, f.brand, p.sidebar_ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                        }
                    }
                }
                if self.search_open.target() > 0.5 || ov > 0.001 {
                    // 放大鏡從圓心滑到膠囊左側
                    let collapsed_cx = l.search.left + l.search.height() / 2;
                    let cx = collapsed_cx + ((l.search.left + s(27) - collapsed_cx) as f32 * ov).round() as i32;
                    let sg = RECT { left: cx - s(14), right: cx + s(14), ..l.search };
                    let font = if ov < 0.5 { f.icon } else { f.icon_small };
                    theme::draw_text(dc, &glyph::SEARCH.to_string(), &sg, font, anim::mix(p.ink, p.muted, ov), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                if l.welcome.width() > 0 {
                    welcome_close = Some(self.paint_welcome(dc, l.welcome));
                }
                if let Some(sp) = l.pane_splitter {
                    if self.drag == Some(Drag::Split) {
                        let c = sp.left + sp.width() / 2;
                        let bar = RECT { left: c - s(2), top: l.panes[0].top + s(20), right: c + s(2), bottom: l.panes[0].bottom - s(20) };
                        theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                    }
                }
                if let Some(sp) = l.inspector_splitter.filter(|_| self.drag == Some(Drag::Inspector)) {
                    let c = sp.left + sp.width() / 2;
                    let bar = RECT { left: c - s(2), top: sp.top + s(20), right: c + s(2), bottom: sp.bottom - s(20) };
                    theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                }
                if self.drag == Some(Drag::Sidebar) {
                    let c = l.sidebar_splitter.left + l.sidebar_splitter.width() / 2;
                    let bar = RECT { left: c - s(2), top: l.sidebar.top + s(40), right: c + s(2), bottom: l.sidebar.bottom - s(40) };
                    theme::round_rect(dc, &bar, s(4), Some(p.accent), None);
                }

                // ---- 清單、側欄的細線捲軸（畫在卡片邊緣的空隙，見 scrollbar.rs）
                self.paint_bars(dc);

                // ---- 選擇器：檔名欄與按鈕（取代浮動狀態列）
                if self.picker_mode() {
                    self.paint_picker_bar(dc, l.footer);
                } else {
                // ---- 底部狀態列：單行。左邊是作用中欄的項目數或選取資訊（粗體的主要文字＋淡色的細節），
                // 右邊是操作結果、分頁數。高度固定，選取改變時清單不會移動。
                let ft = l.footer;
                let info = &self.footer_info;
                let fv = anim::value(&self.footer_fx).clamp(0.0, 1.0);
                if anim::running(&self.footer_fx) {
                    anim::request_rects(self.hwnd, vec![ft]);
                }
                let mut right_w = (ft.width() / 3).min(s(360));
                // 右邊的檢視按鈕（「本機」頁上收起來）
                let right_edge = if l.status_views.width() > 0 && !self.shows_drives(self.active_side()) { l.status_views.left - s(8) } else { ft.right - s(12) };
                // 日文的操作結果常常比較長：放不下時往左多用一點（最多狀態列的三分之二），左邊的細節讓位
                if self.footer_sticky && feather_core::i18n::lang() == feather_core::i18n::Lang::Japanese {
                    right_w = theme::text_width(dc, &self.footer, f.body_bold).clamp(right_w, (ft.width() * 2 / 3).max(right_w));
                }
                let rr = RECT { left: right_edge - right_w, right: right_edge, ..ft };
                // 右邊只是分頁數這類短字時，空出來的寬度讓給左邊（有操作結果、進度、更新提示時維持固定寬度，左邊才不會跳動）
                let idle = !self.op_busy && !self.footer_sticky && self.whats_new.is_none();
                let right_used = if idle { theme::text_width(dc, &self.footer, f.body).min(right_w) } else { right_w };
                let text_right = rr.right - right_used - s(16);
                let x = ft.left + s(12);
                let main_w = theme::text_width(dc, &info.title, f.body_bold).min((text_right - x).max(0));
                let t1 = RECT { left: x, right: x + main_w, ..ft };
                theme::draw_text(dc, &info.title, &t1, f.body_bold, anim::mix(p.background, p.ink, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                // 有篩選條件時細節後面接「清除篩選」（重點色，可以按），細節太長時先省略細節
                let link_text = tr!("清除篩選", "Clear filters", "フィルターをクリア");
                let link_w = if info.link { theme::text_width(dc, link_text, f.body) } else { 0 };
                let link_room = if info.link { link_w + s(24) } else { 0 };
                let mut end = t1.right;
                if !info.detail.is_empty() && t1.right + s(24) < text_right - link_room {
                    let detail = format!("  ·  {}", info.detail);
                    let w = theme::text_width(dc, &detail, f.body).min(text_right - link_room - t1.right);
                    let t2 = RECT { left: t1.right, right: t1.right + w, ..ft };
                    theme::draw_text(dc, &detail, &t2, f.body, anim::mix(p.background, p.muted, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    end = t2.right;
                }
                if info.link && end + link_room <= text_right {
                    let sep = RECT { left: end, right: end + s(24), ..ft };
                    theme::draw_text(dc, "·", &sep, f.body, anim::mix(p.background, p.muted, fv), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    let lr = RECT { left: sep.right, right: sep.right + link_w, ..ft };
                    theme::draw_text(dc, link_text, &lr, f.body, anim::mix(p.background, p.accent, fv), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    footer_link = Some(lr.inflate(s(4), 0));
                }
                let hot = self.footer_sticky && anim::now() < self.footer_hot_until;
                let color = if self.op_busy || hot { p.accent } else { p.muted };
                // 更新後第一次開啟：「已更新到 0.2.0 · 看看新功能」取代分頁數（操作結果、進度照常優先）
                match self.whats_new.as_deref().filter(|_| !self.op_busy && !self.footer_sticky) {
                    Some(version) => {
                        let lead = trf!("已更新到 {}", "Updated to {}", "{} に更新しました", version);
                        let link = tr!("看看新功能", "See what's new", "新機能を見る");
                        let lw = theme::text_width(dc, link, f.body);
                        let lr = RECT { left: rr.right - lw, ..rr };
                        let sep = RECT { left: lr.left - s(24), right: lr.left, ..rr };
                        let tw = theme::text_width(dc, &lead, f.body).min((sep.left - rr.left).max(0));
                        let tr_ = RECT { left: sep.left - tw, right: sep.left, ..rr };
                        theme::draw_text(dc, &lead, &tr_, f.body, p.muted, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                        theme::draw_text(dc, "·", &sep, f.body, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        theme::draw_text(dc, link, &lr, f.body, p.accent, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                        whats_new_link = Some(lr.inflate(s(4), 0));
                    }
                    None => theme::draw_text(dc, &self.footer, &rr, if hot { f.body_bold } else { f.body }, color, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS),
                }
                }
                self.backdrop.under_children(self.hwnd, dc, &dirty);
            }
            EndPaint(self.hwnd, &ps);
        }
        self.footer_link = footer_link;
        self.whats_new_link = whats_new_link;
        self.welcome_close = welcome_close;
    }

    /// 清單卡片的外框顏色（分頁列上選取的分頁也用同一個顏色描邊）：拖放到這一欄、或雙欄時作用中的一欄是重點色
    pub(in crate::win) fn card_border(&self, i: usize) -> COLORREF {
        let p = &self.theme.pal;
        let dropping = self.drop_pane.is_some_and(|d| d.index() == i);
        if dropping || (self.ws.dual && self.active_side().index() == i) {
            p.accent
        } else {
            theme::blend(p.ink, p.surface, 0.05)
        }
    }

    /// 側欄標頭的版面（寬 `sidebar` 像素的側欄）：圖示的大小、位置與要不要顯示名稱照設定
    pub(super) fn brand_header(&self, sidebar: i32) -> feather_core::brand::Header {
        use feather_core::brand::{self, HeaderSpec, Look};
        let spec = HeaderSpec::for_sidebar(sidebar, |v| self.theme.s(v));
        let st = &self.settings;
        let look = Look { size: st.logo_size, dx: self.theme.s(st.logo_offset_x), dy: self.theme.s(st.logo_offset_y), name: st.show_brand_name };
        brand::header(&spec, self.logo.as_ref().map(|l| (l.width, l.height)), look)
    }

    pub(in crate::win) fn tree_rect(&self, l: &Layout, bottom: i32) -> RECT {
        // 不顯示圖示與名稱時，資料夾樹從側欄卡片上緣開始（只留圓角的空間）
        let gap = if self.rail() { self.s(8) } else if self.settings.show_brand { self.s(16) } else { self.s(14) };
        let inset = if self.rail() { self.s(4) } else { self.s(8) };
        RECT { left: l.sidebar.left + inset, top: l.brand.bottom + gap, right: l.sidebar.right - inset, bottom }
    }

    /// 某一欄內容切換時要交叉淡化的範圍：清單卡片；作用中的欄另外加上大標題與底部狀態列。
    pub(in crate::win) fn content_fade_areas(&self, side: Side) -> Vec<RECT> {
        let l = &self.layout;
        let mut v = vec![l.panes[side.index()].inflate(self.s(4), self.s(6))];
        if side == self.active_side() {
            v.push(l.crumbs.inflate(self.s(4), self.s(4)));
            v.push(l.footer.inflate(self.s(4), self.s(4)));
        }
        v
    }

    /// 分頁列以下整個內容區（雙欄切換、關閉分頁可能改變欄數）。
    pub(super) fn whole_content_area(&self) -> RECT {
        let l = &self.layout;
        RECT { left: l.content_left, top: l.strips[0].top, right: l.content_right, bottom: l.footer.bottom }.inflate(self.s(6), self.s(8))
    }

    /// 擷取目前畫面並蓋上；回傳值離開作用域時淡出，呈現舊內容淡成新內容。
    pub(in crate::win) fn crossfade(&self, areas: Vec<RECT>, ms: f64) -> anim::Crossfade {
        let fade = anim::Crossfade::begin(self.hwnd, &areas, ms);
        // 蓋著的那層真的顯示出來，底下才能動：不然子視窗搬走後露出的原圖會先閃出來
        if self.backdrop.shown() && !cloaked(self.hwnd) {
            unsafe {
                DwmFlush();
            }
        }
        fade
    }

    /// 同 [`Self::crossfade`]，給會搬動版面的操作（預覽窗格、側欄、雙欄、功能列）：沒開背景圖也等蓋著的那層顯示出來
    /// （最多一格），不然清單、捲軸會先跳到新位置閃一下。換資料夾不搬版面，不用等
    pub(in crate::win) fn crossfade_layout(&self, areas: Vec<RECT>, ms: f64) -> anim::Crossfade {
        let fade = self.crossfade(areas, ms);
        if !fade.is_none() && !self.backdrop.shown() {
            unsafe {
                DwmFlush();
            }
        }
        fade
    }
}
