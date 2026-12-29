//! 導覽：在背景讀取資料夾、讀好後換上清單（保留選取、上一頁／下一頁紀錄），上一頁、下一頁、上一層與重新整理。

use super::*;

/// 上一頁、下一頁的右鍵清單最多列幾個
const HISTORY_MENU_MAX: usize = 15;

impl App {
    pub(in crate::win) fn navigate(&mut self, tab_id: TabId, input: &str, kind: NavKind, select: Vec<String>) {
        self.navigate_with(tab_id, input, kind, select, false);
    }

    /// 開啟還不知道是檔案還是資料夾的位置（網路上的位置）：先當成資料夾在背景讀取，畫面顯示「正在讀取資料夾…」；
    /// 其實是檔案時改開它所在的資料夾並選取它（見 on_not_folder）。不在介面執行緒上先檢查，
    /// 因為網路位置離線時連檢查都要等到 SMB 逾時（約 20 秒），這段時間整個視窗會凍住。
    /// 路徑列按 Enter（見 feather_core::runline）：資料夾開啟；程式、批次檔、捷徑、不含路徑的指令（cmd、notepad）
    /// 與網址交給 Windows 執行（同 Win+R，工作資料夾是目前的資料夾）；`shell:startup` 這類位置解析後開啟；
    /// 其他檔案開啟所在的資料夾並選取它。相對路徑（..、子資料夾名稱、\Windows）以目前的資料夾為準。
    pub(super) fn address_enter(&mut self, input: &str) {
        // `~` 是使用者資料夾
        let expanded = feather_core::recentdirs::expand_home(input.trim(), &fs::profile_dir());
        let expanded = paths::device_alias(&expanded).unwrap_or(expanded);
        let text = expanded.as_str();
        let id = self.active_tab_id();
        let here = self.active_tab().map(|t| t.path.clone()).unwrap_or_default();
        let here_dir = (!here.is_empty() && paths::is_fully_qualified(&here) && paths::unc_server(&here).is_none()).then(|| here.clone());
        if self.wants_drives_page(text, &here) {
            self.navigate(id, paths::DRIVES_PAGE, NavKind::Normal, vec![]);
            return;
        }
        if self.wants_network_page(text, &here) {
            self.navigate(id, paths::NETWORK_PAGE, NavKind::Normal, vec![]);
            return;
        }
        if runline::is_shell_location(text) {
            self.open_shell_location(text);
            return;
        }
        if runline::is_protocol(text) {
            self.run_program(text, "", None);
            return;
        }
        // 網路上的位置不在這裡檢查是不是資料夾（離線時要等 SMB 逾時、視窗凍住），交給背景讀取時再判斷（見 navigate_or_reveal）
        match full_path_in(text, Some(&here)) {
            Ok(full) if paths::is_device_path(&full) => self.navigate_or_reveal(id, &full, NavKind::Normal),
            Ok(full) if runline::is_runnable(&full) && (!fs::on_local_drive(&full) || fs::is_file(&full)) => {
                let dir = paths::parent(&full);
                self.run_program(&full, "", dir);
            }
            Ok(full) if !fs::on_local_drive(&full) => self.navigate_or_reveal(id, &full, NavKind::Normal),
            Ok(full) if fs::is_dir(&full) => self.navigate(id, &full, NavKind::Normal, vec![]),
            Ok(full) if fs::is_file(&full) => {
                let parent = paths::parent(&full).unwrap_or_else(|| full.clone());
                self.navigate(id, &parent, NavKind::Normal, vec![full]);
            }
            other => {
                // 不是存在的資料夾或檔案：當成指令列（程式＋參數），例如 notepad、cmd /k dir、"C:\…\app.exe" --new
                let (first, args) = runline::split_command(text);
                let program = full_path_in(&first, Some(&here)).ok().filter(|p| fs::on_local_drive(p) && fs::is_file(p) && runline::is_runnable(p));
                if let Some(p) = program {
                    let dir = paths::parent(&p);
                    self.run_program(&p, &args, dir);
                } else if runline::is_bare_command(&first) {
                    self.run_program(&first, &args, here_dir);
                } else {
                    match other {
                        Ok(full) => self.navigate(id, &full, NavKind::Normal, vec![]),
                        Err(_) => self.navigate(id, text, NavKind::Normal, vec![]),
                    }
                }
            }
        }
    }

    /// 路徑列按 Shift+Enter：開啟所在的資料夾並選取這個項目，不執行（程式、捷徑、資料夾都一樣）。
    /// 指令列（程式＋參數）選取程式本身；磁碟根目錄直接開啟。
    pub(super) fn address_reveal(&mut self, input: &str) {
        let expanded = feather_core::recentdirs::expand_home(input.trim(), &fs::profile_dir());
        let expanded = paths::device_alias(&expanded).unwrap_or(expanded);
        let text = expanded.as_str();
        let id = self.active_tab_id();
        let here = self.active_tab().map(|t| t.path.clone()).unwrap_or_default();
        if self.wants_drives_page(text, &here) {
            self.navigate(id, paths::DRIVES_PAGE, NavKind::Normal, vec![]);
            return;
        }
        if self.wants_network_page(text, &here) {
            self.navigate(id, paths::NETWORK_PAGE, NavKind::Normal, vec![]);
            return;
        }
        if runline::is_shell_location(text) {
            // shell:startup 這類位置只是開啟資料夾
            self.open_shell_location(text);
            return;
        }
        if runline::is_protocol(text) {
            self.set_footer(tr!("Shift+Enter 只開啟檔案或資料夾所在的位置；網址請按 Enter", "Shift+Enter only shows where a file or folder is; press Enter for web addresses", "Shift+Enterではファイルやフォルダーの場所を表示するだけです。Webアドレスの場合はEnterキーを押してください").into());
            return;
        }
        let Ok(mut full) = full_path_in(text, Some(&here)) else {
            self.navigate(id, text, NavKind::Normal, vec![]);
            return;
        };
        // 本機上找不到：可能是「程式＋參數」，改選取程式本身
        if fs::on_local_drive(&full) && fs::attributes(&full).is_none() {
            let (first, _) = runline::split_command(text);
            match full_path_in(&first, Some(&here)) {
                Ok(p) if fs::attributes(&p).is_some() => full = p,
                // 真的不存在：照一般的方式前往，顯示找不到的說明
                _ => {
                    self.navigate(id, &full, NavKind::Normal, vec![]);
                    return;
                }
            }
        }
        match paths::parent(&full) {
            // 網路上的位置不先檢查存不存在（離線時會等很久），讀取所在資料夾後找得到就選取
            Some(parent) => self.navigate(id, &parent, NavKind::Normal, vec![full]),
            None => self.navigate(id, &full, NavKind::Normal, vec![]),
        }
    }

    /// 執行程式、指令或網址（見 fileops::run）；找不到時說明路徑列可以輸入什麼
    fn run_program(&mut self, file: &str, args: &str, dir: Option<String>) {
        let shown = if args.is_empty() { file.to_string() } else { format!("{file} {args}") };
        match fileops::run(self.hwnd, file, args, dir.as_deref(), std::ptr::null_mut()) {
            Ok(()) => self.set_footer(trf!("已執行「{shown}」", "Ran “{shown}”", "「{shown}」を実行しました")),
            Err(e) => self.show_error(&e),
        }
    }

    /// `shell:startup`、`shell:downloads`、`::{CLSID}`：解析成位置。檔案系統裡的資料夾在 Stillfeather 開啟，
    /// 其他（控制台、應用程式等虛擬資料夾）交給 Windows 開。
    fn open_shell_location(&mut self, text: &str) {
        let name = text.trim().trim_matches('"');
        let w = wide(name);
        let mut pidl: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = unsafe { SHParseDisplayName(w.as_ptr(), std::ptr::null_mut(), &mut pidl, 0, std::ptr::null_mut()) };
        if hr < 0 || pidl.is_null() {
            self.show_error(&trf!(
                "找不到「{name}」這個位置。請確認名稱是否正確，例如 shell:startup、shell:downloads。",
                "Couldn't find the location “{name}”. Make sure the name is right, for example shell:startup or shell:downloads.",
                "場所「{name}」が見つかりませんでした。名前が正しいか確認してください。例：shell:startup、shell:downloads。"
            ));
            return;
        }
        let mut buf = vec![0u16; 32_768];
        let path = (unsafe { SHGetPathFromIDListEx(pidl, buf.as_mut_ptr(), buf.len() as u32, 0) } != 0).then(|| from_wide(&buf)).filter(|p| fs::is_dir(p));
        let result = match &path {
            Some(_) => Ok(()),
            None => fileops::run(self.hwnd, name, "", None, pidl),
        };
        unsafe {
            CoTaskMemFree(pidl);
        }
        match (path, result) {
            (Some(p), _) => {
                let id = self.active_tab_id();
                self.navigate(id, &p, NavKind::Normal, vec![]);
            }
            (None, Ok(())) => self.set_footer(trf!("已開啟「{name}」", "Opened “{name}”", "「{name}」を開きました")),
            (None, Err(e)) => self.show_error(&e),
        }
    }

    pub(in crate::win) fn navigate_or_reveal(&mut self, tab_id: TabId, input: &str, kind: NavKind) {
        self.navigate_with(tab_id, input, kind, vec![], true);
    }

    pub(super) fn navigate_with(&mut self, tab_id: TabId, input: &str, kind: NavKind, select: Vec<String>, reveal: bool) {
        if input == paths::DRIVES_PAGE {
            self.show_drives(tab_id, kind, select);
            return;
        }
        // 網路上電腦以外的裝置不是資料夾：交給 Windows 開，分頁留在原處
        if paths::is_network_device(input) {
            self.open_network_device(input);
            return;
        }
        let show_hidden = self.show_hidden;
        let path = match full_path(input) {
            // 只有電腦名稱（`\\nas`、`//nas\`）：統一寫成 `\\nas`，麵包屑、上一頁才對得上
            Ok(p) if paths::unc_server(&p).is_some() => format!("\\\\{}", paths::unc_server(&p).unwrap_or_default()),
            Ok(p) => p,
            Err(e) => {
                if let Some(t) = self.tabs.get_mut(&tab_id) {
                    t.status = trf!("無法完成：{e}", "Couldn't complete: {e}", "完了できませんでした：{e}");
                }
                self.update_chrome();
                return;
            }
        };
        // 離開目前的資料夾：記下選取與捲動位置，之後按上一頁、下一頁回來時還原
        self.remember_history_view(tab_id, &path);
        let remembered = self.sort_for(&path);
        let Some(tab) = self.tabs.get_mut(&tab_id) else { return };
        let (generation, cancel) = tab.begin_work();
        tab.pending_history = None;
        tab.work_started = Some(std::time::Instant::now());
        tab.loading = true;
        tab.searching = false;
        tab.stale = false;
        tab.pending_select = select;
        tab.nav_query = tab.query.clone();
        if tab.path.is_empty() {
            tab.requested = path.clone();
        }
        tab.status = if path == paths::NETWORK_PAGE { tr!("正在尋找網路上的電腦和裝置…", "Looking for computers and devices…", "コンピューターとデバイスを探しています…") } else { tr!("正在讀取資料夾…", "Reading folder…", "フォルダーを読み取っています…") }.into();
        // 換到另一個資料夾：用那個資料夾記住的排序；重新讀取同一個資料夾時保持分頁目前的排序
        let same = !tab.path.is_empty() && paths::same_path(&tab.path, &path);
        let (sort_col, desc) = tab.preset_sort.take().unwrap_or_else(|| if same { tab.folder_sort() } else { remembered });
        tab.pending_sort = Some((sort_col, desc));
        let folders_on_top = self.settings.folders_on_top;
        let p = path;
        let owner = self.hwnd;
        std::thread::spawn(move || {
            let read = || -> Result<Option<Listing>, FsError> {
                if let Some(server) = paths::unc_server(&p) {
                    return fs::list_shares(server, show_hidden, sort_col, desc, folders_on_top).map(Some);
                }
                if reveal {
                    fs::read_dir_or_file(&p, show_hidden, sort_col, desc, folders_on_top, &cancel)
                } else {
                    fs::read_dir(&p, show_hidden, sort_col, desc, folders_on_top, &cancel).map(Some)
                }
            };
            let mut result = read();
            // 網路位置要帳號密碼：叫出 Windows 自己的登入視窗，登入成功後再讀一次
            if let Err(e) = &result {
                if paths::is_unc(&p) && fs::needs_credentials(e.code()) && !cancel.load(Ordering::Relaxed) {
                    let remote = paths::unc_share_root(&p).unwrap_or_else(|| format!("{}\\IPC$", paths::trim_end_sep(&p)));
                    crate::win::crashlog::crumb("網路位置：要求登入");
                    result = match fs::connect_interactive(owner, &remote) {
                        Ok(()) => read(),
                        Err(1223) => Err(FsError::msg(trf!("需要登入才能開啟 {remote}（已取消）。", "Signing in is required to open {remote} (cancelled).", "{remote} を開くにはサインインが必要です（キャンセルされました）。"))),
                        Err(code) => Err(FsError::win32(code)),
                    };
                }
            }
            let result = match result {
                Ok(Some(listing)) => Ok(listing),
                Ok(None) => return post(WorkerMsg::NotFolder { tab: tab_id, generation, path: p, kind }),
                Err(e) => Err(e),
            };
            // 讀不到時順便確認資料夾還在不在（同自動重新整理）：網路位置斷線時這要等很久，不能在介面執行緒上做
            let gone_to = match &result {
                Err(FsError::Message(_)) if paths::is_device_path(&p) => {
                    (!crate::win::device::is_dir(&p)).then(|| feather_core::watch::nearest_existing(&p, crate::win::device::is_dir).unwrap_or_else(|| paths::DRIVES_PAGE.into()))
                }
                Err(FsError::Message(_)) if !paths::is_virtual_list(&p) && !fs::is_dir(&p) => feather_core::watch::nearest_existing(&p, fs::is_dir),
                _ => None,
            };
            post(WorkerMsg::Dir { tab: tab_id, generation, path: p, kind, result, gone_to });
        });
        if let Some(s) = self.ws.side_of(tab_id).filter(|s| self.bound[s.index()] == Some(tab_id)) {
            self.hide_preview();
            // 換到別的資料夾：原本在算的大小馬上取消
            if !same {
                self.sizes_drop(s);
            }
        }
        self.update_chrome();
        invalidate(self.strips[0]);
        invalidate(self.strips[1]);
    }

    pub(super) fn on_dir(&mut self, tab_id: TabId, generation: u64, path: String, kind: NavKind, result: Result<Listing, FsError>, gone_to: Option<String>) {
        // 換到另一個資料夾、而且這個分頁正顯示在畫面上：舊清單淡成新清單。
        let _fade = match (self.tabs.get(&tab_id), self.ws.side_of(tab_id)) {
            (Some(tab), Some(side))
                if tab.generation == generation
                    && result.is_ok()
                    && !paths::same_path(&tab.path, &path)
                    && self.bound[side.index()] == Some(tab_id)
                    && (side == Side::Left || self.ws.dual) =>
            {
                self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS)
            }
            _ => anim::Crossfade::none(),
        };
        let Some(tab) = self.tabs.get_mut(&tab_id) else { return };
        if tab.generation != generation {
            return;
        }
        tab.loading = false;
        let loaded_ok = result.is_ok();
        if !loaded_ok {
            tab.work_started = None;
        }
        // 重新讀取同一個資料夾（F5、Stillfeather 自己的檔案作業之後）：側欄裡展開的這個資料夾也跟著更新
        let mut tree_sync: Option<Vec<(String, bool)>> = None;
        // 讀到的資料夾裡有沒有子資料夾：側欄的展開箭頭跟著
        let mut tree_has: Option<bool> = None;
        // 重新讀取目前的資料夾，它卻已經不在了（例如隱藏期間被別的程式刪除）：改顯示還在的上一層
        let mut gone: Option<(String, String)> = None;
        // 記著狀態、清單裡卻沒有的（別的程式改名、搬走了）
        let mut missing = Vec::new();
        match result {
            Ok(listing) => {
                let old = if std::mem::take(&mut tab.drives) { paths::DRIVES_PAGE.to_string() } else { std::mem::take(&mut tab.path) };
                // 只是重新整理同一個資料夾時保留類型篩選；換資料夾時回到「全部」。
                let folder_changed = !paths::same_path(&old, &path);
                match kind {
                    NavKind::Normal => {
                        if !old.is_empty() && old != path {
                            tab.back.push(old);
                            tab.forward.clear();
                        }
                    }
                    NavKind::Back(steps) => tab.step_history(true, steps as usize, old),
                    NavKind::Forward(steps) => tab.step_history(false, steps as usize, old),
                    NavKind::NoHistory => {}
                }
                if folder_changed {
                    tab.filter = Category::All;
                    tab.date = None;
                    tab.size = None;
                    tab.mark_filter = None;
                }
                // 換了資料夾（或離開搜尋結果）：搜尋框清掉，不帶著上一個資料夾的字
                if (folder_changed || tab.search_mode) && tab.query == tab.nav_query {
                    tab.query.clear();
                    tab.live = None;
                }
                if tab.search_mode {
                    // 離開資源回收筒：「這裡只能還原和預覽」之類的提示跟著收掉
                    if tab.recycle.is_some() {
                        self.footer_sticky = false;
                    }
                    tab.leave_search();
                }
                if let Some((column, descending)) = tab.pending_sort.take() {
                    tab.sort_col = column;
                    tab.desc = descending;
                }
                tab.path = path.clone();
                tab.requested = path;
                tab.entries = listing.entries;
                self.note_store.attach(&mut tab.entries);
                missing = self.note_store.statuses.missing_in(&tab.path, &tab.entries);
                if matches!(tab.sort_col, feather_core::sorting::COL_NOTE | feather_core::sorting::COL_STATUS | feather_core::sorting::COL_DUE) {
                    tab.resort(self.settings.folders_on_top);
                }
                // 剛貼上的項目被邊打邊篩的字藏起來：清掉篩選，才看得到貼了什麼
                if tab.live.is_some() && tab.pending_history.as_ref().is_some_and(|h| h.reveal) {
                    let wanted: std::collections::HashSet<String> = tab.pending_select.iter().map(|p| p.to_lowercase()).collect();
                    if tab.entries.iter().any(|e| wanted.contains(&e.full_path().to_lowercase()) && !tab.matches_live(e)) {
                        tab.live = None;
                        tab.query.clear();
                    }
                }
                // 剛建立、等著改名的項目被類型篩選或搜尋框藏起來：和「新增資料夾」一樣換回「全部」
                if tab.pending_rename {
                    let new = tab.pending_select.first().and_then(|p| tab.entries.iter().find(|e| paths::same_path(&e.full_path(), p)));
                    if let Some((other_type, other_mark, other_name)) = new.map(|e| (!tab.filter.matches(e), !tab.matches_mark(e), !tab.matches_live(e))) {
                        if other_type {
                            tab.filter = Category::All;
                        }
                        if other_mark {
                            tab.mark_filter = None;
                        }
                        if other_name {
                            tab.live = None;
                            tab.query.clear();
                        }
                    }
                }
                if folder_changed {
                    tab.media = feather_core::thumbs::media_folder(&tab.entries);
                    if tab.path != paths::NETWORK_PAGE {
                        suggest::record_visit(&tab.path);
                    }
                }
                tab.refilter();
                tab.resummarize();
                tab.search_mode = false;
                tab.view = ViewState::default();
                tab.status = folder_status(tab.entries.len(), listing.skipped);
                tab.skipped = listing.skipped;
                if tab.path != paths::NETWORK_PAGE {
                    tree_has = Some(tab.entries.iter().any(|e| e.is_dir));
                }
                if tab.path == paths::NETWORK_PAGE {
                    // 側欄「網路」下面的電腦跟著這次找到的
                    tree_sync = Some(network::computer_names(&tab.entries));
                } else if !folder_changed {
                    tree_sync = Some(tab.entries.iter().filter(|e| e.is_dir).map(|e| (e.name.clone(), e.is_link)).collect());
                }
            }
            Err(FsError::Cancelled) => {
                tab.pending_sort = None;
                tab.status = tr!("已取消讀取", "Cancelled reading", "読み取りをキャンセルしました").into();
                tab.pending_select.clear();
                tab.pending_history = None;
                tab.pending_rename = false;
            }
            Err(FsError::Message(e)) => {
                tab.pending_sort = None;
                tab.status = trf!("無法完成：{e}", "Couldn't complete: {e}", "完了できませんでした：{e}");
                tab.pending_select.clear();
                tab.pending_history = None;
                tab.pending_rename = false;
                // 讀不到的是畫面上這個資料夾本身（重新整理、切回隱藏的分頁）：舊內容已經不對了，清空，只顯示原因。
                // 換到別的資料夾失敗時（例如輸入了不存在的路徑），畫面上的仍是原本資料夾的內容，保留。
                if paths::same_path(&tab.path, &path) {
                    tab.entries.clear();
                    tab.scores.clear();
                    tab.refilter();
                    tab.resummarize();
                    if kind == NavKind::NoHistory {
                        gone = gone_to.map(|target| (path.clone(), target));
                    }
                }
            }
        }
        let shown = self.ws.side_of(tab_id).is_some_and(|side| self.bound[side.index()] == Some(tab_id));
        if let Some(side) = self.ws.side_of(tab_id) {
            if self.bound[side.index()] == Some(tab_id) {
                self.refresh_list(side, true);
            }
        }
        if tab_id == self.active_tab_id() {
            set_window_text(self.address, &paths::friendly(&self.tabs[&tab_id].path));
        }
        if let Some(folders) = tree_sync {
            let path = self.tabs[&tab_id].path.clone();
            self.sync_tree_folder(&path, &folders);
        }
        if let Some(has) = tree_has {
            let path = self.tabs[&tab_id].path.clone();
            self.note_tree_folder(&path, has);
        }
        self.update_chrome();
        // 效能記錄：從開始讀取到清單換好（含背景列舉、排序與畫面更新）
        if let Some(t) = self.tabs.get_mut(&tab_id) {
            if let Some(started) = t.work_started.take() {
                let count = t.entries.len() as u64;
                crate::win::crashlog::crumb_value("效能：資料夾讀取完成（毫秒）", started.elapsed().as_millis() as u64);
                crate::win::crashlog::crumb_value("效能：項目數", count);
                if shown && !FIRST_FOLDER_SHOWN.swap(true, Ordering::Relaxed) {
                    crate::win::crashlog::crumb_value("效能：第一個資料夾顯示（啟動後毫秒）", crate::win::since_start_ms());
                }
            }
        }
        self.finish_incoming_tab(tab_id, loaded_ok);
        // 網路上的裝置陸續才找得到：接下來幾秒再讀幾次
        if loaded_ok && self.tabs.get(&tab_id).is_some_and(|t| t.path == paths::NETWORK_PAGE) {
            self.start_network_discovery();
        }
        if let Some((path, target)) = gone {
            self.folder_gone(tab_id, &path, &target);
        }
        self.track_statuses(missing);
    }

    /// [`navigate_or_reveal`](Self::navigate_or_reveal) 的位置其實是檔案：同一個分頁改開它所在的資料夾並選取它
    pub(super) fn on_not_folder(&mut self, tab_id: TabId, generation: u64, path: String, kind: NavKind) {
        if self.tabs.get(&tab_id).is_none_or(|t| t.generation != generation) {
            return;
        }
        let folder = paths::parent(&path).unwrap_or_else(|| path.clone());
        self.navigate(tab_id, &folder, kind, vec![path]);
    }

    /// 上一頁：回到上一個資料夾，選取與捲動位置照離開時的樣子（同檔案總管）
    pub(in crate::win) fn go_back(&mut self) {
        let id = self.active_tab_id();
        if self.active_in_recycle() {
            self.exit_search(id);
            return;
        }
        self.jump_history(id, true, 1);
    }

    /// 下一頁：同上一頁，也還原選取與捲動位置
    pub(in crate::win) fn go_forward(&mut self) {
        let id = self.active_tab_id();
        self.jump_history(id, false, 1);
    }

    /// 往上一頁（`back`）或下一頁走 `steps` 步
    fn jump_history(&mut self, id: TabId, back: bool, steps: usize) {
        let target = self.tabs.get(&id).filter(|t| !t.loading).and_then(|t| {
            let list = if back { &t.back } else { &t.forward };
            list.len().checked_sub(steps).and_then(|i| list.get(i)).cloned()
        });
        if let Some(t) = target {
            let count = steps.min(u16::MAX as usize) as u16;
            let kind = if back { NavKind::Back(count) } else { NavKind::Forward(count) };
            self.go_history(id, &t, kind);
        }
    }

    /// 在上一頁、下一頁按鈕上按右鍵：列出去過的資料夾（最近的在最上面），挑一個直接跳過去
    pub(in crate::win) fn history_menu(&mut self, back: bool) {
        let id = self.active_tab_id();
        let button = if back { self.back_btn } else { self.forward_btn };
        let Some(tab) = self.tabs.get(&id).filter(|t| !t.loading) else { return };
        // 資源回收筒蓋在目前的資料夾上面：按一下上一頁是回到它，清單第一個也是它（0 步）
        let under = (back && tab.recycle.is_some() && !tab.path.is_empty()).then(|| (tab.path.clone(), 0));
        let list = if back { &tab.back } else { &tab.forward };
        let entries: Vec<(String, usize)> = under.into_iter().chain(list.iter().rev().enumerate().map(|(i, p)| (p.clone(), i + 1))).take(HISTORY_MENU_MAX).collect();
        if entries.is_empty() {
            return;
        }
        let labels: Vec<String> = entries.iter().map(|(p, _)| self.favorite_label(p)).collect();
        // 名稱相同、位置不同的資料夾在右邊加上所在的位置，才分得出來
        let texts: Vec<String> = entries
            .iter()
            .zip(&labels)
            .map(|((path, _), label)| {
                let ambiguous = entries.iter().zip(&labels).any(|((other, _), l)| l == label && !paths::same_path(other, path));
                match paths::parent(path).filter(|_| ambiguous) {
                    Some(parent) => format!("{label}\t{}", paths::friendly(&parent)),
                    None => label.clone(),
                }
            })
            .collect();
        let items: Vec<menu::Item> = texts.iter().enumerate().map(|(i, text)| menu::Item::Command { id: i as u16 + 1, text, glyph: Some(glyph::FOLDER), mark: menu::Mark::None, on: false, enabled: true }).collect();
        let Some(picked) = menu::drop_down(self.hwnd, button, &items) else { return };
        let Some(&(_, steps)) = (picked as usize).checked_sub(1).and_then(|i| entries.get(i)) else { return };
        if steps == 0 {
            self.exit_search(id);
        } else {
            self.jump_history(id, back, steps);
        }
    }

    fn go_history(&mut self, id: TabId, target: &str, kind: NavKind) {
        let saved = self.tabs.get(&id).and_then(|t| t.recall_view(target));
        let select = saved.as_ref().map(|v| v.selected.clone()).unwrap_or_default();
        self.navigate(id, target, kind, select);
        // 開始讀取了才交代要還原的焦點與捲動位置（讀好後由 refresh_list 套用）
        if let Some(tab) = self.tabs.get_mut(&id).filter(|t| t.loading) {
            tab.pending_history = saved;
        }
    }

    pub(in crate::win) fn go_up(&mut self) {
        let id = self.active_tab_id();
        if self.active_in_recycle() {
            self.exit_search(id);
            return;
        }
        let Some(tab) = self.tabs.get(&id) else { return };
        if let Some(parent) = paths::up_target(&tab.path) {
            let select = vec![tab.path.clone()];
            self.navigate(id, &parent, NavKind::Normal, select);
        } else if self.up_to_drives(&tab.path) {
            // 磁碟的根目錄再往上是「本機」頁，選取原本那個磁碟
            let select = vec![tab.path.clone()];
            self.navigate(id, paths::DRIVES_PAGE, NavKind::Normal, select);
        }
    }

    /// `path` 是磁碟根目錄或手機等裝置本身時，「上一層」到「本機」頁（選擇器沒有這一頁）
    pub(super) fn up_to_drives(&self, path: &str) -> bool {
        (paths::is_drive_root(path) || paths::is_device_root(path)) && !self.picker_mode()
    }

    /// 重新整理：回到目前資料夾清單，保留選取。
    pub(in crate::win) fn refresh_tab(&mut self, id: TabId) {
        let Some(tab) = self.tabs.get(&id) else { return };
        // 最近使用的檔案：重新讀一次 Windows 的最近清單；資源回收筒也一樣重讀
        if tab.recent {
            self.show_recent(id);
            return;
        }
        if tab.projects {
            self.show_projects(id);
            return;
        }
        if tab.recycle.is_some() {
            self.show_recycle(id);
            return;
        }
        if tab.drives {
            self.scan_devices();
            self.refresh_drives();
            self.refresh_drive_space(true);
            self.drives_changed();
            return;
        }
        if tab.path.is_empty() {
            return;
        }
        let path = tab.path.clone();
        let select = self.bound_selection_paths(id);
        self.navigate(id, &path, NavKind::NoHistory, select);
    }
}
