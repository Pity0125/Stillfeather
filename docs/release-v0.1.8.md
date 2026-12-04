# Stillfeather v0.1.8

## 新增功能
- 圖片、影片的屬性欄：相片資料夾（圖片與影片佔一半以上）的詳細資料多出「拍攝日期」「尺寸」，有影片或音樂時還有「長度」。手機或相機匯入的相片，修改日期常常是複製進來的時間，依拍攝日期排序才找得到：選「排序 › 拍攝日期」或按欄位標題，其他資料夾在「排序 › 更多選項」。資料和檔案總管的同名欄位相同，在背景慢慢補上，讀過的會記住。
- 搜尋可以依拍攝日期找相片、影片：`taken:2024-07`、`taken:thisyear`、`taken:2024-07..2024-08`（寫法同 `dm:`，也可以寫 `datetaken:`），結果直接帶著拍攝日期。
- 批次重新命名：選多個檔案按 F2（或右鍵「批次重新命名…」），可以尋找取代，也可以在名稱前面或後面加上編號；「尋找」留空時整個名稱換成「取代為」的文字，例如「旅行_01.jpg」「旅行_02.jpg」。下面即時列出改名前後的對照，有問題的名稱以橘色標出、不會改名。按一次 Ctrl+Z 就全部改回來。
- 側欄左上角的圖示可以換成自己的圖片，或連名稱一起不顯示（設定新增「側欄圖示」分類）。按「換成圖片…」挑一張 PNG、JPG、BMP、GIF、ICO 等圖片，「用原本的圖示」改回羽毛；不顯示時資料夾樹往上補滿，說明按鈕改放在右上角。
- 路徑列按 Shift+Enter 只開啟所在的資料夾並選取那個項目，不執行；Enter 照舊像 Win+R 一樣執行。

## 改進
- 「自訂顏色」的「選色…」換成 Stillfeather 自己的選色視窗，外觀和其他對話方塊一致。色盤大很多、每個像素都是不同的顏色，旁邊是色相條；方向鍵與滑鼠滾輪可以微調。右邊有新舊顏色對照、文字的對比，以及色碼、R G B、H S V 欄位；下面是各主題調好的顏色與這次選過的顏色。
- 拖出去的獨立視窗裡的分頁，重開後也會還原：下次開啟時併進主視窗左欄，當成額外的分頁（切過去才讀取）。還有其他視窗開著時關掉獨立視窗，就當作不要那些分頁了，不會記。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Photo and video columns: in photo folders (where pictures and videos make up more than half the items), Details view adds Date taken and Dimensions, plus Length when there's video or music. Photos imported from a phone or camera often have the copy time as their modified date, so sorting by date taken is how you find them: choose Sort › Date taken or click the column header; in other folders it's under Sort › More options. The values match File Explorer's columns of the same name, fill in gradually in the background, and are remembered once read.
- Search photos and videos by date taken: `taken:2024-07`, `taken:thisyear`, `taken:2024-07..2024-08` (written like `dm:`; `datetaken:` works too), and results show the date taken.
- Batch rename: select several files and press F2 (or right-click and choose Rename all…) to find and replace, or to add a number before or after the name; leave Find empty to replace the whole name with the Replace with text, for example “Trip_01.jpg”, “Trip_02.jpg”. A live list shows each name before and after, and problem names are marked in orange and skipped. One Ctrl+Z puts everything back.
- Replace the sidebar logo with your own picture, or hide it together with the name (in the new Settings › Sidebar logo). Choose Use a picture… to pick a PNG, JPG, BMP, GIF, ICO or similar image, or Use the original logo to bring back the feather; when hidden, the folder tree moves up into the space and the Help button moves to the top right.
- Shift+Enter in the path bar just opens the containing folder and selects the item instead of running it; Enter still runs things like Win+R.

## Improvements
- Pick… under Custom colors now opens Stillfeather's own color picker, matching its other dialogs. The palette is much larger, with a distinct color at every pixel, next to a hue bar; arrow keys and the mouse wheel fine-tune it. On the right are the new and old colors side by side, a text contrast check, and hex, R G B and H S V fields; below are each theme's tuned colors and the ones you've picked this time.
- Tabs in detached windows are restored too: next time they're added to the main window's left pane as extra tabs (loaded when you switch to them). Closing a detached window while other windows are still open means you're done with those tabs, so they aren't kept.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
