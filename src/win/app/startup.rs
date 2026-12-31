//! 啟動：建立主視窗、還原上次的位置與分頁、訊息迴圈，以及顯示視窗之後才做的登錄維護與清理。

use super::*;

/// 建立主視窗並執行訊息迴圈。`pick` 有值時是選擇器模式（見 picker.rs）：精簡的介面、蓋在要求的程式上，
/// 回傳值是交給取代元件的結束代碼。
pub(in crate::win) fn run(paths_in: Vec<String>, pick: Option<crate::win::picker::Picker>) -> i32 {
    run_window(paths_in, pick, None)
}

pub(super) fn run_window(paths_in: Vec<String>, pick: Option<crate::win::picker::Picker>, incoming: Option<detach::Transfer>) -> i32 {
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    // 選擇器用不同的視窗類別：單一實例與安裝程式找主視窗時不會找到它
    let class_name = if pick.is_some() { format!("{}.Picker", instance::main_class()) } else if incoming.is_some() { format!("{}.Detached", instance::main_class()) } else { instance::main_class() };
    let class = wide(&class_name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: main_proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icons::app_icon(unsafe { GetSystemMetrics(SM_CXICON) }),
        hCursor: load_cursor(IDC_ARROW),
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: icons::app_icon(unsafe { GetSystemMetrics(SM_CXSMICON) }),
    };
    unsafe {
        RegisterClassExW(&wc);
    }
    controls::register(hinst);
    anim::register(hinst);
    dialog::register(hinst);
    crate::win::help::register(hinst);
    tabs::register(hinst);
    chips::register(hinst);
    crumbs::register(hinst);
    crumbmenu::register(hinst);
    crate::win::drives::register(hinst);
    preview::register(hinst);
    crate::win::inspector::register(hinst);
    crate::win::previewhandler::register(hinst);
    settings_dialog::register(hinst);
    crate::win::batchrename::register(hinst);
    crate::win::foldernames::register(hinst);
    crate::win::colorpick::register(hinst);
    crate::win::iconpick::register(hinst);
    crate::win::iconpalette::register(hinst);

    // 設定檔原本在不在：分得出全新安裝和從 0.1.8 以前更新上來（見 whatsnew.rs）
    let had_settings = settings_path().is_ok_and(|p| std::path::Path::new(&p).is_file());
    let (mut settings, settings_error) = load_settings();
    // 第一次開啟（或從還沒有預設釘選的版本更新上來）：使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive 加進常用位置，
    // 之後和自己釘選的一樣可以拖曳排序、移到其他標籤、取消釘選。設定檔讀不懂時不動它
    if settings_error.is_none() && !settings.default_pins && pick.is_none() {
        let mut seeded = settings.clone();
        seeded.favorites = feather_core::sidebar::seed_pins(&settings.favorites, &crate::win::tree::default_pin_paths(), feather_core::settings::MAX_FAVORITES);
        seeded.default_pins = true;
        if write_settings(&seeded).is_ok() {
            settings = seeded;
        }
    }
    // iCloud 雲碟和 OneDrive 一樣自動出現在常用位置；之後才裝的也會加一次，取消釘選就不再加回來
    if settings_error.is_none() && !settings.icloud_pinned && pick.is_none() {
        if let Some(icloud) = crate::win::tree::icloud_dir() {
            let onedrive = crate::win::fs::known_folder(&crate::win::fs::FOLDERID_SKYDRIVE);
            let mut pinned = settings.clone();
            pinned.favorites = feather_core::sidebar::add_pin(&settings.favorites, icloud, onedrive.as_deref(), feather_core::settings::MAX_FAVORITES);
            // 常用位置滿了就下次再試
            pinned.icloud_pinned = pinned.favorites.iter().any(|f| feather_core::paths::eq_ignore_case(f, icloud));
            if pinned.icloud_pinned && write_settings(&pinned).is_ok() {
                settings = pinned;
            }
        }
    }
    let dpi = unsafe { GetDpiForSystem() };
    let keymap = keymap::Keymap::with_overrides(&settings.shortcuts).0;
    let theme = Theme::new(&settings, dpi);
    theme::apply_app_mode(theme.pal.dark);

    // 選擇器：蓋在要求的程式的視窗上（它的視窗是擁有者），置中在那個視窗上
    let owner = pick.as_ref().map(|p| p.req.owner).filter(|o| *o != 0 && unsafe { IsWindow(*o) } != 0).unwrap_or(0);
    // 上次關閉時的大小、位置與是否最大化（選擇器不沿用）
    let remembered = if pick.is_none() { load_placement() } else { None };
    let maximized = incoming.is_none() && remembered.is_some_and(|p| p.maximized);
    // 視窗大小：沿用上次的；沒有記錄時 1280×800（選擇器 1100×720，依 DPI 縮放），不超過游標（或擁有者）所在螢幕的工作區。
    let (x, y, w, h) = unsafe {
        let mut or = RECT::default();
        let anchor = if let Some(t) = &incoming { POINT { x: t.x, y: t.y } } else if owner != 0 && GetWindowRect(owner, &mut or) != 0 { POINT { x: or.left + or.width() / 2, y: or.top + or.height() / 2 } } else { cursor_pos() };
        let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let work = mi.rcWork;
        let (base_w, base_h) = if pick.is_some() { (1100, 720) } else { (1280, 800) };
        let w = scale(base_w, dpi).min(work.width() - 40).max(400);
        let h = scale(base_h, dpi).min(work.height() - 40).max(300);
        // 拖出去的分頁放在放開的位置，大小照上次的
        let (w, h) = remembered.map_or((w, h), |p| p.size_in(area(work)));
        let w = w.min((work.right - work.left).max(400));
        let h = h.min((work.bottom - work.top).max(300));
        let x = (if incoming.is_some() { anchor.x } else { anchor.x - w / 2 }).clamp(work.left, (work.right - w).max(work.left));
        let y = (if incoming.is_some() { anchor.y } else { anchor.y - h / 2 }).clamp(work.top, (work.bottom - h).max(work.top));
        // 上次的位置還在某個螢幕上（標題列抓得到）才放回那裡
        let restored = remembered.filter(|_| incoming.is_none()).and_then(|p| {
            let title = RECT { left: p.x, top: p.y, right: p.x.saturating_add(p.width), bottom: p.y.saturating_add(placement::TITLE_HEIGHT) };
            let mon = MonitorFromRect(&title, MONITOR_DEFAULTTONULL);
            (mon != 0).then(|| p.fit(area(monitor_info(mon).rcWork))).flatten()
        });
        restored.unwrap_or((x, y, w, h))
    };
    let title = wide(&pick.as_ref().map(|p| p.req.window_title()).unwrap_or_else(|| "Stillfeather".into()));
    // 選擇器像對話方塊：沒有最小化（擁有者在它關閉前不能操作）
    let style = if pick.is_some() { (WS_OVERLAPPEDWINDOW & !WS_MINIMIZEBOX) | WS_CLIPCHILDREN } else { WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN };
    let hwnd = unsafe { CreateWindowExW(WS_EX_CONTROLPARENT, class.as_ptr(), title.as_ptr(), style, x, y, w, h, owner, 0, hinst, std::ptr::null()) };
    if hwnd == 0 {
        message_box(0, &trf!("無法建立主視窗：{}", "Couldn't create the main window: {}", "メインウィンドウを作成できませんでした：{}", last_error_text()), MB_OK | MB_ICONERROR);
        return 1;
    }
    MAIN.store(hwnd, Ordering::Release);
    let real_dpi = unsafe { GetDpiForWindow(hwnd) };
    let mut theme = theme;
    if real_dpi != dpi && real_dpi != 0 {
        theme.set_dpi(real_dpi);
    }
    theme::style_caption(hwnd, &theme.pal, theme.pal.background);
    // 依視窗所在螢幕的縮放比例設定清晰的圖示（類別圖示是以系統 DPI 建立的）
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, icons::app_icon(scale(32, theme.dpi)) as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icons::app_icon(scale(16, theme.dpi)) as LPARAM);
    }

    let (ws, first) = Workspace::new();
    let mut tabs_map = HashMap::new();
    tabs_map.insert(first, Tab::new());
    let icons = Icons::new(theme.dpi, settings.compact_rows, theme.fonts.body_height, settings.tree_icon_size);
    // 程式要求一律顯示隱藏的項目（FOS_FORCESHOWHIDDEN）
    let show_hidden = settings.show_hidden || pick.as_ref().is_some_and(|p| p.req.show_hidden);
    let default_view = settings.view_mode;
    let (views, views_error) = load_folder_views();
    let (note_store, notes_error) = notes::NoteStore::load();
    *LAST_SETTINGS.lock().unwrap() = Some(settings.clone());
    // 自訂的側欄圖示（設定選了才讀）
    let logo = load_logo(&settings);
    *LAST_VIEWS.lock().unwrap() = Some(views.clone());
    let boxed = Box::new(App {
        hwnd,
        theme,
        settings,
        ws,
        tabs: tabs_map,
        bound: [None, None],
        lists: [0, 0],
        drive_views: [0, 0],
        network_step: 0,
        pane_status: [0, 0],
        strips: [0, 0],
        crumbs: 0,
        chips: 0,
        tree: 0,
        address: 0,
        query: 0,
        sidebar_btn: 0,
        status_view_btns: [0; 8],
        back_btn: 0,
        rail_font: (0, 0),
        rail_tip: 0,
        forward_btn: 0,
        up_btn: 0,
        refresh_btn: 0,
        clear_btn: 0,
        scope_btn: 0,
        search_global: false,
        search_cue: String::new(),
        scope_hidden: false,
        search_btn: 0,
        top_buttons: Vec::new(),
        action_buttons: Vec::new(),
        empty_btn: 0,
        toolbar_btn: 0,
        bin_toolbar: Default::default(),
        toolbar_cover: Default::default(),
        dual_btn: 0,
        sort_btn: 0,
        view_btn: 0,
        help_btn: 0,
        help_top: 0,
        brand_icon: 0,
        brand_icon_key: (0, 0, 0),
        logo,
        logo_gen: 0,
        settings_backup: None,
        wordmark: (0, 0, 0),
        wordmark_key: (0, 0, 0),
        tooltip: 0,
        loc_tip: 0,
        loc_tip_at: None,
        list_hot: [None; 2],
        folded_focus: [None; 2],
        list_keys: [false; 2],
        empty_clear: [None; 2],
        icons,
        nodes: HashMap::new(),
        node_token: 0,
        show_hidden,
        views,
        note_store,
        tile_notes: Default::default(),
        tile_status: Default::default(),
        view: [default_view; 2],
        op_busy: false,
        footer: tr!("就緒", "Ready", "準備完了").into(),
        footer_sticky: false,
        footer_hot_until: 0.0,
        footer_info: FooterInfo::default(),
        footer_prev: FooterInfo::default(),
        footer_link: None,
        whats_new: None,
        whats_new_link: None,
        whats_new_popup: None,
        welcome: false,
        welcome_close: None,
        folder_size_job: None,
        folder_size_touched: false,
        sizes: Default::default(),
        drive_space: HashMap::new(),
        drive_labels: HashMap::new(),
        space_reads: Default::default(),
        layout: Layout::default(),
        drag: None,
        preview: preview::State::new(),
        inspector: crate::win::inspector::Inspector::new(),
        pane_btn: 0,
        crumb_menu: crumbmenu::State::new(0),
        updates: crate::win::update::Ui::load(),
        hover: Default::default(),
        suppress_query_change: false,
        preview_down_at: 0,
        preview_vk: VK_SPACE,
        space_tap: Default::default(),
        suggest: None,
        quick_go: None,
        updating_list: false,
        bars: crate::win::scrollbar::Bars::new(),
        selection_dirty: [false, false],
        selection_flushed: 0.0,
        builtin_marquee: [false, false],
        blank_click: None,
        last_focus: 0,
        address_editing: false,
        typeahead: TypeAhead::default(),
        list_fx: [RowFx::default(), RowFx::default()],
        list_top: [-1, -1],
        icon_cell: [(0, 0); 2],
        list_wash: [0; 2],
        tree_fx: RowFx::default(),
        tree_top: 0,
        tree_indent_extra: 0,
        tree_fonts: (0, [0; 2]),
        tree_leaves: Default::default(),
        sidebar_key: None,
        tree_keyboard: false,
        tree_auto: false,
        footer_fx: Tween::new(1.0),
        footer_changed: 0.0,
        drop_row: None,
        marquee: None,
        drop_pane: None,
        drop_pin: false,
        swallow_context_menu: false,
        pending_pins: Vec::new(),
        pending_deletes: Vec::new(),
        pending_tree_delete: None,
        section_drag: None,
        pin_drag: None,
        pin_group_request: None,
        history: feather_core::undo::History::default(),
        op_pending: None,
        undo_select: Vec::new(),
        renaming: None,
        rename_next: None,
        shell_running: Vec::new(),
        shell_token: 0,
        rename_rejected: None,
        naming: None,
        rename_enter: false,
        rename_shown: String::new(),
        paste_cut: None,
        paste_guard: Vec::new(),
        cut_paths: HashSet::new(),
        after_delete: None,
        op_sources: Vec::new(),
        op_dest: None,
        closed_tabs: Vec::new(),
        detached: incoming.is_some(),
        detaching: Vec::new(),
        incoming_tabs: Vec::new(),
        merges: Vec::new(),
        search_fx: Tween::new(0.0),
        search_open: Tween::new(0.0),
        watch: Default::default(),
        drive_events: 0,
        drive_checks: 0,
        devices: Vec::new(),
        net_places: Vec::new(),
        tree_drives: Vec::new(),
        device_scan: false,
        device_rescan: false,
        thumbs: Default::default(),
        file_icons: Default::default(),
        media_props: Default::default(),
        picker: pick,
        keymap,
        backdrop: Default::default(),
        caption: Default::default(),
    });
    APP.store(Box::into_raw(boxed), Ordering::Release);
    let a = app();
    // 背景圖先在背景讀，和建立介面同時進行
    a.start_backdrop(maximized);
    a.create_children();
    a.create_picker_controls();
    dragdrop::register(a.lists[0], dragdrop::DropWindow::List(Side::Left));
    dragdrop::register(a.lists[1], dragdrop::DropWindow::List(Side::Right));
    dragdrop::register(a.tree, dragdrop::DropWindow::Tree);
    dragdrop::register(a.crumbs, dragdrop::DropWindow::Crumbs);
    dragdrop::register(a.strips[0], dragdrop::DropWindow::Tabs(Side::Left));
    dragdrop::register(a.strips[1], dragdrop::DropWindow::Tabs(Side::Right));
    // 剪貼簿換了內容時收到 WM_CLIPBOARDUPDATE：「貼上」跟著能不能按（不必自己輪詢）
    unsafe {
        AddClipboardFormatListener(a.hwnd);
    }
    // 開啟前就剪下的檔案（例如在檔案總管裡）
    a.read_cut_files();
    // 插拔隨身碟時更新側欄的磁碟
    a.drive_events = crate::win::watch::register_drive_events(a.hwnd);
    // 手機等裝置在背景找；順便清掉幾天前從手機複製來開啟的暫存檔
    a.scan_devices();
    std::thread::spawn(crate::win::device::clean_temp);
    a.apply_view();
    a.sync_label_tips();
    a.apply_theme_to_controls();
    a.build_tree();
    a.relayout();
    a.bind(Side::Left);
    // 起始畫面的分頁（上次的分頁或指定的資料夾；選擇器與獨立視窗不開）：在顯示視窗之前，畫面一出現就是最後的樣子
    let restored = !a.detached && !a.picker_mode() && a.open_startup_tabs();
    a.update_chrome();
    // 先藏著，畫好才亮出來：視窗一出現時還沒畫的子視窗是白的
    cloak(hwnd, true);
    unsafe {
        ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED as i32 } else { SW_SHOWNORMAL });
    }
    app().tree_from_top();
    reveal(hwnd);
    let a = app();
    a.focus_list(Side::Left);
    if a.picker_mode() {
        // 選擇器：不開指定的路徑、不檢查更新；從程式指定（或上次用）的資料夾開始
        let _ = (settings_error, views_error, notes_error);
        a.picker_start();
    } else if let Some(transfer) = incoming {
        a.receive_tab(transfer);
    } else {
        a.open_paths(paths_in, true, restored);
        a.remember_locked_later();
        // 上次之後在別的程式改名、搬走的：背景用識別碼找回來
        a.track_all_statuses();
        let settings_ok = settings_error.is_none();
        if let Some(e) = settings_error.or(views_error).or(notes_error) {
            a.set_footer(e);
        }
        if settings_ok {
            a.check_whats_new(had_settings);
            // 全新安裝：狀態列上方一張可以關掉的「三個小技巧」卡片（不是好幾步的導覽，見 paint_welcome）
            if a.settings.welcome_tips {
                a.welcome = true;
                a.relayout();
            }
        }
        a.schedule_update_check();
        // 「設為預設檔案總管」（預設開啟）：沒選過時設為預設
        maintain_default_file_manager();
        // 「在資料夾中顯示」（瀏覽器的下載等）找得到這個視窗並選取檔案（見 shellwin.rs）；
        // 是不是預設檔案總管會影響要不要登記，所以放在上一行之後
        crate::win::shellwin::start(a.hwnd);
        // 「攔截 Win+E」（預設開啟）：新版 Windows 11 的 Win+E 不看登錄，在背景攔截按鍵改開 Stillfeather
        crate::win::wine::maintain();
        // 「其他程式開啟或儲存檔案時也用 Stillfeather」（預設關閉）：依使用者的選擇登記或取消，並更新登記的取代元件
        crate::win::picker::maintain();
        // 舊版的資料夾（%LOCALAPPDATA%\FeatherFiles）：設定已經搬走、取代元件也換到新資料夾之後刪掉
        crate::win::rescue::remove_old_data_dir();
        // 更新時還在執行而改名讓位的舊 exe（見 install::old_exe_name）：結束後就刪得掉
        std::thread::spawn(remove_old_exes);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if pretranslate(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    msg.wParam as i32
}

/// 啟動時藏著的主視窗全部畫好，亮出來。有背景圖時先等它套上（換標題列、子視窗變半透明都會閃），已經讀好的資料夾也一起
/// 放進來。最多等 `REVEAL_MS`：讀得慢時先用純色，之後再換上。在這裡等而不用計時器：後面的步驟可能卡住
/// （例如開檔視窗要開離線的網路位置），視窗不能一直看不到
fn reveal(hwnd: HWND) {
    if app().backdrop.loading() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(REVEAL_MS);
        loop {
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, hwnd, WM_APP_WORKER, WM_APP_WORKER, 1 /* PM_REMOVE */) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            // 處理訊息時改了狀態：重新拿
            if !app().backdrop.loading() || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    unsafe {
        RedrawWindow(hwnd, std::ptr::null(), 0, RDW_UPDATENOW | RDW_ALLCHILDREN);
        // 等畫好的內容真的交給 DWM
        DwmFlush();
    }
    cloak(hwnd, false);
    crate::win::crashlog::crumb_value("效能：主視窗顯示（啟動後毫秒）", crate::win::since_start_ms());
}

/// 刪掉 exe 旁邊改名讓位的舊 exe（還在執行的刪不掉，下次啟動再試）
pub(super) fn remove_old_exes() {
    let Some(dir) = current_exe_path().and_then(|p| paths::parent(&p)) else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        if feather_core::install::is_old_exe_name(&e.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// 主程式啟動時依使用者對「設為預設檔案總管」的選擇處理（沒選過時預設開啟，見 install::default_fm_on_start）。
/// 失敗時不記下選擇，下次啟動再試。
pub(super) fn maintain_default_file_manager() {
    let registered = shellreg::default_fm_program().map(|p| std::path::Path::new(&p).is_file());
    match install::default_fm_on_start(shellreg::default_fm_choice().as_deref(), registered) {
        install::DefaultFmStart::Keep => {}
        install::DefaultFmStart::Remember => {
            let _ = shellreg::set_default_fm_choice(true);
        }
        install::DefaultFmStart::Take => {
            if current_exe_path().is_some_and(|exe| shellreg::set_default_file_manager(&exe).is_ok()) {
                let _ = shellreg::set_default_fm_choice(true);
            }
        }
    }
    // 0.2.1 之前設的預設檔案總管沒有接手 explore 動詞（GitHub Desktop 等 Electron 程式開資料夾用它，原本會開 Windows 檔案總管），
    // 或只接手了 Directory、Drive 底下的（Electron 指定類別 folder，只看 Folder 底下的，見 install::explore_keys）：
    // 補上，用登記的那一份（不搶另一份的）
    if shellreg::default_fm_choice().as_deref() != Some("0") && !shellreg::explore_registered() {
        if let Some(program) = shellreg::default_fm_program().filter(|p| std::path::Path::new(p).is_file()) {
            let done = shellreg::set_default_file_manager(&program).is_ok() && shellreg::explore_registered();
            crate::win::crashlog::crumb(if done { "預設檔案總管：補上 explore 動詞" } else { "預設檔案總管：沒能補上 explore 動詞" });
        }
    }
}
