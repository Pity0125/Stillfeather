# Stillfeather v0.2.8.1

## 新增功能
- 背景圖（設定 › 個人化 › 背景）：選一張自己的圖片鋪在主視窗和開檔視窗後面，預設關閉。可以調不透明度（70～100%）和模糊，圖片比例和視窗不同時選要保留哪一部分；拉動時主視窗立刻顯示效果，按「取消」就還原。圖片會縮小後另外存一份，原本的檔案搬走也沒關係；匯出設定時一起帶走。Windows 開著高對比時不顯示。開著背景圖會多用一些記憶體和處理器，視窗越大越明顯。
- 檔案和資料夾可以直接拖到側欄的「資源回收筒」刪除，和按 Delete 一樣可以 Ctrl+Z 復原；從檔案總管或桌面拖過來也可以。

## 改進
- 系統需求加上 Windows 10（1809 以後）；開發和測試仍以 Windows 11 為主。

## 修正
- 有些輸入法只顯示自己的候選字窗、不回報正在組字：在路徑列、搜尋框和開檔視窗的檔名欄選字時按 Enter，不再被當成前往、搜尋或確定。
- 深色模式：在清單裡重新命名時，輸入框不再是刺眼的白底黑字，顏色跟著主題。
- 解除安裝後，暫存資料夾裡不再留下空的 `Stillfeather-uninstall-…` 資料夾。
- Windows 10 1809（含 LTSC 2019）：Windows 是深色、Stillfeather 設成淺色時，系統選單不再變成深色。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- Background picture (Settings › Personalization › Background): put a picture of your own behind the main window and the open/save windows. It's off by default. You can adjust the opacity (70–100%) and blur, and choose which part to keep when the picture and window have different proportions. The main window shows changes as you drag, and Cancel puts everything back. A resized copy is stored, so moving the original is fine, and it's included when you export settings. It isn't shown while Windows high contrast is on. A background picture uses some more memory and CPU, especially in large windows.
- Drag files and folders onto Recycle Bin in the sidebar to delete them. It works like pressing Delete, so Ctrl+Z brings them back, and you can drag from File Explorer or the desktop too.

## Improvements
- Windows 10 (1809 or later) is now listed in the system requirements; development and testing still focus on Windows 11.

## Fixes
- Some input methods show only their own candidate window and don't report that you're composing: pressing Enter to choose characters in the path bar, the search box or the file name box of the open/save windows is no longer taken as Go, Search or OK.
- Dark mode: the box for renaming in the list is no longer glaring white with black text; it follows the theme.
- Uninstalling no longer leaves empty `Stillfeather-uninstall-…` folders in the temporary folder.
- Windows 10 1809 (including LTSC 2019): with Windows in dark mode and Stillfeather set to light, system menus no longer turn dark.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download

---

## 新機能
- 背景画像（設定 › 個人用設定 › 背景）：好きな画像をメインウィンドウと、ファイルを開く・保存するウィンドウの背景に敷けます。最初はオフです。不透明度（70～100%）とぼかしを調整でき、画像とウィンドウの比率が違うときは残す部分を選べます。動かすとメインウィンドウにすぐ反映され、「キャンセル」で元に戻ります。縮小したコピーを保存するので元の画像を移動しても問題なく、設定のエクスポートにも含まれます。Windows のハイ コントラストがオンのときは表示されません。背景画像をオンにするとメモリと CPU の使用量が少し増えます（ウィンドウが大きいほど増えます）。
- ファイルやフォルダーをサイドバーの「ごみ箱」へドラッグして削除できます。Delete キーと同じように Ctrl+Z で元に戻せます。エクスプローラーやデスクトップからのドラッグにも対応しています。

## 改善
- システム要件に Windows 10（1809 以降）を追加しました。開発とテストは引き続き Windows 11 が中心です。

## 修正
- 一部の IME は独自の候補ウィンドウだけを表示し、変換中であることを知らせません。パス バー、検索ボックス、ファイルを開く・保存するウィンドウのファイル名欄で候補を選んで Enter を押しても、移動、検索、確定として扱われなくなりました。
- ダーク モード：一覧で名前を変更するとき、入力欄がまぶしい白地に黒文字ではなく、テーマの色になりました。
- アンインストール後、一時フォルダーに空の `Stillfeather-uninstall-…` フォルダーが残らなくなりました。
- Windows 10 1809（LTSC 2019 を含む）：Windows がダーク、Stillfeather がライトのとき、システム メニューがダークにならなくなりました。

## ダウンロード
- StillfeatherSetup.exe：インストーラー（インストール済みの Stillfeather は自動で更新をお知らせします）
- RestoreExplorer.cmd：Stillfeather が開けないとき、フォルダー、Win+E、ファイルを開くウィンドウを Windows 標準に戻します
- update.json、update.json.sig：自動更新用です。ダウンロードする必要はありません

---

## 新增功能
- 背景图（设置 › 个性化 › 背景）：选一张自己的图片铺在主窗口和打开、保存文件的窗口后面，默认关闭。可以调不透明度（70～100%）和模糊，图片比例和窗口不同时选要保留哪一部分；拖动时主窗口立刻显示效果，按“取消”就还原。图片会缩小后另存一份，原来的文件移走也没关系；导出设置时一起带走。Windows 开着高对比度时不显示。开着背景图会多用一些内存和处理器，窗口越大越明显。
- 文件和文件夹可以直接拖到侧边栏的“回收站”删除，和按 Delete 一样可以 Ctrl+Z 撤销；从文件资源管理器或桌面拖过来也可以。

## 改进
- 系统要求加上 Windows 10（1809 以后）；开发和测试仍以 Windows 11 为主。

## 修复
- 有些输入法只显示自己的候选字窗口、不报告正在组字：在路径栏、搜索框和打开、保存文件窗口的文件名栏选字时按 Enter，不再被当成前往、搜索或确定。
- 深色模式：在列表里重命名时，输入框不再是刺眼的白底黑字，颜色跟着主题。
- 卸载后，临时文件夹里不再留下空的 `Stillfeather-uninstall-…` 文件夹。
- Windows 10 1809（含 LTSC 2019）：Windows 是深色、Stillfeather 设成浅色时，系统菜单不再变成深色。

## 下载
- StillfeatherSetup.exe：安装程序（已安装的 Stillfeather 会自动提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不开时，把文件夹、Win+E 与打开文件对话框改回 Windows 的
- update.json、update.json.sig：自动更新用，不需要下载
