//! 搜尋：搜尋框的展開與收合、開始搜尋（搜尋框的條件見 `feather_core::searchquery`）、分批收到的結果與相關性排序、
//! 篩選籤（類型、日期、大小）的條件與選單、自訂範圍的對話方塊，以及說明裡的搜尋語法。

use super::*;

/// 最近搜尋選單的命令（選單直接回傳，不經過 WM_COMMAND）
const RECENT_FIRST: u16 = 0x7100;
const RECENT_CLEAR: u16 = 0x70FF;
const RECENT_NONE: u16 = 0x70FE;
/// 開最近搜尋選單時貼給自己的 ↓（讓選單先選好第一項）；選單沒開成時在 handle_key 收掉，不會再開一次
pub(super) const RECENT_KEY_MARK: LPARAM = 0x5346_5253;
/// 選單上的搜尋文字最多顯示幾個字
const RECENT_TITLE_MAX: usize = 60;

/// 搜尋框的字換成邊打邊篩的條件；None＝不篩（空的，或含 taken:，要讀拍攝日期，按 Enter 搜尋時才套用）
pub(super) fn live_of(query: &str) -> Result<Option<Filter>, String> {
    let q = Query::parse(query)?;
    Ok((!q.is_empty() && q.taken.is_empty()).then(|| Filter::new(&q, query_time(&q))))
}

/// 搜尋框「範圍 ▾」的三個選項
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ScopeChoice {
    Here,
    Subfolders,
    Computer,
}

impl ScopeChoice {
    /// 選單上的文字
    fn menu_label(self) -> &'static str {
        match self {
            ScopeChoice::Here => tr!("只搜這個資料夾", "This folder only", "このフォルダーのみ"),
            ScopeChoice::Subfolders => tr!("含子資料夾", "Include subfolders", "サブフォルダーを含める"),
            ScopeChoice::Computer => tr!("整台電腦", "Whole PC", "PC全体"),
        }
    }

    /// 按鈕上的文字（目前的範圍）
    fn short_label(self) -> &'static str {
        match self {
            ScopeChoice::Here => tr!("這個資料夾", "This folder", "このフォルダー"),
            ScopeChoice::Subfolders => tr!("含子資料夾", "Subfolders", "サブフォルダー"),
            ScopeChoice::Computer => tr!("整台電腦", "Whole PC", "PC全体"),
        }
    }

    fn glyph(self) -> char {
        match self {
            ScopeChoice::Here => glyph::FOLDER,
            ScopeChoice::Subfolders => glyph::FOLDER_FILL,
            ScopeChoice::Computer => glyph::MONITOR,
        }
    }
}

impl App {
    /// 目前的搜尋範圍。範圍選了整台電腦，或作用中分頁沒有資料夾（例如「本機」）時是整台電腦；
    /// 共用資料夾清單（\\server）沒辦法搜尋，算成 None。
    pub(super) fn search_scope(&self) -> Option<ScopeChoice> {
        let tab = self.active_tab();
        if self.search_global || tab.is_none_or(|t| t.path.is_empty()) {
            return Some(ScopeChoice::Computer);
        }
        let t = tab?;
        // 共用資料夾清單、手機裡的資料夾：不能搜尋子資料夾
        if paths::is_virtual_list(&t.path) || paths::is_device_path(&t.path) {
            return None;
        }
        Some(if t.recursive { ScopeChoice::Subfolders } else { ScopeChoice::Here })
    }

    /// 搜尋框空著時的淡色提示跟著範圍變：搜尋整台電腦、在「下載」及子資料夾中、只在「下載」中。
    /// 搜尋框裡的「範圍 ▾」按鈕也在這裡跟著換文字與圖示。
    pub(in crate::win) fn sync_search_cue(&mut self) {
        let scope = self.search_scope();
        let name = self.active_tab().map(|t| self.location_title(&t.path)).unwrap_or_default();
        let choice = scope.unwrap_or(ScopeChoice::Subfolders);
        let label = choice.short_label();
        if window_text(self.scope_btn) != label {
            set_window_text(self.scope_btn, label);
            invalidate(self.scope_btn);
            // 文字長短不同，按鈕跟著變寬變窄
            if self.layout.top_row.width() > 0 {
                self.place_top_row();
            }
        }
        controls::set_menu_glyph(self.scope_btn, choice.glyph());
        // 資源回收筒沒有搜尋範圍：收起按鈕
        if self.scope_hidden != self.active_in_recycle() {
            self.scope_hidden = !self.scope_hidden;
            if self.layout.top_row.width() > 0 {
                self.place_top_row();
            }
        }
        // 提示放不下時換短的寫法（範圍旁邊的按鈕已經寫著），不讓字被按鈕切掉
        let full = match scope {
            // 資源回收筒：打字就是篩選
            _ if self.active_in_recycle() => tr!("篩選資源回收筒…", "Filter the Recycle Bin…", "ごみ箱をフィルター…").to_string(),
            Some(ScopeChoice::Computer) => tr!("搜尋整台電腦…", "Search the whole PC…", "PC全体を検索…").to_string(),
            Some(ScopeChoice::Subfolders) => trf!("在「{name}」及子資料夾中搜尋…", "Search “{name}” and its subfolders…", "「{name}」とそのサブフォルダーを検索…"),
            Some(ScopeChoice::Here) => trf!("只在「{name}」中搜尋…", "Search only in “{name}”…", "「{name}」内のみを検索…"),
            None => tr!("搜尋檔名…", "Search file names…", "ファイル名を検索…").to_string(),
        };
        let named = matches!(scope, Some(ScopeChoice::Subfolders | ScopeChoice::Here)) && !self.active_in_recycle();
        let shorter = named.then(|| trf!("搜尋「{name}」…", "Search “{name}”…", "「{name}」を検索…"));
        let room = self.search_text_width();
        let fits = |text: &String| unsafe {
            let hdc = GetDC(self.hwnd);
            let w = theme::text_width(hdc, text, self.theme.fonts.body);
            ReleaseDC(self.hwnd, hdc);
            w <= room
        };
        let cue = [Some(full), shorter].into_iter().flatten().find(fits).unwrap_or_else(|| tr!("搜尋…", "Search…", "検索…").to_string());
        if cue != self.search_cue {
            let w = wide(&cue);
            send_ptr(self.query, EM_SETCUEBANNER, 1, w.as_ptr());
            self.search_cue = cue;
        }
    }

    /// 「範圍 ▾」按鈕的寬度：圖示、目前範圍的文字、箭頭
    pub(super) fn scope_button_width(&self) -> i32 {
        let label = window_text(self.scope_btn);
        let tw = unsafe {
            let hdc = GetDC(self.hwnd);
            let w = theme::text_width(hdc, &label, self.theme.fonts.ui);
            ReleaseDC(self.hwnd, hdc);
            w
        };
        self.s(22) + tw + self.s(18) + self.s(24)
    }

    /// 搜尋框裡的「範圍 ▾」：只搜這個資料夾、含子資料夾、整台電腦（原本分在搜尋框的「全域搜尋」與篩選籤列的
    /// 「含子資料夾」，集中到這裡）。已經有搜尋結果（或正在搜尋）時用新的範圍重新搜尋。
    pub(super) fn scope_menu(&mut self) {
        self.hide_preview();
        let current = self.search_scope();
        // 沒有資料夾（本機、共用資料夾清單）時只能搜整台電腦
        let folder = self.active_tab().is_some_and(|t| !t.path.is_empty() && !paths::is_virtual_list(&t.path) && !paths::is_device_path(&t.path));
        let item = |c: ScopeChoice, id: u16| menu::Item::Command {
            id,
            text: c.menu_label(),
            glyph: Some(c.glyph()),
            mark: menu::Mark::Radio,
            on: current == Some(c),
            enabled: folder || c == ScopeChoice::Computer,
        };
        let items = [
            item(ScopeChoice::Here, id::SCOPE_HERE),
            item(ScopeChoice::Subfolders, id::SCOPE_SUBFOLDERS),
            item(ScopeChoice::Computer, id::SCOPE_COMPUTER),
        ];
        let Some(cmd) = menu::drop_down(self.hwnd, self.scope_btn, &items) else { return };
        let choice = match cmd {
            id::SCOPE_HERE => ScopeChoice::Here,
            id::SCOPE_SUBFOLDERS => ScopeChoice::Subfolders,
            id::SCOPE_COMPUTER => ScopeChoice::Computer,
            _ => return,
        };
        self.set_search_scope(choice);
    }

    fn set_search_scope(&mut self, choice: ScopeChoice) {
        let before = self.search_scope();
        self.search_global = choice == ScopeChoice::Computer;
        if choice != ScopeChoice::Computer {
            if let Some(t) = self.active_tab_mut() {
                t.recursive = choice == ScopeChoice::Subfolders;
            }
        }
        // 已經有搜尋（或正在搜尋）就用新的範圍重新搜尋（最近使用的檔案不是搜尋）
        let rerun = before != Some(choice)
            && self.active_tab().is_some_and(|t| (t.search_mode || t.searching) && !t.page_list() && t.recycle.is_none() && (!window_text(self.query).trim().is_empty() || t.has_chip_conditions()));
        if rerun {
            self.start_search();
        }
        self.update_chrome();
        unsafe {
            SetFocus(self.query);
        }
    }

    /// 記下這次搜尋（最近搜尋：連篩選條件與範圍一起記，存在設定檔）。`refine`：同一次搜尋改了篩選條件，
    /// 取代最前面那一筆。存不進去（例如另一個視窗剛改了設定）就算了，不打擾使用者。
    pub(super) fn remember_search(&mut self, id: TabId, refine: bool) {
        let Some(t) = self.tabs.get(&id) else { return };
        let item = RecentSearch {
            text: t.query.trim().to_string(),
            global: t.search_global,
            recursive: t.recursive,
            category: t.filter,
            date: t.date.map(|d| d.0),
            size: t.size,
        };
        if item.text.is_empty() && item.category == Category::All && item.date.is_none() && item.size.is_none() {
            return;
        }
        let mut settings = self.settings.clone();
        if recent::remember(&mut settings.recent_searches, item, refine) && write_settings(&settings).is_ok() {
            self.settings = settings;
        }
    }

    /// 搜尋框按 ↓：列出最近 10 次搜尋，選一個就連篩選條件一起再搜一次；最下面可以清除紀錄
    pub(super) fn recent_search_menu(&mut self) {
        self.hide_preview();
        let list = self.settings.recent_searches.clone();
        let texts: Vec<String> = list
            .iter()
            .map(|r| {
                let mut title = r.title();
                if title.chars().count() > RECENT_TITLE_MAX {
                    title = title.chars().take(RECENT_TITLE_MAX).collect::<String>() + "…";
                }
                // Tab 後面的字排在右邊那一欄（見 menu.rs）
                match r.conditions() {
                    c if c.is_empty() => title,
                    c => format!("{title}\t{c}"),
                }
            })
            .collect();
        let mut items = Vec::new();
        if list.is_empty() {
            items.push(menu::Item::Command { id: RECENT_NONE, text: tr!("還沒有最近搜尋", "No recent searches yet", "最近の検索はまだありません"), glyph: None, mark: menu::Mark::None, on: false, enabled: false });
        } else {
            for (i, t) in texts.iter().enumerate() {
                items.push(menu::Item::Command { id: RECENT_FIRST + i as u16, text: t, glyph: Some(glyph::SEARCH), mark: menu::Mark::None, on: false, enabled: true });
            }
            items.push(menu::Item::Separator);
            items.push(menu::Item::Command { id: RECENT_CLEAR, text: tr!("清除最近搜尋", "Clear recent searches", "最近の検索をクリア"), glyph: Some(glyph::DELETE), mark: menu::Mark::None, on: false, enabled: true });
        }
        let mut anchor = self.layout.search;
        unsafe {
            let mut tl = POINT { x: anchor.left, y: anchor.top };
            let mut br = POINT { x: anchor.right, y: anchor.bottom };
            ClientToScreen(self.hwnd, &mut tl);
            ClientToScreen(self.hwnd, &mut br);
            anchor = RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
            // 用鍵盤開的：選單一開就先選好第一項
            PostMessageW(self.hwnd, WM_KEYDOWN, VK_DOWN as WPARAM, RECENT_KEY_MARK);
        }
        let cmd = menu::drop_down_at(self.hwnd, anchor, &items);
        unsafe {
            SetFocus(self.query);
        }
        match cmd {
            Some(RECENT_CLEAR) => {
                let mut settings = self.settings.clone();
                settings.recent_searches.clear();
                match write_settings(&settings) {
                    Ok(()) => {
                        self.settings = settings;
                        self.set_footer(tr!("已清除最近搜尋", "Cleared recent searches", "最近の検索をクリアしました").into());
                    }
                    Err(e) => self.show_error(&e),
                }
            }
            Some(c) if c >= RECENT_FIRST => {
                if let Some(r) = list.get((c - RECENT_FIRST) as usize) {
                    self.apply_recent_search(r.clone());
                }
            }
            _ => {}
        }
    }

    /// 用最近搜尋的那一筆再搜一次：搜尋框的文字、篩選條件（類型、日期、大小）、範圍（整台電腦、含不含子資料夾）都換回去
    fn apply_recent_search(&mut self, r: RecentSearch) {
        let id = self.active_tab_id();
        if let Some(t) = self.tabs.get_mut(&id) {
            t.filter = r.category;
            t.date = r.date.map(|d| (d, date_range(&d)));
            t.size = r.size;
            t.recursive = r.recursive;
            t.query = r.text.clone();
        }
        self.search_global = r.global;
        self.suppress_query_change = true;
        set_window_text(self.query, &r.text);
        self.suppress_query_change = false;
        let end = r.text.encode_utf16().count();
        send(self.query, EM_SETSEL, end, end as LPARAM);
        self.start_search();
        self.update_chrome();
    }

    /// 搜尋該展開的時候：輸入框有焦點（視窗暫時不在前景時看離開前的焦點），或這個分頁正在搜尋、顯示搜尋結果。
    fn search_wanted(&self) -> bool {
        let focus = unsafe { GetFocus() };
        let focused = if focus == 0 { self.last_focus == self.query } else { focus == self.query };
        focused || self.active_tab().is_some_and(|t| t.searching || t.search_mode || t.live.is_some())
    }

    fn set_search_open(&mut self, open: bool) {
        if (self.search_open.target() > 0.5) == open {
            return;
        }
        anim::to(&mut self.search_open, open as u8 as f32, anim::SLIDE_MS);
        if anim::running(&self.search_open) {
            unsafe {
                SetTimer(self.hwnd, TIMER_SEARCH, 15, std::ptr::null());
            }
        }
        self.place_top_row();
    }

    /// 依目前狀態展開或收合搜尋。
    pub(in crate::win) fn sync_search(&mut self) {
        let want = self.search_wanted();
        self.set_search_open(want);
    }

    /// 按下搜尋按鈕或 Ctrl+F：展開並把焦點放進輸入框。
    pub(super) fn open_search(&mut self) {
        self.set_search_open(true);
        unsafe {
            SetFocus(self.query);
        }
    }

    pub(super) fn on_search_timer(&mut self) {
        self.place_top_row();
        if !anim::running(&self.search_open) {
            unsafe {
                KillTimer(self.hwnd, TIMER_SEARCH);
            }
        }
    }

    pub(super) fn start_search(&mut self) {
        let id = self.active_tab_id();
        // 資源回收筒：打字時清單已經篩好了，Enter 把焦點移到清單，不去搜尋資料夾
        if self.active_in_recycle() {
            self.focus_list(self.active_side());
            return;
        }
        let text = window_text(self.query);
        // 沒有資料夾（例如「本機」）時搜尋整台電腦
        let global = self.search_scope() == Some(ScopeChoice::Computer);
        if !global {
            let here = self.active_tab().map(|t| t.path.clone()).unwrap_or_default();
            if self.refuse_share_list(&here) {
                return;
            }
        }
        self.run_search(id, text, global, false, None);
    }

    /// 開始搜尋。搜尋框的文字解析成條件（見 searchquery.rs），日期在這裡換算成時間範圍。
    /// `rerun`：篩選籤的條件改了，用同樣的文字重新搜尋（保留目前的排序，篩選籤的條件一律在搜尋執行緒裡套用）；
    /// `notice`：顯示在狀態列右邊的說明。
    pub(super) fn run_search(&mut self, id: TabId, text: String, global: bool, rerun: bool, notice: Option<String>) {
        let show_hidden = self.show_hidden;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if (tab.path.is_empty() && !global) || tab.loading {
            return;
        }
        if !global && paths::is_device_path(&tab.path) {
            tab.status = tr!("手機裡的資料夾不支援搜尋；可以在「範圍」改成整台電腦", "Folders on a device can't be searched; choose “Whole PC” as the scope", "デバイス上のフォルダーは検索できません。範囲で「PC全体」を選択してください").into();
            self.update_chrome();
            return;
        }
        let query = match Query::parse(&text) {
            Ok(q) => q,
            Err(message) => {
                tab.status = message;
                unsafe {
                    SetFocus(self.query);
                }
                self.update_chrome();
                return;
            }
        };
        // 搜尋框空著也可以搜尋，只要有篩選條件（在「下載」選「文件」「本週」後按 Enter：列出本週的文件）
        if query.is_empty() && !tab.has_chip_conditions() {
            // 正在看搜尋結果時清空搜尋框再按 Enter（或拿掉最後一個條件）：什麼都不搜了，回到原本的資料夾
            if tab.search_mode && !tab.page_list() {
                self.exit_search(id);
                return;
            }
            tab.status = tr!("請輸入要搜尋的檔案名稱，或先選篩選條件", "Enter a file name to search for, or pick a filter first", "検索するファイル名を入力するか、先にフィルターを選択してください").into();
            unsafe {
                SetFocus(self.query);
            }
            self.update_chrome();
            return;
        }
        // 沒有檔名可以比對時，篩選籤的條件在搜尋執行緒裡就套用（不然會列出整個資料夾）；有檔名時結果通常不多，
        // 條件改變時直接篩選現有的結果。重新搜尋（結果太多被截斷）時一律在搜尋執行緒裡套用。
        let baked = if rerun || query.terms.is_empty() {
            Baked { category: (tab.filter != Category::All).then_some(tab.filter), size: tab.size, time: tab.date.map(|d| d.1) }
        } else {
            Baked::default()
        };
        let filter = Filter::new(&query, query_time(&query)).with_taken(query_taken(&query)).and(baked.size, baked.time);
        let recursive = tab.recursive;
        tab.recent = false;
        tab.projects = false;
        tab.gone.clear();
        tab.recycle = None;
        tab.query = text;
        tab.search_global = global;
        let (generation, cancel) = tab.begin_work();
        tab.work_started = Some(std::time::Instant::now());
        tab.searching = true;
        if !tab.search_mode {
            tab.saved_sort = Some((tab.sort_col, tab.desc));
        }
        // 搜尋結果預設依相關性排序；重新搜尋時保留使用者點選的欄位
        if !rerun {
            tab.sort_col = sorting::COL_RELEVANCE;
            tab.desc = false;
        }
        tab.search_mode = true;
        tab.live = None;
        tab.entries.clear();
        tab.scores.clear();
        tab.scorer = Some(Scorer::new(&query));
        tab.baked = baked;
        tab.truncated = false;
        tab.refilter();
        tab.resummarize();
        tab.view = ViewState::default();
        let category = baked.category;
        let scope = if global { fs::SearchScope::Computer } else { fs::SearchScope::Folder(tab.path.clone()) };
        tab.status = if global {
            trf!("搜尋整台電腦（{}）· 只比對檔名，不讀取檔案內容", "Searching the whole PC ({}) · file names only, file contents aren't read", "PC全体を検索中（{}）· ファイル名のみで、ファイルの内容は読み取りません", fs::computer_roots().iter().map(|r| r.trim_end_matches('\\')).collect::<Vec<_>>().join(tr!("、", ", ", "、")))
        } else if filter.taken.is_some() {
            // taken:：要讀每張相片、每部影片的拍攝日期，比只比對檔名慢
            tr!("搜尋中 · 讀取相片與影片的拍攝日期", "Searching · reading when photos and videos were taken", "検索中 · 写真と動画の撮影日時を読み取っています").into()
        } else {
            tr!("搜尋中 · 只比對檔名，不讀取檔案內容", "Searching · file names only, file contents aren't read", "検索中 · ファイル名のみで、ファイルの内容は読み取りません").into()
        };
        std::thread::spawn(move || {
            let result = fs::search(&scope, &filter, category, recursive, show_hidden, &cancel, |entries, scanned, skipped| {
                post(WorkerMsg::SearchBatch { tab: id, generation, entries, scanned, skipped });
            });
            post(WorkerMsg::SearchDone { tab: id, generation, result });
        });
        if let Some(n) = notice {
            self.set_footer(n);
        }
        self.hide_preview();
        if let Some(side) = self.ws.side_of(id) {
            if self.bound[side.index()] == Some(id) {
                self.refresh_list(side, true);
            }
        }
        self.remember_search(id, rerun);
        self.update_chrome();
    }

    /// 「最近使用的檔案」（側欄常用位置的第一項）：在這個分頁顯示 Windows 的最近清單裡還在的檔案（見 recent.rs），
    /// 用搜尋結果的清單（有「所在位置」欄，依使用時間由新到舊；離開時回到原本的資料夾）。在背景讀，讀好時 on_recent。
    pub(in crate::win) fn show_recent(&mut self, id: TabId) {
        let active = self.active_tab_id() == id;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let (generation, cancel) = tab.begin_work();
        tab.work_started = Some(std::time::Instant::now());
        tab.loading = false;
        tab.searching = true;
        if !tab.search_mode {
            tab.saved_sort = Some((tab.sort_col, tab.desc));
        }
        tab.sort_col = sorting::COL_RELEVANCE;
        tab.desc = false;
        tab.search_mode = true;
        tab.recent = true;
        tab.projects = false;
        tab.gone.clear();
        tab.recycle = None;
        tab.search_global = true;
        tab.query.clear();
        tab.live = None;
        tab.filter = Category::All;
        tab.date = None;
        tab.size = None;
        tab.mark_filter = None;
        tab.entries.clear();
        tab.scores.clear();
        tab.scorer = None;
        tab.baked = Baked::default();
        tab.truncated = false;
        tab.refilter();
        tab.resummarize();
        tab.view = ViewState::default();
        tab.status = tr!("正在讀取最近使用的檔案…", "Reading recent files…", "最近使用したファイルを読み取っています…").into();
        std::thread::spawn(move || {
            unsafe {
                CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            }
            let entries = crate::win::recent::recent_files(&cancel);
            unsafe {
                CoUninitialize();
            }
            post(WorkerMsg::Recent { tab: id, generation, entries });
        });
        if active {
            set_window_text(self.query, "");
        }
        self.hide_preview();
        if let Some(side) = self.ws.side_of(id) {
            if self.bound[side.index()] == Some(id) {
                self.refresh_list(side, true);
            }
        }
        self.update_chrome();
    }

    /// 最近使用的檔案讀好了：由新到舊（「使用時間」排序的分數就是順序）
    pub(super) fn on_recent(&mut self, id: TabId, generation: u64, entries: Vec<Entry>) {
        let folders_on_top = self.settings.folders_on_top;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if tab.generation != generation || !tab.recent {
            return;
        }
        tab.searching = false;
        tab.work_started = None;
        let n = entries.len();
        tab.scores = (0..n as u32).collect();
        tab.entries = entries;
        self.note_store.attach(&mut tab.entries);
        tab.resort(folders_on_top);
        tab.refilter();
        tab.resummarize();
        tab.status = if n == 0 {
            tr!("Windows 的最近清單裡沒有還在的檔案", "There are no existing files in Windows' recent list", "Windowsの最近使った項目の一覧に、存在するファイルがありません").into()
        } else {
            trn!(n; "{} 個檔案 · Windows 的最近清單（所有程式開過的檔案）", "{} file · Windows' recent list (files opened in any program)", "{} files · Windows' recent list (files opened in any program)", "{} ファイル · Windowsの最近使った項目の一覧（すべてのプログラムで開いたファイル）", group_digits(n as u64))
        };
        if let Some(side) = self.ws.side_of(id) {
            if self.bound[side.index()] == Some(id) {
                self.refresh_list(side, true);
                self.fit_columns(side);
            }
        }
        self.update_chrome();
    }

    /// 一批搜尋結果：依相關性（或點選的欄位）併進已經排好的結果，選取與捲動位置不動。
    pub(super) fn on_search_batch(&mut self, id: TabId, generation: u64, mut entries: Vec<Entry>, scanned: usize, skipped: usize) {
        if self.tabs.get(&id).is_none_or(|t| t.generation != generation) {
            return;
        }
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let kept = side.map(|s| self.keep_view(s));
        let folders_on_top = self.settings.folders_on_top;
        self.note_store.attach(&mut entries);
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let mut counts = [0usize; category::COUNT];
        for e in &entries {
            tab.summary.add(e);
            if tab.passes_conditions(e) {
                counts[Category::All.index()] += 1;
                counts[Category::of(e).index()] += 1;
            }
        }
        for (total, n) in tab.counts.iter_mut().zip(counts) {
            *total += n;
        }
        let scores: Vec<u32> = match &tab.scorer {
            Some(s) => entries.iter().map(|e| s.score(&e.name, e.is_dir, &e.dir)).collect(),
            None => Vec::new(),
        };
        sorting::merge_scored(&mut tab.entries, &mut tab.scores, entries, scores, tab.sort_col, tab.desc, folders_on_top);
        tab.refilter();
        tab.status = trn!(
            tab.entries.len();
            "搜尋中 · {} 個結果 · 已檢查 {} 項 · 略過 {} 項", "Searching · {} result · {} checked · {} skipped", "Searching · {} results · {} checked · {} skipped", "検索中 · {} 件の結果 · {} 件を確認済み · {} 件をスキップ",
            group_digits(tab.entries.len() as u64),
            group_digits(scanned as u64),
            group_digits(skipped as u64)
        );
        if let (Some(side), Some(kept)) = (side, kept) {
            self.restore_view(side, kept);
        }
        invalidate(self.chips);
    }

    pub(super) fn on_search_done(&mut self, id: TabId, generation: u64, result: Result<SearchSummary, FsError>) {
        // 搜尋跑完才開始算結果裡資料夾的大小
        self.sizes_touch(false);
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if tab.generation != generation {
            return;
        }
        tab.searching = false;
        if let Some(started) = tab.work_started.take() {
            crate::win::crashlog::crumb_value("效能：搜尋完成（毫秒）", started.elapsed().as_millis() as u64);
            crate::win::crashlog::crumb_value("效能：搜尋結果數", tab.entries.len() as u64);
        }
        if let Ok(s) = &result {
            tab.truncated = s.truncated;
        }
        tab.status = match result {
            Ok(s) => trn!(
                s.matched;
                "{} · {} 個結果 · 已檢查 {} 項 · 略過 {} 項", "{} · {} result · {} checked · {} skipped", "{} · {} results · {} checked · {} skipped", "{} · 結果 {} 件 · 確認済み {} 件 · スキップ {} 件",
                if s.truncated {
                    tr!("結果已達上限（未完整搜尋）", "Result limit reached (search incomplete)", "結果の上限に達しました（検索は完了していません）")
                } else if s.skipped > 0 {
                    tr!("部分完成", "Partly done", "一部完了")
                } else {
                    tr!("搜尋完成", "Search complete", "検索が完了しました")
                },
                group_digits(s.matched as u64),
                group_digits(s.scanned as u64),
                group_digits(s.skipped as u64)
            ),
            Err(FsError::Cancelled) => trf!("已取消 · 保留 {} 個結果（未完整搜尋）", "Cancelled · kept {} results (search incomplete)", "キャンセル済み · {}件の結果を保持（検索は未完了）", group_digits(tab.entries.len() as u64)),
            Err(FsError::Message(e)) => trf!("無法完成：{e}", "Couldn't complete: {e}", "完了できませんでした：{e}"),
        };
        if let Some(side) = self.ws.side_of(id) {
            if self.bound[side.index()] == Some(id) {
                let restore_selection = !self.tabs[&id].pending_select.is_empty();
                self.refresh_list(side, restore_selection);
                self.fit_columns(side);
            }
        }
        self.update_chrome();
    }

    /// 篩選籤的條件（類型、日期、大小）改了。搜尋結果被截斷、或這次搜尋在搜尋執行緒裡套用的條件比新的窄時，
    /// 帶著新的條件重新搜尋；否則直接篩選現有的結果（交叉淡化，保留選取），不重新搜尋。
    pub(in crate::win) fn filters_changed(&mut self, id: TabId) {
        // 搜尋結果改了篩選條件：最近搜尋的那一筆跟著改
        if self.tabs.get(&id).is_some_and(|t| t.search_mode) {
            self.remember_search(id, true);
        }
        let Some(tab) = self.tabs.get(&id) else { return };
        if tab.search_mode && !tab.page_list() && tab.recycle.is_none() && !tab.loading && (tab.truncated || !tab.baked.covers(tab.filter, tab.size, tab.date.map(|d| d.1))) {
            let only_filters = Query::parse(&tab.query).is_ok_and(|q| q.is_empty());
            if only_filters && !tab.has_chip_conditions() {
                // 只靠篩選條件搜尋，條件又全部清掉了：回到資料夾
                self.refresh_tab(id);
                return;
            }
            let notice = if tab.truncated {
                tr!("結果太多，已用篩選條件重新搜尋", "Too many results; searched again with the filters", "結果が多すぎるため、フィルターを適用して再検索しました")
            } else {
                tr!("已用新的篩選條件重新搜尋", "Searched again with the new filters", "新しいフィルターで再検索しました")
            };
            let (text, global) = (tab.query.clone(), tab.search_global);
            self.run_search(id, text, global, true, Some(notice.into()));
            return;
        }
        self.refilter_shown(id);
    }

    /// 用清單上現有的項目套用新的篩選條件（交叉淡化，保留選取），不重新搜尋
    fn refilter_shown(&mut self, id: TabId) {
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let _fade = match side {
            // 等蓋著的那層顯示出來：狀態列馬上就重畫，不等的話新的文字會先閃出一格
            Some(s) => self.crossfade_layout(self.content_fade_areas(s), anim::CROSSFADE_MS),
            None => anim::Crossfade::none(),
        };
        let selected = side.map(|s| self.selected_paths(s)).unwrap_or_default();
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        tab.refilter();
        tab.resummarize();
        tab.view = ViewState::default();
        tab.pending_select = selected;
        self.hide_preview();
        if let Some(s) = side {
            self.refresh_list(s, true);
        }
        self.update_chrome();
    }

    /// 狀態列的「清除篩選」：類型、日期、大小、狀態都回到不限
    pub(in crate::win) fn clear_filters(&mut self) {
        let id = self.active_tab_id();
        let Some(t) = self.tabs.get_mut(&id) else { return };
        if !t.has_conditions() && t.live.is_none() {
            return;
        }
        // 只清掉「狀態」的話不必重新搜尋
        let only_mark = !t.has_chip_conditions() && t.live.is_none();
        t.filter = Category::All;
        t.date = None;
        t.size = None;
        t.mark_filter = None;
        if t.live.take().is_some() {
            t.query.clear();
        }
        if only_mark {
            self.refilter_shown(id);
        } else {
            self.filters_changed(id);
        }
        self.sync_search();
    }

    fn set_mark_condition(&mut self, id: TabId, filter: Option<feather_core::status::Filter>) {
        let Some(t) = self.tabs.get_mut(&id) else { return };
        if t.mark_filter == filter {
            return;
        }
        t.mark_filter = filter;
        self.refilter_shown(id);
    }

    fn set_date_condition(&mut self, id: TabId, spec: Option<DateSpec>) {
        let Some(t) = self.tabs.get_mut(&id) else { return };
        let new = spec.map(|d| (d, date_range(&d)));
        if t.date == new {
            return;
        }
        t.date = new;
        self.filters_changed(id);
    }

    fn set_size_condition(&mut self, id: TabId, size: Option<SizeRange>) {
        let Some(t) = self.tabs.get_mut(&id) else { return };
        if t.size == size {
            return;
        }
        t.size = size;
        self.filters_changed(id);
    }

    /// 篩選籤「日期」「大小」「狀態」的選單（開在按鈕下方）
    fn condition_menu(&mut self, which: chips::Which) {
        self.hide_preview();
        let id = self.active_tab_id();
        let Some(anchor) = chips::anchor(self.chips, which) else { return };
        match which {
            chips::Which::Date => {
                let current = self.tabs.get(&id).and_then(|t| t.date.map(|d| d.0));
                let labels: Vec<String> = DATE_PRESETS.iter().map(|d| d.label()).collect();
                let custom = current.is_some_and(|c| !DATE_PRESETS.contains(&c));
                let mut items = vec![menu::Item::radio(id::DATE_ANY, tr!("不限", "Any time", "期間指定なし"), current.is_none())];
                for (i, (d, label)) in DATE_PRESETS.iter().zip(&labels).enumerate() {
                    items.push(menu::Item::radio(id::DATE_FIRST + i as u16, label, current == Some(*d)));
                }
                items.push(menu::Item::Separator);
                items.push(menu::Item::radio(id::DATE_CUSTOM, tr!("自訂範圍…", "Custom range…", "カスタム範囲…"), custom));
                chips::set_menu_open(self.chips, Some(which));
                let cmd = menu::drop_down_at(self.hwnd, anchor, &items);
                chips::set_menu_open(self.chips, None);
                let spec = match cmd {
                    Some(id::DATE_ANY) => None,
                    Some(c) if (id::DATE_FIRST..id::DATE_FIRST + DATE_PRESETS.len() as u16).contains(&c) => Some(DATE_PRESETS[(c - id::DATE_FIRST) as usize]),
                    Some(id::DATE_CUSTOM) => match self.custom_date_dialog(current) {
                        Some(spec) => spec,
                        None => return,
                    },
                    _ => return,
                };
                self.set_date_condition(id, spec);
            }
            chips::Which::Size => {
                let current = self.tabs.get(&id).and_then(|t| t.size);
                let labels: Vec<String> = SIZE_PRESETS
                    .iter()
                    .map(|r| match (r.min, r.max) {
                        (0, max) => trf!("小於 {}", "Smaller than {}", "{} より小さい", format_bytes(max)),
                        (min, u64::MAX) => trf!("大於 {}", "Larger than {}", "{} より大きい", format_bytes(min)),
                        _ => r.label(),
                    })
                    .collect();
                let custom = current.is_some_and(|c| !SIZE_PRESETS.contains(&c));
                let mut items = vec![menu::Item::radio(id::SIZE_ANY, tr!("不限", "Any size", "サイズ指定なし"), current.is_none())];
                for (i, (r, label)) in SIZE_PRESETS.iter().zip(&labels).enumerate() {
                    items.push(menu::Item::radio(id::SIZE_FIRST + i as u16, label, current == Some(*r)));
                }
                items.push(menu::Item::Separator);
                items.push(menu::Item::radio(id::SIZE_CUSTOM, tr!("自訂…", "Custom…", "カスタム…"), custom));
                chips::set_menu_open(self.chips, Some(which));
                let cmd = menu::drop_down_at(self.hwnd, anchor, &items);
                chips::set_menu_open(self.chips, None);
                let size = match cmd {
                    Some(id::SIZE_ANY) => None,
                    Some(c) if (id::SIZE_FIRST..id::SIZE_FIRST + SIZE_PRESETS.len() as u16).contains(&c) => Some(SIZE_PRESETS[(c - id::SIZE_FIRST) as usize]),
                    Some(id::SIZE_CUSTOM) => match self.custom_size_dialog(current) {
                        Some(size) => size,
                        None => return,
                    },
                    _ => return,
                };
                self.set_size_condition(id, size);
            }
            chips::Which::Status => {
                use feather_core::status::{Filter, State};
                let current = self.tabs.get(&id).and_then(|t| t.mark_filter);
                let mut items = vec![
                    menu::Item::radio(id::STATUS_ANY, tr!("不限", "Any status", "状態指定なし"), current.is_none()),
                    menu::Item::radio(id::STATUS_OPEN, Filter::Open.label(), current == Some(Filter::Open)),
                    menu::Item::radio(id::STATUS_OVERDUE, Filter::Overdue.label(), current == Some(Filter::Overdue)),
                    menu::Item::Separator,
                ];
                for (i, state) in State::ALL.into_iter().enumerate() {
                    items.push(menu::Item::radio(id::STATUS_IS_FIRST + i as u16, state.label(), current == Some(Filter::Is(state))));
                }
                chips::set_menu_open(self.chips, Some(which));
                let cmd = menu::drop_down_at(self.hwnd, anchor, &items);
                chips::set_menu_open(self.chips, None);
                let filter = match cmd {
                    Some(id::STATUS_ANY) => None,
                    Some(id::STATUS_OPEN) => Some(Filter::Open),
                    Some(id::STATUS_OVERDUE) => Some(Filter::Overdue),
                    Some(c) => match State::ALL.get(usize::from(c.wrapping_sub(id::STATUS_IS_FIRST))) {
                        Some(state) => Some(Filter::Is(*state)),
                        None => return,
                    },
                    None => return,
                };
                self.set_mark_condition(id, filter);
            }
        }
    }

    /// 「日期 › 自訂範圍…」：在日曆上選起訖兩天（可以不限）。取消時回傳 None；兩邊都不限時是 Some(None)。
    fn custom_date_dialog(&self, current: Option<DateSpec>) -> Option<Option<DateSpec>> {
        let today = local_today();
        let (from, to) = match current {
            Some(DateSpec::Range { from, to }) => (from, to),
            // 從預設的「本週」「最近 7 天」改成自訂：從那段日期開始改
            Some(d) => {
                let (a, b) = d.local_days(today, first_day_of_week());
                (a, b.map(|x| x.add_days(-1)))
            }
            None => (Some(today.add_days(-6)), Some(today)),
        };
        let (button, values) = dialog::Spec::new(Icon::Info, tr!("自訂日期範圍", "Custom date range", "カスタムの日付範囲"))
            .body(tr!("只顯示這段期間修改過的項目（頭尾兩天都包含在內）。", "Show only items modified in this period (both days included).", "この期間に更新された項目のみ表示します（開始日と終了日の両方を含みます）。"))
            .fields(vec![dialog::Field::DateRange { label: tr!("日期範圍", "Date range", "日付範囲").into(), from, to }])
            .footnote(tr!("上面兩格可以直接打日期；空著表示那一端沒有限制。也可以在搜尋框輸入 dm:2026-11-01..2026-11-20。", "You can type the dates above; leave one empty for no limit on that end. You can also type dm:2026-11-01..2026-11-20 in the search box.", "上の欄に日付を直接入力できます。空欄の側は制限なしになります。検索ボックスにdm:2026-11-01..2026-11-20と入力することもできます。"))
            .buttons(vec![dialog::Button::primary(1, tr!("套用", "Apply", "適用")), dialog::Button::normal(0, tr!("取消", "Cancel", "キャンセル"))], 0)
            .show_form(self.hwnd);
        if button != 1 {
            return None;
        }
        let (from, to) = match values.first() {
            Some(dialog::FieldValue::DateRange(from, to)) => (*from, *to),
            _ => (None, None),
        };
        // 「從」比「到」晚（原本的條件就寫反時）：對調，篩選籤上的文字才不會寫反
        let (from, to) = match (from, to) {
            (Some(a), Some(b)) if a > b => (Some(b), Some(a)),
            other => other,
        };
        Some((from.is_some() || to.is_some()).then_some(DateSpec::Range { from, to }))
    }

    /// 「大小 › 自訂…」：最小、最大（空著是不限）。看不懂時說明寫法再問一次。取消時回傳 None；兩邊都空著時是 Some(None)。
    fn custom_size_dialog(&self, current: Option<SizeRange>) -> Option<Option<SizeRange>> {
        // 範圍的上限不含；顯示成「最大」時減回去（1 MB 以下顯示「1 MB」）
        let shown_max = |m: u64| if m % 1024 == 1 { m - 1 } else { m };
        let mut min_text = current.filter(|r| r.min > 0).map(|r| format_bytes(r.min)).unwrap_or_default();
        let mut max_text = current.filter(|r| r.max != u64::MAX).map(|r| format_bytes(shown_max(r.max))).unwrap_or_default();
        loop {
            let (button, values) = dialog::Spec::new(Icon::Info, tr!("自訂大小", "Custom size", "カスタムサイズ"))
                .body(tr!("只顯示大小在這個範圍內的檔案（資料夾沒有大小，不會顯示）。", "Show only files in this size range (folders have no size and are hidden).", "このサイズ範囲内のファイルのみ表示します（フォルダーにはサイズがないため表示されません）。"))
                .fields(vec![
                    dialog::Field::Text { label: tr!("最小", "At least", "最小").into(), value: min_text.clone(), cue: tr!("例如 10 MB", "e.g. 10 MB", "例: 10 MB").into() },
                    dialog::Field::Text { label: tr!("最大", "At most", "最大").into(), value: max_text.clone(), cue: tr!("例如 1.5 GB", "e.g. 1.5 GB", "例: 1.5 GB").into() },
                ])
                .footnote(tr!("可以寫 KB、MB、GB、TB（1 KB = 1024 位元組）；空著表示不限。也可以在搜尋框輸入 size:10mb..1gb。", "Use KB, MB, GB or TB (1 KB = 1024 bytes); leave blank for no limit. You can also type size:10mb..1gb in the search box.", "KB、MB、GB、TBが使えます（1 KB = 1024 バイト）。制限しない場合は空欄にしてください。検索ボックスにsize:10mb..1gbと入力することもできます。"))
                .buttons(vec![dialog::Button::primary(1, tr!("套用", "Apply", "適用")), dialog::Button::normal(0, tr!("取消", "Cancel", "キャンセル"))], 0)
                .show_form(self.hwnd);
            if button != 1 {
                return None;
            }
            let text = |i: usize| match values.get(i) {
                Some(dialog::FieldValue::Text(t)) => t.trim().to_string(),
                _ => String::new(),
            };
            (min_text, max_text) = (text(0), text(1));
            let parse = |s: &str| if s.is_empty() { Some(None) } else { parse_size(s).map(Some) };
            match (parse(&min_text), parse(&max_text)) {
                (Some(None), Some(None)) => return Some(None),
                (Some(a), Some(b)) => {
                    let min = a.unwrap_or(0);
                    let max = b.map_or(u64::MAX, |v| v.saturating_add(1));
                    // 寫反了（最小比最大大）：對調
                    let (min, max) = if max <= min { (max.saturating_sub(1), min.saturating_add(1)) } else { (min, max) };
                    return Some(Some(SizeRange { min, max }));
                }
                _ => dialog::error(
                    self.hwnd,
                    tr!("看不懂這個大小", "Can't read that size", "そのサイズを読み取れません"),
                    tr!("請寫成數字加單位，例如 500 KB、10 MB、1.5 GB；空著表示不限。", "Write a number and a unit, such as 500 KB, 10 MB or 1.5 GB; leave blank for no limit.", "500 KB、10 MB、1.5 GBのように数値と単位を入力してください。空欄の場合は制限なしになります。"),
                ),
            }
        }
    }

    /// 搜尋框的字改了：邊打邊篩選目前的清單（資料夾內容、最近使用的檔案），按 Enter 才搜尋子資料夾。
    /// 搜尋結果不即時篩選：改了字要按 Enter 重新搜尋。
    pub(in crate::win) fn live_filter(&mut self) {
        let id = self.active_tab_id();
        let Some(t) = self.tabs.get_mut(&id) else { return };
        // 搜尋結果不邊打邊篩；「本機」頁沒有清單可以篩（按 Enter 搜尋整台電腦）
        if (t.search_mode && !t.page_list() && t.recycle.is_none()) || (t.drives && !t.search_mode) {
            return;
        }
        // 條件還沒打完（例如「size:」）：先照前一個字篩選
        let Ok(live) = live_of(&t.query) else { return };
        if live.is_none() && t.live.is_none() {
            return;
        }
        t.live = live;
        self.show_filtered(id);
    }

    /// 邊打邊篩的條件改了：重新篩選清單，保留還看得到的選取
    fn show_filtered(&mut self, id: TabId) {
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let selected = side.map(|s| self.selected_paths(s)).unwrap_or_default();
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        tab.refilter();
        tab.resummarize();
        tab.view = ViewState::default();
        // 讀取中的分頁保留讀好後要選的項目
        if !tab.loading {
            tab.pending_select = selected;
        }
        self.hide_preview();
        if let Some(s) = side {
            self.refresh_list(s, true);
        }
        self.update_chrome();
    }

    /// 搜尋框的 ×、Esc：正在搜尋就取消；不然清掉搜尋，回到原本的資料夾（見 [`App::exit_search`]）
    pub(super) fn clear_or_cancel(&mut self) {
        let id = self.active_tab_id();
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        if tab.working() {
            tab.cancel.store(true, Ordering::Relaxed);
            tab.status = tr!("正在取消…", "Cancelling…", "キャンセル中…").into();
            self.update_chrome();
        } else {
            self.exit_search(id);
        }
    }

    /// 清掉搜尋框；這個分頁正在顯示搜尋結果（或「最近使用的檔案」）時回到原本的資料夾
    /// （沒有資料夾時回首頁），排序換回搜尋前的。篩選籤的條件留著，變回資料夾清單的篩選。
    pub(super) fn exit_search(&mut self, id: TabId) {
        let default_path = self.start_folder();
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        tab.query.clear();
        let filtering = tab.live.take().is_some();
        let showing = tab.search_mode;
        let path = if tab.drives {
            paths::DRIVES_PAGE.into()
        } else if tab.path.is_empty() {
            default_path
        } else {
            tab.path.clone()
        };
        if self.active_tab_id() == id {
            self.suppress_query_change = true;
            set_window_text(self.query, "");
            self.suppress_query_change = false;
        }
        if showing {
            crate::win::crashlog::crumb("搜尋：取消，回到資料夾");
            let select = self.bound_selection_paths(id);
            self.navigate(id, &path, NavKind::NoHistory, select);
        } else if filtering {
            self.show_filtered(id);
        }
        self.update_chrome();
    }

    /// 篩選籤列：類型篩選、日期與大小。
    pub(super) fn chip_action(&mut self, wparam: WPARAM) {
        let value = wparam >> 8;
        match wparam & 0xFF {
            chips::ACTION_FILTER => {
                let Some(c) = chips::category_from_index(value) else { return };
                let id = self.active_tab_id();
                let Some(tab) = self.tabs.get_mut(&id) else { return };
                if tab.filter != c {
                    tab.filter = c;
                    self.filters_changed(id);
                }
            }
            chips::ACTION_MENU => {
                if let Some(w) = chips::Which::from_index(value) {
                    self.condition_menu(w);
                }
            }
            chips::ACTION_CLEAR => {
                let id = self.active_tab_id();
                match chips::Which::from_index(value) {
                    Some(chips::Which::Date) => self.set_date_condition(id, None),
                    Some(chips::Which::Size) => self.set_size_condition(id, None),
                    Some(chips::Which::Status) => self.set_mark_condition(id, None),
                    None => {}
                }
            }
            _ => {}
        }
        self.update_chrome();
    }
}
