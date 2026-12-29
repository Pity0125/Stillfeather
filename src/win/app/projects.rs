//! 「專案」頁（側欄常用位置的「專案」）：列出所有磁碟上設了狀態的項目。和「最近使用的檔案」一樣借用搜尋結果的清單
//! （有「所在位置」欄，可以排序和篩選，離開時回到原本的資料夾）。
//!
//! 名稱、位置、狀態、到期日是記下來的，一打開就有；修改日期、大小、還在不在在背景讀，網路位置最後讀，
//! 每個項目讀到就更新（斷線的網路磁碟不擋到別的）。找不到的項目淡色顯示，紀錄不會自動刪掉。

use super::*;
use crate::win::shellmenu::{self, Cmd, Part, Pick};
use feather_core::status::{project_entry, project_rank};

/// 背景讀到的一個項目
pub struct Found {
    /// [`paths::path_key`]
    key: String,
    /// （屬性, 大小, 修改時間）；`None` 是找不到
    meta: Option<(u32, u64, u64)>,
}

/// 「找不到」時的說明
fn gone_text() -> &'static str {
    tr!("找不到這個位置，磁碟可能沒接上", "This location can't be found. The drive may not be connected.", "この場所が見つかりません。ドライブが接続されていない可能性があります。")
}

/// 網路路徑依共用資料夾（`\\電腦\共用`）或磁碟分組：同一組的排隊讀
fn share_of(path: &str) -> String {
    if paths::is_unc(path) {
        path.split('\\').take(4).collect::<Vec<_>>().join("\\").to_lowercase()
    } else {
        paths::drive_root(path).unwrap_or_default().to_lowercase()
    }
}

/// 在背景讀 `items` 的大小和修改時間：本機的先讀、一次送回；其他的每個磁碟或共用資料夾各一個執行緒，
/// 讀到一個送一個
fn read(id: TabId, generation: u64, cancel: Arc<AtomicBool>, items: Vec<String>) {
    if items.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let one = |path: &str| Found { key: paths::path_key(path), meta: fs::attributes_size_modified(path) };
        let (local, remote): (Vec<String>, Vec<String>) = items.into_iter().partition(|p| fs::on_local_drive(p));
        let mut found = Vec::with_capacity(local.len());
        for path in &local {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            found.push(one(path));
        }
        if !found.is_empty() {
            post(WorkerMsg::Projects { tab: id, generation, found });
        }
        let mut shares: HashMap<String, Vec<String>> = HashMap::new();
        for path in remote {
            shares.entry(share_of(&path)).or_default().push(path);
        }
        for group in shares.into_values() {
            let cancel = cancel.clone();
            std::thread::spawn(move || {
                for path in group {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let meta = fs::attributes_size_modified(&path);
                    post(WorkerMsg::Projects { tab: id, generation, found: vec![Found { key: paths::path_key(&path), meta }] });
                }
            });
        }
    });
}

impl App {
    /// 在這個分頁顯示「專案」頁。已經在看時是重新整理：排序、篩選和打的字都留著，全部重讀
    pub(in crate::win) fn show_projects(&mut self, id: TabId) {
        self.notes_reload();
        let active = self.active_tab_id() == id;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let entering = !tab.projects;
        let (generation, cancel) = tab.begin_work();
        tab.work_started = None;
        tab.loading = false;
        tab.searching = false;
        if entering {
            if !tab.search_mode {
                tab.saved_sort = Some((tab.sort_col, tab.desc));
            }
            tab.sort_col = sorting::COL_RELEVANCE;
            tab.desc = false;
            tab.search_mode = true;
            tab.recent = false;
            tab.projects = true;
            tab.recycle = None;
            tab.gone.clear();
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
            tab.view = ViewState::default();
        }
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let kept = side.filter(|_| !entering).map(|s| self.keep_view(s));
        self.projects_fill(id);
        if entering && active {
            set_window_text(self.query, "");
        }
        self.hide_preview();
        if let Some(side) = side {
            match kept {
                Some(kept) => self.restore_view(side, kept),
                None => self.refresh_list(side, true),
            }
            self.fit_columns(side);
        }
        let items = self.tabs.get(&id).map(|t| t.entries.iter().map(Entry::full_path).collect()).unwrap_or_default();
        read(id, generation, cancel, items);
        self.update_chrome();
    }

    /// 照目前記下的狀態重建清單；讀過的大小、時間留著。回傳新出現的項目
    fn projects_fill(&mut self, id: TabId) -> Vec<String> {
        let today = local_today();
        let Some(tab) = self.tabs.get_mut(&id) else { return Vec::new() };
        let mut known: HashMap<String, Entry> = std::mem::take(&mut tab.entries).into_iter().map(|e| (paths::path_key(&e.full_path()), e)).collect();
        let mut dirs = HashMap::new();
        let mut added = Vec::new();
        let mut ranks = Vec::new();
        let mut keys = HashSet::new();
        for (path, record) in self.note_store.statuses.records() {
            let key = paths::path_key(path);
            let mut entry = match known.remove(&key) {
                Some(e) => e,
                None => {
                    let Some(e) = project_entry(path, &mut dirs) else { continue };
                    added.push(path.to_string());
                    e
                }
            };
            entry.status = Some(record.mark);
            ranks.push(project_rank(record.mark, today));
            tab.entries.push(entry);
            keys.insert(key);
        }
        tab.gone.retain(|k| keys.contains(k));
        tab.scores = ranks;
        self.note_store.attach(&mut tab.entries);
        let late = tab.entries.iter().filter(|e| e.status.is_some_and(|m| m.overdue(today).is_some())).count();
        let n = tab.entries.len();
        let count = trn!(n; "{} 個專案", "{} project", "{} projects", "{} 件のプロジェクト", group_digits(n as u64));
        tab.status = if late == 0 { count } else { trf!("{count}，{} 個逾期", "{count}, {} overdue", "{count}、{} 件が期限切れ", group_digits(late as u64)) };
        tab.resort(self.settings.folders_on_top);
        tab.refilter();
        tab.resummarize();
        added
    }

    /// 狀態、到期日改了（這個或別的視窗）：「專案」頁跟著加減和重排，選取和捲動位置不動
    pub(in crate::win) fn projects_changed(&mut self) {
        let pages: Vec<TabId> = self.tabs.iter().filter(|(_, t)| t.projects).map(|(id, _)| *id).collect();
        for id in pages {
            let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
            let kept = side.map(|s| self.keep_view(s));
            let added = self.projects_fill(id);
            if let (Some(side), Some(kept)) = (side, kept) {
                self.restore_view(side, kept);
                self.fit_columns(side);
            }
            if let Some(t) = self.tabs.get(&id) {
                read(id, t.generation, t.cancel.clone(), added);
            }
        }
    }

    pub(super) fn on_projects(&mut self, id: TabId, generation: u64, found: Vec<Found>) {
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        if self.tabs.get(&id).is_none_or(|t| !t.projects || t.generation != generation) {
            return;
        }
        let kept = side.map(|s| self.keep_view(s));
        let folders_on_top = self.settings.folders_on_top;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let found: HashMap<String, Option<(u32, u64, u64)>> = found.into_iter().map(|f| (f.key, f.meta)).collect();
        let mut missing = Vec::new();
        for e in &mut tab.entries {
            let path = e.full_path();
            let key = paths::path_key(&path);
            match found.get(&key) {
                Some(Some((attributes, size, modified))) => {
                    tab.gone.remove(&key);
                    e.is_dir = attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
                    e.hidden = attributes & FILE_ATTRIBUTE_HIDDEN != 0;
                    e.size = if e.is_dir { 0 } else { *size };
                    e.modified = *modified;
                }
                Some(None) => {
                    tab.gone.insert(key);
                    (e.size, e.modified) = (0, 0);
                    missing.push(path);
                }
                None => {}
            }
        }
        tab.resort(folders_on_top);
        tab.refilter();
        tab.resummarize();
        if let (Some(side), Some(kept)) = (side, kept) {
            self.restore_view(side, kept);
        }
        // 同一個磁碟裡被別的程式改名、搬走的：用檔案識別碼找回來
        self.track_statuses(missing);
        self.sync_inspector();
    }

    /// 作用中的分頁是「專案」頁，而且選取的項目全部找不到
    pub(in crate::win) fn selection_gone(&self, side: Side) -> bool {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)).filter(|t| t.projects && !t.gone.is_empty()) else { return false };
        let selected = self.selected_entries(side);
        !selected.is_empty() && selected.iter().all(|e| tab.gone.contains(&paths::path_key(&e.full_path())))
    }

    /// 清單上淡化的列：隱藏項目、剪下的項目，和「專案」頁上找不到的
    pub(in crate::win) fn row_dimmed(&self, side: Side, index: usize) -> bool {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return false };
        tab.row(index).is_some_and(|e| self.dimmed(e) || (!tab.gone.is_empty() && tab.gone.contains(&paths::path_key(&e.full_path()))))
    }

    /// 「專案」頁不是資料夾，不能新增、貼上：說明原因，回傳是否擋下
    pub(in crate::win) fn refuse_in_projects(&mut self) -> bool {
        let yes = self.active_tab().is_some_and(|t| t.projects);
        if yes {
            self.set_footer(tr!("「專案」頁不能新增或貼上；請先回到資料夾", "You can't create or paste in Projects. Go back to a folder first.", "プロジェクトのページでは作成や貼り付けができません。フォルダーに戻ってください。").into());
        }
        yes
    }

    /// 雙擊找不到的項目：說明原因（不開啟）
    pub(in crate::win) fn explain_gone(&mut self) {
        self.show_error(gone_text());
    }

    /// 找不到的項目按右鍵：只能從專案移除
    pub(in crate::win) fn gone_menu(&mut self, side: Side, pt: POINT) {
        let items = vec![Cmd::new(id::REMOVE_PROJECT, tr!("從專案移除", "Remove from Projects", "プロジェクトから削除"), glyph::DELETE)];
        if let Some(Pick::Ours(cmd)) = shellmenu::popup(self.hwnd, &[Part::Ours(items)], None, true, &[], None, pt) {
            if cmd == id::REMOVE_PROJECT && self.active_side() == side {
                self.remove_from_projects(side);
            }
        }
    }

    fn remove_from_projects(&mut self, side: Side) {
        let items: Vec<String> = self.selected_entries(side).iter().map(Entry::full_path).collect();
        match self.status_change(|s| items.iter().fold(false, |changed, p| s.set(p, None) | changed)) {
            Ok(_) => self.set_footer(tr!("已從專案移除（檔案沒有動）", "Removed from Projects (nothing on disk was changed)", "プロジェクトから削除しました（ファイルは変更していません）").into()),
            Err(e) => self.show_error(&trf!("無法儲存狀態：{e}", "Couldn't save the status: {e}", "状態を保存できませんでした：{e}")),
        }
    }
}
