//! 更新後第一次開啟時介紹新功能：跳出「已更新到 0.2.2」視窗，列出這次（跳過好幾版時是這幾版）加了什麼，
//! 依介面語言顯示中文或英文（見 [`popup_text`]）；這一版沒寫新功能時改在狀態列提示「看看新功能」。
//! 說明的「新功能」頁也列出同一份（[`RELEASES`]，見 [`up_to`]）。
//! 設定檔記著上次開啟的是哪一版（`Settings::last_version`，設定檔的 `LastVersion`）。
//!
//! 發佈新版時在 [`RELEASES`] 最前面加一段：只挑使用者不看更新紀錄就不會發現的；完整的在 CHANGELOG。
//! 比目前版本新的（還沒發佈的）不會顯示，所以可以先寫好。

/// 一版加的功能，每項是（中文, English, 日本語）
pub struct Release {
    pub version: &'static str,
    pub items: &'static [(&'static str, &'static str, &'static str)],
}

/// 最近幾版的新功能，最新的在前面
pub const RELEASES: &[Release] = &[
    Release {
        version: "0.3.0",
        items: &[
            (
                "「本機」頁會列出網路位置（沒有磁碟代號的 NAS 資料夾）；在空白處按右鍵可以新增網路位置、連線網路磁碟機。",
                "This PC lists network locations (NAS folders without a drive letter). Right-click an empty area to add one or map a network drive.",
                "「PC」にネットワークの場所（ドライブ文字のない NAS のフォルダー）が表示されます。空いている場所を右クリックすると、追加やネットワークドライブの割り当てができます。",
            ),
            (
                "自訂圖示多了 35 種內建圖示、8 種顏色可以直接選：「設定 › 個人化 › 主題與顏色 › 選擇圖示…」。",
                "Custom icons now include 35 built-in shapes in 8 colors: Settings › Personalization › Theme & colors › Choose icons….",
                "カスタムアイコンに 35 種類の形と 8 色の内蔵アイコンが加わりました（設定 › 個人用設定 › テーマと色 ›「アイコンを選択…」）。",
            ),
            (
                "側欄可以更緊湊，圖示也可以放大：「設定 › 側欄」。",
                "Make the sidebar more compact, or its icons larger: Settings › Sidebar.",
                "サイドバーをさらにコンパクトにしたり、アイコンを大きくしたりできます（設定 › サイドバー）。",
            ),
            (
                "想早點拿到新功能，可以勾選「接收 Beta 版更新」：「設定 › 關於與更新」。",
                "Want new features earlier? Turn on \"Get beta updates\" in Settings › About & updates.",
                "新機能を早く使いたいときは、「ベータ版の更新を受け取る」をオンにします（設定 › バージョン情報と更新）。",
            ),
        ],
    },
    Release {
        version: "0.2.8.3",
        items: &[(
            "側欄、分頁和「本機」頁上的圖示可以換成自己的圖片：在「設定 › 個人化 › 主題與顏色」勾選「自訂圖示」。",
            "Use your own pictures for the icons in the sidebar, tabs and This PC: turn on Custom icons in Settings › Personalization › Theme & colors.",
            "サイドバー、タブ、「PC」のアイコンを自分の画像に変えられます（設定 › 個人用設定 › テーマと色 ›「カスタムアイコン」）。",
        )],
    },
    Release {
        version: "0.2.8.2",
        items: &[(
            "背景圖一路鋪到視窗最上面，標題列可以另外調模糊，也可以換回 Windows 原本的：「設定 › 個人化 › 背景」。",
            "The background picture now reaches the top of the window. Give the title bar its own blur, or go back to the standard one: Settings › Personalization › Background.",
            "背景画像がウィンドウの一番上まで表示されます。タイトルバーだけぼかしを変えたり、標準のタイトルバーに戻したりできます（設定 › 個人用設定 › 背景）。",
        ), (
            "分頁可以鎖定：在分頁上按右鍵選「鎖定分頁」，不會不小心關掉，下次開啟時還在。",
            "Lock a tab so it can't be closed by accident and is still there next time: right-click it and choose \"Lock tab\".",
            "タブをロックできます。誤って閉じることがなく、次に開いたときも残ります（タブを右クリック ›「タブをロック」）。",
        )],
    },
    Release {
        version: "0.2.8.1",
        items: &[
            (
                "可以選一張自己的圖片當背景，鋪在主視窗和開檔視窗後面：「設定 › 個人化 › 背景」。",
                "Put a picture of your own behind the main window and the open/save windows: Settings › Personalization › Background.",
                "好きな画像をメインウィンドウと、ファイルを開く・保存するウィンドウの背景に敷けます（設定 › 個人用設定 › 背景）。",
            ),
            (
                "檔案和資料夾可以直接拖到側欄的「資源回收筒」刪除，Ctrl+Z 可以復原。",
                "Drag files and folders onto Recycle Bin in the sidebar to delete them. Ctrl+Z brings them back.",
                "ファイルやフォルダーをサイドバーの「ごみ箱」へドラッグして削除できます。Ctrl+Z で元に戻せます。",
            ),
        ],
    },
    Release {
        version: "0.2.8",
        items: &[
            (
                "詳細資料檢視可以像檔案總管一樣分組：「排序 › 分組方式」。",
                "Details view can group files like File Explorer: Sort › Group by.",
                "詳細表示で、エクスプローラーと同じようにファイルをグループ化できます（並べ替え › グループで表示）。",
            ),
            (
                "側欄多了「專案」：各磁碟上標了狀態的檔案和資料夾列在同一頁，逾期的排最上面（有標狀態時才出現）。",
                "New Projects page in the sidebar: everything with a status, from all drives, with overdue items on top (appears once something has a status).",
                "サイドバーに「プロジェクト」が追加されました。すべてのドライブの状態付き項目が一覧になり、期限切れが一番上に表示されます（状態を付けた項目があるときだけ表示）。",
            ),
            (
                "快速預覽和預覽窗格會播放 GIF 動畫。",
                "Animated GIFs now play in quick preview and the preview pane.",
                "クイックプレビューとプレビュー ウィンドウで GIF アニメーションが再生されます。",
            ),
            (
                "iCloud 雲碟會和 OneDrive 一樣自動出現在「常用位置」。",
                "iCloud Drive now appears in Favorites automatically, like OneDrive.",
                "iCloud Drive が OneDrive と同じように自動でお気に入りに表示されます。",
            ),
            (
                "雲端資料夾裡的項目會標出同步狀態，OneDrive 和 iCloud 雲碟的圖示也分得出來了。",
                "Items in cloud folders now show their sync status, and OneDrive and iCloud Drive have their own icons.",
                "クラウド フォルダー内の項目に同期状態が表示され、OneDrive と iCloud Drive のアイコンも区別できるようになりました。",
            ),
            (
                "詳細資料檢視的每一欄都能拉寬並記住。",
                "Every column in Details view can be resized and keeps its width.",
                "詳細表示のすべての列で、幅を変更すると記憶されます。",
            ),
            (
                "選日期改用新的日曆：可以直接打日期，點標題就能跳到任何年月。",
                "Picking a date uses a new calendar: type the date, or click the title to jump to any year and month.",
                "日付の選択が新しいカレンダーになりました。日付を直接入力でき、見出しをクリックすれば好きな年月に移動できます。",
            ),
            (
                "安裝程式預設裝到 C:\\Program Files\\Stillfeather；裝在別處的，更新時會詢問要不要搬過去。",
                "The installer now uses C:\\Program Files\\Stillfeather by default; if Stillfeather is installed elsewhere, updating asks whether to move it.",
                "インストール先の初期設定が C:\\Program Files\\Stillfeather になりました。別の場所にある場合は、更新時に移動するか確認します。",
            ),
        ],
    },
    Release {
        version: "0.2.7.1",
        items: &[
            (
                "新增日文介面（翻譯：giorno3247），在 設定 › 文字與語言 的介面語言切換。",
                "Japanese is now available as an interface language (translated by giorno3247): Settings › Text & language › Language.",
                "日本語の表示に対応しました（翻訳：giorno3247）。",
            ),
            (
                "在檔案清單的空白處點兩下回到上一層；不要的話在 設定 › 快速鍵 取消勾選「雙擊空白處返回」。",
                "Double-click empty space in the file list to go up a level; untick “Double-click empty space” in Settings › Shortcuts if you don't want it.",
                "ファイル一覧の空白部分をダブルクリックすると一つ上の階層に戻ります。不要なら「キーボードショートカット」で「空白のダブルクリックで戻る」のチェックを外してください。",
            ),
            (
                "「上一層」的預設快速鍵不再包含雙擊空白鍵（Alt+↑ 照舊）。",
                "Space ×2 is no longer a default shortcut for Up one level (Alt+↑ still works).",
                "一つ上の階層へ移動する既定のショートカットから、スペース キーの 2 回押しを外しました（Alt+↑ はそのままです）。",
            ),
            (
                "按鈕、路徑列和被截斷名稱的提示框改成跟著主題的樣式。",
                "Tooltips on buttons, the path bar and cut-off names now follow your theme.",
                "ボタン、パス バー、途中で切れた名前のツールチップがテーマに合わせた見た目になりました。",
            ),
        ],
    },
    Release {
        version: "0.2.7",
        items: &[
            (
                "右鍵「狀態」標進行中、等待中、未開始或完成，可以設到期日；清單能依它排序、只看未完成或逾期的。",
                "Right-click › Status marks items In progress, Waiting, Not started or Done, with due dates; sort by them or show only what's open or overdue.",
                "右クリック › 状態 で、進行中、待機中、未開始、完了のマークと期限日を付けられます。一覧はそれで並べ替えたり、未完了や期限切れだけを表示したりできます。",
            ),
            (
                "右鍵「用裡面的檔名命名」：依裡面檔案的名稱幫資料夾改名；選多個先看對照表，按一次 Ctrl+Z 全部改回。",
                "Right-click › Name from files inside names folders after their files; with several you check a table first, and one Ctrl+Z undoes it.",
                "右クリック › 中のファイル名から名前を付ける で、中のファイル名をもとにフォルダーの名前を変更できます。複数選んだ場合は先に一覧で確認でき、Ctrl+Zを 1 回押せばすべて元に戻ります。",
            ),
            (
                "「移到新資料夾」會依要搬的檔名先把名稱填好。",
                "Move to new folder now fills in a name taken from the files you're moving.",
                "「新しいフォルダーへ移動」では、移動するファイル名から取った名前があらかじめ入力されます。",
            ),
            (
                "改了資料夾名稱，側欄的釘選和記住的檢視方式跟著換。",
                "Renaming a folder keeps its sidebar pins and remembered view.",
                "フォルダーの名前を変更しても、サイドバーのピン留めと記憶した表示方法が引き継がれます。",
            ),
            (
                "預覽窗格改用 Windows 內建的預覽元件：PDF、Word、Excel、PowerPoint 照原本版面顯示；Ctrl＋滾輪可以縮放。",
                "The preview pane uses Windows' own previewers, so PDF, Word, Excel and PowerPoint files keep their layout, and Ctrl+wheel zooms.",
                "プレビューウィンドウがWindows標準のプレビュー機能を使うようになりました。PDF、Word、Excel、PowerPointは元のレイアウトで表示され、Ctrl+ホイールで拡大・縮小できます。",
            ),
            (
                "中鍵點資料夾直接在新分頁開啟並切過去；按住 Shift 才在背景開。",
                "Middle-click a folder to open it in a new tab and switch to it; hold Shift to open it in the background.",
                "フォルダーを中クリックすると新しいタブで開いて切り替えます。Shiftキーを押しながらだとバックグラウンドで開きます。",
            ),
            (
                "圖示上顯示和檔案總管一樣的標記（OneDrive 等），加密的檔案畫鎖頭。",
                "Icons show the same overlays as File Explorer (OneDrive and others), and encrypted files get a lock.",
                "アイコンにエクスプローラーと同じマーク（OneDriveなど）が表示され、暗号化されたファイルには鍵が付きます。",
            ),
        ],
    },
    Release {
        version: "0.2.6.1",
        items: &[
            (
                "路徑列和分頁按右鍵可以「複製路徑」，路徑列按哪一層就複製哪一層。",
                "Right-click the path bar or a tab to Copy path; on the path bar you get the level you clicked.",
                "パスバーまたはタブを右クリックするとパスをコピーできます。パスバーでは、クリックした階層のパスがコピーされます。",
            ),
            (
                "設定 › 側欄 新增「側欄緊湊排列」：縮排變小，長的資料夾名稱看得到更多。",
                "Settings › Sidebar has a new “Compact sidebar” that indents less, so you see more of long folder names.",
                "設定 › サイドバーに、インデントを小さくして長いフォルダー名をより多く表示できる「コンパクトなサイドバー」が追加されました。",
            ),
            (
                "設定重新分類：側欄的選項集中到新的「側欄」，「主題與顏色」併進「個人化」。",
                "Settings are reorganized: sidebar options have their own Sidebar page, and Theme & colors is now part of Personalization.",
                "設定が再編成されました。サイドバーのオプションには専用の「サイドバー」ページができ、「テーマと色」は「個人用設定」の一部になりました。",
            ),
            (
                "中、大圖示和並排檢視裡，捷徑和程式也顯示各自的圖示。",
                "Shortcuts and programs show their own icons in Medium, Large and Tiles views too.",
                "ショートカットとプログラムは、中アイコン、大アイコン、並べて表示でもそれぞれのアイコンを表示します。",
            ),
            (
                "分頁太多時，左右翻找的按鈕按得動了，也可以用滾輪翻。",
                "With more tabs than fit, the scroll buttons work, and the mouse wheel scrolls the tabs too.",
                "タブが収まりきらない場合はスクロールボタンが使え、マウスホイールでもタブをスクロールできます。",
            ),
            (
                "側欄裡沒有子資料夾的資料夾不再畫展開箭頭。",
                "Folders with no subfolders no longer show an expand arrow in the sidebar.",
                "サブフォルダーのないフォルダーは、サイドバーに展開矢印を表示しなくなりました。",
            ),
        ],
    },
    Release {
        version: "0.2.6",
        items: &[
            (
                "預覽窗格：清單右邊固定顯示選取項目的內容和資訊，按右上角的「預覽窗格」按鈕或 Alt+P 打開；要顯示哪些在 設定 › 預覽 勾選。",
                "Preview pane: the contents and details of the selected item, always on the right of the list. Open it with the Preview pane button at the top right or Alt+P, and choose what it shows in Settings › Preview.",
                "プレビューウィンドウ: 選択した項目の内容と詳細が、一覧の右側に常に表示されます。右上のプレビューウィンドウボタンまたはAlt+Pで開き、表示内容は 設定 › プレビュー で選択できます。",
            ),
            (
                "精簡右鍵選單：在 設定 › 右鍵選單 打開後，右鍵只顯示勾選的項目；「顯示其他選項」或按住 Shift 按右鍵開完整的。",
                "A shorter right-click menu: turn it on in Settings › Right-click menu to see only the items you tick; “Show more options” or Shift+right-click opens the full menu.",
                "簡易右クリックメニュー：設定 › 右クリックメニューでオンにすると、チェックした項目だけが表示されます。「その他のオプションを表示」またはShift+右クリックで完全なメニューが開きます。",
            ),
            (
                "右鍵選單馬上出現，其他程式加的項目也不會再讓視窗沒有回應。",
                "The right-click menu opens instantly, and items added by other apps no longer make the window stop responding.",
                "右クリックメニューがすぐに開き、他のアプリが追加した項目によってウィンドウが応答しなくなることもなくなりました。",
            ),
            (
                "換電腦時可以把設定匯出、匯入（設定 › 匯入與匯出），也可以把檔案總管釘選的資料夾搬過來。",
                "Moving to another PC? Export and import your settings in Settings › Import & export, and bring over the folders pinned in File Explorer.",
                "別のPCへ移行する場合は、設定 › インポートとエクスポート で設定をエクスポート／インポートし、エクスプローラーでピン留めしたフォルダーも引き継げます。",
            ),
            (
                "在側欄把一個釘選的位置拖到另一個的正中間，兩個就組成一個新標籤。",
                "Drag a pin onto the middle of another pin in the sidebar to put both in a new section.",
                "サイドバーでピン留め項目を別のピン留め項目の中央にドラッグすると、両方が新しいセクションに入ります。",
            ),
            (
                "設定 › 起始畫面 多了「新分頁開啟」：新分頁可以固定開「本機」或起始資料夾。",
                "Settings › On startup: choose what new tabs open, such as This PC or your start folder.",
                "設定 › 起動時：新しいタブで開くものを選べます。たとえばPCやスタートフォルダーなどです。",
            ),
            (
                "依名稱排序改成和檔案總管一樣，數字照大小排（2 在 10 前面）。",
                "Sorting by name now matches File Explorer, with numbers in order (2 before 10).",
                "名前による並べ替えがエクスプローラーと同じになり、数字が順序どおりに並ぶようになりました（2 が 10 より前）。",
            ),
            (
                "開了「隱藏的項目」時，受保護的系統檔和檔案總管一樣不列出。",
                "With Hidden items on, protected system files stay hidden, just like in File Explorer.",
                "「隠し項目」をオンにしても、エクスプローラーと同様に、保護されたシステムファイルは表示されません。",
            ),
            (
                "拖曳側欄或雙欄分隔線時，畫面不再撕裂、晃動。",
                "No more tearing or wobbling while dragging the sidebar or the dual pane divider.",
                "サイドバーや2ペインの境界線をドラッグする際の、画面のちらつきや揺れがなくなりました。",
            ),
        ],
    },
    Release {
        version: "0.2.5",
        items: &[
            (
                "快速預覽的按鍵可以改（設定 › 快速鍵，預設空白鍵）；快速連按兩下空白鍵回上一層。",
                "Change the quick preview key in Settings › Shortcuts (Space by default); press Space twice quickly to go up a level.",
                "クイックプレビューのキーは設定 › ショートカットキーで変更できます（既定はSpace）。Spaceをすばやく2回押すと1つ上の階層に移動します。",
            ),
            (
                "檔案清單上方那一排可以收起來：按它下緣中間的小箭頭。",
                "Hide the row above the file list with the small arrow under it.",
                "ファイル一覧の上にある行は、その下の小さな矢印で非表示にできます。",
            ),
            (
                "設定 › 檔案瀏覽：選雙欄打開時第二欄開在哪裡，也可以讓側欄的磁碟不顯示容量。",
                "Settings › Browsing: choose where the second pane opens, or hide the free space under sidebar drives.",
                "設定 › 参照：2 つ目のペインを開く位置を選んだり、サイドバーのドライブの下に表示される空き容量を非表示にしたりできます。",
            ),
            (
                "設定 › 起始畫面：開啟時可以固定開某幾個資料夾（像 Chrome 的起始畫面），或繼續上次的分頁。",
                "Settings › On startup: always open a set of folders (like Chrome's startup pages), or pick up where you left off.",
                "設定 › 起動時：常に決まったフォルダーのセットを開く（Chromeの起動ページのように）か、前回の続きから再開するか選べます。",
            ),
            (
                "側欄「磁碟」下面多了「網路」：和檔案總管一樣列出網路上的電腦和裝置，點兩下看分享的資料夾。",
                "New “Network” under Drives in the sidebar: the computers and devices on your network, like File Explorer; open a computer to see its shared folders.",
                "サイドバーの「ドライブ」の下に「ネットワーク」が追加されました。エクスプローラーのようにネットワーク上のコンピューターとデバイスが表示され、コンピューターを開くと共有フォルダーを確認できます。",
            ),
            (
                "手機接上電腦（USB 選「傳輸檔案」）後出現在側欄「磁碟」和「本機」頁，可以直接瀏覽、複製和刪除裡面的檔案。",
                "Phones connected with USB (choose “File transfer”) now appear under Drives and on This PC, so you can browse, copy and delete their files.",
                "USBで接続したスマートフォン（「ファイル転送」を選択）が、ドライブと「PC」に表示されるようになりました。ファイルの参照、コピー、削除ができます。",
            ),
            (
                "側欄的「本機」前面多了箭頭，可以把底下的磁碟和手機收起來。",
                "This PC in the sidebar now has an arrow that tucks away the drives and phones under it.",
                "サイドバーの「PC」に矢印が付き、その下のドライブやスマートフォンを折りたためるようになりました。",
            ),
            (
                "沒裝壓縮軟體時，壓縮檔改用自己的圖示，不再長得像資料夾。",
                "Without an archive program, archives get their own icon instead of looking like folders.",
                "アーカイブプログラムがない場合、アーカイブはフォルダーのような見た目ではなく、専用のアイコンで表示されます。",
            ),
            (
                "在其他程式（例如 LINE）的選檔視窗裡改的排序和檢視，下次打開還在。",
                "Sorting and view changes made in another app's file dialog (LINE, for example) are now remembered.",
                "別のアプリ（LINEなど）のファイルダイアログで行った並べ替えと表示の変更が、次回も保持されるようになりました。",
            ),
        ],
    },
    Release {
        version: "0.2.4",
        items: &[
            (
                "側欄「磁碟」多了「本機」：一頁列出所有磁碟和剩餘空間，也可以在 設定 › 檔案瀏覽 當作起始位置。",
                "New “This PC” under Drives in the sidebar: all your drives and their free space on one page. It can be your start folder (Settings › Browsing).",
                "サイドバーの「ドライブ」の下に「PC」が追加されました。すべてのドライブと空き容量を1ページで確認できます。起動時のフォルダーにも設定できます（設定 › 参照）。",
            ),
            (
                "側欄可以收合成只剩圖示：按側欄右緣的小箭頭或 Ctrl+B；圖示大小在 設定 › 文字與語言 調整。",
                "Collapse the sidebar to icons with the small arrow on its right edge or Ctrl+B; set the icon size in Settings › Text & language.",
                "サイドバーは、右端の小さい矢印またはCtrl+Bでアイコンだけに折りたたむことができます。アイコンのサイズは、設定 › テキストと言語で設定できます。",
            ),
            (
                "視窗右下角可以直接切換大圖示、清單、詳細資料；要放哪幾個在 設定 › 檔案瀏覽 選。",
                "Switch between Large icons, List and Details from the bottom right corner; choose which buttons appear in Settings › Browsing.",
                "右下から大アイコン、一覧、詳細を切り替えられます。表示するボタンは「設定 › 参照」で選択してください。",
            ),
            (
                "詳細資料檢視的「大小」欄可以連資料夾的大小一起寫：打開「檢視 › 顯示 › 資料夾大小」。",
                "The Size column in Details view can show folder sizes too: turn on View › Show › Folder sizes.",
                "詳細表示の「サイズ」列にはフォルダーのサイズも表示できます。「表示」 › 「表示」 › 「フォルダーのサイズ」をオンにしてください。",
            ),
            (
                "清單多了「備註」欄：按右鍵「新增備註…」寫自己看的說明（不改檔名和內容）；要顯示哪些欄在 設定 › 清單欄位 選。",
                "A new Notes column: right-click › Add note… to describe files without renaming them. Choose which columns show in Settings › List columns.",
                "新しい「メモ」列を追加しました。右クリック › メモを追加…から、ファイル名を変更せずに説明を付けられます。表示する列は設定 › 一覧の列で選べます。",
            ),
            (
                "右鍵「新增」的檔案直接改名；剛新增的按 Ctrl+Z 就刪掉；可以拖到資料夾捷徑上，放進它指向的資料夾。",
                "Items made with right-click › New can be named right away, Ctrl+Z removes a just-created item, and you can drop files onto a folder shortcut.",
                "右クリック › 新規作成 で作った項目はその場で名前を付けられ、Ctrl+Zで作成したばかりの項目を削除できます。また、フォルダーのショートカットにファイルをドロップできます。",
            ),
            ("拖曳側欄寬度時不再出現殘影。", "No more smeared leftovers while dragging the sidebar wider or narrower.", "サイドバーの幅をドラッグで変更する際に、残像が残らなくなりました。"),
        ],
    },
    Release {
        version: "0.2.3",
        items: &[
            (
                "介面多了简体中文（照大陆的用語），在 設定 › 文字與語言 選；简体中文的 Windows 預設就用它。",
                "The interface now comes in Simplified Chinese (with mainland wording) too: pick it in Settings › Text & language. Simplified Chinese Windows uses it by default.",
                "インターフェイスに簡体字中国語（中国本土の表現）も追加されました。設定 › テキストと言語 で選択できます。簡体字中国語のWindowsでは既定で使用されます。",
            ),
            (
                "設定 › 文字與語言 的「工具列圖示大小」：檔案清單上方那一排按鈕（新增資料夾、剪下、複製…排序、檢視）可以和文字一樣選大小。",
                "“Toolbar icon size” in Settings › Text & language: make the row of buttons above the file list (New folder, Cut, Copy… Sort, View) bigger, just like the text size.",
                "「設定 › テキストと言語」の「ツールバーのアイコンサイズ」：ファイル一覧の上にあるボタンの列（新しいフォルダー、切り取り、コピー… 並べ替え、表示）を、テキストサイズと同様に大きくできます。",
            ),
            (
                "右鍵選單與所有下拉選單換成 Stillfeather 自己的樣子，跟著主題顏色，打開時有展開動畫；右鍵選單的大小在 設定 › 文字與語言 選。",
                "Right-click menus and drop-down menus now match Stillfeather's look and your theme, and unfold as they open. Set the right-click menu size in Settings › Text & language.",
                "右クリックメニューとドロップダウンメニューは、Stillfeatherの外観とテーマに合わせて表示され、開くときに展開するアニメーションが付きました。右クリックメニューのサイズは設定 › テキストと言語で設定できます。",
            ),
            (
                "設定 › 側欄圖示：可以只拿掉「Stillfeather」字樣，左上角的圖示或換上的圖片也能放大縮小、稍微移動位置。",
                "Settings › Sidebar logo: hide just the “Stillfeather” name, and make the logo or your picture bigger or smaller or nudge it into place.",
                "設定 › サイドバーのロゴ：「Stillfeather」の名前だけを非表示にしたり、ロゴや自分の画像を大きく／小さくしたり、位置を微調整したりできます。",
            ),
            (
                "側欄多了「資源回收筒」：看得到原始位置與刪除時間，按「還原」放回原處。",
                "Recycle Bin is now in the sidebar: see where items came from and when they were deleted, and Restore puts them back.",
                "ごみ箱がサイドバーに表示されるようになりました。項目の元の場所と削除日時を確認でき、「元に戻す」で元の場所に戻せます。",
            ),
            (
                "按 Ctrl+P 打幾個字，跳到最近去過或釘選的資料夾；路徑框可以自動完成，~ 是使用者資料夾。",
                "Press Ctrl+P and type a few letters to jump to a recent or pinned folder; the path bar now completes as you type, and ~ is your user folder.",
                "Ctrl+Pを押して数文字入力すると、最近使ったフォルダーやピン留めしたフォルダーへ移動できます。パスバーは入力に合わせて補完されるようになり、~ はユーザーフォルダーを表します。",
            ),
            (
                "搜尋框邊打邊篩選目前的清單，按 Enter 才搜尋子資料夾。",
                "The search box filters the current list as you type; press Enter to search subfolders.",
                "検索ボックスでは、入力に合わせて現在の一覧がフィルターされます。サブフォルダーを検索するにはEnterキーを押してください。",
            ),
            (
                "上一頁／下一頁按鈕按右鍵，列出去過的資料夾。",
                "Right-click Back or Forward to see the folders you've been to.",
                "「戻る」または「進む」を右クリックすると、移動したフォルダーが表示されます。",
            ),
            (
                "右鍵拖曳放開後有選單：複製、移動、建立捷徑，以及 7-Zip、WinRAR 等的解壓縮（拖到原本資料夾的空白處也可以）。",
                "Right-drag and let go for a menu: copy, move, create shortcuts, and the extract commands of 7-Zip, WinRAR and others (even in the same folder's empty space).",
                "右ドラッグして離すとメニューが表示されます。コピー、移動、ショートカットの作成のほか、7-ZipやWinRARなどの展開コマンドも使えます（同じフォルダーの空き領域でも可能です）。",
            ),
            (
                "每個資料夾記住自己的排序（「下載」最新的在最上面）；視窗大小和位置也會記住。",
                "Each folder remembers its sort order (Downloads newest first), and the window's size and position are remembered too.",
                "各フォルダーは並べ替え順（ダウンロードは新しい順）を記憶し、ウィンドウのサイズと位置も記憶されます。",
            ),
            (
                "改名時按 Tab 直接改下一個；輕點空白鍵讓預覽留著。",
                "Press Tab while renaming to go on to the next item; tap Space to keep the preview open.",
                "名前の変更中にTabキーを押すと次の項目へ進みます。Spaceキーを軽く押すとプレビューを開いたままにできます。",
            ),
            (
                "起始資料夾可以自訂（設定 › 起始畫面）。",
                "Choose your own start folder (Settings › On startup).",
                "起動時のフォルダーを自由に選べます（設定 › 起動時）。",
            ),
        ],
    },
    Release {
        version: "0.2.2",
        items: &[
            ("更新後第一次開啟時跳出這個視窗，說明這次更新了什麼。", "The first time you open Stillfeather after an update, this window tells you what changed.", "更新後に初めてStillfeatherを開くと、このウィンドウで変更内容が表示されます。"),
            ("設定 › 意見回報：寫下問題或想要的功能，按「送出」直接寄給開發者，不用填 email。", "Settings › Feedback: describe a problem or a feature you'd like and press Send to email it straight to the developer; no email address needed.", "設定 › フィードバック：問題や希望する機能を記入して「送信」を押すと、開発者に直接メールで送られます。メールアドレスは不要です。"),
            ("搜尋後按搜尋框的 ×、在搜尋框按 Esc，或清空後按 Enter，就回到原本的資料夾。", "After searching, click the × in the search box, press Esc there, or clear it and press Enter to go back to the folder.", "検索後、検索ボックスの×をクリックするか、検索ボックスでEscキーを押すか、入力を消去してEnterキーを押すと、フォルダーに戻ります。"),
        ],
    },
    Release {
        version: "0.2.1",
        items: &[
            ("分頁可以拖到另一個 Stillfeather 視窗的分頁列，例如把獨立視窗的分頁拖回主視窗；選取、排序與上一頁紀錄都還在。", "Drag a tab onto another Stillfeather window's tab bar, for example back from a detached window to the main one; its selection, sorting and history come along.", "タブを別のStillfeatherウィンドウのタブバーにドラッグできます。たとえば、切り離したウィンドウからメインウィンドウに戻せます。選択、並べ替え、履歴も一緒に移動します。"),
            ("圖示類的檢視裡，有相片的資料夾圖示會露出裡面的相片，和檔案總管一樣。", "In icon views, folders with photos show them peeking out of the folder icon, as in File Explorer.", "アイコン表示では、写真のあるフォルダーは、エクスプローラーと同様に、フォルダーアイコンから写真がのぞいて見えます。"),
            ("資料夾已經開在某個分頁時，從其他地方再開它就直接切過去，不會多一個一樣的分頁。", "Opening a folder that's already open in a tab switches to that tab instead of adding a duplicate.", "すでにタブで開いているフォルダーを開くと、重複したタブを追加せず、そのタブに切り替わります。"),
            ("側欄的資料夾拖出側欄，就能複製或移動到清單、桌面或其他程式。", "Drag a folder out of the sidebar to copy or move it to the list, the desktop or another program.", "フォルダーをサイドバーの外にドラッグすると、一覧、デスクトップ、または別のプログラムにコピーまたは移動できます。"),
        ],
    },
    Release {
        version: "0.2.0",
        items: &[
            ("剪貼簿的圖片或文字直接貼成檔案：Win+Shift+S 截圖後，在資料夾按 Ctrl+V 就存成 PNG；網址存成捷徑、文字存成 .txt。", "Paste a picture or text as a file: after Win+Shift+S, press Ctrl+V in a folder to save a PNG; a web address becomes a shortcut, other text a .txt.", "画像やテキストをファイルとして貼り付けます。Win+Shift+Sでキャプチャした後、フォルダーでCtrl+Vを押すとPNGとして保存されます。Webアドレスはショートカット、その他のテキストは.txtになります。"),
            ("側欄「最近使用的檔案」：Windows 記下的、任何程式最近開過的檔案。", "Recent files in the sidebar: the files any program opened lately, from Windows' own list.", "サイドバーの「最近使用したファイル」: Windows自身の一覧に基づく、どのプログラムでも最近開いたファイルです。"),
            ("檔案正在使用中、刪不掉時，說出是哪個程式開著它，可以切換過去或請它結束。", "When a file is in use, Stillfeather says which program has it open, and can switch to it or ask it to close.", "ファイルが使用中のとき、Stillfeatherが開いているプログラムを知らせ、そのプログラムへの切り替えや終了の要求ができます。"),
            ("右鍵「移到新資料夾…」：把選取的項目放進一個新資料夾，按一次 Ctrl+Z 全部復原。", "Right-click › Move to new folder…: put the selected items in a new folder; one Ctrl+Z undoes it all.", "右クリック › 新しいフォルダーへ移動…：選択した項目を新しいフォルダーに入れます。Ctrl+Zを 1 回押すと、すべて元に戻ります。"),
            ("選取資料夾時狀態列顯示它的大小；側欄的磁碟顯示剩餘空間，快滿時變紅色。", "Selecting a folder shows its size in the status bar; drives in the sidebar show free space and turn red when nearly full.", "フォルダーを選択すると、ステータスバーにそのサイズが表示されます。サイドバーのドライブには空き容量が表示され、容量が残り少なくなると赤くなります。"),
            ("側欄可以直接拖曳資料夾：換順序、移到其他標籤，或把子資料夾、磁碟釘選進去；桌面、文件、音樂、影片、OneDrive 等預設就釘選好。", "Drag folders within the sidebar to reorder pins, move them between sections, or pin subfolders and drives; Desktop, Documents, Music, Videos, OneDrive and more are pinned by default.", "サイドバー内でフォルダーをドラッグすると、ピン留めの並べ替え、セクション間の移動、サブフォルダーやドライブのピン留めができます。デスクトップ、ドキュメント、ミュージック、ビデオ、OneDriveなどは既定でピン留めされています。"),
            ("按「上一頁」「下一頁」回到剛才的資料夾時，原本選取的項目和捲動位置都還在。", "Back and Forward return to the items you had selected and where you had scrolled.", "「戻る」と「進む」では、選択していた項目とスクロール位置も復元されます。"),
            ("搜尋框裡的範圍按鈕（寫著目前的範圍）：只搜這個資料夾、含子資料夾或整台電腦。", "The scope button in the search box (it shows the current scope): this folder only, including subfolders, or the whole PC.", "検索ボックスの範囲ボタン（現在の範囲が表示されます）: このフォルダーのみ、サブフォルダーを含む、またはPC全体。"),
            ("「所在位置」欄只在搜尋結果出現，寫成從搜尋起點開始的位置，滑鼠停在格子上看完整路徑。", "The Location column appears only in search results, showing the path from where the search started; hover for the full path.", "「場所」列は検索結果にのみ表示され、検索を開始した場所からのパスが表示されます。フルパスを見るには、ポインターを合わせてください。"),
            ("清單空著時直接寫出原因；篩選後沒有項目時，清單中間就有「清除篩選」。", "An empty list says why; when filters hide everything, “Clear filters” is right in the list.", "一覧が空の場合はその理由が表示されます。フィルターですべて非表示になった場合は、一覧内に「フィルターをクリア」が表示されます。"),
            ("工具列按鈕依情況變灰：沒有選取時不能剪下、複製、刪除，剪貼簿沒有可以貼的東西時不能貼上。", "Toolbar buttons gray out when they can't be used: nothing selected, or nothing to paste.", "使えないツールバーのボタンはグレー表示になります。何も選択していない場合や、貼り付けられるものがない場合などです。"),
            ("設定裡點選主題、文字大小等就馬上看得到效果，按「取消」改回去。", "Settings show their effect as you click (themes, text size and more); Cancel puts things back.", "設定はクリックするとすぐに反映されます（テーマ、文字サイズなど）。「キャンセル」を押すと元に戻ります。"),
            ("Stillfeather 已經開著時從其他地方開資料夾，視窗會跳到最前面。", "Opening a folder from elsewhere brings Stillfeather to the front when it's already open.", "Stillfeatherがすでに開いているときに別の場所からフォルダーを開くと、Stillfeatherが前面に表示されます。"),
        ],
    },
    Release {
        version: "0.1.8",
        items: &[
            ("相片資料夾的詳細資料多出「拍攝日期」「尺寸」「長度」；搜尋可以用 taken:2024-07 依拍攝日期找。", "Photo folders get Date taken, Dimensions and Length columns; search by date taken with taken:2024-07.", "写真フォルダーには「撮影日時」「大きさ」「長さ」列が表示されます。taken:2024-07で撮影日を検索できます。"),
            ("批次重新命名：選多個檔案按 F2，可以尋找取代、加上編號。", "Rename several files at once: select them and press F2 to find and replace or add numbers.", "複数のファイルの名前を一度に変更できます。選択してF2キーを押すと、検索と置換や番号の追加ができます。"),
            ("側欄左上角的圖示可以換成自己的圖片（設定 › 側欄圖示）。", "Use your own picture as the sidebar logo (Settings › Sidebar logo).", "サイドバーのロゴに自分の画像を使えます（設定 › サイドバーのロゴ）。"),
            ("路徑列按 Shift+Enter 只開啟所在的資料夾並選取那個項目，不執行。", "Shift+Enter in the path bar opens the containing folder and selects the item instead of running it.", "パスバーでShift+Enterを押すと、実行する代わりに、その項目を含むフォルダーが開いて項目が選択されます。"),
        ],
    },
];

/// 說明的「新功能」頁列出的版本：不比目前的版本新（還沒發佈的不列），最新的在前面
pub fn up_to(current: &str) -> impl Iterator<Item = &'static Release> + '_ {
    RELEASES.iter().filter(move |r| !crate::update::is_newer(r.version, current))
}

/// 更新後要介紹的版本：比上次開的新、不比目前的新，最新的在前面，最多 `max` 版。
/// 不知道上次開的是哪一版（0.1.8 以前沒有記錄）時只介紹最新的一版。
pub fn since(last: Option<&str>, current: &str, max: usize) -> Vec<&'static Release> {
    let newer = |r: &&Release| last.is_none_or(|l| crate::update::is_newer(r.version, l));
    let limit = if last.is_none() { 1 } else { max };
    up_to(current).filter(newer).take(limit).collect()
}

/// 更新內容視窗的內文：只有一版時一項一行（「• 」開頭）；好幾版時每版先一行版本號、版與版之間空一行。
/// 依介面語言（简体中文由繁體轉換）。最多列 `max_items` 項，回傳內文與還有幾項沒列。
pub fn popup_text(releases: &[&Release], lang: crate::i18n::Lang, max_items: usize) -> (String, usize) {
    use crate::i18n::Lang;
    let mut out = String::new();
    let mut shown = 0;
    let mut hidden = 0;
    let several = releases.len() > 1;
    for r in releases {
        let take = r.items.len().min(max_items.saturating_sub(shown));
        hidden += r.items.len() - take;
        if take == 0 {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        if several {
            out.push_str(r.version);
            out.push('\n');
        }
        let lines: Vec<String> = r.items[..take]
            .iter()
            .map(|(zh, en, ja)| match lang {
                Lang::English => format!("• {en}"),
                Lang::Traditional => format!("• {zh}"),
                Lang::Simplified => format!("• {}", crate::i18n::zhcn::convert(zh)),
                Lang::Japanese => format!("• {ja}"),
            })
            .collect();
        out.push_str(&lines.join("\n"));
        shown += take;
    }
    (out, hidden)
}

/// 這次開啟要不要提示「已更新到 …」：
/// - 記著的版本比現在舊：更新過了。
/// - 沒有記著，但設定檔已經在：從還沒有這個記錄的版本（0.1.8 以前）更新上來。
/// - 全新安裝（還沒有設定檔）、同一版、退回舊版、版本看不懂：不提示。
pub fn should_show(last: Option<&str>, current: &str, had_settings: bool) -> bool {
    match last {
        Some(v) => crate::update::is_newer(current, v),
        None => had_settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_are_newest_first_and_complete() {
        for w in RELEASES.windows(2) {
            assert!(crate::update::is_newer(w[0].version, w[1].version), "{} 要在 {} 前面", w[0].version, w[1].version);
        }
        for r in RELEASES {
            assert!(!r.items.is_empty(), "{} 沒有內容", r.version);
            for (zh, en, ja) in r.items {
                assert!(!zh.trim().is_empty() && !en.trim().is_empty() && !ja.trim().is_empty(), "{} 有一項少了中文、英文或日本語", r.version);
            }
        }
    }

    #[test]
    fn release_notes_read_as_mainland_chinese() {
        // 更新後的新功能不是 tr!，简体中文是整段轉的
        for r in RELEASES {
            for (zh, _, _) in r.items {
                let bad = crate::i18n::zhcn::tests::taiwan_terms_in(&crate::i18n::zhcn::convert(zh));
                assert!(bad.is_empty(), "{}：{zh:?}（{bad:?}，在 src/zhcn_terms.txt 加上大陆的說法）", r.version);
            }
        }
    }

    #[test]
    fn what_to_introduce_after_an_update() {
        let versions = |v: Vec<&Release>| v.iter().map(|r| r.version).collect::<Vec<_>>();
        // 一般更新：只介紹這一版
        assert_eq!(versions(since(Some("0.2.0"), "0.2.1", 3)), ["0.2.1"]);
        // 跳過好幾版：最新的在前面，最多 max 版
        assert_eq!(versions(since(Some("0.1.7"), "0.2.1", 3)), ["0.2.1", "0.2.0", "0.1.8"]);
        assert_eq!(versions(since(Some("0.1.7"), "0.2.1", 2)), ["0.2.1", "0.2.0"]);
        // 還沒發佈的版本不介紹；同一版沒有東西
        assert!(!versions(since(Some("0.2.0"), "0.2.1", 3)).contains(&"0.2.2"));
        assert!(since(Some("0.2.1"), "0.2.1", 3).is_empty());
        // 不知道上次是哪一版：只介紹最新的一版
        assert_eq!(versions(since(None, "0.2.1", 3)), ["0.2.1"]);
        // 這一版沒寫新功能：什麼都不介紹（改在狀態列提示）
        assert!(since(Some("9.0.0"), "9.0.1", 3).is_empty());
        // 說明頁：不列還沒發佈的
        assert!(up_to("0.2.1").all(|r| r.version != "0.2.2"));
        assert_eq!(up_to("0.2.2").next().map(|r| r.version), Some("0.2.2"));
    }

    #[test]
    fn popup_text_in_the_interface_language() {
        let one = Release { version: "1.1.0", items: &[("甲", "Alpha", "アルファ"), ("乙", "Beta", "ベータ")] };
        let two = Release { version: "1.0.0", items: &[("丙", "Gamma", "ガンマ"), ("丁", "Delta", "デルタ"), ("戊", "Epsilon", "イプシロン")] };
        // 只有一版：不寫版本號（標題已經寫了）
        use crate::i18n::Lang;
        assert_eq!(popup_text(&[&one], Lang::Traditional, 10), ("• 甲\n• 乙".to_string(), 0));
        assert_eq!(popup_text(&[&one], Lang::English, 10), ("• Alpha\n• Beta".to_string(), 0));
        assert_eq!(popup_text(&[&one], Lang::Japanese, 10), ("• アルファ\n• ベータ".to_string(), 0));
        let tw = Release { version: "1.2.0", items: &[("新增資料夾的快速鍵", "New folder shortcut", "新しいフォルダーのショートカット")] };
        assert_eq!(popup_text(&[&tw], Lang::Simplified, 10).0, "• 新建文件夹的快捷键");
        // 好幾版：每版一行版本號，版與版之間空一行
        assert_eq!(popup_text(&[&one, &two], Lang::English, 10).0, "1.1.0\n• Alpha\n• Beta\n\n1.0.0\n• Gamma\n• Delta\n• Epsilon");
        // 超過上限：後面的不列，回報還有幾項
        assert_eq!(popup_text(&[&one, &two], Lang::Traditional, 3), ("1.1.0\n• 甲\n• 乙\n\n1.0.0\n• 丙".to_string(), 2));
        assert_eq!(popup_text(&[&one, &two], Lang::Traditional, 2), ("1.1.0\n• 甲\n• 乙".to_string(), 3));
    }

    #[test]
    fn shows_once_after_an_update() {
        assert!(should_show(Some("0.1.8"), "0.1.9", true));
        assert!(should_show(Some("0.1.9"), "0.2.0", true));
        // 同一版、退回舊版：不提示
        assert!(!should_show(Some("0.1.9"), "0.1.9", true));
        assert!(!should_show(Some("0.2.0"), "0.1.9", true));
        // 看不懂的版本：不提示
        assert!(!should_show(Some("dev"), "0.1.9", true));
    }

    #[test]
    fn unknown_previous_version() {
        // 設定檔已經在、卻沒有記著版本：從 0.1.8 以前更新上來
        assert!(should_show(None, "0.1.9", true));
        // 全新安裝：不提示
        assert!(!should_show(None, "0.1.9", false));
    }
}
