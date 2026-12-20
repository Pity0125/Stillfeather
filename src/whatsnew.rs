//! 更新後第一次開啟時介紹新功能：跳出「已更新到 0.2.2」視窗，列出這次（跳過好幾版時是這幾版）加了什麼，
//! 依介面語言顯示中文或英文（見 [`popup_text`]）；這一版沒寫新功能時改在狀態列提示「看看新功能」。
//! 說明的「新功能」頁也列出同一份（[`RELEASES`]，見 [`up_to`]）。
//! 設定檔記著上次開啟的是哪一版（`Settings::last_version`，設定檔的 `LastVersion`）。
//!
//! 發佈新版時在 [`RELEASES`] 最前面加一段：只挑使用者不看更新紀錄就不會發現的；完整的在 CHANGELOG。
//! 比目前版本新的（還沒發佈的）不會顯示，所以可以先寫好。

/// 一版加的功能，每項是（中文, English）
pub struct Release {
    pub version: &'static str,
    pub items: &'static [(&'static str, &'static str)],
}

/// 最近幾版的新功能，最新的在前面
pub const RELEASES: &[Release] = &[
    Release {
        version: "0.2.2",
        items: &[
            ("更新後第一次開啟時跳出這個視窗，說明這次更新了什麼。", "The first time you open Stillfeather after an update, this window tells you what changed."),
            ("設定 › 意見回報：寫下問題或想要的功能，按「送出」直接寄給開發者，不用填 email。", "Settings › Feedback: describe a problem or a feature you'd like and press Send to email it straight to the developer; no email address needed."),
            ("搜尋後按搜尋框的 ×、在搜尋框按 Esc，或清空後按 Enter，就回到原本的資料夾。", "After searching, click the × in the search box, press Esc there, or clear it and press Enter to go back to the folder."),
        ],
    },
    Release {
        version: "0.2.1",
        items: &[
            ("分頁可以拖到另一個 Stillfeather 視窗的分頁列，例如把獨立視窗的分頁拖回主視窗；選取、排序與上一頁紀錄都還在。", "Drag a tab onto another Stillfeather window's tab bar, for example back from a detached window to the main one; its selection, sorting and history come along."),
            ("圖示類的檢視裡，有相片的資料夾圖示會露出裡面的相片，和檔案總管一樣。", "In icon views, folders with photos show them peeking out of the folder icon, as in File Explorer."),
            ("資料夾已經開在某個分頁時，從其他地方再開它就直接切過去，不會多一個一樣的分頁。", "Opening a folder that's already open in a tab switches to that tab instead of adding a duplicate."),
            ("側欄的資料夾拖出側欄，就能複製或移動到清單、桌面或其他程式。", "Drag a folder out of the sidebar to copy or move it to the list, the desktop or another program."),
        ],
    },
    Release {
        version: "0.2.0",
        items: &[
            ("剪貼簿的圖片或文字直接貼成檔案：Win+Shift+S 截圖後，在資料夾按 Ctrl+V 就存成 PNG；網址存成捷徑、文字存成 .txt。", "Paste a picture or text as a file: after Win+Shift+S, press Ctrl+V in a folder to save a PNG; a web address becomes a shortcut, other text a .txt."),
            ("側欄「最近使用的檔案」：Windows 記下的、任何程式最近開過的檔案。", "Recent files in the sidebar: the files any program opened lately, from Windows' own list."),
            ("檔案正在使用中、刪不掉時，說出是哪個程式開著它，可以切換過去或請它結束。", "When a file is in use, Stillfeather says which program has it open, and can switch to it or ask it to close."),
            ("右鍵「移到新資料夾…」：把選取的項目放進一個新資料夾，按一次 Ctrl+Z 全部復原。", "Right-click › Move to new folder…: put the selected items in a new folder; one Ctrl+Z undoes it all."),
            ("選取資料夾時狀態列顯示它的大小；側欄的磁碟顯示剩餘空間，快滿時變紅色。", "Selecting a folder shows its size in the status bar; drives in the sidebar show free space and turn red when nearly full."),
            ("側欄可以直接拖曳資料夾：換順序、移到其他標籤，或把子資料夾、磁碟釘選進去；桌面、文件、音樂、影片、OneDrive 等預設就釘選好。", "Drag folders within the sidebar to reorder pins, move them between sections, or pin subfolders and drives; Desktop, Documents, Music, Videos, OneDrive and more are pinned by default."),
            ("按「上一頁」「下一頁」回到剛才的資料夾時，原本選取的項目和捲動位置都還在。", "Back and Forward return to the items you had selected and where you had scrolled."),
            ("搜尋框裡的範圍按鈕（寫著目前的範圍）：只搜這個資料夾、含子資料夾或整台電腦。", "The scope button in the search box (it shows the current scope): this folder only, including subfolders, or the whole PC."),
            ("「所在位置」欄只在搜尋結果出現，寫成從搜尋起點開始的位置，滑鼠停在格子上看完整路徑。", "The Location column appears only in search results, showing the path from where the search started; hover for the full path."),
            ("清單空著時直接寫出原因；篩選後沒有項目時，清單中間就有「清除篩選」。", "An empty list says why; when filters hide everything, “Clear filters” is right in the list."),
            ("工具列按鈕依情況變灰：沒有選取時不能剪下、複製、刪除，剪貼簿沒有可以貼的東西時不能貼上。", "Toolbar buttons gray out when they can't be used: nothing selected, or nothing to paste."),
            ("設定裡點選主題、文字大小等就馬上看得到效果，按「取消」改回去。", "Settings show their effect as you click (themes, text size and more); Cancel puts things back."),
            ("Stillfeather 已經開著時從其他地方開資料夾，視窗會跳到最前面。", "Opening a folder from elsewhere brings Stillfeather to the front when it's already open."),
        ],
    },
    Release {
        version: "0.1.8",
        items: &[
            ("相片資料夾的詳細資料多出「拍攝日期」「尺寸」「長度」；搜尋可以用 taken:2024-07 依拍攝日期找。", "Photo folders get Date taken, Dimensions and Length columns; search by date taken with taken:2024-07."),
            ("批次重新命名：選多個檔案按 F2，可以尋找取代、加上編號。", "Rename several files at once: select them and press F2 to find and replace or add numbers."),
            ("側欄左上角的圖示可以換成自己的圖片（設定 › 側欄圖示）。", "Use your own picture as the sidebar logo (Settings › Sidebar logo)."),
            ("路徑列按 Shift+Enter 只開啟所在的資料夾並選取那個項目，不執行。", "Shift+Enter in the path bar opens the containing folder and selects the item instead of running it."),
        ],
    },
];

/// 說明的「新功能」頁列出的版本：不比目前的版本新（還沒發佈的不列），最新的在前面
pub fn up_to(current: &str) -> impl Iterator<Item = &'static Release> + '_ {
    RELEASES.iter().filter(move |r| !crate::update::is_newer(r.version, current))
}

/// 更新後要介紹的版本：比上次開的新、不比目前的新，最新的在前面，最多 `max` 版。
/// 不知道上次開的是哪一版（0.1.8 以前沒有記錄）時只介紹最新的一版。
pub fn since(last: Option<&str>, current: &str, max: usize) -> Vec<&'static Release> {
    let newer = |r: &&Release| last.is_none_or(|l| crate::update::is_newer(r.version, l));
    let limit = if last.is_none() { 1 } else { max };
    up_to(current).filter(newer).take(limit).collect()
}

/// 更新內容視窗的內文：只有一版時一項一行（「• 」開頭）；好幾版時每版先一行版本號、版與版之間空一行。
/// 最多列 `max_items` 項，回傳內文與還有幾項沒列。
pub fn popup_text(releases: &[&Release], english: bool, max_items: usize) -> (String, usize) {
    let mut out = String::new();
    let mut shown = 0;
    let mut hidden = 0;
    let several = releases.len() > 1;
    for r in releases {
        let take = r.items.len().min(max_items.saturating_sub(shown));
        hidden += r.items.len() - take;
        if take == 0 {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        if several {
            out.push_str(r.version);
            out.push('\n');
        }
        let lines: Vec<String> = r.items[..take].iter().map(|(zh, en)| format!("• {}", if english { en } else { zh })).collect();
        out.push_str(&lines.join("\n"));
        shown += take;
    }
    (out, hidden)
}

/// 這次開啟要不要提示「已更新到 …」：
/// - 記著的版本比現在舊：更新過了。
/// - 沒有記著，但設定檔已經在：從還沒有這個記錄的版本（0.1.8 以前）更新上來。
/// - 全新安裝（還沒有設定檔）、同一版、退回舊版、版本看不懂：不提示。
pub fn should_show(last: Option<&str>, current: &str, had_settings: bool) -> bool {
    match last {
        Some(v) => crate::update::is_newer(current, v),
        None => had_settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_are_newest_first_and_complete() {
        for w in RELEASES.windows(2) {
            assert!(crate::update::is_newer(w[0].version, w[1].version), "{} 要在 {} 前面", w[0].version, w[1].version);
        }
        for r in RELEASES {
            assert!(!r.items.is_empty(), "{} 沒有內容", r.version);
            for (zh, en) in r.items {
                assert!(!zh.trim().is_empty() && !en.trim().is_empty(), "{} 有一項少了中文或英文", r.version);
            }
        }
    }

    #[test]
    fn what_to_introduce_after_an_update() {
        let versions = |v: Vec<&Release>| v.iter().map(|r| r.version).collect::<Vec<_>>();
        // 一般更新：只介紹這一版
        assert_eq!(versions(since(Some("0.2.0"), "0.2.1", 3)), ["0.2.1"]);
        // 跳過好幾版：最新的在前面，最多 max 版
        assert_eq!(versions(since(Some("0.1.7"), "0.2.1", 3)), ["0.2.1", "0.2.0", "0.1.8"]);
        assert_eq!(versions(since(Some("0.1.7"), "0.2.1", 2)), ["0.2.1", "0.2.0"]);
        // 還沒發佈的版本不介紹；同一版沒有東西
        assert!(!versions(since(Some("0.2.0"), "0.2.1", 3)).contains(&"0.2.2"));
        assert!(since(Some("0.2.1"), "0.2.1", 3).is_empty());
        // 不知道上次是哪一版：只介紹最新的一版
        assert_eq!(versions(since(None, "0.2.1", 3)), ["0.2.1"]);
        // 這一版沒寫新功能：什麼都不介紹（改在狀態列提示）
        assert!(since(Some("9.0.0"), "9.0.1", 3).is_empty());
        // 說明頁：不列還沒發佈的
        assert!(up_to("0.2.1").all(|r| r.version != "0.2.2"));
        assert_eq!(up_to("0.2.2").next().map(|r| r.version), Some("0.2.2"));
    }

    #[test]
    fn popup_text_in_the_interface_language() {
        let one = Release { version: "1.1.0", items: &[("甲", "Alpha"), ("乙", "Beta")] };
        let two = Release { version: "1.0.0", items: &[("丙", "Gamma"), ("丁", "Delta"), ("戊", "Epsilon")] };
        // 只有一版：不寫版本號（標題已經寫了）
        assert_eq!(popup_text(&[&one], false, 10), ("• 甲\n• 乙".to_string(), 0));
        assert_eq!(popup_text(&[&one], true, 10), ("• Alpha\n• Beta".to_string(), 0));
        // 好幾版：每版一行版本號，版與版之間空一行
        assert_eq!(popup_text(&[&one, &two], true, 10).0, "1.1.0\n• Alpha\n• Beta\n\n1.0.0\n• Gamma\n• Delta\n• Epsilon");
        // 超過上限：後面的不列，回報還有幾項
        assert_eq!(popup_text(&[&one, &two], false, 3), ("1.1.0\n• 甲\n• 乙\n\n1.0.0\n• 丙".to_string(), 2));
        assert_eq!(popup_text(&[&one, &two], false, 2), ("1.1.0\n• 甲\n• 乙".to_string(), 3));
    }

    #[test]
    fn shows_once_after_an_update() {
        assert!(should_show(Some("0.1.8"), "0.1.9", true));
        assert!(should_show(Some("0.1.9"), "0.2.0", true));
        // 同一版、退回舊版：不提示
        assert!(!should_show(Some("0.1.9"), "0.1.9", true));
        assert!(!should_show(Some("0.2.0"), "0.1.9", true));
        // 看不懂的版本：不提示
        assert!(!should_show(Some("dev"), "0.1.9", true));
    }

    #[test]
    fn unknown_previous_version() {
        // 設定檔已經在、卻沒有記著版本：從 0.1.8 以前更新上來
        assert!(should_show(None, "0.1.9", true));
        // 全新安裝：不提示
        assert!(!should_show(None, "0.1.9", false));
    }
}
