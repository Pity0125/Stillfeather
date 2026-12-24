# Stillfeather v0.2.4

## 新增功能
- 清單多了「備註」欄：在檔案或資料夾上按右鍵「新增備註…」（已經有的是「編輯備註…」，清空就拿掉），寫一段自己看的說明，例如路徑只能用英文的檔案用中文寫它是什麼；選多個時寫同一則。詳細資料檢視寫在「備註」欄（點標題或「排序 › 更多選項 › 備註」依它排序），並排、內容檢視寫在名稱下面，狀態列和滑鼠停在被截斷的欄上也看得到。備註只記在 Stillfeather 自己的資料裡（`notes.json`），不改檔名和檔案內容；在 Stillfeather 裡改名、搬移、複製、刪除再復原時跟著走（用檔案總管等其他程式改的跟不上）。
- 設定 › 清單欄位：選詳細資料檢視要顯示哪些欄（大小、類型、修改日期、拍攝日期、尺寸、長度、備註、所在位置），名稱欄一定顯示。
- 剛新增的資料夾或檔案（「新增資料夾」按鈕、Ctrl+Shift+N、右鍵「新增資料夾」與「新增 ▸」），按 Ctrl+Z 直接刪掉：打好名稱按 Enter 後按一次就刪（和「移到新資料夾」一樣），改名框還沒打字時按也刪。只刪沒動過的（資料夾是空的、檔案沒改過），不確認、不進資源回收筒；動過的在狀態列說明原因。
- 把檔案拖到「資料夾的捷徑」上（清單與搜尋結果），放進它指向的資料夾；移動／複製、Ctrl／Shift／Alt、右鍵拖曳和 Ctrl+Z 都和拖到一般資料夾一樣。網路上的目標先在背景確認連得到。
- 「本機」頁：側欄「磁碟」最上面多一個「本機」，列出所有磁碟、各自的用量條與剩餘空間（剩不到一成時變紅）。點兩下或按 Enter 開啟、中鍵開在新分頁、右鍵是和側欄磁碟一樣的選單。在磁碟根目錄按往上一層、或在路徑框輸入「本機」「此電腦」「This PC」也會到這裡。分頁、上一頁／下一頁、還原分頁都照常。
- 設定 › 檔案瀏覽 的起始資料夾改成三個選項：使用者資料夾、本機、其他資料夾…。
- 側欄可以收合成只剩圖示：按側欄右緣中間的小箭頭或 Ctrl+B（可以在 設定 › 快速鍵 改）。收合後的圖示照原本的順序（最近使用的檔案、常用位置、磁碟、自訂標籤），磁碟與自己釘選的一般資料夾右下角標代號或名稱的第一個字，滑鼠停著看完整名稱與剩餘空間；點選、右鍵、中鍵、拖放照舊。視窗太矮放不下時不顯示捲軸，用滾輪捲。圖示大小在 設定 › 文字與語言 選（100%／125%／150%／175%，附預覽），收合狀態與大小下次開啟時照舊。
- 狀態列右下角的檢視按鈕：預設是大圖示、清單、詳細資料，目前的檢視會標示出來。要放哪幾個（最多 4 個）在 設定 › 檔案瀏覽 選，都不勾就不顯示。
- 「圖示樣式」（設定 › 主題與顏色）：側欄、收合側欄、分頁和「本機」頁的資料夾與磁碟圖示，可以用 Stillfeather 自己畫的簡約版（預設），或換成 Windows 的系統圖示（資源回收筒跟著空／滿變化，磁碟照類型分）。選了立刻在主視窗看到，按「取消」改回去。
- 「檢視 › 顯示 › 資料夾大小」（預設關閉）：詳細資料檢視的「大小」欄也寫資料夾裡所有檔案的總大小。清單照樣先出現，畫面上看得到的資料夾由上往下在背景算（雙欄兩邊都算），還在算的寫「計算中」；太大沒算完的寫「> 120 GB」，連結、網路位置、光碟和讀不到的寫「—」。大資料夾不會擋住小的；算好的會記住，檔案作業改到、按 F5、資料夾內容變了或離開超過 5 分鐘再進來才重算。雲端還沒下載的資料夾不會進去，不會觸發下載。

## 改進
- 清單、側欄、「本機」頁、說明、快速鍵清單和批次重新命名的捲軸改成沒有底的圓角細線：捲動時或滑鼠移到右緣時淡入、停下後淡出，可以按著拖；Windows 打開「一律顯示捲軸」時一直顯示。
- 圓形按鈕、膠囊、卡片、色點和分頁的圓角改成反鋸齒，邊緣不再有階梯狀的毛邊；圖示去掉紅藍色的雜邊，筆畫粗細不變（文字照舊用 ClearType）。版面大小不變。
- 不再需要另外安裝 Visual C++ 可轉散發套件：原本三個執行檔都要 `VCRUNTIME140.dll`，全新安裝的 Windows 可能打不開；現在併進程式裡。
- Windows 10（1809 以後）的相容性：路徑列的子資料夾選單和拖曳分頁的小卡片補上細框（Windows 11 照舊由系統畫圓角），安裝程式在 1809～1909 也用深色標題列。Windows 10 的標題列只能跟著系統的深淺色，不能和視窗內容同色。

## 修正
- 右鍵「新增 ▸」建立的資料夾和檔案現在會直接進入改名（以前的做法 Windows 沒有走到）；搜尋框或類型篩選中建立時，改名框不再馬上被收掉。
- 選取資料夾、狀態列還在計算大小時，改名、搬移或刪除它（或它裡面的資料夾）會被 Windows 拒絕（存取被拒）：現在先停下計算、等它放開資料夾再動手。
- 整個讀不到的資料夾（沒有權限）不再寫成「空的資料夾」：寫「無法讀取內容」，只有一部分讀不到時寫出有幾個資料夾讀不到。
- 在設定裡調整會即時預覽的項目時，設定視窗不再整個消失一下再淡回來（預覽用的淡化舊畫面原本連設定視窗一起蓋住；開著的快速預覽也一樣不再被蓋掉）。
- 來回拖曳側欄寬度時，磁碟的剩餘空間、用量條與反白的右半邊不再留下一道道殘影（以前只重畫多出來的那一小條）。
- 同一個資料夾的檢視或排序改到第三次左右時，不再誤跳「另一個視窗已更新設定」、之後都記不住（以前要重開程式才會好）。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Notes column: right-click a file or folder › Add note… (Edit note… once it has one; clear it to remove the note) and write a description for yourself, for example what a file is when its path has to stay in English; with several selected, they all get the same note. Details view shows it in the Notes column (click the header or use Sort › More options › Notes to sort by it), Tiles and Content views show it under the name, and you can also see it in the status bar or by hovering over a cut-off column. Notes are kept only in Stillfeather's own data (`notes.json`) and never change file names or contents; they follow items you rename, move, copy, delete and restore in Stillfeather (changes made in File Explorer or other programs can't be followed).
- Settings › List columns: choose which columns Details view shows (Size, Type, Date modified, Date taken, Dimensions, Length, Notes, Location); the Name column is always shown.
- Ctrl+Z deletes a folder or file you just created (with the New folder button, Ctrl+Shift+N, right-click › New folder or New ▸): press it once after typing the name and pressing Enter (just like after “Move to new folder”), or while the rename box is still untouched. Only untouched items are deleted (an empty folder, a file that hasn't changed), with no confirmation and without going to the Recycle Bin; otherwise the status bar says why.
- Drop files onto a folder shortcut (in the list and in search results) to put them in the folder it points to; move or copy, Ctrl/Shift/Alt, right-drag and Ctrl+Z work just like dropping onto a regular folder. Targets on the network are checked in the background first.
- “This PC” page: Drives in the sidebar now starts with “This PC”, which lists every drive with its usage bar and free space (red when less than a tenth is left). Double-click or press Enter to open a drive, middle-click to open it in a new tab, and right-click for the same menu as the drives in the sidebar. Going up from a drive's root, or typing “本機”, “此電腦” or “This PC” in the path bar, also takes you here. Tabs, Back/Forward and reopening closed tabs work as usual.
- The start folder in Settings › Browsing now has three choices: User folder, This PC, and Other folder….
- The sidebar can collapse to icons only: click the small arrow in the middle of its right edge or press Ctrl+B (you can change it in Settings › Shortcuts). The icons keep their usual order (Recent files, Favorites, Drives, your own labels); drives and the ordinary folders you pinned show their letter or the first character of their name in the bottom right corner, and hovering shows the full name and free space. Clicking, right-clicking, middle-clicking and drag-and-drop work as before. When the window is too short to fit them all, there's no scroll bar; scroll with the mouse wheel. Pick the icon size in Settings › Text & language (100%/125%/150%/175%, with a preview); whether it's collapsed and the size are kept for next time.
- View buttons in the bottom right corner of the status bar: Large icons, List and Details by default, with the current view marked. Choose which ones to show (up to 4) in Settings › Browsing, or untick them all to hide them.
- Icon style (Settings › Theme & colors): the folder and drive icons in the sidebar, the collapsed sidebar, tabs and the This PC page can be Stillfeather's own Minimal ones (the default) or Windows' system icons (the Recycle Bin shows whether it's empty or full, and drives follow their type). Your choice shows in the main window right away, and Cancel puts it back.
- “View › Show › Folder sizes” (off by default): the Size column in Details view also shows the total size of everything inside each folder. The list still appears right away; the folders you can see are sized in the background from top to bottom (on both sides in dual pane), showing “Sizing…” until they're done. Folders too big to finish show “> 120 GB”, and links, network locations, discs and folders that can't be read show “—”. Big folders don't hold up small ones, and results are remembered: a folder is only sized again after a file operation changes it, when you press F5, when its contents change, or when you come back after more than 5 minutes. Cloud folders that aren't downloaded yet are never opened, so nothing gets downloaded.

## Improvements
- Scroll bars in the list, sidebar, This PC page, Help, the shortcut list and Batch rename are now thin rounded lines with no track: they fade in when you scroll or move the mouse to the right edge, fade out when you stop, and can be dragged. With Windows' “Always show scrollbars” turned on they stay visible.
- Round buttons, pills, cards, color dots and tabs now have antialiased corners instead of jagged edges, and icons lose their red and blue fringes while keeping their stroke weight (text still uses ClearType). Sizes and layout are unchanged.
- The Visual C++ Redistributable is no longer needed: all three executables used to depend on `VCRUNTIME140.dll`, so they might not open on a freshly installed Windows; it's now built in.
- Windows 10 (1809 and later) compatibility: the path bar's subfolder menu and the drag card for tabs get a thin border (Windows 11 still draws rounded corners itself), and the installer uses a dark title bar on 1809–1909 too. On Windows 10 the title bar can only follow the system's light or dark mode, not the window's own colors.

## Fixes
- Folders and files made with right-click › New ▸ now go straight into renaming (Windows never reached the old way of doing it), and making one while the search box or a type filter is in use no longer closes the rename box right away.
- Renaming, moving or deleting a selected folder (or a folder inside it) while the status bar was still working out its size was refused by Windows (Access denied): the sizing now stops and lets go of the folder first.
- A folder that can't be read at all (no permission) no longer says “Empty folder”: it says “Couldn't read the contents”, and when only part of it can't be read, it says how many folders couldn't be read.
- Adjusting a setting that previews live no longer makes the Settings window vanish for a moment and fade back in (the faded snapshot of the old look used to cover the Settings window too; an open Quick Look is no longer covered either).
- Dragging the sidebar wider and narrower no longer leaves streaks across the right half of the drives' free space, usage bars and highlight (only the newly uncovered strip used to be redrawn).
- Changing the same folder's view or sort order for about the third time no longer wrongly says “Another window updated the settings” and then stops remembering it (it used to take a restart to fix).

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
