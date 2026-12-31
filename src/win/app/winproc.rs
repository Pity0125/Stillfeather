//! 主視窗的視窗程序：把 Windows 訊息分派給 `App` 的各個處理方法。

use super::*;
use crate::win::shellworker::{Done, WM_APP_SHELL_DONE};

pub(super) unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(a) = app_opt() else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    if a.hwnd != hwnd {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    // 右鍵選單中 Windows 項目的子選單（新增 ▸、傳送到 ▸）與自繪圖示
    if let Some(r) = crate::win::shellmenu::handle_menu_msg(msg, wparam, lparam) {
        return r;
    }
    // 檔案總管重新啟動了：重新登記到殼層視窗清單（見 shellwin.rs）
    if msg >= 0xC000 && msg == crate::win::shellwin::taskbar_created_msg() {
        crate::win::shellwin::on_taskbar_created();
    }
    if let Some(r) = a.caption_message(msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_SIZE => {
            a.close_crumb_menu();
            a.close_suggestions();
            a.backdrop_sizing(true);
            a.relayout();
            a.backdrop_resized();
            a.reposition_quicklook();
            return 0;
        }
        WM_MOVE => {
            a.close_crumb_menu();
            a.close_suggestions();
            a.reposition_quicklook();
            return 0;
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            mmi.ptMinTrackSize = POINT { x: a.s(960), y: a.s(600) };
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PARENTNOTIFY => {
            if loword(wparam) as u32 == WM_CREATE {
                a.backdrop_child_created(lparam);
            }
        }
        WM_PAINT => {
            a.paint();
            return 0;
        }
        WM_SETCURSOR => {
            if swallow_modal_click(hwnd, lparam) {
                return 1;
            }
            if wparam as HWND == hwnd {
                let mut p = cursor_pos();
                ScreenToClient(hwnd, &mut p);
                if a.drag.is_some() || a.splitter_at(p.x, p.y).is_some() {
                    SetCursor(load_cursor(IDC_SIZEWE));
                    return 1;
                }
                if [a.footer_link, a.whats_new_link, a.welcome_close].iter().flatten().any(|r| r.contains(p.x, p.y)) {
                    SetCursor(load_cursor(IDC_HAND));
                    return 1;
                }
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            if let Some(d) = a.splitter_at(x, y) {
                a.drag = Some(d);
                if d == Drag::Sidebar {
                    ShowWindow(a.sidebar_btn, SW_HIDE);
                }
                SetCapture(hwnd);
                return 0;
            }
            // 細線捲軸：按住拖曳、上方下方翻頁
            if a.bar_press(x, y) {
                if a.bar_dragging() {
                    SetCapture(hwnd);
                }
                return 0;
            }
            if a.picker_click(x, y) {
                return 0;
            }
            if a.footer_link.is_some_and(|r| r.contains(x, y)) {
                a.clear_filters();
                return 0;
            }
            if a.whats_new_link.is_some_and(|r| r.contains(x, y)) {
                a.open_whats_new();
                return 0;
            }
            if a.welcome_close.is_some_and(|r| r.contains(x, y)) {
                a.dismiss_welcome();
                return 0;
            }
            for i in 0..2 {
                if a.layout.panes[i].contains(x, y) {
                    a.activate(Side::from_index(i));
                }
            }
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            if a.bar_press(get_x_lparam(lparam), get_y_lparam(lparam)) {
                if a.bar_dragging() {
                    SetCapture(hwnd);
                }
                return 0;
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            if a.drag.is_some() {
                a.drag_to(x);
            } else if !a.bar_drag(x, y) {
                a.bar_pointer(Some(POINT { x, y }));
                track_mouse_leave(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            a.bar_pointer(None);
            return 0;
        }
        WM_LBUTTONUP => {
            if a.drag.is_some() {
                ReleaseCapture();
                a.end_drag();
            } else if a.bar_release() {
                ReleaseCapture();
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            a.end_drag();
            a.bar_release();
            return 0;
        }
        WM_COMMAND => {
            a.command(loword(wparam), hiword(wparam), lparam as HWND);
            return 0;
        }
        WM_NOTIFY => {
            let hdr = &*(lparam as *const NMHDR);
            if let Some(side) = a.side_of_list(hdr.hwndFrom) {
                return a.list_notify(side, hdr.code, lparam);
            }
            if hdr.hwndFrom == a.tree {
                return a.tree_notify(hdr.code, lparam);
            }
        }
        WM_CONTEXTMENU => {
            // 取消右鍵拖曳後的那次放開（鍵盤叫出的選單 lparam 為 -1，照常顯示）
            if lparam != -1 && std::mem::take(&mut a.swallow_context_menu) {
                return 0;
            }
            let src = wparam as HWND;
            let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
            if let Some(side) = a.side_of_list(src) {
                a.list_context_menu(side, pt, lparam == -1);
                return 0;
            }
            if src == a.tree {
                a.tree_context_menu(pt, lparam == -1);
                return 0;
            }
            if src == a.crumbs && lparam != -1 {
                a.crumb_context_menu(pt);
                return 0;
            }
            if src == a.back_btn || src == a.forward_btn {
                a.history_menu(src == a.back_btn);
                return 0;
            }
            // 預覽窗格：只有「…設定」。預覽窗格裡可能是別的執行緒的視窗送來的，不在它等待時開選單
            if lparam != -1 && (src == a.inspector.hwnd || IsChild(a.inspector.hwnd, src) != 0) {
                PostMessageW(hwnd, WM_APP_SETTINGS_MENU, settings_dialog::P_PREVIEW, lparam);
                return 0;
            }
            // 側欄卡片上樹狀圖以外的空白處：新增標籤
            if src == hwnd && lparam != -1 && !a.picker_mode() {
                let mut p = pt;
                ScreenToClient(hwnd, &mut p);
                if a.layout.sidebar.contains(p.x, p.y) {
                    a.section_menu(None, pt, a.layout.brand.contains(p.x, p.y));
                    return 0;
                }
            }
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let p = a.theme.pal;
            let is_status = lparam as HWND == a.pane_status[0] || lparam as HWND == a.pane_status[1];
            SetTextColor(hdc, if is_status { p.muted } else { p.ink });
            SetBkColor(hdc, p.surface);
            return a.theme.brushes.surface;
        }
        WM_TIMER => {
            if wparam == preview::TIMER_ID {
                preview::on_timer(&mut a.preview, hwnd);
            } else if wparam == TIMER_DRIVES {
                a.on_drive_timer();
            } else if wparam == crate::win::background::TIMER_RESIZED {
                a.on_backdrop_timer();
            } else if wparam == TIMER_SPACE {
                a.on_space_timer();
            } else if wparam == TIMER_SELECTION {
                a.on_selection_timer();
            } else if wparam == TIMER_LOCKED {
                KillTimer(hwnd, TIMER_LOCKED);
                a.remember_locked();
            } else if wparam == TIMER_WHATS_NEW {
                a.on_whats_new_timer();
            } else if wparam == TIMER_SCROLLBAR {
                a.on_scrollbar_timer();
            } else if wparam == TIMER_NOTES {
                a.notes_check_waiting();
            } else if wparam == TIMER_NETWORK {
                a.on_network_timer();
            } else if wparam == TIMER_FOOTER_HOT {
                KillTimer(hwnd, TIMER_FOOTER_HOT);
                a.invalidate_footer();
            } else if wparam == preview::HOLD_TIMER {
                // 預覽鍵已放開（放開的訊息可能被輸入法或其他視窗拿走）
                if preview::is_holding(&a.preview) && !preview::key_held(a.preview_vk) {
                    crate::win::crashlog::crumb("計時器：預覽鍵已放開");
                    a.hide_preview();
                }
            } else if wparam == crate::win::pane::HOVER_TIMER {
                a.on_hover_timer();
            } else if wparam == crate::win::pane::GATE_TIMER {
                a.on_gate_timer();
            } else if wparam == preview::SHOW_TIMER {
                preview::on_show_timer(&mut a.preview, hwnd);
            } else if wparam == TIMER_SEARCH {
                a.on_search_timer();
            } else if wparam == TIMER_SHELL_HOLD {
                a.release_shell_holds();
            } else if wparam == TIMER_SHELL_REFRESH {
                KillTimer(hwnd, TIMER_SHELL_REFRESH);
                a.refresh_after_shell();
            } else if wparam == crate::win::update::TIMER_CHECK {
                a.on_update_timer();
            } else if wparam == crate::win::update::TIMER_PROMPT {
                a.try_update_prompt();
            } else if wparam == crate::win::watch::TIMER_WATCH {
                a.on_watch_timer();
            } else if wparam == crate::win::picker::TIMER_HOST {
                a.picker_host_timer();
            } else if wparam == crate::win::thumbs::TIMER_REDRAW {
                a.thumbs.redraw_due(hwnd);
                a.redraw_thumbnails();
            } else if wparam == crate::win::fileicons::TIMER_REDRAW {
                a.file_icons.redraw_due(hwnd);
                a.redraw_file_icons();
            } else if wparam == crate::win::fileicons::TIMER_RETRY {
                a.file_icons.retry_due(hwnd);
                a.redraw_file_icons();
            } else if wparam == crate::win::media::TIMER_MERGE {
                a.merge_media();
            } else if wparam == crate::win::foldersize::TIMER_SCAN {
                a.scan_folder_sizes();
            } else if wparam == crate::win::foldersize::TIMER_MERGE {
                a.merge_folder_sizes();
            }
            return 0;
        }
        crate::win::shellwin::WM_SHELL_SELECT => {
            let sel = Box::from_raw(lparam as *mut crate::win::shellwin::Select);
            a.shell_select(sel.path, sel.replace);
            return 0;
        }
        crate::win::shellwin::WM_SHELL_FRONT => {
            if !bring_to_front(hwnd) {
                crate::win::shellwin::log("無法把視窗拉到前面（Windows 不允許）");
            }
            return 0;
        }
        crate::win::thumbs::WM_APP_THUMB => {
            let done = Box::from_raw(lparam as *mut crate::win::thumbs::Done);
            a.thumbs.on_result(hwnd, *done);
            return 0;
        }
        crate::win::media::WM_APP_MEDIA => {
            if let Some(done) = crate::win::media::take_done(lparam) {
                a.media_props.on_result(hwnd, *done);
            }
            return 0;
        }
        crate::win::fileicons::WM_APP_FILE_ICON => {
            let done = Box::from_raw(lparam as *mut crate::win::fileicons::Done);
            a.file_icons.on_result(hwnd, *done, &mut a.icons);
            return 0;
        }
        crate::win::watch::WM_APP_WATCH => {
            a.on_watch_message(wparam, lparam);
            return 0;
        }
        WM_APP_WORKER => {
            let msg = Box::from_raw(lparam as *mut WorkerMsg);
            match *msg {
                WorkerMsg::Dir { tab, generation, path, kind, result, gone_to } => a.on_dir(tab, generation, path, kind, result, gone_to),
                WorkerMsg::NotFolder { tab, generation, path, kind } => a.on_not_folder(tab, generation, path, kind),
                WorkerMsg::AutoDir { tab, generation, path, result, gone_to } => a.on_auto_dir(tab, generation, path, result, gone_to),
                WorkerMsg::SearchBatch { tab, generation, entries, scanned, skipped } => a.on_search_batch(tab, generation, entries, scanned, skipped),
                WorkerMsg::Recent { tab, generation, entries } => a.on_recent(tab, generation, entries),
                WorkerMsg::Projects { tab, generation, found } => a.on_projects(tab, generation, found),
                WorkerMsg::Recycle { tab, generation, entries, items, truncated } => a.on_recycle(tab, generation, entries, items, truncated),
                WorkerMsg::RecycleAuto { tab, generation, entries, items, truncated } => a.on_auto_bin(tab, generation, entries, items, truncated),
                WorkerMsg::FolderSize(done) => a.on_folder_size(done),
                WorkerMsg::DriveSpace { root, space, label } => a.on_drive_space(root, space, label),
                WorkerMsg::DriveSpaceDone { remote } => a.on_drive_space_done(remote),
                WorkerMsg::Backdrop(loaded) => a.on_backdrop(loaded),
                WorkerMsg::SearchDone { tab, generation, result } => a.on_search_done(tab, generation, result),
                WorkerMsg::Tree { item, token, result } => a.on_tree_children(item, token, result),
                WorkerMsg::TreeArrows { show_hidden, found } => a.on_tree_arrows(show_hidden, found),
                WorkerMsg::CrumbMenu { token, result } => crumbmenu::on_loaded(&mut a.crumb_menu, token, result, &a.theme, a.icons.icon_px),
                WorkerMsg::Preview { generation, path, result } => {
                    crate::win::crashlog::crumb("主視窗：收到預覽結果");
                    // 右側窗格在等的交給窗格，其他的是快速預覽
                    let mut result = Some(result);
                    if !a.inspector.on_loaded(generation, &path, &mut result) {
                        if let Some(result) = result {
                            preview::on_result(&mut a.preview, generation, &path, result)
                        }
                    }
                }
                WorkerMsg::FileOp(report) => a.on_file_op(report),
                WorkerMsg::Restored(report) => a.on_restored(report),
                WorkerMsg::Purged(report) => a.on_purged(report),
                WorkerMsg::Emptied(hr) => a.on_emptied(hr),
                WorkerMsg::Devices(devices) => a.on_devices(devices),
                WorkerMsg::NetPlaces(places) => a.on_net_places(places),
                WorkerMsg::DeviceCopied { result, pick } => a.on_device_copied(result, pick),
                WorkerMsg::Detached(id, generation, result) => a.finish_detach(id, generation, result),
                WorkerMsg::Update(event) => a.on_update_event(event),
            }
            return 0;
        }
        WM_APP_OPEN => {
            let paths = Box::from_raw(lparam as *mut Vec<String>);
            a.open_paths(*paths, false, false);
            return 0;
        }
        WM_APP_FEEDBACK => {
            if let Some(result) = crate::win::settings_dialog::take_feedback_result() {
                a.set_footer(match result {
                    Ok(()) => tr!("意見回報已送出，謝謝你的回報！", "Your feedback was sent. Thanks!", "フィードバックを送信しました。ありがとうございます！").to_string(),
                    Err(e) => trf!("{e} 內容還留在 設定 › 意見回報，可以再送一次或改到 GitHub 回報。", "{e} It's still in Settings › Feedback, so you can send it again or report it on GitHub.", "{e} 内容は「設定 › フィードバック」に残っているので、もう一度送信するか、GitHubで報告できます。"),
                });
            }
            return 0;
        }
        WM_APP_SETTINGS_MENU => {
            a.settings_menu(wparam, POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) });
            return 0;
        }
        WM_APP_MERGE => {
            a.receive_merged_tabs();
            return 0;
        }
        tabs::WM_APP_TAB_PEER => {
            tabs::peer_hover((wparam != 0).then(|| POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }));
            return 0;
        }
        WM_APP_TREE_RESET => {
            a.reset_tree_node(lparam as HTREEITEM);
            return 0;
        }
        WM_APP_BLANK_UP => {
            if a.active_tab_id() == wparam as u64 {
                a.go_up();
            }
            return 0;
        }
        WM_APP_SELECTION => {
            a.on_selection_message(wparam);
            return 0;
        }
        WM_APP_SEARCH => {
            a.sync_search();
            show(a.clear_btn, a.clear_shown());
            return 0;
        }
        WM_APP_RENAME => {
            let data = Box::from_raw(lparam as *mut (TabId, String, String));
            a.finish_rename(data.0, &data.1, &data.2);
            return 0;
        }
        WM_APP_FOLDER_NAME => {
            a.folder_name_ready(*Box::from_raw(lparam as *mut FolderName));
            return 0;
        }
        WM_APP_TRACKED => {
            a.statuses_tracked(*Box::from_raw(lparam as *mut Vec<crate::win::filekey::Found>));
            return 0;
        }
        WM_APP_PIN_GROUP => {
            a.prompt_pin_group();
            return 0;
        }
        WM_APP_SUGGEST => {
            a.suggestion_clicked(wparam);
            return 0;
        }
        WM_APP_RENAME_NEXT => {
            // 沒有改名稱時清單不一定送完成通知：在這裡接著改下一個
            if let Some(next) = a.rename_next.take() {
                a.edit_row(wparam as TabId, &next, None);
            }
            return 0;
        }
        WM_APP_BEGIN_RENAME => {
            let item = Box::from_raw(lparam as *mut NewItem);
            a.begin_rename_new(*item);
            return 0;
        }
        WM_APP_SHELL_DONE => {
            let done = Box::from_raw(lparam as *mut Done);
            a.shell_command_done(done.token, done.error);
            return 0;
        }
        tabs::WM_APP_TAB => {
            a.tab_action(wparam, lparam);
            return 0;
        }
        chips::WM_APP_CHIP => {
            a.chip_action(wparam);
            return 0;
        }
        crate::win::drives::WM_APP_DRIVES => {
            a.drive_action(wparam, lparam);
            return 0;
        }
        crumbs::WM_APP_CRUMB => {
            a.crumb_action(wparam, lparam != 0);
            return 0;
        }
        crumbs::WM_APP_CRUMB_MENU => {
            a.crumb_menu_action(wparam, lparam != 0);
            return 0;
        }
        WM_COPYDATA => {
            // 另一個 Stillfeather 視窗把分頁拖過來（見 detach.rs）
            if let Some(transfer) = detach::Transfer::from_copydata(lparam) {
                return a.accept_merge(transfer) as LRESULT;
            }
            return match instance::decode_copydata(lparam) {
                Some(paths) => {
                    let p = Box::into_raw(Box::new(paths));
                    if PostMessageW(hwnd, WM_APP_OPEN, 0, p as LPARAM) == 0 {
                        drop(Box::from_raw(p));
                        0
                    } else {
                        1
                    }
                }
                None => 0,
            };
        }
        // 剪貼簿的內容換了（任何程式複製、剪下）：「貼上」跟著能不能按
        0x031D /* WM_CLIPBOARDUPDATE */ => {
            a.read_cut_files();
            a.update_action_states();
            return 0;
        }
        WM_DEVICECHANGE => {
            if matches!(wparam, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE | 7) {
                a.schedule_drive_check();
            }
            return 1;
        }
        // 殼層的磁碟通知（插拔隨身碟、放入或退出光碟）
        crate::win::watch::WM_APP_DRIVE_EVENT => {
            crate::win::watch::ack_drive_event(wparam, lparam);
            a.schedule_drive_check();
            return 0;
        }
        WM_SYSCOMMAND => {
            // Alt＋字母（或單按 Alt、F10）在沒有選單列的視窗會發出提示音；只保留 Alt+空白鍵的系統選單。
            if wparam & 0xFFF0 == SC_KEYMENU && lparam != b' ' as LPARAM {
                return 0;
            }
        }
        crate::win::scrollbar::WM_APP_HBAR => {
            a.relayout();
            return 0;
        }
        WM_SETTINGCHANGE => {
            anim::refresh_settings();
            a.sync_backdrop();
            a.bar_settings();
            if lparam != 0 && from_wide_ptr(lparam as *const u16) == "ImmersiveColorSet" {
                a.system_theme_changed();
            }
        }
        WM_THEMECHANGED => {
            a.system_theme_changed();
        }
        WM_DPICHANGED => {
            let r = *(lparam as *const RECT);
            a.on_dpi_changed(loword(wparam) as u32, &r);
            return 0;
        }
        WM_ACTIVATE => {
            if loword(wparam) == 0 {
                a.close_crumb_menu();
                a.close_suggestions();
                a.hide_preview();
                let f = GetFocus();
                if f != 0 && IsChild(hwnd, f) != 0 {
                    a.last_focus = f;
                }
            } else if hiword(wparam) == 0 {
                a.reload_shared_preferences();
                // 另一個視窗寫的備註
                a.notes_reload();
                // 切回視窗：磁碟可能插拔過、空間可能被別的程式改了（網路磁碟的剩餘空間最多每 30 秒讀一次）
                if !a.refresh_drives() {
                    a.refresh_drive_space(false);
                }
                a.scan_devices();
                a.bins_catch_up();
                a.restore_focus();
                return 0;
            }
        }
        WM_SETFOCUS => {
            a.restore_focus();
            return 0;
        }
        WM_CLOSE => {
            crate::win::crashlog::crumb("主視窗：WM_CLOSE");
            if a.op_busy {
                dialog::info(hwnd, tr!("檔案作業還在進行", "A file operation is still running", "ファイル操作がまだ実行中です"), tr!("請等它完成，或在 Windows 的進度視窗按取消後再關閉 Stillfeather。", "Wait for it to finish, or click Cancel in the Windows progress window, then close Stillfeather.", "完了するのを待つか、Windowsの進行状況ウィンドウで「キャンセル」をクリックしてから、Stillfeatherを閉じてください。"));
                return 0;
            }
            if a.picker_mode() {
                a.picker_finish(feather_core::picker::EXIT_CANCEL);
                return 0;
            }
            // 其他程式的右鍵命令還在跑（例如它自己的壓縮視窗）：關掉會一起中斷
            if a.shell_command_running() && !dialog::confirm(hwnd, dialog::Icon::Warning, tr!("其他程式的命令還在執行", "A command from another app is still running", "別のアプリからのコマンドがまだ実行中です"), tr!("現在關閉 Stillfeather 可能會中斷它。", "Closing Stillfeather now may interrupt it.", "今Stillfeatherを閉じると、処理が中断される場合があります。"), tr!("仍要關閉", "Close anyway", "それでも閉じる")) {
                return 0;
            }
            a.hide_preview();
            a.save_placement();
            // 「還原上次的分頁」：記下現在的分頁。獨立視窗只有在它是最後一個 Stillfeather 視窗時才記
            // （還有別的視窗開著時關掉它，就是不要這些分頁了，只留鎖定的；登出、關機時另外在 WM_ENDSESSION 記）
            a.save_session(a.detached && other_windows_open(hwnd));
            DestroyWindow(hwnd);
            return 0;
        }
        WM_ENDSESSION => {
            // Windows 登出、關機或重新啟動：不會收到 WM_CLOSE，在這裡記下分頁
            if wparam != 0 {
                a.save_placement();
                a.save_session(false);
            }
            return 0;
        }
        WM_DESTROY => {
            crate::win::crashlog::crumb("主視窗：WM_DESTROY");
            RemoveClipboardFormatListener(hwnd);
            a.stop_drive_events();
            // 預覽元件的視窗在別的執行緒上：趁主視窗還在時收掉
            a.inspector.shutdown();
            crate::win::shellwin::stop();
            a.stop_watching();
            a.cancel_folder_size();
            a.sizes_off();
            for h in [a.lists[0], a.lists[1], a.tree, a.crumbs, a.strips[0], a.strips[1]] {
                dragdrop::revoke(h);
            }
            for t in a.tabs.values() {
                t.cancel.store(true, Ordering::Relaxed);
            }
            if a.brand_icon != 0 {
                DestroyIcon(a.brand_icon);
                a.brand_icon = 0;
            }
            if a.wordmark.0 != 0 {
                DestroyIcon(a.wordmark.0);
                a.wordmark.0 = 0;
            }
            // 選擇器：結束代碼告訴取代元件是確定、取消還是改用 Windows 的視窗
            PostQuitMessage(a.picker.as_ref().map_or(0, |p| p.exit_code));
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
