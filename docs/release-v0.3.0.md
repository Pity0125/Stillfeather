# Stillfeather v0.3.0

## 新增
- 「接收 Beta 版更新」（設定 › 關於與更新）：勾了會收到 Beta 版（四段版本號，例如 0.3.1.1），比較早拿到新功能和修正；沒勾就只收大版本（例如 0.3.1）。預設不勾。
- 「側欄圖示大小」（設定 › 側欄）：側欄展開時的圖示也可以放大，100～175%，和收合時的分開設定。
- 「本機」頁把網路磁碟機和本機的磁碟分成兩組顯示，像檔案總管。沒有網路磁碟機時和以前一樣。
- 「本機」頁列出在檔案總管用「新增網路位置」加的位置（沒有磁碟代號的 NAS 資料夾），NAS 離線時也列得出來。FTP、網頁類的位置不列。
- 「本機」頁的空白處按右鍵，可以新增網路位置、連線網路磁碟機（用 Windows 自己的視窗）；網路位置的右鍵選單可以移除它，只移除電腦上的捷徑，不會動到 NAS 上的檔案。
- 自訂圖示（設定 › 個人化 › 主題與顏色 › 選擇圖示…）多了內建圖示可以直接選：35 種圖形、8 種顏色，風格和預設圖示一致。例如網路磁碟機可以換成資料夾。要用自己的圖片照樣可以。

## 改進
- 「側欄緊湊排列」（設定 › 側欄）打開後，每一列也變矮，同樣高度看得到更多項目；圖示左邊的空白也縮小了。
- 收合上方功能列後，留下的空白變小。
- 分頁列高一點，比較好點。
- 詳細資料檢視的欄位分隔線加深、加長，比較好找到可以拖曳的位置。

## 修正
- 開啟時不再閃白塊：視窗裡面都畫好才出現。有背景圖的，圖片套好才一起出現，不會先看到沒有圖的樣子，也不再閃出白色的標題列和側欄。
- 開關預覽窗格、側欄、雙欄、上方功能列時，清單和捲軸不再先跳到新位置閃一下（沒有背景圖時會發生）。
- 側欄的項目放不下時，開啟後不再自己往下捲、蓋掉最上面的「常用位置」。
- 更新提醒視窗裡說的設定名稱改成現在的「啟動時提醒更新」。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New
- "Get beta updates" (Settings › About & updates): turn it on to get beta versions (four-part numbers such as 0.3.1.1), with new features and fixes earlier. When it's off you only get full releases (such as 0.3.1). It's off by default.
- "Sidebar icon size" (Settings › Sidebar): icons in the expanded sidebar can be enlarged too, from 100 to 175%, separately from the collapsed sidebar.
- This PC shows network drives in a group of their own, apart from this PC's drives, as in File Explorer. Without network drives it looks the same as before.
- This PC lists the places added with File Explorer's "Add a network location" (NAS folders without a drive letter), even while the NAS is offline. FTP and web locations aren't listed.
- Right-click an empty area of This PC to add a network location or map a network drive, using Windows' own windows. A network location's right-click menu can remove it: only the shortcut on this PC goes, and the files on the NAS aren't touched.
- Custom icons (Settings › Personalization › Theme & colors › Choose icons…) now come with built-in icons to pick from: 35 shapes in 8 colors, in the same style as the default icons. For example, you can give network drives a folder icon. You can still use your own pictures.

## Improvements
- "Compact sidebar" (Settings › Sidebar) now makes each row shorter too, so more items fit in the same height, and the space to the left of the icons is smaller.
- Collapsing the toolbar leaves a smaller gap.
- The tab bar is a little taller, so tabs are easier to click.
- Column dividers in Details view are darker and longer, so it's easier to find where to drag.

## Fixes
- No more white flashes on startup: the window appears once everything in it is drawn. With a background picture, the window appears together with the picture, without first showing up plain or flashing a white title bar and sidebar.
- Turning the preview pane, sidebar, dual pane or toolbar on or off no longer makes the list and scroll bar jump to their new position and flash (this happened without a background picture).
- When the sidebar's items don't all fit, it no longer scrolls down by itself on startup and hides Favorites at the top.
- The update reminder now uses the setting's current name, "Remind me about updates".

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download

---

## 新機能
- 「ベータ版の更新を受け取る」（設定 › バージョン情報と更新）：オンにすると、ベータ版（0.3.1.1 のような4つの数字のバージョン）が届き、新機能や修正を早く使えます。オフのときは正式版（0.3.1 など）だけが届きます。最初はオフです。
- 「サイドバーのアイコンサイズ」（設定 › サイドバー）：展開したサイドバーのアイコンも 100～175% の範囲で大きくできます。折りたたみ時とは別に設定できます。
- 「PC」で、ネットワークドライブがこの PC のドライブとは別のグループに表示されます（エクスプローラーと同じです）。ネットワークドライブがない場合の表示は変わりません。
- エクスプローラーの「ネットワークの場所を追加する」で追加した場所（ドライブ文字のない NAS のフォルダー）が「PC」に表示されます。NAS がオフラインでも表示されます。FTP や Web の場所は表示されません。
- 「PC」の空いている場所を右クリックすると、ネットワークの場所の追加やネットワークドライブの割り当てができます（Windows 標準のウィンドウを使います）。ネットワークの場所は右クリックメニューから削除できます。削除されるのはこの PC のショートカットだけで、NAS のファイルには影響しません。
- カスタムアイコン（設定 › 個人用設定 › テーマと色 ›「アイコンを選択…」）に、内蔵アイコンが加わりました。35 種類の形と 8 色から選べ、標準のアイコンと同じスタイルです。たとえば、ネットワークドライブをフォルダーのアイコンにできます。これまでどおり自分の画像も使えます。

## 改善
- 「コンパクトなサイドバー」（設定 › サイドバー）をオンにすると、各行の高さも低くなり、同じ高さにより多くの項目が表示されます。アイコンの左の余白も小さくなりました。
- 上のツールバーを折りたたんだあとの余白が小さくなりました。
- タブの列が少し高くなり、クリックしやすくなりました。
- 詳細表示の列の区切り線を濃く、長くしました。ドラッグできる位置が見つけやすくなります。

## 修正
- 起動時に白くちらつかなくなりました。ウィンドウの中身をすべて描いてから表示します。背景画像を使っている場合は画像と一緒に表示され、画像のない状態や白いタイトルバー、サイドバーが一瞬見えることもありません。
- プレビューウィンドウ、サイドバー、2画面表示、上のツールバーを切り替えたとき、一覧とスクロールバーが先に新しい位置へ動いてちらつくことがなくなりました（背景画像を使っていないときに起きていました）。
- サイドバーの項目が収まりきらないとき、起動後に勝手に下へスクロールして一番上の「お気に入り」が隠れることがなくなりました。
- 更新のお知らせに書かれている設定名を、現在の「更新について通知する」に直しました。

## ダウンロード
- StillfeatherSetup.exe：インストーラー（インストール済みの Stillfeather は自動で更新をお知らせします）
- RestoreExplorer.cmd：Stillfeather が開けないとき、フォルダー、Win+E、ファイルを開くウィンドウを Windows 標準に戻します
- update.json、update.json.sig：自動更新用です。ダウンロードする必要はありません

---

## 新增
- “接收 Beta 版更新”（设置 › 关于与更新）：勾选后会收到 Beta 版（四段版本号，例如 0.3.1.1），更早用到新功能和修复；没勾就只收大版本（例如 0.3.1）。默认不勾。
- “侧边栏图标大小”（设置 › 侧边栏）：侧边栏展开时的图标也可以放大，100～175%，和折叠时的分开设置。
- “此电脑”页把网络驱动器和本机的磁盘分成两组显示，像文件资源管理器。没有网络驱动器时和以前一样。
- “此电脑”页列出在文件资源管理器用“添加一个网络位置”加的位置（没有盘符的 NAS 文件夹），NAS 离线时也列得出来。FTP、网页类的位置不列。
- “此电脑”页的空白处点右键，可以添加网络位置、映射网络驱动器（用 Windows 自己的窗口）；网络位置的右键菜单可以移除它，只移除电脑上的快捷方式，不会动到 NAS 上的文件。
- 自定义图标（设置 › 个性化 › 主题与颜色 › 选择图标…）多了内置图标可以直接选：35 种图形、8 种颜色，风格和默认图标一致。例如网络驱动器可以换成文件夹。要用自己的图片照样可以。

## 改进
- “侧边栏紧凑排列”（设置 › 侧边栏）打开后，每一行也变矮，同样高度看得到更多项目；图标左边的空白也缩小了。
- 收起上方功能栏后，留下的空白变小。
- 标签栏高一点，比较好点。
- 详细信息视图的列分隔线加深、加长，比较好找到可以拖动的位置。

## 修复
- 打开时不再闪白块：窗口里面都画好才出现。有背景图的，图片套好才一起出现，不会先看到没有图的样子，也不再闪出白色的标题栏和侧边栏。
- 开关预览窗格、侧边栏、双栏、上方功能栏时，列表和滚动条不再先跳到新位置闪一下（没有背景图时会发生）。
- 侧边栏的项目放不下时，打开后不再自己往下滚、盖掉最上面的“常用位置”。
- 更新提醒窗口里说的设置名称改成现在的“启动时提醒更新”。

## 下载
- StillfeatherSetup.exe：安装程序（已安装的 Stillfeather 会自动提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不开时，把文件夹、Win+E 与打开文件对话框改回 Windows 的
- update.json、update.json.sig：自动更新用，不需要下载
