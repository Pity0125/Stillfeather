//! 路徑列的建議清單：Ctrl+P 快速前往（最近去過、釘選的資料夾）與輸入路徑時的自動完成（含 `~`）。
//! 清單視窗見 win/suggest.rs；最近去過的資料夾存在 `recent-folders.json`（見 feather_core::recentdirs）。

use super::*;
use crate::win::suggest::{Item, List};
use feather_core::recentdirs;
use std::sync::atomic::AtomicBool;

/// 最近去過的資料夾記錄：和設定檔放在同一個資料夾
fn recent_folders_path() -> Option<String> {
    let settings = settings_path().ok()?;
    Some(paths::join(&paths::parent(&settings)?, recentdirs::FILE_NAME))
}

fn load_recent_folders() -> Vec<String> {
    let Some(path) = recent_folders_path() else { return Vec::new() };
    match std::fs::metadata(&path) {
        Ok(m) if m.len() <= recentdirs::MAX_FILE_BYTES => std::fs::read_to_string(&path).map(|t| recentdirs::from_json(&t)).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// 記下剛去過的資料夾（在背景寫，不讓換資料夾變慢）
pub(super) fn record_visit(folder: &str) {
    thread_local!(static WRITER: std::sync::mpsc::Sender<String> = {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || rx.iter().for_each(|folder| save_visit(&folder)));
        tx
    });
    WRITER.with(|tx| {
        let _ = tx.send(folder.to_string());
    });
}

/// 每次從檔案讀回來再寫（獨立視窗各自記的不會互相蓋掉）；寫不進去就算了
fn save_visit(folder: &str) {
    let Some(path) = recent_folders_path() else { return };
    let mut list = load_recent_folders();
    if list.first().is_some_and(|p| p == folder) {
        return;
    }
    recentdirs::add(&mut list, folder);
    let _ = write_atomic(&path, &recentdirs::to_json(&list));
}

/// 本機上已經不在的不列；網路上的不檢查（離線時要等很久）
fn still_there(path: &str) -> bool {
    !fs::on_local_drive(path) || fs::is_dir(path)
}

fn set_cue(edit: HWND, text: &str) {
    let w = wide(text);
    send_ptr(edit, EM_SETCUEBANNER, 1, w.as_ptr());
}

impl App {
    /// Ctrl+P：路徑列清空，列出最近去過與釘選的資料夾，打字篩選，Enter 前往
    pub(in crate::win) fn open_quick_go(&mut self) {
        self.begin_address_edit();
        // 打開時讀一次；本機上已經不在的不列。手機裡的資料夾看裝置還接著沒有（不在這裡問裝置，避免卡住）
        let there = |p: &str| if paths::is_device_path(p) { self.devices.iter().any(|d| paths::is_same_or_descendant(&d.path, p)) } else { still_there(p) };
        let recent: Vec<String> = load_recent_folders().into_iter().filter(|p| there(p)).collect();
        let pinned: Vec<(String, String)> = self.settings.favorites.iter().filter(|p| there(p)).map(|p| (p.clone(), self.favorite_label(p))).collect();
        self.quick_go = Some((recent, pinned));
        set_cue(self.address, tr!("輸入名稱，前往最近去過或釘選的資料夾", "Type a name to go to a recent or pinned folder", "名前を入力して、最近使ったフォルダーやピン留めしたフォルダーへ移動"));
        set_window_text(self.address, "");
        self.address_changed();
    }

    /// 開始一般的路徑編輯：清掉快速前往的狀態
    pub(super) fn reset_suggestions(&mut self) {
        self.quick_go = None;
        set_cue(self.address, "");
        self.close_suggestions();
    }

    pub(in crate::win) fn close_suggestions(&mut self) {
        if let Some(list) = self.suggest.as_ref().filter(|l| l.visible()) {
            list.hide();
        }
    }

    /// 路徑列的字改了（EN_CHANGE）：重新列建議
    pub(in crate::win) fn address_changed(&mut self) {
        if !self.address_editing || unsafe { GetFocus() } != self.address {
            return;
        }
        let text = window_text(self.address);
        let (items, selected) = self.suggestions(&text);
        if items.is_empty() {
            self.close_suggestions();
            return;
        }
        if self.suggest.is_none() {
            self.suggest = List::new(self.hwnd, WM_APP_SUGGEST);
        }
        let mut anchor = RECT::default();
        unsafe {
            GetWindowRect(self.address, &mut anchor);
        }
        // 和膠囊的外框對齊
        anchor.left -= self.s(16);
        anchor.right += self.s(16);
        anchor.bottom += self.s(10);
        if let Some(list) = self.suggest.as_ref() {
            list.show(anchor, items, selected);
        }
    }

    fn suggestions(&self, text: &str) -> (Vec<Item>, Option<usize>) {
        let path_like = text.contains(['\\', '/']) || text.starts_with('~');
        let here = self.active_tab().map(|t| t.path.clone()).unwrap_or_default();
        if let Some((recent, pinned)) = self.quick_go.as_ref().filter(|_| !path_like) {
            let items: Vec<Item> = recentdirs::rank(text, recent, pinned, &here)
                .into_iter()
                .map(|t| Item {
                    detail: paths::parent(&t.path).map(|p| paths::friendly(&p)).unwrap_or_default(),
                    glyph: if t.pinned { glyph::PIN } else { glyph::HISTORY },
                    name: t.name,
                    path: t.path,
                })
                .collect();
            let selected = (!items.is_empty()).then_some(0);
            return (items, selected);
        }
        let none = (Vec::new(), None);
        let Some((dir, leaf)) = recentdirs::split_completion(text, &fs::profile_dir(), &here) else { return none };
        // 只列本機的資料夾：網路位置離線時列舉會卡住介面
        if !fs::on_local_drive(&dir) {
            return none;
        }
        let Ok(listing) = fs::child_folders(&dir, self.settings.show_hidden, &AtomicBool::new(false)) else { return none };
        let mut names = recentdirs::complete(listing.folders.into_iter().map(|f| f.name).collect(), &leaf);
        // 只打了一個詞（可能是指令，例如 cmd）：只列開頭符合的
        if !path_like {
            let low = leaf.to_lowercase();
            names.retain(|n| n.to_lowercase().starts_with(&low));
        }
        let items = names.into_iter().map(|n| Item { path: paths::join(&dir, &n), name: n, detail: String::new(), glyph: glyph::FOLDER }).collect();
        (items, None)
    }

    /// 路徑列有建議清單時的按鍵：↑↓ 選、Tab 補上、Enter 前往（Ctrl+Enter 在新分頁）、Esc 收起。
    /// 回傳 false 交給路徑列照常處理
    pub(super) fn suggest_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
        if alt {
            return false;
        }
        let Some(list) = self.suggest.as_ref().filter(|l| l.visible()) else { return false };
        let n = list.len();
        let quick = self.quick_go.is_some();
        match vk {
            VK_DOWN | VK_UP if !ctrl && !shift => {
                // 快速前往一定有一個反白；路徑完成可以回到「沒有反白」（Enter 照打的字走）
                let wrap = |edge: usize| quick.then_some(edge);
                let next = match (list.selected(), vk == VK_DOWN) {
                    (None, true) => Some(0),
                    (None, false) => Some(n - 1),
                    (Some(i), true) if i + 1 < n => Some(i + 1),
                    (Some(_), true) => wrap(0),
                    (Some(i), false) if i > 0 => Some(i - 1),
                    (Some(_), false) => wrap(n - 1),
                };
                list.select(next);
                true
            }
            VK_TAB if !ctrl && !shift => {
                if let Some(path) = list.path(list.selected().unwrap_or(0)) {
                    let text = paths::friendly(&format!("{}\\", paths::trim_end_sep(&path)));
                    set_window_text(self.address, &text);
                    let end = text.encode_utf16().count();
                    send(self.address, EM_SETSEL, end, end as LPARAM);
                }
                true
            }
            VK_RETURN => {
                let Some(path) = list.selected().and_then(|i| list.path(i)) else { return false };
                self.go_to_suggestion(&path, ctrl, shift);
                true
            }
            VK_ESCAPE if !quick => {
                list.hide();
                true
            }
            _ => false,
        }
    }

    /// 點了清單的一列
    pub(in crate::win) fn suggestion_clicked(&mut self, row: usize) {
        let Some(path) = self.suggest.as_ref().and_then(|l| l.path(row)) else { return };
        self.go_to_suggestion(&path, key_down(VK_CONTROL), key_down(VK_SHIFT));
    }

    fn go_to_suggestion(&mut self, path: &str, new_tab: bool, reveal: bool) {
        self.end_address_edit();
        self.focus_list(self.active_side());
        if reveal {
            self.address_reveal(path);
        } else if new_tab && !self.picker_mode() {
            self.open_tab(self.active_side(), path);
        } else {
            let id = self.active_tab_id();
            if fs::on_local_drive(path) {
                self.navigate(id, path, NavKind::Normal, vec![]);
            } else {
                self.navigate_or_reveal(id, path, NavKind::Normal);
            }
        }
    }
}
