# Stillfeather v0.3.1

## 修正
- 詳細資料檢視中，雙擊進入資料夾後，滑鼠位置的那一列不再一直蓋著系統的藍色底色。
- 圖示、清單、並排等檢視中，滑鼠停著的項目不再是系統的藍色，和詳細資料檢視一樣跟著主題；檔名太長時的完整名稱提示改成顯示在名稱下方。
- 圖示檢視選取的項目，圖示周圍不再有一塊白底；並排、內容檢視現在看得到選取的底色。
- 滑鼠停在被截斷的檔名上，預設的懸停預覽也會顯示完整檔名：預覽出現前是檔名下方的提示，預覽出現後是預覽的標題（太長時折行，不再變成「…」）。
- 清單、小圖示檢視的選取底色，圖示左邊留有空白。
- 路徑列箭頭的子資料夾選單，圓角和陰影和其他選單一樣。
- 搜尋框的提示文字放不下時換成短的寫法，不再被旁邊的按鈕切掉。
- 文字放大時，圖示檢視的兩行檔名不再被下面一排蓋住。
- 圖示檢視取消選取後，長檔名會收回兩行，不再展開著壓在下面的圖示上。
- 詳細資料、清單等檢視的圖示偶爾整排不見、要重開程式才會回來：系統一時沒給圖示時，現在會自己再試，幾秒內補上。
- 清單、小圖示檢視改名時，輸入框不再超出清單右邊；檔名很長時，置中的預覽不再超出小視窗。
- 說明視窗的左上角是 Stillfeather 的圖示；快速鍵太長時換行，不再變成「…」。
- 圖示、清單、並排等檢視中，拖曳選取的方框不再是系統的藍色，和詳細資料檢視一樣跟著主題。
- 收合搜尋時，搜尋按鈕不再閃一下灰色；重新整理時，左下角沒有變的狀態文字不再變淡再變回來。
- 開新分頁時，上方的動作按鈕不再疊在一起閃一下，側欄的選取也不再消失一下；換篩選條件時，左下角的文字不再先閃一下。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## Fixes
- In Details view, the row under the pointer no longer stays covered in the system blue after you double-click into a folder.
- In the icon, List, Tiles and other views, the item under the pointer is no longer the system blue: it follows your theme, as in Details view. The tip with the full name of a long file name now appears below the name.
- Selected items in icon views no longer have a white block around the icon, and the selection background is now visible in Tiles and Content views.
- Resting the pointer on a cut-off file name now shows the full name with the default hover preview too: first in a tip below the name, then in the preview's title, which wraps instead of ending in "…".
- In List and Small icons views, the selection background leaves some space to the left of the icon.
- The subfolder menu on the address bar arrows has the same rounded corners and shadow as the other menus.
- When the search box's hint doesn't fit, a shorter one is used, so the button next to it no longer cuts it off.
- With larger text, the row below no longer covers the second line of file names in icon views.
- In icon views, a long file name folds back to two lines when you deselect it, instead of staying open over the icons below.
- Icons in Details, List and similar views could occasionally all go missing until you restarted the app. When the system doesn't provide an icon, Stillfeather now tries again by itself and fills it in within a few seconds.
- When you rename in List and Small icons views, the text box no longer runs past the right edge of the list. With a very long file name, the centered preview no longer runs past a small window.
- The Help window shows the Stillfeather icon in its top-left corner, and shortcuts that are too long wrap instead of ending in "…".
- In the icon, List, Tiles and other views, the drag-selection box is no longer the system blue: it follows your theme, as in Details view.
- The search button no longer flashes gray when you close search, and status text at the bottom left that hasn't changed no longer fades out and back when you refresh.
- When you open a new tab, the action buttons at the top no longer overlap for a moment, and the selection in the sidebar no longer disappears briefly. The text at the bottom left no longer flashes when you change filters.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download

---

## 修正
- 詳細表示で、ダブルクリックしてフォルダーに入ったあと、ポインターの位置の行がシステムの青のままになることがなくなりました。
- アイコン、一覧、並べて表示などで、ポインターを合わせた項目がシステムの青ではなく、詳細表示と同じようにテーマの色になりました。長いファイル名の完全な名前は、名前の下に表示されます。
- アイコン表示で選択した項目のアイコンの周りに、白い背景が出なくなりました。並べて表示とコンテンツ表示では、選択の背景色が見えるようになりました。
- 途中で切れたファイル名にポインターを合わせると、標準のホバープレビューでも完全な名前が表示されます。プレビューが出るまでは名前の下に、出たあとはプレビューのタイトルに表示されます（長い場合は「…」にせず折り返します）。
- 一覧と小アイコンの表示で、選択の背景色とアイコンの左側の間に余白ができました。
- アドレスバーの矢印から開くサブフォルダーのメニューが、ほかのメニューと同じ角の丸みと影になりました。
- 検索ボックスのヒントが収まらないときは短い表記に切り替わり、隣のボタンで切れなくなりました。
- 文字を大きくしたとき、アイコン表示の 2 行目のファイル名が下の段に隠れなくなりました。
- アイコン表示で選択を解除すると、長いファイル名が 2 行に戻り、下のアイコンに重なったままにならなくなりました。
- 詳細、一覧などの表示で、まれにアイコンがすべて消え、再起動するまで戻らないことがありました。システムからアイコンを取得できなかったときは自動でもう一度試し、数秒以内に表示します。
- 一覧と小アイコンの表示で名前を変更するとき、入力欄が一覧の右端からはみ出さなくなりました。ファイル名がとても長いとき、中央のプレビューが小さいウィンドウからはみ出すこともなくなりました。
- ヘルプウィンドウの左上に Stillfeather のアイコンが表示されます。長いショートカットキーは「…」にならず、折り返して表示されます。
- アイコン、一覧、並べて表示などで、ドラッグ選択の枠がシステムの青ではなく、詳細表示と同じようにテーマの色になりました。
- 検索を閉じたとき、検索ボタンが一瞬灰色にならなくなりました。最新の情報に更新したとき、左下の変わっていない文字が薄くなって戻ることもなくなりました。
- 新しいタブを開いたとき、上の操作ボタンが一瞬重なったり、サイドバーの選択が一瞬消えたりしなくなりました。フィルターを変えたとき、左下の文字が一瞬ちらつくこともなくなりました。

## ダウンロード
- StillfeatherSetup.exe：インストーラー（インストール済みの Stillfeather は自動で更新をお知らせします）
- RestoreExplorer.cmd：Stillfeather が開けないとき、フォルダー、Win+E、ファイルを開くウィンドウを Windows 標準に戻します
- update.json、update.json.sig：自動更新用です。ダウンロードする必要はありません

---

## 修复
- 详细信息视图中，双击进入文件夹后，鼠标位置的那一行不再一直盖着系统的蓝色底色。
- 图标、列表、平铺等视图中，鼠标停着的项目不再是系统的蓝色，和详细信息视图一样跟着主题；文件名太长时的完整名称提示改成显示在名称下方。
- 图标视图选中的项目，图标周围不再有一块白底；平铺、内容视图现在看得到选中的底色。
- 鼠标停在被截断的文件名上，默认的悬停预览也会显示完整文件名：预览出现前是文件名下方的提示，预览出现后是预览的标题（太长时换行，不再变成“…”）。
- 列表、小图标视图的选中底色，图标左边留有空白。
- 路径栏箭头的子文件夹菜单，圆角和阴影和其他菜单一样。
- 搜索框的提示文字放不下时换成短的写法，不再被旁边的按钮切掉。
- 文字放大时，图标视图的两行文件名不再被下面一排盖住。
- 图标视图取消选择后，长文件名会收回两行，不再展开着压在下面的图标上。
- 详细信息、列表等视图的图标偶尔整排不见、要重开程序才会回来：系统一时没给图标时，现在会自己再试，几秒内补上。
- 列表、小图标视图重命名时，输入框不再超出列表右边；文件名很长时，居中的预览不再超出小窗口。
- 帮助窗口的左上角是 Stillfeather 的图标；快捷键太长时换行，不再变成“…”。
- 图标、列表、平铺等视图中，拖动选择的方框不再是系统的蓝色，和详细信息视图一样跟着主题。
- 收起搜索时，搜索按钮不再闪一下灰色；刷新时，左下角没有变的状态文字不再变淡再变回来。
- 打开新标签页时，上方的操作按钮不再叠在一起闪一下，侧边栏的选中也不再消失一下；换筛选条件时，左下角的文字不再先闪一下。

## 下载
- StillfeatherSetup.exe：安装程序（已安装的 Stillfeather 会自动提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不开时，把文件夹、Win+E 与打开文件对话框改回 Windows 的
- update.json、update.json.sig：自动更新用，不需要下载
