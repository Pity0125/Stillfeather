# Stillfeather v0.2.8.2

## 新增
- 分頁可以鎖定：在分頁上按右鍵選「鎖定分頁」，× 會換成鎖頭，按中鍵或 Ctrl+W 也關不掉；不管起始畫面怎麼設，下次開啟時都還在。要關閉時先選「解除鎖定」。
- 按右鍵可以直接打開那個地方的設定：預覽視窗與預覽窗格、檔案清單的空白處、欄位標題、側欄、左上角圖示、分頁，以及鋪了背景圖的標題列。

## 改進
- 開著背景圖時，圖片一路鋪到視窗最上面，最小化、關閉那一行不再是單獨一條顏色；開啟、儲存檔案的視窗也一樣。預設開啟，可以在設定 › 個人化 › 背景關掉「標題列配合背景圖」，回到 Windows 原本的標題列。
- 背景圖多了「標題列模糊」：標題列可以和下面的圖片用不同的模糊程度，預設相同。
- 詳細資料檢視的「名稱」欄會照資料夾裡最長的檔名自動加寬，中長的檔名不再無故被切成「…」；右邊沒有空位時才會截短。自己拉過欄寬的不受影響。

## 修正
- 開著背景圖時，在「本機」和資料夾之間切換，或換到篩選籤多寡不同的資料夾，工具列那一排不再閃一下黑色；收起雙欄時也不再閃出原本的圖片。
- `RestoreExplorer.cmd`（救援腳本）放在路徑有單引號的資料夾（例如使用者名稱是 O'Brien）時，不再執行失敗。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New
- You can lock a tab: right-click it and choose "Lock tab". The × turns into a padlock, and middle-click and Ctrl+W no longer close it. It's still there next time you open Stillfeather, whatever you chose for startup. Choose "Unlock tab" when you want to close it.
- Right-click to go straight to the settings for that part of the window: the preview, an empty part of the file list, the column headings, the sidebar, the top-left logo, a tab, or the title bar when it shows your background picture.

## Improvements
- With a background picture on, the picture now runs right to the top of the window, so the row with the minimize and close buttons is no longer a separate strip of color. The open and save windows do the same. It's on by default; to go back to the standard Windows title bar, turn off "Match the title bar to the picture" in Settings › Personalization › Background.
- New "Title bar blur" for the background picture: the title bar can be blurred more or less than the picture below it. By default it's the same.
- In Details view, the Name column now widens to fit the longest name in the folder, so medium-length names are no longer cut off with "…" while there's room to spare. If you've set the column width yourself, it stays as you left it.

## Fixes
- With a background picture on, the toolbar row no longer flashes black when you switch between This PC and a folder, or to a folder with more or fewer filter chips. Closing the second pane no longer flashes the original picture either.
- `RestoreExplorer.cmd` (the rescue script) no longer fails when it's in a folder whose path contains an apostrophe, for example when the user name is O'Brien.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download

---

## 新機能
- タブをロックできるようになりました。タブを右クリックして「タブをロック」を選ぶと、× が鍵のアイコンに変わり、中クリックや Ctrl+W でも閉じなくなります。起動時の設定に関係なく、次に開いたときも残っています。閉じるときは「タブのロックを解除」を選びます。
- 右クリックから、その場所の設定を直接開けるようになりました。対象は、プレビュー、ファイル一覧の空白部分、列の見出し、サイドバー、左上のロゴ、タブ、背景画像を表示しているタイトルバーです。

## 改善
- 背景画像を使っているとき、画像がウィンドウの一番上まで表示され、最小化や閉じるボタンの行だけ別の色になることがなくなりました。ファイルを開く・保存するウィンドウも同じです。最初からオンです。Windows 標準のタイトルバーに戻すには、設定 › 個人用設定 › 背景 で「タイトルバーを背景画像に合わせる」をオフにします。
- 背景画像に「タイトルバーのぼかし」を追加しました。タイトルバーだけ、下の画像と違う強さでぼかせます。最初は同じ強さです。
- 詳細表示の「名前」列が、フォルダー内でいちばん長い名前に合わせて自動で広がります。空きがあるのに名前が「…」で省略されることがなくなりました。自分で列の幅を変えた場合は、そのままです。

## 修正
- 背景画像を使っているとき、「PC」とフォルダーの間を移動したり、フィルターの数が違うフォルダーに移動したりしても、ツールバーの行が一瞬黒くならなくなりました。2 つ目のペインを閉じるときに元の画像が一瞬見えることもなくなりました。
- `RestoreExplorer.cmd`（復旧用スクリプト）が、パスにアポストロフィを含むフォルダー（ユーザー名が O'Brien の場合など）でも失敗しなくなりました。

## ダウンロード
- StillfeatherSetup.exe：インストーラー（インストール済みの Stillfeather は自動で更新をお知らせします）
- RestoreExplorer.cmd：Stillfeather が開けないとき、フォルダー、Win+E、ファイルを開くウィンドウを Windows 標準に戻します
- update.json、update.json.sig：自動更新用です。ダウンロードする必要はありません

---

## 新增
- 标签页可以锁定：在标签页上点右键选“锁定标签页”，× 会换成锁头，按中键或 Ctrl+W 也关不掉；不管起始画面怎么设，下次打开时都还在。要关闭时先选“解除锁定”。
- 点右键可以直接打开那个地方的设置：预览窗口与预览窗格、文件列表的空白处、栏位标题、侧边栏、左上角图标、标签页，以及铺了背景图的标题栏。

## 改进
- 开着背景图时，图片一路铺到窗口最上面，最小化、关闭那一行不再是单独一条颜色；打开、保存文件的窗口也一样。默认开启，可以在设置 › 个性化 › 背景关掉“标题栏配合背景图”，回到 Windows 原来的标题栏。
- 背景图多了“标题栏模糊”：标题栏可以和下面的图片用不同的模糊程度，默认相同。
- 详细信息视图的“名称”栏会按文件夹里最长的文件名自动加宽，中长的文件名不再无故被截成“…”；右边没有空位时才会截短。自己拉过栏宽的不受影响。

## 修复
- 开着背景图时，在“此电脑”和文件夹之间切换，或换到筛选标签多少不同的文件夹，工具栏那一排不再闪一下黑色；收起双栏时也不再闪出原来的图片。
- `RestoreExplorer.cmd`（救援脚本）放在路径有单引号的文件夹（例如用户名是 O'Brien）时，不再执行失败。

## 下载
- StillfeatherSetup.exe：安装程序（已安装的 Stillfeather 会自动提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不开时，把文件夹、Win+E 与打开文件对话框改回 Windows 的
- update.json、update.json.sig：自动更新用，不需要下载
