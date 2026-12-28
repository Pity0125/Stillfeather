//! 復原（Ctrl+Z）：重新命名、移動（含拖放與剪下貼上）、刪除到資源回收筒、移到新資料夾。
//!
//! 操作完成時記下「做了什麼」（feather_core::undo::Action）；按 Ctrl+Z 時先檢查檔案系統的現況，
//! 已經被別的程式改動、無法復原的紀錄直接略過，往前找下一個可以復原的。
//! 重新命名在這裡直接改回；移動與刪除交給背景執行緒（fileops::start_undo），完成後由 on_file_op 收尾。

use super::app::{App, InUse};
use super::fileops;
use super::fs;
use super::sys::*;
use super::util::{send, window_text};
use feather_core::paths;
use feather_core::plan::Stamp;
use feather_core::workspace::Side;
use feather_core::undo::{self, Action, CreatedState, FILETIME_SECOND};
use std::collections::HashMap;

/// 背景檔案操作開始時先記下的內容；完成後依實際結果寫入復原紀錄。
pub(super) enum Pending {
    /// 移動前先看過目的地的結果
    Move(undo::Moved),
    /// 要刪除的項目與開始時間
    Recycle { items: Vec<String>, since: u64 },
}

fn exists(path: &str) -> bool {
    fs::attributes(path).is_some()
}

/// 移動前看一下目的地，決定哪些之後可以復原（拖放交給 Windows 時，要在放下之前呼叫）
pub(super) fn before_move(sources: &[String], dest: &str) -> undo::Moved {
    undo::before_move(sources, dest, fileops::stat)
}

/// `from` 是不是真的搬到 `to` 了（而且現在 `to` 底下的就是它）
fn moved(from: &str, to: &str, expect: &HashMap<String, Stamp>) -> bool {
    exists(to) && !exists(from) && undo::is_moved_item(from, to, expect.get(from), expect.get(from).and_then(|_| fileops::stat(to)))
}

impl App {
    /// 背景的移動或刪除即將開始：記下來源與目的地。
    pub(super) fn prepare_undo(&mut self, kind: feather_core::plan::OpKind, sources: &[String], dest: Option<&str>) {
        use feather_core::plan::OpKind;
        self.op_pending = match (kind, dest) {
            (OpKind::Move, Some(d)) => Some(Pending::Move(before_move(sources, d))),
            (OpKind::Delete, _) => Some(Pending::Recycle { items: sources.to_vec(), since: undo::filetime_now().saturating_sub(2 * FILETIME_SECOND) }),
            // 永久刪除不記錄復原（不在資源回收筒裡，還原不了）
            _ => None,
        };
    }

    /// 背景操作完成：只記下真的完成的項目（被略過、取消或失敗的不算）。回傳記下幾個可以復原的。
    pub(super) fn finish_undo_record(&mut self) -> usize {
        match self.op_pending.take() {
            Some(Pending::Move(m)) => {
                let items: Vec<(String, String)> = m.items.into_iter().filter(|(from, to)| moved(from, to, &m.expect)).collect();
                let count = items.len();
                self.history.push(Action::Move { items, expect: m.expect });
                count
            }
            Some(Pending::Recycle { items, since }) => {
                let items: Vec<String> = items.into_iter().filter(|p| !exists(p)).collect();
                let count = items.len();
                self.history.push(Action::Recycle { items, since, until: undo::filetime_now() + 2 * FILETIME_SECOND });
                count
            }
            None => 0,
        }
    }

    /// 由 Windows 完成的移動（拖放到資料夾）：可能還在背景進行，按 Ctrl+Z 時才依現況判斷。
    pub(super) fn record_move(&mut self, m: undo::Moved) {
        self.history.push(Action::Move { items: m.items, expect: m.expect });
    }

    pub(super) fn record_rename(&mut self, from: &str, to: &str) {
        // 剛「移到新資料夾」後直接幫那個資料夾取名：記在同一筆，按一次 Ctrl+Z 全部復原
        if self.history.renamed(from, to) {
            return;
        }
        self.history.push(Action::Rename { from: from.to_string(), to: to.to_string() });
    }

    /// 剛新增了 `path`（「新增資料夾」、Windows 的「新增 ▸」）：記下來，按 Ctrl+Z 可以刪掉。
    pub(super) fn record_created(&mut self, path: &str, naming: bool) {
        if let Some((is_dir, stamp)) = fileops::stat(path) {
            self.history.created(path, is_dir, stamp, naming);
        }
    }

    /// 剛新增的項目正在第一次取名、名稱還沒改過時按 Ctrl+Z（`edit` 是改名框）：關掉改名框並刪掉它。
    /// 其他情況回傳 false，按鍵照舊交給編輯框（復原打字）。
    pub(super) fn undo_new_while_naming(&mut self, edit: HWND) -> bool {
        let Some(side) = [Side::Left, Side::Right].into_iter().find(|s| send(self.lists[s.index()], LVM_GETEDITCONTROL, 0, 0) == edit as LRESULT) else { return false };
        let naming = self.renaming.as_ref().is_some_and(|(_, path)| self.history.is_naming(path));
        if !naming || window_text(edit) != self.rename_shown {
            return false;
        }
        send(self.lists[side.index()], LVM_CANCELEDITLABEL, 0, 0);
        self.undo();
        true
    }

    /// 批次重新命名完成：改好的項目記成一個操作，按一次 Ctrl+Z 全部改回來
    pub(super) fn record_renames(&mut self, items: Vec<(String, String)>) {
        self.history.push(Action::Renames { items });
    }

    /// 選單上顯示的「復原…」文字；沒有可復原的操作時為 None。
    pub(super) fn undo_label(&self) -> Option<String> {
        self.history.last().map(|a| trf!("復原{}", "Undo {}", "{}を元に戻す", a.label()))
    }

    pub(super) fn undo(&mut self) {
        if self.op_busy {
            self.set_footer(tr!("請等目前的檔案操作完成再復原", "Wait for the current file operation to finish before undoing", "現在のファイル操作が終わってから元に戻してください").into());
            return;
        }
        self.inspector.release_file();
        // 拖放還沒讓備註跟過去的先處理（復原要從搬過去的地方拿回來）
        self.notes_check_waiting();
        loop {
            let Some(action) = self.history.pop() else {
                self.set_footer(tr!("沒有可以復原的操作", "There's nothing to undo", "元に戻す操作がありません").into());
                return;
            };
            match action {
                Action::Rename { from, to } => {
                    // 只改大小寫時兩個路徑指向同一個項目
                    let case_only = paths::eq_ignore_case(&from, &to);
                    if !exists(&to) || (!case_only && exists(&from)) {
                        continue;
                    }
                    self.sizes_stop(std::slice::from_ref(&to));
                    match fileops::rename(&to, &from) {
                        Ok(()) => {
                            self.sizes_renamed(&[(to.clone(), from.clone())]);
                            self.notes_moved(&[(to.clone(), from.clone())]);
                            self.follow_renames(&[(to.clone(), from.clone())]);
                            self.refresh_after_undo(std::slice::from_ref(&from));
                            self.rename_search_rows(&[(to.clone(), from.clone())]);
                            self.set_footer(trf!("已復原重新命名：「{}」改回「{}」", "Undid rename: “{}” is back to “{}”", "名前の変更を元に戻しました。「{}」が「{}」に戻りました", paths::file_name(&to), paths::file_name(&from)));
                        }
                        Err(e) => self.show_error(&trf!("無法復原重新命名：{e}", "Couldn't undo the rename: {e}", "名前の変更を元に戻せませんでした：{e}")),
                    }
                    return;
                }
                Action::Renames { items } => {
                    // 還在改名後的位置、原本的名稱也還空著的才改回來（名稱互換的也算，見 restorable）
                    let items = undo::restorable(items, exists);
                    if items.is_empty() {
                        continue;
                    }
                    let back: Vec<(String, String)> = items.iter().map(|(from, to)| (to.clone(), from.clone())).collect();
                    self.sizes_stop(&back.iter().map(|p| p.0.as_str()).collect::<Vec<_>>());
                    let results = fileops::rename_all(&back);
                    let done: Vec<(String, String)> = back.iter().zip(&results).filter(|(_, r)| r.is_ok()).map(|(p, _)| p.clone()).collect();
                    self.sizes_renamed(&done);
                    self.notes_moved(&done);
                    self.follow_renames(&done);
                    let restored: Vec<String> = items.iter().zip(&results).filter(|(_, r)| r.is_ok()).map(|((from, _), _)| from.clone()).collect();
                    let errors: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
                    if !restored.is_empty() {
                        self.refresh_after_undo(&restored);
                    }
                    self.rename_search_rows(&done);
                    if let Some(e) = errors.first() {
                        self.show_error(&trf!(
                            "已改回 {} 個項目，{} 個無法改回：{}",
                            "Renamed {} items back; {} couldn't be renamed back: {}",
                            "{} 個の項目の名前を元に戻しました。{} 個は元に戻せませんでした: {}",
                            restored.len(),
                            errors.len(),
                            e
                        ));
                    } else {
                        let n = restored.len();
                        self.set_footer(trn!(
                            n;
                            "已復原重新命名：{n} 個項目改回原本的名稱",
                            "Undid rename: {n} item is back to its old name",
                            "Undid rename: {n} items are back to their old names",
                            "名前の変更を元に戻しました。{n} 個の項目が元の名前に戻りました"
                        ));
                    }
                    return;
                }
                Action::NewFolder { dir, folder, names } => {
                    // 還在新資料夾裡、原處也還空著的搬回去（同一個資料夾底下，直接改路徑）
                    let back: Vec<(String, String)> = names
                        .iter()
                        .map(|n| (paths::join(&folder, n), paths::join(&dir, n)))
                        .filter(|(inside, original)| exists(inside) && !exists(original))
                        .collect();
                    if back.is_empty() && !exists(&folder) {
                        continue;
                    }
                    self.sizes_stop(std::slice::from_ref(&folder));
                    let results = fileops::rename_all(&back);
                    let done: Vec<(String, String)> = back.iter().zip(&results).filter(|(_, r)| r.is_ok()).map(|(p, _)| p.clone()).collect();
                    self.sizes_renamed(&done);
                    self.notes_moved(&done);
                    let restored: Vec<String> = back.iter().zip(&results).filter(|(_, r)| r.is_ok()).map(|((_, original), _)| original.clone()).collect();
                    let errors: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
                    // 搬空了才刪掉資料夾（使用者另外放進去的東西不動）
                    let removed = fileops::remove_empty_dir(&folder);
                    if removed {
                        self.notes_deleted(std::slice::from_ref(&folder), true);
                    }
                    self.refresh_after_undo(&restored);
                    if let Some(e) = errors.first() {
                        self.show_error(&trf!("已搬回 {} 個項目，{} 個無法搬回：{}", "Moved {} items back; {} couldn't be moved back: {}", "{} 個の項目を戻しました。{} 個は戻せませんでした：{}", restored.len(), errors.len(), e));
                    } else if removed {
                        self.set_footer(trn!(restored.len(); "已復原移到新資料夾：{} 個項目搬回原處，資料夾已刪除", "Undid move to a new folder: {} item is back and the folder was removed", "Undid move to a new folder: {} items are back and the folder was removed", "新しいフォルダーへの移動を元に戻しました。{} 個の項目が戻り、フォルダーは削除されました", restored.len()));
                    } else {
                        self.set_footer(trf!("已把 {} 個項目搬回原處；「{}」裡還有其他東西，沒有刪除", "Moved {} items back; “{}” still has other things in it, so it was kept", "{} 個の項目を元に戻しました。「{}」にはまだ他のものが入っているため、残しました", restored.len(), paths::file_name(&folder)));
                    }
                    return;
                }
                Action::Move { items, expect } => {
                    let items: Vec<(String, String)> = items.into_iter().filter(|(from, to)| moved(from, to, &expect)).collect();
                    if items.is_empty() {
                        continue;
                    }
                    self.undo_select = items.iter().map(|(from, _)| from.clone()).collect();
                    self.run_undo(Action::Move { items, expect });
                    return;
                }
                Action::Recycle { items, since, until } => {
                    let items: Vec<String> = items.into_iter().filter(|p| !exists(p)).collect();
                    if items.is_empty() {
                        continue;
                    }
                    self.undo_select = items.clone();
                    self.run_undo(Action::Recycle { items, since, until });
                    return;
                }
                Action::Created { path, is_dir, stamp, .. } => {
                    let empty = is_dir && fileops::dir_is_empty(&path);
                    match undo::created_state(is_dir, stamp, fileops::stat(&path), empty) {
                        CreatedState::Gone => continue,
                        // 到此為止，不接著復原更早的操作
                        CreatedState::Changed => {
                            let name = paths::file_name(&path);
                            self.set_footer(if is_dir {
                                trf!("「{}」裡已經有東西，沒有刪除", "“{}” has things in it now, so it wasn't deleted", "「{}」には現在中身があるため、削除されませんでした", name)
                            } else {
                                trf!("「{}」的內容已經改過，沒有刪除", "“{}” has been changed, so it wasn't deleted", "「{}」は変更されているため、削除されませんでした", name)
                            });
                        }
                        CreatedState::Untouched => self.delete_created(path, is_dir, stamp),
                    }
                    return;
                }
            }
        }
    }

    /// 刪掉剛新增、沒動過的項目（不用確認、不進資源回收筒）。被其他程式開著時說出是哪個程式。
    fn delete_created(&mut self, path: String, is_dir: bool, stamp: Stamp) {
        loop {
            self.sizes_stop(std::slice::from_ref(&path));
            let e = match fileops::delete_new(&path, is_dir) {
                Ok(()) => {
                    self.notes_deleted(std::slice::from_ref(&path), true);
                    self.refresh_after_undo(&[]);
                    self.set_footer(trf!("已復原新增：「{}」已刪除", "Undid new item: “{}” was deleted", "新規作成を元に戻しました。「{}」を削除しました", paths::file_name(&path)));
                    return;
                }
                Err(e) => e,
            };
            match self.resolve_in_use(std::slice::from_ref(&path), false) {
                InUse::Released => continue,
                // 沒有刪（使用者先去關檔案）：紀錄放回去，再按一次 Ctrl+Z 可以重試
                InUse::Cancelled | InUse::Skip(_) => {
                    self.history.push(Action::Created { path, is_dir, stamp, naming: false });
                    return;
                }
                InUse::NotLocked => {
                    self.show_error(&trf!("無法復原新增：{e}", "Couldn't undo the new item: {e}", "新しい項目の作成を元に戻せませんでした：{e}"));
                    return;
                }
            }
        }
    }

    fn run_undo(&mut self, action: Action) {
        self.op_busy = true;
        self.op_pending = None;
        self.set_footer(trf!("正在復原{}…", "Undoing {}…", "{}を元に戻しています…", action.label()));
        // 資料夾大小：先停下要移回去的項目，做完把改到的地方重算
        let (sources, changed): (Vec<String>, Vec<String>) = match &action {
            Action::Move { items, .. } => (items.iter().map(|(_, to)| to.clone()).collect(), items.iter().flat_map(|(a, b)| [a.clone(), b.clone()]).collect()),
            Action::Recycle { items, .. } => (Vec::new(), items.clone()),
            _ => Default::default(),
        };
        self.sizes_op_started(&sources, feather_core::foldersize::Affected::new(&changed));
        self.notes_before_undo(&action);
        fileops::start_undo(action, self.hwnd);
    }
}
