//! 設定與系統的變更：設定視窗、套用設定、顯示隱藏的項目、語言改了要不要重新開啟、預設檔案總管、
//! DPI 與系統深淺色改變，以及殼層命令（右鍵選單）完成後的重新整理。

use super::*;
use crate::win::{shellmenu, shellworker};

impl App {
    pub(in crate::win) fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        // 整體設定：記到設定檔（不分資料夾）
        let mut new = self.settings.clone();
        new.show_hidden = self.show_hidden;
        match write_settings(&new) {
            Ok(()) => self.settings = new,
            Err(e) => {
                self.settings.show_hidden = self.show_hidden;
                self.set_footer(trf!("隱藏項目已切換，但無法儲存設定：{e}", "Hidden items were toggled, but the settings couldn't be saved: {e}", "隠し項目の表示を切り替えましたが、設定を保存できませんでした: {e}"));
            }
        }
        let visible: Vec<TabId> = self.ws.visible_sides().iter().filter_map(|s| self.ws.current(*s)).collect();
        for (id, t) in self.tabs.iter_mut() {
            if !visible.contains(id) && !t.path.is_empty() {
                t.stale = true;
            }
        }
        for id in visible {
            if self.tabs.get(&id).is_some_and(|t| !t.search_mode) {
                self.refresh_tab(id);
            }
        }
        self.build_tree();
        self.update_chrome();
    }

    pub(super) fn reload_shared_preferences(&mut self) {
        if self.picker_mode() { return }
        let (settings, error) = load_settings();
        if error.is_none() && LAST_SETTINGS.lock().unwrap().as_ref() != Some(&settings) {
            *LAST_SETTINGS.lock().unwrap() = Some(settings.clone());
            self.show_hidden = settings.show_hidden;
            self.apply_settings(settings);
        }
        // 別的視窗換了背景圖（設定值一樣）
        self.sync_backdrop();
        // 自訂圖示也是：圖片換了，側欄、分頁與「本機」頁重畫
        if crate::win::customicons::refresh() {
            unsafe {
                RedrawWindow(self.hwnd, std::ptr::null(), 0, RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
        }
        let (views, error) = load_folder_views();
        if error.is_none() && LAST_VIEWS.lock().unwrap().as_ref() != Some(&views) {
            *LAST_VIEWS.lock().unwrap() = Some(views.clone());
            self.views = views;
            self.apply_view();
        }
    }

    /// 各處右鍵選單最下面的「…設定」：按了直接打開設定的那個分類
    pub(in crate::win) fn settings_menu(&mut self, page: usize, pt: POINT) {
        if self.picker_mode() {
            return;
        }
        if let Some(cmd) = popup_menu(self.hwnd, &[(id::SETTINGS_PAGE + page as u16, settings_dialog::link_text(page), true)], pt) {
            self.open_settings((cmd - id::SETTINGS_PAGE) as usize);
        }
    }

    pub(in crate::win) fn open_settings(&mut self, page: usize) {
        self.hide_preview();
        let current = self.settings.clone();
        let exe = current_exe_path();
        // 「攔截 Win+E」與「其他程式開啟或儲存檔案時也用 Stillfeather」顯示使用者的選擇（沒選過時：攔截 Win+E 開啟、開檔視窗關閉）
        let was = settings_dialog::Integration {
            default_fm: exe.as_deref().is_some_and(shellreg::is_default_file_manager),
            win_e: shellreg::win_e_choice(),
            picker: shellreg::picker_choice(),
            in_use: shellreg::in_use_choice(),
        };
        let result = settings_dialog::show(self.hwnd, &current, was, page);
        // 設定視窗裡點選時已經先套用到主視窗看效果（preview_settings）：原本的設定在這裡
        let original = self.settings_backup.take();
        // 還沒存檔的背景圖不再用，下面套用設定時換上存著的那一張
        self.draft_backdrop(None);
        // 自訂圖示的草稿也是
        crate::win::customicons::set_draft(Default::default());
        if let Some(settings_dialog::Outcome::Import(package)) = result {
            // 先改回預覽前的樣子，再整個換成匯入的
            if let Some(o) = original {
                self.apply_settings(o);
            }
            if current != self.settings {
                self.show_error(tr!("設定已在其他視窗變更，請重新開啟設定。", "Settings changed in another window. Reopen Settings to edit the latest values.", "設定が別のウィンドウで変更されました。最新の設定を編集するには、設定を開き直してください。"));
            } else {
                self.import_settings(*package);
            }
        } else if let Some(settings_dialog::Outcome::Saved(new, want, picture, icons)) = result {
            let new = *new;
            let lang = new.language.resolve(system_ui_langid());
            if current != *original.as_ref().unwrap_or(&self.settings) {
                if let Some(o) = original {
                    self.apply_settings(o);
                }
                self.show_error(tr!("設定已在其他視窗變更，請重新開啟設定。", "Settings changed in another window. Reopen Settings to edit the latest values.", "設定が別のウィンドウで変更されました。最新の設定を編集するには、設定を開き直してください。"));
                return;
            }
            let saved = match write_settings(&new) {
                Ok(()) => {
                    if let Err(e) = picture.apply() {
                        self.show_error(&trf!("無法儲存背景圖：{e}", "Couldn't save the background picture: {e}", "背景画像を保存できませんでした: {e}"));
                    }
                    if let Err(e) = crate::win::customicons::save(&icons) {
                        self.show_error(&trf!("無法儲存自訂圖示：{e}", "Couldn't save the custom icons: {e}", "カスタムアイコンを保存できませんでした: {e}"));
                    }
                    // 預覽時已經是這個樣子：照樣套用一次（側欄圖示的檔案剛寫好，要重讀）
                    self.apply_settings(new);
                    true
                }
                Err(e) => {
                    if let Some(o) = original {
                        self.apply_settings(o);
                    }
                    self.show_error(&trf!("設定未儲存，保留先前設定：{e}", "Settings weren't saved; the previous settings are kept: {e}", "設定は保存されませんでした。以前の設定が保持されます: {e}"));
                    false
                }
            };
            if want.win_e != was.win_e {
                let _ = shellreg::set_win_e_choice(want.win_e);
            }
            if want.in_use != was.in_use {
                let _ = shellreg::set_in_use_choice(want.in_use);
            }
            if want.default_fm != was.default_fm {
                self.set_default_file_manager(want.default_fm);
            } else if want.win_e != was.win_e && want.default_fm {
                self.set_footer(if want.win_e { tr!("Win+E 會開 Stillfeather（在背景攔截按鍵）", "Win+E opens Stillfeather (the key is intercepted in the background)", "Win+EでStillfeatherを開く（キーはバックグラウンドで捕捉されます）").into() } else { tr!("已停止攔截 Win+E", "Stopped intercepting Win+E", "Win+Eの横取りを停止しました").into() });
            }
            if want.default_fm != was.default_fm || want.win_e != was.win_e || want.in_use != was.in_use {
                // 依「設為預設檔案總管」「攔截 Win+E」「檔案使用中」啟動或停止背景程序（已經在執行時請它重新看要開哪些功能）
                crate::win::wine::maintain();
            }
            if want.picker != was.picker {
                self.set_picker_enabled(want.picker);
            }
            // 換了語言：重新開啟才套用（畫面上的文字都是建立時就決定的）
            if saved && lang != feather_core::i18n::lang() {
                self.offer_language_restart(lang);
            }
        } else if let Some(o) = original {
            // 取消：預覽過的設定改回原本的樣子
            self.apply_settings(o);
        }
        // 在設定裡按「檢查更新」找到新版本：現在提醒
        self.after_settings_closed();
    }

    /// 其他程式的「在資料夾中顯示」要選取 `path`（見 shellwin.rs）：作用中的分頁就是它所在的資料夾時在這個分頁選取
    /// （清單上已經有它就直接選取；剛下載好、清單還沒更新到時重新讀取資料夾再選取），否則照一般的開啟要求
    /// （開它所在的資料夾並選取）。`replace`：取消其他的選取。視窗拉到前面。
    pub(in crate::win) fn shell_select(&mut self, path: String, replace: bool) {
        let side = self.active_side();
        let id = self.active_tab_id();
        let Some(folder) = paths::parent(&path) else { return };
        let here = self.tabs.get(&id).is_some_and(|t| !t.search_mode && paths::same_path(&folder, &t.path));
        if !here {
            crate::win::shellwin::log(&format!("選取 {path}：不在作用中的資料夾，照一般的開啟要求"));
            self.open_paths(vec![path], false, false);
            return;
        }
        if !bring_to_front(self.hwnd) {
            crate::win::shellwin::log("無法把視窗拉到前面（Windows 不允許）");
        }
        let Some(t) = self.tabs.get(&id) else { return };
        // 同一次要求選取好幾個時會連續呼叫：讀取中就接在還沒套用的選取後面
        let mut selected = if replace {
            Vec::new()
        } else if t.loading {
            t.pending_select.clone()
        } else {
            self.selected_paths(side)
        };
        if !selected.iter().any(|p| paths::same_path(p, &path)) {
            selected.push(path.clone());
        }
        self.reveal_path(id, &path);
        let Some(t) = self.tabs.get(&id) else { return };
        let shown = !t.loading && (0..t.row_count()).any(|i| t.row(i).is_some_and(|e| paths::same_path(&e.full_path(), &path)));
        crate::win::shellwin::log(&format!("選取 {path}（{}）", if shown { "清單上已經有" } else { "重新讀取資料夾再選取" }));
        if shown {
            if let Some(t) = self.tabs.get_mut(&id) {
                t.pending_select = selected;
            }
            self.refresh_list(side, true);
        } else {
            let folder = self.tabs[&id].path.clone();
            self.navigate(id, &folder, NavKind::NoHistory, selected);
        }
        self.focus_list(side);
    }

    /// 問要不要現在重新開啟，套用新的語言。問題用新的語言寫（使用者剛選了它）。
    pub(in crate::win) fn offer_language_restart(&mut self, lang: feather_core::i18n::Lang) {
        let old = feather_core::i18n::lang();
        feather_core::i18n::set_language(lang);
        let body = if self.settings.startup == Startup::Restore {
            tr!("新的語言會在重新開啟 Stillfeather 後套用。分頁會照現在的樣子開回來。", "The new language applies after Stillfeather restarts. Your tabs will be reopened as they are now.", "新しい言語は、Stillfeatherの再起動後に適用されます。タブは現在の状態のまま再度開かれます。")
        } else {
            tr!("新的語言會在重新開啟 Stillfeather 後套用。", "The new language applies after Stillfeather restarts.", "新しい言語は、Stillfeatherの再起動後に適用されます。")
        };
        let choice = dialog::Spec::new(Icon::Question, tr!("要現在重新開啟嗎？", "Restart now?", "今すぐ再起動しますか？"))
            .body(body)
            .buttons(vec![dialog::Button::primary(1, tr!("立即重新開啟", "Restart now", "今すぐ再起動")), dialog::Button::normal(0, tr!("稍後", "Later", "後で"))], 0)
            .show(self.hwnd);
        feather_core::i18n::set_language(old);
        if choice == 1 {
            self.restart();
        } else {
            self.set_footer(tr!("新的語言會在下次開啟 Stillfeather 時套用", "The new language applies the next time Stillfeather starts", "新しい言語は、次回Stillfeatherを起動したときに適用されます").into());
        }
    }

    /// 重新開啟 Stillfeather：先啟動新的一份（等這一份結束才接手，見 win::entry 的 --wait-pid），再關閉這個視窗。
    /// 關閉時照常記下分頁，新的一份照「起始畫面」的設定開分頁。
    pub(super) fn restart(&mut self) {
        let Some(exe) = current_exe_path() else { return };
        let arg = format!("{}{}", crate::win::WAIT_PID_ARG, unsafe { GetCurrentProcessId() });
        match std::process::Command::new(&exe).arg(arg).spawn() {
            Ok(_) => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            Err(e) => self.show_error(&trf!("無法重新開啟 Stillfeather：{e}", "Couldn't restart Stillfeather: {e}", "Stillfeatherを再起動できませんでした：{e}")),
        }
    }

    /// 現在跳出更新提醒會不會打斷使用者：Stillfeather 要在前景，而且沒有對話方塊或選單開著、
    /// 沒有在拖曳、重新命名或輸入路徑
    pub(in crate::win) fn ready_for_prompt(&self) -> bool {
        let front = unsafe { GetForegroundWindow() == self.hwnd };
        front && !crate::win::update::ui_busy() && self.idle_for_prompt()
    }

    /// 可以跳出視窗，但不要求主視窗在最前面、也不等使用者停手（`ui_busy` 看的是整台電腦的鍵盤滑鼠，
    /// 滑鼠一直在動就會一直等）：沒有跳出其他視窗、沒有開著選單、沒有在改名或拖曳
    pub(in crate::win) fn idle_for_prompt(&self) -> bool {
        let enabled = unsafe { IsWindowEnabled(self.hwnd) != 0 };
        enabled
            && self.renaming.is_none()
            && self.drag.is_none()
            && !self.address_editing
            && !crate::win::update::gui_busy()
    }

    /// 設為／取消預設檔案總管（Win+E 與開啟資料夾）。只改目前使用者的登錄，不需要系統管理員權限。
    pub(super) fn set_default_file_manager(&mut self, on: bool) {
        // 先記下選擇：之後啟動時照這個選擇處理（沒選過時預設開啟）
        let _ = shellreg::set_default_fm_choice(on);
        let result = if on {
            match current_exe_path() {
                Some(exe) => shellreg::set_default_file_manager(&exe),
                None => Err(tr!("找不到 Stillfeather 程式的位置。", "Can't find where the Stillfeather program is.", "Stillfeatherプログラムの場所が見つかりません。").into()),
            }
        } else {
            shellreg::restore_default_file_manager()
        };
        crate::win::shellwin::refresh();
        match result {
            Ok(()) if on => self.set_footer(tr!("已設為預設檔案總管：Win+E 與開啟資料夾都會使用 Stillfeather", "Set as the default file manager: Win+E and opening folders both use Stillfeather", "既定のファイルマネージャーに設定しました：Win+Eとフォルダーを開く操作のどちらもStillfeatherを使用します").into()),
            Ok(()) => self.set_footer(tr!("已改回 Windows 檔案總管", "Switched back to File Explorer", "エクスプローラーに戻しました").into()),
            Err(e) => self.show_error(&trf!("無法變更預設檔案總管：{e}", "Couldn't change the default file manager: {e}", "既定のファイルマネージャーを変更できませんでした：{e}")),
        }
    }

    /// 設定視窗裡點選了會改變外觀的設定（主題、深淺色、文字大小、自訂顏色、側欄、清單…）：先套用到主視窗
    /// 看效果，還沒寫進設定檔。第一次預覽時記下原本的設定，按「取消」或關掉設定時由 open_settings 改回去，
    /// 按「儲存」時才寫入。`logo`：設定裡選的側欄圖片（還沒存檔，不能從檔案讀）。
    pub(in crate::win) fn preview_settings(&mut self, new: Settings, logo: Option<feather_core::brand::Logo>) {
        if self.settings_backup.is_none() {
            self.settings_backup = Some(self.settings.clone());
        }
        self.apply_settings(new);
        self.logo = logo;
        self.logo_gen = self.logo_gen.wrapping_add(1);
        // 側欄標頭的高度看圖片的比例：換成預覽的圖片後重排一次（apply_settings 排的是存著的那張）
        if self.settings.show_brand {
            self.relayout();
        }
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    pub(in crate::win) fn apply_settings(&mut self, new: Settings) {
        let _fade = self.crossfade(vec![client_rect(self.hwnd)], anim::THEME_MS);
        let icons_changed = new.compact_rows != self.settings.compact_rows || new.tree_icon_size != self.settings.tree_icon_size;
        // 收合、展開側欄或收合時的圖示大小換了：側欄重建
        let rail_changed = new.sidebar_collapsed != self.settings.sidebar_collapsed
            || (new.sidebar_collapsed && new.rail_icon_size != self.settings.rail_icon_size);
        let favorites_changed = new.favorites != self.settings.favorites || new.bookmark_groups != self.settings.bookmark_groups || new.sidebar_order != self.settings.sidebar_order
            || new.collapsed_sections != self.settings.collapsed_sections || new.drives_collapsed != self.settings.drives_collapsed;
        let toolbar_changed = new.toolbar_collapsed != self.settings.toolbar_collapsed;
        let downloaded_changed = new.preview_downloaded != self.settings.preview_downloaded;
        self.keymap = keymap::Keymap::with_overrides(&new.shortcuts).0;
        let text_changed = new.text_size != self.settings.text_size;
        self.settings = new;
        self.sync_update_channel();
        // 右鍵選單每次打開時才照這個大小建立字型
        self.theme.menu_size = self.settings.menu_size;
        // 圖示樣式換了：側欄、分頁、「本機」頁重畫（下面的 apply_theme_to_controls 與重畫清單會一起做）
        self.theme.windows_icons = self.settings.windows_icons;
        self.theme.custom_icons = self.settings.custom_icons;
        crate::win::customicons::refresh();
        // 側欄的圖示：設定裡可能換了圖片（檔案換了，設定值不一定變），一律重讀、重建
        self.logo = load_logo(&self.settings);
        self.logo_gen = self.logo_gen.wrapping_add(1);
        self.sync_shortcut_tips(TTM_UPDATETIPTEXTW);
        let surface = self.theme.pal.surface;
        self.theme.set_palette(&self.settings);
        // 底色換了：預覽窗格的影像是疊在底色上的，重新載入（下面 update_chrome 會叫它跟上）
        if self.theme.pal.surface != surface || downloaded_changed {
            self.inspector.reload();
        }
        if text_changed {
            // 字型換了：清單、樹狀圖換新字型，列高跟著文字重算（重建影像清單）
            self.theme.set_text_size(self.settings.text_size);
            self.apply_fonts();
        }
        if icons_changed || text_changed {
            self.rebuild_icons();
        }
        // 工具列圖示的大小：下面 relayout 依設定（放不下時縮小一點）換工具列按鈕的圖示字型、把按鈕放大
        self.apply_theme_to_controls();
        if rail_changed {
            self.apply_rail_mode();
        } else if favorites_changed {
            self.build_tree();
        }
        if toolbar_changed {
            self.sync_toolbar_button();
        }
        self.relayout();
        for side in [Side::Left, Side::Right] {
            self.sync_view(side);
            invalidate(self.lists[side.index()]);
        }
        // 預覽的總開關或預覽方式可能換了：關掉時收起懸停預覽（右鍵開的置中預覽留著），名稱提示跟著開關
        if !self.settings.preview && preview::mode(&self.preview) == Some(preview::Mode::Hover) {
            self.hide_preview();
        }
        self.cancel_hover();
        self.sync_label_tips();
        self.sizes_option_applied();
        self.sync_backdrop();
        self.update_chrome();
    }

    fn rebuild_icons(&mut self) {
        let mut old = std::mem::replace(&mut self.icons, Icons::new(self.theme.dpi, self.settings.compact_rows, self.theme.fonts.body_height, self.settings.tree_icon_size));
        for list in self.lists {
            send(list, LVM_SETIMAGELIST, LVSIL_SMALL, self.icons.list);
        }
        send(self.tree, TVM_SETIMAGELIST, TVSIL_NORMAL, self.icons.tree);
        // 大圖示清單也跟著新的 DPI 重建；清單改用新的之後才銷毀舊的
        self.apply_view();
        old.destroy();
        self.build_tree();
    }

    pub(super) fn on_dpi_changed(&mut self, dpi: u32, suggested: &RECT) {
        self.theme.set_dpi(dpi);
        self.apply_fonts();
        self.rebuild_icons();
        self.inspector.reload();
        unsafe {
            SetWindowPos(self.hwnd, 0, suggested.left, suggested.top, suggested.width(), suggested.height(), SWP_NOZORDER | SWP_NOACTIVATE | if self.own_caption() { SWP_FRAMECHANGED } else { 0 });
        }
        self.relayout();
        self.apply_theme_to_controls();
        self.sync_inspector();
    }

    pub(super) fn system_theme_changed(&mut self) {
        if self.settings.theme_mode == feather_core::settings::ThemeMode::System {
            let _fade = self.crossfade(vec![client_rect(self.hwnd)], anim::THEME_MS);
            self.sync_shortcut_tips(TTM_UPDATETIPTEXTW);
        self.theme.set_palette(&self.settings);
            self.inspector.reload();
            self.apply_theme_to_controls();
            self.update_chrome();
        }
    }

    /// 在背景執行緒執行 Windows 右鍵選單的命令（見 shellworker.rs），做完由 [`App::shell_command_done`] 收尾。
    /// `targets`：命令可能改到的項目；`folder`：目前資料夾
    pub(in crate::win) fn run_shell_command(&mut self, menu: &shellworker::Menu, cmd: u32, targets: Vec<String>, folder: &str, pt: POINT) {
        // 命令可能改名、搬移或刪除：先停下資料夾大小的計算，做完（或太久沒做完）再繼續
        let changed = (!targets.is_empty()).then(|| {
            self.sizes_hold(&targets);
            changed_folders(targets.iter().map(String::as_str).chain([folder].into_iter().filter(|f| !f.is_empty())))
        });
        self.shell_token += 1;
        let token = self.shell_token;
        self.shell_running.push((token, changed));
        unsafe {
            SetTimer(self.hwnd, TIMER_SHELL_HOLD, SHELL_HOLD_MS, std::ptr::null());
        }
        if !menu.invoke(self.hwnd, cmd, folder, pt, token) {
            self.shell_command_done(token, None);
        }
    }

    /// 背景的 Windows 命令做完了
    pub(super) fn shell_command_done(&mut self, token: u64, error: Option<u32>) {
        if let Some(i) = self.shell_running.iter().position(|r| r.0 == token) {
            if let (_, Some(changed)) = self.shell_running.remove(i) {
                self.sizes_release(&changed);
            }
        }
        if let Some(hr) = error {
            self.show_error(&shellmenu::invoke_error(hr));
        }
        self.after_shell_command();
    }

    /// 命令太久沒回報（外掛卡住，或開著自己的對話方塊）：不讓資料夾大小的計算一直停著
    pub(super) fn release_shell_holds(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_SHELL_HOLD);
        }
        let held: Vec<_> = self.shell_running.iter_mut().filter_map(|r| r.1.take()).collect();
        for changed in held {
            self.sizes_release(&changed);
        }
    }

    /// 還有其他程式的右鍵命令在背景執行緒上跑
    pub(super) fn shell_command_running(&self) -> bool {
        !self.shell_running.is_empty()
    }

    /// 執行了 Windows 右鍵選單的命令（新增、建立捷徑、解壓縮…）：檔案可能有變動，馬上重新整理一次，
    /// 稍後再整理一次給在背景完成的命令。
    pub(in crate::win) fn after_shell_command(&mut self) {
        self.refresh_after_shell();
        unsafe {
            SetTimer(self.hwnd, TIMER_SHELL_REFRESH, 1200, std::ptr::null());
        }
    }

    pub(super) fn refresh_after_shell(&mut self) {
        for side in [Side::Left, Side::Right] {
            if side == Side::Right && !self.ws.dual {
                continue;
            }
            let Some(id) = self.bound[side.index()] else { continue };
            // 正在改名（例如「新增 ▸」剛建立的項目）：重新讀取會把編輯框收掉，自動重新整理會在改完後補上
            if send(self.lists[side.index()], LVM_GETEDITCONTROL, 0, 0) != 0 {
                continue;
            }
            if self.tabs.get(&id).is_some_and(|t| !t.search_mode && !t.loading && !t.path.is_empty()) {
                self.refresh_tab(id);
            }
        }
    }
}
