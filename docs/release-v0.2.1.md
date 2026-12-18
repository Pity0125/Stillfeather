# Stillfeather v0.2.1

## 新增功能
- 分頁可以拖到另一個 Stillfeather 視窗：把獨立視窗的分頁拖到主視窗的分頁列上就移回主視窗，放開的位置有一條線標示；主視窗的分頁也能拖到獨立視窗，獨立視窗之間也行。移過去的分頁保留上一頁／下一頁紀錄、選取的項目、排序、篩選與搜尋；獨立視窗移走最後一個分頁就關閉。
- 資料夾圖示顯示裡面的相片：超大、大、中圖示、並排、內容這些檢視裡，第一層有圖片或影片的資料夾會露出裡面的相片，和檔案總管一樣。相片都還在雲端（OneDrive「線上可用」）時不會為此下載；資料夾裡加了相片之後會重新取。
- 不重複開同一個資料夾：從 Win+E、桌面或其他程式開啟、「在新分頁開啟」、中鍵開新分頁、從獨立視窗拖回分頁時，那個資料夾已經開在某個分頁就直接切過去，不再多一個一樣的分頁。「新增分頁」（＋、Ctrl+T）與「複製分頁」照樣多開一個。
- 拖曳分頁時游標旁跟著一張小卡片，顯示拖著的是哪個分頁，以及放開會怎樣（在新視窗開啟、移到這個視窗、把視窗移到這裡）。
- 側欄的資料夾可以拖到清單或其他程式：在側欄裡拖曳仍是調整釘選，拖出側欄就改成一般的拖放，可以把資料夾（釘選的、子資料夾、磁碟）複製或移動到清單、檔案總管、桌面或其他程式，規則和從清單拖曳相同。

## 修正
- 設為預設檔案總管時，GitHub Desktop 的「在檔案總管中顯示」這類開資料夾的功能仍會開 Windows 檔案總管；現在也會用 Stillfeather 開。從舊版更新上來的會在啟動時自動補上。
- 結尾有反斜線又加了引號的路徑（例如其他程式傳來的 `"D:\"`）以前開不起來，現在會正確開啟。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Drag tabs between Stillfeather windows: drop a detached window's tab on the main window's tab bar to move it back, with a line marking where it lands; main-window tabs can go to a detached window, and detached windows can trade tabs too. A moved tab keeps its Back/Forward history, selection, sorting, filters and search, and a detached window closes when its last tab leaves.
- Folder icons show the photos inside: in Extra large, Large and Medium icons, Tiles and Content views, folders with pictures or videos at the top level show them peeking out of the folder icon, as in File Explorer. Photos that are still only in the cloud (OneDrive online-only) aren't downloaded for this, and the icon is refreshed when photos are added.
- No duplicate tabs for the same folder: opening a folder from Win+E, the desktop or another program, Open in new tab, middle-click, or dragging a tab back from a detached window switches to the tab that already has it open instead of adding another. New tab (+, Ctrl+T) and Duplicate tab still open one more.
- While you drag a tab, a small card next to the pointer shows which tab it is and what dropping it will do (open in a new window, move to this window, or move the window here).
- Drag sidebar folders to the list or other programs: dragging within the sidebar still rearranges pins, but once you leave the sidebar it becomes a normal drag, so you can copy or move folders (pinned ones, subfolders, drives) to the list, File Explorer, the desktop or another program, with the same rules as dragging from the list.

## Fixes
- With Stillfeather as the default file manager, commands like Show in Explorer in GitHub Desktop still opened Windows File Explorer; they now open Stillfeather. Installs updated from an older version pick this up automatically at startup.
- Quoted paths ending in a backslash (such as `"D:\"` passed by another program) failed to open; they now open correctly.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
