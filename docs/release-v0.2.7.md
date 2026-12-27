# Stillfeather v0.2.7

## 新增功能
- 右鍵「用裡面的檔名命名」（選的都是資料夾時）：選一個直接進入改名、名稱先填好（按 Enter 或點別的地方就改好，按 Esc 不改）；選多個先看對照表（原本的名稱、新名稱、裡面的檔案），新名稱可以改，按一次 Ctrl+Z 全部改回來。只看名稱、不打開檔案，雲端檔案不會下載；繁體和簡體的檔名都認得。精簡右鍵選單裡預設不顯示，在「設定 › 右鍵選單」勾選。
- 「移到新資料夾」會依要搬的檔名取名字（「春日咖啡_菜單.ai」和「春日咖啡_報價.xlsx」→「春日咖啡」），名稱全選，按 Enter 完成或直接打字換掉；算不出來照舊叫「新增資料夾」。
- 檔案和資料夾可以標狀態：右鍵「狀態」選進行中、等待中、未開始或完成，「到期日…」另外設日期（沒標過的一起標成進行中），「清除狀態」兩個都拿掉；可以一次選多個。狀態存在 Stillfeather 自己的資料裡（status.json），不改檔名和內容。
  - 清單裡有標過的項目時，詳細資料檢視才多出「狀態」「到期」兩欄（「設定 › 清單欄位」可以關）；到期寫日期、「今天」「明天」或紅字「逾期 N 天」（完成的不算逾期）。並排、內容檢視寫在名稱下面，狀態列和預覽窗格（可以關）也看得到。沒標過的資料夾和以前一樣。
  - 可以依狀態、到期日排序（沒有的永遠排最後）；清單上方多一個「狀態」篩選籤：未完成、逾期或任一種狀態。
  - 在 Stillfeather 裡改名、批次改名、搬移、拖放、移到新資料夾、刪除再復原、Ctrl+Z 時狀態跟著走；複製出來的沒有狀態，永久刪除時一起刪掉。本機 NTFS／ReFS 磁碟上，在其他程式裡改名或搬到同一顆磁碟的別處，下次打開也找得回來（用檔案識別碼，不需要系統管理員權限）。
  - 匯出、匯入設定檔包含狀態（同一個路徑用匯入的，其他保留）。精簡右鍵選單裡「狀態」預設不顯示，在「設定 › 右鍵選單」勾選。

## 改進
- 在 Stillfeather 裡改資料夾名稱後，側欄的釘選、自訂標籤和記住的檢視方式跟著換新路徑，Ctrl+Z 時換回來。
- 批次重新命名上千個項目、整批往後編號而其中一個名稱被佔住時，預覽清單不再停住好幾秒。
- 預覽窗格接上 Windows 內建的預覽元件（和檔案總管用的同一套）：裝有元件的 PDF、Word、Excel、PowerPoint、RTF 等照原本版面顯示、整份可以翻，表格和排版不再跑掉；沒有元件或元件出錯時，用原本的簡易預覽。元件在另一個程序裡執行，載入時窗格顯示「正在載入預覽…」，不擋住操作。
- 預覽不再有 64 MB 的上限（圖片的上限從 256 MiB 提高到 1 GiB）；Office 簡易預覽只讀用到的部分。
- 預覽窗格的圖片先顯示系統的快取縮圖，切換更快。
- 預覽可以縮放：Ctrl＋滾輪（Ctrl＋Alt＋滾輪也行），放大後拖曳移動、點兩下回原本大小；文字和表格可以 Shift＋滾輪左右捲。窗格和放大的快速預覽都支援。
- CSV、TSV 以表格顯示。
- 從網路下載的檔案和檔案總管一樣，預設只做簡易預覽；「設定 › 預覽視窗」可以開啟「網路下載的檔案也用完整預覽」。
- 中鍵點資料夾（清單、側欄、路徑列、「本機」頁）直接在新分頁開啟並切過去；按住 Shift 才在背景開。
- 圖示上顯示和檔案總管一樣的標記（加密軟體、OneDrive 等加的小圖示），Windows 加密（EFS）的檔案右上角畫鎖頭；「設定 › 檔案瀏覽」可以關閉。

## 修正
- 中圖示、大圖示、超大圖示、並排與內容檢視裡的捷徑沒有左下角的箭頭（詳細清單有）：現在都有。
- 批次重新命名後兩個名稱互換、或整批往後編號時，Ctrl+Z 只改回一部分：現在全部改回來。
- 改名或復原改名後，另一欄、其他分頁的搜尋結果還顯示舊名稱：現在跟著更新。
- 在搜尋結果裡改了資料夾名稱後，裡面找到的項目仍指到舊位置、打不開：現在跟著換。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Right-click › Name from files inside (when only folders are selected): with one folder you go straight into renaming with the name filled in (Enter or clicking elsewhere applies it, Esc cancels); with several you first see a table (Current name, New name, Files inside) where you can edit the new names, and one Ctrl+Z puts them all back. Only names are looked at and no files are opened, so cloud files aren't downloaded, and both Traditional and Simplified Chinese file names are recognized. It's hidden in the shorter right-click menu by default; tick it in Settings › Right-click menu.
- Move to new folder names the folder after the files being moved (“春日咖啡_菜單.ai” and “春日咖啡_報價.xlsx” → “春日咖啡”), with the name selected so you can press Enter or just type over it; if no name can be worked out, it's still called New folder.
- Files and folders can have a status: right-click › Status and pick In progress, Waiting, Not started or Done, set a date with Due date… (items without a status become In progress), and Clear status removes both; you can do several at once. Statuses are kept in Stillfeather's own data (status.json) and never change file names or contents.
  - When the list has items with a status, Details view gets Status and Due columns (you can turn them off in Settings › List columns); Due shows a date, Today, Tomorrow or a red “N days overdue” (Done items are never overdue). Tiles and Content views show it under the name, and the status bar and preview pane (which can be turned off) show it too. Folders with nothing marked look the same as before.
  - Sort by status or due date (items without one always go last), and a new Status filter tab above the list shows items that are not done, overdue or have any status.
  - Statuses follow items you rename, batch rename, move, drag and drop, move to a new folder, delete and restore, or undo with Ctrl+Z in Stillfeather; copies don't get one, and deleting permanently removes it. On local NTFS/ReFS drives, items renamed in other programs or moved elsewhere on the same drive are found again next time (by file ID, without administrator rights).
  - Exported and imported settings include statuses (imported ones win for the same path, the rest are kept). Status is hidden in the shorter right-click menu by default; tick it in Settings › Right-click menu.

## Improvements
- After renaming a folder in Stillfeather, sidebar pins, your own sections and remembered views follow it to the new path, and Ctrl+Z switches them back.
- Batch renaming thousands of items with numbering shifted along, when one of the names was taken, no longer freezes the preview list for several seconds.
- The preview pane now uses Windows' built-in previewers (the same ones File Explorer uses): PDF, Word, Excel, PowerPoint, RTF and other files with a previewer installed keep their original layout and can be scrolled through in full, without tables and formatting falling apart; without a previewer, or if it fails, the simple preview is used as before. Previewers run in a separate process, and the pane shows “Loading preview…” while one loads, without blocking you.
- Previews no longer have a 64 MB limit (the limit for pictures goes from 256 MiB to 1 GiB), and the simple Office preview reads only the parts it needs.
- Pictures in the preview pane show the system's cached thumbnail first, so switching between them is faster.
- Previews can zoom: Ctrl+wheel (Ctrl+Alt+wheel works too), drag to move around once zoomed in, and double-click to go back to the original size; text and tables scroll sideways with Shift+wheel. This works in the pane and in enlarged quick preview.
- CSV and TSV files are shown as tables.
- Files downloaded from the internet get only the simple preview by default, as in File Explorer; turn on “Full preview for downloaded files” in Settings › Preview to change that.
- Middle-clicking a folder (in the list, sidebar, path bar or This PC) opens it in a new tab and switches to it; hold Shift to open it in the background.
- Icons show the same overlays as File Explorer (the small icons added by encryption tools, OneDrive and others), and files encrypted by Windows (EFS) get a lock in the top right corner; you can turn this off in Settings › Browsing.

## Fixes
- Shortcuts had no arrow in the bottom left corner in Medium, Large and Extra large icons, Tiles and Content views (Details had one): now they all do.
- After a batch rename that swapped two names or shifted numbering along, Ctrl+Z put back only some of them: it now undoes all of them.
- After renaming or undoing a rename, search results in the other pane or in other tabs still showed the old name: they now update.
- After renaming a folder in search results, items found inside it still pointed to the old location and wouldn't open: they now follow it.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
