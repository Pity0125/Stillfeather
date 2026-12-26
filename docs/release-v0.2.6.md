# Stillfeather v0.2.6

## 新增功能
- 精簡右鍵選單（預設不開）：「設定 › 右鍵選單」打開後，右鍵只顯示勾選的項目，像 Windows 11 的簡化選單；最下面的「顯示其他選項」在原地打開完整選單，按住 Shift 按右鍵直接開完整的。Stillfeather 自己的命令常用的先勾好；其他程式加的項目（壓縮軟體、Git、網盤…）也列在清單裡可以勾，壓縮、解壓縮、開啟檔案、新增預設顯示。空白處的精簡選單有「檢視」「排序方式」子選單。清單、資料夾空白處和側欄的資料夾都套用；資源回收筒、網路的選單照舊。
- 匯出、匯入設定（換電腦用）：「設定 › 匯入與匯出」把設定、側欄釘選與標籤、各資料夾的檢視方式、備註、側欄圖片存成一個檔案。桌面、文件、下載等位置匯入時自動換成那台電腦的；匯入前先詢問，原本的設定另存為 before-import.json，備註和資料夾檢視是併進去。「Windows 整合」的選項不帶過去。
- 從檔案總管搬過來：同一頁的「複製檔案總管的釘選資料夾」把檔案總管側欄釘選的資料夾加進「常用位置」，已經有的略過（只讀取，不改檔案總管）。
- 側欄把一個釘選拖到另一個釘選的正中間（出現框線和「＋組成標籤」），放開取名後兩個組成一個新標籤，不用先右鍵新增標籤。
- 預覽窗格：像檔案總管一樣，清單右邊固定顯示選取項目的內容和資訊，雙欄時跟著作用中那一欄。用右上角的「預覽窗格」按鈕、Alt+P（「設定 › 快速鍵」可以改）或「檢視 › 顯示」開關，拖左邊的分隔線調整寬度，下次開啟照舊。圖片、影片、PDF、Office 文件、文字與程式碼直接看內容（滾輪捲動）；選多個顯示個數和大小，「本機」頁顯示磁碟容量。要顯示哪些（檔案內容預覽、類型、大小、修改日期、建立日期、尺寸、長度、拍攝日期、位置、備註）在「設定 › 預覽」勾選。雲端還沒下載的檔案不讀內容、不觸發下載。視窗太窄時先收起，拉寬就回來；選檔視窗沒有窗格。

## 改進
- 右鍵選單馬上出現：拿掉右鍵選單和它子選單的展開動畫（工具列按鈕的下拉選單照舊）。
- 按右鍵不再讓整個視窗「沒有回應」：壓縮軟體、網盤、Git 等程式加進選單的項目改在背景向它們要、在背景執行。超過約半秒還沒回來時，選單先出現，那些項目收在「其他程式的項目」子選單裡，好了自己出現；它們的命令執行時可以照常操作，這時關閉 Stillfeather 會先詢問。

## 修正
- 依名稱排序改用 Windows 的地區排序，和檔案總管一樣：中文照筆畫（簡中系統照拼音）、不分大小寫、數字照大小（2 在 10 前面）。以前中文照字元編碼排，看起來沒有順序。
- 其他程式的開檔／存檔視窗裡看不到桌面上的部分檔案和資料夾：「桌面」現在和 Windows 一樣併入「公用桌面」（安裝程式放捷徑的地方）；有檔案類型篩選或選資料夾時，捷徑依它指向的目標判斷、不再被藏起來，選捷徑得到它指向的檔案，指向資料夾的捷徑點兩下進去。
- 選多個項目後按「內容」（Alt+Enter）只開第一個，勾「隱藏」等於沒作用在其他項目上：現在開全部項目的內容視窗，勾選套用到每一個，清單跟著更新。
- Windows 10：右鍵選單的列距縮小到接近系統原本的選單，整個選單在螢幕上放得下；更矮的螢幕再縮一點才用捲動。
- 拖曳側欄或雙欄分隔線時畫面撕裂、晃動（果凍感）：改成每一步整個視窗一起重畫。
- Windows 10（及 11）：新分頁可以固定開「本機」——「設定 › 起始畫面」多了「新分頁開啟」：目前的資料夾（預設，照舊）、本機、起始資料夾。
- 開了「隱藏的項目」時比檔案總管多列出很多系統檔：受保護的系統檔（pagefile.sys、hiberfil.sys、System Volume Information 等，同時是隱藏和系統屬性）現在和檔案總管一樣不列出。在檔案總管的資料夾選項取消「隱藏保護的作業系統檔案」後，按 F5 就一起顯示。清單、側欄、路徑列選單和搜尋都照這個規則。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- A shorter right-click menu (off by default): turn it on in Settings › Right-click menu and right-clicking shows only the items you tick, like Windows 11's simplified menu. “Show more options” at the bottom opens the full menu in place, and Shift+right-click opens the full one straight away. Stillfeather's own common commands are ticked for you; items added by other programs (archive tools, Git, cloud drives…) are listed too, with compress, extract, open and new shown by default. The shorter menu for empty space has View and Sort by submenus. It applies to the list, empty space in folders and folders in the sidebar; the Recycle Bin and Network menus stay as they are.
- Export and import settings (for moving to another PC): Settings › Import & export saves your settings, sidebar pins and sections, each folder's view, notes and sidebar pictures to one file. Locations such as Desktop, Documents and Downloads are switched to that PC's own when imported; you're asked before importing, your current settings are saved as before-import.json, and notes and folder views are merged in. Windows integration options aren't carried over.
- Coming from File Explorer: “Copy File Explorer's pins” on the same page adds the folders pinned in File Explorer's sidebar to Favorites, skipping the ones already there (it only reads them and doesn't change File Explorer).
- Drag a pin onto the middle of another pin in the sidebar (a frame and “+ New section” appear), drop it and give it a name, and both are put in a new section, without right-clicking to make one first.
- Preview pane: like File Explorer, the right of the list always shows the contents and details of the selected item, following the active side in dual pane. Turn it on and off with the Preview pane button at the top right, Alt+P (you can change it in Settings › Shortcuts) or View › Show, and drag the divider on its left to resize it; it stays that way next time. Pictures, videos, PDFs, Office documents, text and code show their contents (scroll with the mouse wheel); with several selected it shows how many and their size, and on This PC it shows drive space. Choose what it shows (file content, type, size, date modified, date created, dimensions, length, date taken, location, notes) in Settings › Preview. Cloud files that aren't downloaded yet aren't read, so nothing gets downloaded. When the window is too narrow it tucks away, and comes back when you widen the window; file dialogs don't have it.

## Improvements
- The right-click menu appears right away: the opening animation of the right-click menu and its submenus is gone (the drop-down menus of toolbar buttons are unchanged).
- Right-clicking no longer makes the whole window stop responding: items that archive tools, cloud drives, Git and other programs add to the menu are now fetched and run in the background. If they haven't answered after about half a second, the menu appears first, with those items in a “From other apps” submenu that fills in once they're ready. You can keep working while their commands run, and closing Stillfeather then asks first.

## Fixes
- Sorting by name now uses Windows' locale sorting, the same as File Explorer: Chinese by stroke count (by pinyin on Simplified Chinese systems), ignoring case, and numbers by value (2 before 10). Chinese used to be sorted by character code, which looked random.
- Some files and folders on the desktop were missing in other programs' Open and Save dialogs: Desktop now includes the Public Desktop (where installers put shortcuts), as it does in Windows. With a file type filter or when choosing a folder, shortcuts are judged by what they point to instead of being hidden, choosing a shortcut gives you the file it points to, and double-clicking a shortcut to a folder goes into it.
- Properties (Alt+Enter) with several items selected opened only the first, and ticking Hidden didn't apply to the others: it now opens properties for all of them, applies what you tick to each one, and the list updates.
- Windows 10: the right-click menu's rows are tighter, close to the system's own menus, so the whole menu fits on screen; on even shorter screens they shrink a little more before the menu scrolls.
- Dragging the sidebar or the dual pane divider made the window tear and wobble (a jelly effect): the whole window is now redrawn together at every step.
- Windows 10 (and 11): new tabs can always open This PC. Settings › On startup has a new “New tabs open” option: Current folder (the default, as before), This PC, or Start folder.
- With Hidden items on, many more system files were listed than in File Explorer: protected system files (pagefile.sys, hiberfil.sys, System Volume Information and so on, which are both hidden and system) are now left out, as in File Explorer. If you untick “Hide protected operating system files” in File Explorer's folder options, press F5 to show them as well. The list, sidebar, path bar menus and search all follow this.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
