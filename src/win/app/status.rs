//! 右鍵「狀態 ▸」：進行中／等待中／未開始／完成、到期日、清除狀態（資料見 feather_core::status，讀寫在 notes.rs）。

use super::*;
use crate::win::popup;
use crate::win::theme::glyph;
use crate::win::{dialog, menu};
use feather_core::searchquery::Ymd;
use feather_core::status::{self, Mark, State, Statuses};

/// 「狀態 ▸」開出來時要怎麼勾
#[derive(Clone, Copy)]
pub(in crate::win) struct StatusMenu {
    /// 選取的項目狀態都一樣時是那一個（打點）
    checked: Option<State>,
    /// 有任何一個設了狀態（「清除狀態」才能按）
    any: bool,
}

impl StatusMenu {
    /// 右鍵選單裡的那一項（子選單打開時才建立內容）
    pub(in crate::win) fn builder(self) -> Box<dyn Fn() -> Vec<popup::Entry>> {
        Box::new(move || {
            let mut items: Vec<menu::Item> = State::ALL.iter().zip(id::STATUS_FIRST..).map(|(state, id)| menu::Item::radio(id, state.label(), self.checked == Some(*state))).collect();
            items.push(menu::Item::Separator);
            items.push(menu::Item::Command { id: id::STATUS_DUE, text: tr!("到期日…", "Due date…", "期限日…"), glyph: None, mark: menu::Mark::None, on: false, enabled: true });
            items.push(menu::Item::Command { id: id::STATUS_CLEAR, text: tr!("清除狀態", "Clear status", "状態をクリア"), glyph: None, mark: menu::Mark::None, on: false, enabled: self.any });
            vec![menu::submenu(tr!("狀態", "Status", "状態"), glyph::STATUS, &items)]
        })
    }
}

impl App {
    /// 選取的項目可以設狀態時回傳選單要怎麼勾：資源回收筒、「網路」、手機等裝置上的不行
    pub(in crate::win) fn status_menu(&self, entries: &[Entry]) -> Option<StatusMenu> {
        if entries.is_empty() || self.active_in_recycle() || self.active_in_network() || entries.iter().any(|e| paths::is_network_listing_dir(&e.dir) || paths::is_device_path(&e.full_path())) {
            return None;
        }
        let first = entries[0].status.map(Mark::state);
        let checked = first.filter(|s| entries.iter().all(|e| e.status.map(Mark::state) == Some(*s)));
        Some(StatusMenu { checked, any: entries.iter().any(|e| e.status.is_some()) })
    }

    /// 「狀態 ▸」裡選到的命令（STATUS_FIRST..=STATUS_CLEAR）
    pub(in crate::win) fn status_command(&mut self, cmd: u16) {
        let side = self.active_side();
        let entries = self.selected_entries(side);
        if self.status_menu(&entries).is_none() {
            return;
        }
        // 別的視窗剛改過的先讀進來
        self.notes_reload();
        let items: Vec<String> = entries.iter().map(Entry::full_path).collect();
        match cmd {
            id::STATUS_DUE => self.edit_due_date(&entries, &items),
            id::STATUS_CLEAR => {
                let clear = |s: &mut Statuses| items.iter().fold(false, |changed, p| s.set(p, None) | changed);
                self.save_status(&items, clear, tr!("已清除狀態", "Status cleared", "状態をクリアしました").into());
            }
            _ => {
                let Some(state) = State::ALL.get(usize::from(cmd.wrapping_sub(id::STATUS_FIRST))).copied() else { return };
                let write = |s: &mut Statuses| {
                    items.iter().fold(false, |changed, p| {
                        let mark = s.get(p).map_or_else(|| Mark::new(state, None), |m| m.with_state(state));
                        s.set(p, Some(mark)) | changed
                    })
                };
                let label = state.label();
                self.save_status(&items, write, trf!("已設為{label}", "Status set to {label}", "状態を「{label}」に設定しました"));
            }
        }
    }

    fn save_status(&mut self, items: &[String], change: impl FnOnce(&mut Statuses) -> bool, done: String) {
        match self.status_change(change) {
            Ok(false) => {}
            Ok(true) => {
                self.set_footer(done);
                // 記下檔案識別碼：之後在別的程式改名、搬走也找得到
                self.track_statuses(items.to_vec());
            }
            Err(e) => self.show_error(&trf!("無法儲存狀態：{e}", "Couldn't save the status: {e}", "状態を保存できませんでした：{e}")),
        }
    }

    /// 「到期日…」：幾個項目的到期日不一樣時先不選日期，沒選就按確定等於不改
    fn edit_due_date(&mut self, entries: &[Entry], items: &[String]) {
        let dues: Vec<Option<Ymd>> = items.iter().map(|p| self.note_store.statuses.get(p).and_then(Mark::due)).collect();
        let same = dues.windows(2).all(|w| w[0] == w[1]);
        let what = match entries {
            [e] => trf!("「{}」", "“{}”", "「{}」", e.name),
            _ => trf!("{} 個項目", "{} items", "{}個の項目", entries.len()),
        };
        let note = if same {
            tr!("只記在 Stillfeather，不改檔名和內容。", "Kept only in Stillfeather; the file isn't changed.", "Stillfeather内にだけ記録し、ファイルの名前や内容は変更しません。")
        } else {
            tr!("選取的項目到期日不一樣：選一天會全部換成那天；不選就按確定，什麼都不改。", "The selected items have different due dates. Pick a day to set them all; press OK without picking to change nothing.", "選択した項目の期限日が異なります。日付を選ぶとすべて同じ日になります。選ばずにOKを押すと変更されません。")
        };
        // 日期不一樣時，沒選日期按確定是「不改」
        let clear = if same { tr!("不設日期", "No due date", "期限なし") } else { tr!("不更改", "Don't change", "変更しない") };
        let body = format!("{what}\n{note}");
        let (button, fields) = dialog::Spec::new(dialog::Icon::Info, tr!("到期日", "Due date", "期限日"))
            .body(&body)
            .fields(vec![dialog::Field::Date { label: tr!("到期日", "Due date", "期限日").into(), value: dues.first().copied().flatten().filter(|_| same), clear: clear.into() }])
            .buttons(vec![dialog::Button::primary(1, tr!("確定", "OK", "OK")), dialog::Button::normal(2, tr!("取消", "Cancel", "キャンセル"))], 2)
            .show_form(self.hwnd);
        let Some(dialog::FieldValue::Date(due)) = fields.into_iter().next() else { return };
        if button != 1 || (!same && due.is_none()) {
            return;
        }
        let write = |s: &mut Statuses| {
            items.iter().fold(false, |changed, p| {
                let mark = match (s.get(p), due) {
                    (Some(m), _) => Mark::new(m.state(), due),
                    // 還沒設狀態就設到期日：當成「進行中」
                    (None, Some(_)) => Mark::new(State::Doing, due),
                    (None, None) => return changed,
                };
                s.set(p, Some(mark)) | changed
            })
        };
        let done = match due {
            Some(d) => {
                let date = status::date_text(d);
                trf!("到期日已設為 {date}", "Due date set to {date}", "期限日を{date}に設定しました")
            }
            None => tr!("已拿掉到期日", "Due date removed", "期限日を削除しました").into(),
        };
        self.save_status(items, write, done);
    }
}
