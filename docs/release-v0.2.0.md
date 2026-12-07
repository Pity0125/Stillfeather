# Stillfeather v0.2.0

## 新增功能
- 剪貼簿的圖片或文字直接貼成檔案：剪貼簿裡沒有檔案時，按 Ctrl+V（或「貼上」）把圖片存成「螢幕擷取畫面 2026-12-06 160212.png」，Win+Shift+S 截圖後就能直接貼進資料夾。一個網址存成網際網路捷徑，其他文字存成 .txt，存好直接進入改名。
- 側欄「常用位置」最前面多了「最近使用的檔案」：讀 Windows 自己的最近清單，任何程式開過的檔案都在裡面，由新到舊、最多 150 個。可以篩選、預覽、開啟所在的資料夾；已經刪掉或搬走的不列出。
- 檔案「正在使用中」時說出是哪個程式：刪除、搬移、重新命名時有檔案被其他程式開著，對話方塊會列出是哪些程式。可以勾選要結束的程式（像登出時一樣請程式自己關，不強制）、在程式裡關掉檔案後按「重試」、只有一個程式時「切換到」它；不只一個項目時也能「略過」被佔用的，其他照常處理。
- 桌面上刪除、搬移時遇到 Windows 的「檔案使用中」，Stillfeather 也會在上面列出是哪些程式開著那個檔案，選了什麼就替你按 Windows 對話方塊上對應的按鈕。可以在設定的「Windows 整合」關掉（預設開啟，要設為預設檔案總管）。
- 右鍵選單「移到新資料夾…」：在目前的資料夾建一個新資料夾，把選取的項目搬進去，接著直接進入改名。按一次 Ctrl+Z 全部搬回原處。
- 選取一個資料夾時，狀態列顯示它的大小與檔案數（例如「1.2 GB（3,456 個檔案）」），在背景算，含子資料夾與隱藏檔，雲端檔案不下載。網路上的資料夾不算。
- 側欄的磁碟顯示剩餘空間：每個磁碟下面一條細的用量條，右邊寫「剩 45 GB」，剩不到一成時變成紅色。清單沒有選取時，狀態列也寫目前磁碟的剩餘空間。
- 在側欄直接拖曳資料夾：拖到同一個標籤裡的其他位置就換順序，拖到別的標籤就移過去；展開出來的子資料夾、磁碟拖到標籤裡就釘選在那個位置。只改側欄的釘選，不會搬動真的資料夾。
- 更新後第一次開啟時，狀態列右邊顯示「已更新到 0.2.0 · 看看新功能」，點一下開說明的「新功能」，列出最近幾版加的功能。全新安裝不提示。
- 全新安裝第一次開啟時，狀態列上方有一張「三個小技巧」卡片：按住空白鍵預覽、Ctrl+E 輸入路徑或指令、中鍵在新分頁開啟。按 × 關掉就不再顯示。

## 改進
- 按「上一頁」「下一頁」回到剛才的資料夾時，原本選取的項目、焦點與捲動位置都還原（和檔案總管相同），不用再從頭往下找。
- 工具列按鈕依情況變灰：沒有選取時剪下、複製、刪除、重新命名等不能按；剪貼簿沒有可以貼的東西時貼上不能按。
- 「所在位置」欄只在搜尋結果出現；搜尋目前的資料夾時寫成從搜尋起點開始的位置，滑鼠停在格子上看完整路徑。
- 清單空著時直接在清單中間寫出原因：資料夾是空的、篩選後沒有項目（下面有「清除篩選」按鈕）、搜尋沒有結果或資料夾讀不到。
- 搜尋範圍集中到搜尋框裡的範圍按鈕（寫著目前的範圍，例如「含子資料夾 ▾」）：只搜這個資料夾、含子資料夾、整台電腦三選一。已經有結果時換範圍會重新搜尋。
- 設定裡改了馬上看得到：點選主題、深淺色、文字大小、自訂顏色等，主視窗立刻換成那個樣子；按「取消」就改回原本的樣子。語言還是要重新開啟才換。
- 使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive 預設釘選在「常用位置」，而且和一般的釘選一樣，可以拖曳排序、移到其他標籤、取消釘選。
- Stillfeather 已經開著時從檔案總管、桌面或其他程式開資料夾，視窗會直接跳到最前面（縮到最小時也會還原），不再只是工作列的圖示在閃。

## 修正
- 詳細資料檢視不再有貫穿清單的欄位直線（和欄位標題的分隔對不齊，淺色時最後一欄右邊還有一條藍線），分隔只留在欄位標題上，和檔案總管相同。
- 側欄的選取不再有奇怪的陰影：選取的膠囊改成平的，選取改變時不會再被切出一條硬邊。
- 插上隨身碟後，側欄有時不會出現新的磁碟。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Paste a picture or text from the clipboard as a file: when the clipboard has no files, Ctrl+V (or Paste) saves a picture as “Screenshot 2026-12-06 160212.png”, so after Win+Shift+S you can paste straight into a folder. A web address becomes an internet shortcut and other text a .txt, ready to rename.
- Recent files at the top of Favorites: Windows' own recent list, so it includes files any program opened, newest first, up to 150. You can filter, preview and open the containing folder; files that were deleted or moved aren't listed.
- When a file is in use, Stillfeather says which program has it open: if deleting, moving or renaming is blocked by another program, the dialog lists those programs. Tick the ones to close (they're asked to close themselves, as when you sign out, never forced), close the file yourself and choose Try again, or Switch to the program when there's only one; with several items you can also Skip the ones in use and carry on with the rest.
- When Windows shows its own “File in use” while deleting or moving on the desktop, Stillfeather lists which programs have the file open on top of it, and presses the matching button in Windows' dialog for you. You can turn this off under Windows integration in Settings (on by default; requires Stillfeather as the default file manager).
- Right-click › Move to new folder…: creates a new folder in the current folder, moves the selected items into it, and goes straight into renaming it. One Ctrl+Z moves everything back.
- Selecting a folder shows its size and file count in the status line (for example “1.2 GB (3,456 files)”), worked out in the background, including subfolders and hidden files, without downloading cloud files. Network folders aren't counted.
- Sidebar drives show free space: a thin usage bar under each drive with “45 GB free” beside it, turning red when less than a tenth is left. With nothing selected, the status line shows the current drive's free space too.
- Drag folders within the sidebar: drop a pinned folder elsewhere in the same section to reorder it, or on another section to move it there; drag an expanded subfolder or a drive into a section to pin it at that spot. Only the sidebar pins change; no real folders are moved.
- The first time you open Stillfeather after an update, the status line shows “Updated to 0.2.0 · See what's new”; click it to open What's new in Help, listing what recent versions added. Fresh installs don't show it.
- On a fresh install, a Three quick tips card above the status line shows holding Space to preview, Ctrl+E to type a path or command, and middle-click for a new tab. Close it with × and it won't come back.

## Improvements
- Back and Forward return to the items you had selected, the focus and where you had scrolled (as in File Explorer), so you don't have to find your place again.
- Toolbar buttons gray out when they can't be used: Cut, Copy, Delete, Rename and others with nothing selected, and Paste with nothing to paste.
- The Location column appears only in search results; when searching the current folder it shows the path from where the search started, and hovering shows the full path.
- An empty list says why right in the middle: the folder is empty, filters hide everything (with a Clear filters button below), the search found nothing, or the folder can't be read.
- Search scope now lives in the scope button in the search box (it shows the current scope, such as “Subfolders ▾”): this folder only, including subfolders, or the whole PC. Changing it re-runs a search that's already showing.
- Settings take effect as you click: themes, light and dark, text size, custom colors and more change the main window right away, and Cancel puts things back. Language still needs a restart.
- User, Desktop, Documents, Downloads, Pictures, Music, Videos and OneDrive are pinned to Favorites by default, as ordinary pins you can reorder, move to another section or unpin.
- Opening a folder from File Explorer, the desktop or another program brings an already-open Stillfeather to the front (restoring it if minimized), instead of just flashing its taskbar button.

## Fixes
- Details view no longer has column lines running down the list (they didn't line up with the header dividers, and light mode had a blue line right of the last column); dividers stay in the column header, as in File Explorer.
- No more odd shadow on the sidebar selection: the selected pill is now flat and no longer gets a hard edge when the selection changes.
- A newly inserted USB drive sometimes didn't appear in the sidebar.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
