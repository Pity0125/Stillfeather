//! 資源回收筒畫面（側欄常用位置的最後面）：在分頁裡列出各磁碟資源回收筒的項目，可以預覽、還原、永久刪除與清空。
//! 清單沿用搜尋結果的清單；讀取見 win/recyclebin.rs，還原、永久刪除與清空見 fileops.rs。

use super::*;
use crate::win::shellmenu::{self, Cmd, Part, Pick};
use feather_core::recyclebin::{self, BinItem};

impl App {
    /// 在這個分頁顯示資源回收筒。已經在看時是重新整理：排序、篩選和打的字都留著
    pub(in crate::win) fn show_recycle(&mut self, id: TabId) {
        let active = self.active_tab_id() == id;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let (generation, cancel) = tab.begin_work();
        tab.work_started = Some(std::time::Instant::now());
        tab.loading = false;
        tab.searching = true;
        let entering = tab.recycle.is_none();
        if entering {
            if !tab.search_mode {
                tab.saved_sort = Some((tab.sort_col, tab.desc));
            }
            // 修改日期欄放的是刪除時間：最近刪的在前
            tab.sort_col = sorting::COL_MODIFIED;
            tab.desc = true;
            tab.search_mode = true;
            tab.recent = false;
            tab.projects = false;
            tab.gone.clear();
            tab.recycle = Some(Default::default());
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
            tab.pending_select.clear();
            tab.refilter();
            tab.resummarize();
            tab.view = ViewState::default();
        }
        tab.status = tr!("正在讀取資源回收筒…", "Reading the Recycle Bin…", "ごみ箱を読み取っています…").into();
        std::thread::spawn(move || {
            let (entries, items, truncated) = crate::win::recyclebin::list(&cancel);
            post(WorkerMsg::Recycle { tab: id, generation, entries, items, truncated });
        });
        if entering && active {
            set_window_text(self.query, "");
        }
        self.hide_preview();
        if entering {
            if let Some(side) = self.ws.side_of(id) {
                if self.bound[side.index()] == Some(id) {
                    self.refresh_list(side, true);
                }
            }
        }
        self.update_chrome();
    }

    pub(super) fn on_recycle(&mut self, id: TabId, generation: u64, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool) {
        if self.tabs.get(&id).is_none_or(|t| t.generation != generation || t.recycle.is_none()) {
            return;
        }
        // 重新整理後選取還在的項目（記號裡的編號會變，用紀錄檔比對）
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let selected: std::collections::HashSet<String> = side.map(|s| self.bin_selection(s).into_iter().map(|b| b.info).collect()).unwrap_or_default();
        self.fill_bin(id, entries, items, truncated);
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        tab.searching = false;
        tab.work_started = None;
        tab.view = ViewState::default();
        if !selected.is_empty() {
            let items = tab.recycle.clone().unwrap_or_default();
            tab.pending_select = tab
                .entries
                .iter()
                .filter(|e| recyclebin::parse_dir(&e.dir).and_then(|(_, i)| items.get(i)).is_some_and(|b| selected.contains(&b.info)))
                .map(Entry::full_path)
                .collect();
        }
        if let Some(side) = side {
            self.refresh_list(side, true);
            self.fit_columns(side);
        }
        self.update_chrome();
    }

    /// 把讀到的回收筒內容放進分頁：依目前的排序與篩選，狀態列是項目數。畫面由呼叫的人更新。
    pub(in crate::win) fn fill_bin(&mut self, id: TabId, entries: Vec<Entry>, items: Vec<BinItem>, truncated: bool) {
        let folders_on_top = self.settings.folders_on_top;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let n = entries.len();
        tab.truncated = truncated;
        tab.entries = entries;
        tab.scores.clear();
        tab.recycle = Some(std::sync::Arc::new(items));
        tab.resort(folders_on_top);
        tab.refilter();
        tab.resummarize();
        tab.status = if truncated {
            trf!("只列出前 {} 個項目", "Only the first {} items are listed", "最初の {} 個の項目だけが表示されています", group_digits(n as u64))
        } else if n == 0 {
            tr!("資源回收筒是空的", "The Recycle Bin is empty", "ごみ箱は空です").into()
        } else {
            trn!(n; "{} 個項目 · 按右鍵可以還原或永久刪除", "{} item · right-click to restore or delete", "{} items · right-click to restore or delete", "{} 件 · 右クリックで復元または削除", group_digits(n as u64))
        };
    }

    /// 作用中的分頁是資源回收筒
    pub(in crate::win) fn active_in_recycle(&self) -> bool {
        self.active_tab().is_some_and(|t| t.recycle.is_some())
    }

    /// 資源回收筒裡不能做的操作（剪下、改名、貼上…）：說明原因，回傳是否擋下
    pub(in crate::win) fn refuse_in_recycle(&mut self) -> bool {
        let yes = self.active_in_recycle();
        if yes {
            self.set_footer(tr!("資源回收筒裡只能預覽、還原和永久刪除；還原後就能做其他操作", "In the Recycle Bin you can only preview, restore or delete permanently; restore an item to do more with it", "ごみ箱では、プレビュー、元に戻す、完全に削除のみができます。その他の操作をするには、項目を元に戻してください").into());
        }
        yes
    }

    /// 清單上選取的資源回收筒項目（不是資源回收筒分頁時是空的）
    fn bin_selection(&self, side: Side) -> Vec<BinItem> {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return Vec::new() };
        let Some(items) = tab.recycle.as_ref() else { return Vec::new() };
        self.list_selected_indices(self.lists[side.index()])
            .into_iter()
            .filter_map(|i| tab.row(i))
            .filter_map(|e| recyclebin::parse_dir(&e.dir).and_then(|(_, k)| items.get(k)).cloned())
            .collect()
    }

    /// 資源回收筒清單的右鍵選單：項目上是還原、預覽、開原始位置、永久刪除；空白處是重新整理、全選、清空
    pub(in crate::win) fn recycle_menu(&mut self, side: Side, pt: POINT) {
        let on_items = !self.selected_entries(side).is_empty();
        let has_any = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| !t.entries.is_empty());
        let (items, delete) = if on_items {
            (
                vec![
                    Cmd::new(id::RESTORE, tr!("還原", "Restore", "元に戻す"), glyph::UNDO),
                    Cmd::new(id::QUICKLOOK, tr!("快速預覽", "Quick preview", "クイックプレビュー"), glyph::PREVIEW),
                    Cmd::new(id::OPEN_LOCATION, tr!("開啟原始位置", "Open original location", "元の場所を開く"), glyph::FOLDER),
                ],
                Cmd::new(id::DELETE, tr!("永久刪除", "Delete permanently", "完全に削除"), glyph::DELETE),
            )
        } else {
            (
                vec![
                    Cmd::new(id::REFRESH, tr!("重新整理\tF5", "Refresh\tF5", "最新の情報に更新\tF5"), glyph::REFRESH),
                    Cmd::new(id::SELECT_ALL, tr!("全選\tCtrl+A", "Select all\tCtrl+A", "すべて選択\tCtrl+A"), glyph::SELECT_ALL),
                ],
                Cmd::new(id::EMPTY_BIN, tr!("清空資源回收筒", "Empty Recycle Bin", "ごみ箱を空にする"), glyph::DELETE).enabled(has_any),
            )
        };
        if let Some(Pick::Ours(cmd)) = shellmenu::popup(self.hwnd, &[Part::Ours(items), Part::Ours(vec![delete])], None, on_items, &[], None, pt) {
            unsafe {
                SendMessageW(self.hwnd, WM_COMMAND, cmd as usize, 0);
            }
        }
    }

    /// 右鍵「還原」：選取的項目放回原位置
    pub(in crate::win) fn restore_selected(&mut self) {
        let items = self.bin_selection(self.active_side());
        self.restore_items(items);
    }

    /// 預覽視窗的「還原」按鈕：`data` 是正在預覽的那一項
    pub(in crate::win) fn restore_previewed(&mut self, data: &str) {
        let Some(tab) = self.active_tab() else { return };
        let item = tab.recycle.as_ref().and_then(|items| items.iter().find(|b| b.data == data).cloned());
        self.restore_items(item.into_iter().collect());
    }

    fn restore_items(&mut self, items: Vec<BinItem>) {
        if items.is_empty() || self.refuse_while_busy() {
            return;
        }
        self.op_busy = true;
        self.set_footer(trn!(items.len(); "正在還原 {} 個項目…", "Restoring {} item…", "Restoring {} items…", "{} 個の項目を元に戻しています…", items.len()));
        let data: Vec<String> = items.iter().map(|b| b.data.clone()).collect();
        let changed = feather_core::foldersize::Affected::new(items.iter().flat_map(|b| [b.data.as_str(), b.original.as_str()]));
        self.sizes_op_started(&data, changed);
        fileops::start_restore(items);
    }

    /// 「永久刪除」（右鍵、工具列、Delete）：選取的項目從資源回收筒拿掉。一定先確認，預設停在「取消」
    pub(in crate::win) fn purge_selected(&mut self) {
        let items = self.bin_selection(self.active_side());
        if items.is_empty() || self.refuse_while_busy() || self.active_tab().is_none_or(|t| t.working()) {
            return;
        }
        let name = |b: &BinItem| paths::file_name(&b.original).to_string();
        let (heading, body) = if items.len() == 1 {
            (trf!("要永久刪除「{}」嗎？", "Permanently delete “{}”?", "「{}」を完全に削除しますか？", name(&items[0])), tr!("會從資源回收筒拿掉，無法復原。", "It will be removed from the Recycle Bin and can't be undone.", "ごみ箱から削除され、元に戻すことはできません。").to_string())
        } else {
            let names: Vec<String> = items.iter().take(5).map(name).collect();
            let more = if items.len() > 5 { trf!("\n…等 {} 個項目", "\n…and {} more", "\n…ほか{}件", items.len()) } else { String::new() };
            (
                trf!("要永久刪除 {} 個項目嗎？", "Permanently delete {} items?", "{} 個の項目を完全に削除しますか？", items.len()),
                trf!("{}{}\n\n會從資源回收筒拿掉，無法復原。", "{}{}\n\nThey will be removed from the Recycle Bin and can't be undone.", "{}{}\n\nごみ箱から削除され、元に戻すことはできません。", names.join("\n"), more),
            )
        };
        if !dialog::confirm_danger(self.hwnd, &heading, &body, tr!("永久刪除", "Delete permanently", "完全に削除")) {
            return;
        }
        // 預覽可能正開著要刪的檔案
        self.hide_preview();
        self.op_busy = true;
        self.set_footer(trn!(items.len(); "正在永久刪除 {} 個項目…", "Deleting {} item…", "Deleting {} items…", "{}個の項目を削除しています…", items.len()));
        let data: Vec<String> = items.iter().map(|b| b.data.clone()).collect();
        self.sizes_op_started(&data, feather_core::foldersize::Affected::new(&data));
        fileops::start_purge(items, self.hwnd);
    }

    /// 「清空資源回收筒」（回收筒畫面的按鈕與右鍵選單、側欄右鍵）：和 Windows 的清空一樣，一定先確認
    pub(in crate::win) fn empty_recycle_bin(&mut self) {
        if self.refuse_while_busy() {
            return;
        }
        // 數量：畫面上是讀好的資源回收筒就照清單（篩選藏起來的也算），否則問 Windows
        let count = match self.active_tab().filter(|t| t.recycle.is_some() && !t.searching && !t.truncated) {
            Some(t) => Some(t.entries.len() as u64),
            None => crate::win::recyclebin::count(),
        };
        if count == Some(0) {
            self.set_footer(tr!("資源回收筒是空的", "The Recycle Bin is empty", "ごみ箱は空です").into());
            return;
        }
        let body = match count {
            Some(n) => trn!(n; "裡面的 {} 個項目會永久刪除，無法復原。", "{} item in it will be permanently deleted. This can't be undone.", "All {} items in it will be permanently deleted. This can't be undone.", "中の{}個の項目はすべて完全に削除されます。この操作は元に戻せません。", group_digits(n)),
            None => tr!("裡面的所有項目會永久刪除，無法復原。", "Everything in it will be permanently deleted. This can't be undone.", "中にあるものはすべて完全に削除されます。この操作は元に戻せません。").to_string(),
        };
        if !dialog::confirm_danger(self.hwnd, tr!("要清空資源回收筒嗎？", "Empty the Recycle Bin?", "ごみ箱を空にしますか？"), &body, tr!("清空", "Empty", "空にする")) {
            return;
        }
        self.hide_preview();
        self.op_busy = true;
        self.set_footer(tr!("正在清空資源回收筒…", "Emptying the Recycle Bin…", "ごみ箱を空にしています…").into());
        let bins: Vec<String> = crate::win::fs::drives().into_iter().map(|(root, _)| paths::join(&root, "$Recycle.Bin")).collect();
        self.sizes_op_started(&bins, feather_core::foldersize::Affected::new(&bins));
        fileops::start_empty(self.hwnd);
    }

    pub(super) fn on_purged(&mut self, report: OpReport) {
        self.after_bin_delete();
        let n = report.completed;
        if report.skipped == 0 {
            self.set_footer(trn!(n; "已永久刪除 {} 個項目", "Permanently deleted {} item", "Permanently deleted {} items", "{} 個の項目を完全に削除しました", n));
        } else {
            self.set_footer(trf!("已永久刪除 {} 項 · {} 項沒有刪除", "Deleted {} · {} not deleted", "{}件を削除しました · {}件は削除されませんでした", n, report.skipped));
        }
        if !report.errors.is_empty() {
            let mut text: Vec<String> = report.errors.iter().take(8).cloned().collect();
            if report.errors.len() > 8 {
                text.push(trf!("…等 {} 項", "…and {} more", "…ほか {} 件", report.errors.len()));
            }
            let heading = trn!(report.errors.len(); "有 {} 個項目沒有刪除", "{} item wasn't deleted", "{} items weren't deleted", "{} 件を削除できませんでした", report.errors.len());
            dialog::Spec::new(Icon::Warning, &heading).body(&text.join("\n")).width(500).show(self.hwnd);
        }
    }

    pub(super) fn on_emptied(&mut self, hr: i32) {
        /// 使用者在 Windows 的進度視窗按了取消（HRESULT_FROM_WIN32(ERROR_CANCELLED)）
        const CANCELLED: i32 = 0x8007_04C7_u32 as i32;
        self.after_bin_delete();
        if hr >= 0 {
            self.set_footer(tr!("已清空資源回收筒", "Emptied the Recycle Bin", "ごみ箱を空にしました").into());
        } else if hr == CANCELLED {
            self.set_footer(tr!("已取消清空；可能已經刪掉一部分", "Stopped emptying; some items may already be gone", "空にする処理を中止しました。一部の項目はすでに削除されている場合があります").into());
        } else if crate::win::recyclebin::count() == Some(0) {
            // 本來就是空的（Windows 這時回報失敗）
            self.set_footer(tr!("資源回收筒是空的", "The Recycle Bin is empty", "ごみ箱は空です").into());
        } else {
            let code = format!("0x{:08X}", hr as u32);
            dialog::Spec::new(Icon::Warning, tr!("資源回收筒沒有清空", "The Recycle Bin wasn't emptied", "ごみ箱は空にされませんでした")).body(&trf!("Windows 回報錯誤 {}。", "Windows reported error {}.", "Windowsがエラー {} を報告しました。", code)).show(self.hwnd);
        }
    }

    /// 永久刪除、清空之後：磁碟空間、資料夾大小可能變了，開著資源回收筒的分頁重新讀
    fn after_bin_delete(&mut self) {
        self.op_busy = false;
        self.sizes_op_finished();
        self.refresh_drive_space(true);
        self.refresh_after_undo(&[]);
        self.update_chrome();
    }

    pub(super) fn on_restored(&mut self, report: OpReport) {
        self.scan_net_places();
        self.op_busy = false;
        self.sizes_op_finished();
        self.refresh_drive_space(true);
        self.notes_restored(&report.created);
        // 重新讀資源回收筒；另一欄顯示著原位置時選取還原回去的項目
        self.refresh_after_undo(&report.created);
        self.update_chrome();
        let n = report.completed;
        if report.skipped == 0 {
            self.set_footer(trn!(n; "已把 {} 個項目還原到原位置", "Restored {} item to where it was", "Restored {} items to where they were", "{} 個の項目を元の場所に戻しました", n));
        } else {
            self.set_footer(trf!("已還原 {} 項 · {} 項沒有還原", "Restored {} · {} not restored", "{} 個を元に戻しました · {} 個は戻せませんでした", n, report.skipped));
        }
        if !report.errors.is_empty() {
            let mut text: Vec<String> = report.errors.iter().take(8).cloned().collect();
            if report.errors.len() > 8 {
                text.push(trf!("…等 {} 項", "…and {} more", "…ほか {} 件", report.errors.len()));
            }
            let heading = trn!(report.errors.len(); "有 {} 個項目沒有還原", "{} item wasn't restored", "{} items weren't restored", "{} 件を復元できませんでした", report.errors.len());
            dialog::Spec::new(Icon::Warning, &heading).body(&text.join("\n")).width(500).show(self.hwnd);
        }
    }
}
