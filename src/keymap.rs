//! 快速鍵表：每一筆是「按鍵、修飾鍵、在哪裡有效、對應的命令」。
//!
//! 主視窗的按鍵處理（`src/win/app/keys.rs` 的 `handle_key`）查這張表，說明裡的快速鍵一覽也從這張表產生，
//! 兩邊不會對不起來。快速預覽的按鍵也在表裡（[`Cmd::Preview`]，按住與輕點由 `handle_key` 分辨），另外可以
//! 把命令設成「雙擊空白鍵」（[`Binding::double`]，判斷見 [`DoubleTap`]）。輸入框裡的 Enter／Esc、Tab 換焦點、
//! 清單的打字跳到項目、選擇器與麵包屑選單自己的按鍵不在表裡（要看按下、放開或輸入法的狀態）。
//!
//! 修飾鍵必須完全相同才算（Ctrl+Shift+W 不等於 Ctrl+W）。單元測試確認同一個地方沒有兩筆一樣的組合。
//!
//! 預設的表是 [`BINDINGS`]；主視窗用的是 [`Keymap`]（預設就是這張表），之後開放自訂快速鍵時以
//! [`Keymap::with_overrides`] 套上使用者的設定：命令用不會變的英文代號（[`Cmd::id`]，例如 `new-tab`），
//! 按鍵用 [`Combo::label`] 的寫法（`Ctrl+Shift+T`、`Space×2`，見 [`parse_combo`]），衝突在 [`Keymap::conflicts`]
//! 一次列出來。畫面上顯示的寫法是 [`Combo::display_label`]（空白鍵寫成「空白鍵」「雙擊空白鍵」）。

/// 虛擬按鍵碼（與 Win32 的 VK_* 相同；核心不依賴 Windows 的宣告）
pub mod vk {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const RETURN: u32 = 0x0D;
    pub const ESCAPE: u32 = 0x1B;
    pub const SPACE: u32 = 0x20;
    pub const PRIOR: u32 = 0x21;
    pub const NEXT: u32 = 0x22;
    pub const END: u32 = 0x23;
    pub const HOME: u32 = 0x24;
    pub const LEFT: u32 = 0x25;
    pub const UP: u32 = 0x26;
    pub const RIGHT: u32 = 0x27;
    pub const DOWN: u32 = 0x28;
    pub const INSERT: u32 = 0x2D;
    pub const DELETE: u32 = 0x2E;
    pub const F1: u32 = 0x70;
    pub const F2: u32 = 0x71;
    pub const F5: u32 = 0x74;
    pub const F12: u32 = 0x7B;
    pub const F24: u32 = 0x87;
    pub const BROWSER_BACK: u32 = 0xA6;
    pub const BROWSER_FORWARD: u32 = 0xA7;
    pub const OEM_COMMA: u32 = 0xBC;
    /// 美式鍵盤的 \ 與 | 鍵
    pub const OEM_5: u32 = 0xDC;

    pub const fn letter(c: u8) -> u32 {
        c as u32
    }

    pub const fn digit(d: u8) -> u32 {
        0x30 + d as u32
    }
}

/// 在哪裡有效
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// 整個主視窗，包括路徑框與搜尋框
    Global,
    /// 不在路徑框或搜尋框裡（那裡的 Ctrl+C、Ctrl+Z 交給輸入框自己）
    NotEdit,
    /// 焦點在檔案清單
    List,
}

impl Scope {
    fn applies(self, in_edit: bool, in_list: bool) -> bool {
        match self {
            Scope::Global => true,
            Scope::NotEdit => !in_edit,
            Scope::List => in_list,
        }
    }
}

/// 命令
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    /// 跳到第 N 個分頁（1 起算）；9 是最後一個
    GoToTab(u8),
    MoveTabLeft,
    MoveTabRight,
    /// 重新開啟剛關掉的分頁
    ReopenTab,
    ToggleDual,
    /// 收合側欄成只剩圖示，或展開回來
    ToggleSidebar,
    /// 收合或展開上方的功能列（篩選籤與動作按鈕）；預設沒有按鍵
    ToggleToolbar,
    /// 快速預覽：按住看、放開關閉，輕點留著（懸停預覽時放大懸停的項目）
    Preview,
    /// 顯示或隱藏右側的預覽窗格（和檔案總管一樣是 Alt+P）
    PreviewPane,
    /// 舊的切換雙欄快速鍵（Ctrl+Shift+D）：什麼都不做，只提示改成 Ctrl+\。保留一兩個版本後拿掉
    OldDualShortcut,
    /// 切換檢視（1 超大圖示…8 內容）
    View(u8),
    Settings,
    EditPath,
    /// 舊的編輯路徑快速鍵（Ctrl+L）：什麼都不做，只提示改成 Ctrl+E。保留一兩個版本後拿掉
    OldPathShortcut,
    /// Ctrl+P：快速前往最近去過或釘選的資料夾
    QuickGo,
    Search,
    Refresh,
    Back,
    Forward,
    Up,
    Properties,
    Undo,
    Copy,
    Cut,
    Paste,
    CopyPath,
    NewFolder,
    SelectAll,
    Open,
    Rename,
    Delete,
    DeletePermanently,
    /// 說明頁
    Help,
}

impl Cmd {
    /// 只有主視窗有的功能（分頁、雙欄、設定）：選擇器（其他程式的開檔視窗）裡按了什麼都不做
    pub fn main_window_only(self) -> bool {
        matches!(self, NewTab | CloseTab | NextTab | PrevTab | GoToTab(_) | MoveTabLeft | MoveTabRight | ReopenTab | ToggleDual | OldDualShortcut | ToggleToolbar | PreviewPane | Settings)
    }

    /// 可以自訂的命令（舊快速鍵的提示不算）
    pub const CUSTOMIZABLE: &'static [Cmd] = &[
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        GoToTab(1),
        GoToTab(2),
        GoToTab(3),
        GoToTab(4),
        GoToTab(5),
        GoToTab(6),
        GoToTab(7),
        GoToTab(8),
        GoToTab(9),
        MoveTabLeft,
        MoveTabRight,
        ReopenTab,
        ToggleDual,
        ToggleSidebar,
        ToggleToolbar,
        Preview,
        PreviewPane,
        View(1),
        View(2),
        View(3),
        View(4),
        View(5),
        View(6),
        View(7),
        View(8),
        Settings,
        EditPath,
        QuickGo,
        Search,
        Refresh,
        Back,
        Forward,
        Up,
        Properties,
        Undo,
        Copy,
        Cut,
        Paste,
        CopyPath,
        NewFolder,
        SelectAll,
        Open,
        Rename,
        Delete,
        DeletePermanently,
        Help,
    ];

    /// 不會變的英文代號（設定檔用）：`new-tab`、`go-to-tab-3`、`view-2`……
    pub fn section(self) -> Section { section_of(group(self)) }

    pub fn display_name(self) -> String {
        match self {
            NextTab => tr!("下一個分頁", "Next tab", "次のタブ").into(),
            PrevTab => tr!("上一個分頁", "Previous tab", "前のタブ").into(),
            GoToTab(n) => trf!("跳到分頁 {n}", "Go to tab {n}", "タブ{n}へ移動"),
            MoveTabLeft => tr!("分頁向左移", "Move tab left", "タブを左へ移動").into(),
            MoveTabRight => tr!("分頁向右移", "Move tab right", "タブを右へ移動").into(),
            View(n) => trf!("檢視模式 {n}", "View mode {n}", "表示モード {n}"),
            Back => tr!("上一頁", "Back", "戻る").into(),
            Forward => tr!("下一頁", "Forward", "進む").into(),
            Up => tr!("上一層", "Up", "上へ").into(),
            Copy => tr!("複製", "Copy", "コピー").into(),
            Cut => tr!("剪下", "Cut", "切り取り").into(),
            Paste => tr!("貼上", "Paste", "貼り付け").into(),
            _ => group_text(group(self)).into(),
        }
    }

    pub fn id(self) -> String {
        let fixed = match self {
            NewTab => "new-tab",
            CloseTab => "close-tab",
            NextTab => "next-tab",
            PrevTab => "previous-tab",
            GoToTab(n) => return format!("go-to-tab-{n}"),
            MoveTabLeft => "move-tab-left",
            MoveTabRight => "move-tab-right",
            ReopenTab => "reopen-tab",
            ToggleDual => "toggle-dual-pane",
            ToggleSidebar => "toggle-sidebar",
            ToggleToolbar => "toggle-toolbar",
            Preview => "quick-preview",
            PreviewPane => "preview-pane",
            OldDualShortcut => "old-dual-pane-shortcut",
            View(n) => return format!("view-{n}"),
            Settings => "settings",
            EditPath => "edit-path",
            OldPathShortcut => "old-edit-path-shortcut",
            QuickGo => "quick-go",
            Search => "search",
            Refresh => "refresh",
            Back => "back",
            Forward => "forward",
            Up => "up",
            Properties => "properties",
            Undo => "undo",
            Copy => "copy",
            Cut => "cut",
            Paste => "paste",
            CopyPath => "copy-path",
            NewFolder => "new-folder",
            SelectAll => "select-all",
            Open => "open",
            Rename => "rename",
            Delete => "delete",
            DeletePermanently => "delete-permanently",
            Help => "help",
        };
        fixed.to_string()
    }

    /// 由英文代號找回可以自訂的命令（不分大小寫）
    pub fn from_id(id: &str) -> Option<Cmd> {
        let id = id.trim().to_ascii_lowercase();
        Cmd::CUSTOMIZABLE.iter().copied().find(|c| c.id() == id)
    }

    /// 自訂的按法放在哪裡有效：沿用預設按法的範圍（刪除、重新命名只在清單上）
    fn scope(self) -> Scope {
        BINDINGS.iter().find(|b| b.cmd == self).map_or(Global, |b| b.scope)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub key: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// 連按兩下（只有空白鍵：「雙擊空白鍵」）
    pub double: bool,
    pub scope: Scope,
    pub cmd: Cmd,
    /// 列在說明的快速鍵一覽
    pub help: bool,
}

const fn b(key: u32, ctrl: bool, shift: bool, alt: bool, scope: Scope, cmd: Cmd) -> Binding {
    Binding { key, ctrl, shift, alt, double: false, scope, cmd, help: true }
}

/// 不列在說明裡的（同一個命令的其他按法，例如鍵盤上的「上一頁」鍵）
const fn quiet(key: u32, ctrl: bool, shift: bool, alt: bool, scope: Scope, cmd: Cmd) -> Binding {
    Binding { key, ctrl, shift, alt, double: false, scope, cmd, help: false }
}

use vk::*;
use Cmd::*;
use Scope::*;

/// 快速鍵表。順序就是說明裡的順序（同一個命令的幾種按法合成一列）。
pub const BINDINGS: &[Binding] = &[
    b(letter(b'T'), true, false, false, Global, NewTab),
    b(letter(b'N'), true, false, false, Global, NewTab),
    b(letter(b'W'), true, false, false, Global, CloseTab),
    b(TAB, true, false, false, Global, NextTab),
    b(NEXT, true, false, false, Global, NextTab),
    b(TAB, true, true, false, Global, PrevTab),
    b(PRIOR, true, false, false, Global, PrevTab),
    b(digit(1), true, false, false, Global, GoToTab(1)),
    b(digit(2), true, false, false, Global, GoToTab(2)),
    b(digit(3), true, false, false, Global, GoToTab(3)),
    b(digit(4), true, false, false, Global, GoToTab(4)),
    b(digit(5), true, false, false, Global, GoToTab(5)),
    b(digit(6), true, false, false, Global, GoToTab(6)),
    b(digit(7), true, false, false, Global, GoToTab(7)),
    b(digit(8), true, false, false, Global, GoToTab(8)),
    b(digit(9), true, false, false, Global, GoToTab(9)),
    b(PRIOR, true, true, false, Global, MoveTabLeft),
    b(NEXT, true, true, false, Global, MoveTabRight),
    b(letter(b'T'), true, true, false, Global, ReopenTab),
    b(OEM_5, true, false, false, Global, ToggleDual),
    quiet(letter(b'D'), true, true, false, Global, OldDualShortcut),
    b(digit(1), true, true, false, Global, View(1)),
    b(digit(2), true, true, false, Global, View(2)),
    b(digit(3), true, true, false, Global, View(3)),
    b(digit(4), true, true, false, Global, View(4)),
    b(digit(5), true, true, false, Global, View(5)),
    b(digit(6), true, true, false, Global, View(6)),
    b(digit(7), true, true, false, Global, View(7)),
    b(digit(8), true, true, false, Global, View(8)),
    b(letter(b'B'), true, false, false, Global, ToggleSidebar),
    b(SPACE, false, false, false, List, Preview),
    b(letter(b'P'), false, false, true, Global, PreviewPane),
    b(letter(b'E'), true, false, false, Global, EditPath),
    quiet(letter(b'L'), true, false, false, Global, OldPathShortcut),
    b(letter(b'D'), false, false, true, Global, EditPath),
    b(letter(b'P'), true, false, false, Global, QuickGo),
    b(letter(b'F'), true, false, false, Global, Search),
    b(LEFT, false, false, true, Global, Back),
    quiet(BROWSER_BACK, false, false, false, Global, Back),
    b(RIGHT, false, false, true, Global, Forward),
    quiet(BROWSER_FORWARD, false, false, false, Global, Forward),
    b(UP, false, false, true, Global, Up),
    quiet(BACK, false, false, false, List, Back),
    b(F5, false, false, false, Global, Refresh),
    b(letter(b'Z'), true, false, false, NotEdit, Undo),
    quiet(RETURN, false, false, false, List, Open),
    b(F2, false, false, false, List, Rename),
    b(DELETE, false, false, false, List, Delete),
    b(letter(b'D'), true, false, false, List, Delete),
    b(DELETE, false, true, false, List, DeletePermanently),
    b(letter(b'C'), true, false, false, NotEdit, Copy),
    b(letter(b'X'), true, false, false, NotEdit, Cut),
    b(letter(b'V'), true, false, false, NotEdit, Paste),
    b(letter(b'C'), true, true, false, NotEdit, CopyPath),
    b(letter(b'N'), true, true, false, NotEdit, NewFolder),
    quiet(letter(b'A'), true, false, false, List, SelectAll),
    b(RETURN, false, false, true, NotEdit, Properties),
    b(F12, false, false, false, Global, Settings),
    b(OEM_COMMA, true, false, false, Global, Settings),
    b(F1, false, false, false, Global, Help),
];

/// 查預設的表：按下的鍵在目前的位置對應哪個命令。`in_edit`：焦點在路徑框或搜尋框；`in_list`：焦點在檔案清單。
#[cfg(test)]
pub fn lookup(key: u32, ctrl: bool, shift: bool, alt: bool, in_edit: bool, in_list: bool) -> Option<Cmd> {
    lookup_in(BINDINGS, key, ctrl, shift, alt, in_edit, in_list)
}

fn lookup_in(bindings: &[Binding], key: u32, ctrl: bool, shift: bool, alt: bool, in_edit: bool, in_list: bool) -> Option<Cmd> {
    bindings
        .iter()
        .find(|b| {
            !b.double
                && b.key == key
                && b.ctrl == ctrl
                && b.shift == shift
                && b.alt == alt
                && b.scope.applies(in_edit, in_list)
        })
        .map(|b| b.cmd)
}

/// 有名字的按鍵（字母、數字與 F1～F24 另外處理）。第一個是說明裡的寫法，後面是解析時也接受的別名。
const KEY_NAMES: &[(u32, &[&str])] = &[
    (BACK, &["Backspace"]),
    (TAB, &["Tab"]),
    (RETURN, &["Enter", "Return"]),
    (ESCAPE, &["Esc", "Escape"]),
    (SPACE, &["Space"]),
    (PRIOR, &["PgUp", "PageUp"]),
    (NEXT, &["PgDn", "PageDown"]),
    (END, &["End"]),
    (HOME, &["Home"]),
    (LEFT, &["←", "Left"]),
    (UP, &["↑", "Up"]),
    (RIGHT, &["→", "Right"]),
    (DOWN, &["↓", "Down"]),
    (INSERT, &["Insert", "Ins"]),
    (DELETE, &["Delete", "Del"]),
    (OEM_COMMA, &[","]),
    (OEM_5, &["\\"]),
    (BROWSER_BACK, &["BrowserBack"]),
    (BROWSER_FORWARD, &["BrowserForward"]),
];

fn key_name(key: u32) -> String {
    if let Some((_, names)) = KEY_NAMES.iter().find(|(k, _)| *k == key) {
        return names[0].to_string();
    }
    match key {
        F1..=F24 => format!("F{}", key - F1 + 1),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).map(String::from).unwrap_or_default(),
        _ => format!("0x{key:02X}"),
    }
}

/// 一組按鍵：按鍵與修飾鍵
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub key: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// 連按兩下（見 [`Binding::double`]）
    pub double: bool,
}

/// 「Ctrl+Shift+T」「Alt+←」「F5」「ctrl + pgdn」「Space×2」：設定檔的寫法（不分大小寫、可以有空白）。
/// 認不得時回傳 None。
pub fn parse_combo(text: &str) -> Option<Combo> {
    let (text, double) = match text.trim().strip_suffix("×2") {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    let parts: Vec<String> = text.split('+').map(|p| p.trim().to_string()).collect();
    // 「Ctrl++」：最後一個是加號鍵（不支援），空的部分不合法
    if parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let (last, mods) = parts.split_last()?;
    let mut c = Combo { key: 0, ctrl: false, shift: false, alt: false, double };
    for m in mods {
        let flag = match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => &mut c.ctrl,
            "shift" => &mut c.shift,
            "alt" => &mut c.alt,
            _ => return None,
        };
        if *flag {
            return None; // 同一個修飾鍵寫兩次
        }
        *flag = true;
    }
    let lower = last.to_lowercase();
    c.key = if let Some((k, _)) = KEY_NAMES.iter().find(|(_, names)| names.iter().any(|n| n.to_lowercase() == lower)) {
        *k
    } else if last.chars().count() == 1 && last.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        last.to_ascii_uppercase().chars().next()? as u32
    } else {
        // F1～F24
        F1 + lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n))? - 1
    };
    Some(c)
}

impl Combo {
    /// 不能拿來給 `cmd` 的按法：沒有 Ctrl 或 Alt 的字母、數字、空白鍵、Esc、Tab 與標點（打字跳到項目、
    /// 離開輸入框、換焦點要用）。空白鍵只能給快速預覽（按住看一下），或設成「雙擊空白鍵」；連按兩下只支援空白鍵，
    /// 快速預覽要分按住和輕點，不能連按
    pub fn reserved(&self, cmd: Cmd) -> bool {
        let plain = !self.ctrl && !self.shift && !self.alt;
        if self.double {
            return !(plain && self.key == SPACE) || cmd == Preview;
        }
        if cmd == Preview && plain && self.key == SPACE {
            return false;
        }
        !self.ctrl && !self.alt && (matches!(self.key, 0x30..=0x39 | 0x41..=0x5A | SPACE | ESCAPE | TAB | OEM_COMMA | OEM_5))
    }

    /// 存進設定檔的寫法（[`parse_combo`] 讀得回來）
    pub fn label(&self) -> String {
        label(&self.binding())
    }

    /// 畫面上顯示的寫法：「空白鍵」「雙擊空白鍵」，其他和 [`Self::label`] 相同
    pub fn display_label(&self) -> String {
        display_label(&self.binding())
    }

    /// 放進句子裡的寫法：中文句子裡，和英數之間空一格（「按住空白鍵放大」「按住 F3 放大」）
    pub fn inline_label(&self) -> String {
        let text = self.display_label();
        let pad = tr!(" ", "", "");
        let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii());
        let before = if ascii(text.chars().next()) { pad } else { "" };
        let after = if ascii(text.chars().last()) { pad } else { "" };
        format!("{before}{text}{after}")
    }

    fn binding(&self) -> Binding {
        Binding { key: self.key, ctrl: self.ctrl, shift: self.shift, alt: self.alt, double: self.double, scope: Global, cmd: Refresh, help: true }
    }

    /// 寫成文字（存進設定檔）再讀回來還是同一組按鍵：認不得名稱的按鍵（例如某些標點、數字鍵台）存不進去
    pub fn round_trips(&self) -> bool {
        parse_combo(&self.label()) == Some(*self)
    }
}

/// 一筆快速鍵的寫法，例如「Ctrl+Shift+D」「Space×2」
pub fn label(b: &Binding) -> String {
    let mut s = modifiers(b);
    s.push_str(&key_name(b.key));
    if b.double {
        s.push_str("×2");
    }
    s
}

/// 畫面上的寫法：空白鍵寫成「空白鍵」，連按兩下寫成「雙擊空白鍵」
pub fn display_label(b: &Binding) -> String {
    if b.key != SPACE {
        return label(b);
    }
    let mut s = modifiers(b);
    s.push_str(tr!("空白鍵", "Space", "Spaceキー"));
    if b.double {
        trf!("雙擊{}", "{} ×2", "{} ×2", s)
    } else {
        s
    }
}

fn modifiers(b: &Binding) -> String {
    let mut s = String::new();
    if b.ctrl {
        s.push_str("Ctrl+");
    }
    if b.shift {
        s.push_str("Shift+");
    }
    if b.alt {
        s.push_str("Alt+");
    }
    s
}

/// 說明裡一列的分組：同一組的命令合成一列
fn group(cmd: Cmd) -> u8 {
    match cmd {
        NewTab => 1,
        CloseTab => 2,
        NextTab | PrevTab => 3,
        GoToTab(_) => 4,
        MoveTabLeft | MoveTabRight => 5,
        ReopenTab => 6,
        ToggleDual | OldDualShortcut => 7,
        View(_) => 8,
        EditPath | OldPathShortcut => 9,
        QuickGo => 10,
        Search => 11,
        Back | Forward => 12,
        Refresh => 13,
        Undo => 14,
        Open => 15,
        Rename => 16,
        Delete => 17,
        DeletePermanently => 18,
        Copy | Cut | Paste => 19,
        CopyPath => 20,
        NewFolder => 21,
        SelectAll => 22,
        Properties => 23,
        Settings => 24,
        Help => 25,
        ToggleSidebar => 26,
        Preview => 27,
        Up => 28,
        ToggleToolbar => 29,
        PreviewPane => 30,
    }
}

/// 說明頁的快速鍵一覽分成幾段（依說明一列的分組）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Tabs,
    View,
    Navigate,
    Files,
    Other,
}

fn section_of(group: u8) -> Section {
    match group {
        1..=7 => Section::Tabs,
        8 | 26 | 27 | 29 | 30 => Section::View,
        9..=13 | 28 => Section::Navigate,
        14..=23 => Section::Files,
        _ => Section::Other,
    }
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Tabs => tr!("分頁與雙欄", "Tabs and panes", "タブとペイン"),
            Section::View => tr!("檢視", "View", "表示"),
            Section::Navigate => tr!("移動與搜尋", "Getting around", "移動と検索"),
            Section::Files => tr!("檔案與資料夾", "Files and folders", "ファイルとフォルダー"),
            Section::Other => tr!("其他", "Other", "その他"),
        }
    }
}

fn group_text(group: u8) -> &'static str {
    match group {
        1 => tr!("新分頁", "New tab", "新しいタブ"),
        2 => tr!("關閉分頁（分頁上按中鍵也可以）", "Close tab (or middle-click the tab)", "タブを閉じる（中クリックでも可）"),
        3 => tr!("下一個／上一個分頁", "Next/previous tab", "次／前のタブ"),
        4 => tr!("跳到第 1～8 個分頁，Ctrl+9 是最後一個", "Go to tab 1–8; Ctrl+9 goes to the last tab", "タブ1～8へ移動します。Ctrl+9で最後のタブへ移動します"),
        5 => tr!("調整分頁順序（也可以直接拖曳分頁）", "Reorder tabs (or drag a tab)", "タブの順序を変更（タブをドラッグしても可）"),
        6 => tr!("重新開啟剛關掉的分頁", "Reopen the tab you just closed", "閉じたばかりのタブを再度開く"),
        7 => tr!("單欄／雙欄", "Single/dual pane", "シングル/デュアルペイン"),
        8 => tr!("超大圖示、大圖示…詳細資料、並排、內容", "Extra large icons, large icons… details, tiles, content", "特大アイコン、大アイコン…詳細、並べて表示、コンテンツ"),
        9 => tr!("編輯路徑", "Edit path", "パスを編集"),
        10 => tr!("快速前往最近去過或釘選的資料夾", "Go to a recent or pinned folder", "最近使った・ピン留めしたフォルダーへ移動"),
        11 => tr!("搜尋檔名", "Search file names", "ファイル名を検索"),
        12 => tr!("上一頁／下一頁", "Back/forward", "戻る／進む"),
        13 => tr!("重新整理", "Refresh", "最新の情報に更新"),
        14 => tr!("復原重新命名、移動、刪除或新增", "Undo rename, move, delete or new item", "名前の変更、移動、削除、新規作成を元に戻す"),
        15 => tr!("開啟", "Open", "開く"),
        16 => tr!("重新命名", "Rename", "名前の変更"),
        17 => tr!("刪除到資源回收筒", "Delete to Recycle Bin", "ごみ箱へ削除"),
        18 => tr!("永久刪除（會先確認）", "Delete permanently (asks first)", "完全に削除（事前に確認）"),
        19 => tr!("複製／剪下／貼上", "Copy/cut/paste", "コピー/切り取り/貼り付け"),
        20 => tr!("複製路徑", "Copy path", "パスのコピー"),
        21 => tr!("新增資料夾", "New folder", "新しいフォルダー"),
        22 => tr!("全選", "Select all", "すべて選択"),
        23 => tr!("內容", "Properties", "プロパティ"),
        24 => tr!("設定", "Settings", "設定"),
        26 => tr!("收合或展開側欄", "Collapse or expand the sidebar", "サイドバーを折りたたむ/展開する"),
        27 => tr!("快速預覽（按住看、輕點留著）", "Quick preview (hold or tap)", "クイックプレビュー（押し続けるか軽く押す）"),
        28 => tr!("上一層", "Up one level", "1 つ上の階層へ"),
        29 => tr!("收合或展開上方功能列", "Collapse or expand the toolbar", "ツールバーを折りたたむ/展開する"),
        30 => tr!("顯示或隱藏預覽窗格", "Show or hide the preview pane", "プレビューウィンドウを表示または非表示にする"),
        _ => tr!("說明（這一頁）", "Help (this page)", "ヘルプ（このページ）"),
    }
}

/// 一組按鍵的寫法：連續的數字寫成範圍（Ctrl+Shift+1～8），其他用「、」隔開
fn keys_text(bindings: &[&Binding]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bindings.len() {
        let first = bindings[i];
        let is_digit = |b: &Binding| (0x30..=0x39).contains(&b.key);
        let mut j = i;
        while is_digit(first)
            && j + 1 < bindings.len()
            && is_digit(bindings[j + 1])
            && bindings[j + 1].key == bindings[j].key + 1
            && (bindings[j + 1].ctrl, bindings[j + 1].shift, bindings[j + 1].alt) == (first.ctrl, first.shift, first.alt)
        {
            j += 1;
        }
        if j > i + 1 {
            out.push(format!("{}～{}", display_label(first), key_name(bindings[j].key)));
        } else {
            for b in &bindings[i..=j] {
                out.push(display_label(b));
            }
        }
        i = j + 1;
    }
    out.join(separator())
}

/// 說明頁列出好幾個按法時，中間的分隔
pub fn separator() -> &'static str {
    tr!("、", ", ", "、")
}

/// 預設的表的說明一覽（按鍵, 說明）
#[cfg(test)]
pub fn help_rows() -> Vec<(String, String)> {
    help_rows_in(BINDINGS)
}

/// 說明頁的快速鍵一覽，分段：(段落, [(按鍵, 說明)])，段落的順序依第一次出現在表裡的順序
fn help_sections_in(bindings: &[Binding]) -> Vec<(Section, Vec<(String, String)>)> {
    let mut groups: Vec<u8> = Vec::new();
    for b in bindings.iter().filter(|b| b.help) {
        let g = group(b.cmd);
        if !groups.contains(&g) {
            groups.push(g);
        }
    }
    let rows = help_rows_in(bindings);
    let mut out: Vec<(Section, Vec<(String, String)>)> = Vec::new();
    for (g, row) in groups.into_iter().zip(rows) {
        let section = section_of(g);
        match out.iter_mut().find(|(s, _)| *s == section) {
            Some((_, list)) => list.push(row),
            None => out.push((section, vec![row])),
        }
    }
    out
}

/// 說明的快速鍵一覽（按鍵, 說明），依快速鍵表的順序
fn help_rows_in(bindings: &[Binding]) -> Vec<(String, String)> {
    let mut groups: Vec<u8> = Vec::new();
    for b in bindings.iter().filter(|b| b.help) {
        let g = group(b.cmd);
        if !groups.contains(&g) {
            groups.push(g);
        }
    }
    groups
        .into_iter()
        .map(|g| {
            let list: Vec<&Binding> = bindings.iter().filter(|b| b.help && group(b.cmd) == g).collect();
            // 「跳到第 N 個分頁」的 Ctrl+9 寫在說明文字裡
            let list: Vec<&Binding> = if g == 4 { list.into_iter().filter(|b| b.cmd != GoToTab(9)).collect() } else { list };
            (keys_text(&list), group_text(g).to_string())
        })
        .collect()
}

/// 兩筆按法會不會在同一個地方同時成立（按鍵與修飾鍵相同，範圍會同時成立：全域和任何地方、不在輸入框和清單）
fn clash(a: &Binding, b: &Binding) -> bool {
    let overlaps = a.scope == b.scope || a.scope == Global || b.scope == Global || matches!((a.scope, b.scope), (NotEdit, List) | (List, NotEdit));
    a.key == b.key && (a.ctrl, a.shift, a.alt, a.double) == (b.ctrl, b.shift, b.alt, b.double) && overlaps
}

/// 主視窗用的快速鍵表：預設是 [`BINDINGS`]，可以套上自訂的按法
#[derive(Clone, Debug)]
pub struct Keymap {
    bindings: Vec<Binding>,
}

impl Default for Keymap {
    fn default() -> Keymap {
        Keymap { bindings: BINDINGS.to_vec() }
    }
}

impl Keymap {
    /// 按下的鍵在目前的位置對應哪個命令。`in_edit`：焦點在路徑框或搜尋框；`in_list`：焦點在檔案清單。
    pub fn lookup(&self, key: u32, ctrl: bool, shift: bool, alt: bool, in_edit: bool, in_list: bool) -> Option<Cmd> {
        lookup_in(&self.bindings, key, ctrl, shift, alt, in_edit, in_list)
    }

    /// 說明的快速鍵一覽（同 [`help_rows`]，自訂的按法也列進去）
    #[cfg(test)]
    pub fn help_rows(&self) -> Vec<(String, String)> {
        help_rows_in(&self.bindings)
    }

    /// 說明頁的快速鍵一覽，分成分頁、檢視、移動與搜尋、檔案、其他幾段
    pub fn help_sections(&self) -> Vec<(Section, Vec<(String, String)>)> {
        help_sections_in(&self.bindings)
    }

    /// 連按兩下（雙擊空白鍵）在目前的位置對應哪個命令；`in_edit`、`in_list` 同 [`Self::lookup`]
    pub fn lookup_double(&self, key: u32, in_edit: bool, in_list: bool) -> Option<Cmd> {
        self.bindings.iter().find(|b| b.double && b.key == key && b.scope.applies(in_edit, in_list)).map(|b| b.cmd)
    }

    pub fn with_hint(&self, name: &str, cmd: Cmd, separator: &str) -> String {
        let keys = self.bindings.iter().filter(|b| b.cmd == cmd && b.help).map(display_label).collect::<Vec<_>>().join(" / ");
        if keys.is_empty() { name.into() } else { format!("{name}{separator}{keys}") }
    }

    /// 把 `combo` 給 `cmd` 用的話，哪些可以自訂的命令會失去這個按法（同一個地方已經在用的；舊快速鍵的提示不算）
    pub fn taken_by(&self, cmd: Cmd, combo: Combo) -> Vec<Cmd> {
        let new = Binding { key: combo.key, ctrl: combo.ctrl, shift: combo.shift, alt: combo.alt, double: combo.double, scope: cmd.scope(), cmd, help: true };
        let mut out: Vec<Cmd> = Vec::new();
        for b in &self.bindings {
            if b.cmd != cmd && Cmd::CUSTOMIZABLE.contains(&b.cmd) && clash(b, &new) && !out.contains(&b.cmd) {
                out.push(b.cmd);
            }
        }
        out
    }

    /// 某個命令目前的按法
    pub fn combos(&self, cmd: Cmd) -> Vec<Combo> {
        self.bindings.iter().filter(|b| b.cmd == cmd).map(|b| Combo { key: b.key, ctrl: b.ctrl, shift: b.shift, alt: b.alt, double: b.double }).collect()
    }

    /// 同一個地方有兩筆一樣按法的（預設的表一定沒有）
    #[cfg(test)]
    pub fn conflicts(&self) -> Vec<(Binding, Binding)> {
        let mut out = Vec::new();
        for (i, a) in self.bindings.iter().enumerate() {
            for b in &self.bindings[i + 1..] {
                if a.cmd != b.cmd && clash(a, b) {
                    out.push((*a, *b));
                }
            }
        }
        out
    }

    /// 套上自訂的按法：(命令代號, 按法)，按法空著表示這個命令不用快速鍵。自訂的命令拿掉原本所有的按法
    /// （包括不列在說明裡的），換成新的；新的按法和別的命令撞在一起時，自訂的優先，原本那個命令的這個按法拿掉。
    /// 回傳新的表與要告訴使用者的訊息（看不懂的命令或按法、不能用的按法、被拿掉的預設按法）。
    pub fn with_overrides(overrides: &[(String, Vec<String>)]) -> (Keymap, Vec<String>) {
        let mut map = Keymap::default();
        let mut notes = Vec::new();
        for (id, combos) in overrides {
            let Some(cmd) = Cmd::from_id(id) else {
                notes.push(trf!("快速鍵：不認得的命令「{}」", "Shortcuts: unknown command “{}”", "ショートカット：不明なコマンド「{}」", id));
                continue;
            };
            let mut parsed = Vec::new();
            for text in combos {
                match parse_combo(text) {
                    Some(c) if c.reserved(cmd) => notes.push(trf!("快速鍵：「{}」不能自訂（打字、預覽或換焦點要用）", "Shortcuts: “{}” can't be customized (used for typing, preview or focus)", "ショートカット：「{}」はカスタマイズできません（入力、プレビュー、フォーカス切り替えに使用されます）", text)),
                    Some(c) => parsed.push(c),
                    None => notes.push(trf!("快速鍵：看不懂「{}」（例如 Ctrl+Shift+T、Alt+←、F5）", "Shortcuts: can't read “{}” (e.g. Ctrl+Shift+T, Alt+←, F5)", "ショートカット：「{}」を読み取れません（例: Ctrl+Shift+T、Alt+←、F5）", text)),
                }
            }
            let scope = cmd.scope();
            map.bindings.retain(|b| b.cmd != cmd);
            for c in parsed {
                let new = Binding { key: c.key, ctrl: c.ctrl, shift: c.shift, alt: c.alt, double: c.double, scope, cmd, help: true };
                let before = map.bindings.len();
                let taken: Vec<Cmd> = map.bindings.iter().filter(|b| clash(b, &new)).map(|b| b.cmd).collect();
                map.bindings.retain(|b| !clash(b, &new));
                if map.bindings.len() != before {
                    for other in taken {
                        notes.push(trf!("快速鍵：{} 改給「{}」，原本的「{}」不再用這個按法", "Shortcuts: {} now runs “{}” instead of “{}”", "ショートカット：{} の実行先が「{}」に変更され、「{}」ではなくなりました", c.label(), cmd.id(), other.id()));
                    }
                }
                map.bindings.push(new);
            }
        }
        (map, notes)
    }
}

/// 「雙擊空白鍵」的判斷（命令見 [`Keymap::lookup_double`]）：第一下要是輕點（很快放開），第二下在系統的
/// 連按兩下時間內按下才算。第一下照常處理（例如開預覽），第二下才執行連按的命令。
#[derive(Clone, Copy, Debug, Default)]
pub struct DoubleTap {
    /// 第一下按下的時間（訊息時間）
    first: Option<u32>,
    /// 第一下已經很快放開
    tapped: bool,
}

impl DoubleTap {
    /// 按下時（不算按住的自動重複）先問：這是不是連按的第二下。是的話歸零
    pub fn second(&mut self, time: u32, window: u32) -> bool {
        let second = self.tapped && self.first.is_some_and(|t| time.wrapping_sub(t) <= window);
        if second {
            self.reset();
        }
        second
    }

    /// 記下這次按下當作第一下
    pub fn start(&mut self, time: u32) {
        *self = DoubleTap { first: Some(time), tapped: false };
    }

    /// 放開時：按下不到 `tap_ms` 就是輕點，按住的不算第一下
    pub fn release(&mut self, time: u32, tap_ms: u32) {
        if let Some(t) = self.first.filter(|_| !self.tapped) {
            if time.wrapping_sub(t) < tap_ms {
                self.tapped = true;
            } else {
                self.reset();
            }
        }
    }

    /// 中間按了別的鍵或滑鼠：不算連按
    pub fn reset(&mut self) {
        *self = DoubleTap::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一個地方不能有兩筆一樣的按鍵組合（全域的組合在任何地方都會先被它接走）
    #[test]
    fn no_duplicate_combinations() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in &BINDINGS[i + 1..] {
                assert!(!clash(a, b), "{} 同時是 {:?} 與 {:?}", label(a), a.cmd, b.cmd);
            }
        }
    }

    /// D 鍵：Ctrl+D 刪除（清單）、Alt+D 編輯路徑、Ctrl+Shift+D 只提示雙欄改成 Ctrl+\，不再切換雙欄
    #[test]
    fn d_key_does_not_overlap() {
        let d = vk::letter(b'D');
        assert_eq!(lookup(d, true, false, false, false, true), Some(Delete));
        // 不在清單裡時 Ctrl+D 什麼都不做（不會刪到清單裡選著的項目）
        assert_eq!(lookup(d, true, false, false, false, false), None);
        assert_eq!(lookup(d, false, false, true, false, false), Some(EditPath));
        assert_eq!(lookup(d, true, true, false, false, true), Some(OldDualShortcut));
        let commands: Vec<Cmd> = BINDINGS.iter().filter(|b| b.key == d).map(|b| b.cmd).collect();
        assert_eq!(commands.len(), 3, "{commands:?}");
        assert_eq!(lookup(vk::OEM_5, true, false, false, true, false), Some(ToggleDual));
    }

    /// 編輯路徑是 Ctrl+E（和 Alt+D）；舊的 Ctrl+L 只提示改成 Ctrl+E，不列在說明裡
    #[test]
    fn edit_path_is_ctrl_e() {
        assert_eq!(lookup(vk::letter(b'E'), true, false, false, false, true), Some(EditPath));
        assert_eq!(lookup(vk::letter(b'E'), true, false, false, true, false), Some(EditPath));
        assert_eq!(lookup(vk::letter(b'L'), true, false, false, false, true), Some(OldPathShortcut));
        let help = help_rows();
        assert!(help.iter().any(|(k, _)| k.contains("Ctrl+E") && k.contains("Alt+D")), "{help:?}");
        assert!(!help.iter().any(|(k, _)| k.contains("Ctrl+L")), "{help:?}");
    }

    #[test]
    fn lookups_respect_scope_and_modifiers() {
        // 輸入框裡：Ctrl+Z、Ctrl+C 交給輸入框；Ctrl+T、F5 照常
        assert_eq!(lookup(vk::letter(b'Z'), true, false, false, true, false), None);
        assert_eq!(lookup(vk::letter(b'C'), true, false, false, true, false), None);
        assert_eq!(lookup(vk::letter(b'T'), true, false, false, true, false), Some(NewTab));
        assert_eq!(lookup(vk::F5, false, false, false, true, false), Some(Refresh));
        // 修飾鍵要完全相同
        assert_eq!(lookup(vk::letter(b'T'), true, true, false, false, true), Some(ReopenTab));
        assert_eq!(lookup(vk::letter(b'N'), true, true, false, false, true), Some(NewFolder));
        assert_eq!(lookup(vk::letter(b'W'), true, true, false, false, true), None);
        assert_eq!(lookup(vk::DELETE, false, true, false, false, true), Some(DeletePermanently));
        assert_eq!(lookup(vk::digit(9), true, false, false, false, true), Some(GoToTab(9)));
        assert_eq!(lookup(vk::digit(3), true, true, false, false, true), Some(View(3)));
    }

    #[test]
    fn command_ids_round_trip() {
        let mut seen = std::collections::HashSet::new();
        for c in Cmd::CUSTOMIZABLE {
            assert_eq!(Cmd::from_id(&c.id()), Some(*c), "{c:?}");
            assert!(seen.insert(c.id()), "重複的代號 {}", c.id());
        }
        // 每個在表裡的命令（舊快速鍵的提示除外）都可以自訂
        for b in BINDINGS.iter().filter(|b| !matches!(b.cmd, OldDualShortcut | OldPathShortcut)) {
            assert!(Cmd::CUSTOMIZABLE.contains(&b.cmd), "{:?}", b.cmd);
        }
        assert_eq!(Cmd::from_id(" New-Tab "), Some(NewTab));
        assert_eq!(Cmd::from_id("old-dual-pane-shortcut"), None);
    }

    #[test]
    fn combos_parse_like_the_help_writes_them() {
        for b in BINDINGS {
            let c = parse_combo(&label(b)).unwrap_or_else(|| panic!("{}", label(b)));
            assert_eq!((c.key, c.ctrl, c.shift, c.alt, c.double), (b.key, b.ctrl, b.shift, b.alt, b.double), "{}", label(b));
        }
        assert_eq!(parse_combo("ctrl + shift + t"), Some(Combo { key: vk::letter(b'T'), ctrl: true, shift: true, alt: false, double: false }));
        assert_eq!(parse_combo("Alt+Left"), Some(Combo { key: vk::LEFT, ctrl: false, shift: false, alt: true, double: false }));
        assert_eq!(parse_combo("space×2"), Some(Combo { key: vk::SPACE, ctrl: false, shift: false, alt: false, double: true }));
        assert_eq!(parse_combo("Ctrl+PageDown").map(|c| c.key), Some(vk::NEXT));
        assert_eq!(parse_combo("F11").map(|c| c.key), Some(vk::F1 + 10));
        assert_eq!(parse_combo("Ctrl+Ctrl+T"), None);
        assert_eq!(parse_combo("Hyper+T"), None);
        assert_eq!(parse_combo("Ctrl+"), None);
        assert_eq!(parse_combo("Ctrl+F25"), None);
        let reserved = |text: &str, cmd: Cmd| parse_combo(text).is_some_and(|c| c.reserved(cmd));
        assert!(reserved("Space", NewTab));
        assert!(reserved("A", NewTab));
        assert!(!reserved("Ctrl+A", NewTab));
        assert!(!reserved("F7", NewTab));
        // 空白鍵：只能給快速預覽；任何命令都可以設成雙擊空白鍵，其他鍵不能雙擊
        assert!(!reserved("Space", Preview));
        assert!(reserved("Shift+Space", Preview));
        assert!(!reserved("Space×2", Back));
        assert!(reserved("F7×2", Back));
        assert!(reserved("Space×2", Preview));
    }

    #[test]
    fn overrides_replace_and_report_conflicts() {
        let map = Keymap::default();
        assert!(map.conflicts().is_empty());
        let o = |id: &str, keys: &[&str]| (id.to_string(), keys.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        // 換成 Ctrl+Shift+N 開新分頁：原本的 Ctrl+T、Ctrl+N 都不再開新分頁；新增資料夾讓出 Ctrl+Shift+N
        let (map, notes) = Keymap::with_overrides(&[o("new-tab", &["Ctrl+Shift+N"])]);
        assert_eq!(map.lookup(vk::letter(b'N'), true, true, false, false, true), Some(NewTab));
        assert_eq!(map.lookup(vk::letter(b'T'), true, false, false, false, true), None);
        assert_eq!(map.combos(NewFolder), vec![]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(map.conflicts().is_empty());
        // 自訂的刪除只在清單上有效（沿用預設的範圍）
        let (map, _) = Keymap::with_overrides(&[o("delete", &["Ctrl+Shift+X"])]);
        assert_eq!(map.lookup(vk::letter(b'X'), true, true, false, false, true), Some(Delete));
        assert_eq!(map.lookup(vk::letter(b'X'), true, true, false, false, false), None);
        assert_eq!(map.lookup(vk::DELETE, false, false, false, false, true), None);
        // 空著：不用快速鍵；說明裡就沒有那一列
        let (map, notes) = Keymap::with_overrides(&[o("refresh", &[])]);
        assert!(notes.is_empty());
        assert_eq!(map.lookup(vk::F5, false, false, false, false, true), None);
        assert!(!map.help_rows().iter().any(|(_, t)| t == tr!("重新整理", "Refresh", "最新の情報に更新")));
        // 看不懂、不能用的都說明，不影響其他的
        let (map, notes) = Keymap::with_overrides(&[o("teleport", &["Ctrl+Q"]), o("search", &["Q", "Ctrl+Q", "Ctrl+Nope"])]);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert_eq!(map.lookup(vk::letter(b'Q'), true, false, false, false, true), Some(Search));
        assert_eq!(map.lookup(vk::letter(b'Q'), false, false, false, false, true), None);
        assert!(map.help_rows().iter().any(|(k, t)| k == "Ctrl+Q" && t == tr!("搜尋檔名", "Search file names", "ファイル名を検索")));
    }

    /// 空白鍵單按是快速預覽；預設沒有雙擊空白鍵的命令，上一層是 Alt+↑。使用者可以自己把命令設成雙擊空白鍵
    #[test]
    fn space_previews_and_nothing_is_on_double_space_by_default() {
        let map = Keymap::default();
        assert_eq!(map.lookup(vk::SPACE, false, false, false, false, true), Some(Preview));
        assert_eq!(map.lookup(vk::SPACE, false, false, false, false, false), None);
        assert_eq!(map.lookup_double(vk::SPACE, false, false), None);
        assert_eq!(map.lookup_double(vk::SPACE, false, true), None);
        // 句子裡的寫法
        let combo = |text: &str| parse_combo(text).unwrap();
        assert_eq!(combo("Space").inline_label(), tr!("空白鍵", "Space", "Spaceキー"));
        assert_eq!(combo("F3").inline_label(), tr!(" F3 ", "F3", "F3"));
        assert_eq!(combo("Ctrl+Space").inline_label(), tr!(" Ctrl+空白鍵", "Ctrl+Space", "Ctrl+Space"));
        assert_eq!(map.lookup(vk::UP, false, false, true, false, true), Some(Up));
        let rows = map.help_rows();
        assert!(rows.iter().any(|(k, t)| k == "Alt+↑" && t == tr!("上一層", "Up one level", "1 つ上の階層へ")), "{rows:?}");
        // 以前的預設改過的人：設定檔裡的雙擊空白鍵照舊有效
        let o = |id: &str, keys: &[&str]| (id.to_string(), keys.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        let (map, _) = Keymap::with_overrides(&[o("up", &["Alt+Up", "Space×2"])]);
        assert_eq!(map.lookup_double(vk::SPACE, false, false), Some(Up));
        let (map, notes) = Keymap::with_overrides(&[o("up", &["Alt+Up"]), o("quick-preview", &["F3"])]);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(map.lookup_double(vk::SPACE, false, false), None);
        assert_eq!(map.lookup(vk::SPACE, false, false, false, false, true), None);
        assert_eq!(map.lookup(vk::F1 + 2, false, false, false, false, true), Some(Preview));
        let (map, notes) = Keymap::with_overrides(&[o("back", &["Space×2"])]);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(map.lookup_double(vk::SPACE, false, false), Some(Back));
        // 只在清單上有效的命令（刪除）：雙擊空白鍵在側欄、空白處不觸發
        let (map, _) = Keymap::with_overrides(&[o("delete", &["Space×2"])]);
        assert_eq!(map.lookup_double(vk::SPACE, false, false), None);
        assert_eq!(map.lookup_double(vk::SPACE, false, true), Some(Delete));
        assert_eq!(map.lookup(vk::SPACE, false, false, false, false, true), Some(Preview));
    }

    #[test]
    fn double_tap_needs_a_quick_first_tap() {
        let mut t = DoubleTap::default();
        // 第一下輕點，第二下在時間內
        assert!(!t.second(1000, 500));
        t.start(1000);
        t.release(1100, 300);
        assert!(t.second(1400, 500));
        assert!(!t.second(1450, 500), "用過就歸零");
        // 太慢、第一下按住、中間按了別的
        t.start(1000);
        t.release(1100, 300);
        assert!(!t.second(1600, 500));
        t.start(1000);
        t.release(1400, 300);
        assert!(!t.second(1450, 500));
        t.start(1000);
        t.release(1100, 300);
        t.reset();
        assert!(!t.second(1200, 500));
        // 放開前就再按（不可能是兩下）、時間繞回
        t.start(1000);
        assert!(!t.second(1100, 500));
        t.start(u32::MAX - 50);
        t.release(u32::MAX - 20, 300);
        assert!(t.second(100, 500));
    }

    #[test]
    fn help_sections_cover_every_row() {
        let map = Keymap::default();
        let sections = map.help_sections();
        let total: usize = sections.iter().map(|(_, rows)| rows.len()).sum();
        assert_eq!(total, map.help_rows().len());
        let titles: Vec<Section> = sections.iter().map(|(s, _)| *s).collect();
        assert_eq!(titles, [Section::Tabs, Section::View, Section::Navigate, Section::Files, Section::Other]);
        let other = &sections.last().unwrap().1;
        assert!(other.iter().any(|(k, _)| k == "F1"), "{other:?}");
        assert!(other.iter().any(|(k, _)| k.contains("F12")), "{other:?}");
    }

    #[test]
    fn help_lists_the_table() {
        let rows = help_rows();
        let find = |text: &str| rows.iter().find(|(_, t)| t.contains(text)).map(|(k, _)| k.clone());
        assert_eq!(find("單欄").as_deref(), Some("Ctrl+\\"));
        assert_eq!(find("超大圖示").as_deref(), Some("Ctrl+Shift+1～8"));
        assert_eq!(find("跳到第").as_deref(), Some("Ctrl+1～8"));
        assert_eq!(find("新分頁").as_deref(), Some("Ctrl+T、Ctrl+N"));
        assert_eq!(find("永久刪除").as_deref(), Some("Shift+Delete"));
        // 不列出的：舊的 Ctrl+Shift+D、鍵盤上的上一頁鍵、Backspace
        assert!(rows.iter().all(|(k, _)| !k.contains("Ctrl+Shift+D") && !k.contains("Backspace") && !k.contains("0xA6")));
    }

    #[test]
    fn capture_helpers() {
        let map = Keymap::default();
        let ctrl = |key: u32| Combo { key, ctrl: true, shift: false, alt: false, double: false };
        // Ctrl+W 是關閉分頁：給新分頁用的話，關閉分頁就沒有這個按法了
        assert_eq!(map.taken_by(NewTab, ctrl(vk::letter(b'W'))), vec![CloseTab]);
        // 自己原本的按法、沒人用的按法：不算被搶走
        assert!(map.taken_by(NewTab, ctrl(vk::letter(b'T'))).is_empty());
        assert!(map.taken_by(NewTab, ctrl(vk::letter(b'J'))).is_empty());
        // 舊快速鍵的提示（Ctrl+Shift+D）不問
        assert!(map.taken_by(NewTab, Combo { key: vk::letter(b'D'), ctrl: true, shift: true, alt: false, double: false }).is_empty());
        // 寫成文字再讀回來
        let space_twice = Combo { key: vk::SPACE, ctrl: false, shift: false, alt: false, double: true };
        // 雙擊空白鍵預設沒人用；單按空白鍵（快速預覽）和雙擊不衝突
        assert!(map.taken_by(Back, space_twice).is_empty());
        assert_eq!(map.taken_by(Back, Combo { double: false, ..space_twice }), vec![Preview]);
        for c in [ctrl(vk::letter(b'K')), Combo { key: vk::F5, ctrl: false, shift: true, alt: true, double: false }, Combo { key: vk::LEFT, ctrl: false, shift: false, alt: true, double: false }, space_twice] {
            assert!(c.round_trips(), "{}", c.label());
        }
        // 沒有名稱的按鍵（數字鍵台的 *）存不進設定檔
        assert!(!Combo { key: 0x6A, ctrl: true, shift: false, alt: false, double: false }.round_trips());
    }
}
