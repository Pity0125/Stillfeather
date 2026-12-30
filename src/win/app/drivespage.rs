//! 「本機」頁（所有磁碟和剩餘空間）在主視窗這邊：換到這一頁、和清單二選一顯示、卡片送來的動作、狀態列。
//! 畫面在 win/drives.rs；分頁以 `Tab::drives` 標記，路徑欄位是空的，紀錄裡用 `paths::DRIVES_PAGE` 代替。

use super::*;
use crate::win::dialog;
use crate::win::menu::{self, Item, Mark};
use crate::win::device;
use crate::win::drives::{self, Action, Drive};
use crate::win::netplaces::{self, NetPlace};
use crate::win::scrollbar::list_bar;
use crate::win::tree::{drive_place, Place};
use feather_core::paths::DriveKind;

/// Windows 自己的精靈與視窗：rundll32 的參數
const ADD_PLACE_ARGS: &str = "shwebsvc.dll,AddNetPlaceRunDll";
const MAP_DRIVE_ARGS: &str = "shell32.dll,SHHelpShortcuts_RunDLL Connect";

/// 「4 個磁碟」「4 個磁碟、1 個裝置、2 個網路位置」
fn count_text(drives: usize, devices: usize, places: usize) -> String {
    let mut text = trn!(drives; "{} 個磁碟", "{} drive", "{} drives", "{} 台のドライブ", group_digits(drives as u64));
    let mut add = |extra: String| text = format!("{text}{}{extra}", tr!("、", ", ", "、"));
    if devices > 0 {
        add(trn!(devices; "{} 個裝置", "{} device", "{} devices", "{} 台のデバイス", group_digits(devices as u64)));
    }
    if places > 0 {
        add(trn!(places; "{} 個網路位置", "{} network location", "{} network locations", "{} か所のネットワークの場所", group_digits(places as u64)));
    }
    text
}

/// 讀取失敗、已取消之類的狀態：要照樣顯示，不能被磁碟資訊蓋掉
fn status_is_problem(status: &str) -> bool {
    feather_core::i18n::is_problem_status(status)
}

impl App {
    /// 路徑列打「本機」「This PC」之類：前往「本機」頁（目前資料夾裡真的有同名的子資料夾時以子資料夾為準）
    pub(super) fn wants_drives_page(&self, text: &str, here: &str) -> bool {
        !self.picker_mode()
            && paths::is_drives_alias(text)
            && !full_path_in(text, Some(here)).is_ok_and(|p| fs::on_local_drive(&p) && fs::is_dir(&p))
    }

    pub(in crate::win) fn drive_view(&self, side: Side) -> HWND {
        self.drive_views[side.index()]
    }

    /// 這一欄顯示的是「本機」頁（在這一頁上搜尋時，蓋在上面的是清單）
    pub(in crate::win) fn shows_drives(&self, side: Side) -> bool {
        self.bound[side.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| t.drives && !t.search_mode)
    }

    /// 網路磁碟機和網路位置排在最後（「本機」頁分成兩組），其他照磁碟代號
    fn drive_list(&self) -> Vec<Drive> {
        let mut list: Vec<Drive> = fs::drives()
            .into_iter()
            .map(|(root, _)| Drive {
                title: self.location_title(&root),
                kind: fs::drive_kind(&root),
                place: drive_place(&root),
                space: paths::drive_root(&root).and_then(|r| self.drive_space.get(&r).copied()),
                root,
            })
            .chain(self.devices.iter().map(|d| Drive { root: d.path.clone(), title: d.name.clone(), kind: DriveKind::Device, place: Place::Phone, space: None }))
            .chain(self.net_places.iter().map(|p| Drive { root: p.path.clone(), title: p.name.clone(), kind: DriveKind::NetworkPlace, place: Place::Folder, space: None }))
            .collect();
        list.sort_by_key(Drive::is_network);
        list
    }

    /// 在背景找手機、相機等沒有磁碟代號的裝置（見 win/device.rs）。Stillfeather 自己開的選取視窗（選圖示、選資料夾）不找
    pub(in crate::win) fn scan_devices(&mut self) {
        if self.picker.as_ref().is_some_and(|p| p.req.no_system) {
            return;
        }
        self.scan_net_places();
        if self.device_scan {
            self.device_rescan = true;
            return;
        }
        self.device_scan = true;
        std::thread::spawn(|| crate::win::app::post(WorkerMsg::Devices(device::devices())));
    }

    /// 在背景讀「新增網路位置」加的位置（和找裝置同樣的時機）
    pub(super) fn scan_net_places(&self) {
        // 選取視窗沒有「本機」頁
        if !self.picker_mode() {
            std::thread::spawn(|| crate::win::app::post(WorkerMsg::NetPlaces(netplaces::places())));
        }
    }

    pub(super) fn on_net_places(&mut self, places: Vec<NetPlace>) {
        if places != self.net_places {
            self.net_places = places;
            self.drives_changed();
        }
    }

    /// 這個路徑是「本機」頁上的網路位置。只是捷徑：不能從這裡刪除、剪下（會動到那台電腦上真正的資料夾）
    pub(in crate::win) fn is_net_place(&self, path: &str) -> bool {
        self.net_places.iter().any(|p| paths::same_path(&p.path, path))
    }

    /// 找到的裝置有變：側欄、「本機」頁跟著換；拔掉的裝置上開著的分頁回「本機」
    pub(super) fn on_devices(&mut self, devices: Vec<device::Device>) {
        self.device_scan = false;
        if std::mem::take(&mut self.device_rescan) {
            self.scan_devices();
        }
        if devices == self.devices {
            return;
        }
        crate::win::crashlog::crumb("手機等裝置：清單變了");
        device::forget();
        let removed: Vec<String> = self.devices.iter().filter(|old| !devices.iter().any(|d| d.path == old.path)).map(|d| d.path.clone()).collect();
        self.devices = devices;
        self.refresh_drives();
        let gone: Vec<(TabId, String)> = self
            .tabs
            .iter()
            .filter(|(_, t)| !t.search_mode && removed.iter().any(|r| paths::is_same_or_descendant(r, &t.path)))
            .map(|(id, t)| (*id, t.path.clone()))
            .collect();
        for (id, path) in gone {
            // 選取視窗沒有「本機」頁：回使用者資料夾
            let target = if self.picker_mode() { fs::profile_dir() } else { paths::DRIVES_PAGE.into() };
            if id == self.active_tab_id() {
                self.set_footer(trf!("「{}」拔掉了，改為顯示「{}」", "“{}” was unplugged, so “{}” is shown instead", "「{}」が取り外されたため、代わりに「{}」を表示しています", paths::tab_title(&path), paths::tab_title(&target)));
            }
            self.navigate(id, &target, NavKind::NoHistory, vec![]);
        }
    }

    /// 清單和磁碟卡片二選一顯示，卡片的內容與選取跟著分頁。焦點在被藏起來的那一個時移到看得到的那一個
    pub(in crate::win) fn sync_drive_views(&mut self) {
        let list_data = (self.shows_drives(Side::Left) || self.shows_drives(Side::Right)).then(|| self.drive_list());
        for side in [Side::Left, Side::Right] {
            let i = side.index();
            let (list, view) = (self.lists[i], self.drive_views[i]);
            if view == 0 || list == 0 {
                return;
            }
            let shown = side == Side::Left || self.ws.dual;
            let cards = shown && self.shows_drives(side);
            if let Some(d) = list_data.as_deref().filter(|_| cards) {
                let cursor = self.bound[i].and_then(|id| self.tabs.get(&id)).and_then(|t| t.drive_cursor.clone());
                drives::set(view, d, cursor.as_deref());
            }
            let focus = unsafe { GetFocus() };
            let had_focus = drives::contains(view, focus);
            // 原本顯示的是哪一個（主視窗還沒顯示時 IsWindowVisible 一律是否，所以看樣式）
            let was_cards = unsafe { GetWindowLongPtrW(view, GWL_STYLE) } as u32 & WS_VISIBLE != 0;
            unsafe {
                ShowWindow(view, if cards { SW_SHOWNA } else { SW_HIDE });
                ShowWindow(list, if shown && !cards { SW_SHOWNA } else { SW_HIDE });
            }
            if cards && focus == list {
                drives::focus(view);
            } else if !cards && had_focus {
                unsafe {
                    SetFocus(list);
                }
            }
            if was_cards != cards {
                // 清單和磁碟卡片換過來：細線跟著換，不閃出來
                self.bar_reset_side(side);
            } else if cards {
                // 磁碟清單變了（插拔、容量更新）：位置跟著記下
                self.bar_note(list_bar(side, false));
            }
        }
    }

    /// 分頁換到「本機」頁（同 `navigate`，但沒有要讀的資料夾）
    pub(super) fn show_drives(&mut self, tab_id: TabId, kind: NavKind, select: Vec<String>) {
        // 記下離開的資料夾的選取與捲動位置，按上一頁回去時還原
        self.remember_history_view(tab_id, paths::DRIVES_PAGE);
        let Some(tab) = self.tabs.get(&tab_id) else { return };
        let changed = !tab.drives || tab.search_mode;
        let side = self.ws.side_of(tab_id).filter(|s| self.bound[s.index()] == Some(tab_id) && (*s == Side::Left || self.ws.dual));
        let _fade = match side {
            Some(s) if changed => self.crossfade(self.content_fade_areas(s), anim::CROSSFADE_MS),
            _ => anim::Crossfade::none(),
        };
        let count = count_text(fs::drives().len(), self.devices.len(), self.net_places.len());
        let Some(tab) = self.tabs.get_mut(&tab_id) else { return };
        // 還在讀的資料夾、搜尋不要了
        tab.begin_work();
        let old = if tab.drives { paths::DRIVES_PAGE.to_string() } else { std::mem::take(&mut tab.path) };
        match kind {
            NavKind::Normal => {
                if !old.is_empty() && old != paths::DRIVES_PAGE {
                    tab.back.push(old);
                    tab.forward.clear();
                }
            }
            NavKind::Back(steps) => tab.step_history(true, steps as usize, old),
            NavKind::Forward(steps) => tab.step_history(false, steps as usize, old),
            NavKind::NoHistory => {}
        }
        if tab.search_mode {
            if tab.recycle.is_some() {
                self.footer_sticky = false;
            }
            tab.leave_search();
            tab.search_mode = false;
        }
        tab.drives = true;
        tab.path.clear();
        tab.requested.clear();
        tab.loading = false;
        tab.searching = false;
        tab.stale = false;
        tab.restored = false;
        tab.pending_history = None;
        tab.pending_sort = None;
        tab.pending_select.clear();
        tab.pending_rename = false;
        tab.query.clear();
        tab.live = None;
        tab.filter = Category::All;
        tab.date = None;
        tab.size = None;
        tab.mark_filter = None;
        tab.entries.clear();
        tab.refilter();
        tab.resummarize();
        tab.view = ViewState::default();
        tab.media = false;
        tab.skipped = 0;
        tab.notice = None;
        if let Some(root) = select.into_iter().next() {
            tab.drive_cursor = Some(root);
        }
        tab.status = count;
        if let Some(s) = side {
            self.refresh_list(s, true);
        }
        if tab_id == self.active_tab_id() {
            set_window_text(self.address, "");
        }
        if side.is_some() {
            self.hide_preview();
        }
        self.update_chrome();
        invalidate(self.strips[0]);
        invalidate(self.strips[1]);
        self.refresh_drive_space(true);
    }

    /// 插拔磁碟、名稱或剩餘空間變了：卡片與磁碟數量跟著更新
    pub(in crate::win) fn drives_changed(&mut self) {
        if !self.tabs.values().any(|t| t.drives) {
            return;
        }
        let text = count_text(fs::drives().len(), self.devices.len(), self.net_places.len());
        for t in self.tabs.values_mut().filter(|t| t.drives && !t.search_mode && !t.loading && !status_is_problem(&t.status)) {
            t.status = text.clone();
        }
        self.sync_drive_views();
    }

    /// 「本機」頁狀態列左邊：選取的磁碟（名稱、種類、剩餘空間）；讀取中、讀不到時照一般的狀態顯示
    pub(super) fn drive_footer(&self, side: Side) -> Option<FooterInfo> {
        if !self.shows_drives(side) {
            return None;
        }
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        if tab.loading || status_is_problem(&tab.status) {
            return None;
        }
        let root = tab.drive_cursor.as_deref()?;
        let d = self.drive_list().into_iter().find(|d| paths::same_path(&d.root, root))?;
        // 沒有自訂名稱的磁碟，標題本身就是種類（「本機磁碟 (C:)」），不重複寫一次
        let mut parts: Vec<String> = (!d.title.starts_with(d.kind_label())).then(|| d.kind_label().to_string()).into_iter().collect();
        parts.extend((d.kind == DriveKind::NetworkPlace).then(|| d.root.clone()));
        parts.extend(d.space.map(|(free, total)| feather_core::drivepage::space_text(free, total)));
        Some(FooterInfo { title: d.title, detail: parts.join(" · "), link: false })
    }

    /// 「本機」頁選到的磁碟或裝置用哪個圖示（和側欄一樣）
    pub(super) fn drive_mark(&self, side: Side) -> char {
        let root = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).and_then(|t| t.drive_cursor.as_deref());
        let drive = root.and_then(|root| self.drive_list().into_iter().find(|d| paths::same_path(&d.root, root)));
        drive.map_or(theme::glyph::HARD_DRIVE, |d| d.place.style(0).0)
    }

    /// 磁碟卡片送來的動作（見 drives::WM_APP_DRIVES）
    pub(super) fn drive_action(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let side = Side::from_index(wparam & 0xF);
        let Some(action) = Action::from_bits((wparam >> 4) & 0xF) else { return };
        if !self.shows_drives(side) {
            return;
        }
        if action == Action::PageMenu {
            self.activate(side);
            self.drives_page_menu(POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) });
            return;
        }
        let Some(root) = drives::root_at(self.drive_views[side.index()], wparam >> 8) else { return };
        self.activate(side);
        let Some(id) = self.bound[side.index()] else { return };
        match action {
            Action::Select => {
                let changed = self.tabs.get_mut(&id).is_some_and(|t| t.drive_cursor.replace(root.clone()).is_none_or(|old| old != root));
                if changed {
                    self.update_selection_footer();
                }
            }
            Action::Open => self.navigate(id, &root, NavKind::Normal, vec![]),
            Action::NewTab => self.open_from_middle_click(side, &root),
            Action::Menu => {
                let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
                self.location_menu(root, false, None, pt);
            }
            Action::Back => self.go_back(),
            Action::PageMenu => {}
        }
    }

    /// 「本機」頁空白處的右鍵選單。新增和連線交給 Windows 自己的視窗，做完切回來時會重新讀（見 scan_net_places）
    fn drives_page_menu(&mut self, pt: POINT) {
        let item = |id: u16, text: &'static str, glyph: char| Item::Command { id, text, glyph: Some(glyph), mark: Mark::None, on: false, enabled: true };
        let items = [
            item(1, tr!("新增網路位置…", "Add a network location…", "ネットワークの場所を追加…"), theme::glyph::ADD),
            item(2, tr!("連線網路磁碟機…", "Map network drive…", "ネットワークドライブの割り当て…"), theme::glyph::MAP_DRIVE),
            Item::Separator,
            item(3, tr!("重新整理", "Refresh", "最新の情報に更新"), theme::glyph::REFRESH),
        ];
        match menu::popup_at(self.hwnd, pt, &items) {
            Some(1) => self.run_windows_dialog(ADD_PLACE_ARGS),
            Some(2) => self.run_windows_dialog(MAP_DRIVE_ARGS),
            Some(3) => {
                let id = self.active_tab_id();
                self.refresh_tab(id);
            }
            _ => {}
        }
    }

    fn run_windows_dialog(&mut self, args: &str) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        if let Err(e) = crate::win::fileops::run(self.hwnd, &format!(r"{root}\System32\rundll32.exe"), args, None, std::ptr::null_mut()) {
            self.show_error(&e);
        }
    }

    /// 移除「本機」頁上的網路位置：一律先問，只把電腦上的捷徑丟進資源回收筒，不連線、不動到那台電腦上的檔案
    pub(in crate::win) fn remove_net_place(&mut self, path: &str) {
        let Some(place) = self.net_places.iter().find(|p| paths::same_path(&p.path, path)).cloned() else { return };
        let Some(source) = place.removable() else {
            self.set_footer(tr!("這個網路位置的資料夾裡還有別的東西，請在檔案總管移除", "This network location contains other items; remove it in File Explorer", "このネットワークの場所には他の項目が含まれています。エクスプローラーで削除してください").into());
            return;
        };
        let heading = trf!("要移除「{}」嗎？", "Remove “{}”?", "「{}」を削除しますか？", place.name);
        let body = tr!("只會移除這台電腦上的捷徑，那個位置裡的檔案不受影響。", "Only the shortcut on this PC is removed. The files at that location aren't affected.", "このPCのショートカットだけが削除されます。その場所にあるファイルには影響しません。");
        if dialog::confirm(self.hwnd, dialog::Icon::Question, &heading, body, tr!("移除", "Remove", "削除")) {
            self.run_operation(OpKind::Delete, vec![source.to_string()], None);
        }
    }

    /// 焦點在某張磁碟卡片上時，那個磁碟（複製、複製路徑、內容針對它）
    pub(super) fn focused_drive(&self, focus: HWND) -> Option<String> {
        self.drive_views.iter().find_map(|v| drives::root_of(*v, focus))
    }
}
