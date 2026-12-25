# Stillfeather v0.2.5

## 新增功能
- 快速預覽的按鍵可以改：「設定 › 快速鍵」多一個「快速預覽」，預設空白鍵（按住看一下、輕點留著，做法不變）。右鍵選單、預覽視窗下緣和說明裡寫的都跟著改。「空白鍵預覽」改名為「按鍵預覽」。
- 「上一層」多一個預設按法：快速連按兩下空白鍵（Alt+↑ 照舊）。第一下照常開預覽，第二下在系統的連按兩下時間內按到就關掉預覽、回上一層；第一下按住超過 0.3 秒、中間按了別的鍵或滑鼠、或第一下是拿來關掉開著的預覽時不算。改名框、路徑框、搜尋框和打字跳到項目時不會觸發。其他命令也可以在「設定 › 快速鍵」按兩次空白鍵設成「雙擊空白鍵」。
- 檔案清單上方那一排（篩選籤和動作按鈕、排序、檢視）下緣中間多一個小箭頭，按一下收起來、清單往上補滿，再按一次展開；下次開啟時照舊。收起來時用到的篩選仍寫在狀態列，可以在那裡清除。選檔視窗不收合。
- 側欄的「本機」前面多了箭頭：磁碟和手機掛在「本機」底下（跟檔案總管一樣縮排一層），按箭頭收起或展開，下次開啟時照舊；拖著檔案停在收起的「本機」上會展開。收合成圖示列的側欄照目前的狀態列出或不列出磁碟。側欄磁碟的剩餘空間超過 100 GB 時不寫小數（「剩 436 GB」），縮排後才放得下；側欄拉到很窄時磁碟列只寫「C:」。
- 「設定 › 檔案瀏覽」多了「側欄顯示磁碟容量」：關掉時側欄的磁碟只寫名稱，不畫用量條、不寫剩餘空間（「本機」頁和狀態列照舊）。
- 「設定 › 檔案瀏覽」多了「雙欄第二欄的位置」：打開雙欄時第二欄開在哪裡——沿用上次（預設，和以前一樣；第一次和左欄相同）、和左欄相同、起始資料夾、本機或指定的資料夾。按 Ctrl+\、雙欄按鈕或「複製到另一欄」打開雙欄時套用；第二欄原本在別的位置時換過去，按上一頁回得去。指定的資料夾不見了時和左欄相同。
- 設定多了「起始畫面」，像 Chrome 的起始畫面一樣三選一：開啟起始資料夾（使用者資料夾、本機或其他資料夾）、繼續上次的分頁（預設）、開啟指定的資料夾。指定的資料夾最多 20 個，開啟時各開一個分頁（第一個馬上讀取，其他切過去才讀），用「新增資料夾…」或「使用目前開啟的分頁」加入，每一列的「⋮」可以上移、下移、更換、移除。本機硬碟上已經不在的資料夾略過並在狀態列說明；用 Win+E 啟動也照這個設定開。原本「檔案瀏覽」裡的「還原上次的分頁」和「起始資料夾」併到這一頁，舊的設定照舊。
- 手機、相機等沒有磁碟代號的裝置（用 USB 接上、選「傳輸檔案」）出現在側欄「磁碟」和「本機」頁：可以瀏覽、複製貼上、拖放、改名、刪除、新增資料夾，做法和檔案總管相同。打開裡面的檔案會先複製到電腦；不支援搜尋子資料夾、預覽、縮圖、備註和釘選，手機上刪除的不進資源回收筒。
- 側欄「磁碟」下面多一個「網路」，內容和檔案總管的「網路」一樣：區域網路上的電腦和裝置（媒體裝置、路由器、印表機…），類型欄寫 Windows 回報的類別；展開側欄的「網路」列出電腦。電腦點兩下列出它分享的資料夾（需要帳號密碼時是 Windows 自己的登入視窗），其他裝置點兩下交給 Windows 開。電腦可以開在新分頁、釘選、複製路徑，右鍵有 Windows 的「內容」等項目；空白處和側欄右鍵有對應／中斷網路磁碟機與進階共用設定。路徑框輸入「網路」、在 `\\電腦名稱` 按往上一層也會到這裡。Windows 沒開「網路探索」時清單是空的（檔案總管的「網路」也是），畫面上有按鈕直接開「進階共用設定」。

## 改進
- 壓縮檔和資料夾分得出來：沒裝壓縮軟體的電腦上，Windows 給 .zip（Windows 11 內建支援的 .7z、.rar 也一樣）的圖示是「有拉鍊的資料夾」，沒有程式認得的格式是空白檔案；這兩種情況改用 Stillfeather 自己畫的圖示（霧玫瑰色紙張加拉鍊，和「壓縮檔」分類同色）。清單、各種大小的圖示檢視、快速預覽和拖曳時都一樣。Bandizip、7-Zip 等壓縮軟體自己的圖示和光碟映像的圖示照舊。

## 修正
- 側欄拉窄時，磁碟的剩餘空間不再蓋住圖示和名稱：名稱優先，整個名稱放得下才寫「剩 438.7 GB」，不夠寫短的「438.7 GB」，再窄就只留名稱和用量條；名稱要截短時保留代號「(C:)」。
- 在其他程式的開檔／存檔視窗（例如 LINE 上傳檔案）裡改的排序和檢視，下次打開還在（以前只在那一次有效，狀態列卻寫已經記住）。在那裡改的隱藏項目、欄寬、側欄寬度、釘選等也一樣記住，和主視窗共用。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- The quick preview key can be changed: Settings › Shortcuts has a new “Quick preview” entry, Space by default (hold to peek, tap to keep it open, as before). The right-click menu, the bottom of the preview window and Help all show the key you pick, and the “Space preview” setting is now called “Preview with a key”.
- “Up one level” gets a second default shortcut: press Space twice quickly (Alt+↑ still works). The first press opens the preview as usual; a second press within the system's double-click time closes it and goes up a level. It doesn't count if the first press is held longer than 0.3 seconds, another key or the mouse is used in between, or the first press closed a preview that was already open. It never fires in the rename box, path bar or search box, or while you're typing to jump to an item. Other commands can be set to “Space ×2” too, by pressing Space twice in Settings › Shortcuts.
- The row above the file list (filter tabs, action buttons, Sort and View) has a small arrow in the middle of its bottom edge: click it to tuck the row away and let the list fill the space, and click again to bring it back; it stays that way next time. While it's tucked away, a filter in use is still shown in the status bar, where you can clear it. This doesn't apply in file dialogs.
- This PC in the sidebar now has an arrow: drives and phones sit under This PC (indented one level, as in File Explorer), and the arrow collapses or expands them; it stays that way next time, and holding dragged files over a collapsed This PC expands it. The sidebar collapsed to icons shows the drives or not to match. Free space over 100 GB is shown without decimals (“436 GB free”) so it still fits after the indent, and in a very narrow sidebar drives only show “C:”.
- Settings › Browsing has a new “Show drive space in the sidebar”: turn it off to list sidebar drives by name only, without usage bars or free space (This PC and the status bar still show them).
- Settings › Browsing has a new “Second pane opens” option for where the second pane opens when you turn on dual pane: Where it was last (the default, as before; the same as the left pane the first time), Same as the left pane, Start folder, This PC, or a folder you choose. It applies when dual pane is opened with `Ctrl+\`, the dual pane button or “Copy to the other pane”; if the second pane was somewhere else it moves there, and Back takes it back. If the chosen folder is gone, it opens the same as the left pane.
- Settings has a new “On startup” page with three choices, like Chrome's: Open the start folder (User folder, This PC or another folder), Continue where you left off (the default), or Open specific folders. You can list up to 20 folders, each opening in its own tab (the first loads right away, the others when you switch to them); add them with “Add folder…” or “Use open tabs”, and use the “⋮” on each row to move it up or down, change it or remove it. Folders that no longer exist on local drives are skipped, with a note in the status bar, and starting with Win+E follows this setting too. Restoring last session's tabs and the start folder have moved here from Browsing, and your old settings carry over.
- Phones, cameras and other devices without a drive letter (connected with USB, with “File transfer” chosen) appear under Drives in the sidebar and on This PC: browse, copy and paste, drag and drop, rename, delete and make new folders, just like in File Explorer. Opening a file on one copies it to the PC first. Searching subfolders, previews, thumbnails, notes and pinning aren't supported there, and files deleted on a phone don't go to the Recycle Bin.
- A new “Network” under Drives in the sidebar shows the same as File Explorer's Network: the computers and devices on your local network (media devices, routers, printers…), with the category Windows reports in the Type column; expanding Network in the sidebar lists the computers. Double-click a computer to see the folders it shares (Windows' own sign-in window appears if it needs a user name and password); other devices are opened by Windows. Computers can be opened in a new tab, pinned and have their path copied, and their right-click menu has Windows' Properties and more; right-clicking empty space or the sidebar offers Map network drive, Disconnect network drive and Advanced sharing settings. Typing “網路” in the path bar, or going up from `\\computer`, also takes you here. If network discovery is off in Windows, the list is empty (as it is in File Explorer) and a button opens Advanced sharing settings for you.

## Improvements
- Archives and folders now look different: on a PC without an archive program, Windows gives .zip files (and .7z and .rar, which Windows 11 supports natively) a “folder with a zipper” icon, and formats no program recognizes get a blank page. In both cases Stillfeather now draws its own icon (a dusty-rose page with a zipper, the same color as the Archives category), in the list, at every icon size, in quick preview and while dragging. Icons from archive programs such as Bandizip and 7-Zip, and disc image icons, stay as they are.

## Fixes
- In a narrow sidebar, drive free space no longer covers the icon and name: the name comes first, “438.7 GB free” is shown only when the whole name fits, then the shorter “438.7 GB”, and narrower still only the name and usage bar; when the name has to be shortened, the letter “(C:)” is kept.
- Sorting and view changes made in another program's Open or Save dialog (uploading a file in LINE, for example) are still there next time (they used to last only that once, even though the status bar said they were remembered). Hidden items, column widths, sidebar width, pins and so on changed there are remembered too, and shared with the main window.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
