//! 下拉選單（排序、檢視、篩選籤的日期與大小、設定裡的語言與大小…）與簡單的右鍵選單（分頁、側欄的標籤）。
//! 項目由這裡描述，畫面與操作在 popup.rs（Stillfeather 自己畫的選單視窗）。
//!
//! 下拉選單的字跟著「文字大小」，右鍵選單跟著「右鍵選單大小」（`Theme::menu_size`）。
//! 檔案與資料夾的右鍵選單另外有 Windows 與其他程式的項目，見 shellmenu.rs。

use super::app;
use super::controls;
use super::popup::{self, Entry, Place};
use super::sys::*;

pub use super::popup::Mark;

pub enum Item<'a> {
    Command { id: u16, text: &'a str, glyph: Option<char>, mark: Mark, on: bool, enabled: bool },
    Submenu { text: &'a str, glyph: Option<char>, items: Vec<Item<'a>> },
    Separator,
}

impl<'a> Item<'a> {
    pub fn radio(id: u16, text: &'a str, on: bool) -> Item<'a> {
        Item::Command { id, text, glyph: None, mark: Mark::Radio, on, enabled: true }
    }

    pub fn check(id: u16, text: &'a str, on: bool) -> Item<'a> {
        Item::Command { id, text, glyph: None, mark: Mark::Check, on, enabled: true }
    }

    pub fn with_glyph(mut self, g: char) -> Item<'a> {
        match &mut self {
            Item::Command { glyph, .. } | Item::Submenu { glyph, .. } => *glyph = Some(g),
            Item::Separator => {}
        }
        self
    }
}

/// 自己擁有文字的項目：子選單展開時才建立（同一個子選單可能展開好幾次）
#[derive(Clone)]
enum Owned {
    Command { id: u16, text: String, glyph: Option<char>, mark: Mark, on: bool, enabled: bool },
    Submenu { text: String, glyph: Option<char>, items: Vec<Owned> },
    Separator,
}

fn own(items: &[Item]) -> Vec<Owned> {
    items
        .iter()
        .map(|i| match i {
            Item::Command { id, text, glyph, mark, on, enabled } => Owned::Command { id: *id, text: text.to_string(), glyph: *glyph, mark: *mark, on: *on, enabled: *enabled },
            Item::Submenu { text, glyph, items } => Owned::Submenu { text: text.to_string(), glyph: *glyph, items: own(items) },
            Item::Separator => Owned::Separator,
        })
        .collect()
}

fn entries(items: &[Owned]) -> Vec<Entry> {
    items
        .iter()
        .map(|i| match i {
            Owned::Command { id, text, glyph, mark, on, enabled } => Entry { glyph: *glyph, mark: *mark, on: *on, enabled: *enabled, ..Entry::new(*id as u32, text) },
            Owned::Submenu { text, glyph, items } => {
                let items = items.clone();
                Entry { glyph: *glyph, submenu: Some(Box::new(move || entries(&items))), ..Entry::new(0, text) }
            }
            Owned::Separator => Entry::separator(),
        })
        .collect()
}

/// 接在別的選單裡的子選單（精簡右鍵選單的「檢視」「排序方式」）
pub fn submenu(text: &str, glyph: char, items: &[Item]) -> Entry {
    let items = own(items);
    Entry { glyph: Some(glyph), submenu: Some(Box::new(move || entries(&items))), ..Entry::new(0, text) }
}

/// 在按鈕下方顯示選單（不蓋住按鈕、至少和按鈕一樣寬；選單開著時按鈕維持按下的樣子），回傳選到的命令。
pub fn drop_down(owner: HWND, button: HWND, items: &[Item]) -> Option<u16> {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(button, &mut r);
    }
    controls::set_checked(button, true);
    let cmd = popup::track(owner, entries(&own(items)), Place::Below { anchor: r, fill: true }, app::theme().text_size);
    controls::set_checked(button, false);
    // 選單開著時按鈕收不到滑鼠離開的通知：先當作離開，滑鼠還在上面時下一次移動會再亮起
    unsafe {
        PostMessageW(button, WM_MOUSELEAVE, 0, 0);
    }
    cmd.map(|c| c as u16)
}

/// 在畫面上一塊範圍（螢幕座標，例如自己畫的按鈕）下方顯示選單，不蓋住那塊範圍；回傳選到的命令。
pub fn drop_down_at(owner: HWND, anchor: RECT, items: &[Item]) -> Option<u16> {
    popup::track(owner, entries(&own(items)), Place::Below { anchor, fill: false }, app::theme().text_size).map(|c| c as u16)
}

/// 右鍵選單：在一個點（螢幕座標）顯示，回傳選到的命令。
pub fn popup_at(owner: HWND, pt: POINT, items: &[Item]) -> Option<u16> {
    popup::track(owner, entries(&own(items)), Place::At(pt), app::theme().menu_size).map(|c| c as u16)
}
