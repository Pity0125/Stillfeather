//! 檔案操作：新增資料夾、剪下／複製／貼上、複製到另一欄、刪除，背景執行與完成後的更新
//! （復原紀錄、搜尋結果拿掉不在的項目、分頁跟著被搬走的資料夾），以及開啟、內容、複製路徑、PowerShell 與常用位置。
//! 真正的檔案操作（IFileOperation）在 `fileops.rs`。

use super::*;
use crate::win::device;
use crate::win::foldernames::Why;

/// 檔案有沒有被其他程式開著（見 resolve_in_use）
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) enum InUse {
    /// 沒有被擋住（或找不到是哪個程式）：照常進行
    NotLocked,
    /// 被擋住過，使用者關掉檔案、結束程式或按了重試，現在沒被擋住了
    Released,
    /// 使用者選「略過」：這些項目（本身或裡面有檔案被佔用）不處理，其他照常
    Skip(Vec<String>),
    /// 使用者取消（或切換到那個程式去關檔案）
    Cancelled,
}

/// 「略過」之後還要處理的項目；沒有剩下的時候在狀態列說明，回傳 None
fn without_skipped(app: &mut App, sources: Vec<String>, skipped: &[String]) -> Option<Vec<String>> {
    let skipped: std::collections::HashSet<String> = skipped.iter().map(|p| paths::path_key(p)).collect();
    let rest: Vec<String> = sources.into_iter().filter(|s| !skipped.contains(&paths::path_key(s))).collect();
    if rest.is_empty() {
        app.set_footer(tr!("全部的項目都被其他程式使用中，沒有處理", "Every item is in use by another program; nothing was done", "すべての項目が別のプログラムで使用中のため、何も実行されませんでした").into());
        return None;
    }
    app.set_footer(trn!(skipped.len(); "已略過被佔用的 {} 個項目", "Skipped {} item in use", "Skipped {} items in use", "使用中の {} 項目をスキップしました", skipped.len()));
    Some(rest)
}

impl App {
    /// 批次重新命名（選多個項目按 F2）：對話方塊見 batchrename.rs。改好的記成一個復原操作，按一次 Ctrl+Z 全部改回來。
    pub(in crate::win) fn batch_rename(&mut self, side: Side, sel: Vec<usize>) {
        use feather_core::batchrename::{name_key, Item};
        if self.op_busy {
            self.set_footer(tr!("請等目前的檔案操作完成再重新命名", "Wait for the current file operation to finish before renaming", "現在のファイル操作が終わってから名前を変更してください").into());
            return;
        }
        let Some(id) = self.bound[side.index()] else { return };
        let Some(tab) = self.tabs.get(&id) else { return };
        let items: Vec<Item> = sel.iter().filter_map(|i| tab.row(*i)).map(|e| Item { dir: e.dir.to_string(), name: e.name.clone(), is_dir: e.is_dir }).collect();
        if items.len() < 2 {
            return;
        }
        if items.iter().any(|i| paths::is_device_path(&i.dir)) {
            self.set_footer(tr!("手機上的項目請一個一個重新命名", "Rename items on the device one at a time", "デバイス上の項目は 1 つずつ名前を変更してください").into());
            return;
        }
        // 清單上看得到的名稱（依資料夾）：新名稱和不在這批裡的項目同名時標出來
        let mut known: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
        for e in &tab.entries {
            known.entry(name_key(&e.dir)).or_default().insert(name_key(&e.name));
        }
        self.hide_preview();
        crate::win::crashlog::crumb("批次重新命名：開啟");
        let Some(pairs) = crate::win::batchrename::show(self.hwnd, items, known) else { return };
        crate::win::crashlog::crumb_value("批次重新命名：改名", pairs.len() as u64);
        self.apply_renames(pairs);
    }

    /// 改名（含復原）之後，側欄的釘選、自訂標籤和各資料夾記住的檢視、排序跟著換到新路徑。
    /// 只管改名，搬移不處理；沒有相關的路徑時不寫設定檔
    pub(in crate::win) fn follow_renames(&mut self, pairs: &[(String, String)]) {
        let names: HashMap<String, String> = pairs
            .iter()
            .filter(|(from, to)| !paths::is_device_path(from) && paths::parent(from).zip(paths::parent(to)).is_some_and(|(a, b)| paths::same_path(&a, &b)))
            .map(|(from, to)| (paths::path_key(from), paths::file_name(to).to_string()))
            .collect();
        if names.is_empty() {
            return;
        }
        let mut settings = self.settings.clone();
        let mut changed = false;
        for path in settings.favorites.iter_mut().chain(settings.bookmark_groups.iter_mut().flat_map(|(_, members)| members.iter_mut())) {
            if let Some(new) = paths::after_renames(path, &names) {
                *path = new;
                changed = true;
            }
        }
        if changed {
            match write_settings(&settings) {
                Ok(()) => {
                    self.settings = settings;
                    self.build_tree();
                    self.update_chrome();
                }
                Err(e) => self.show_error(&e),
            }
        }
        if self.views.renamed(&names) {
            if let Err(e) = write_folder_views(&self.views) {
                self.show_error(&e);
            }
        }
    }

    /// 一次改一批名稱（批次重新命名、「用裡面的檔名命名」）：一次 Ctrl+Z 全部改回來
    fn apply_renames(&mut self, pairs: Vec<(String, String)>) {
        self.sizes_stop(&pairs.iter().map(|p| p.0.as_str()).collect::<Vec<_>>());
        self.inspector.release_file();
        let results = fileops::rename_all(&pairs);
        let done: Vec<(String, String)> = pairs.iter().zip(&results).filter(|(_, r)| r.is_ok()).map(|(p, _)| p.clone()).collect();
        self.sizes_renamed(&done);
        // 先換搜尋結果（和「專案」頁）的列，狀態跟著搬時才認得同一列、選取留著
        self.rename_search_rows(&done);
        self.notes_moved(&done);
        self.follow_renames(&done);
        let errors: Vec<(&String, &String)> = pairs.iter().zip(&results).filter_map(|((from, _), r)| r.as_ref().err().map(|e| (from, e))).collect();
        if !done.is_empty() {
            self.record_renames(done.clone());
        }
        let targets: Vec<String> = done.iter().map(|(_, to)| to.clone()).collect();
        self.refresh_after_undo(&targets);
        if let Some((from, e)) = errors.first() {
            self.show_error(&trf!(
                "已重新命名 {} 個項目，{} 個無法重新命名。\n\n「{}」：{}",
                "Renamed {} items; {} couldn't be renamed.\n\n“{}”: {}",
                "{} 個の項目の名前を変更しました。{} 個は変更できませんでした。\n\n「{}」: {}",
                done.len(),
                errors.len(),
                paths::file_name(from),
                e
            ));
        } else {
            let n = done.len();
            self.set_footer(trn!(
                n;
                "已重新命名 {n} 個項目（按 Ctrl+Z 全部改回來）",
                "Renamed {n} item (press Ctrl+Z to undo)",
                "Renamed {n} items (press Ctrl+Z to undo all of them)",
                "{n} 個の項目の名前を変更しました（Ctrl+Zですべて元に戻す）"
            ));
        }
    }

    /// 搜尋結果不會重新搜尋：改過名的那幾列直接換名稱（改名和復原改名都要）
    pub(in crate::win) fn rename_search_rows(&mut self, pairs: &[(String, String)]) {
        let names: HashMap<String, String> = pairs.iter().map(|(from, to)| (paths::path_key(from), paths::file_name(to).to_string())).collect();
        for t in self.tabs.values_mut().filter(|t| t.search_mode) {
            let mut changed = false;
            // 改名的是上層的資料夾時，裡面找到的項目也要指到新的位置（不然雙擊打不開）。同一層的很多，算過的記下來
            let mut dirs: HashMap<std::sync::Arc<str>, Option<std::sync::Arc<str>>> = HashMap::new();
            for e in &mut t.entries {
                let new_name = names.get(&paths::path_key(&e.full_path()));
                let new_dir = dirs.entry(e.dir.clone()).or_insert_with(|| paths::after_renames(&e.dir, &names).map(Into::into));
                if let Some(name) = new_name {
                    e.name = name.clone();
                    e.media = None;
                    changed = true;
                }
                if let Some(dir) = new_dir {
                    e.dir = dir.clone();
                    changed = true;
                }
            }
            if changed {
                t.resummarize();
                t.refilter();
            }
        }
        let mut shown = false;
        for s in [Side::Left, Side::Right] {
            if self.bound[s.index()].and_then(|b| self.tabs.get(&b)).is_some_and(|t| t.search_mode) {
                // 沒選取的列只有文字，要連背景一起重畫，不然新舊名稱會疊在一起
                unsafe {
                    InvalidateRect(self.lists[s.index()], std::ptr::null(), 1);
                }
                shown = true;
            }
        }
        // 狀態列寫著選取項目的名稱，也換成新的
        if shown {
            self.update_selection_footer();
        }
    }

    /// 「用裡面的檔名命名」能用時（選取的都是資料夾、這裡能改名），回傳它們的完整路徑
    pub(in crate::win) fn folders_to_name(&self, side: Side) -> Option<Vec<String>> {
        let tab = self.bound[side.index()].and_then(|id| self.tabs.get(&id))?;
        let network = tab.path == paths::NETWORK_PAGE && !tab.search_mode;
        if tab.working() || tab.drives || tab.recycle.is_some() || network || paths::unc_server(&tab.path).is_some() {
            return None;
        }
        let selected = self.selected_entries(side);
        let folders = !selected.is_empty() && selected.iter().all(|e| e.is_dir && !paths::is_device_path(&e.dir) && !paths::is_root(&e.full_path()));
        folders.then(|| selected.iter().map(|e| e.full_path()).collect())
    }

    /// 右鍵「加到開始功能表」：在目前使用者的「開始功能表 › 程式集」放捷徑（選的是捷徑就複製那一份）。
    /// 固定到「開始」Windows 只讓檔案總管做，放進清單後由使用者自己按右鍵固定
    pub(in crate::win) fn add_to_start_menu(&mut self) {
        let side = self.active_side();
        let Some(e) = self.selected_entries(side).into_iter().next() else { return };
        let source = e.full_path();
        let shortcut = paths::extension_lower(&e.name) == "lnk";
        let stem = e.name.rsplit_once('.').map_or(e.name.as_str(), |(stem, _)| stem);
        let Some(programs) = fs::known_folder(&fs::FOLDERID_PROGRAMS) else {
            self.show_error(tr!("找不到開始功能表的資料夾。", "Couldn't find the Start menu folder.", "スタートメニューのフォルダーが見つかりません。"));
            return;
        };
        // 同名的捷徑指向同一個目標：已經在了；指向別的東西：另外編號，不蓋掉
        let target_of = |lnk: &str| super::super::recent::shortcut_target(lnk).map(|(target, _)| target);
        let target = if shortcut { target_of(&source) } else { Some(source.clone()) };
        let mut lnk = String::new();
        for n in 1..100 {
            let name = if n == 1 { format!("{stem}.lnk") } else { format!("{stem} ({n}).lnk") };
            lnk = paths::join(&programs, &name);
            if fs::attributes(&lnk).is_none() {
                break;
            }
            if target.as_deref().is_some_and(|t| target_of(&lnk).is_some_and(|there| paths::same_path(&there, t))) {
                self.set_footer(tr!("開始功能表裡已經有這個捷徑了", "Already in the Start menu", "スタートメニューに追加済みです").into());
                return;
            }
            lnk.clear();
        }
        let result = if lnk.is_empty() {
            Err(tr!("開始功能表裡同名的捷徑太多了。", "There are too many shortcuts with this name in the Start menu.", "スタートメニューに同じ名前のショートカットが多すぎます。").to_string())
        } else if shortcut {
            std::fs::copy(&source, &lnk).map(|_| ()).map_err(|e| trf!("無法加到開始功能表：{e}", "Couldn't add to the Start menu: {e}", "スタートメニューに追加できませんでした：{e}"))
        } else {
            super::super::recent::create_shortcut(&lnk, &source).map_err(|hr| trf!("無法加到開始功能表（0x{:08X}）。", "Couldn't add to the Start menu (0x{:08X}).", "スタートメニューに追加できませんでした（0x{:08X}）。", hr))
        };
        match result {
            Ok(()) => self.set_footer(tr!("已加到開始功能表，可在清單按右鍵固定", "Added to Start; right-click it there to pin", "スタートに追加しました（右クリックでピン留め）").into()),
            Err(e) => self.show_error(&e),
        }
    }

    /// 右鍵「用裡面的檔名命名」。一個資料夾：背景讀完直接進入改名、先填好；多個：先看對照表再改
    pub(in crate::win) fn name_from_files(&mut self) {
        let side = self.active_side();
        let id = self.active_tab_id();
        let Some(folders) = self.folders_to_name(side) else { return };
        if let [one] = folders.as_slice() {
            self.name_one_folder(id, one.clone());
            return;
        }
        if self.refuse_while_busy() {
            return;
        }
        self.naming = None;
        self.hide_preview();
        crate::win::crashlog::crumb_value("用裡面的檔名命名：開啟", folders.len() as u64);
        let Some(pairs) = crate::win::foldernames::show(self.hwnd, folders) else { return };
        // 裡面有檔案被其他程式開著的資料夾改不了：說出是哪個程式（見 locks.rs），略過的不改、其他照改
        let froms: Vec<String> = pairs.iter().map(|p| p.0.clone()).collect();
        let pairs = match self.resolve_in_use(&froms, froms.len() > 1) {
            InUse::Cancelled => return,
            InUse::Skip(skipped) => {
                let Some(rest) = without_skipped(self, froms, &skipped) else { return };
                pairs.into_iter().filter(|p| rest.contains(&p.0)).collect()
            }
            InUse::NotLocked | InUse::Released => pairs,
        };
        self.apply_renames(pairs);
    }

    /// 在背景讀一個資料夾裡的名稱；讀到後 [`App::folder_name_ready`]。新的一次取代還沒完成的上一次
    fn name_one_folder(&mut self, tab: TabId, path: String) {
        if let Some(previous) = self.naming.take() {
            previous.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.naming = Some(cancel.clone());
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let name = crate::win::foldernames::propose(&path, &cancel);
            let done = Box::into_raw(Box::new(FolderName { tab, path, cancel, name }));
            if unsafe { PostMessageW(hwnd, WM_APP_FOLDER_NAME, 0, done as LPARAM) } == 0 {
                drop(unsafe { Box::from_raw(done) });
            }
        });
    }

    /// 背景讀完了：還在同一個地方、只選著那個資料夾時，進入改名並填好；不能命名時在狀態列說原因
    pub(in crate::win) fn folder_name_ready(&mut self, done: FolderName) {
        if !self.naming.as_ref().is_some_and(|c| Arc::ptr_eq(c, &done.cancel)) {
            return;
        }
        self.naming = None;
        let FolderName { tab, path, name, .. } = done;
        let Some(side) = self.ws.side_of(tab).filter(|s| self.bound[s.index()] == Some(tab) && self.active_side() == *s) else { return };
        // 換了資料夾或選取就什麼都不做
        if self.selected_paths(side) != std::slice::from_ref(&path) {
            return;
        }
        let why = match name {
            Ok(name) => {
                // 正在改別的名稱、焦點在別處（打字、開著視窗或選單、切到別的程式）就不要跳出來
                let list = self.lists[side.index()];
                let idle = unsafe { GetFocus() == list && IsWindowEnabled(self.hwnd) != 0 && GetCapture() == 0 };
                if idle && self.renaming.is_none() {
                    self.edit_row_with(tab, &path, &name);
                }
                return;
            }
            Err(why) => why,
        };
        self.show_footer(match why {
            Why::Unreadable => tr!("讀不到這個資料夾", "Can't read this folder", "このフォルダーを読み取れません"),
            Why::Empty => tr!("這個資料夾是空的", "This folder is empty", "このフォルダーは空です"),
            Why::NoCommon => tr!("裡面的檔名沒有共同的部分", "The names inside have nothing in common", "中のファイル名に共通する部分がありません"),
            Why::Same => tr!("名稱已經一樣", "Already named that", "名前はすでに同じです"),
        });
    }

    /// 上一個檔案作業還沒完成時，貼上、刪除、新增資料夾等要說明原因（沒反應會讓人以為壞了）。回傳是否正在忙。
    pub(super) fn refuse_while_busy(&mut self) -> bool {
        if self.op_busy {
            self.set_footer_hot(tr!("上一個作業還在進行，完成後再試一次", "Another file operation is still running", "別のファイル操作がまだ実行中です").into());
        }
        self.op_busy
    }

    pub(super) fn new_folder(&mut self) {
        if self.refuse_in_recycle() || self.refuse_in_projects() || self.refuse_while_busy() {
            return;
        }
        let id = self.active_tab_id();
        let Some(tab) = self.tabs.get(&id) else { return };
        if tab.path.is_empty() || tab.working() {
            return;
        }
        let dir = tab.path.clone();
        if self.refuse_share_list(&dir) {
            return;
        }
        crate::win::crashlog::crumb("新增資料夾：建立");
        if paths::is_device_path(&dir) {
            match device::create_new_folder(&dir) {
                Ok(path) => {
                    if let Some(t) = self.tabs.get_mut(&id) {
                        t.pending_rename = true;
                    }
                    self.navigate(id, &dir, NavKind::NoHistory, vec![path]);
                }
                Err(e) => self.show_error(&trf!("無法新增資料夾：{e}", "Couldn't create the folder: {e}", "フォルダーを作成できませんでした：{e}")),
            }
            return;
        }
        match fileops::create_new_folder(&dir) {
            Ok(path) if self.tabs.get(&id).is_some_and(|t| t.search_mode) => {
                // 正在看搜尋結果：回到資料夾清單，讀好時選取並改名（同以前）
                crate::win::crashlog::crumb("新增資料夾：已建立，回到資料夾清單");
                self.record_created(&path, true);
                if let Some(t) = self.tabs.get_mut(&id) {
                    t.pending_rename = true;
                }
                self.navigate(id, &dir, NavKind::NoHistory, vec![path]);
            }
            Ok(path) => {
                crate::win::crashlog::crumb("新增資料夾：已建立，加進清單");
                self.record_created(&path, true);
                // 不重新讀取整個資料夾：直接把新資料夾加進清單、選取它，再（貼出訊息）進入改名
                self.add_new_item(id, &path);
                let msg = Box::into_raw(Box::new(NewItem { tab: Some(id), path, edit: true, created: false }));
                if unsafe { PostMessageW(self.hwnd, WM_APP_BEGIN_RENAME, 0, msg as LPARAM) } == 0 {
                    drop(unsafe { Box::from_raw(msg) });
                }
            }
            Err(e) => self.show_error(&trf!("無法新增資料夾：{e}", "Couldn't create the folder: {e}", "フォルダーを作成できませんでした：{e}")),
        }
    }

    /// 右鍵選單的「移到新資料夾…」：在目前的資料夾建一個新資料夾，把選取的項目搬進去（同一個資料夾底下，
    /// 直接改路徑，不經 Windows 的複製對話方塊），接著選取新資料夾並進入改名。記成一筆復原：按一次 Ctrl+Z
    /// 全部搬回來、刪掉資料夾（建好後馬上取的名字也算在同一筆，見 undo.rs）。
    pub(super) fn move_to_new_folder(&mut self) {
        if self.refuse_in_recycle() || self.refuse_while_busy() {
            return;
        }
        let side = self.active_side();
        let id = self.active_tab_id();
        let Some(tab) = self.tabs.get(&id) else { return };
        if tab.path.is_empty() || tab.working() || tab.search_mode || paths::is_device_path(&tab.path) {
            return;
        }
        let dir = tab.path.clone();
        if self.refuse_share_list(&dir) {
            return;
        }
        // 只搬直接在這個資料夾裡的項目
        let sources: Vec<String> = self.selected_paths(side).into_iter().filter(|p| paths::parent(p).is_some_and(|d| paths::same_path(&d, &dir))).collect();
        if sources.is_empty() {
            self.set_footer(tr!("請先選取要搬進新資料夾的項目", "First select the items to move into a new folder", "まず、新しいフォルダーに移動する項目を選択してください").into());
            return;
        }
        self.inspector.release_file();
        // 被其他程式開著的：先說出是哪個程式（見 locks.rs）；略過的不搬
        let sources = match self.resolve_in_use(&sources, sources.len() > 1) {
            InUse::Cancelled => return,
            InUse::Skip(skipped) => match without_skipped(self, sources, &skipped) {
                Some(rest) => rest,
                None => return,
            },
            InUse::NotLocked | InUse::Released => sources,
        };
        crate::win::crashlog::crumb("移到新資料夾");
        let folder = match self.common_name_of(id, &sources) {
            Some(name) => fileops::create_folder_named(&dir, &name),
            None => fileops::create_new_folder(&dir),
        };
        let folder = match folder {
            Ok(p) => p,
            Err(e) => {
                self.show_error(&trf!("無法新增資料夾：{e}", "Couldn't create the folder: {e}", "フォルダーを作成できませんでした：{e}"));
                return;
            }
        };
        let mut moved: Vec<String> = Vec::new();
        let mut failed: Vec<(String, String)> = Vec::new();
        self.sizes_stop(&sources);
        for src in &sources {
            let name = paths::file_name(src).to_string();
            match fileops::rename(src, &paths::join(&folder, &name)) {
                Ok(()) => moved.push(name),
                Err(e) => failed.push((src.clone(), e)),
            }
        }
        let renamed: Vec<(String, String)> = moved.iter().map(|n| (paths::join(&dir, n), paths::join(&folder, n))).collect();
        self.sizes_renamed(&renamed);
        self.notes_moved(&renamed);
        if moved.is_empty() {
            fileops::remove_empty_dir(&folder);
            let (src, e) = &failed[0];
            self.show_error(&trf!("無法移到新資料夾：{}：{e}", "Couldn't move to a new folder: {}: {e}", "新しいフォルダーに移動できませんでした：{}：{e}", paths::file_name(src)));
            return;
        }
        self.history.push(feather_core::undo::Action::NewFolder { dir: dir.clone(), folder: folder.clone(), names: moved.clone() });
        if let Some((src, e)) = failed.first() {
            self.set_footer(trf!("{} 個項目無法搬進去：{}：{e}", "{} items couldn't be moved in: {}: {e}", "{} 件を移動できませんでした：{}：{e}", failed.len(), paths::file_name(src)));
        }
        if let Some(t) = self.tabs.get_mut(&id) {
            t.pending_rename = true;
        }
        self.navigate(id, &dir, NavKind::NoHistory, vec![folder]);
    }

    /// 「移到新資料夾」的名稱：要搬的項目名稱的共同部分（只用清單上已經有的名稱，不多讀磁碟）。找不到，
    /// 或只搬一個資料夾（一定和它自己同名）時是 None
    fn common_name_of(&self, id: TabId, sources: &[String]) -> Option<String> {
        let tab = self.tabs.get(&id)?;
        let wanted: std::collections::HashSet<&str> = sources.iter().map(|p| paths::file_name(p)).collect();
        let items: Vec<_> = (0..tab.row_count()).filter_map(|i| tab.row(i)).filter(|e| wanted.contains(e.name.as_str())).collect();
        if matches!(items.as_slice(), [only] if only.is_dir) {
            return None;
        }
        feather_core::foldername::common_name(items.iter().filter(|e| !e.hidden).map(|e| (e.name.as_str(), e.is_dir)))
    }

    /// 把剛建立的項目加進分頁的清單（已經有了就不重複）。類型篩選會把它藏起來時換回「全部」。
    /// 回傳它在清單裡的列；分頁正在讀取、項目不在這個資料夾、讀不到項目時回傳 None。
    fn add_new_item(&mut self, id: TabId, path: &str) -> Option<usize> {
        self.reveal_path(id, path);
        let folders_on_top = self.settings.folders_on_top;
        let tab = self.tabs.get_mut(&id)?;
        if tab.loading || tab.search_mode || !paths::parent(path).is_some_and(|p| paths::same_path(&p, &tab.path)) {
            return None;
        }
        let find = |t: &Tab| (0..t.row_count()).find(|&i| t.row(i).is_some_and(|e| paths::same_path(&e.full_path(), path)));
        if let Some(i) = find(tab) {
            return Some(i);
        }
        if !tab.entries.iter().any(|e| paths::same_path(&e.full_path(), path)) {
            let mut entry = fs::entry_of(path)?;
            self.note_store.attach(std::slice::from_mut(&mut entry));
            tab.entries.push(entry);
            feather_core::sorting::sort_entries(&mut tab.entries, tab.sort_col, tab.desc, folders_on_top);
        }
        let entry = tab.entries.iter().find(|e| paths::same_path(&e.full_path(), path))?;
        // 篩選「圖片」時新增資料夾：換回「全部」，否則看不到正在改名的資料夾；搜尋框邊打邊篩的字同樣清掉
        let other_type = !tab.filter.matches(entry);
        let other_mark = !tab.matches_mark(entry);
        let other_name = !tab.matches_live(entry);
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
        tab.refilter();
        tab.resummarize();
        tab.pending_select = vec![path.to_string()];
        if let Some(side) = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id)) {
            self.refresh_list(side, true);
        }
        self.update_chrome();
        let tab = self.tabs.get(&id)?;
        find(tab)
    }

    /// [`WM_APP_BEGIN_RENAME`]：選取剛建立的項目，`edit` 時進入改名。清單還沒有它（Windows「新增 ▸」剛建立）
    /// 就補上；分頁還在讀取時交給讀取完成（`pending_rename`）。
    pub(super) fn begin_rename_new(&mut self, item: NewItem) {
        let NewItem { tab, path, edit, created } = item;
        crate::win::crashlog::crumb("改名新項目：收到要求");
        if created {
            self.record_created(&path, edit);
        }
        let parent = paths::parent(&path).unwrap_or_default();
        let shows = |a: &App, id: TabId| a.tabs.get(&id).is_some_and(|t| !t.search_mode && paths::same_path(&t.path, &parent));
        let id = match tab {
            Some(id) => Some(id),
            None => {
                let active = self.active_side();
                [active, active.other()]
                    .into_iter()
                    .filter(|&s| s == Side::Left || self.ws.dual)
                    .filter_map(|s| self.bound[s.index()])
                    .find(|&id| shows(self, id))
            }
        };
        let Some(id) = id.filter(|&id| shows(self, id)) else {
            crate::win::crashlog::crumb("改名新項目：沒有顯示它所在資料夾的分頁");
            return;
        };
        let Some(side) = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id)) else {
            crate::win::crashlog::crumb("改名新項目：分頁不在畫面上");
            return;
        };
        if self.tabs.get(&id).is_some_and(|t| t.loading) {
            // 正在讀取（例如右鍵選單命令後的重新整理）：讀好時選取並改名
            crate::win::crashlog::crumb("改名新項目：等資料夾讀取完成");
            if let Some(t) = self.tabs.get_mut(&id) {
                t.pending_select = vec![path];
                t.pending_rename = edit;
            }
            return;
        }
        let Some(index) = self.add_new_item(id, &path) else {
            crate::win::crashlog::crumb("改名新項目：清單裡找不到");
            return;
        };
        let list = self.lists[side.index()];
        if side != self.active_side() {
            self.activate(side);
        }
        unsafe {
            SetFocus(list);
        }
        crate::win::pane::select_only(list, index);
        if edit {
            send(list, LVM_EDITLABELW, index, 0);
            let editing = send(list, LVM_GETEDITCONTROL, 0, 0) != 0;
            crate::win::crashlog::crumb(if editing { "改名新項目：已進入編輯" } else { "改名新項目：清單沒有進入編輯" });
        }
    }

    /// 目前的位置是共用資料夾清單（`\\nas`）：這一層不能新增、貼上、搜尋。顯示原因並回傳 true。
    pub(in crate::win) fn refuse_share_list(&mut self, dir: &str) -> bool {
        if dir == paths::NETWORK_PAGE {
            self.set_footer(tr!("「網路」列出的是電腦和裝置，這裡不能新增、貼上或搜尋。請先開啟一台電腦的共用資料夾。", "Network lists computers and devices; you can't create, paste or search here. Open a shared folder on a computer first.", "「ネットワーク」にはコンピューターとデバイスが表示されます。ここでは新規作成、貼り付け、検索はできません。まずコンピューター上の共有フォルダーを開いてください。").into());
            return true;
        }
        let Some(server) = paths::unc_server(dir) else { return false };
        self.set_footer(trf!(
            "這裡列出 {server} 分享的資料夾，這一層不能新增、貼上或搜尋。請先開啟其中一個共用資料夾。",
            "This lists the folders {server} shares; you can't create, paste or search at this level. Open one of the shared folders first.",
            "ここには {server} が共有しているフォルダーが表示されます。この階層では作成、貼り付け、検索はできません。まず共有フォルダーのいずれかを開いてください。"
        ));
        true
    }

    pub(super) fn clipboard_files(&mut self, cut: bool) {
        if self.refuse_in_recycle() || self.refuse_in_network() {
            return;
        }
        let side = self.active_side();
        let files = self.selected_paths(side);
        self.clipboard_paths(files, cut);
    }

    /// 把指定的檔案或資料夾放上剪貼簿（清單的選取或側欄的資料夾）。
    pub(in crate::win) fn clipboard_paths(&mut self, files: Vec<String>, cut: bool) {
        if files.is_empty() {
            return;
        }
        let set = if files.iter().any(|f| paths::is_device_path(f)) {
            crate::win::clipboard::set_shell_items(self.hwnd, &files, cut)
        } else {
            crate::win::clipboard::set_files(self.hwnd, &files, cut)
        };
        match set {
            Ok(()) => {
                self.update_chrome();
                self.set_footer(trn!(files.len(); "已{} {} 個項目，請至目的地貼上", "{} {} item. Go to the destination and paste it.", "{} {} items. Go to the destination and paste them.", "{} {} 件。移動先で貼り付けてください。", if cut { tr!("剪下", "Cut", "切り取り") } else { tr!("複製", "Copied", "コピー済み") }, files.len()));
            }
            Err(e) => self.show_error(&e),
        }
    }

    pub(super) fn paste(&mut self) {
        if self.refuse_in_recycle() || self.refuse_in_projects() || self.refuse_while_busy() {
            return;
        }
        let Some(dest) = self.active_tab().filter(|t| !t.working() && !t.path.is_empty()).map(|t| t.path.clone()) else { return };
        if self.refuse_share_list(&dest) {
            return;
        }
        match crate::win::clipboard::get_files(self.hwnd) {
            Ok(Some((files, moving))) if !files.is_empty() => {
                let cut = moving.then(|| files.clone());
                if self.run_operation(if moving { OpKind::Move } else { OpKind::Copy }, files, Some(dest)) {
                    self.paste_cut = cut;
                }
            }
            Ok(_) => match crate::win::clipboard::shell_items() {
                // 在手機等虛擬資料夾裡複製的項目
                Some((items, moving)) => {
                    let kind = if moving { OpKind::Move } else { OpKind::Copy };
                    self.run_device_operation(kind, items.into_iter().map(device::Source::Pidl).collect(), Some(dest));
                }
                None if paths::is_device_path(&dest) => self.set_footer(tr!("手機上只能貼上檔案和資料夾", "Only files and folders can be pasted onto the device", "デバイスにはファイルとフォルダーだけを貼り付けられます").into()),
                // 沒有檔案：圖片或文字直接存成檔案
                None => self.paste_content(&dest),
            },
            Err(e) => self.show_error(&e),
        }
    }

    /// 剪貼簿裡沒有檔案、但有圖片或文字：存成檔案，選取它並進入改名。圖片存成「螢幕擷取畫面 2026-12-06 160212.png」
    /// （用 Win+Shift+S 截圖後直接貼進資料夾；剪貼簿有 PNG 就照原樣寫入，只有點陣圖時用 WIC 編碼），
    /// 一個網址存成網際網路捷徑（youtube.com.url），其他文字存成「貼上的文字 2026-12-06 160212.txt」（UTF-8）。
    fn paste_content(&mut self, dest: &str) {
        use crate::win::clipboard::Content;
        use feather_core::pastefile::{self, TextKind};
        let content = match crate::win::clipboard::content(self.hwnd) {
            Ok(Some(c)) => c,
            Ok(None) => {
                self.set_footer(tr!("剪貼簿是空的（沒有檔案、圖片或文字）", "The clipboard is empty (no files, images or text)", "クリップボードは空です（ファイル、画像、テキストがありません）").into());
                return;
            }
            Err(e) => {
                self.show_error(&e);
                return;
            }
        };
        let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe {
            GetLocalTime(&mut st);
        }
        let stamp = |prefix: &str| pastefile::stamped(prefix, st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
        // (檔名, 副檔名, 內容；圖片要編碼時內容是空的)
        let (base, ext, bytes, pixels) = match content {
            Content::Png(bytes) => (stamp(tr!("螢幕擷取畫面", "Screenshot", "スクリーンショット")), "png", bytes, None),
            Content::Dib(dib) => match pastefile::dib_to_bgra(&dib) {
                Some(p) => (stamp(tr!("螢幕擷取畫面", "Screenshot", "スクリーンショット")), "png", Vec::new(), Some(p)),
                None => {
                    self.show_error(tr!("剪貼簿裡的圖片格式不支援（只支援 24 與 32 位元的點陣圖）。", "The image format on the clipboard isn't supported (only 24- and 32-bit bitmaps are).", "クリップボード上の画像形式はサポートされていません（24 ビットおよび 32 ビットのビットマップのみ対応しています）。"));
                    return;
                }
            },
            Content::Text(text) => match pastefile::classify_text(&text) {
                TextKind::Url(url) => (pastefile::url_base_name(&url), "url", pastefile::url_file(&url).into_bytes(), None),
                TextKind::Text => (stamp(tr!("貼上的文字", "Pasted text", "貼り付けたテキスト")), "txt", pastefile::text_file(&text), None),
            },
        };
        crate::win::crashlog::crumb("貼上：剪貼簿內容存成檔案");
        // 先佔住名稱（已經有同名的就加上「 (2)」），再寫入內容
        let mut target = None;
        for n in 1..1000 {
            let path = paths::join(dest, &pastefile::candidate(&base, ext, n));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(paths::to_long_path(&path)) {
                Ok(f) => {
                    target = Some((path, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    self.show_error(&trf!("無法貼上：{e}", "Couldn't paste: {e}", "貼り付けできませんでした：{e}"));
                    return;
                }
            }
        }
        let Some((path, mut file)) = target else {
            self.show_error(tr!("無法決定檔案名稱。", "Couldn't pick a file name.", "ファイル名を決定できませんでした。"));
            return;
        };
        let written = match pixels {
            Some(p) => {
                drop(file);
                crate::win::wic::save_png(&path, &p)
            }
            None => {
                use std::io::Write;
                let r = file.write_all(&bytes).map_err(|e| e.to_string());
                drop(file);
                r
            }
        };
        if let Err(e) = written {
            let _ = std::fs::remove_file(paths::to_long_path(&path));
            self.show_error(&trf!("無法貼上：{e}", "Couldn't paste: {e}", "貼り付けできませんでした：{e}"));
            return;
        }
        let id = self.active_tab_id();
        self.set_footer(trf!("已把剪貼簿的內容存成「{}」", "Saved the clipboard as “{}”", "クリップボードを「{}」として保存しました", paths::file_name(&path)));
        if self.tabs.get(&id).is_some_and(|t| t.search_mode) {
            // 正在看搜尋結果：回到資料夾清單，讀好時選取並改名（同新增資料夾）
            if let Some(t) = self.tabs.get_mut(&id) {
                t.pending_rename = true;
            }
            self.navigate(id, dest, NavKind::NoHistory, vec![path]);
            return;
        }
        self.add_new_item(id, &path);
        let msg = Box::into_raw(Box::new(NewItem { tab: Some(id), path, edit: true, created: false }));
        if unsafe { PostMessageW(self.hwnd, WM_APP_BEGIN_RENAME, 0, msg as LPARAM) } == 0 {
            drop(unsafe { Box::from_raw(msg) });
        }
    }

    pub(super) fn copy_across(&mut self) {
        if self.refuse_in_recycle() || self.refuse_in_network() || self.refuse_while_busy() {
            return;
        }
        let side = self.active_side();
        let files = self.selected_paths(side);
        if files.is_empty() {
            self.set_footer(tr!("請先選取要複製的檔案或資料夾", "First select the files or folders to copy", "まず、コピーするファイルまたはフォルダーを選択してください").into());
            return;
        }
        if !self.ws.dual {
            self.open_dual();
            self.set_footer(tr!("已開啟雙欄；右欄讀取完成後請再按一次「複製到另一欄」", "Dual pane is on. Once the right pane finishes loading, click “Copy to the other pane” again", "2ペイン表示がオンになりました。右ペインの読み込みが終わったら、「もう一方のペインにコピー」をもう一度クリックしてください").into());
            return;
        }
        let other = side.other();
        let Some(dest_tab) = self.ws.current(other).and_then(|id| self.tabs.get(&id)) else { return };
        if dest_tab.loading || dest_tab.path.is_empty() {
            return;
        }
        if dest_tab.projects {
            self.set_footer(tr!("另一欄是專案頁，不能複製到那裡", "The other pane shows Projects, so nothing can be copied there", "もう一方のペインはプロジェクトのページのため、そこへコピーできません").into());
            return;
        }
        if dest_tab.recycle.is_some() {
            self.set_footer(tr!("另一欄是資源回收筒，不能複製到那裡", "The other pane shows the Recycle Bin, so nothing can be copied there", "もう一方のペインにはごみ箱が表示されているため、そこへコピーできません").into());
            return;
        }
        let dest = dest_tab.path.clone();
        self.run_operation(OpKind::Copy, files, Some(dest));
    }

    /// 刪除選取的項目：移到資源回收筒，`permanent` 時永久刪除。
    pub(super) fn delete_selection(&mut self, permanent: bool) {
        // 資源回收筒裡 Delete 和 Shift+Delete 都是永久刪除（和檔案總管相同）
        if self.active_in_recycle() {
            self.purge_selected();
            return;
        }
        if self.refuse_in_network() || self.refuse_while_busy() {
            return;
        }
        let side = self.active_side();
        if self.active_tab().is_none_or(|t| t.working()) {
            return;
        }
        let files = self.selected_paths(side);
        // 刪除後選取原本的下一個項目（沒有下一個就選上一個），鍵盤可以接著操作，與檔案總管相同。
        let next = self.row_after_selection(side);
        let tab = self.active_tab_id();
        if self.delete_paths(files, permanent) {
            self.after_delete = next.map(|p| (tab, p));
        }
    }

    /// 刪除指定的項目，回傳是否開始了刪除。
    /// - 移到資源回收筒：要不要先確認照 Windows 自己的設定（資源回收筒「內容」的「顯示刪除確認對話方塊」，
    ///   Windows 10／11 預設不確認）；完成後狀態列用重點色提示可以 Ctrl+Z 復原。
    /// - `permanent`（Shift+Delete、按住 Shift 點刪除）：一定確認，預設焦點在「取消」；不記錄復原。
    pub(in crate::win) fn delete_paths(&mut self, files: Vec<String>, permanent: bool) -> bool {
        if self.refuse_while_busy() || files.is_empty() {
            return false;
        }
        // 手機上的檔案沒有資源回收筒：一律永久刪除並確認
        let permanent = permanent || files.iter().any(|f| paths::is_device_path(f));
        let names: Vec<String> = files.iter().take(5).map(|f| paths::file_name(f).to_string()).collect();
        let more = if files.len() > 5 { trf!("\n…等 {} 個項目", "\n…and {} more", "\n…ほか{}件", files.len()) } else { String::new() };
        if permanent {
            let (heading, body) = if files.len() == 1 {
                (trf!("要永久刪除「{}」嗎？", "Permanently delete “{}”?", "「{}」を完全に削除しますか？", names[0]), tr!("不會放進資源回收筒，無法復原。", "It won't go to the Recycle Bin and can't be undone.", "ごみ箱には入らず、元に戻すことはできません。").to_string())
            } else {
                (
                    trf!("要永久刪除 {} 個項目嗎？", "Permanently delete {} items?", "{} 個の項目を完全に削除しますか？", files.len()),
                    trf!("{}{}\n\n不會放進資源回收筒，無法復原。", "{}{}\n\nThey won't go to the Recycle Bin and can't be undone.", "{}{}\n\nごみ箱には入らず、元に戻すことはできません。", names.join("\n"), more),
                )
            };
            if !dialog::confirm_danger(self.hwnd, &heading, &body, tr!("永久刪除", "Delete permanently", "完全に削除")) {
                return false;
            }
            return self.run_operation(OpKind::DeletePermanently, files, None);
        }
        if recycle_needs_confirm() {
            let (heading, body) = if files.len() == 1 {
                (trf!("要把「{}」移到資源回收筒嗎？", "Move “{}” to the Recycle Bin?", "「{}」をごみ箱へ移動しますか？", names[0]), tr!("之後仍可從資源回收筒還原。", "You can still restore it from the Recycle Bin later.", "後でごみ箱から復元できます。").to_string())
            } else {
                (trf!("要把 {} 個項目移到資源回收筒嗎？", "Move {} items to the Recycle Bin?", "{} 個の項目をごみ箱へ移動しますか？", files.len()), trf!("{}{}\n\n之後仍可從資源回收筒還原。", "{}{}\n\nYou can still restore them from the Recycle Bin later.", "{}{}\n\n後でごみ箱から復元できます。", names.join("\n"), more))
            };
            if !dialog::confirm(self.hwnd, Icon::Delete, &heading, &body, tr!("移到資源回收筒", "Move to Recycle Bin", "ごみ箱へ移動")) {
                return false;
            }
        }
        self.run_operation(OpKind::Delete, files, None)
    }

    /// 刪除、搬移或改名前：有檔案被其他程式開著、擋住這個操作時，說出是哪些程式（Windows 自己的訊息只說「在另一個程式中
    /// 開啟」，不說是哪個）。只算真的擋住的（見 locks.rs）；Stillfeather 自己的快速預覽開著那個檔案時先關掉預覽再看一次。
    ///
    /// 對話方塊一次列出所有擋住的程式（同名的程序併成一列），每個程式前面有勾選方塊：勾選要結束的，按「結束勾選的程式」
    /// （先再確認一次）；只有一個程式而且找得到視窗時可以「切換到」它去關檔案。`can_skip`（不只一個項目時）另有「略過」：
    /// 被佔用的項目（本身或裡面有檔案被佔用）全部不處理，其他照常；所有被佔用的項目一次列出，所以一個「略過」就是全部略過。
    pub(in crate::win) fn resolve_in_use(&mut self, items: &[String], can_skip: bool) -> InUse {
        use crate::win::inuse::{self, Answer, Ask};
        use crate::win::locks;
        let mut asked = false;
        let mut closed_preview = false;
        // 上一輪勾選的程式（重試、結束後再出現時保留勾選）
        let mut ticked: Vec<String> = Vec::new();
        loop {
            let (files, partial) = locks::locked_files(items);
            if files.is_empty() {
                return if asked { InUse::Released } else { InUse::NotLocked };
            }
            let lockers = locks::lockers(&files);
            if lockers.iter().any(|l| l.ours) && !closed_preview {
                crate::win::crashlog::crumb("使用中：Stillfeather 自己開著，先關掉預覽");
                self.hide_preview();
                closed_preview = true;
                // 預覽的工作程式要一下子才會停（每 25 毫秒檢查一次）
                std::thread::sleep(std::time::Duration::from_millis(120));
                continue;
            }
            // 找不到是哪個程式：交給 Windows 自己的訊息
            if lockers.is_empty() {
                return if asked { InUse::Released } else { InUse::NotLocked };
            }
            asked = true;
            // 被佔用的項目（本身被佔用，或資料夾裡有檔案被佔用）
            let blocked: Vec<String> = items.iter().filter(|it| files.iter().any(|f| paths::is_same_or_descendant(it, f))).cloned().collect();
            let skip = (can_skip && !blocked.is_empty()).then(|| {
                trn!(blocked.len(); "按「略過」就不處理被佔用的 {} 個項目，其他照常。", " Skip leaves the {} item in use alone and handles the rest.", " Skip leaves the {} items in use alone and handles the rest.", "「スキップ」を選ぶと、使用中の{}件はそのままにして、残りを処理します。", blocked.len())
            });
            let a = Ask { files: &files, partial, lockers: &lockers, skip, skip_all: false, ticked: &ticked, foreign_owner: false };
            let (answer, t) = inuse::ask(self.hwnd, &a);
            ticked = t;
            match answer {
                Answer::Switch(window, name) => {
                    bring_to_front(window);
                    self.set_footer(trf!("在「{}」關閉檔案後再試一次", "Close the file in “{}”, then try again", "「{}」のファイルを閉じてから、もう一度お試しください", name));
                    return InUse::Cancelled;
                }
                Answer::Again => {}
                Answer::Ended(all) => {
                    if !all {
                        self.set_footer(tr!("有些程式沒有結束（可能在等你存檔，或不回應）", "Some programs didn't close (they may be waiting for you to save, or not responding)", "一部のプログラムが終了しませんでした（保存を待っているか、応答していない可能性があります）").into());
                    }
                }
                Answer::Skip | Answer::SkipAll => return InUse::Skip(blocked),
                Answer::Retry => {}
                Answer::Cancel => return InUse::Cancelled,
            }
        }
    }

    /// 開始背景檔案作業；回傳是否真的開始了。移動不再先確認（剪下貼上、拖放都是明確的動作，
    /// 完成後狀態列提示可以 Ctrl+Z 復原）；目的地已有同名項目時 Windows 仍會詢問。
    fn run_operation(&mut self, kind: OpKind, sources: Vec<String>, dest: Option<String>) -> bool {
        if self.refuse_while_busy() || sources.is_empty() {
            return false;
        }
        if dest.as_deref().is_some_and(|d| self.refuse_share_list(d)) {
            return false;
        }
        // 手機等裝置：走殼層（win/device.rs）
        if sources.iter().any(|s| paths::is_device_path(s)) || dest.as_deref().is_some_and(paths::is_device_path) {
            if kind != OpKind::Copy && sources.iter().any(|s| paths::is_device_root(s)) {
                self.set_footer(tr!("手機本身不能刪除或移動；可以開啟它，管理裡面的檔案。", "The device itself can't be deleted or moved; open it to manage the files inside.", "デバイス自体は削除も移動もできません。開いて中のファイルを管理してください。").into());
                return false;
            }
            return self.run_device_operation(kind, sources.into_iter().map(device::Source::Path).collect(), dest);
        }
        // 共用資料夾本身（共用資料夾清單裡的一列）：要在那台電腦上管理
        if kind != OpKind::Copy && sources.iter().any(|s| paths::is_share_root(s)) {
            self.set_footer(tr!(
                "共用資料夾要在分享它的那台電腦上刪除、移動或改名；可以開啟它，管理裡面的檔案。",
                "Shared folders are deleted, moved or renamed on the computer that shares them; you can open one and manage the files inside.",
                "共有フォルダーの削除、移動、名前の変更は、共有しているコンピューターで行います。共有フォルダーを開いて、中のファイルを管理することはできます。"
            )
            .into());
            return false;
        }
        // 預覽元件開著的檔案先放開（它也在別的程序裡）
        if kind != OpKind::Copy {
            self.inspector.release_file();
        }
        // 刪除、搬移前：被其他程式開著的檔案先說出是哪個程式；略過的不處理
        let sources = if kind == OpKind::Copy {
            sources
        } else {
            match self.resolve_in_use(&sources, sources.len() > 1) {
                InUse::Cancelled => return false,
                InUse::Skip(skipped) => match without_skipped(self, sources, &skipped) {
                    Some(rest) => rest,
                    None => return false,
                },
                InUse::NotLocked | InUse::Released => sources,
            }
        };
        self.op_busy = true;
        self.set_footer(trn!(sources.len(); "正在{} {} 個項目…", "Starting to {} {} item…", "Starting to {} {} items…", "{} {} 項目を開始しています…", kind.verb(), sources.len()));
        self.prepare_undo(kind, &sources, dest.as_deref());
        self.notes_before_op(kind, &sources, dest.as_deref());
        if kind != OpKind::Copy {
            self.op_sources = sources.clone();
        }
        self.op_dest = if kind == OpKind::Move { dest.clone() } else { None };
        self.paste_guard = dest.as_deref().map(|d| self.selections_showing(d)).unwrap_or_default();
        // 資料夾大小：來源裡不能開著（搬移、刪除），做完把改到的地方重算
        self.sizes_op_started(&sources, transfer_changes(&sources, dest.as_deref()));
        fileops::start(kind, sources, dest, self.hwnd);
        true
    }

    /// 手機等裝置的檔案作業（走 win/device.rs，Windows 的進度視窗）：不記復原、備註，也不算資料夾大小
    fn run_device_operation(&mut self, kind: OpKind, sources: Vec<device::Source>, dest: Option<String>) -> bool {
        if self.refuse_while_busy() || sources.is_empty() {
            return false;
        }
        self.op_busy = true;
        self.set_footer(trn!(sources.len(); "正在{} {} 個項目…", "Starting to {} {} item…", "Starting to {} {} items…", "{} {} 項目を開始しています…", kind.verb(), sources.len()));
        if kind != OpKind::Copy {
            self.op_sources = sources.iter().filter_map(|s| if let device::Source::Path(p) = s { Some(p.clone()) } else { None }).collect();
        }
        self.op_dest = if kind == OpKind::Move { dest.clone() } else { None };
        self.paste_guard = dest.as_deref().map(|d| self.selections_showing(d)).unwrap_or_default();
        device::start(kind, sources, dest, self.hwnd);
        true
    }

    /// 畫面上顯示著 `dir` 的分頁和它們目前選取的項目
    fn selections_showing(&self, dir: &str) -> Vec<(TabId, Vec<String>)> {
        self.ws
            .visible_sides()
            .iter()
            .filter_map(|s| self.ws.current(*s))
            .filter(|id| self.tabs.get(id).is_some_and(|t| !t.search_mode && paths::same_path(&t.path, dir)))
            .map(|id| (id, self.bound_selection_paths(id)))
            .collect()
    }

    /// 分頁清單最上面那一列的項目（重新讀取後捲回原位用）
    pub(in crate::win) fn top_row_path(&self, id: TabId) -> Option<String> {
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id))?;
        let top = usize::try_from(send(self.lists[side.index()], LVM_GETTOPINDEX, 0, 0)).ok()?;
        self.tabs.get(&id)?.row(top).map(|e| e.full_path())
    }

    /// 搜尋結果中已被移走或刪除的項目：從結果拿掉（搜尋結果不會重新讀取資料夾）。
    fn drop_gone_search_results(&mut self, sources: &[String]) {
        // 沒有搜尋分頁時不必逐一檢查來源還在不在（一次可能有上萬個）
        if sources.is_empty() || !self.tabs.values().any(|t| t.search_mode) {
            return;
        }
        let gone: std::collections::HashSet<String> =
            sources.iter().filter(|p| fs::attributes(p).is_none()).map(|p| paths::trim_end_sep(p).to_lowercase()).collect();
        if gone.is_empty() {
            return;
        }
        for side in [Side::Left, Side::Right] {
            let Some(id) = self.bound[side.index()] else { continue };
            let Some(tab) = self.tabs.get_mut(&id) else { continue };
            if !tab.search_mode {
                continue;
            }
            let before = tab.entries.len();
            tab.retain_entries(|e| !gone.contains(&e.full_path().to_lowercase()));
            if tab.entries.len() != before {
                tab.resummarize();
                tab.refilter();
                self.refresh_list(side, true);
            }
        }
        // 沒顯示在畫面上的搜尋分頁也一併更新
        for tab in self.tabs.values_mut().filter(|t| t.search_mode) {
            let before = tab.entries.len();
            tab.retain_entries(|e| !gone.contains(&e.full_path().to_lowercase()));
            if tab.entries.len() != before {
                tab.resummarize();
                tab.refilter();
            }
        }
    }

    pub(super) fn on_file_op(&mut self, report: OpReport) {
        self.op_busy = false;
        // 資料夾大小、磁碟空間都可能變了
        self.sizes_op_finished();
        self.refresh_drive_space(true);
        self.recheck_leaf_arrows();
        let sources = std::mem::take(&mut self.op_sources);
        let dest = self.op_dest.take();
        let paste_cut = self.paste_cut.take();
        let paste_guard = std::mem::take(&mut self.paste_guard);
        let after_delete = self.after_delete.take();
        if !report.undo {
            // 剪下貼上完成：清空剪貼簿，避免再貼一次
            if let Some(files) = paste_cut.filter(|_| report.kind == OpKind::Move && report.completed > 0) {
                crate::win::clipboard::clear_cut_files(self.hwnd, &files);
            }
            self.drop_gone_search_results(&sources);
        }
        // 從側欄刪除的資料夾：不在了就把節點拿掉
        if let Some((item, path)) = self.pending_tree_delete.take() {
            if !fs::is_dir(&path) && self.nodes.get(&item).is_some_and(|n| paths::eq_ignore_case(&n.path, &path)) {
                send(self.tree, TVM_DELETEITEM, 0, item);
                self.nodes.remove(&item);
            }
        }
        // 備註跟著真的完成的項目走（在重新讀取資料夾之前）
        if report.undo {
            self.notes_after_undo();
        } else {
            self.notes_after_op(&report.created);
        }
        // 剛貼上的項目：等待期間使用者換了選取就不搶走（長時間複製時正在挑別的檔案）
        let pasted = !report.created.is_empty()
            && !paste_guard.is_empty()
            && paste_guard.iter().all(|(id, was)| paths::same_path_set(&self.bound_selection_paths(*id), was));
        // 這次記下幾個可以 Ctrl+Z 的（0 個時訊息不提 Ctrl+Z：例如合併資料夾、或衝突時兩個都保留）
        let mut undoable = 0;
        let select = if report.undo {
            std::mem::take(&mut self.undo_select)
        } else {
            undoable = self.finish_undo_record();
            match after_delete {
                // 只在刪除時所在的分頁還顯示著同一個資料夾時選取（refresh_after_undo 依資料夾比對）
                Some((tab, path)) if report.kind.is_delete() && self.tabs.contains_key(&tab) => vec![path],
                _ if pasted => report.created.clone(),
                _ => Vec::new(),
            }
        };
        // 貼上後：捲動位置照舊，貼上的項目不在畫面上才捲過去
        let tops: Vec<(TabId, Option<String>)> = if pasted { paste_guard.iter().map(|(id, _)| (*id, self.top_row_path(*id))).collect() } else { Vec::new() };
        self.refresh_after_undo(&select);
        for (id, top) in tops {
            if let Some(t) = self.tabs.get_mut(&id).filter(|t| t.loading && !t.pending_select.is_empty()) {
                t.pending_history = Some(HistoryView { selected: Vec::new(), focused: None, top, reveal: true });
            }
        }
        // 顯示的資料夾被刪掉或搬走的分頁（含隱藏的）：改顯示還在的位置。復原時不跳回原處。
        if !report.undo && report.completed > 0 {
            self.follow_moved_or_deleted(report.kind, &sources, dest.as_deref());
        }
        self.update_chrome();
        if report.undo {
            self.set_footer(trf!(
                "已復原{} · 還原 {} 項{}", "Undid {} · restored {}{}", "{}を元に戻しました · {} 個を復元しました{}",
                report.kind.verb(),
                report.completed,
                if report.skipped > 0 { trf!(" · {} 項無法還原", " · {} couldn't be restored", " · {}件を復元できませんでした", report.skipped) } else { String::new() }
            ));
        } else if report.completed > 0 && report.skipped == 0 && report.errors.is_empty() && !report.cancelled {
            // 全部完成：一句話說清楚做了什麼；可以復原的用重點色顯示幾秒（刪除、移動不再先確認）
            let n = report.completed;
            match report.kind {
                OpKind::Delete => self.set_footer_hot(trn!(n; "已把 {} 個項目移到資源回收筒 · Ctrl+Z 可復原", "Moved {} item to the Recycle Bin · Ctrl+Z to undo", "Moved {} items to the Recycle Bin · Ctrl+Z to undo", "{} 個の項目をごみ箱へ移動しました · Ctrl+Zで元に戻せます", n)),
                OpKind::Move if undoable > 0 => self.set_footer_hot(trn!(n; "已移動 {} 個項目 · Ctrl+Z 可復原", "Moved {} item · Ctrl+Z to undo", "Moved {} items · Ctrl+Z to undo", "{} 個の項目を移動しました · Ctrl+Zで元に戻せます", n)),
                OpKind::Move => self.set_footer(trn!(n; "已移動 {} 個項目", "Moved {} item", "Moved {} items", "{} 個の項目を移動しました", n)),
                OpKind::DeletePermanently => self.set_footer(trn!(n; "已永久刪除 {} 個項目", "Permanently deleted {} item", "Permanently deleted {} items", "{} 個の項目を完全に削除しました", n)),
                OpKind::Copy => self.set_footer(trn!(n; "已複製 {} 個項目", "Copied {} item", "Copied {} items", "{}個の項目をコピーしました", n)),
            }
        } else {
            let can_undo = undoable > 0 && report.completed > 0 && matches!(report.kind, OpKind::Delete | OpKind::Move);
            let text = trf!(
                "{}{} · 完成 {} 項 · 略過 {} 項 · 錯誤 {} 項{}", "{1} {0} · {2} done · {3} skipped · {4} errors{5}", "{1} {0} · 完了 {2} 件 · スキップ {3} 件 · エラー {4} 件{5}",
                report.kind.verb(),
                if report.cancelled { tr!("已取消", "Cancelled", "キャンセル済み") } else { tr!("結束", "Finished", "完了") },
                report.completed,
                report.skipped,
                report.errors.len(),
                if can_undo { tr!(" · Ctrl+Z 可復原", " · Ctrl+Z to undo", " · Ctrl+Zで元に戻す") } else { "" }
            );
            if can_undo {
                self.set_footer_hot(text);
            } else {
                self.set_footer(text);
            }
        }
        if !report.errors.is_empty() {
            let mut text: Vec<String> = report.errors.iter().take(8).cloned().collect();
            if report.errors.len() > 8 {
                text.push(trf!("…等 {} 項", "…and {} more", "…ほか {} 件", report.errors.len()));
            }
            let heading = if report.undo {
                trn!(report.errors.len(); "復原{}時有 {} 個項目沒有還原", "Undo {0}: {1} item wasn't restored", "Undo {0}: {1} items weren't restored", "{0}を元に戻す際、{1} 個の項目を復元できませんでした", report.kind.verb(), report.errors.len())
            } else {
                trn!(report.errors.len(); "{}時有 {} 個項目沒有完成", "{1} item didn't finish ({0})", "{1} items didn't finish ({0})", "{1} 件が完了しませんでした（{0}）", report.kind.verb(), report.errors.len())
            };
            dialog::Spec::new(Icon::Warning, &heading).body(&text.join("\n")).width(500).show(self.hwnd);
        }
    }

    /// 刪除或移動完成後：顯示的資料夾（或它的上層）被刪掉或搬走的分頁改顯示還在的位置——刪除時是最近一個
    /// 還在的上層，移動時跟到新位置（`watch::redirect_after_op`）。包含隱藏的分頁；搜尋結果另外處理。
    /// 顯示中的分頁直接前往；隱藏的分頁只改路徑、清空內容、保持過期，切回時讀取並在狀態列說明。
    /// 要在 refresh_after_undo 之後呼叫：它會重新讀取顯示中分頁原本的路徑，晚一步才不會蓋掉這裡的導覽。
    fn follow_moved_or_deleted(&mut self, kind: OpKind, sources: &[String], dest: Option<&str>) {
        if kind == OpKind::Copy || sources.is_empty() {
            return;
        }
        let visible: Vec<TabId> = self.ws.visible_sides().iter().filter_map(|s| self.ws.current(*s)).collect();
        let ids: Vec<TabId> = self.tabs.iter().filter(|(_, t)| !t.search_mode && !t.path.is_empty()).map(|(id, _)| *id).collect();
        for id in ids {
            let Some(old) = self.tabs.get(&id).map(|t| t.path.clone()) else { continue };
            let Some(target) = feather_core::watch::redirect_after_op(&old, kind, sources, dest, fs::is_dir) else { continue };
            let source = sources.iter().find(|s| paths::is_same_or_descendant(s, &old)).map_or(String::new(), |s| paths::tab_title(s));
            let went_up = paths::is_same_or_descendant(&target, &old);
            let note = match (went_up, kind) {
                (false, _) => trf!("「{}」已移到「{}」，分頁跟著過去", "“{}” was moved to “{}”; the tab followed it", "「{}」が「{}」に移動されました。タブも追随しました", source, paths::tab_title(dest.unwrap_or(&target))),
                (true, OpKind::Move) => trf!("「{}」已被移走，改為顯示「{}」", "“{}” was moved away, so “{}” is shown instead", "「{}」が移動されたため、代わりに「{}」を表示しています", source, paths::tab_title(&target)),
                (true, _) => trf!("「{}」已被刪除，改為顯示「{}」", "“{}” was deleted, so “{}” is shown instead", "「{}」が削除されたため、代わりに「{}」を表示しています", source, paths::tab_title(&target)),
            };
            crate::win::crashlog::crumb("檔案操作後：分頁顯示的資料夾已不在，改顯示還在的位置");
            if visible.contains(&id) {
                self.set_footer(note);
                self.navigate(id, &target, NavKind::NoHistory, vec![]);
            } else if let Some(t) = self.tabs.get_mut(&id) {
                t.path = target.clone();
                t.requested = target;
                t.entries.clear();
                t.scores.clear();
                t.refilter();
                t.resummarize();
                t.view = ViewState::default();
                t.stale = true;
                t.notice = Some(note);
            }
        }
    }

    /// 檔案操作或復原之後重新讀取畫面上的分頁；`select` 所在資料夾的分頁會選取這些項目。
    pub(in crate::win) fn refresh_after_undo(&mut self, select: &[String]) {
        for side in self.ws.visible_sides().to_vec() {
            let Some(id) = self.ws.current(side) else { continue };
            let Some(tab) = self.tabs.get(&id) else { continue };
            if tab.search_mode {
                // 資源回收筒：刪除、復原、還原之後內容變了
                if tab.recycle.is_some() {
                    self.show_recycle(id);
                }
                continue;
            }
            let here: Vec<String> = select
                .iter()
                .filter(|p| paths::parent(p).is_some_and(|d| paths::eq_ignore_case(paths::trim_end_sep(&d), paths::trim_end_sep(&tab.path))))
                .cloned()
                .collect();
            if here.is_empty() {
                self.refresh_tab(id);
            } else {
                let dir = tab.path.clone();
                self.navigate(id, &dir, NavKind::NoHistory, here);
            }
        }
        // 隱藏中的分頁切回時再讀取。
        let visible: Vec<TabId> = self.ws.visible_sides().iter().filter_map(|s| self.ws.current(*s)).collect();
        for (id, t) in self.tabs.iter_mut() {
            if !visible.contains(id) && !t.path.is_empty() {
                t.stale = true;
            }
        }
    }

    pub(super) fn properties(&mut self) {
        let side = self.active_side();
        // 焦點在側欄或磁碟卡片（Alt+Enter）：顯示那個資料夾或磁碟
        let focus = unsafe { GetFocus() };
        let pointed = if focus == self.tree { self.tree_caret_path() } else { self.focused_drive(focus) };
        if pointed.is_none() && self.refuse_in_recycle() {
            return;
        }
        // 清單裡選了好幾個：和檔案總管一樣開「全部項目」的內容（隱藏、唯讀等套用到每一個）
        let selected = if pointed.is_none() { self.selected_paths(side) } else { Vec::new() };
        if selected.len() > 1 && fileops::show_multi_properties(self.hwnd, &selected) {
            return;
        }
        let target = pointed
            .or_else(|| selected.into_iter().next())
            .or_else(|| self.active_tab().map(|t| t.path.clone()).filter(|p| !p.is_empty()));
        if let Some(p) = target.filter(|p| p != paths::NETWORK_PAGE) {
            fileops::show_properties(self.hwnd, &p);
        }
    }

    pub(super) fn copy_path(&mut self) {
        if self.refuse_in_recycle() {
            return;
        }
        let side = self.active_side();
        let mut files = self.selected_paths(side);
        if files.is_empty() {
            if let Some(p) = self.active_tab().map(|t| t.path.clone()).filter(|p| !p.is_empty()) {
                files.push(p);
            }
        }
        if files.is_empty() {
            return;
        }
        let text: Vec<String> = files.iter().map(|f| paths::friendly(f)).collect();
        match crate::win::clipboard::set_text(self.hwnd, &text.join("\r\n")) {
            Ok(()) => {
                self.update_chrome();
                self.set_footer(tr!("已複製路徑", "Path copied", "パスをコピーしました").into());
            }
            Err(e) => self.show_error(&e),
        }
    }

    pub(super) fn open_in_new_tab(&mut self) {
        if self.refuse_in_recycle() {
            return;
        }
        let side = self.active_side();
        let Some(entry) = self.selected_entries(side).into_iter().next() else { return };
        let path = if entry.is_dir { entry.full_path() } else { entry.dir.to_string() };
        if paths::is_network_device(&path) {
            self.open_network_device(&path);
            return;
        }
        self.open_tab(side, &path);
    }

    /// 清單右鍵選單的「在這裡開啟 PowerShell 視窗」：選了一個資料夾時開在它裡面，否則開在目前的資料夾
    pub(super) fn open_powershell_here(&mut self) {
        if self.refuse_in_recycle() {
            return;
        }
        let side = self.active_side();
        let entries = self.selected_entries(side);
        let folder = match entries.as_slice() {
            [e] if e.is_dir => Some(e.full_path()),
            _ => self.active_tab().filter(|t| !t.search_mode && !t.path.is_empty()).map(|t| t.path.clone()),
        };
        if let Some(folder) = folder.filter(|f| !paths::is_device_path(f)) {
            self.open_powershell(&folder);
        }
    }

    pub(in crate::win) fn open_powershell(&mut self, folder: &str) {
        if let Err(e) = crate::win::fileops::open_powershell(self.hwnd, folder) {
            self.show_error(&e);
        }
    }

    pub(super) fn open_location(&mut self) {
        let side = self.active_side();
        let Some(entry) = self.selected_entries(side).into_iter().next() else { return };
        let id = self.active_tab_id();
        // 資源回收筒：開原本的資料夾（項目還沒還原，那裡沒有可以選取的）
        if self.active_in_recycle() {
            let folder = feather_core::recyclebin::shown_dir(&entry.dir).to_string();
            self.navigate(id, &folder, NavKind::Normal, vec![]);
            return;
        }
        self.navigate(id, &entry.dir, NavKind::Normal, vec![entry.full_path()]);
    }

    pub(in crate::win) fn open_selection(&mut self, side: Side) {
        // 選擇器：資料夾就進去，檔案就選定（不用預設程式開啟）
        if self.picker_mode() {
            self.picker_activate(side);
            return;
        }
        let Some(tab) = self.ws.current(side).and_then(|id| self.tabs.get(&id)) else { return };
        if tab.loading {
            return;
        }
        let projects = tab.projects;
        // 「專案」頁上找不到的項目：說明原因
        if projects && self.selected_count(side) == 1 && self.selection_gone(side) {
            self.explain_gone();
            return;
        }
        // 資源回收筒裡的項目不直接開啟，也不會一按就還原：打開預覽（裡面有「還原」按鈕）
        if tab.recycle.is_some() {
            self.open_quicklook(side, false);
            return;
        }
        let entries = self.selected_entries(side);
        let Some(entry) = entries.first().cloned() else { return };
        if entries.len() > 1 {
            self.open_many(side, entries);
            return;
        }
        // 資料夾和資料夾的捷徑都在原分頁打開
        // 「專案」頁剛打開時資料夾或檔案是照副檔名猜的（還沒讀到）：本機的直接問一次
        let is_dir = if projects && fs::on_local_drive(&entry.full_path()) { fs::is_dir(&entry.full_path()) } else { entry.is_dir };
        let folder = if is_dir { Some(entry.full_path()) } else { crate::win::recent::folder_target(&entry.full_path()) };
        if let Some(folder) = folder {
            let id = self.ws.current(side).unwrap_or(0);
            self.navigate(id, &folder, NavKind::Normal, vec![]);
        } else if paths::is_device_path(&entry.full_path()) {
            self.copy_from_device(vec![entry.full_path()], false);
        } else if let Err(e) = fileops::shell_open(self.hwnd, &entry.full_path()) {
            if let Some(t) = self.ws.current(side).and_then(|id| self.tabs.get_mut(&id)) {
                t.status = trf!("無法完成：{e}", "Couldn't complete: {e}", "完了できませんでした：{e}");
            }
            self.update_chrome();
        }
    }

    /// 選了多個項目按 Enter（或雙擊）：檔案全部用預設程式開啟，資料夾各開一個新分頁；
    /// 與檔案總管相同，超過 15 個先確認。
    fn open_many(&mut self, side: Side, entries: Vec<Entry>) {
        const ASK_ABOVE: usize = 15;
        if entries.len() > ASK_ABOVE {
            let heading = trf!("要開啟 {} 個項目嗎？", "Open {} items?", "{} 個の項目を開きますか？", entries.len());
            let body = tr!("每個檔案都會用預設程式開啟，資料夾會各開一個新分頁。", "Each file opens in its default app, and each folder opens in a new tab.", "各ファイルは既定のアプリで開き、各フォルダーは新しいタブで開きます。");
            if !dialog::confirm(self.hwnd, Icon::Question, &heading, body, tr!("全部開啟", "Open all", "すべて開く")) {
                return;
            }
        }
        let mut failed: Vec<String> = Vec::new();
        let mut folders: Vec<String> = entries.iter().filter(|e| e.is_dir).map(|e| e.full_path()).collect();
        // 手機上的檔案一次複製到電腦再開
        let (device_files, local): (Vec<&Entry>, Vec<&Entry>) = entries.iter().filter(|e| !e.is_dir).partition(|e| paths::is_device_path(&e.dir));
        if !device_files.is_empty() {
            self.copy_from_device(device_files.iter().map(|e| e.full_path()).collect(), false);
        }
        for e in local {
            if let Some(folder) = crate::win::recent::folder_target(&e.full_path()) {
                folders.push(folder);
            } else if let Err(err) = fileops::shell_open(self.hwnd, &e.full_path()) {
                failed.push(trf!("{}：{err}", "{}: {err}", "{}：{err}", e.name));
            }
        }
        for folder in folders {
            if paths::is_network_device(&folder) {
                self.open_network_device(&folder);
            } else {
                self.open_tab(side, &folder);
            }
        }
        if !failed.is_empty() {
            let mut text: Vec<String> = failed.iter().take(8).cloned().collect();
            if failed.len() > 8 {
                text.push(trf!("…等 {} 項", "…and {} more", "…ほか {} 件", failed.len()));
            }
            dialog::Spec::new(Icon::Warning, &trn!(failed.len(); "有 {} 個項目無法開啟", "{} item couldn't be opened", "{} items couldn't be opened", "{} 件を開けませんでした", failed.len())).body(&text.join("\n")).width(500).show(self.hwnd);
        }
        self.update_chrome();
    }

    /// 手機上的檔案要先複製到電腦：開啟（`pick` 為 false），或當成選取視窗選好的檔案
    pub(in crate::win) fn copy_from_device(&mut self, files: Vec<String>, pick: bool) {
        self.set_footer(tr!("正在從手機複製…", "Copying from the device…", "デバイスからコピーしています…").into());
        let owner = self.hwnd;
        std::thread::spawn(move || {
            let result = device::copy_to_computer(&files, owner);
            crate::win::app::post(WorkerMsg::DeviceCopied { result, pick });
        });
    }

    /// 複製好了（見 copy_from_device）。取消時 `result` 是空的錯誤訊息
    pub(in crate::win) fn on_device_copied(&mut self, result: Result<Vec<String>, String>, pick: bool) {
        if let Some(p) = self.picker.as_mut() {
            p.copying = false;
        }
        match result {
            Ok(files) if pick => self.picker_accept(files),
            Ok(files) => {
                self.set_footer(tr!("開啟的是複製到電腦暫存區的檔案，改了要自己複製回手機", "A temporary copy on this PC was opened; copy it back to the device if you change it", "このPC上の一時コピーが開かれました。変更した場合はデバイスにコピーし直してください").into());
                for f in &files {
                    if let Err(e) = fileops::shell_open(self.hwnd, f) {
                        self.show_error(&e);
                        break;
                    }
                }
            }
            Err(e) if e.is_empty() => self.set_footer(tr!("已取消", "Cancelled", "キャンセル済み").into()),
            Err(e) => self.show_error(&e),
        }
    }

    pub(in crate::win) fn add_favorites(&mut self, candidates: Vec<String>) {
        self.pin_to_group(candidates, None);
    }

    pub(in crate::win) fn pin_to_group(&mut self, candidates: Vec<String>, group: Option<&str>) {
        if candidates.iter().any(|p| paths::is_device_path(p)) {
            self.set_footer(tr!("手機裡的資料夾不能釘選到側欄", "Folders on a device can't be pinned to the sidebar", "デバイス上のフォルダーはサイドバーにピン留めできません").into());
            return;
        }
        let mut settings = self.settings.clone();
        let mut added = 0;
        let mut ignored = 0;
        for p in candidates {
            let p = paths::trim_end_sep(&p).to_string();
            // 網路上的電腦（`\\nas`）不是檔案系統裡的資料夾，照樣可以釘選（點一下列出它分享的資料夾）
            if paths::unc_server(&p).is_none() && (!fs::is_dir(&p) || !paths::is_fully_qualified(&p)) {
                ignored += 1;
                continue;
            }
            if !settings.favorites.iter().any(|f| paths::eq_ignore_case(f, &p)) {
                if settings.favorites.len() >= feather_core::settings::MAX_FAVORITES {
                    ignored += 1;
                    continue;
                }
                settings.favorites.push(p.clone());
            } else if group.is_none() {
                // 已經釘選、放在某個標籤裡：拖到「常用位置」就移回常用位置
                if settings.group_of(&p).is_some() {
                    settings.move_bookmark(&p, None);
                    added += 1;
                }
                continue;
            }
            if let Some(group) = group {
                for (name, members) in &mut settings.bookmark_groups {
                    members.retain(|f| !paths::eq_ignore_case(f, &p));
                    if name == group { members.push(p.clone()); }
                }
            }
            added += 1;
        }
        if added > 0 {
            if let Err(e) = write_settings(&settings) {
                self.show_error(&e);
                return;
            }
            self.settings = settings;
            self.build_tree();
        }
        self.update_chrome();
        let skipped = if ignored > 0 { trf!("，{ignored} 個不是資料夾或已達上限", "; {ignored} weren't folders or the limit was reached", "；{ignored}件はフォルダーでないか、上限に達しました") } else { String::new() };
        self.set_footer(match group {
            Some(name) => trn!(added; "已把 {added} 個資料夾放進「{name}」{skipped}", "Added {added} folder to “{name}”{skipped}", "Added {added} folders to “{name}”{skipped}", "「{name}」に{added}個のフォルダーを追加しました{skipped}"),
            None => trn!(added; "已釘選 {added} 個資料夾到常用位置{skipped}", "Pinned {added} folder to Favorites{skipped}", "Pinned {added} folders to Favorites{skipped}", "{added} 個のフォルダーをお気に入りにピン留めしました{skipped}"),
        });
    }

    pub(in crate::win) fn remove_favorite(&mut self, path: &str) {
        self.remove_favorites(&[path.to_string()]);
    }

    /// 從常用位置取消釘選（資料夾本身不動）。
    pub(in crate::win) fn remove_favorites(&mut self, targets: &[String]) {
        let mut settings = self.settings.clone();
        let before = settings.favorites.len();
        settings.favorites.retain(|f| !targets.iter().any(|t| paths::eq_ignore_case(f, paths::trim_end_sep(t))));
        for (_, members) in &mut settings.bookmark_groups {
            members.retain(|p| !targets.iter().any(|t| paths::eq_ignore_case(p, paths::trim_end_sep(t))));
        }
        let removed = before - settings.favorites.len();
        if removed > 0 {
            if let Err(e) = write_settings(&settings) {
                self.show_error(&e);
                return;
            }
            self.settings = settings;
            self.build_tree();
            self.update_chrome();
            self.set_footer(trn!(removed; "已從常用位置取消釘選 {removed} 個資料夾（資料夾本身沒有刪除）", "Unpinned {removed} folder from Favorites (the folder itself wasn't deleted)", "Unpinned {removed} folders from Favorites (the folders themselves weren't deleted)", "お気に入りから {removed} 個のフォルダーのピン留めを外しました（フォルダー自体は削除されていません）"));
        }
    }

    /// 這個資料夾是否已釘選在常用位置。
    pub(in crate::win) fn is_pinned(&self, path: &str) -> bool {
        let p = paths::trim_end_sep(path);
        self.settings.favorites.iter().any(|f| paths::eq_ignore_case(f, p))
    }
}
