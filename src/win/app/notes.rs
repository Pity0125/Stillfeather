//! 備註（見 feather_core::notes）：讀寫 `notes.json`、掛到清單上、右鍵的「新增備註」，
//! 以及在 Stillfeather 裡改名、搬移、複製、刪除時讓備註跟著走。
//!
//! 主視窗、分出去的視窗、選擇器可能同時開著：每次改都在鎖定下重讀檔案、套上這一次的改動再寫回。

use super::{settings_path, write_atomic, App, TIMER_NOTES};
use crate::win::sys::*;
use crate::win::util::invalidate;
use crate::win::{dialog, fileops, fs};
use feather_core::entry::Entry;
use feather_core::notes::{self, Landed, Notes};
use feather_core::paths;
use feather_core::plan::{OpKind, Stamp};
use feather_core::sorting;
use feather_core::undo::Action;
use std::collections::HashSet;
use std::time::SystemTime;

/// 拖放交給 Windows 後，最多等多久讓它搬完（毫秒）
const WAIT_MS: u64 = 10 * 60 * 1000;

#[derive(Default)]
pub(in crate::win) struct NoteStore {
    pub notes: Notes,
    /// 讀到的檔案（修改時間, 大小）：別的視窗改過就重讀
    mark: Option<(SystemTime, u64)>,
    /// 背景的複製、搬移、刪除開始時記下的
    op: Option<Op>,
    /// 背景的復原做完要拿回備註的
    undoing: Option<Action>,
    /// 拖放交給 Windows、還沒搬完（或複製完）的，與等到什麼時候（GetTickCount64）
    waiting: Vec<(Transfer, u64)>,
}

enum Op {
    Transfer(Transfer),
    Delete { items: Vec<String>, permanent: bool },
}

/// 一個有備註（本身或裡面）的來源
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

fn notes_path() -> Result<String, String> {
    let settings = settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, notes::FILE_NAME))
}

fn mark_of(path: &str) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// 檔案的文字；沒有檔案是 None
fn read_text(path: &str) -> Result<Option<String>, String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(m) if m.len() > notes::MAX_FILE_BYTES => Err(tr!("備註檔太大。", "The notes file is too large.", "メモファイルが大きすぎます。").into()),
        Ok(_) => std::fs::read_to_string(path).map(Some).map_err(|e| e.to_string()),
    }
}

/// 鎖定下重讀、套上 `change`、有變就寫回。回傳最新的內容與有沒有改。看不懂的檔案先備份成 `.bak` 再重寫
fn update_file(path: &str, change: impl FnOnce(&mut Notes) -> bool) -> Result<(Notes, bool), String> {
    let dir = paths::parent(path).ok_or(tr!("檔案位置無效。", "Invalid file location.", "ファイルの場所が無効です。"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(format!("{path}.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let mut current = match read_text(path)? {
        None => Notes::default(),
        Some(text) => match Notes::from_json(&text) {
            Ok(n) => n,
            Err(e) => {
                std::fs::copy(path, format!("{path}.bak")).map_err(|_| e)?;
                Notes::default()
            }
        },
    };
    let changed = change(&mut current);
    if changed {
        write_atomic(path, &current.to_json())?;
    }
    Ok((current, changed))
}

impl NoteStore {
    /// 啟動時讀進來；讀不懂時回傳說明（檔案留著，下次寫之前會先備份）
    pub(in crate::win) fn load() -> (NoteStore, Option<String>) {
        let mut store = NoteStore::default();
        let Ok(path) = notes_path() else { return (store, None) };
        store.mark = mark_of(&path);
        let error = match read_text(&path) {
            Ok(None) => None,
            Ok(Some(text)) => match Notes::from_json(&text) {
                Ok(n) => {
                    store.notes = n;
                    None
                }
                Err(e) => Some(e),
            },
            Err(e) => Some(e),
        };
        (store, error.map(|e| trf!("備註讀取失敗：{e}", "Couldn't read your notes: {e}", "メモを読み取れませんでした：{e}")))
    }
}

impl App {
    /// 別的視窗改過備註檔：重讀並更新畫面
    pub(in crate::win) fn notes_reload(&mut self) {
        let Ok(path) = notes_path() else { return };
        let mark = mark_of(&path);
        if mark == self.note_store.mark {
            return;
        }
        let Ok(text) = read_text(&path) else { return };
        let Ok(notes) = text.map_or_else(|| Ok(Notes::default()), |t| Notes::from_json(&t)) else { return };
        self.note_store.notes = notes;
        self.note_store.mark = mark;
        self.refresh_notes();
    }

    /// 改備註並存檔，接著更新畫面
    pub(in crate::win) fn notes_change(&mut self, change: impl FnOnce(&mut Notes) -> bool) -> Result<bool, String> {
        let path = notes_path()?;
        let (notes, changed) = update_file(&path, change)?;
        self.note_store.mark = mark_of(&path);
        self.note_store.notes = notes;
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

    pub(in crate::win) fn notes_moved(&mut self, pairs: &[(String, String)]) {
        self.notes_reload();
        let relevant = pairs.iter().any(|(from, _)| self.note_store.notes.any_under(from));
        self.notes_follow(relevant, |n| n.moved(pairs));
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
    }

    /// 從資源回收筒拿回來的項目
    pub(in crate::win) fn notes_restored(&mut self, items: &[String]) {
        self.notes_reload();
        let relevant = items.iter().any(|p| self.note_store.notes.has_binned(p));
        self.notes_follow(relevant, |n| n.restored(items));
    }

    /// 掛到所有分頁的清單上，有變的重畫（依備註排序的重排）
    fn refresh_notes(&mut self) {
        let folders_on_top = self.settings.folders_on_top;
        let mut changed = Vec::new();
        for (id, tab) in self.tabs.iter_mut() {
            if tab.recycle.is_none() && self.note_store.notes.attach(&mut tab.entries) {
                changed.push((*id, tab.sort_col, tab.desc));
            }
        }
        for (id, col, desc) in changed {
            let shown = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
            match shown {
                Some(side) if col == sorting::COL_NOTE => self.sort_to(side, col, desc),
                Some(side) => {
                    // 並排、內容檢視：清單有沒有備註決定每格幾行
                    self.fit_columns(side);
                    invalidate(self.lists[side.index()]);
                }
                None => {
                    if let Some(t) = self.tabs.get_mut(&id).filter(|_| col == sorting::COL_NOTE) {
                        t.resort(folders_on_top);
                        t.refilter();
                    }
                }
            }
        }
        // 預覽窗格的「備註」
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

    /// 開始前記下和備註有關的來源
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

    /// 背景的復原做完：搬回去、還原的項目拿回備註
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

    fn noted(&self, sources: &[String]) -> Vec<String> {
        if self.note_store.notes.is_empty() {
            return Vec::new();
        }
        sources.iter().filter(|p| self.note_store.notes.any_under(p)).cloned().collect()
    }

    /// 放下之前記下有備註的來源（None：沒有備註，什麼都不用做）
    pub(in crate::win) fn notes_before_drop(&mut self, sources: &[String], dest: &str) -> Option<Transfer> {
        self.notes_reload();
        let noted = self.noted(sources);
        (!noted.is_empty()).then(|| Transfer::new(noted, dest, false))
    }

    /// 放下之後：等 Windows 做完才讓備註跟過去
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
