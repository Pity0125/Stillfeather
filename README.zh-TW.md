<p align="center"><img src="docs/banner.png" width="100%" alt="Stillfeather：靜靜地，把檔案整理好。免費、開源的 Windows 11 檔案管理器"></p>

<p align="center">
  <a href="https://github.com/Pity0125/Stillfeather/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20x64-b5553a?style=for-the-badge" alt="下載 Windows 版"></a>
</p>
<p align="center">Windows 11 · GPL-3.0 · <a href="README.md">English</a> · <b>繁體中文</b> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">檔案總管做不到的那些小事，放進一個安靜、好看、又很輕的視窗。<br>裝好就接管 <b>Win＋E</b> 和雙擊資料夾；想換回來，取消一個勾選就好。</p>

![Stillfeather 主畫面，左半淺色、右半深色：左欄是品牌提案的文件，右欄是攝影資料夾的縮圖](docs/main-window.png)

<table align="center">
  <tr>
    <td align="center"><b>0.13 秒</b><br><sub>開啟視窗</sub></td>
    <td align="center"><b>0.06 秒</b><br><sub>打開 3.2 萬個項目</sub></td>
    <td align="center"><b>0 %</b><br><sub>閒置時的 CPU</sub></td>
    <td align="center"><b>26 MB</b><br><sub>剛開啟的記憶體</sub></td>
    <td align="center"><b>3.1 MB</b><br><sub>主程式大小</sub></td>
  </tr>
</table>
<p align="center"><sub>都是在實機上實測的，條件與完整數字見<a href="#performance">效能</a></sub></p>

<a name="toc"></a>

## 目次

<table>
  <tr><td align="center">一</td><td><a href="#takeover"><b>接管檔案總管</b></a></td><td>Win＋E、雙擊資料夾、上傳視窗都換成它</td></tr>
  <tr><td align="center">二</td><td><a href="#in-use"><b>檔案被佔用，直接點名</b></a></td><td>哪個程式佔著，一眼看到，勾一勾就關掉</td></tr>
  <tr><td align="center">三</td><td><a href="#dual-pane"><b>左右雙欄</b></a></td><td>兩個資料夾，一個視窗</td></tr>
  <tr><td align="center">四</td><td><a href="#preview"><b>停一下就看到內容</b></a></td><td>不用打開，沒裝 Office 也能看</td></tr>
  <tr><td align="center">五</td><td><a href="#rename"><b>批次重新命名</b></a></td><td>尋找取代、加編號，先看結果再改</td></tr>
  <tr><td align="center">六</td><td><a href="#jump"><b>打字就到</b></a></td><td>邊打邊篩選，Ctrl＋P 快速前往</td></tr>
  <tr><td align="center">七</td><td><a href="#paste"><b>剪貼簿直接變檔案</b></a></td><td>圖片、文字、網址，Ctrl＋V 就存好</td></tr>
  <tr><td align="center">八</td><td><a href="#more"><b>其他省事的小地方</b></a></td><td>資料夾大小、完整右鍵選單、篩選籤…</td></tr>
  <tr><td align="center">九</td><td><a href="#personalize"><b>個人化</b></a></td><td>自己的圖示、主題顏色、大小與快捷鍵</td></tr>
  <tr><td align="center">十</td><td><a href="#performance"><b>效能</b></a></td><td>多快、多省</td></tr>
</table>

<p align="center"><a href="#install">安裝</a> · <a href="#shortcuts">快捷鍵</a> · <a href="#update">更新與解除安裝</a> · <a href="#privacy">隱私與回報</a> · <a href="#build">建置與授權</a></p>

<a name="takeover"></a>

## 一　接管檔案總管

安裝時「**設為預設檔案總管**」預設就是勾好的。勾著的時候：

- 按 **Win＋E**，打開的是 Stillfeather
- 在桌面或其他程式裡雙擊資料夾、磁碟，也用它開
- 瀏覽器的「在資料夾中顯示」、程式的「開啟所在資料夾」，打開它並選好那個檔案
- 它已經開著時，就在新分頁打開；同一個資料夾已經開過就直接切過去，不會疊出一堆視窗

![按 Win+E 打開 Stillfeather；雙擊桌面上的資料夾，在同一個視窗開成分頁](docs/win-e.gif)

想換回 Windows 檔案總管，到設定取消勾選就馬上生效；解除安裝也會自動還原。之後你改用別的檔案管理程式，它也不會搶回去。

再多勾一項「**其他程式開啟或儲存檔案時也用 Stillfeather**」（預設不勾），網頁上傳檔案、「開啟舊檔」「另存新檔」也換成它的精簡視窗，一樣能預覽、拖放、按右鍵。

<p align="center"><img src="docs/takeover.png" width="80%" alt="設定的「Windows 整合」頁：設為預設檔案總管、攔截 Win+E、其他程式開啟或儲存檔案時也用 Stillfeather"></p>

<details>
<summary><b>整合的細節與保險</b></summary>

- 這些設定只改目前使用者，隨時可以在 Stillfeather 的設定（F12）關掉。
- 2026 年 10 月起陸續推出的 Windows 11 更新，讓 Win＋E 直接打開檔案總管（雙擊資料夾不受影響）。所以另有「**攔截 Win+E 按鍵**」（預設開）：背景執行一個沒有視窗的小程式接住 Win＋E。它只看 E 鍵是不是和 Win 鍵一起按，不記錄、也不傳送任何按鍵。以系統管理員身分執行的視窗在最前面時仍會打開檔案總管；有些防毒軟體可能把它當成可疑行為，不想要就取消勾選。
- 開啟／儲存視窗：以系統管理員身分執行的程式、32 位元程式，以及自己加了選項（例如「編碼」下拉選單）的視窗，照常用 Windows 原本的；右上角的「使用 Windows 視窗」隨時可以換回。這個功能會在其他程式裡載入 Stillfeather 的元件，某個程式打開檔案時出現異常就取消勾選。
- 保險：一分鐘內連續三次沒能正常開啟時，Stillfeather 自動改回檔案總管，照樣打開你要去的位置；開著卻沒回應時，也改用檔案總管打開。
- 完全打不開、或安裝資料夾被直接刪掉時：從 [Releases](https://github.com/Pity0125/Stillfeather/releases/latest) 下載 `RestoreExplorer.cmd` 雙擊執行。它只把目前使用者的設定改回來，不會動到你的檔案。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="in-use"></a>

## 二　檔案被佔用，直接點名

刪除、搬移、改名時跳出「檔案使用中」，檔案總管常常只說「在另一個程式中開啟」，剩下的自己猜。Stillfeather 直接告訴你**是哪個程式**，整個資料夾裡的檔案也一起查：

- 只有一個程式：按「切換到」直接跳過去關檔，回來按「重試」
- 好幾個程式：勾選要結束的；或按「略過」，被佔用的先不動、其他照常處理
- 設為預設檔案總管時，桌面上刪除跳出的「檔案使用中」，也會在上面列出是哪個程式

![刪除正在 Excel 裡開著的報價單：對話框指出是 Microsoft Excel，切過去關掉檔案、按重試就刪掉了，再按 Ctrl+Z 拿回來](docs/inuse.gif)

<p align="center"><img src="docs/inuse.png" width="80%" alt="兩個檔案分別被 Word 和 Excel 開著時的對話框，可以勾選要結束的程式"></p>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="dual-pane"></a>

## 三　左右雙欄

按 **Ctrl+\\** 分成左右兩欄，各有自己的分頁和上一頁紀錄。檔案直接拖到另一欄，或按工具列的「複製到另一欄」；搬錯了按 **Ctrl+Z** 就回去。

![兩欄各開各的資料夾，把右欄的相片拖到左欄，再按 Ctrl+Z 搬回原處](docs/dual.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="preview"></a>

## 四　停一下就看到內容

游標停在檔案上，旁邊就出現預覽；**按住空白鍵**放大到中央，放開就收起來（按住時用方向鍵換下一個）。輕點一下空白鍵，放大的預覽就留著。

![游標停在 Word、簡報、PDF 和相片上預覽內容，按住空白鍵放大相片](docs/preview.gif)

| 類型 | 看得到什麼 |
|---|---|
| Word、Excel、PowerPoint、OpenDocument | 段落、表格、投影片，**不需要安裝 Office** |
| PDF | 第一頁與總頁數 |
| 文字與程式碼 | 行號、二十多種語言的語法上色（UTF-8、UTF-16、Big5） |
| 圖片、影片 | 大圖；影片附解析度與長度 |

Office 文件只讀文字和表格，不執行巨集；雲端還沒下載的檔案，不會因為預覽而下載。不想自動跳出來的話，可以在設定改成只按空白鍵，或整個關掉。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="rename"></a>

## 五　批次重新命名

選好多個檔案按 **F2**：尋找取代、加編號（加在前面或後面，起始數字、位數、分隔符號都能調），下面即時對照改名前後，重複的名稱會標出來。按一次 **Ctrl+Z**，全部改回原名。

![選取十張相片按 F2，換上新名稱並加編號，看過對照表後一次改好，再按 Ctrl+Z 全部復原](docs/rename.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="jump"></a>

## 六　打字就到

- **邊打邊篩選**：在搜尋框打字，目前的清單馬上只剩符合的；按 Enter 才照搜尋範圍（這個資料夾、含子資料夾、整台電腦）去找，結果邊找邊出現。
- **快速前往 Ctrl+P**：打幾個字，跳到最近去過或釘選的資料夾（Ctrl+Enter 在新分頁打開）。

![在搜尋框打字即時篩選清單，再按 Ctrl+P 打幾個字跳到另一個資料夾](docs/quick.gif)

<details>
<summary><b>進階搜尋語法</b>（冒號用全形「：」也可以）</summary>

| 寫法 | 意思 |
|---|---|
| `報告 2025` | 檔名同時有這些詞，順序不限 |
| `"年度 報告"` | 完整的詞組（也可以用「」） |
| `-草稿` | 排除檔名有「草稿」的 |
| `*.pdf` | 萬用字元比對整個檔名：`*` 是任意個字，`?` 是一個字 |
| `ext:pdf;docx` | 依副檔名 |
| `size:>100mb`、`size:1mb..10mb` | 依大小（也可以 `<`、`>=`、`<=`；`size:empty` 是空檔案） |
| `dm:today`、`dm:7d`、`dm:2026-11-01..2026-11-20` | 依修改日期（`yesterday`、`thisweek`、`thismonth`、`thisyear`、`2w`） |
| `taken:2024-07`、`taken:thisyear` | 依相片、影片的拍攝日期 |
| `folder:`、`file:` | 只要資料夾／只要檔案 |

範圍用搜尋框裡的按鈕切換。結果依相關性排序，在搜尋框按 ↓ 列出最近 10 次搜尋。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="paste"></a>

## 七　剪貼簿直接變檔案

剛截的圖、網頁上複製的圖片、一段文字或一個網址，在資料夾裡按 **Ctrl+V** 就存成檔案、接著改名，不用先開小畫家或記事本另存。

| 剪貼簿裡是 | 存成 |
|---|---|
| 圖片 | `螢幕擷取畫面 2026-12-06 160212.png` |
| 一個網址 | 網際網路捷徑（例如 `youtube.com.url`），雙擊就打開 |
| 其他文字 | `.txt` 文字檔 |

![把剪貼簿裡的截圖按 Ctrl+V 存成圖片檔，順手改名](docs/paste.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="more"></a>

## 八　其他省事的小地方

- **資料夾大小**：選取資料夾，狀態列直接算出大小和檔案數；打開「檢視 › 顯示 › 資料夾大小」，清單的「大小」欄直接列出每個資料夾多大
- **完整的右鍵選單**：7-Zip、Git、傳送到……直接列出來，不用再按「顯示其他選項」
- **移到新資料夾**：選幾個檔案按右鍵，建資料夾、搬進去、接著改名，一次完成
- **篩選籤**：一鍵只看資料夾、圖片、文件、影音或壓縮檔，每一類都標出數量
- **關掉再開，原樣回來**：雙欄、各欄的分頁和停在哪一頁，都和上次一樣

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="personalize"></a>

## 九　個人化

調成你看得順眼的樣子：左上角放自己的圖示，挑一組喜歡的顏色，字和按鈕大小照自己的眼睛來。

### 左上角換成自己的圖示

預設是一隻貓頭鷹和「Stillfeather」字樣，可以換成公司 logo、印章或任何喜歡的圖片（設定 › 側欄圖示）。

![在設定 › 側欄圖示換上自己的圖片，拿掉「Stillfeather」字樣，再調整大小和位置](docs/logo.gif)

- PNG、JPG、BMP、GIF、ICO 等常見圖片都行，透明背景的 PNG 最好看
- 字樣可以拿掉，讓圖片用整個寬度；大小和位置用按鈕微調，主視窗馬上看得到
- 圖片會縮小後另外存一份，原本的檔案搬走也沒關係；隨時能換回貓頭鷹
- 不想要左上角這一塊，也能整個關掉，讓資料夾往上移

### 八組主題，也能自己配色

米白打底、陶土橘點綴，另有鼠尾草、海港、薰衣草、玫瑰、琥珀、湖水綠、石墨。每一組都有淺色與深色，也能跟著 Windows 切換。想自己配色，開啟「自訂顏色」用色盤挑，旁邊會提示文字清不清楚。側欄、分頁和磁碟的圖示是配合主題畫的簡約版，想要 Windows 的圖示也能換回去。

![八組主題，每一張左半淺色、右半深色：陶土、鼠尾草、海港、薰衣草、玫瑰、琥珀、湖水綠、石墨](docs/themes.png)

### 大小、按法與語言

- 文字、工具列圖示、右鍵選單的大小各自調整
- 每個快捷鍵都能換成自己順手的按法
- 側欄可以新增「進行中」「已完成」之類的標籤，把資料夾拖進去釘選
- 介面有繁體中文、简体中文（大陆用语）與英文

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="performance"></a>

## 十　效能

用 Rust 直接呼叫 Windows API 寫成，沒有任何第三方套件，也不需要 .NET 或其他執行環境。沒事做的時候，它就真的什麼都不做。

**開啟與瀏覽**

| 項目 | 實測 |
|---|---|
| 啟動到看見視窗 | 0.13 秒 |
| 啟動到列出起始資料夾 | 0.2 秒 |
| 打開 System32（4,725 個項目） | 0.03 秒 |
| 打開 WinSxS（32,087 個項目） | 0.06 秒 |
| 讀取 10 萬個檔案的資料夾 | 0.16 秒 |
| 10 萬個項目按名稱排序 | 0.06 秒 |

**搜尋檔名（含子資料夾）**

| 範圍 | 第一次 | 之後 |
|---|---|---|
| 使用者資料夾（約 16 萬項） | 1.2 秒 | 0.2 秒 |
| Windows 資料夾（約 28 萬項） | 3.7 秒 | 0.7 秒 |

第一批結果 0.1～0.16 秒就出現，邊找邊列，隨時可以取消。

**快速預覽**

| 檔案 | 第一次 | 再看一次 |
|---|---|---|
| 1 MB 的程式碼 | 0.07 秒 | 0.001 秒 |
| 1920×1080 的圖片 | 0.16 秒 | 0.001 秒 |
| PDF 第一頁 | 0.8 秒 | 0.001 秒 |

**佔用的資源**

| 項目 | 實測 |
|---|---|
| 閒置 30 秒的 CPU | 0～0.05 % |
| 記憶體（剛開啟） | 26 MB，其中私有記憶體 6 MB |
| 記憶體（打開過大資料夾後） | 40 MB，其中私有記憶體 14 MB |
| 關閉視窗到程式結束 | 0.07 秒 |
| 主程式大小 | 3.1 MB |

<sub>測試環境：Intel Core Ultra 5 245KF、32 GB 記憶體、NVMe SSD、Windows 11 家用版（組建 26200），2026-12-23。電腦、磁碟快取、防毒軟體和檔案內容不同，數字會有差異。大部分項目可以用專案裡的 `perf.ps1` 在你的電腦上重測一次。</sub>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="install"></a>

## 安裝

**系統需求**：Windows 11，64 位元（x64）。不需要 .NET、Office 或其他執行環境。

1. 到 [Releases](https://github.com/Pity0125/Stillfeather/releases/latest) 下載 `StillfeatherSetup.exe`。只有這一個檔案，安裝時不需要網路。
2. 執行後選安裝位置。預設是 `%LOCALAPPDATA%\Programs\Stillfeather`，只裝給目前使用者，不需要系統管理員權限。
3. 勾選想要的項目（設為預設檔案總管、接管開啟／儲存視窗、桌面捷徑、開始功能表），按「安裝」。想先試用又不換掉檔案總管，就取消勾選「設為預設檔案總管」。

已經裝過時直接覆蓋升級，設定與常用位置都會保留。

> [!NOTE]
> 如果 Windows 顯示「Windows 已保護您的電腦」，這是 SmartScreen 對下載量還少或沒有數位簽章的程式的提醒。請先確認檔案是從這個專案的 [Releases](https://github.com/Pity0125/Stillfeather/releases) 頁面下載的，再按「其他資訊」→「仍要執行」。
>
> 少數防毒軟體也可能把還沒有數位簽章的新程式誤判為可疑。每個版本發佈前都會用 [VirusTotal](https://www.virustotal.com) 檢查；遇到誤判歡迎[回報](https://github.com/Pity0125/Stillfeather/issues)。

<details>
<summary><b>命令列安裝（大量部署用）</b></summary>

| 參數 | 說明 |
|---|---|
| `/S` | 靜默安裝，不顯示畫面（和畫面上的預設一樣會設為預設檔案總管） |
| `/D=路徑`（放在最後）或 `--dir 路徑` | 安裝位置 |
| `--no-default-explorer` | 不設為預設檔案總管 |
| `--file-picker` | 其他程式開啟或儲存檔案時也用 Stillfeather（預設不使用） |
| `--desktop` | 建立桌面捷徑（靜默安裝預設不建立） |
| `--no-start-menu` | 不加入開始功能表 |
| `--launch` | 安裝完成後開啟 Stillfeather |

靜默解除安裝：`"…\Stillfeather\Uninstall.exe" /S`。完整參數見 [DEVELOPMENT.md](DEVELOPMENT.md)。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="shortcuts"></a>

## 快捷鍵

按 `F1` 或點右上角的 `?` 查看目前的按鍵（搜尋中按 `F1` 直接打開語法表）。下面是預設值，都可以在設定改。

<details>
<summary><b>展開快捷鍵一覽</b></summary>

| 按鍵 | 功能 |
|---|---|
| Ctrl+T、Ctrl+N | 新增分頁 |
| Ctrl+W、用中鍵點分頁 | 關閉分頁 |
| Ctrl+Tab、Ctrl+Shift+Tab、Ctrl+PgUp／PgDn | 切換分頁 |
| Ctrl+1～8、Ctrl+9 | 跳到第 1～8 個分頁、最後一個分頁 |
| Ctrl+Shift+T | 重新開啟剛關掉的分頁 |
| Ctrl+Shift+PgUp／PgDn、拖曳分頁 | 調整分頁順序 |
| Ctrl+\\ | 切換單欄／雙欄 |
| Ctrl+E、Alt+D | 編輯路徑 |
| Ctrl+P | 快速前往最近去過或釘選的資料夾 |
| Ctrl+F | 搜尋 |
| 搜尋框打字／Enter | 篩選目前的清單／搜尋 |
| 搜尋框按 ↓ | 最近搜尋 |
| 用中鍵點資料夾 | 在新分頁開啟 |
| Alt+←／→／↑、Backspace | 上一頁／下一頁／上一層 |
| F5 | 重新整理 |
| F2 | 重新命名（選多個時是批次重新命名） |
| 改名時按 Tab／Shift+Tab | 接著改下一個／上一個 |
| Delete、Ctrl+D | 刪除到資源回收筒 |
| Shift+Delete | 永久刪除（會先確認） |
| Ctrl+C／X／V | 複製／剪下／貼上 |
| Ctrl+Z | 復原 |
| Ctrl+Shift+C | 複製路徑 |
| Ctrl+Shift+N | 新增資料夾 |
| Alt+Enter | 內容 |
| 按住空白鍵 | 放大預覽，放開就關閉（按住時方向鍵換項目） |
| 輕點空白鍵 | 放大預覽並留著，再按一次或 Esc 關閉 |
| Ctrl+Shift+1～8 | 切換檢視（記在目前的資料夾） |
| F12、Ctrl+, | 設定 |
| F1 | 說明頁 |
| 上一頁／下一頁按鈕按右鍵 | 列出去過的資料夾 |
| 在清單或側欄直接打字 | 跳到名稱開頭相符的項目 |

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="update"></a>

## 更新與解除安裝

Stillfeather 在背景檢查新版（最多每 20 小時一次），有新版時告訴你改了什麼，選「更新」「略過這個版本」或「稍後」。不想收到提醒，可以在 設定 › 關於與更新 關掉。

- 發佈資訊必須有 Stillfeather 的簽章才會被接受，簽章用的私鑰離線保存、不在 GitHub 上；下載的安裝程式還要和發佈資訊裡的大小與 SHA-256 完全相符才會執行。
- 解除安裝：Windows「設定 › 應用程式 › 已安裝的應用程式」找到 Stillfeather。它會把檔案總管的設定改回去，移除程式、捷徑與自己的設定和記錄，**你的檔案完全不受影響**。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="privacy"></a>

## 隱私與回報

- 不收集、也不上傳任何使用資料。平常唯一的連線是向 GitHub 檢查更新，可以關閉。
- 只有在 設定 › 意見回報 按「送出」時，才會把你寫的內容連同 Stillfeather 版本、Windows 版本與介面語言，透過 FormSubmit 服務寄給開發者；不需要、也不會附上你的 email、帳號、電腦名稱、檔案或資料夾名稱。
- 設定與記錄都在你的電腦上：`%LOCALAPPDATA%\Stillfeather`。

遇到問題或想要新功能，最簡單的方式是 設定 › 意見回報，寫好按「送出」就好（Ctrl+Enter 也可以）。擔心沒寄到的話，同一頁的「到 GitHub 回報」會打開 [Issues](https://github.com/Pity0125/Stillfeather/issues) 並先幫你複製內容。

程式意外關閉時，`%LOCALAPPDATA%\Stillfeather\logs` 裡的 `trace.log` 與 `crash.log` 能幫忙找原因（連續當掉而自動改回檔案總管時是 `trace-before-rescue.log` 與 `crash-before-rescue.log`）。記錄檔可能包含資料夾路徑，附上前可以先看過。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="build"></a>

## 建置與授權

在 Windows 上雙擊 `Launch.cmd` 就能建置並啟動（沒有 Rust 時會詢問是否自動安裝）；`BuildSetup.cmd` 產生安裝程式；PowerShell 執行 `.\test.ps1` 執行全部測試。細節見 [DEVELOPMENT.md](DEVELOPMENT.md)，各版本變更見 [CHANGELOG.md](CHANGELOG.md)。

Stillfeather 以 [GNU General Public License v3.0](LICENSE)（或之後的版本）授權：可以自由使用、修改與散布；散布修改過的版本時，也必須以同樣的授權公開原始碼。

<p align="right"><a href="#toc">↑ 回到目次</a></p>
