# Stillfeather v0.2.8

## 新增功能
- 「有新版本」提醒的更新說明支援日文（`update.json` 的 `notes_ja`）；多了日文版 README（`README.ja.md`）。
- 詳細資料檢視可以分組（和檔案總管一樣）：名稱、修改日期、類型、大小、建立日期，可以遞增或遞減，在「排序 › 分組方式」。每組有標題和數量，按箭頭或在標題上點兩下收合、展開，點標題選整組，右鍵可以全部展開或收合；每個資料夾各自記住。依大小分組時，開著「資料夾大小」的話資料夾也依算出來的大小分組（沒開時和檔案總管一樣歸在「未指定」）。
- 側欄「最近使用的檔案」下面多了「專案」（有項目標了狀態才出現）：列出各磁碟上標了狀態的檔案和資料夾，預設依到期順序排（逾期、快到期、沒有到期日、完成），資料夾和檔案混在一起。找不到的（磁碟沒接上、被刪掉、搬到別的磁碟）用淡色顯示，右鍵只有「從專案移除」，紀錄不會自動刪掉；這頁不能新增、貼上或拖放進來。
- 快速預覽和預覽窗格會播放 GIF 動畫（以前只顯示第 1 幀）。
- iCloud 雲碟和 OneDrive 一樣自動出現在「常用位置」；之後才安裝的也會加入一次，取消釘選就不再加回來。
- 側欄的 OneDrive 和 iCloud 雲碟有各自的圖示（實心雲、空心雲）；圖示樣式選「Windows 預設」時用 Windows 給的。
- OneDrive、iCloud 雲碟資料夾裡的項目，圖示右下角顯示同步狀態：只在雲端、在這台電腦上、永遠保留在此裝置上。和加密標記用同一個開關。

## 改進
- 選日期改用自己畫的日曆（取代 Windows 的日期框），和其他畫面同一套樣式：「狀態 › 到期日…」有今天、明天、下週一、不設日期的快捷鈕；搜尋的「日期 › 自訂範圍…」在同一個日曆上選起訖兩天。日曆上方可以直接打日期（`2027/1/15`、`1/15`、`20270115`）；點標題的年或月可以直接跳到任何一年、任何月份（不用一格一格翻），也可以全用鍵盤操作。
- 詳細資料檢視的每一欄拉過的寬度都會記住（以前只有名稱和備註欄）。
- 分頁少的時候，短名稱的分頁（例如 2025、2026）也有較寬的點擊範圍；分頁多了再逐漸縮窄。
- 安裝程式預設裝到 `C:\Program Files\Stillfeather`（安裝和更新要允許系統管理員權限）。原本裝在別處的，更新或重跑安裝程式時會說明原因並詢問要不要搬過去；搬過去會刪掉舊的程式檔案、保留設定和備註，Windows 整合會關掉，要到設定重新打開。

## 修正
- 「狀態」「備註」「修改日期」欄的分隔線從右半邊拖曳沒有反應。
- 從 WPS 表格「打開文件所在位置」跳出「無法存取指定的裝置、路徑或檔案」：裝到 Program Files 後應可正常開啟。
- 詳細資料檢視：用滑鼠滾輪捲動後，游標下那一列不再只剩底色、看不到圖示和名稱。
- 右鍵「固定到開始」會出現錯誤 0x80070005（Windows 只讓檔案總管做這個動作）：拿掉它，程式和捷徑改成「在檔案總管固定到開始」，開啟 Windows 檔案總管並選取該項目，在那裡按右鍵固定。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- The update notice's release notes can now be in Japanese (`notes_ja` in `update.json`), and there's a Japanese README (`README.ja.md`).
- Details view can group items, as in File Explorer: by Name, Date modified, Type, Size or Date created, ascending or descending, under Sort › Group by. Each group has a heading with a count; click its arrow or double-click the heading to collapse or expand it, click the heading to select the whole group, and right-click to expand or collapse them all. Each folder remembers its own grouping. When grouping by size with Folder sizes on, folders are grouped by their computed size too (without it they go under “Unspecified”, as in File Explorer).
- A new Projects entry under Recent files in the sidebar (shown once something has a status) lists the files and folders with a status from every drive, in due order by default (overdue, due soon, no due date, done), with folders and files mixed together. Items that can't be found (drive not connected, deleted, moved to another drive) are shown faded, with only “Remove from Projects” on their right-click menu, and their records are never removed automatically; nothing can be added, pasted or dropped into this page.
- Animated GIFs play in quick preview and the preview pane (only the first frame used to be shown).
- iCloud Drive appears in Favorites automatically, like OneDrive; if you install it later it's added once, and once you unpin it, it isn't added back.
- OneDrive and iCloud Drive in the sidebar have icons of their own (a filled cloud and an outlined cloud); with the Windows icon style, Windows' own icons are used.
- Items inside OneDrive and iCloud Drive folders show their sync status at the bottom right of the icon: online only, available on this PC, or always kept on this device. It uses the same switch as the encryption marks.

## Improvements
- Picking a date now uses Stillfeather's own calendar (instead of Windows' date box), styled like the rest of the app: Status › Due date… has Today, Tomorrow, Next Monday and No due date buttons, and search's Date › Custom range… picks the start and end days on the same calendar. Type a date at the top (`2027/1/15`, `1/15`, `20270115`), click the year or month in the title to jump straight to any year or month instead of paging through, or use it entirely from the keyboard.
- Every column in Details view remembers the width you drag it to (it used to be just Name and Notes).
- With only a few tabs open, tabs with short names (such as 2025 or 2026) get a wider area to click; they narrow gradually as more tabs open.
- The installer now installs to `C:\Program Files\Stillfeather` by default (installing and updating need administrator permission). If Stillfeather is installed elsewhere, updating or running the installer again explains why and asks whether to move it; moving deletes the old program files and keeps your settings and notes, and Windows integration is turned off, so turn it back on in Settings.

## Fixes
- Dragging the dividers of the Status, Notes and Date modified columns from their right half did nothing.
- “Open file location” in WPS Spreadsheets showed “Windows cannot access the specified device, path, or file”: it should open normally once Stillfeather is installed in Program Files.
- Details view: after scrolling with the mouse wheel, the row under the pointer no longer shows only its background without the icon and name.
- Right-click › Pin to Start gave error 0x80070005 (Windows only lets File Explorer do this): it's gone, and programs and shortcuts get “Pin to Start in File Explorer” instead, which opens File Explorer with the item selected so you can pin it there.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download

---

## 新機能
- 「新しいバージョン」のお知らせの更新内容が日本語に対応しました（`update.json` の `notes_ja`）。日本語版の README（`README.ja.md`）も追加しました。
- 詳細表示で、エクスプローラーと同じようにグループ化できます。名前、更新日時、種類、サイズ、作成日時で、昇順・降順を選べます（並べ替え › グループで表示）。各グループには見出しと件数があり、矢印をクリックするか見出しをダブルクリックすると折りたたみ・展開、見出しをクリックするとグループ全体を選択、右クリックですべて展開・折りたたみができます。フォルダーごとに記憶されます。サイズでグループ化するとき「フォルダーのサイズ」がオンなら、フォルダーも計算したサイズでグループ分けされます（オフのときはエクスプローラーと同じく「指定なし」に入ります）。
- サイドバーの「最近使ったファイル」の下に「プロジェクト」を追加しました（状態を付けた項目があるときだけ表示）。すべてのドライブの状態付きファイルとフォルダーを一覧にし、初期設定では期限順（期限切れ、期限が近い、期限なし、完了）に並べます。フォルダーとファイルは混ぜて表示します。見つからない項目（ドライブ未接続、削除済み、別のドライブへ移動）は薄く表示され、右クリックは「プロジェクトから削除」だけで、記録が自動で消えることはありません。このページには新規作成、貼り付け、ドロップはできません。
- クイックプレビューとプレビュー ウィンドウで GIF アニメーションが再生されます（以前は 1 フレーム目だけでした）。
- iCloud Drive が OneDrive と同じように自動でお気に入りに表示されます。あとからインストールした場合も一度だけ追加され、ピン留めを外せば再び追加されることはありません。
- サイドバーの OneDrive と iCloud Drive にそれぞれ専用のアイコン（塗りつぶしの雲、輪郭の雲）が付きました。アイコンのスタイルを「Windows 既定」にすると Windows のアイコンを使います。
- OneDrive と iCloud Drive のフォルダー内の項目は、アイコンの右下に同期状態（オンラインのみ、この PC で利用可能、このデバイスに常に保持）が表示されます。暗号化マークと同じスイッチで切り替えます。

## 改善
- 日付の選択が Windows の日付ボックスから独自のカレンダーになり、ほかの画面と同じ見た目になりました。「状態 › 期限日…」には今日、明日、来週の月曜日、期限なしのボタンがあり、検索の「日付 › 範囲を指定…」では同じカレンダーで開始日と終了日を選べます。カレンダー上部に日付を直接入力でき（`2027/1/15`、`1/15`、`20270115`）、見出しの年や月をクリックすれば好きな年月にすぐ移動できます（1 か月ずつめくる必要はありません）。キーボードだけでも操作できます。
- 詳細表示のすべての列で、ドラッグして変えた幅が記憶されます（以前は名前と備考の列だけでした）。
- タブが少ないときは、名前の短いタブ（例：2025、2026）もクリックできる範囲が広くなり、タブが増えるにつれて少しずつ狭くなります。
- インストール先の初期設定が `C:\Program Files\Stillfeather` になりました（インストールと更新には管理者権限が必要です）。別の場所にインストールしている場合は、更新時やインストーラーを再実行したときに理由を説明し、移動するかどうか確認します。移動すると古いプログラム ファイルは削除され、設定と備考は残ります。Windows との連携はオフになるので、設定でもう一度オンにしてください。

## 修正
- 「状態」「備考」「更新日時」の列の区切り線を右半分からドラッグしても反応しない問題を修正しました。
- WPS スプレッドシートの「ファイルの場所を開く」で「指定されたデバイス、パス、またはファイルにアクセスできません」と表示される問題：Program Files にインストールすれば正常に開けるはずです。
- 詳細表示で、マウス ホイールでスクロールしたあと、ポインターの下の行が背景色だけになり、アイコンと名前が消える問題を修正しました。
- 右クリックの「スタートにピン留め」でエラー 0x80070005 が出る問題（Windows ではエクスプローラーにしか許可されていない操作です）：この項目をなくし、プログラムとショートカットには代わりに「エクスプローラーでスタートにピン留め」を用意しました。Windows のエクスプローラーがその項目を選択した状態で開くので、そこで右クリックしてピン留めできます。

## ダウンロード
- StillfeatherSetup.exe：インストーラー（インストール済みの Stillfeather は自動で更新をお知らせします）
- RestoreExplorer.cmd：Stillfeather が開けないとき、フォルダー、Win+E、ファイルを開くウィンドウを Windows 標準に戻します
- update.json、update.json.sig：自動更新用です。ダウンロードする必要はありません
