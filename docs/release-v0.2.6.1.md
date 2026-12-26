# Stillfeather v0.2.6.1

## 改進
- 設定重新分類：側欄的選項（磁碟容量、緊湊排列、寬度、收合圖示大小）集中到新的「側欄」；「側欄圖示」併進「個人化」（原「主題與顏色」），上面分「主題與顏色」「左上角圖示」兩個分頁；「預覽」改叫「預覽視窗」；工具列圖示大小移到「檔案瀏覽」、右鍵選單大小移到「右鍵選單」，「文字與語言」只剩文字大小和介面語言。左邊清單分成四組。設定值不受影響。
- 更新完成後「已更新到 …」的介紹馬上跳出（以前要多等幾秒；重新開啟的視窗不在最前面時，還要點它一下才出現）。
- 設定 › 側欄 新增「側欄緊湊排列」：展開箭頭貼著圖示、每一層只縮排一點（像檔案總管），長的資料夾名稱看得到更多。預設關。
- 路徑列按右鍵可以「複製路徑」（按哪一層就複製哪一層，按在空白處是目前的資料夾）；分頁的右鍵選單也多了「複製路徑」。檔案、資料夾、空白處和側欄的右鍵原本就有。

## 修正
- 側欄裡沒有子資料夾的資料夾（例如空的「音樂」「桌面」）不再畫展開箭頭，以前要按下去箭頭才消失。網路位置、光碟、手機和只在雲端的資料夾照舊。
- 中圖示、大圖示、超大圖示、並排與內容檢視裡，捷徑和程式顯示成一張白紙或通用圖示：現在顯示各自的圖示（捷徑帶箭頭），和詳細清單一樣。
- 詳細資料檢視裡，滑鼠停在某一列上偶爾只剩灰底、圖示和文字不見（按著滑鼠稍微移動或捲動之後）：清單自己記下的懸停列現在會清掉。
- 分頁多到放不下時，左右翻找的兩顆鈕亮著卻按不動（按了馬上彈回目前分頁）：現在翻得動、也能用滾輪翻（不切換分頁），翻到底的那一顆是灰的；連按兩下不會漏掉一下。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## Improvements
- Settings are reorganized: the sidebar options (drive space, compact layout, width, collapsed icon size) now have their own Sidebar page, and Sidebar icons has joined Personalization (formerly Theme & colors), which has two tabs, Theme & colors and Top-left logo. Toolbar icon size has moved to Browsing and Right-click menu size to Right-click menu, leaving Text & language with just Text size and Language. The list on the left is split into four groups. Your settings aren't affected.
- The “Updated to …” introduction now appears as soon as an update finishes (it used to take a few more seconds, and if the reopened window wasn't in front, you had to click it before it showed).
- Settings › Sidebar has a new “Compact sidebar”: expand arrows sit right next to the icons and each level is indented only a little (like File Explorer), so you see more of long folder names. Off by default.
- Right-click the path bar to Copy path (the level you right-clicked, or the current folder if you right-click empty space), and the right-click menu of tabs has Copy path too. Files, folders, empty space and the sidebar already had it.

## Fixes
- Folders with no subfolders in the sidebar (an empty Music or Desktop, for example) no longer show an expand arrow; it used to disappear only after you clicked it. Network locations, discs, phones and cloud-only folders are unchanged.
- In Medium, Large and Extra large icons, Tiles and Content views, shortcuts and programs showed up as a blank page or a generic icon: they now show their own icons (shortcuts with an arrow), as in Details.
- In Details view, the row under the mouse occasionally showed only its gray highlight with the icon and text gone (after moving slightly with the button held down, or scrolling): the hovered row the list keeps track of is now cleared.
- With more tabs than fit, the left and right scroll buttons looked active but didn't work (they jumped straight back to the current tab): they now scroll, the mouse wheel scrolls the tabs too (without switching tabs), the button at the end is grayed out, and clicking twice quickly doesn't miss a click.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
