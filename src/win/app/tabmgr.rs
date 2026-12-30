//! 分頁與雙欄：新增、關閉、重新開啟剛關掉的分頁、切換、調整順序與拖放，單欄／雙欄，
//! 其他程式要求開啟的位置，以及還原上次的分頁（格式見 `feather_core::session`）。

use super::*;

impl App {
    pub(in crate::win) fn new_tab(&mut self, side: Side, path: &str) -> TabId {
        self.new_tab_with(side, path, false)
    }

    /// `reveal`：`path` 還不知道是檔案還是資料夾（見 navigate_or_reveal）
    fn new_tab_with(&mut self, side: Side, path: &str, reveal: bool) -> TabId {
        // 選擇器沒有分頁：「在新分頁開啟」就是在原地開啟
        if self.picker_mode() {
            let id = self.active_tab_id();
            self.navigate_with(id, path, NavKind::Normal, vec![], reveal);
            return id;
        }
        let side = if self.ws.dual { side } else { Side::Left };
        let _fade = self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS);
        let id = self.ws.add_tab(side);
        self.tabs.insert(id, Tab::new());
        self.navigate_with(id, path, NavKind::NoHistory, vec![], reveal);
        self.bind(side);
        self.update_chrome();
        id
    }

    /// 已經開著 `path` 這個資料夾的分頁（不分大小寫、結尾的反斜線不算；還沒讀取的分頁看它要開的位置；
    /// 搜尋結果與「最近使用」不算）。作用中的分頁優先。
    pub(in crate::win) fn tab_with_folder(&self, path: &str) -> Option<TabId> {
        if path.is_empty() {
            return None;
        }
        let same = |id: &TabId| self.tabs.get(id).is_some_and(|t| !t.search_mode && !t.recent && paths::same_path(&t.display_path(), path));
        let active = self.active_tab_id();
        if same(&active) {
            return Some(active);
        }
        self.ws.all_tabs().find(|id| same(id))
    }

    /// 切到分頁 `id`（在看得到的欄位時和點分頁一樣淡入；在收起的右欄時先開雙欄）
    pub(super) fn switch_to_tab(&mut self, id: TabId) {
        match self.ws.side_of(id) {
            Some(side) if side == Side::Left || self.ws.dual => {
                if let Some(i) = self.ws.group(side).tabs.iter().position(|t| *t == id) {
                    self.select_tab(side, i);
                }
            }
            _ => {
                self.show_tab(id);
                self.update_chrome();
            }
        }
    }

    /// 在新分頁開啟資料夾（「在新分頁開啟」、一次開好幾個資料夾）；已經有分頁開著同一個資料夾就切過去，
    /// 不重複開兩個一樣的。「新增分頁」（＋、Ctrl+T）與「複製分頁」是明確要多一個，不走這裡。
    pub(in crate::win) fn open_tab(&mut self, side: Side, path: &str) -> TabId {
        if let Some(id) = self.tab_with_folder(path) {
            self.switch_to_tab(id);
            self.set_footer(trf!("「{}」已經開著，切到那個分頁", "“{}” is already open; switched to its tab", "「{}」は既に開いています。そのタブに切り替えました", paths::tab_title(path)));
            return id;
        }
        self.new_tab(side, path)
    }

    /// 中鍵點資料夾：在目前分頁的後面開一個新分頁並切過去。按著 Shift 時改在背景開、不切過去
    /// （可以一口氣開好幾個；分頁切過去時才讀取）。選擇器沒有分頁：在原地開啟。
    /// 已經有分頁開著同一個資料夾就不重複開（沒按 Shift 時切過去）。
    pub(in crate::win) fn open_from_middle_click(&mut self, side: Side, path: &str) {
        // 網路上的裝置不是資料夾（開啟時交給 Windows），沒辦法開成分頁
        if paths::is_network_device(path) {
            return;
        }
        if self.picker_mode() {
            self.new_tab(side, path);
            return;
        }
        let background = key_down(VK_SHIFT);
        if self.tab_with_folder(path).is_some() {
            if background {
                self.set_footer(trf!("「{}」已經開著", "“{}” is already open", "「{}」はすでに開いています", paths::tab_title(path)));
            } else {
                self.open_tab(side, path);
            }
            return;
        }
        let side = if self.ws.dual { side } else { Side::Left };
        let at = self.ws.group(side).selected + 1;
        if !background {
            let _fade = self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS);
            let id = self.ws.insert_tab(side, at);
            self.tabs.insert(id, Tab::new());
            self.navigate_with(id, path, NavKind::NoHistory, vec![], false);
            self.bind(side);
            self.update_chrome();
            return;
        }
        let id = self.ws.insert_tab_background(side, at);
        let mut tab = Tab::new();
        tab.requested = path.to_string();
        tab.status = tr!("切換到這個分頁時讀取", "Loads when you switch to this tab", "このタブに切り替えたときに読み込みます").into();
        tab.restored = true;
        self.tabs.insert(id, tab);
        self.update_chrome();
        self.set_footer(trf!("已在新分頁開啟「{}」", "Opened “{}” in a new tab", "「{}」を新しいタブで開きました", paths::tab_title(path)));
    }

    pub(super) fn new_tab_active(&mut self) {
        let side = self.active_side();
        let path = self.new_tab_path(side);
        self.new_tab(side, &path);
    }

    /// 「+」、Ctrl+T 開的新分頁要開哪裡（設定 › 起始畫面）
    fn new_tab_path(&self, side: Side) -> String {
        match self.settings.new_tab {
            // 選取視窗沒有分頁（新分頁就是原地重開），也沒有「本機」頁
            NewTab::ThisPc if !self.picker_mode() => paths::DRIVES_PAGE.into(),
            NewTab::Start if !self.picker_mode() => self.start_folder(),
            _ => self.ws.current(side).and_then(|id| self.tabs.get(&id)).map(|t| t.display_path()).filter(|p| !p.is_empty()).unwrap_or_else(|| self.start_folder()),
        }
    }

    pub(in crate::win) fn close_tab(&mut self, side: Side, index: usize) {
        // 記下來，Ctrl+Shift+T 可以重新開啟（位置、路徑、上一頁／下一頁紀錄、選取的項目）
        let closing = self.ws.group(side).tabs.get(index).copied().and_then(|id| {
            let t = self.tabs.get(&id)?;
            let path = t.display_path();
            (!path.is_empty()).then(|| ClosedTab { side, index, path, back: t.back.clone(), forward: t.forward.clone(), select: self.bound_selection_paths(id) })
        });
        self.hide_preview();
        let _fade = self.crossfade_layout(vec![self.whole_content_area()], anim::CROSSFADE_MS);
        let was_dual = self.ws.dual;
        match self.ws.close(side, index) {
            CloseResult::Nothing => {}
            CloseResult::CloseWindow => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            CloseResult::Closed(removed) => {
                if let Some(c) = closing {
                    if self.closed_tabs.len() >= CLOSED_TABS_MAX {
                        self.closed_tabs.remove(0);
                    }
                    self.closed_tabs.push(c);
                }
                for id in removed {
                    if let Some(t) = self.tabs.remove(&id) {
                        t.cancel.store(true, Ordering::Relaxed);
                    }
                    for b in self.bound.iter_mut() {
                        if *b == Some(id) {
                            *b = None;
                        }
                    }
                }
                for side in [Side::Left, Side::Right] {
                    if let Some(b) = self.bound[side.index()] {
                        if self.ws.side_of(b) != Some(side) {
                            self.bound[side.index()] = None;
                        }
                    }
                }
                if was_dual != self.ws.dual {
                    self.relayout();
                }
                self.bind(Side::Left);
                if self.ws.dual {
                    self.bind(Side::Right);
                }
                self.update_chrome();
            }
        }
    }

    /// Ctrl+Shift+T：重新開啟剛關掉的分頁，放回原來的位置，上一頁／下一頁紀錄與選取的項目也還原。
    /// 原本在右欄、現在是單欄時放到左欄最後。
    pub(super) fn reopen_closed_tab(&mut self) {
        if self.picker_mode() {
            return;
        }
        let Some(c) = self.closed_tabs.pop() else {
            self.set_footer(tr!("沒有剛關掉的分頁", "No recently closed tabs", "最近閉じたタブはありません").into());
            return;
        };
        let (side, index) = if c.side == Side::Right && !self.ws.dual { (Side::Left, usize::MAX) } else { (c.side, c.index) };
        self.hide_preview();
        let _fade = self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS);
        let id = self.ws.insert_tab(side, index);
        let mut tab = Tab::new();
        tab.back = c.back;
        tab.forward = c.forward;
        self.tabs.insert(id, tab);
        self.navigate(id, &c.path, NavKind::NoHistory, c.select);
        self.footer_sticky = false;
        self.bind(side);
        self.update_chrome();
    }

    /// Ctrl+1～8：跳到作用中那一欄的第 N 個分頁；Ctrl+9：最後一個（同瀏覽器）
    pub(super) fn go_to_tab(&mut self, n: u8) {
        let side = self.active_side();
        let len = self.ws.group(side).tabs.len();
        if len == 0 || n == 0 {
            return;
        }
        let index = if n >= 9 { len - 1 } else { n as usize - 1 };
        if index < len {
            self.select_tab(side, index);
        }
    }

    /// 使用者要關分頁（×、中鍵、Ctrl+W、右鍵選單）：鎖定的不關，說明怎麼解除
    fn close_tab_unless_locked(&mut self, side: Side, index: usize) {
        if self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get(id)).is_some_and(|t| t.locked) {
            self.set_footer(tr!("這個分頁鎖定了：在分頁上按右鍵解除鎖定，才能關閉", "This tab is locked. Right-click it and unlock it to close it", "このタブはロックされています。閉じるには、タブを右クリックしてロックを解除してください").into());
            return;
        }
        self.close_tab(side, index);
    }

    pub(super) fn close_current_tab(&mut self) {
        let side = self.active_side();
        let index = self.ws.group(side).selected;
        self.close_tab_unless_locked(side, index);
    }

    pub(in crate::win) fn select_tab(&mut self, side: Side, index: usize) {
        if side == Side::Right && !self.ws.dual {
            return;
        }
        if index >= self.ws.group(side).tabs.len() {
            self.activate(side);
            return;
        }
        self.hide_preview();
        let _fade = if self.ws.group(side).selected != index {
            self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS)
        } else {
            anim::Crossfade::none()
        };
        self.footer_sticky = false;
        self.ws.select(side, index);
        self.bind(side);
        self.update_chrome();
    }

    pub(super) fn switch_tab(&mut self, delta: isize) {
        let side = self.active_side();
        let _fade = if self.ws.group(side).tabs.len() > 1 {
            self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS)
        } else {
            anim::Crossfade::none()
        };
        self.ws.active = side;
        self.ws.switch(delta);
        self.footer_sticky = false;
        self.hide_preview();
        self.bind(side);
        self.update_chrome();
    }

    pub(super) fn move_tab(&mut self, side: Side, index: usize, delta: isize) {
        if self.ws.move_tab(side, index, delta) {
            self.update_chrome();
        }
    }

    /// 使用者開關雙欄（按鈕、快速鍵）：打開時第二欄照設定的位置
    pub(in crate::win) fn toggle_dual(&mut self) {
        if self.ws.dual {
            self.set_dual(false);
        } else {
            self.open_dual();
        }
    }

    /// 打開雙欄，第二欄照設定的位置（設定 › 檔案瀏覽；「沿用上次」就是收起時的樣子）
    pub(in crate::win) fn open_dual(&mut self) {
        let target = self.second_pane_target();
        self.set_dual_at(true, target);
    }

    /// 開雙欄時第二欄要開哪裡；None 是沿用上次（第一次打開時和左欄相同）。指定的資料夾不見了就和左欄相同
    fn second_pane_target(&self) -> Option<String> {
        let left = || self.ws.current(Side::Left).and_then(|id| self.tabs.get(&id)).map(|t| t.display_path()).filter(|p| !p.is_empty());
        match self.settings.second_pane {
            SecondPane::Last => None,
            SecondPane::Same => left(),
            SecondPane::Start => Some(self.start_folder()),
            SecondPane::Folder => self.settings.second_pane_folder.clone().filter(|f| self.can_open_folder(f)).or_else(left),
        }
    }

    pub(in crate::win) fn set_dual(&mut self, enabled: bool) {
        self.set_dual_at(enabled, None);
    }

    /// `target`：打開雙欄時右欄要開的位置（None 不換；第一次打開時和左欄相同）
    fn set_dual_at(&mut self, enabled: bool, target: Option<String>) {
        if self.picker_mode() {
            return;
        }
        self.hide_preview();
        let _fade = if enabled != self.ws.dual { self.crossfade_layout(vec![self.whole_content_area()], anim::CROSSFADE_MS + 40.0) } else { anim::Crossfade::none() };
        match self.ws.set_dual(enabled) {
            DualChange::Unchanged => return,
            DualChange::Shown { new_right_tab } => {
                if let Some(id) = new_right_tab {
                    self.tabs.insert(id, Tab::new());
                    let path = target.clone().or_else(|| self.ws.current(Side::Left).and_then(|l| self.tabs.get(&l)).map(|t| t.display_path()).filter(|p| !p.is_empty()));
                    let path = path.unwrap_or_else(|| self.start_folder());
                    self.navigate(id, &path, NavKind::NoHistory, vec![]);
                }
                self.relayout();
                self.bind(Side::Right);
                if let Some(id) = self.ws.current(Side::Right) {
                    // 收起雙欄時停在別的位置：換到設定的位置（上一頁可以回去）
                    let moved = target.filter(|p| new_right_tab.is_none() && self.tabs.get(&id).is_some_and(|t| !paths::same_path(&t.display_path(), p)));
                    match moved {
                        Some(path) => self.navigate(id, &path, NavKind::Normal, vec![]),
                        // 右欄收起期間沒有監看：補讀一次
                        None => self.watch_catch_up(id),
                    }
                }
            }
            DualChange::Hidden => {
                self.sizes_drop(Side::Right);
                self.relayout();
            }
        }
        self.update_chrome();
    }

    pub(super) fn tab_action(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let side = Side::from_index(wparam & 0xF);
        let Some(action) = tabs::Action::from_bits((wparam >> 4) & 0xF) else { return };
        let index = wparam >> 8;
        match action {
            tabs::Action::Select => self.select_tab(side, index),
            tabs::Action::Close => self.close_tab_unless_locked(side, index),
            tabs::Action::New => {
                self.activate(side);
                let path = self.new_tab_path(side);
                self.new_tab(side, &path);
            }
            tabs::Action::Menu => {
                let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                self.tab_menu(side, index, pt);
            }
            tabs::Action::Detach => self.detach_tab(side, index, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }),
            tabs::Action::Merge => self.merge_tab(side, index, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }),
            tabs::Action::Move => {
                let to = Side::from_index(((lparam as usize) >> 16) & 0xF);
                let gap = (lparam as usize) & 0xFFFF;
                self.drop_tab(side, index, to, gap);
            }
        }
    }

    /// 拖曳分頁放開：同一欄是調整順序，另一欄（雙欄時）是移過去並選取它
    fn drop_tab(&mut self, from: Side, index: usize, to: Side, gap: usize) {
        if (from == Side::Right || to == Side::Right) && !self.ws.dual {
            return;
        }
        let across = from != to;
        let _fade = if across { self.crossfade(vec![self.whole_content_area()], anim::CROSSFADE_MS) } else { anim::Crossfade::none() };
        if !self.ws.move_tab_across(from, index, to, gap) {
            return;
        }
        if across {
            self.hide_preview();
            // 兩欄顯示的分頁可能都換了
            self.bind(from);
            self.bind(to);
        }
        self.update_chrome();
        invalidate(self.strips[0]);
        invalidate(self.strips[1]);
    }

    fn tab_menu(&mut self, side: Side, index: usize, pt: POINT) {
        let count = self.ws.group(side).tabs.len();
        let valid = index < count;
        if valid {
            self.select_tab(side, index);
        }
        // 這個分頁顯示的資料夾（「本機」「最近使用的檔案」「資源回收筒」沒有）
        let folder = self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get(id)).filter(|t| !t.page_list() && t.recycle.is_none()).map(|t| t.display_path()).filter(|p| has_folder_path(p));
        let locked = self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get(id)).is_some_and(|t| t.locked);
        // 「最近使用」「專案」「資源回收筒」下次開不回來（只記資料夾路徑），不能鎖定
        let lockable = self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get(id)).is_some_and(|t| !t.page_list() && t.recycle.is_none());
        let mut items: Vec<(u16, &str, bool)> = vec![(id::TAB_NEW, tr!("新增分頁\tCtrl+T", "New tab\tCtrl+T", "新しいタブ\tCtrl+T"), true)];
        if valid {
            items.push((id::TAB_DUPLICATE, tr!("複製分頁", "Duplicate tab", "タブを複製"), true));
            if folder.is_some() {
                items.push((id::TAB_COPY_PATH, tr!("複製路徑", "Copy path", "パスのコピー"), true));
            }
            items.push((id::TAB_MOVE_LEFT, tr!("向左移\tCtrl+Shift+PgUp", "Move left\tCtrl+Shift+PgUp", "左へ移動\tCtrl+Shift+PgUp"), index > 0));
            items.push((id::TAB_MOVE_RIGHT, tr!("向右移\tCtrl+Shift+PgDn", "Move right\tCtrl+Shift+PgDn", "右へ移動\tCtrl+Shift+PgDn"), index + 1 < count));
            items.push((0, "", true));
            items.push((id::TAB_LOCK, if locked { tr!("解除鎖定", "Unlock tab", "タブのロックを解除") } else { tr!("鎖定分頁", "Lock tab", "タブをロック") }, locked || lockable));
            items.push((id::TAB_CLOSE, tr!("關閉分頁\tCtrl+W", "Close tab\tCtrl+W", "タブを閉じる\tCtrl+W"), !locked));
        }
        items.push((0, "", true));
        items.push((id::SETTINGS_PAGE + settings_dialog::P_STARTUP as u16, settings_dialog::link_text(settings_dialog::P_STARTUP), true));
        let labels: Vec<_> = items.iter().map(|(id, text, _)| match shortcut_command(*id) {
            Some(cmd) => self.keymap.with_hint(text.split('\t').next().unwrap_or(text), cmd, "\t"),
            None => text.to_string(),
        }).collect();
        for (item, label) in items.iter_mut().zip(&labels) { item.1 = label; }
        let Some(cmd) = popup_menu(self.hwnd, &items, pt) else { return };
        match cmd {
            id::TAB_NEW => self.tab_action(side.index() | ((tabs::Action::New as usize) << 4), 0),
            id::TAB_DUPLICATE => {
                if let Some(path) = self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get(id)).map(|t| t.display_path()) {
                    self.new_tab(side, &path);
                }
            }
            id::TAB_COPY_PATH => {
                if let Some(path) = &folder {
                    self.copy_folder_path(path);
                }
            }
            id::TAB_MOVE_LEFT => self.move_tab(side, index, -1),
            id::TAB_MOVE_RIGHT => self.move_tab(side, index, 1),
            id::TAB_LOCK => {
                if let Some(t) = self.ws.group(side).tabs.get(index).and_then(|id| self.tabs.get_mut(id)) {
                    t.locked = !locked;
                }
                invalidate(self.strips[side.index()]);
                self.remember_locked();
            }
            id::TAB_CLOSE => self.close_tab_unless_locked(side, index),
            c if c >= id::SETTINGS_PAGE => self.open_settings((c - id::SETTINGS_PAGE) as usize),
            _ => {}
        }
    }

    /// 與 C# 版相同：相同路徑字串的分頁直接聚焦；檔案路徑開啟父資料夾並選取。
    /// 切到這個分頁（在收起的右欄時先開雙欄）
    fn show_tab(&mut self, id: TabId) {
        if self.ws.side_of(id) == Some(Side::Right) && !self.ws.dual {
            self.set_dual(true);
        }
        self.ws.activate_tab(id);
        if let Some(side) = self.ws.side_of(id) {
            self.bind(side);
        }
    }

    /// 開啟要求的路徑（命令列、另一個 Stillfeather 轉過來的、Win+E）。`restored`：啟動時已經還原了上次的分頁，
    /// 要求的路徑開在新分頁（已經開著同一個位置就切過去），沒有要求時就維持還原的分頁。
    pub(in crate::win) fn open_paths(&mut self, requested: Vec<String>, startup: bool, restored: bool) {
        if !startup && !bring_to_front(self.hwnd) {
            crate::win::crashlog::crumb("開啟要求：無法把視窗拉到前面");
        }
        // Win+E：啟動時開首頁；已經開著就在新分頁開首頁（像檔案總管每次開新視窗），已經有分頁開著首頁時切過去
        let home = requested.iter().any(|p| p == feather_core::install::HOME_MARKER);
        let requested: Vec<String> = requested.into_iter().filter(|p| p != feather_core::install::HOME_MARKER).collect();
        if home && requested.is_empty() && (!startup || restored) {
            // 起始畫面是「開啟指定的資料夾」：用 Win+E 啟動就照起始畫面開，不再多開首頁分頁
            if startup && self.settings.startup == Startup::Folders {
                return;
            }
            let path = self.start_folder();
            // 已經有分頁開著首頁：切過去就好，不再多開一個
            if let Some(id) = self.tab_with_folder(&path) {
                self.show_tab(id);
                self.update_chrome();
                return;
            }
            let side = self.active_side();
            self.new_tab(side, &path);
            self.update_chrome();
            return;
        }
        if requested.is_empty() {
            if startup && !restored {
                let id = self.active_tab_id();
                let path = self.start_folder();
                match self.tab_with_folder(&path) {
                    // 鎖定的分頁就是起始資料夾：用那一個，不再多開
                    Some(locked) if locked != id => self.replace_blank(id, locked),
                    _ => self.navigate(id, &path, NavKind::NoHistory, vec![]),
                }
            }
            return;
        }
        let mut first = startup && !restored;
        for raw in requested {
            let full = full_path(&raw).unwrap_or(raw);
            // 網路上的位置：在這裡（介面執行緒）判斷是不是檔案，離線時要等到 SMB 逾時（約 20 秒），整個視窗凍住；
            // 改成先當資料夾在背景讀取，其實是檔案時再改開它所在的資料夾並選取（見 navigate_or_reveal）
            let reveal = !fs::on_local_drive(&full);
            let (path, select) = if !reveal && fs::is_file(&full) {
                (paths::parent(&full).unwrap_or_else(|| full.clone()), vec![full.clone()])
            } else {
                (full.clone(), vec![])
            };
            let existing = self.tab_with_folder(&path);
            if let Some(id) = existing {
                let blank = self.active_tab_id();
                if first && blank != id {
                    self.replace_blank(blank, id);
                } else {
                    self.show_tab(id);
                }
                if !select.is_empty() {
                    self.navigate(id, &path, NavKind::NoHistory, select);
                }
            } else if first {
                let id = self.ws.current(Side::Left).unwrap_or(0);
                self.navigate_with(id, &path, NavKind::NoHistory, select, reveal);
            } else {
                let side = self.active_side();
                let id = self.new_tab_with(side, &path, reveal);
                if !select.is_empty() {
                    self.navigate(id, &path, NavKind::NoHistory, select);
                }
            }
            first = false;
        }
        self.update_chrome();
    }

    /// 還原的分頁第一次顯示：現在才讀取
    pub(in crate::win) fn load_restored(&mut self, id: TabId) {
        let Some(t) = self.tabs.get_mut(&id) else { return };
        if !t.restored {
            return;
        }
        t.restored = false;
        let path = t.requested.clone();
        self.navigate(id, &path, NavKind::NoHistory, vec![]);
    }

    /// 兩欄分頁現在開著的資料夾（設定「起始畫面 › 使用目前開啟的分頁」）：最近使用與資源回收筒不算
    pub(in crate::win) fn open_tab_folders(&self) -> Vec<String> {
        let sides: &[Side] = if self.ws.dual { &[Side::Left, Side::Right] } else { &[Side::Left] };
        let open = sides.iter().flat_map(|side| &self.ws.group(*side).tabs).filter_map(|id| self.tabs.get(id));
        clean_startup_folders(open.filter(|t| !t.page_list() && t.recycle.is_none()).map(Tab::display_path))
    }

    /// 啟動時照「起始畫面」的設定開分頁：上次的分頁，或指定的資料夾。
    /// 回傳是否開了分頁（沒開的話呼叫的人開起始資料夾）。
    pub(super) fn open_startup_tabs(&mut self) -> bool {
        if self.settings.startup == Startup::Restore {
            return self.restore_session();
        }
        // 不是「繼續上次的分頁」：只留鎖定的分頁（獨立視窗留下的也是）
        let locked: Vec<String> = take_session().iter().chain(&take_window_sessions()).flat_map(Session::locked_tabs).collect();
        let opened = self.settings.startup == Startup::Folders && self.open_startup_folders();
        self.add_locked_tabs(&locked);
        opened
    }

    /// 上次鎖定的分頁排在左欄最前面，切過去時才讀取；已經開著同一個資料夾的就鎖定那一個
    fn add_locked_tabs(&mut self, folders: &[String]) {
        let mut at = 0;
        for path in folders {
            let id = match self.tab_with_folder(path) {
                Some(id) => id,
                None => {
                    let id = self.ws.insert_tab_background(Side::Left, at);
                    at += 1;
                    self.tabs.insert(id, Tab::new());
                    self.set_unloaded(id, path);
                    id
                }
            };
            if let Some(t) = self.tabs.get_mut(&id) {
                t.locked = true;
            }
        }
    }

    /// 啟動時建立的空分頁 `blank` 用不到了：換成已經有的分頁 `id`
    fn replace_blank(&mut self, blank: TabId, id: TabId) {
        if let Some((side, i)) = self.ws.side_of(blank).and_then(|s| Some((s, self.ws.group(s).tabs.iter().position(|t| *t == blank)?))) {
            if let CloseResult::Closed(removed) = self.ws.close(side, i) {
                for id in removed {
                    self.tabs.remove(&id);
                    self.bound.iter_mut().filter(|b| **b == Some(id)).for_each(|b| *b = None);
                }
            }
        }
        self.show_tab(id);
        self.load_restored(id);
    }

    /// 把分頁 `id` 設成還沒讀取的 `path`：第一次顯示時才讀（見 [`Self::load_restored`]）
    fn set_unloaded(&mut self, id: TabId, path: &str) {
        if let Some(t) = self.tabs.get_mut(&id) {
            t.requested = path.to_string();
            t.status = tr!("切換到這個分頁時讀取", "Loads when you switch to this tab", "このタブに切り替えたときに読み込みます").into();
            t.restored = true;
        }
    }

    /// 指定的資料夾一個開一個分頁（左欄），第一個馬上讀取，其他的切過去時才讀。本機硬碟上已經不在的
    /// 資料夾略過並在狀態列說明；一個都開不了時回傳 false。
    fn open_startup_folders(&mut self) -> bool {
        let all = self.settings.startup_folders.clone();
        let total = all.len();
        // 和還原分頁一樣：網路與抽取式磁碟不檢查，避免啟動時等它們回應
        let folders: Vec<String> = all.into_iter().filter(|p| !on_fixed_drive(p) || fs::is_dir(p)).collect();
        let missing = total - folders.len();
        if missing > 0 {
            self.set_footer(trn!(
                missing;
                "起始畫面有 {missing} 個資料夾找不到，沒有開啟",
                "Couldn't find {missing} of your startup folders",
                "Couldn't find {missing} of your startup folders",
                "スタートアップフォルダーのうち{missing}個が見つかりませんでした"
            ));
        }
        if folders.is_empty() {
            return false;
        }
        // 第一個分頁沿用啟動時建立的那一個
        let first = self.ws.current(Side::Left).unwrap_or(0);
        for (i, path) in folders.iter().enumerate() {
            let id = if i == 0 {
                first
            } else {
                let id = self.ws.add_tab(Side::Left);
                self.tabs.insert(id, Tab::new());
                id
            };
            self.set_unloaded(id, path);
        }
        self.ws.select(Side::Left, 0);
        self.bind(Side::Left);
        self.load_restored(first);
        true
    }

    /// 照上次關閉時的樣子開回分頁。只有顯示中的分頁馬上讀取，其他的切過去時才讀。回傳是否還原了。
    fn restore_session(&mut self) -> bool {
        let main = take_session();
        // 獨立視窗留下的分頁：併到左欄最後面，當成額外的分頁
        let windows = take_window_sessions();
        if main.is_none() && windows.is_empty() {
            return false;
        }
        let session = main.unwrap_or_default();
        // 左欄的第一個分頁沿用啟動時建立的那一個
        let first = self.ws.current(Side::Left).unwrap_or(0);
        let mut used_first = false;
        let mut add = |a: &mut App, side: Side, path: &str, locked: bool| {
            let id = if !used_first && side == Side::Left {
                used_first = true;
                first
            } else {
                let id = a.ws.add_tab(side);
                a.tabs.insert(id, Tab::new());
                id
            };
            a.set_unloaded(id, path);
            if let Some(t) = a.tabs.get_mut(&id) {
                t.locked = locked;
            }
        };
        for (side, saved) in [(Side::Left, &session.left), (Side::Right, &session.right)] {
            for (i, path) in saved.tabs.iter().enumerate() {
                add(self, side, path, saved.locked.contains(&i));
            }
        }
        let mut merged = 0;
        for w in &windows {
            let tabs = [&w.left, &w.right].into_iter().flat_map(|s| s.tabs.iter().enumerate().map(|(i, p)| (p, s.locked.contains(&i))));
            for (path, locked) in tabs {
                if !locked && self.ws.group(Side::Left).tabs.len() >= 2 * feather_core::session::MAX_TABS {
                    continue;
                }
                // 主視窗（或先併進來的）已經有同一個資料夾：不再多開一個
                if let Some(id) = self.tab_with_folder(path) {
                    if let Some(t) = self.tabs.get_mut(&id) {
                        t.locked |= locked;
                    }
                    continue;
                }
                add(self, Side::Left, path, locked);
                merged += 1;
            }
        }
        if merged > 0 {
            self.set_footer(trn!(
                merged;
                "已把上次獨立視窗的 {merged} 個分頁併進來",
                "Brought back {merged} tab from last time's separate windows",
                "Brought back {merged} tabs from last time's separate windows",
                "前回の別ウィンドウから{merged}個のタブを復元しました"
            ));
        }
        if !session.right.tabs.is_empty() {
            self.ws.select(Side::Right, session.right.selected);
        }
        self.ws.select(Side::Left, session.left.selected);
        if session.dual {
            // 還沒顯示視窗：直接開雙欄，不播放切換動畫
            self.ws.set_dual(true);
            if session.active == 1 {
                self.ws.active = Side::Right;
            }
            self.relayout();
        }
        for side in [Side::Left, Side::Right] {
            if side == Side::Left || self.ws.dual {
                self.bind(side);
                if let Some(id) = self.ws.current(side) {
                    self.load_restored(id);
                }
            }
        }
        true
    }

    /// 鎖定的分頁先寫進 session.json：當掉、被強制結束時才不會忘記。獨立視窗不寫（它開著時主視窗重開，會把它的分頁併進來）。
    pub(in crate::win) fn remember_locked(&self) {
        if !self.detached {
            self.save_session(true);
        }
    }

    /// 過 10 秒再記：某個分頁的資料夾讓 Stillfeather 一開就當掉時，下次不會又開回它
    pub(in crate::win) fn remember_locked_later(&self) {
        if self.tabs.values().any(|t| t.locked) {
            unsafe {
                SetTimer(self.hwnd, TIMER_LOCKED, 10_000, std::ptr::null());
            }
        }
    }

    /// 主視窗關閉、Windows 登出或關機時：起始畫面是「繼續上次的分頁」就記下分頁，不是就只記鎖定的。選擇器不記。
    /// 主視窗寫 session.json；獨立視窗寫自己的一份，下次併回主視窗。
    /// `locked_only`：只記鎖定的（獨立視窗被使用者關掉而還有別的視窗開著時，沒鎖定的就是不要了）。
    pub(in crate::win) fn save_session(&self, locked_only: bool) {
        if self.picker_mode() {
            return;
        }
        let Ok(path) = (if self.detached { window_session_path() } else { session_path() }) else { return };
        let all = !locked_only && self.settings.startup == Startup::Restore;
        let side_tabs = |side: Side| {
            let g = self.ws.group(side);
            let mut saved = SideTabs::default();
            for (i, id) in g.tabs.iter().enumerate() {
                let Some(tab) = self.tabs.get(id).filter(|t| all || t.locked) else { continue };
                let p = tab.display_path();
                if p.is_empty() {
                    continue;
                }
                if tab.locked {
                    saved.locked.push(saved.tabs.len());
                }
                if i == g.selected {
                    saved.selected = saved.tabs.len();
                }
                saved.tabs.push(p);
            }
            saved
        };
        let session = Session { dual: self.ws.dual, active: self.ws.active.index(), left: side_tabs(Side::Left), right: side_tabs(Side::Right) }.sanitize();
        if self.detached {
            crate::win::crashlog::crumb_value("獨立視窗：記下分頁", (session.left.tabs.len() + session.right.tabs.len()) as u64);
        }
        if session.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else if write_atomic(&path, &session.to_json()).is_err() {
            crate::win::crashlog::crumb("分頁記錄寫入失敗");
        }
    }

    /// 記下視窗的大小、位置與是否最大化（下次開啟時沿用）。選擇器不記；多個視窗時最後關掉的算數。
    pub(in crate::win) fn save_placement(&self) {
        if self.picker_mode() {
            return;
        }
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if unsafe { GetWindowPlacement(self.hwnd, &mut wp) } == 0 {
            return;
        }
        let (dx, dy) = workspace_offset();
        let r = wp.rcNormalPosition;
        let saved = Placement {
            x: r.left + dx,
            y: r.top + dy,
            width: r.width(),
            height: r.height(),
            maximized: wp.showCmd == SW_SHOWMAXIMIZED || (wp.showCmd == SW_SHOWMINIMIZED && wp.flags & WPF_RESTORETOMAXIMIZED != 0),
        };
        let Ok(path) = window_path() else { return };
        if write_atomic(&path, &saved.to_json()).is_err() {
            crate::win::crashlog::crumb("視窗位置寫入失敗");
        }
    }
}
