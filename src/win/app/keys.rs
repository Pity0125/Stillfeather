//! 鍵盤：主視窗的按鍵處理。快速鍵查 `feather_core::keymap` 的表（說明的快速鍵一覽也從那張表產生）；
//! 快速預覽的鍵（表裡的 `Cmd::Preview`）要分按住和輕點，雙擊空白鍵要看兩次按下的間隔，都在這裡處理；
//! 不在表裡的是輸入框裡的 Enter／Esc、Tab 換焦點、清單的打字跳到項目，以及麵包屑選單、選擇器自己的按鍵。
//! 訊息迴圈在分派前先經過 `pretranslate`。

use super::*;

impl App {
    /// 在清單或樹狀圖打字：跳到名稱開頭相符的項目；找不到就安靜地不動。
    fn type_to_find(&mut self, target: HWND, c: char) {
        let now = anim::now();
        if c == ' ' && !self.typeahead.active(now) {
            return;
        }
        let query = self.typeahead.push(c, now);
        if let Some(side) = self.side_of_list(target) {
            self.list_type_ahead(side, &query);
        } else if target == self.tree {
            self.tree_type_ahead(&query);
        }
    }

    fn handle_key(&mut self, msg: &MSG) -> bool {
        let mut vk = msg.wParam as u32;
        let focus = unsafe { GetFocus() };
        if vk == VK_PROCESSKEY {
            // 中文輸入法（例如注音）開著時，按鍵先交給輸入法，這裡收到的是 VK_PROCESSKEY。
            // 子資料夾選單開著時打字是給選單的，不算在輸入框裡
            let in_text = focus != 0 && class_name(focus).eq_ignore_ascii_case("Edit") && !crumbmenu::is_open(&self.crumb_menu);
            if leave_to_ime(ime_composing(msg.hwnd), in_text) {
                return false;
            }
            vk = unsafe { ImmGetVirtualKey(msg.hwnd) };
        }
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        let alt = msg.message == WM_SYSKEYDOWN || key_down(VK_MENU);
        let in_edit = focus == self.address || focus == self.query;
        // 拖曳分頁中按 Esc：取消拖曳，分頁留在原位
        if vk == VK_ESCAPE && tabs::cancel_drag() {
            return true;
        }
        // 拖曳側欄的大標籤中按 Esc：取消，標籤留在原位
        if vk == VK_ESCAPE && self.cancel_section_drag() {
            return true;
        }
        // 在側欄拖曳資料夾中按 Esc：取消，什麼都不改
        if vk == VK_ESCAPE && self.cancel_pin_drag() {
            return true;
        }
        // 麵包屑的子資料夾選單開著：方向鍵、Enter、Esc 與打字交給選單，其他按鍵不作用在後面的清單上
        if crumbmenu::is_open(&self.crumb_menu) {
            match crumbmenu::key(&mut self.crumb_menu, vk, ctrl, alt) {
                crumbmenu::Key::Handled => return true,
                // 交給 TranslateMessage 變成 WM_CHAR（見 pretranslate）
                crumbmenu::Key::Char => return false,
                crumbmenu::Key::Close => {
                    self.close_crumb_menu();
                    return true;
                }
                crumbmenu::Key::Pick(path) => {
                    self.pick_crumb_menu(path);
                    return true;
                }
                crumbmenu::Key::Neighbor(delta) => {
                    // 左右鍵：換成左右相鄰那一段的選單（被收進「…」的段落沒有箭頭，就停在原處）
                    if let Some(j) = crumbmenu::segment(&self.crumb_menu).and_then(|i| i.checked_add_signed(delta)) {
                        if crumbs::arrow_rect(self.crumbs, j).is_some() {
                            self.crumb_menu_action(j, false);
                        }
                    }
                    return true;
                }
                crumbmenu::Key::Pass => self.close_crumb_menu(),
            }
        }
        // 選擇器：檔名欄的 Enter／Esc，以及分頁、雙欄、設定這些不存在的快捷鍵
        if let Some(handled) = self.picker_key(vk, ctrl, shift, alt, focus) {
            return handled;
        }
        // 改名中按 Tab（Shift+Tab 上一個）：存起來接著改下一個，同檔案總管
        if matches!(vk, VK_TAB | VK_RETURN) && !ctrl && !alt && focus != 0 {
            let editing = [Side::Left, Side::Right].into_iter().find(|s| send(self.lists[s.index()], LVM_GETEDITCONTROL, 0, 0) == focus);
            if let Some(side) = editing {
                if vk == VK_TAB {
                    self.rename_step(side, shift);
                    return true;
                }
                self.rename_enter = true; // Enter 本身照舊交給編輯框
            }
        }
        // 剛新增、名稱還沒改的項目按 Ctrl+Z：關掉改名框並刪掉它（打了字的照舊是復原打字）
        if vk == u32::from(b'Z') && ctrl && !shift && !alt && focus != 0 && self.undo_new_while_naming(focus) {
            return true;
        }
        if !in_edit && focus != 0 && class_name(focus).eq_ignore_ascii_case("Edit") {
            return false; // 清單的就地重新命名
        }
        let modifier = matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
        // 按住不放的自動重複
        let repeat = msg.lParam & (1 << 30) != 0;
        // 雙擊空白鍵（快速鍵表裡連按兩下的命令；預設沒有，使用者可以自己設）。第一下照常處理（例如開預覽），第二下才執行
        if vk == VK_SPACE && !ctrl && !shift && !alt && !repeat {
            if let Some(cmd) = self.double_space_command(focus) {
                if self.space_tap.second(msg.time, unsafe { GetDoubleClickTime() }) {
                    self.close_space_gate();
                    self.cancel_hover();
                    self.hide_preview();
                    self.run_key_command(cmd, focus);
                    return true;
                }
                // 第一下是拿來關掉開著的預覽：不算連按的開頭（關掉又馬上重開才不會跳到上一層）
                if preview::mode(&self.preview) == Some(preview::Mode::Pinned) && self.is_preview_key(vk, false, false, false) {
                    self.space_tap.reset();
                } else {
                    self.space_tap.start(msg.time);
                }
            }
        } else if !modifier && !repeat {
            self.space_tap.reset();
        }
        // 快速預覽的鍵（預設空白鍵，可以在設定 › 快速鍵改）；在路徑框、搜尋框裡是打字
        let preview_key = !in_edit && self.is_preview_key(vk, ctrl, shift, alt);
        // 空白鍵在清單裡正在打字找檔案時是名稱的一部分
        let typing_space = vk == VK_SPACE && !ctrl && !alt && self.side_of_list(focus).is_some() && self.typeahead.active(anim::now());
        // 記下按下的時間（放開時分辨輕點，見 preview_tapped）
        if preview_key && !repeat {
            self.preview_down_at = msg.time;
            self.preview_vk = vk;
        }
        // 其他按鍵（Shift／Ctrl／Alt／Windows 鍵除外）關掉懸停的預覽，滑鼠移到別的項目前不再出現
        if !preview_key && !modifier {
            let hovering = preview::mode(&self.preview) == Some(preview::Mode::Hover);
            self.cancel_hover();
            if hovering && vk == VK_ESCAPE {
                return true;
            }
        }
        // 「按鍵預覽」：按住預覽鍵時滑鼠停在哪個項目就預覽哪個，放開就關閉（不看選取）。
        // 置中的預覽（右鍵選單開啟）開著時照舊由下面處理。
        if self.settings.preview
            && self.settings.space_preview
            && preview_key
            && !typing_space
            && !preview::mode(&self.preview).is_some_and(|m| m != preview::Mode::Hover)
            && self.space_gate_applies(focus)
        {
            if !repeat && !self.space_gate_open() {
                self.open_space_gate();
            }
            return true;
        }
        // 快速預覽開著時 Esc 先關閉預覽
        if vk == VK_ESCAPE && preview::is_open(&self.preview) {
            self.hide_preview();
            return true;
        }
        // 選擇器：Esc 取消（在路徑或搜尋輸入框裡時，照常先離開輸入框、取消搜尋）
        if vk == VK_ESCAPE && !in_edit && self.picker_mode() {
            self.picker_finish(feather_core::picker::EXIT_CANCEL);
            return true;
        }
        // 開最近搜尋選單時貼給自己的 ↓：選單開著時由選單收走，沒開成時到這裡收掉
        if vk == VK_DOWN && msg.lParam == search::RECENT_KEY_MARK {
            return true;
        }
        // 搜尋框按 ↓（或 Alt+↓）：最近搜尋
        if focus == self.query && vk == VK_DOWN && !ctrl && !shift {
            self.recent_search_menu();
            return true;
        }
        // 路徑列的建議清單開著時：↑↓ 選、Tab 補上、Enter 前往、Esc 收起
        if focus == self.address && self.suggest_key(vk, ctrl, shift, alt) {
            return true;
        }
        // 清單上的預覽鍵：按住預覽、放開關閉。按住時的自動重複一律略過，否則預覽會一直開關閃爍。
        // 關閉快速預覽時不開預覽（右鍵開的預覽開著時照樣用預覽鍵關閉）。
        if let Some(side) = self.side_of_list(focus).filter(|_| preview_key && !typing_space) {
            if self.settings.preview || preview::is_open(&self.preview) {
                if !repeat {
                    crate::win::crashlog::crumb("按鍵：預覽鍵按下");
                    match preview::mode(&self.preview) {
                        // 懸停中：放大懸停的項目，放開就關閉
                        Some(preview::Mode::Hover) => self.enlarge_hover_preview(),
                        // 從選單開啟、維持開著的預覽：預覽鍵關閉
                        Some(_) => self.hide_preview(),
                        None => {
                            self.cancel_hover();
                            self.open_quicklook(side, true);
                        }
                    }
                }
                return true;
            }
        }
        // 快速鍵表（feather_core::keymap）：分頁、雙欄、檢視、導覽、剪貼簿、刪除等。說明的快速鍵一覽也從同一張表產生。
        // 快速預覽在上面處理過了（預覽關閉、正在打字時交給清單自己）
        if let Some(cmd) = self.keymap.lookup(vk, ctrl, shift, alt, in_edit, self.side_of_list(focus).is_some()).filter(|c| *c != keymap::Cmd::Preview) {
            self.run_key_command(cmd, focus);
            return true;
        }
        if vk == VK_TAB && !ctrl && !alt {
            let next = unsafe { GetNextDlgTabItem(self.hwnd, focus, shift as BOOL) };
            if next != 0 {
                unsafe {
                    SetFocus(next);
                }
            }
            return true;
        }
        if in_edit {
            match vk {
                VK_RETURN => {
                    if focus == self.address {
                        let text = window_text(self.address);
                        // Shift+Enter：只開所在資料夾並選取，不執行（貼上 exe 路徑只是想找到它）
                        if shift {
                            self.address_reveal(&text);
                        } else {
                            self.address_enter(&text);
                        }
                        self.end_address_edit();
                        self.focus_list(self.active_side());
                    } else {
                        self.start_search();
                    }
                    return true;
                }
                VK_ESCAPE => {
                    if focus == self.address {
                        let path = self.active_tab().map(|t| t.path.clone()).unwrap_or_default();
                        set_window_text(self.address, &paths::friendly(&path));
                        self.end_address_edit();
                    } else if self.active_tab().is_some_and(|t| t.working()) {
                        self.clear_or_cancel();
                        return true;
                    } else if self.active_tab().is_some_and(|t| t.search_mode || !t.query.is_empty()) {
                        // 搜尋框裡按 Esc：取消搜尋，回到原本的資料夾，搜尋收回成按鈕
                        let id = self.active_tab_id();
                        self.exit_search(id);
                        self.focus_list(self.active_side());
                        self.sync_search();
                        return true;
                    }
                    self.focus_list(self.active_side());
                    return true;
                }
                _ => return false,
            }
        }
        if focus == self.tree && vk == VK_RETURN {
            self.tree_navigate_selected();
            return true;
        }
        false
    }

    /// 這組按鍵是不是快速預覽的鍵（快速鍵表的 `Cmd::Preview`）
    fn is_preview_key(&self, vk: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
        self.keymap.combos(keymap::Cmd::Preview).iter().any(|c| !c.double && c.key == vk && c.ctrl == ctrl && c.shift == shift && c.alt == alt)
    }

    /// 在這裡連按兩下空白鍵會執行哪個命令：只在瀏覽時（清單、側欄、「本機」頁、主視窗），不在輸入框或按鈕上
    fn double_space_command(&self, focus: HWND) -> Option<keymap::Cmd> {
        let in_list = self.side_of_list(focus).is_some();
        if !(in_list || focus == self.tree || focus == 0 || focus == self.hwnd || self.drive_views.contains(&focus)) {
            return None;
        }
        // 正在打字找檔案：空白是名稱的一部分
        if in_list && self.typeahead.active(anim::now()) {
            return None;
        }
        self.keymap.lookup_double(VK_SPACE, false, in_list)
    }

    /// 執行快速鍵表裡的命令（見 handle_key）。`focus` 是按鍵時有焦點的視窗。
    fn run_key_command(&mut self, cmd: keymap::Cmd, focus: HWND) {
        use keymap::Cmd;
        let side = self.side_of_list(focus).unwrap_or(self.active_side());
        // 焦點在側欄、磁碟卡片：複製、剪下、複製路徑針對那個資料夾或磁碟（與右鍵選單相同），而不是清單裡剛好選著的項目
        let pointed = if focus == self.tree { self.tree_caret_path() } else { self.focused_drive(focus) };
        if (focus == self.tree || pointed.is_some()) && matches!(cmd, Cmd::Copy | Cmd::Cut | Cmd::CopyPath) {
            if let Some(path) = pointed {
                match cmd {
                    Cmd::CopyPath => match crate::win::clipboard::set_text(self.hwnd, &paths::friendly(&path)) {
                        Err(e) => self.show_error(&e),
                        Ok(()) => self.set_footer(tr!("已複製路徑", "Path copied", "パスをコピーしました").into()),
                    },
                    // 「網路」和網路上的電腦、裝置不是檔案
                    _ if paths::is_virtual_list(&path) || paths::is_network_device(&path) => self.set_footer(tr!("網路上的電腦和裝置不能剪下、複製或刪除", "Computers and devices on your network can't be cut, copied or deleted", "ネットワーク上のコンピューターとデバイスは、切り取り、コピー、削除ができません").into()),
                    Cmd::Cut if paths::parent(&path).is_none() => self.set_footer(tr!("磁碟根目錄不能剪下", "A drive's root folder can't be cut", "ドライブのルートフォルダーは切り取れません").into()),
                    Cmd::Cut if focus != self.tree && self.is_net_place(&path) => self.set_footer(tr!("網路位置不能剪下", "A network location can't be cut", "ネットワークの場所は切り取れません").into()),
                    _ => self.clipboard_paths(vec![path], cmd == Cmd::Cut),
                }
            }
            return;
        }
        match cmd {
            Cmd::NewTab => self.new_tab_active(),
            Cmd::CloseTab => self.close_current_tab(),
            Cmd::NextTab => self.switch_tab(1),
            Cmd::PrevTab => self.switch_tab(-1),
            Cmd::GoToTab(n) => self.go_to_tab(n),
            Cmd::MoveTabLeft | Cmd::MoveTabRight => {
                let side = self.active_side();
                let index = self.ws.group(side).selected;
                self.move_tab(side, index, if cmd == Cmd::MoveTabLeft { -1 } else { 1 });
            }
            Cmd::ReopenTab => self.reopen_closed_tab(),
            Cmd::ToggleDual => self.toggle_dual(),
            Cmd::PreviewPane => self.toggle_preview_pane(),
            Cmd::ToggleToolbar => self.toggle_toolbar(),
            // 按住和輕點在 handle_key 分辨
            Cmd::Preview => {}
            // 舊的 Ctrl+Shift+D：保留一兩個版本，只提示新的按鍵（不會落到清單的 Ctrl+D 刪除）
            Cmd::OldDualShortcut => self.set_footer(tr!("切換雙欄改成 Ctrl+\\", "Single/dual pane is now Ctrl+\\", "シングル/デュアルペインの切り替えはCtrl+\\になりました").into()),
            Cmd::QuickGo => self.open_quick_go(),
            Cmd::OldPathShortcut => self.set_footer(tr!("輸入路徑改成 Ctrl+E（Alt+D 也可以）", "Editing the path is now Ctrl+E (or Alt+D)", "パスの編集はCtrl+E（またはAlt+D）になりました").into()),
            Cmd::View(d) => {
                if let Some(mode) = feather_core::view::ViewMode::from_digit(d) {
                    self.set_view_mode(mode);
                }
            }
            Cmd::Settings => self.open_settings(settings_dialog::FIRST_PAGE),
            Cmd::EditPath => self.begin_address_edit(),
            Cmd::Search => self.open_search(),
            Cmd::Refresh => {
                let id = self.active_tab_id();
                self.sizes_recompute();
                self.refresh_tab(id);
                self.refresh_drive_space(true);
            }
            Cmd::Back => self.go_back(),
            Cmd::Forward => self.go_forward(),
            Cmd::Up => self.go_up(),
            Cmd::Properties => self.properties(),
            Cmd::Undo => self.undo(),
            Cmd::Copy => self.clipboard_files(false),
            Cmd::Cut => self.clipboard_files(true),
            Cmd::Paste => self.paste(),
            Cmd::CopyPath => self.copy_path(),
            Cmd::NewFolder => self.new_folder(),
            Cmd::SelectAll => self.select_all(side),
            Cmd::Open => {
                self.hide_preview();
                self.open_selection(side);
            }
            Cmd::Rename => self.begin_rename(),
            // Shift+Delete：永久刪除（不經過資源回收筒）
            Cmd::Delete => self.delete_selection(false),
            Cmd::DeletePermanently => self.delete_selection(true),
            Cmd::ToggleSidebar => self.toggle_sidebar(),
            Cmd::Help => self.show_help(),
        }
    }
}

pub(super) fn pretranslate(msg: &MSG) -> bool {
    // 麵包屑的子資料夾選單：點在選單外面（含標題列、邊框）就關閉，點擊本身照常處理
    if matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCMBUTTONDOWN) {
        if let Some(a) = app_opt() {
            a.crumb_menu_click(msg);
        }
    }
    if msg.message == WM_MOUSEWHEEL || msg.message == WM_MOUSEHWHEEL {
        let Some(a) = app_opt() else { return false };
        let horizontal = msg.message == WM_MOUSEHWHEEL;
        // 子資料夾選單開著：滑鼠在選單上就捲動選單，在別的地方就關掉選單、照常捲動
        if crumbmenu::is_open(&a.crumb_menu) {
            let mut r = RECT::default();
            unsafe {
                GetWindowRect(a.crumb_menu.popup, &mut r);
            }
            if r.contains(msg.pt.x, msg.pt.y) {
                if !horizontal {
                    crumbmenu::wheel(&mut a.crumb_menu, ((msg.wParam >> 16) & 0xFFFF) as u16 as i16 as i32);
                }
                return true;
            }
            a.close_crumb_menu();
        }
        // 懸停的預覽：清單照常捲動，預覽先關掉，滑鼠再移動時依新的項目重新計時
        if preview::mode(&a.preview) == Some(preview::Mode::Hover) {
            a.reset_hover();
            return false;
        }
        // 滑鼠在置中的快速預覽上：滾輪捲動預覽的內容（試算表也可左右捲動），而不是清單
        if preview::is_open(&a.preview) {
            let pt = cursor_pos();
            let mut r = RECT::default();
            unsafe {
                GetWindowRect(a.preview.popup, &mut r);
            }
            if pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom {
                let delta = ((msg.wParam >> 16) & 0xFFFF) as u16 as i16 as i32;
                if horizontal {
                    preview::hwheel(&mut a.preview, delta);
                } else {
                    preview::wheel(&mut a.preview, delta);
                }
                return true;
            }
        }
        // 滑鼠在右側的預覽窗格上：捲動窗格裡的內容（按住 Ctrl 是縮放）
        if a.inspector.contains(msg.pt) {
            let under = unsafe { WindowFromPoint(msg.pt) };
            if under == a.inspector.hwnd {
                a.inspector.wheel(((msg.wParam >> 16) & 0xFFFF) as u16 as i16 as i32, horizontal);
                return true;
            }
            // 在 Windows 預覽元件上，但滾輪送給了有焦點的清單：轉給元件
            if msg.hwnd != under && unsafe { IsChild(a.inspector.hwnd, under) } != 0 {
                unsafe {
                    PostMessageW(under, msg.message, msg.wParam, msg.lParam);
                }
                return true;
            }
        }
        if horizontal {
            a.reset_hover();
        }
        return false;
    }
    if msg.message == WM_XBUTTONUP {
        // 滑鼠側鍵：上一頁／下一頁（與檔案總管、瀏覽器相同）。滑鼠在 Stillfeather 任何地方都有效。
        let Some(a) = app_opt() else { return false };
        // 就地重新命名中：先讓使用者完成或取消編輯
        if (msg.hwnd != a.hwnd && unsafe { IsChild(a.hwnd, msg.hwnd) } == 0) || a.renaming.is_some() {
            return false;
        }
        match hiword(msg.wParam) {
            XBUTTON1 => a.go_back(),
            XBUTTON2 => a.go_forward(),
            _ => return false,
        }
        a.update_chrome();
        return true;
    }
    if matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        // 先處理焦點，點擊本身照常交給目標視窗
        if let Some(a) = app_opt() {
            a.blur_inputs_on_click(msg.hwnd);
            if msg.message == WM_RBUTTONDOWN {
                a.swallow_context_menu = false;
            }
            // 中間按了滑鼠：兩下空白鍵不算連按
            a.space_tap.reset();
        }
        return false;
    }
    if msg.message == WM_CHAR {
        // 清單與樹狀圖的打字搜尋由這裡處理；字元不交給控制項，因此找不到項目時不會有提示音。
        let Some(a) = app_opt() else { return false };
        // 子資料夾選單開著：打的字跳到選單裡的資料夾，不進到後面的清單或輸入框
        if crumbmenu::is_open(&a.crumb_menu) && (msg.hwnd == a.hwnd || unsafe { IsChild(a.hwnd, msg.hwnd) } != 0) {
            if let Some(c) = char::from_u32(msg.wParam as u32).filter(|c| !c.is_control()) {
                crumbmenu::type_char(&mut a.crumb_menu, c);
            }
            return true;
        }
        if a.side_of_list(msg.hwnd).is_some() || msg.hwnd == a.tree {
            if let Some(c) = char::from_u32(msg.wParam as u32).filter(|c| !c.is_control()) {
                a.type_to_find(msg.hwnd, c);
            }
            return true;
        }
        return false;
    }
    if msg.message == WM_KEYUP || msg.message == WM_SYSKEYUP {
        // 放開預覽鍵：關閉按住開啟的快速預覽（輸入法開著時收到的是 VK_PROCESSKEY）
        let Some(a) = app_opt() else { return false };
        let mut vk = msg.wParam as u32;
        if vk == VK_PROCESSKEY {
            vk = unsafe { ImmGetVirtualKey(msg.hwnd) };
        }
        if vk == VK_SPACE {
            a.space_tap.release(msg.time, crate::win::pane::SPACE_TAP_MS);
        }
        if a.space_gate_open() && vk == a.preview_vk {
            // 輕點：滑鼠停著的項目的預覽留著
            if a.preview_tapped(msg.time) && preview::mode(&a.preview) == Some(preview::Mode::Hover) {
                a.pin_preview();
            }
            a.close_space_gate();
            return true;
        }
        if preview::is_holding(&a.preview) && vk == a.preview_vk {
            crate::win::crashlog::crumb("按鍵：預覽鍵放開");
            // 輕點就留著（同右鍵選單開的預覽），按住的放開就關
            if a.preview_tapped(msg.time) {
                a.pin_preview();
            } else {
                a.hide_preview();
            }
            return true;
        }
        return false;
    }
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }
    let Some(a) = app_opt() else { return false };
    if msg.hwnd != a.hwnd && unsafe { IsChild(a.hwnd, msg.hwnd) } == 0 {
        return false;
    }
    let handled = a.handle_key(msg);
    if handled {
        a.update_chrome();
    }
    handled
}

/// 輸入法收下的按鍵（VK_PROCESSKEY）要不要原樣留給它。
/// - 正在組字：留給它。
/// - 在輸入框裡：就算沒有回報組字也留給它。有的輸入法只開自己的候選字窗、不回報組字，
///   把 Enter 取回來會在選字時就送出（前往路徑、開始搜尋、選擇器按確定）。
/// - 其他（清單、側欄…）：取回原本的按鍵，讓空白鍵等快速鍵照常作用。
fn leave_to_ime(composing: bool, in_text: bool) -> bool {
    composing || in_text
}

/// 輸入法是否正在組字（注音輸入到一半）。
fn ime_composing(hwnd: HWND) -> bool {
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return false;
        }
        let len = ImmGetCompositionStringW(himc, GCS_COMPSTR, std::ptr::null_mut(), 0);
        ImmReleaseContext(hwnd, himc);
        len > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ime_keys_in_text_boxes_stay_with_the_ime() {
        assert!(leave_to_ime(true, true));
        assert!(leave_to_ime(false, true), "只開候選字窗、不回報組字的輸入法：Enter 是選字");
        assert!(leave_to_ime(true, false));
        assert!(!leave_to_ime(false, false), "清單裡的空白鍵等快速鍵照常作用");
    }
}
