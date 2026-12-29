//! 備註（見 feather_core::notes）和狀態（見 feather_core::status）：讀寫 `notes.json`、`status.json`、
//! 掛到清單上、右鍵的「新增備註」，以及在 Stillfeather 裡改名、搬移、複製、刪除時讓它們跟著走
//! （複製只帶備註，不帶狀態）。
//!
//! 主視窗、分出去的視窗、選擇器可能同時開著：每次改都在鎖定下重讀檔案、套上這一次的改動再寫回。

use super::{settings_path, write_atomic, App, TIMER_NOTES, WM_APP_TRACKED};
use crate::win::sys::*;
use crate::win::util::invalidate;
use crate::win::{dialog, filekey, fileops, fs};
use feather_core::entry::Entry;
use feather_core::notes::{self, Landed, Notes};
use feather_core::paths;
use feather_core::plan::{OpKind, Stamp};
use feather_core::sorting;
use feather_core::status::{self, Statuses};
use feather_core::undo::Action;
use std::collections::HashSet;
use std::time::SystemTime;

/// 拖放交給 Windows 後，最多等多久讓它搬完（毫秒）
const WAIT_MS: u64 = 10 * 60 * 1000;

#[derive(Default)]
pub(in crate::win) struct NoteStore {
    pub notes: Notes,
    pub statuses: Statuses,
    /// 讀到的檔案（修改時間, 大小）：別的視窗改過就重讀
    mark: Option<(SystemTime, u64)>,
    status_mark: Option<(SystemTime, u64)>,
    /// 背景的複製、搬移、刪除開始時記下的
    op: Option<Op>,
    /// 背景的復原做完要拿回備註、狀態的
    undoing: Option<Action>,
    /// 拖放交給 Windows、還沒搬完（或複製完）的，與等到什麼時候（GetTickCount64）
    waiting: Vec<(Transfer, u64)>,
    /// 背景查找中（一次一個執行緒），與排隊等著查的路徑（見 filekey.rs）
    tracking: bool,
    queued: Vec<String>,
}

enum Op {
    Transfer(Transfer),
    Delete { items: Vec<String>, permanent: bool },
}

/// 一個有備註或狀態（本身或裡面）的來源
struct Source {
    path: String,
    is_dir: bool,
    /// 開始前的大小與修改時間
    stamp: Stamp,
}

/// 搬移或複製到 `dest`
pub(in crate::win) struct Transfer {
    sources: Vec<Source>,
    dest: String,
    /// 開始前 `dest` 裡就有的名稱（`paths::fold_case`）
    existing: HashSet<String>,
    moving: bool,
}

/// `dir` 裡的名稱（讀不到時是空的）
fn names_in(dir: &str) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(paths::to_long_path(dir)) else { return Vec::new() };
    read.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

impl Transfer {
    fn new(sources: Vec<String>, dest: &str, moving: bool) -> Transfer {
        let existing = names_in(dest).iter().map(|n| paths::fold_case(n)).collect();
        let sources = sources.into_iter().filter_map(|path| fileops::stat(&path).map(|(is_dir, stamp)| Source { path, is_dir, stamp })).collect();
        Transfer { sources, dest: dest.to_string(), existing, moving }
    }

    /// 開始之後才出現在目的地的項目（完整路徑）
    fn new_in_dest(&self) -> Vec<String> {
        names_in(&self.dest).into_iter().filter(|n| !self.existing.contains(&paths::fold_case(n))).map(|n| paths::join(&self.dest, &n)).collect()
    }

    /// 已經到了目的地的：回傳（來源, 到了之後的路徑），並從清單拿掉。
    /// `created`：直接用名字對不到時，目的地裡可能是它的項目
    fn landed(&mut self, created: &dyn Fn(&Transfer) -> Vec<String>) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        let mut rest = Vec::new();
        for s in std::mem::take(&mut self.sources) {
            // 移動：來源還在原處就是還沒搬（或略過了）
            let to = if self.moving && fs::attributes(&s.path).is_some() { None } else { self.arrived(&s, created) };
            match to {
                Some(to) => pairs.push((s.path, to)),
                None => rest.push(s),
            }
        }
        self.sources = rest;
        pairs
    }

    fn arrived(&self, s: &Source, created: &dyn Fn(&Transfer) -> Vec<String>) -> Option<String> {
        let name = paths::file_name(&s.path);
        let direct = paths::join(&self.dest, name);
        if !paths::same_path(&direct, &s.path) {
            if let Some((is_dir, stamp)) = fileops::stat(&direct) {
                // 原本沒有同名的；同名資料夾併在一起；或同名檔案被這一個蓋掉
                if is_dir == s.is_dir && (!self.existing.contains(&paths::fold_case(name)) || is_dir || stamp == s.stamp) {
                    return Some(direct);
                }
            }
        }
        // Windows 自動改了名字（「名稱 (2)」「名稱 - 複製」）
        let landed: Vec<Landed> = created(self)
            .into_iter()
            .filter(|p| !paths::same_path(p, &s.path))
            .filter_map(|path| fileops::stat(&path).map(|(is_dir, stamp)| Landed { path, is_dir, stamp }))
            .collect();
        notes::landed_as(&s.path, s.is_dir, s.stamp, &landed).map(|i| landed[i].path.clone())
    }
}

/// 依路徑記、存成一個檔案的資料（備註、狀態）
pub(in crate::win) trait Stored: Default {
    const FILE_NAME: &'static str;
    /// 超過這個大小的檔案不讀
    const MAX_FILE_BYTES: u64;
    fn too_large() -> &'static str;
    fn parse(text: &str) -> Result<Self, String>;
    fn text(&self) -> String;
}

impl Stored for Notes {
    const FILE_NAME: &'static str = notes::FILE_NAME;
    const MAX_FILE_BYTES: u64 = notes::MAX_FILE_BYTES;
    fn too_large() -> &'static str {
        tr!("備註檔太大。", "The notes file is too large.", "メモファイルが大きすぎます。")
    }
    fn parse(text: &str) -> Result<Notes, String> {
        Notes::from_json(text)
    }
    fn text(&self) -> String {
        self.to_json()
    }
}

impl Stored for Statuses {
    const FILE_NAME: &'static str = status::FILE_NAME;
    const MAX_FILE_BYTES: u64 = status::MAX_FILE_BYTES;
    fn too_large() -> &'static str {
        tr!("狀態檔太大。", "The status file is too large.", "状態ファイルが大きすぎます。")
    }
    fn parse(text: &str) -> Result<Statuses, String> {
        Statuses::from_json(text)
    }
    fn text(&self) -> String {
        self.to_json()
    }
}

/// 設定檔旁的資料檔
fn data_path<T: Stored>() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, T::FILE_NAME))
}

fn mark_of(path: &str) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// 檔案的文字；沒有檔案是 None
fn read_text<T: Stored>(path: &str) -> Result<Option<String>, String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(m) if m.len() > T::MAX_FILE_BYTES => Err(T::too_large().into()),
        Ok(_) => std::fs::read_to_string(path).map(Some).map_err(|e| e.to_string()),
    }
}

/// 鎖定下重讀、套上 `change`、有變就寫回。回傳最新的內容與有沒有改。看不懂的檔案先備份成 `.bak` 再重寫
fn update_file<T: Stored>(path: &str, change: impl FnOnce(&mut T) -> bool) -> Result<(T, bool), String> {
    let dir = paths::parent(path).ok_or(tr!("檔案位置無效。", "Invalid file location.", "ファイルの場所が無効です。"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(format!("{path}.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let mut current = match read_text::<T>(path)? {
        None => T::default(),
        Some(text) => match T::parse(&text) {
            Ok(n) => n,
            Err(e) => {
                std::fs::copy(path, format!("{path}.bak")).map_err(|_| e)?;
                T::default()
            }
        },
    };
    let changed = change(&mut current);
    if changed {
        write_atomic(path, &current.text())?;
    }
    Ok((current, changed))
}

/// 啟動時讀一個資料檔：回傳內容、檔案的樣子，看不懂時的說明
fn load_file<T: Stored>() -> (T, Option<(SystemTime, u64)>, Option<String>) {
    let Ok(path) = data_path::<T>() else { return (T::default(), None, None) };
    let mark = mark_of(&path);
    match read_text::<T>(&path).and_then(|t| t.map_or_else(|| Ok(T::default()), |t| T::parse(&t))) {
        Ok(data) => (data, mark, None),
        Err(e) => (T::default(), mark, Some(e)),
    }
}

/// 檔案和上次讀的不一樣時重讀。回傳有沒有換
fn reload_file<T: Stored>(data: &mut T, mark: &mut Option<(SystemTime, u64)>) -> bool {
    let Ok(path) = data_path::<T>() else { return false };
    let now = mark_of(&path);
    if now == *mark {
        return false;
    }
    let Ok(text) = read_text::<T>(&path) else { return false };
    let Ok(new) = text.map_or_else(|| Ok(T::default()), |t| T::parse(&t)) else { return false };
    *data = new;
    *mark = now;
    true
}

impl NoteStore {
    /// 啟動時讀進來；讀不懂時回傳說明（檔案留著，下次寫之前會先備份）
    pub(in crate::win) fn load() -> (NoteStore, Option<String>) {
        let (notes, mark, notes_error) = load_file::<Notes>();
        let (statuses, status_mark, status_error) = load_file::<Statuses>();
        let errors: Vec<String> = [notes_error.map(|e| trf!("備註讀取失敗：{e}", "Couldn't read your notes: {e}", "メモを読み取れませんでした：{e}")), status_error.map(|e| trf!("狀態讀取失敗：{e}", "Couldn't read your statuses: {e}", "状態を読み取れませんでした：{e}"))]
            .into_iter()
            .flatten()
            .collect();
        let store = NoteStore { notes, statuses, mark, status_mark, ..NoteStore::default() };
        (store, (!errors.is_empty()).then(|| errors.join(" ")))
    }

    /// 把備註和狀態掛到清單的每一列上。回傳有沒有任何一列變了
    pub(in crate::win) fn attach(&self, entries: &mut [Entry]) -> bool {
        let notes = self.notes.attach(entries);
        let statuses = self.statuses.attach(entries);
        notes || statuses
    }
}

impl App {
    /// 別的視窗改過備註檔、狀態檔：重讀並更新畫面
    pub(in crate::win) fn notes_reload(&mut self) {
        let notes = reload_file(&mut self.note_store.notes, &mut self.note_store.mark);
        let statuses = reload_file(&mut self.note_store.statuses, &mut self.note_store.status_mark);
        if notes || statuses {
            self.refresh_notes();
        }
    }

    /// 改備註並存檔，接著更新畫面
    pub(in crate::win) fn notes_change(&mut self, change: impl FnOnce(&mut Notes) -> bool) -> Result<bool, String> {
        let path = data_path::<Notes>()?;
        let (notes, changed) = update_file(&path, change)?;
        self.note_store.mark = mark_of(&path);
        self.note_store.notes = notes;
        self.refresh_notes();
        Ok(changed)
    }

    /// 改狀態並存檔，接著更新畫面
    pub(in crate::win) fn status_change(&mut self, change: impl FnOnce(&mut Statuses) -> bool) -> Result<bool, String> {
        let path = data_path::<Statuses>()?;
        let (statuses, changed) = update_file(&path, change)?;
        self.note_store.status_mark = mark_of(&path);
        self.note_store.statuses = statuses;
        self.refresh_notes();
        Ok(changed)
    }

    /// 跟著檔案走（改名、搬移、刪除之後）：和這些項目有關時才改檔案
    fn notes_follow(&mut self, relevant: bool, change: impl FnOnce(&mut Notes) -> bool) {
        if !relevant {
            return;
        }
        if let Err(e) = self.notes_change(change) {
            self.set_footer(trf!("備註沒有存進去：{e}", "Your notes couldn't be saved: {e}", "メモを保存できませんでした：{e}"));
        }
    }

    fn status_follow(&mut self, relevant: bool, change: impl FnOnce(&mut Statuses) -> bool) {
        if !relevant {
            return;
        }
        if let Err(e) = self.status_change(change) {
            self.set_footer(trf!("狀態沒有存進去：{e}", "Your statuses couldn't be saved: {e}", "状態を保存できませんでした：{e}"));
        }
    }

    pub(in crate::win) fn notes_moved(&mut self, pairs: &[(String, String)]) {
        self.notes_reload();
        let relevant = pairs.iter().any(|(from, _)| self.note_store.notes.any_under(from));
        self.notes_follow(relevant, |n| n.moved(pairs));
        let relevant = pairs.iter().any(|(from, _)| self.note_store.statuses.any_under(from));
        self.status_follow(relevant, |s| s.moved(pairs));
        // 搬到別的磁碟會換識別碼：重新記
        if relevant {
            let paths = self.note_store.statuses.paths_under(pairs.iter().map(|(_, to)| to.as_str()));
            self.track_statuses(paths);
        }
    }

    fn notes_copied(&mut self, pairs: &[(String, String)]) {
        self.notes_reload();
        let relevant = pairs.iter().any(|(from, _)| self.note_store.notes.any_under(from));
        self.notes_follow(relevant, |n| n.copied(pairs));
    }

    /// 刪到資源回收筒（`permanent`：永久刪除）的項目
    pub(in crate::win) fn notes_deleted(&mut self, items: &[String], permanent: bool) {
        self.notes_reload();
        let relevant = items.iter().any(|p| self.note_store.notes.any_under(p));
        self.notes_follow(relevant, |n| if permanent { n.removed(items) } else { n.trashed(items) });
        let relevant = items.iter().any(|p| self.note_store.statuses.any_under(p));
        self.status_follow(relevant, |s| if permanent { s.removed(items) } else { s.trashed(items) });
    }

    /// 從資源回收筒拿回來的項目
    pub(in crate::win) fn notes_restored(&mut self, items: &[String]) {
        self.notes_reload();
        let relevant = items.iter().any(|p| self.note_store.notes.has_binned(p));
        self.notes_follow(relevant, |n| n.restored(items));
        let relevant = items.iter().any(|p| self.note_store.statuses.has_binned(p));
        self.status_follow(relevant, |s| s.restored(items));
        if relevant {
            let paths = self.note_store.statuses.paths_under(items.iter().map(String::as_str));
            self.track_statuses(paths);
        }
    }

    /// 在背景查這些設了狀態的項目（見 filekey.rs）：記下檔案識別碼；原處沒有的用識別碼找新位置
    pub(in crate::win) fn track_statuses(&mut self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        self.note_store.queued.extend(paths);
        self.start_tracking();
    }

    /// 啟動、匯入之後：全部查一次
    pub(in crate::win) fn track_all_statuses(&mut self) {
        let all = self.note_store.statuses.records().map(|(path, _)| path.to_string()).collect();
        self.track_statuses(all);
    }

    /// 開著的資料夾裡少了設了狀態的項目（別的程式改名、搬走了）
    pub(in crate::win) fn track_missing(&mut self, dir: &str, entries: &[Entry]) {
        let missing = self.note_store.statuses.missing_in(dir, entries);
        self.track_statuses(missing);
    }

    fn start_tracking(&mut self) {
        if self.note_store.tracking || self.note_store.queued.is_empty() {
            return;
        }
        let mut queued = std::mem::take(&mut self.note_store.queued);
        queued.sort();
        queued.dedup();
        let statuses = &self.note_store.statuses;
        let checks: Vec<filekey::Check> = queued.into_iter().filter_map(|path| statuses.record(&path).map(|r| filekey::Check { path, file: r.file })).collect();
        if checks.is_empty() {
            return;
        }
        self.note_store.tracking = true;
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let found = Box::into_raw(Box::new(filekey::check(checks)));
            if unsafe { PostMessageW(hwnd, WM_APP_TRACKED, 0, found as LPARAM) } == 0 {
                drop(unsafe { Box::from_raw(found) });
            }
        });
    }

    /// 背景查完了：存下識別碼，搬走的把狀態（和備註）跟過去
    pub(in crate::win) fn statuses_tracked(&mut self, found: Vec<filekey::Found>) {
        self.note_store.tracking = false;
        self.notes_reload();
        let mut keys = Vec::new();
        let mut moved = Vec::new();
        for f in found {
            match f {
                filekey::Found::Key(path, key) => keys.push((path, key)),
                // 找到的位置自己已經有狀態：以它自己的為準
                filekey::Found::Moved(from, to) if self.note_store.statuses.get(&to).is_none() => moved.push((from, to)),
                filekey::Found::Moved(..) => {}
            }
        }
        self.status_follow(!keys.is_empty(), |s| keys.iter().fold(false, |changed, (path, key)| s.set_file(path, Some(*key)) | changed));
        if !moved.is_empty() {
            self.notes_moved(&moved);
        }
        self.start_tracking();
    }

    /// 掛到所有分頁的清單上，有變的重畫（依備註、狀態、到期日排序的重排）
    fn refresh_notes(&mut self) {
        let folders_on_top = self.settings.folders_on_top;
        let by_data = |col: usize| matches!(col, sorting::COL_NOTE | sorting::COL_STATUS | sorting::COL_DUE);
        let mut changed = Vec::new();
        for (id, tab) in self.tabs.iter_mut() {
            if tab.recycle.is_none() && !tab.projects && self.note_store.attach(&mut tab.entries) {
                changed.push((*id, tab.sort_col, tab.desc));
            }
        }
        let any = !changed.is_empty();
        for (id, col, desc) in changed {
            let shown = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
            // 依狀態篩選中：改了狀態的項目要跟著出現、消失，篩選籤的數字也要重算
            let filtered = self.tabs.get(&id).is_some_and(|t| t.mark_filter.is_some());
            if filtered {
                let kept = shown.map(|side| self.keep_view(side));
                if let Some(t) = self.tabs.get_mut(&id) {
                    if by_data(col) {
                        t.resort(folders_on_top);
                    }
                    t.refilter();
                    t.resummarize();
                }
                if let (Some(side), Some(kept)) = (shown, kept) {
                    self.restore_view(side, kept);
                    self.fit_columns(side);
                }
                continue;
            }
            match shown {
                Some(side) if by_data(col) => self.sort_to(side, col, desc),
                Some(side) => {
                    // 清單有沒有備註、狀態決定欄位，並排、內容檢視還決定每格幾行
                    self.fit_columns(side);
                    invalidate(self.lists[side.index()]);
                }
                None => {
                    if let Some(t) = self.tabs.get_mut(&id).filter(|_| by_data(col)) {
                        t.resort(folders_on_top);
                        t.refilter();
                    }
                }
            }
        }
        // 側欄的「專案」出現或消失；「專案」頁要加減列、重排，另外處理
        self.sync_projects_node();
        self.projects_changed();
        if any || self.tabs.values().any(|t| t.projects) {
            // 「狀態」篩選籤出現或消失、狀態列的選取說明
            invalidate(self.chips);
            self.sync_action_labels();
            let info = self.compute_footer_info(self.active_side());
            if self.set_footer_info(info) {
                self.invalidate_footer();
            }
        }
        // 預覽窗格的「備註」「狀態」
        self.sync_inspector();
    }

    /// 右鍵「新增備註／編輯備註」：選了多個時寫同一則
    pub(in crate::win) fn edit_note(&mut self) {
        let side = self.active_side();
        if self.active_in_recycle() {
            return;
        }
        let entries = self.selected_entries(side);
        if entries.is_empty() {
            self.set_footer(tr!("請先選取要寫備註的檔案或資料夾", "First select the files or folders to add a note to", "まず、メモを追加するファイルまたはフォルダーを選択してください").into());
            return;
        }
        self.notes_reload();
        let items: Vec<String> = entries.iter().map(Entry::full_path).collect();
        let first = self.note_store.notes.get(&items[0]).map(str::to_string);
        let same = items.iter().all(|p| self.note_store.notes.get(p) == first.as_deref());
        let current = if same { first.unwrap_or_default() } else { String::new() };
        let what = match entries.as_slice() {
            [e] => trf!("「{}」", "“{}”", "「{}」", e.name),
            _ => trf!("{} 個項目（原本的備註會換成這一則）", "{} items (their notes are replaced with this one)", "{} 件（既存のメモはこのメモに置き換えられます）", entries.len()),
        };
        let body = trf!("{what}\n只記在 Stillfeather，不改檔名和內容。留空就拿掉。", "{what}\nKept only in Stillfeather; the file isn't changed. Leave empty to remove.", "{what}\nStillfeather内にのみ保持され、ファイルは変更されません。削除するには空欄にしてください。");
        let heading = if self.any_noted(&entries) { tr!("編輯備註", "Edit note", "メモを編集") } else { tr!("新增備註", "Add note", "メモを追加") };
        let (button, fields) = dialog::Spec::new(dialog::Icon::Info, heading)
            .body(&body)
            .fields(vec![dialog::Field::Text { label: tr!("備註", "Note", "メモ").into(), value: current, cue: String::new() }])
            .buttons(vec![dialog::Button::primary(1, tr!("確定", "OK", "OK")), dialog::Button::normal(2, tr!("取消", "Cancel", "キャンセル"))], 2)
            .show_form(self.hwnd);
        let Some(dialog::FieldValue::Text(text)) = fields.into_iter().next() else { return };
        let text = notes::clean(&text);
        // 按取消；或幾個項目原本的備註不一樣、什麼都沒打就按確定（不要把各自的備註清掉）
        if button != 1 || (!same && text.is_empty()) {
            return;
        }
        let write = |n: &mut Notes| {
            let mut changed = false;
            for p in &items {
                changed |= n.set(p, &text);
            }
            changed
        };
        match self.notes_change(write) {
            Ok(false) => {}
            Ok(true) => self.set_footer(if text.is_empty() { tr!("已拿掉備註", "Note removed", "メモを削除しました") } else { tr!("已儲存備註", "Note saved", "メモを保存しました") }.into()),
            Err(e) => self.show_error(&trf!("無法儲存備註：{e}", "Couldn't save the note: {e}", "メモを保存できませんでした：{e}")),
        }
    }

    /// 選取的項目裡有沒有已經寫了備註的（右鍵選單的文字用）
    pub(in crate::win) fn any_noted(&self, items: &[Entry]) -> bool {
        items.iter().any(|e| e.note.is_some())
    }

    // ---- 背景的複製、搬移、刪除

    /// 開始前記下和備註、狀態有關的來源
    pub(in crate::win) fn notes_before_op(&mut self, kind: OpKind, sources: &[String], dest: Option<&str>) {
        self.note_store.op = None;
        self.notes_reload();
        let noted = self.noted(sources);
        if noted.is_empty() {
            return;
        }
        self.note_store.op = if kind.is_delete() {
            Some(Op::Delete { items: noted, permanent: kind == OpKind::DeletePermanently })
        } else {
            dest.map(|d| Op::Transfer(Transfer::new(noted, d, kind == OpKind::Move)))
        };
    }

    /// 做完了：只跟著真的完成的走。`created`：目的地新出現或蓋掉的項目
    pub(in crate::win) fn notes_after_op(&mut self, created: &[String]) {
        match self.note_store.op.take() {
            None => {}
            Some(Op::Delete { items, permanent }) => {
                let gone: Vec<String> = items.into_iter().filter(|p| fs::attributes(p).is_none()).collect();
                self.notes_deleted(&gone, permanent);
            }
            Some(Op::Transfer(mut t)) => {
                let pairs = t.landed(&|_| created.to_vec());
                if t.moving {
                    self.notes_moved(&pairs);
                } else {
                    self.notes_copied(&pairs);
                }
            }
        }
    }

    /// 背景的復原開始前
    pub(in crate::win) fn notes_before_undo(&mut self, action: &Action) {
        self.note_store.undoing = Some(action.clone());
    }

    /// 背景的復原做完：搬回去、還原的項目拿回備註和狀態
    pub(in crate::win) fn notes_after_undo(&mut self) {
        match self.note_store.undoing.take() {
            Some(Action::Move { items, .. }) => {
                let back: Vec<(String, String)> =
                    items.into_iter().filter(|(original, moved)| fs::attributes(original).is_some() && fs::attributes(moved).is_none()).map(|(original, moved)| (moved, original)).collect();
                self.notes_moved(&back);
            }
            Some(Action::Recycle { items, .. }) => {
                let back: Vec<String> = items.into_iter().filter(|p| fs::attributes(p).is_some()).collect();
                self.notes_restored(&back);
            }
            _ => {}
        }
    }

    // ---- 拖放交給 Windows（可能在背景才搬完）

    /// 來源裡有備註或狀態（本身或裡面）的
    fn noted(&self, sources: &[String]) -> Vec<String> {
        let (notes, statuses) = (&self.note_store.notes, &self.note_store.statuses);
        if notes.is_empty() && statuses.is_empty() {
            return Vec::new();
        }
        sources.iter().filter(|p| notes.any_under(p) || statuses.any_under(p)).cloned().collect()
    }

    /// 放下之前記下有備註、狀態的來源（None：都沒有，什麼都不用做）
    pub(in crate::win) fn notes_before_drop(&mut self, sources: &[String], dest: &str) -> Option<Transfer> {
        self.notes_reload();
        let noted = self.noted(sources);
        (!noted.is_empty()).then(|| Transfer::new(noted, dest, false))
    }

    /// 放下之後：等 Windows 做完才讓備註、狀態跟過去
    pub(in crate::win) fn notes_after_drop(&mut self, transfer: Option<Transfer>, moving: bool) {
        let Some(mut t) = transfer else { return };
        t.moving = moving;
        self.note_store.waiting.push((t, unsafe { GetTickCount64() } + WAIT_MS));
        self.notes_check_waiting();
    }

    /// 看看等著的拖放做完了沒（每秒一次；復原前也看一次）
    pub(in crate::win) fn notes_check_waiting(&mut self) {
        let mut waiting = std::mem::take(&mut self.note_store.waiting);
        for (t, _) in &mut waiting {
            let pairs = t.landed(&Transfer::new_in_dest);
            if t.moving {
                self.notes_moved(&pairs);
            } else {
                self.notes_copied(&pairs);
            }
        }
        let now = unsafe { GetTickCount64() };
        waiting.retain(|(t, until)| !t.sources.is_empty() && now < *until);
        self.note_store.waiting.extend(waiting);
        unsafe {
            if self.note_store.waiting.is_empty() {
                KillTimer(self.hwnd, TIMER_NOTES);
            } else {
                SetTimer(self.hwnd, TIMER_NOTES, 1000, std::ptr::null());
            }
        }
    }
}
