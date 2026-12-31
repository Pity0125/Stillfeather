//! 底部狀態列的文字（資料夾項數、選取內容、資料夾大小）與磁碟剩餘空間的讀取、定時更新。

use super::*;

impl App {
    /// 顯示操作結果；直到下一次選取或導覽前都不會被摘要覆蓋。
    pub(in crate::win) fn set_footer(&mut self, text: String) {
        self.footer = text;
        self.footer_sticky = true;
        self.invalidate_footer();
    }

    /// 狀態列提示，並用重點色顯示幾秒（刪除、移動完成後的「Ctrl+Z 可復原」）
    pub(super) fn set_footer_hot(&mut self, text: String) {
        self.footer_hot_until = anim::now() + FOOTER_HOT_MS as f64;
        unsafe {
            SetTimer(self.hwnd, TIMER_FOOTER_HOT, FOOTER_HOT_MS, std::ptr::null());
        }
        self.set_footer(text);
    }

    pub(in crate::win) fn clear_footer_message(&mut self) {
        self.footer_sticky = false;
    }

    pub(super) fn invalidate_footer(&self) {
        unsafe {
            InvalidateRect(self.hwnd, &self.layout.footer.inflate(self.s(4), self.s(8)), 0);
        }
    }

    /// 沒有選取時狀態列的文字（主要文字、細節）：資料夾的項目總數與摘要（資料夾、檔案數與大小）；
    /// 搜尋時是搜尋的字與進度；讀取中、讀不到、取消時是那個狀態。原本放在大標題底下。
    /// 有篩選條件時第三個值是 true：細節後面接「清除篩選」。
    pub(super) fn folder_status_line(&self) -> (String, String, bool) {
        let Some(t) = self.active_tab() else { return (String::new(), String::new(), false) };
        let filtered = t.has_conditions() || t.live.is_some();
        if t.search_mode {
            let q = t.query.trim();
            let title = match (t.search_global, q.is_empty()) {
                _ if t.recent => tr!("最近使用的檔案", "Recent files", "最近使用したファイル").into(),
                _ if t.projects => tr!("專案", "Projects", "プロジェクト").into(),
                _ if t.recycle.is_some() => tr!("資源回收筒", "Recycle Bin", "ごみ箱").into(),
                (true, false) => trf!("在整台電腦搜尋「{}」", "Searching the whole PC for “{}”", "PC全体で「{}」を検索中", q),
                (false, false) => trf!("搜尋「{}」", "Search “{}”", "「{}」を検索", q),
                (true, true) => tr!("在整台電腦依篩選條件搜尋", "Searching the whole PC by filters", "フィルターでPC全体を検索中").into(),
                (false, true) => tr!("依篩選條件搜尋", "Search by filters", "フィルターで検索").into(),
            };
            // 搜尋完成、有篩選條件：「找到 86 個 · 篩選：文件、本週、> 10 MB · 清除篩選」
            if filtered && !t.searching && !feather_core::i18n::is_problem_status(&t.status) {
                let n = t.item_count();
                let mut parts =
                    vec![if n == 0 { tr!("找不到符合的項目", "Nothing matches", "一致するものはありません").to_string() } else { trn!(n; "找到 {} 個", "Found {}", "Found {}", "{}件見つかりました", group_digits(n as u64)) }];
                if t.truncated {
                    parts.push(tr!("結果已達上限（未完整搜尋）", "Result limit reached (search incomplete)", "結果の上限に達しました（検索は完了していません）").into());
                }
                parts.push(trf!("篩選：{}", "Filters: {}", "フィルター: {}", t.condition_text()));
                return (title, parts.join(" · "), true);
            }
            // 「專案」頁：直接寫幾個、幾個逾期
            if t.projects {
                return (t.status.clone(), String::new(), false);
            }
            return (title, t.status.clone(), false);
        }
        if t.loading || t.restored || t.path.is_empty() || feather_core::i18n::is_problem_status(&t.status) {
            return (t.status.clone(), String::new(), false);
        }
        let s = &t.summary;
        let total = s.folders + s.files;
        let title = trn!(total; "{} 個項目", "{} item", "{} items", "{} 件", group_digits(total as u64));
        if t.path == paths::NETWORK_PAGE && !filtered {
            return (title, self.network_summary(&t.entries), false);
        }
        let mut parts = vec![trn!(s.folders; "{} 個資料夾", "{} folder", "{} folders", "{} 個のフォルダー", group_digits(s.folders as u64)), trn!(s.files; "{} 個檔案", "{} file", "{} files", "{} ファイル", group_digits(s.files as u64))];
        if s.files > 0 {
            parts.push(format_size(Some(s.bytes)));
        }
        // 目前磁碟的剩餘空間（「Windows (C:) 剩 45 GB」）
        if let Some((root, (free, _))) = paths::drive_root(&t.path).and_then(|r| self.drive_space.get(&r).map(|s| (r, *s))) {
            parts.push(format!("{} {}", self.location_title(&root), feather_core::format::free_space(free)));
        }
        if t.skipped > 0 {
            parts.push(trf!("{} 個無法讀取", "{} unreadable", "{} 件を読み取れません", group_digits(t.skipped as u64)));
        }
        if filtered {
            let n = t.item_count();
            parts.push(trf!("篩選：{}", "Filters: {}", "フィルター: {}", t.condition_text()));
            parts.push(if n == 0 { tr!("沒有符合的項目", "Nothing matches", "一致するものはありません").into() } else { trf!("顯示 {} 項", "Showing {}", "{} を表示中", group_digits(n as u64)) });
            // 邊打邊篩時提示 Enter 會搜尋到哪裡
            if t.live.is_some() {
                let hint = match self.search_scope() {
                    Some(search::ScopeChoice::Here) => Some(tr!("按 Enter 搜尋這個資料夾", "Press Enter to search this folder", "Enterキーを押してこのフォルダーを検索")),
                    Some(search::ScopeChoice::Subfolders) => Some(tr!("按 Enter 搜尋子資料夾", "Press Enter to search subfolders", "Enterキーを押してサブフォルダーを検索")),
                    Some(search::ScopeChoice::Computer) => Some(tr!("按 Enter 搜尋整台電腦", "Press Enter to search this PC", "Enterキーを押してこのPCを検索")),
                    None => None,
                };
                parts.extend(hint.map(String::from));
            }
            return (title, parts.join(" · "), true);
        }
        if t.pick.as_ref().is_some_and(|p| !p.is_all()) {
            // 選擇器的檔案類型藏起了一些檔案
            parts.push(trf!("顯示 {} 項", "Showing {}", "{} を表示中", group_digits(t.item_count() as u64)));
        }
        (title, parts.join(" · "), false)
    }

    /// 浮動狀態列左側：選取一個項目時顯示其圖示、名稱與細節；多選時顯示數量與合計大小。
    /// 底部狀態列的文字。沒有選取時是資料夾的項目總數與摘要（見 folder_status_line）；
    /// 選取時是「已選取 N 個項目」與大小等資訊（一個項目時是它的名稱、類型、大小與修改日期）。
    /// 換上狀態列左邊的內容；內容換了時回傳 true（文字淡入並稍微上浮。連續快速變化，
    /// 例如按住方向鍵、框選時不重播，避免文字一直閃）
    pub(super) fn set_footer_info(&mut self, info: FooterInfo) -> bool {
        let changed = info != self.footer_info;
        if changed {
            let now = anim::now();
            if now - self.footer_changed > 350.0 {
                self.footer_fx.restart(0.25, 1.0, now, anim::dur(anim::TOGGLE_MS));
                self.footer_prev = std::mem::replace(&mut self.footer_info, info);
            } else {
                // 重新整理時先換成讀取中、馬上又換回來：看起來沒變的文字不要變淡再變回來
                if info == self.footer_prev {
                    self.footer_fx.snap(1.0);
                }
                self.footer_info = info;
            }
            self.footer_changed = now;
        }
        changed
    }

    /// 選取改了：只重算狀態列左邊的選取資訊、只重畫狀態列。`update_chrome` 會重畫整個主視窗與分頁列等，
    /// 框選、按住方向鍵時每次都那樣做會卡。狀態列右邊原本顯示著操作結果時，換回分頁數要整個重新整理。
    pub(in crate::win) fn update_selection_footer(&mut self) {
        if self.footer_sticky {
            self.clear_footer_message();
            self.update_chrome();
            return;
        }
        let info = self.compute_footer_info(self.active_side());
        if self.set_footer_info(info) {
            self.invalidate_footer();
        }
        self.sync_inspector();
    }

    pub(super) fn compute_footer_info(&mut self, side: Side) -> FooterInfo {
        // 選取不再是那個資料夾：不用算它的大小了
        self.folder_size_touched = false;
        let info = self.footer_info_for(side);
        if !self.folder_size_touched {
            self.cancel_folder_size();
        }
        info
    }

    pub(super) fn footer_info_for(&mut self, side: Side) -> FooterInfo {
        if let Some(info) = self.drive_footer(side) {
            return info;
        }
        let count = self.selected_count(side);
        if count == 0 {
            let (title, detail, link) = self.folder_status_line();
            return FooterInfo { title, detail, link };
        }
        if self.active_in_network() {
            return self.network_footer(side, count);
        }
        if count == 1 {
            let gone = self.selection_gone(side);
            if let Some(e) = self.selected_entries(side).into_iter().next() {
                // 「專案」頁上找不到的：沒有大小和日期可寫
                if gone {
                    let mut parts = vec![e.name.clone(), tr!("找不到這個位置", "Location not found", "場所が見つかりません").to_string()];
                    parts.extend(e.status.map(|mark| feather_core::status::summary_with_date(mark, local_today())));
                    return FooterInfo { title: tr!("已選取 1 個項目", "1 item selected", "1個の項目を選択中").to_string(), detail: parts.join(" · "), link: false };
                }
                let mut parts = vec![e.name.clone(), e.type_label()];
                // 資源回收筒的資料夾：大小用刪除時記下的（裡面的不再重算）
                if !e.is_dir || (self.active_in_recycle() && e.size > 0) {
                    parts.push(format_size(Some(e.size)));
                } else if let Some(text) = self.folder_size_text(&e) {
                    // 資料夾：在背景算裡面所有檔案的大小（見 request_folder_size）
                    parts.push(text);
                }
                let date = format_filetime(e.modified);
                if !date.is_empty() {
                    parts.push(date);
                }
                // 狀態和到期日
                if let Some(mark) = e.status {
                    parts.push(feather_core::status::summary_with_date(mark, local_today()));
                }
                // 備註欄藏起來、或視窗太窄放不下時，選取後在這裡看得到
                if let Some(note) = &e.note {
                    parts.push(trf!("備註：{}", "Note: {}", "メモ：{}", note));
                }
                return FooterInfo { title: tr!("已選取 1 個項目", "1 item selected", "1個の項目を選択中").to_string(), detail: parts.join(" · "), link: false };
            }
        }
        let detail = self.selection_detail(side, count);
        FooterInfo { title: trn!(count; "已選取 {} 個項目", "{} item selected", "{} items selected", "{} 件を選択中", group_digits(count as u64)), detail, link: false }
    }

    /// 選了好幾個時的說明（狀態列和預覽窗格）：幾個資料夾、幾個檔案、合計大小
    pub(super) fn selection_detail(&self, side: Side, count: usize) -> String {
        if count > 5_000 {
            return tr!("大小未計算（選取項目過多）", "Size not calculated (too many items selected)", "サイズは計算されていません（選択項目が多すぎます）").to_string();
        }
        // 直接看清單上的項目，不複製（框選時每 0.1 秒就算一次）
        let (mut bytes, mut folders, mut files) = (0u64, 0usize, 0usize);
        if let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) {
            for i in self.list_selected_indices(self.lists[side.index()]) {
                match tab.row(i) {
                    Some(e) if e.is_dir => folders += 1,
                    Some(e) => {
                        files += 1;
                        bytes += e.size;
                    }
                    None => {}
                }
            }
        }
        trf!("{} 個資料夾 · {} 個檔案 · {}", "{} folders · {} files · {}", "{} 個のフォルダー · {} ファイル · {}", folders, files, format_size(Some(bytes)))
    }

    /// 選取一個資料夾時狀態列的大小：算好的（一分鐘內、之後沒有檔案作業改過）直接用，否則在背景算
    /// （等選取停 0.2 秒才開始，按住方向鍵經過的資料夾不會每個都算），先顯示「正在計算大小…」。
    /// 連結、網路上的資料夾不算。
    pub(super) fn folder_size_text(&mut self, e: &Entry) -> Option<String> {
        let path = e.full_path();
        if e.is_link || !fs::on_local_drive(&path) {
            return None;
        }
        self.folder_size_touched = true;
        let key = paths::path_key(&path);
        let now = unsafe { GetTickCount64() };
        if let Some(r) = self.sizes.results.get(&key).filter(|r| feather_core::foldersize::status_fresh(r, now)) {
            // 有算好的：之前選的那個不用再算了
            self.cancel_folder_size();
            return Some(feather_core::foldersize::status_text(&r.size));
        }
        let calculating = tr!("正在計算大小…", "Calculating size…", "サイズを計算中…").to_string();
        if self.folder_size_job.as_ref().is_some_and(|(k, c)| *k == key && !c.load(Ordering::Relaxed)) {
            return Some(calculating);
        }
        self.cancel_folder_size();
        // 拖放中、或檔案作業正在動它：做完再算
        if !self.sizes.queue.holding(&key) {
            let cancel = self.sizes.queue.start_status(key.clone(), path, e.modified);
            self.folder_size_job = Some((key, cancel));
        }
        Some(calculating)
    }

    /// 可能有磁碟增減（WM_DEVICECHANGE、殼層的磁碟通知）：稍等一下再看磁碟清單；沒變的話之後再看幾次，
    /// 因為裝置插上後要一點時間才指派磁碟代號。
    pub(in crate::win) fn schedule_drive_check(&mut self) {
        self.drive_checks = 4;
        unsafe {
            SetTimer(self.hwnd, TIMER_DRIVES, 400, std::ptr::null());
        }
    }

    /// TIMER_DRIVES：看磁碟清單有沒有變；沒變而且還有次數時一秒後再看
    pub(in crate::win) fn on_drive_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_DRIVES);
        }
        self.scan_devices();
        if self.refresh_drives() || self.drive_checks <= 1 {
            self.drive_checks = 0;
            return;
        }
        self.drive_checks -= 1;
        unsafe {
            SetTimer(self.hwnd, TIMER_DRIVES, 1000, std::ptr::null());
        }
    }

    pub(in crate::win) fn stop_drive_events(&mut self) {
        crate::win::watch::unregister_drive_events(std::mem::take(&mut self.drive_events));
    }

    pub(super) fn cancel_folder_size(&mut self) {
        if let Some((_, cancel)) = self.folder_size_job.take() {
            cancel.store(true, Ordering::Relaxed);
            // 畫面上還看得到它的話，清單那邊接著算
            self.sizes_touch(false);
        }
    }

    /// 重算狀態列左邊（背景的結果到了：資料夾大小、磁碟空間），內容換了就重畫，不重播淡入
    pub(super) fn refresh_footer_quietly(&mut self) {
        let info = self.compute_footer_info(self.active_side());
        let changed = info.title != self.footer_info.title || info.detail != self.footer_info.detail || info.link != self.footer_info.link;
        self.footer_info = info;
        if changed {
            self.invalidate_footer();
        }
    }

    /// 在背景讀各磁碟的剩餘空間（側欄的用量條、狀態列）；光碟機不讀（光碟沒有剩餘空間可言）。
    ///
    /// 本機磁碟馬上讀；網路磁碟另外讀（斷線時可能要等很久，不能拖住本機的），`force` 為 false 時最多每
    /// [`REMOTE_SPACE_SECS`] 秒一次。`force` 用在檔案作業完成、按 F5、磁碟清單變了；切回視窗與計時器用 false。
    pub(in crate::win) fn refresh_drive_space(&mut self, force: bool) {
        unsafe {
            SetTimer(self.hwnd, TIMER_SPACE, SPACE_MS, std::ptr::null());
        }
        for remote in [false, true] {
            let r = &mut self.space_reads[remote as usize];
            // 上一輪卡住（例如斷線的網路磁碟）一分鐘以上：不再等它
            if r.busy && r.at.is_none_or(|t| t.elapsed().as_secs() < 60) {
                // 正在讀的可能是變更前的數字：讀完再讀一次
                r.again |= force;
                continue;
            }
            if remote && !force && r.at.is_some_and(|t| t.elapsed().as_secs() < REMOTE_SPACE_SECS) {
                continue;
            }
            *r = SpaceRead { busy: true, again: false, at: Some(std::time::Instant::now()) };
            std::thread::spawn(move || {
                for (root, kind) in fs::drives() {
                    if kind != DRIVE_CDROM && (kind == DRIVE_REMOTE) == remote {
                        let space = fs::disk_space(&root);
                        let label = fs::volume_label(&root);
                        post(WorkerMsg::DriveSpace { root, space, label });
                    }
                }
                post(WorkerMsg::DriveSpaceDone { remote });
            });
        }
    }

    pub(in crate::win) fn on_drive_space_done(&mut self, remote: bool) {
        let r = &mut self.space_reads[remote as usize];
        r.busy = false;
        if std::mem::take(&mut r.again) {
            self.refresh_drive_space(true);
        }
    }

    /// 視窗在最前面時每隔幾秒讀一次（別的程式也會寫入檔案）；切走或縮小就停，切回來時 WM_ACTIVATE 會再開始
    pub(in crate::win) fn on_space_timer(&mut self) {
        if unsafe { GetForegroundWindow() } == self.hwnd {
            self.refresh_drive_space(false);
        } else {
            unsafe {
                KillTimer(self.hwnd, TIMER_SPACE);
            }
        }
    }

    pub(in crate::win) fn on_drive_space(&mut self, root: String, space: Option<(u64, u64)>, label: Option<String>) {
        let Some(key) = paths::drive_root(&root) else { return };
        let renamed = match label {
            Some(l) => self.drive_labels.insert(key.clone(), l.clone()).as_ref() != Some(&l),
            None => self.drive_labels.remove(&key).is_some(),
        };
        if renamed {
            self.rename_drive_nodes();
            for h in [self.strips[0], self.strips[1]] {
                invalidate(h);
            }
            self.sync_search_cue();
        }
        let changed = match space {
            Some(s) => self.drive_space.insert(key, s).is_none_or(|old| !feather_core::format::same_space(old, s)),
            None => self.drive_space.remove(&key).is_some(),
        };
        if changed {
            invalidate(self.tree);
            self.refresh_footer_quietly();
        }
        if renamed || changed {
            self.sync_drive_views();
            // 預覽窗格上「本機」選到的磁碟：容量或名稱換了
            self.sync_inspector();
        }
    }
}
