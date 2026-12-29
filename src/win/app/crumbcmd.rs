//! 麵包屑（路徑列）的子資料夾選單、右鍵選單與複製路徑。

use super::*;

impl App {
    /// 麵包屑箭頭：開啟或關閉那一段的子資料夾選單（見 crumbmenu.rs）。
    /// `hover`：只是滑鼠移到這個箭頭，另一段的選單開著時才換成這一段的。
    pub(super) fn crumb_menu_action(&mut self, index: usize, hover: bool) {
        let open = crumbmenu::segment(&self.crumb_menu);
        if hover && (open.is_none() || open == Some(index)) {
            return;
        }
        if !hover && open == Some(index) {
            self.close_crumb_menu();
            return;
        }
        let segments = crumb_model();
        let Some((_, path)) = segments.get(index) else { return };
        let Some(anchor) = crumbs::arrow_rect(self.crumbs, index) else { return };
        let tab = self.active_tab_id();
        // 順序與清單相同：分頁目前的排序
        let (sort_col, desc) = self.tabs.get(&tab).map(|t| (t.sort_col, t.desc)).unwrap_or((0, false));
        self.cancel_hover();
        crumbmenu::open(
            &mut self.crumb_menu,
            crumbmenu::Request {
                segment: index,
                tab,
                path: path.clone(),
                current: segments.get(index + 1).map(|s| s.0.clone()),
                anchor,
                show_hidden: self.show_hidden,
                sort_col,
                desc,
            },
        );
        invalidate(self.crumbs);
    }

    /// 關閉麵包屑的子資料夾選單（沒開著時什麼都不做）。
    pub(in crate::win) fn close_crumb_menu(&mut self) {
        if crumbmenu::close(&mut self.crumb_menu) {
            invalidate(self.crumbs);
        }
    }

    /// 子資料夾選單選了一個資料夾：在選單所屬的分頁開啟（一般的導覽，可以按上一頁回來）。
    /// 選的是目前位置經過的資料夾時，到了那一層選取原本所在的子資料夾（同點麵包屑的名稱）。
    pub(in crate::win) fn pick_crumb_menu(&mut self, path: String) {
        let Some((tab, _)) = crumbmenu::target(&self.crumb_menu) else { return };
        self.close_crumb_menu();
        if tab != self.active_tab_id() {
            return;
        }
        let segments = crumb_model();
        let select = segments
            .iter()
            .position(|s| paths::same_path(&s.1, &path))
            .and_then(|k| segments.get(k + 1))
            .map(|s| vec![s.1.clone()])
            .unwrap_or_default();
        self.navigate(tab, &path, NavKind::Normal, select);
        self.update_chrome();
    }

    /// 換了分頁或資料夾：子資料夾選單列的已經不是麵包屑上的那一層，關掉。
    pub(super) fn sync_crumb_menu(&mut self) {
        let Some((tab, path)) = crumbmenu::target(&self.crumb_menu) else { return };
        let still = tab == self.active_tab_id()
            && crumbmenu::segment(&self.crumb_menu).and_then(|i| crumb_model().get(i).map(|s| paths::same_path(&s.1, path))).unwrap_or(false);
        if !still {
            self.close_crumb_menu();
        }
    }

    /// 點了滑鼠（含標題列、邊框）：點在選單外面就關閉選單。點的是麵包屑的箭頭時交給麵包屑（換選單或關閉）。
    pub(super) fn crumb_menu_click(&mut self, msg: &MSG) {
        if !crumbmenu::is_open(&self.crumb_menu) || msg.hwnd == self.crumb_menu.popup {
            return;
        }
        if msg.hwnd == self.crumbs && crumbs::arrow_at(self.crumbs, msg.pt).is_some() {
            return;
        }
        self.close_crumb_menu();
    }

    /// 麵包屑：前往上層資料夾（並選取原本所在的子資料夾），或切換成輸入模式。
    /// `new_tab`：中鍵點的，在新分頁開啟（見 `open_from_middle_click`）
    pub(super) fn crumb_action(&mut self, index: usize, new_tab: bool) {
        if index == crumbs::EDIT {
            self.begin_address_edit();
            return;
        }
        let segments = crumb_model();
        let Some((_, target)) = segments.get(index) else { return };
        if new_tab {
            let target = target.clone();
            self.open_from_middle_click(self.active_side(), &target);
            return;
        }
        let select: Vec<String> = segments.get(index + 1).map(|s| vec![s.1.clone()]).unwrap_or_default();
        let id = self.active_tab_id();
        self.navigate(id, &target.clone(), NavKind::Normal, select);
    }

    /// 路徑列按右鍵：複製那一層的路徑；按在空白處或「…」時是目前的資料夾
    pub(in crate::win) fn crumb_context_menu(&mut self, pt: POINT) {
        self.close_crumb_menu();
        // 「最近使用的檔案」「資源回收筒」沒有資料夾路徑
        if self.active_tab().is_none_or(|t| t.page_list() || t.recycle.is_some()) {
            return;
        }
        let segments = crumb_model();
        let pointed = crumbs::segment_at(self.crumbs, pt).and_then(|i| segments.get(i));
        let Some(path) = pointed.or_else(|| segments.last()).map(|s| s.1.clone()).filter(|p| has_folder_path(p)) else { return };
        if popup_menu(self.hwnd, &[(id::COPY_PATH, tr!("複製路徑", "Copy path", "パスのコピー"), true)], pt).is_some() {
            self.copy_folder_path(&path);
        }
    }

    /// 路徑列、分頁右鍵的「複製路徑」
    pub(in crate::win) fn copy_folder_path(&mut self, path: &str) {
        match crate::win::clipboard::set_text(self.hwnd, &paths::friendly(path)) {
            Ok(()) => self.set_footer(tr!("已複製路徑", "Path copied", "パスをコピーしました").into()),
            Err(e) => self.show_error(&e),
        }
    }
}
