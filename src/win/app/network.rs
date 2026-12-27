//! 「網路」頁在主視窗這邊：路徑列的「網路」、陸續找到裝置時重讀、開裝置、右鍵選單，
//! 對應／中斷網路磁碟機與 Windows 的進階共用設定。清單的資料在 win/network.rs。

use super::*;
use crate::win::network;
use crate::win::shellmenu::{self, Cmd, Part, Pick};
use crate::win::shellworker::Source;
use feather_core::entry::Entry;

/// 頁面開著時重讀的間隔（毫秒）：剛開時找得快，之後拉長。裝置是 Windows 陸續找到的
const DISCOVERY_STEPS: [u32; 4] = [2_000, 3_000, 5_000, 10_000];
/// Windows 的「進階共用設定」（開啟網路探索的地方）
const SHARING_ARGS: &str = "/name Microsoft.NetworkAndSharingCenter /page Advanced";

/// 清單裡的電腦：側欄「網路」下面只放電腦
pub(in crate::win) fn computer_names(entries: &[Entry]) -> Vec<(String, bool)> {
    entries.iter().filter(|e| &*e.dir == "\\\\").map(|e| (e.name.clone(), false)).collect()
}

/// 對應、中斷網路磁碟機與進階共用設定（清單空白處和側欄的選單共用）
fn drive_items() -> Vec<Cmd<'static>> {
    vec![
        Cmd::new(id::MAP_DRIVE, tr!("對應網路磁碟機…", "Map network drive…", "ネットワーク ドライブの割り当て…"), glyph::MAP_DRIVE),
        Cmd::new(id::DISCONNECT_DRIVE, tr!("中斷網路磁碟機…", "Disconnect network drive…", "ネットワークドライブの切断…"), glyph::DISCONNECT_DRIVE),
        Cmd::new(id::SHARING_SETTINGS, tr!("進階共用設定…", "Advanced sharing settings…", "共有の詳細設定…"), glyph::SETTINGS),
    ]
}

impl App {
    /// 路徑列打「網路」「Network」之類：前往「網路」頁（目前資料夾裡真的有同名的子資料夾時以子資料夾為準）
    pub(super) fn wants_network_page(&self, text: &str, here: &str) -> bool {
        !self.picker_mode()
            && paths::is_network_alias(text)
            && !full_path_in(text, Some(here)).is_ok_and(|p| fs::on_local_drive(&p) && fs::is_dir(&p))
    }

    /// 作用中的分頁顯示「網路」頁（在這一頁上搜尋時顯示的是搜尋結果）
    pub(in crate::win) fn active_in_network(&self) -> bool {
        self.active_tab().is_some_and(|t| t.path == paths::NETWORK_PAGE && !t.search_mode && !t.drives)
    }

    /// 篩選籤列不顯示：「本機」和「網路」頁
    pub(in crate::win) fn hides_chips(&self, side: Side) -> bool {
        self.shows_drives(side) || self.bound[side.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| t.path == paths::NETWORK_PAGE && !t.search_mode)
    }

    /// 「網路」清單上不能做的操作（剪下、複製、刪除…）：說明原因，回傳是否擋下
    pub(in crate::win) fn refuse_in_network(&mut self) -> bool {
        let yes = self.active_in_network();
        if yes {
            self.set_footer(tr!("網路上的電腦和裝置不能剪下、複製或刪除", "Computers and devices on your network can't be cut, copied or deleted", "ネットワーク上のコンピューターとデバイスは、切り取り、コピー、削除ができません").into());
        }
        yes
    }

    /// 網路上電腦以外的裝置：和檔案總管一樣交給 Windows 開（媒體裝置開播放器、路由器開網頁…）
    pub(super) fn open_network_device(&mut self, path: &str) {
        let name = paths::file_name(path).to_string();
        let Some(pidl) = (unsafe { network::pidl(path) }) else {
            self.set_footer(trf!("找不到「{name}」，請重新整理「網路」", "Couldn't find “{name}”. Refresh Network and try again.", "「{name}」が見つかりませんでした。ネットワークを更新して、もう一度お試しください。"));
            return;
        };
        let result = crate::win::fileops::run(self.hwnd, &name, "", None, pidl);
        unsafe { CoTaskMemFree(pidl) };
        match result {
            Ok(()) => self.set_footer(trf!("已開啟「{name}」", "Opened “{name}”", "「{name}」を開きました")),
            Err(e) => self.show_error(&e),
        }
    }

    /// 進了「網路」頁：接下來幾秒再讀幾次
    pub(super) fn start_network_discovery(&mut self) {
        self.network_step = 0;
        unsafe {
            SetTimer(self.hwnd, TIMER_NETWORK, DISCOVERY_STEPS[0], std::ptr::null());
        }
    }

    pub(super) fn on_network_timer(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_NETWORK);
        }
        let shown = self.shown_network_tabs();
        if shown.is_empty() {
            return;
        }
        for id in shown {
            self.schedule_reread(id);
        }
        self.network_step += 1;
        if let Some(&ms) = DISCOVERY_STEPS.get(self.network_step) {
            unsafe {
                SetTimer(self.hwnd, TIMER_NETWORK, ms, std::ptr::null());
            }
        }
    }

    /// 畫面上顯示「網路」頁的分頁
    fn shown_network_tabs(&self) -> Vec<TabId> {
        self.ws
            .visible_sides()
            .iter()
            .filter_map(|&s| self.ws.current(s))
            .filter(|id| self.tabs.get(id).is_some_and(|t| t.path == paths::NETWORK_PAGE && !t.search_mode && !t.drives))
            .collect()
    }

    /// 狀態列：找到幾台電腦、幾個其他裝置
    pub(super) fn network_summary(&self, entries: &[Entry]) -> String {
        let computers = entries.iter().filter(|e| &*e.dir == "\\\\").count();
        let devices = entries.len() - computers;
        let mut parts = vec![trn!(computers; "{} 台電腦", "{} computer", "{} computers", "{} 台のコンピューター", group_digits(computers as u64))];
        if devices > 0 {
            parts.push(trn!(devices; "{} 個裝置", "{} device", "{} devices", "{} 台のデバイス", group_digits(devices as u64)));
        }
        parts.join(" · ")
    }

    /// 「網路」清單上有選取時的狀態列（不算大小：要連到那台機器）
    pub(super) fn network_footer(&self, side: Side, count: usize) -> FooterInfo {
        let detail = match (count, self.selected_entries(side).first()) {
            (1, Some(e)) => {
                let kind = network::listed(e).map_or_else(|| e.type_label(), |i| i.kind.to_string());
                format!("{} · {kind}", e.name)
            }
            _ => String::new(),
        };
        FooterInfo { title: trn!(count; "已選取 {} 個項目", "{} item selected", "{} items selected", "{} 件を選択中", group_digits(count as u64)), detail, link: false }
    }

    /// 「網路」清單上的右鍵選單（資料夾的剪下、貼上、新增在這裡用不上）
    pub(in crate::win) fn network_list_menu(&mut self, side: Side, pt: POINT) {
        let entries = self.selected_entries(side);
        if entries.is_empty() {
            let view = vec![
                Cmd::new(id::REFRESH, tr!("重新整理\tF5", "Refresh\tF5", "最新の情報に更新\tF5"), glyph::REFRESH),
                Cmd::new(id::SELECT_ALL, tr!("全選\tCtrl+A", "Select all\tCtrl+A", "すべて選択\tCtrl+A"), glyph::SELECT_ALL),
            ];
            let parts = [Part::Ours(view), Part::Ours(drive_items())];
            if let Some(Pick::Ours(cmd)) = shellmenu::popup(self.hwnd, &parts, None, false, &[], None, pt) {
                self.network_command(cmd);
            }
            return;
        }
        let computers: Vec<String> = entries.iter().filter(|e| &*e.dir == "\\\\").map(Entry::full_path).collect();
        let all_computers = computers.len() == entries.len();
        let mut open = vec![Cmd::new(id::OPEN, tr!("開啟\tEnter", "Open\tEnter", "開く\tEnter"), glyph::OPEN)];
        let mut organize = Vec::new();
        if all_computers {
            open.push(Cmd::new(id::OPEN_NEW_TAB, tr!("在新分頁開啟", "Open in new tab", "新しいタブで開く"), glyph::OPEN_NEW_TAB));
        }
        let (pinned, unpinned): (Vec<String>, Vec<String>) = computers.into_iter().partition(|p| self.is_pinned(p));
        if !unpinned.is_empty() {
            organize.push(Cmd::new(id::ADD_FAVORITE, tr!("釘選到常用位置", "Pin to Favorites", "お気に入りにピン留め"), glyph::PIN));
        }
        if !pinned.is_empty() {
            organize.push(Cmd::new(id::REMOVE_FAVORITE, tr!("從常用位置取消釘選", "Unpin from Favorites", "お気に入りからピン留めを外す"), glyph::UNPIN));
        }
        if all_computers {
            organize.push(Cmd::new(id::COPY_PATH, tr!("複製路徑\tCtrl+Shift+C", "Copy path\tCtrl+Shift+C", "パスのコピー\tCtrl+Shift+C"), glyph::LINK));
        }
        let targets: Vec<String> = entries.iter().map(Entry::full_path).collect();
        // Windows 與裝置驅動的項目（搜尋電腦、裝置網頁、內容…）
        let shell = Some(Source::Items(targets));
        let parts = [Part::Ours(open), Part::Ours(organize), Part::Shell];
        let picked = shellmenu::popup(self.hwnd, &parts, shell, true, crate::win::pane::NETWORK_HIDDEN_VERBS, Some(id::OPEN), pt);
        match picked {
            None => {}
            Some(Pick::Shell(menu, cmd)) => self.run_shell_command(&menu, cmd, Vec::new(), "", pt),
            Some(Pick::Ours(id::ADD_FAVORITE)) => self.add_favorites(unpinned),
            Some(Pick::Ours(id::REMOVE_FAVORITE)) => self.remove_favorites(&pinned),
            Some(Pick::Ours(cmd)) => unsafe {
                SendMessageW(self.hwnd, WM_COMMAND, cmd as usize, 0);
            },
        }
    }

    /// 側欄「網路」的右鍵選單；`node`：那一列
    pub(in crate::win) fn network_node_menu(&mut self, node: HTREEITEM, pt: POINT) {
        let open = vec![
            Cmd::new(id::OPEN, tr!("開啟", "Open", "開く"), glyph::OPEN),
            Cmd::new(id::OPEN_NEW_TAB, tr!("在新分頁開啟", "Open in new tab", "新しいタブで開く"), glyph::OPEN_NEW_TAB),
            Cmd::new(id::REFRESH, tr!("重新整理", "Refresh", "最新の情報に更新"), glyph::REFRESH),
        ];
        let parts = [Part::Ours(open), Part::Ours(drive_items())];
        let Some(Pick::Ours(cmd)) = shellmenu::popup(self.hwnd, &parts, None, true, &[], Some(id::OPEN), pt) else { return };
        match cmd {
            id::OPEN => self.tree_navigate(node),
            id::OPEN_NEW_TAB => {
                let side = self.active_side();
                self.open_tab(side, paths::NETWORK_PAGE);
            }
            id::REFRESH => {
                // 開著的「網路」頁重讀（讀回來時側欄跟著更新），展開過的節點重新找一次
                for tab in self.shown_network_tabs() {
                    self.refresh_tab(tab);
                }
                self.reload_tree_node(node);
            }
            cmd => self.network_command(cmd),
        }
    }

    fn network_command(&mut self, cmd: u16) {
        match cmd {
            // Windows 自己的視窗；按取消不算錯誤。磁碟增減的通知會讓側欄跟著更新
            id::MAP_DRIVE => unsafe {
                WNetConnectionDialog(self.hwnd, RESOURCETYPE_DISK);
            },
            id::DISCONNECT_DRIVE => unsafe {
                WNetDisconnectDialog(self.hwnd, RESOURCETYPE_DISK);
            },
            id::SHARING_SETTINGS => self.open_sharing_settings(),
            cmd => unsafe {
                SendMessageW(self.hwnd, WM_COMMAND, cmd as usize, 0);
            },
        }
    }

    /// Windows 的「進階共用設定」：網路探索沒開時「網路」會是空的
    pub(in crate::win) fn open_sharing_settings(&mut self) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let control = format!(r"{root}\System32\control.exe");
        if let Err(e) = crate::win::fileops::run(self.hwnd, &control, SHARING_ARGS, None, std::ptr::null_mut()) {
            self.show_error(&e);
        }
    }
}
