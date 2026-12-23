# Stillfeather v0.2.3

## 新增功能
- 介面多了简体中文：「設定 › 文字與語言」的「介面語言」多一個「简体中文」（改成下拉選單）；設成「跟隨系統」時，简体中文的 Windows 預設就用它。不只是逐字轉成简体字，用詞也照大陆的說法（文件夹、设置、搜索、剪贴板、撤销、标签页…），字型改用微軟雅黑；更新提醒、更新後的新功能視窗與說明頁也都是简体中文。另外新增 README.zh-CN.md，GitHub 首頁改成顯示英文的 README.md，繁體中文移到 README.zh-TW.md。
- 简体中文的 Windows 檔案總管跳出「文件正在使用」「文件夹正在使用」時，也會補充說明是哪個程式開著它。
- 「設定 › 文字與語言」新增「工具列圖示大小」與「右鍵選單大小」：都有 標準／大／更大／最大，下面有預覽，主視窗立刻換成選的大小，按「儲存」才保留。設定裡的文字大小、介面語言、預覽方式等也都改成同一種下拉選單。
- 選單重新畫過：右鍵選單與所有下拉選單都改成 Stillfeather 自己的樣子，跟著主題的顏色，打開時從按鈕或滑鼠的位置展開。已安裝程式加的項目（7-Zip、Git、傳送到、新增…）照常顯示與執行，重複插在最上面的項目不再出現；鍵盤操作照舊。
- 側欄「常用位置」多了「資源回收筒」：列出刪除的項目、原始位置與刪除日期，最新的在最上面，可以邊打邊篩選。右鍵或預覽視窗的「還原」放回原處（原本的資料夾不在了會一起建回來，不覆蓋同名項目）；也可以「永久刪除」選的項目或「清空回收筒」，兩者都先確認、預設停在「取消」。其他程式刪除、還原或清空時清單會自己更新。
- 快速前往（Ctrl+P）：打幾個字就跳到最近去過或釘選的資料夾；Enter 前往、Ctrl+Enter 開在新分頁、Shift+Enter 開啟上一層並選取它。
- 路徑框自動完成：打路徑時列出符合的子資料夾，↑↓ 選、Tab 補上；`~` 代表使用者資料夾（例如 `~\Documents`）。
- 搜尋框邊打邊篩選目前的清單（資料夾、最近使用的檔案、資源回收筒），按 Enter 才照搜尋範圍去找；`ext:`、`size:`、`dm:`、`-` 排除等寫法一樣能用。
- 右鍵拖曳放開後出現選單：「複製到這裡」「移動到這裡」「建立捷徑到這裡」，以及 7-Zip、WinRAR、Bandizip 等壓縮程式的「解壓縮到這裡」。也可以放回原本的資料夾，例如把壓縮檔按著右鍵拖到同一個資料夾的空白處解壓縮。
- 上一頁、下一頁按鈕按右鍵，列出去過的資料夾（最多 15 個），點了直接跳過去。
- 「設定 › 側欄圖示」可以只拿掉「Stillfeather」字樣、留下圖示；圖示或換上的圖片可以縮放（50%～300%）、用箭頭微調位置，「重設大小與位置」改回原本的樣子。拿掉字樣時，換上的圖片可以用整個標頭的寬度。
- 側欄與狀態列的磁碟剩餘空間即時更新（Stillfeather 在最前面時每 3 秒），按 F5 或切回視窗也馬上更新。
- 「設定 › 檔案瀏覽」可以自訂起始資料夾：開啟 Stillfeather 與按 Win+E 時顯示。
- 每個資料夾記住自己的排序（「下載」預設最新的在最上面）；主視窗的大小、位置與是否最大化也會記住。

## 改進
- 貼上後選取剛貼上的項目，並捲到看得到的位置。
- 名稱欄可以拉寬並記住；「檢視 › 名稱欄回到自動寬度」改回原本的寬度。
- 側欄的反白跟著目前的資料夾。
- 磁碟顯示名稱，例如「Windows (C:)」「本機磁碟 (D:)」「USB 磁碟機 (E:)」，和檔案總管相同。
- 剪下的項目和隱藏的檔案畫得淡一些。
- 指向資料夾的捷徑在原分頁打開（中鍵在新分頁），不再跳到 Windows 檔案總管。
- 改名時按 Tab 接著改下一個、Shift+Tab 改上一個；名稱不能用時打好的字會留在框裡。
- 輕點一下空白鍵，放大的預覽會留著，再按一次空白鍵或 Esc 關閉；按住放開照舊關閉。
- 複製、搬移還沒完成時再按貼上、刪除或新增資料夾，狀態列會說明上一個作業還在進行。

## 修正
- 啟動就閃退：exe 所在的資料夾裡有某些中文檔名（例如放在「下載」執行、旁邊有「2026報告_最終版本確認.docx」）時，程式一開就結束。
- 右鍵拖曳放開後沒有出現選單，直接照左鍵拖放的方式搬移或複製了檔案。
- 移動時選「兩個都保留」或合併同名資料夾後按 Ctrl+Z，會把目的地原本的檔案一起搬走；現在這些項目不列入復原。剪下貼上選「兩個都保留」後，原本就在那裡的同名檔案也不再被一起選取。
- 副檔名沒顯示時改名，把名稱清空按 Enter 會把 `report.docx` 改成只剩 `.docx`；現在會說明原因。
- 一次移動、複製、刪除幾千個項目時，開始前要等很久（1 萬個約 30 秒），現在馬上開始；批次重新命名幾千個項目、大量檢查「檔案使用中」時也不再讓視窗停住。
- 貼上網址存成捷徑時，網址開頭是 `con.`、`nul.` 這類 Windows 裝置名稱就存不出檔案。
- 挑側欄圖示的圖片時，選圖視窗的檔案類型欄只剩一個圖示、沒有文字。
- 開啟檔案視窗元件（picker-dll）的單元測試在加入简体中文後編譯不過（只影響測試，不影響程式）。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Simplified Chinese interface: Language in Settings › Text & language gains 简体中文 (and is now a drop-down); with Follow system, Simplified Chinese Windows uses it by default. It's not just converted character by character: it uses mainland wording (文件夹, 设置, 搜索, 剪贴板, 撤销, 标签页…) and the Microsoft YaHei font, and update reminders, the What's new window and Help are in Simplified Chinese too. There's also a new README.zh-CN.md; GitHub's front page now shows the English README.md, and Traditional Chinese moved to README.zh-TW.md.
- When File Explorer on Simplified Chinese Windows shows its “file in use” or “folder in use” dialog, Stillfeather now adds which program has it open too.
- Toolbar icon size and Right-click menu size in Settings › Text & language: Standard, Large, Larger and Largest, with a preview; the main window changes right away, and Save keeps it. Text size, Language, preview mode and the other choices in Settings now use the same drop-down.
- Redrawn menus: right-click menus and every drop-down menu now match Stillfeather's look and your theme's colors, unfolding from the button or pointer. Items added by installed programs (7-Zip, Git, Send to, New…) still appear and work, duplicates some programs insert at the top are left out, and the keyboard works as before.
- Recycle Bin in Favorites in the sidebar: deleted items with their original location and deletion date, newest first, with filter-as-you-type. Restore (right-click or the preview window) puts items back, recreating missing folders and never overwriting items with the same name; Delete permanently removes the selected items and Empty bin clears it, both after a confirmation with Cancel focused. The list updates when other programs delete, restore or empty.
- Quick jump (Ctrl+P): type a few letters to jump to a recent or pinned folder; Enter goes there, Ctrl+Enter opens a new tab, and Shift+Enter opens the parent with the folder selected.
- Path bar completion: matching subfolders are listed as you type a path; ↑↓ picks one and Tab fills it in. `~` is your user folder (for example `~\Documents`).
- The search box filters the current list as you type (folders, Recent files, Recycle Bin); Enter searches with the chosen scope. `ext:`, `size:`, `dm:`, `-` exclusions and the rest work here too.
- Right-drag and let go for a menu: Copy here, Move here, Create shortcuts here, and the Extract here commands of 7-Zip, WinRAR, Bandizip and others. You can even drop in the same folder, for example right-drag an archive onto its folder's empty space to extract it.
- Right-click Back or Forward to list the folders you've been to (up to 15) and jump straight to one.
- Settings › Sidebar logo can hide just the “Stillfeather” name, scale the logo or your picture (50%–300%), nudge it with arrows, and Reset size & position. With the name hidden, your picture can use the header's full width.
- Free space on drives in the sidebar and status line updates live (every 3 seconds while Stillfeather is in front), and right away on F5 or when you switch back.
- Choose a Start folder in Settings › Browsing, shown when Stillfeather opens and on Win+E.
- Each folder remembers its sort order (Downloads defaults to newest first), and the main window remembers its size, position and whether it's maximized.

## Improvements
- Pasted items are selected and scrolled into view.
- The Name column can be widened and remembers its width; View › Reset name column width goes back to automatic.
- The sidebar highlight follows the current folder.
- Drives show their names, such as “Windows (C:)”, “Local Disk (D:)” or “USB Drive (E:)”, as in File Explorer.
- Cut items and hidden files are drawn fainter.
- Shortcuts to folders open in the current tab (middle-click for a new one) instead of in Windows File Explorer.
- While renaming, Tab moves on to the next item and Shift+Tab to the previous one; if a name can't be used, what you typed stays in the box.
- Tap Space to keep the enlarged preview open until you press Space or Esc again; holding and releasing closes it as before.
- Pasting, deleting or making a new folder while a copy or move is still running now says that another file operation is still running.

## Fixes
- Crash at startup when the folder holding the exe had certain Chinese file names (for example running it from Downloads next to “2026報告_最終版本確認.docx”).
- Right-dragging didn't show a menu and moved or copied as a left-drag would.
- Ctrl+Z after a move with “Keep both” or after merging folders with the same name could carry off items that were already at the destination; those moves are no longer undone. After cut-and-paste with “Keep both”, the existing file with the same name is no longer selected too.
- With extensions hidden, clearing a name and pressing Enter renamed `report.docx` to just `.docx`; it now explains why the name can't be used.
- Moving, copying or deleting thousands of items made you wait before starting (about 30 seconds for 10,000); it now starts right away, and batch-renaming thousands of items or checking many items for “in use” no longer freezes the window.
- Pasting a web address starting with a Windows device name such as `con.` or `nul.` as a shortcut produced no file.
- The file type box in the picture picker for the sidebar logo showed only an icon and no text.
- The picker-dll unit tests didn't compile after Simplified Chinese was added (tests only; the program wasn't affected).

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
