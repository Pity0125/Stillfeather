//! 介面語言：繁體中文、简体中文、英文或日本語。
//!
//! 文字直接寫在用到的地方，繁體中文、英文與日本語並列：`tr!("開啟", "Open", "開く")`、
//! `trf!("找不到 {name}", "Can't find {name}", "{name} が見つかりません")`。
//! 日本語を省略した舊寫法（`tr!("開啟", "Open")`）もそのまま使え、日本語介面では英文を表示する：
//! 新しい文字列が増えても、日本語譯が追いつくまで壊れない。
//! （`trf!` 和 `format!` 一樣，可以用 `{name}` 或後面接參數）。简体中文不另外寫：選了简体中文時，繁體的字串在
//! 執行時轉成大陆的用語與简体字（見 [`zhcn`]）。啟動時依設定（或 Windows 的顯示語言）呼叫一次
//! [`set_language`]，之後整個程序都用那個語言；改了設定要重新開啟才套用。
//!
//! picker/ 的取代元件以 `#[path]` 引入這個檔案（src/picker.rs 用到 `tr!`），它不設定語言，一律是繁體中文，
//! 反正元件本身沒有畫面。

use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};

#[path = "zhcn.rs"]
pub mod zhcn;

/// 介面語言
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    /// 繁體中文（程式裡寫的就是這個）
    Traditional,
    /// 简体中文：繁體的字串轉換過（見 [`zhcn`]）
    Simplified,
    English,
    Japanese,
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// 整個程序改用這個語言（啟動時呼叫一次）
pub fn set_language(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

/// 目前的介面語言
pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::Simplified,
        2 => Lang::English,
        3 => Lang::Japanese,
        _ => Lang::Traditional,
    }
}

/// 目前是不是简体中文介面
pub fn simplified() -> bool {
    lang() == Lang::Simplified
}

/// 介面字型：简体中文用微軟雅黑（字形照大陆的寫法，也有全部的简体字），
/// 日本語用游ゴシック（Yu Gothic UI，Windows 標準の日本語 UI 字型），其他用微軟正黑體
pub fn ui_face() -> &'static str {
    match lang() {
        Lang::Simplified => "Microsoft YaHei UI",
        Lang::Japanese => "Yu Gothic UI",
        _ => "Microsoft JhengHei UI",
    }
}

/// Windows 的介面語言（GetUserDefaultUILanguage 的值）是不是中文：主要語言 0x04（繁體、簡體都算）
pub fn is_chinese_langid(langid: u16) -> bool {
    langid & 0x3FF == 0x04
}

/// Windows の介面語言是不是日本語：主要語言 0x11
pub fn is_japanese_langid(langid: u16) -> bool {
    langid & 0x3FF == 0x11
}

/// 「跟隨系統」時用哪個語言：Windows 的顯示語言是中国大陆、新加坡或「中文（简体）」用简体中文，
/// 臺灣、香港、澳門或「中文（繁體）」用繁體中文，日本語（ja-JP 等）用日本語，其他語言用英文
pub fn lang_for_langid(langid: u16) -> Lang {
    if is_japanese_langid(langid) {
        return Lang::Japanese;
    }
    if !is_chinese_langid(langid) {
        return Lang::English;
    }
    // 子語言：0 中文（简体，不分地區）、2 中国大陆、4 新加坡；1 臺灣、3 香港、5 澳門、0x1F 中文（繁體）
    match langid >> 10 {
        0 | 2 | 4 => Lang::Simplified,
        _ => Lang::Traditional,
    }
}

/// 狀態列の文字が「失敗」か「取消」か（照樣顯示，不能被其他資訊蓋掉）。
/// 繁體・英文・简体は接頭辭で分かる（無法／Couldn't／已取消／Cancelled）。
/// 日本語は「〜できませんでした」のように文末に來るので、文末側のパターンで見る。
pub fn is_problem_status(status: &str) -> bool {
    is_problem_status_in(lang(), status)
}

fn is_problem_status_in(lang: Lang, status: &str) -> bool {
    match lang {
        Lang::Traditional => status.starts_with("無法") || status.starts_with("已取消"),
        Lang::Simplified => status.starts_with("无法") || status.starts_with("已取消"),
        Lang::English => status.starts_with("Couldn't") || status.starts_with("Cancelled"),
        Lang::Japanese => {
            status.contains("ませんでした")
                || status.starts_with("キャンセル済み")
                || status.contains("キャンセルしました")
        }
    }
}

/// `tr!` 選了简体中文時怎麼處理繁體的那一個：字串轉成简体，數字等照原樣
pub trait Pick: Sized {
    fn hans(zh: Self, en: Self) -> Self;
}

impl Pick for &'static str {
    fn hans(zh: Self, en: Self) -> Self {
        zhcn::convert_static(zh, en)
    }
}

macro_rules! pick_same {
    ($($t:ty),*) => {
        $(impl Pick for $t {
            fn hans(zh: Self, _en: Self) -> Self {
                zh
            }
        })*
    };
}
pick_same!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64, bool, char);

/// `trf!`、`trn!` 選了简体中文時：照繁體的樣板格式化，只把樣板本身的文字換成简体，填進去的值（檔名、
/// 路徑、錯誤訊息）照原樣。`format_args!` 寫出時，樣板的每一段文字是單獨的一次寫入，和預先拆好的段落
/// 一一對上（見 [`zhcn::template_pieces`]）；對不上的是填進去的值
pub fn format_hans(template: &'static str, args: fmt::Arguments) -> String {
    struct Out {
        text: String,
        pieces: &'static [(String, String)],
        next: usize,
    }
    impl fmt::Write for Out {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            match self.pieces.get(self.next) {
                Some((tw, cn)) if tw == s => {
                    self.text.push_str(cn);
                    self.next += 1;
                }
                _ => self.text.push_str(s),
            }
            Ok(())
        }
    }
    let mut out = Out { text: String::new(), pieces: zhcn::template_pieces(template), next: 0 };
    let _ = fmt::write(&mut out, args);
    out.text
}

/// 各語言的文字選一個：`tr!("開啟", "Open", "開く")`（简体中文由繁體轉換）。
/// 日本語を省略すると（`tr!("開啟", "Open")`）日本語介面では英文になる。
#[macro_export]
macro_rules! tr {
    ($zh:expr, $en:expr, $ja:expr $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English => $en,
            $crate::i18n::Lang::Traditional => $zh,
            $crate::i18n::Lang::Simplified => $crate::i18n::Pick::hans($zh, $en),
            $crate::i18n::Lang::Japanese => $ja,
        }
    };
    ($zh:expr, $en:expr $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English | $crate::i18n::Lang::Japanese => $en,
            $crate::i18n::Lang::Traditional => $zh,
            $crate::i18n::Lang::Simplified => $crate::i18n::Pick::hans($zh, $en),
        }
    };
}

/// 各語言的 `format!`：`trf!("找不到 {name}", "Can't find {name}", "{name} が見つかりません")`、
/// `trf!("共 {} 項", "{} items", "{} 件", n)`。日本語を省略した舊寫法も使え、日本語介面では英文になる。
/// 參數不要寫字串常值（例如 `"檔案"`）：編譯器會把它併進樣板，简体中文就對不上樣板的段落（單元測試檢查）。
/// 日本語の樣板は英文と同じプレースホルダ（名前・順序・書式）を使うこと。
#[macro_export]
macro_rules! trf {
    ($zh:literal, $en:literal, $ja:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English => format!($en $(, $arg)*),
            $crate::i18n::Lang::Traditional => format!($zh $(, $arg)*),
            $crate::i18n::Lang::Simplified => $crate::i18n::format_hans($zh, format_args!($zh $(, $arg)*)),
            $crate::i18n::Lang::Japanese => format!($ja $(, $arg)*),
        }
    };
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English | $crate::i18n::Lang::Japanese => format!($en $(, $arg)*),
            $crate::i18n::Lang::Traditional => format!($zh $(, $arg)*),
            $crate::i18n::Lang::Simplified => $crate::i18n::format_hans($zh, format_args!($zh $(, $arg)*)),
        }
    };
}

/// 英文分單複數的 `trf!`：`trn!(n; "{} 個項目", "{} item", "{} items", "{} 件", n)`。
/// 日本語は單複數を分けないので樣板は一つ。四つ（省略時は三つ）の格式要用同樣的參數。
/// 日本語を省略した舊寫法も使え、日本語介面では英文（複數形）になる。
#[macro_export]
macro_rules! trn {
    ($n:expr; $zh:literal, $one:literal, $many:literal, $ja:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English if $n == 1 => format!($one $(, $arg)*),
            $crate::i18n::Lang::English => format!($many $(, $arg)*),
            $crate::i18n::Lang::Traditional => format!($zh $(, $arg)*),
            $crate::i18n::Lang::Simplified => $crate::i18n::format_hans($zh, format_args!($zh $(, $arg)*)),
            $crate::i18n::Lang::Japanese => format!($ja $(, $arg)*),
        }
    };
    ($n:expr; $zh:literal, $one:literal, $many:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::English if $n == 1 => format!($one $(, $arg)*),
            $crate::i18n::Lang::English | $crate::i18n::Lang::Japanese => format!($many $(, $arg)*),
            $crate::i18n::Lang::Traditional => format!($zh $(, $arg)*),
            $crate::i18n::Lang::Simplified => $crate::i18n::format_hans($zh, format_args!($zh $(, $arg)*)),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        assert!(is_chinese_langid(0x0404)); // zh-TW
        assert!(is_chinese_langid(0x0804)); // zh-CN
        assert!(is_chinese_langid(0x0C04)); // zh-HK
        assert!(!is_chinese_langid(0x0409)); // en-US
        assert!(!is_chinese_langid(0x0411)); // ja-JP
        assert_eq!(lang_for_langid(0x0404), Lang::Traditional); // zh-TW
        assert_eq!(lang_for_langid(0x0C04), Lang::Traditional); // zh-HK
        assert_eq!(lang_for_langid(0x1404), Lang::Traditional); // zh-MO
        assert_eq!(lang_for_langid(0x7C04), Lang::Traditional); // zh-Hant
        assert_eq!(lang_for_langid(0x0804), Lang::Simplified); // zh-CN
        assert_eq!(lang_for_langid(0x1004), Lang::Simplified); // zh-SG
        assert_eq!(lang_for_langid(0x0004), Lang::Simplified); // zh-Hans
        assert_eq!(lang_for_langid(0x0409), Lang::English);
        assert_eq!(lang_for_langid(0x0411), Lang::Japanese); // ja-JP
        let n = 2;
        // 測試時不切換全域的語言（其他測試同時在跑），只確認寫法都能展開
        assert_eq!(trf!("{n} 個", "{n} items", "{n} 件"), "2 個");
        assert_eq!(tr!("開啟", "Open", "開く"), "開啟");
        assert_eq!(tr!(96, 110, 110), 96);
        assert_eq!(trn!(n; "{} 個項目", "{} item", "{} items", "{} 件", n), "2 個項目");
        // 日本語付きの書き方も展開できる（全域語言は繁體のまま）
        assert_eq!(tr!("開啟", "Open", "開く"), "開啟");
        assert_eq!(trf!("{n} 個", "{n} items", "{n} 件"), "2 個");
        assert_eq!(trn!(n; "{} 個項目", "{} item", "{} items", "{} 件", n), "2 個項目");
    }

    #[test]
    fn simplified_formatting_keeps_the_values() {
        // 樣板轉成简体，填進去的檔名、路徑照原樣（不會把使用者的「資料夾A」改成「资料夹A」）
        let (name, e) = ("資料夾A", "存取被拒");
        assert_eq!(format_hans("無法開啟「{name}」：{e}", format_args!("無法開啟「{name}」：{e}")), "无法打开“資料夾A”：存取被拒");
        // （參數不能寫字串或整數常值：編譯器會把它併進樣板，見 trf!）
        let (twelve, five, six, three, seven, code) = (12, 5, 6, 3, 7, 255);
        assert_eq!(format_hans("{} 個檔案", format_args!("{} 個檔案", twelve)), "12 个文件");
        assert_eq!(format_hans("{} 列 × {} 欄", format_args!("{} 列 × {} 欄", five, six)), "5 行 × 6 列");
        // 值剛好和樣板的文字一樣：照順序對，不會亂掉
        let v = "個檔案";
        assert_eq!(format_hans("{v}：{} 個檔案", format_args!("{v}：{} 個檔案", three)), "個檔案：3 个文件");
        // 格式設定（寬度、對齊、{{ }}）照樣有效
        assert_eq!(format_hans("{{檔案}} {:>4}", format_args!("{{檔案}} {:>4}", seven)), "{文件}    7");
        assert_eq!(format_hans("錯誤 0x{:08X}", format_args!("錯誤 0x{:08X}", code)), "错误 0x000000FF");
        // trn! 與 trf! 的展開（全域語言不切換，直接呼叫简体的那一條）
        let n = 3;
        assert_eq!(format_hans("{} 個項目", format_args!("{} 個項目", n)), "3 个项目");
    }

    #[test]
    fn problem_status_in_every_language() {
        // 狀態列實際會出現的失敗、取消訊息和一般訊息：[繁體, 英文, 日文]，简体照 tr! 的方式轉
        let failed = [
            ["無法完成：存取被拒", "Couldn't complete: Access is denied", "完了できませんでした：アクセスが拒否されました"],
            ["已取消讀取", "Cancelled reading", "読み取りをキャンセルしました"],
            ["已取消 · 保留 3 個結果（未完整搜尋）", "Cancelled · kept 3 results (search incomplete)", "キャンセル済み · 3件の結果を保持（検索は未完了）"],
        ];
        let normal = [
            ["正在取消…", "Cancelling…", "キャンセル中…"],
            ["搜尋完成", "Search complete", "検索が完了しました"],
            ["12 個項目  ·  1 個無法讀取", "12 items  ·  1 unreadable", "12 件  · 1件読み取り不可"],
            ["資源回收筒是空的", "The Recycle Bin is empty", "ごみ箱は空です"],
            ["Windows 的最近清單裡沒有還在的檔案", "There are no existing files in Windows' recent list", "Windowsの最近使った項目の一覧に、存在するファイルがありません"],
            ["手機裡的資料夾不支援搜尋；可以在「範圍」改成整台電腦", "Folders on a device can't be searched; choose “Whole PC” as the scope", "デバイス上のフォルダーは検索できません。範囲で「PC全体」を選択してください"],
        ];
        for (rows, expected) in [(&failed[..], true), (&normal[..], false)] {
            for &[zh, en, ja] in rows {
                let hans = <&str as Pick>::hans(zh, en);
                for (lang, text) in [(Lang::Traditional, zh), (Lang::Simplified, hans), (Lang::English, en), (Lang::Japanese, ja)] {
                    assert_eq!(is_problem_status_in(lang, text), expected, "{lang:?}: {text}");
                }
            }
        }
    }
}
