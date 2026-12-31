# Stillfeather 開發說明

這份是建置、安裝程式、發佈新版本與程式結構的說明；給使用者看的軟體介紹請見 [README.zh-TW.md](README.zh-TW.md)（英文版是 [README.md](README.md)，GitHub 首頁顯示的就是它）。

這是 `Desktop\win11`（C# Windows Forms 雛形）的 Rust 版本，對應需求書第 9 節「Rust／原生 Win32」這個優先候選選型。功能以 C# 版第 2 批為基準；介面改為溫暖的卡片風格（見下方「介面風格」）。

**零第三方套件**：`Cargo.toml` 沒有任何依賴，Win32／Shell API 都以 FFI 直接宣告呼叫。建置時不需要從 crates.io 下載任何東西，也沒有網頁引擎或 .NET 執行環境。

## 開始使用

雙擊 **`Launch.cmd`** 就可以。

第一次執行時還沒有 `app\FeatherFiles.exe`，它會自動執行 `build.ps1`：

1. 如果電腦沒有 Rust，會詢問是否自動安裝。按 `Y` 後，rustup 會裝到你的使用者資料夾（`%USERPROFILE%\.cargo`、`.rustup`）。不需要系統管理員權限，約需下載 150–300 MB。
2. 如果裝有 Visual Studio 的 C++ 工具，就用 MSVC 工具鏈；否則使用自帶連結器的 GNU 工具鏈，不必另外安裝 Visual Studio。
3. 執行 `cargo build --release`，把執行檔複製到 `app\FeatherFiles.exe`，接著啟動 Stillfeather。

第一次建置約需數分鐘（多半花在下載工具鏈），之後只會重新編譯有變更的部分。之後再雙擊 `Launch.cmd` 時，如果 `src`、`assets`、`Cargo.toml` 或 `build.rs` 比執行檔新，會先自動重新建置再啟動。完整的編譯輸出會寫到 **`build.log`**；建置失敗時，把這個檔案交給 Claude 就能據此修正。

也可以在 PowerShell 手動執行：

```powershell
.\build.ps1          # 沒有 Rust 時會詢問是否安裝；加 -Yes 則不詢問
.\test.ps1           # 核心邏輯單元測試與 Win32 結構版面檢查
```

如果 PowerShell 不允許執行腳本，改用 `powershell -ExecutionPolicy Bypass -File .\build.ps1`。

可以把資料夾或檔案路徑當參數傳給 `Launch.cmd` 或 `app\FeatherFiles.exe`。傳入檔案路徑時，會開啟它所在的資料夾並選取該檔案。是檔案還是資料夾只在本機硬碟、隨身碟與 RAM 磁碟上先檢查（`fs::on_local_drive`）；網路位置（UNC、對應的網路磁碟機）與光碟機離線時連檢查都要等到 SMB 逾時（約 20 秒），在介面執行緒上檢查會讓整個視窗凍住，所以先當資料夾開、在背景讀取（顯示「正在讀取資料夾…」），讀的時候發現是檔案再改開它所在的資料夾並選取（`App::navigate_or_reveal`、`fs::read_dir_or_file`，只碰那個位置一次）。路徑列輸入網路位置也一樣。`--open-home` 會開首頁（設為預設檔案總管時 Win+E 用它；已經開著就開新分頁）。

**已經開著時把視窗拉到前面**（`util::bring_to_front`）：Windows 只讓前景程式、它啟動的程式或最後收到輸入的程式切換前景，其他時候 `SetForegroundWindow` 只會讓工作列的按鈕閃。已經開著的 Stillfeather 收到另一個程序轉來的開啟要求時常常不符合這些條件（以前就是只有工作列的圖示在閃，要自己點）。所以：(1) 轉交要求的新程序（使用者剛從檔案總管、桌面或其他程式開啟的，有權限）在主視窗收下要求後，由它把主視窗拉到前面（`instance::send_to`，原本只呼叫 `AllowSetForegroundWindow`）；(2) 主視窗收到後自己也拉一次，`SetForegroundWindow` 沒有成功時暫時把輸入佇列接到前景視窗的執行緒（`AttachThreadInput`）再試；(3) 縮到最小時先還原，開著強制回應的對話方塊（設定、確認…）時拉的是那個對話方塊（`GetLastActivePopup`，同 Alt+Tab）。前景是系統管理員權限的程式時 Windows 不讓接輸入佇列，那時仍只會閃。「在資料夾中顯示」與 Win+E 也用同一個方法。已經開著的 Stillfeather 5 秒內沒有回應（例如卡在其他程式加進 Windows 的擴充功能）時，改用 Windows 檔案總管開這次要開的位置（`rescue::open_in_explorer`），不會什麼都打不開；救援只算當掉的次數，卡住不會觸發。這時 Stillfeather 可能仍是預設檔案總管，所以明確用系統的 `open` 動詞開（Stillfeather 只新增自己的動詞並設為預設，沒有改 `open`）：用預設動詞會又啟動 Stillfeather、再等它沒有回應，一直循環；首頁開「本機」。

## 安裝程式（setup.exe）與上架

雙擊 **`BuildSetup.cmd`**（或執行 `.\build.ps1 -Setup`）會先建置 Stillfeather，再產生安裝程式 **`dist\StillfeatherSetup.exe`**。安裝程式只有一個檔案，Stillfeather 本身就嵌在裡面，不需要網路，也不需要其他檔案。

### 安裝

1. 選擇安裝位置：已經裝過時是原本的位置，否則預設 `C:\Program Files\Stillfeather`（WPS 等程式的沙箱只能啟動這類位置的程式；需要系統管理員權限）。靜默安裝沒有指定位置、也沒有管理員身分時，仍裝到 `%LOCALAPPDATA%\Programs\Stillfeather`。可以直接輸入，或按「瀏覽…」選資料夾；選的資料夾不叫 Stillfeather 時，會在底下建一個 `Stillfeather` 資料夾，不會把檔案散在別的資料夾裡。不能裝到磁碟根目錄或 Windows 資料夾。
2. 選項：**設為預設檔案總管**（Win+E 與開啟資料夾都改用 Stillfeather，預設勾選）、**其他程式開啟或儲存檔案時也用 Stillfeather**（網頁上傳、開啟舊檔、選擇資料夾，**預設不勾**；之前選過的照原本的選擇，見「其他程式的開啟檔案視窗」）、建立桌面捷徑、加入開始功能表。
3. 選到需要權限的位置（例如 `C:\Program Files`）時，Windows 會詢問是否允許；只有寫入、刪除程式檔案那一步以系統管理員身分執行（`--files-only`），登錄與捷徑由原本的一般權限程序寫在目前使用者底下，裝好後開啟的 Stillfeather 仍是一般權限。解除安裝同理。
3-1. **搬到 Program Files**（`ops::move_offer`、`ops::move_install`）：已經裝在 Program Files 以外時，更新或手動執行安裝程式會先顯示說明頁，「搬過去」或「留在原位置」（寫 `HKCU\Software\Stillfeather\KeepInstallDir`，之後更新不再問；手動執行仍會問）。搬的順序：先寫新位置的檔案（失敗就維持原狀、開回舊的），再把 Windows 整合改回（預設檔案總管、開啟檔案視窗、Win+E 啟動項），寫登錄、捷徑（工作列釘選改指到新位置），最後刪舊的程式檔案。Windows 整合保持關閉，由使用者到設定重新打開。
4. 安裝內容：`Stillfeather.exe`、`StillfeatherPicker.dll`（「其他程式開啟或儲存檔案時也用 Stillfeather」的取代元件，在設定開啟前不會被使用）、`Uninstall.exe`、開始功能表與桌面捷徑、「設定 › 應用程式 › 已安裝的應用程式」裡的項目（名稱、圖示、版本、大小、解除安裝命令）。
5. 已經裝過時，預設位置就是原本的位置，直接覆蓋升級；Stillfeather 正在執行會先請它關閉。關閉後 `Stillfeather.exe` 還是被占用（例如其他程式裡還開著 Stillfeather 的選擇器）時，先把它改名成 `Stillfeather.exe.old-<時間>` 讓出位置（Windows 允許改名執行中的 exe，和取代元件的作法相同），再寫入新的；改名的舊檔在它結束後，由主程式下次啟動、下次安裝或解除安裝刪掉（`install::old_exe_name`）。解除安裝時刪不掉的 exe 移到暫存資料夾，安裝資料夾才刪得乾淨。

畫面跟隨 Windows 的淺色／深色模式，用與 Stillfeather 相同的米白／深灰配色、草書字樣與圓角按鈕，依每個螢幕的 DPI 縮放。鍵盤：Tab／Shift+Tab 移動、空白鍵切換勾選、Enter 安裝、Esc 取消。

### 預設檔案總管

只改目前使用者的登錄（`HKEY_CURRENT_USER\Software\Classes`），不需要系統管理員權限，也不影響其他使用者：

- **Win+E**：`CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command` 改成 `Stillfeather.exe --open-home`（並加上空的 `DelegateExecute`）。Stillfeather 已經開著時，Win+E 會在新分頁開首頁，就像檔案總管每次開新視窗；已經有分頁開著首頁就切過去。
- **開啟資料夾與磁碟**（桌面、檔案總管或其他程式裡雙擊資料夾）：`Directory\shell` 與 `Drive\shell` 的預設動詞改成新增的「以 Stillfeather 開啟」。Windows 原本的「開啟」動詞不動，右鍵選單裡仍然可以選。
- **指定用 explore 動詞開資料夾的程式**：Electron 的 `shell.openPath`（GitHub Desktop 的「在檔案總管中顯示」、很多 Electron 程式的「開啟資料夾」）走 Chromium 的 `ui::win::OpenFolderViaShell`，明確用 `explore` 動詞，不看預設動詞，原本一定開 Windows 檔案總管。而且它還指定類別 `folder`（`SEE_MASK_CLASSNAME`，以 `SEE_MASK_IDLIST` 傳位置）：Windows 只看 `Folder\shell` 底下的動詞，`Directory`、`Drive` 底下的不會被找到（0.2.1 開發中第一版只加了這兩個，GitHub Desktop 仍開 Windows 檔案總管）。所以 `Directory\shell`、`Drive\shell`、`Folder\shell` 三個底下都加 `explore\command`（同一個命令；前兩個給沒有指定類別的程式），並加 `ProgrammaticAccessOnly`（只給程式呼叫，不出現在右鍵選單）。系統的 `Folder\shell\explore\command` 有 `DelegateExecute`（檔案總管的 COM 元件，比命令優先；HKCR 合併 HKCU 與 HKLM 時是逐值合併），所以和 Win+E 一樣在 HKCU 寫一個空的 `DelegateExecute` 蓋過，命令寫好之後才寫（`install::folder_explore_command_key`）；`Folder` 底下其他動詞（含 `open`）與預設動詞都不動。這些值可能是另一套檔案管理程式設的，所以和預設動詞一樣先備份、改回時還原（`install::shared_values`；空的 `DelegateExecute` 只在命令是 Stillfeather 時才算我們的）。`Folder` 也包含虛擬資料夾：其他程式用 explore 開本機、控制台、資源回收筒時，交來的參數是 `::{CLSID}` 這類名稱，啟動時解析（`rescue::hand_off_virtual_folders`），是檔案系統裡的資料夾（`shell:downloads` 等）就照常開，其他用 `open` 動詞交還 Windows 檔案總管，全部交出去了就不開視窗。`open` 動詞還是不動：救援與交還虛擬資料夾時要靠它開 Windows 檔案總管。0.2.1 之前設的預設檔案總管沒有這一項，主程式啟動時發現預設檔案總管是 Stillfeather 但沒有完整接手 explore（三個命令都是 Stillfeather、`Folder` 底下的 `DelegateExecute` 是空值，`shellreg::explore_registered`）就補上（用登記的那一份），結果記在 trace.log。`RestoreExplorer.cmd` 也會還原它。
- **WPS 的沙箱**：WPS 的 `ksandbox.dll` 據 WPS 論壇使用者的測試（我們沒有驗證），只讓 WPS 啟動自己的資料夾、`Program Files`、`Windows` 底下的程式，所以裝在使用者資料夾的 Stillfeather 從 WPS「打開文件所在位置」啟動時，會跳「無法存取指定的裝置、路徑或檔案」。檔案總管不受影響，是因為它由 COM（`DelegateExecute`）啟動，不是 WPS 建立的程序。要從程式根治，得讓 Stillfeather 也註冊 COM 本機伺服器（`DelegateExecute`＋`LocalServer32`，32、64 位元兩邊），牽動接管、解除安裝與救援，還沒做；目前的解法是預設裝到 `Program Files`，舊的安裝在更新時詢問要不要搬。
- **命令列的路徑**：程式給的資料夾路徑結尾有反斜線又加了引號（`"D:\"`、`"C:\repo\"`）時，照 Windows 的拆法 `\"` 是字面的引號，參數變成 `D:"`；開始處理前把結尾的引號改回反斜線（`paths::clean_arg`）。
- 覆寫其他程式（例如另一套檔案管理程式）設定過的值之前會先備份到 `HKCU\Software\Stillfeather`，改回時還原；原本沒有的值與機碼會刪除，不留空機碼。
- 之後也可以在 Stillfeather 的「設定」切換「設為預設檔案總管（Win+E 與開啟資料夾）」，立即生效。
- **預設開啟**：使用者的選擇記在 `HKCU\Software\Stillfeather` 的 `DefaultExplorer`（`1` 開、`0` 關）；沒有這個值表示沒選過，視為開啟。安裝程式的選項（預設勾選）與設定的切換都會寫入它。主程式啟動時依它處理（`install::default_fm_on_start`，有單元測試）：
  - 沒選過：已經有一份 Stillfeather 是預設檔案總管（例如安裝版）就只記下「開」，不搶它的；否則把這一份設為預設（所以開發版、沒有經過安裝程式的使用者也是開啟的）。
  - 開：登記的那一份 Stillfeather 程式不見了（被移走或刪掉）才改成這一份；預設已經是別的檔案管理程式時不搶回來。
  - 關：不動。
  - 從舊版（還沒有記下選擇）更新時，安裝程式照目前的狀態記下選擇，當初沒勾的使用者不會被改成預設。

### 在資料夾中顯示（瀏覽器的下載等）

瀏覽器下載清單的「在資料夾中顯示」、各種程式的「開啟所在資料夾」用的是 `SHOpenFolderAndSelectItems`。它先在 Windows 的殼層視窗清單（`IShellWindows`，檔案總管的每個視窗都登記在這裡）找正在顯示那個資料夾的視窗；找不到就用預設動詞開啟資料夾（Stillfeather 是預設檔案總管時開的是 Stillfeather，但只收到資料夾），再一直等清單裡出現那個資料夾的視窗，等到逾時為止。Stillfeather 原本不在清單裡，所以檔案不會被選取、每次都要等逾時（越點越慢），排隊中的要求還會一個接一個重新開啟視窗。

`src/win/shellwin.rs` 的做法和 Files（files-community/Files 的 `src/Files.App.Launcher/OpenInFolder.cpp`，實際發行、在 Windows 10／11 可用）相同：

- **登記**：主視窗（不是選擇器）開著時，以作用中分頁顯示的資料夾登記到殼層視窗清單：`RegisterPending` → `Register` → `OnNavigate`，`SWC_BROWSER`。換分頁、換資料夾時以 `OnNavigate` 更新；到首頁、搜尋結果時保留上一個資料夾（不必一直取消又重新登記；要選取的檔案不在作用中的資料夾時照一般的開啟要求處理），關閉視窗時取消。只有 Stillfeather 是預設檔案總管時才登記，不是的話「在資料夾中顯示」照常用 Windows 檔案總管；在設定切換預設檔案總管時立即重新確認。
- **位置的格式**：資料夾的 PIDL 位元組陣列（`VT_ARRAY | VT_UI1`，同 `InitVariantFromBuffer`，Windows 自己用的格式）。第一版傳路徑字串（`VT_BSTR`），登記看起來成功，但 Windows 找不到這個視窗：每次都等到逾時、不會選取。
- **登記的視窗**：登記執行緒自己的隱藏視窗（同 Files：`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`、隱形、從不顯示、沒有父視窗），**視窗、物件與登記都在同一個執行緒**。第二版登記的是主視窗（屬於介面執行緒），`RegisterPending` 與 `Register` 的編號也配對，但 Windows 從來沒有找上它（記錄裡沒有任何呼叫）。`IWebBrowserApp::get_HWND` 與 `IOleWindow::GetWindow` 回答主視窗；隱藏視窗被啟用時（Windows 把找到的視窗拉到前面）改成把主視窗拉到前面。
- **配對與自我檢查**：`RegisterPending` 與 `Register` 是同一次登記的前後兩半，`Register` 以視窗所屬的執行緒（`GetWindowThreadProcessId`）找到先前的 `RegisterPending`；兩次拿到的編號相同就是配對成功，不同時取消準備中的那一筆，位置靠 `OnNavigate`。每次登記與換位置之後，用 Windows 自己找視窗的參數（`FindWindowSW`，`SWC_BROWSER`、`SWFO_INCLUDEPENDING | SWFO_NEEDDISPATCH`；見 ReactOS 的 `shdocvw/winlist.cpp` 的 `WinList_FindFolderWindow`）找一次，結果寫進記錄。
- **兩種識別碼**：位置的識別碼（PIDL）有兩種取得方式，同一個路徑得到的可能不同：`SHParseDisplayName`（Stillfeather 原本用的、PowerShell 與多數程式）與桌面資料夾的 `IShellFolder::ParseDisplayName`、路徑結尾加 `\`（Chrome、Edge 的「在資料夾中顯示」，見 Chromium 的 `chrome/browser/platform_util_win.cc`）。Windows 比對位置時把不同的識別碼當成不同的資料夾：診斷腳本從 PowerShell 呼叫 `SHOpenFolderAndSelectItems` 時 8 毫秒就選取了檔案，三秒後瀏覽器的呼叫卻找不到同一個視窗、改用預設動詞重新開啟。所以兩種不同時（逐位元組比較），各用一個隱藏視窗登記（記錄裡標「〔Chrome 格式〕」的那一份）；相同時只登記一份。啟動時的交接也一樣。
- **呼叫者**：每次有其他程序呼叫進來，記下它的執行檔名稱與程序編號（`CoGetCallerTID`）；啟動時的交接也記下啟動這個程序的程式（父程序）。看得出瀏覽器有沒有找上 Stillfeather。
- **啟動時的交接**（`shellwin::Handshake`，同 Files 的啟動程式）：資料夾還沒有人登記時，Windows 用預設動詞啟動 Stillfeather，等新程序閒下來（開始等候輸入）後找視窗。主視窗的登記要等資料夾讀好才做（啟動後約 0.2 秒），已經開著 Stillfeather 時新程序把位置交給原本的程序就結束，都趕不上（記錄裡自我檢查找得到，瀏覽器卻從來沒有呼叫進來）。所以由其他程式（父程序不是檔案總管）以單一資料夾啟動、Stillfeather 是預設檔案總管時，新程序在開始處理訊息之前，先在主執行緒登記一個隱藏視窗，最多等 0.5 秒選取（收到後再等 0.1 秒收齊）。收到就改成開啟那個檔案（開它所在的資料夾並選取）；沒有收到就照常開資料夾。交給原本的 Stillfeather 時再多等 10 秒，晚到的選取也轉過去。由檔案總管啟動（雙擊資料夾等）時不交接，不必等。這時還沒把位置交給已經開著的 Stillfeather，所以碰那個位置的檢查（是不是資料夾）放在最後：先看父程序與是不是預設檔案總管（不碰磁碟），網路位置（UNC、`GetDriveTypeW` 是 `DRIVE_REMOTE` 的對應磁碟機）與光碟機也不交接，只交接本機硬碟、隨身碟與 RAM 磁碟上的資料夾。離線的網路磁碟或 NAS 若照樣檢查，會卡到 SMB 逾時（數十秒），使用者什麼都看不到；不交接時照常交給主視窗在背景讀取（顯示讀取中，見上面「傳入檔案路徑」）。
- **檔案總管重新啟動**：殼層視窗清單在 explorer.exe 裡，跟著不見。主視窗收到 `TaskbarCreated` 時重新取得清單再登記；登記失敗時也會重新取得一次。
- **介面**：和 Files 相同：`IWebBrowserApp`（也是 `IUnknown`、`IDispatch`、`IWebBrowser`；`get_Application`／`get_Document` 等回答物件本身）、`IServiceProvider`（不管要哪一個服務，都照要的介面回答）、`IShellView`（也是 `IOleWindow`）。沒有 `IShellBrowser`、`IFolderView`。`Quit` 不關閉主視窗。
- **選取**：Windows 呼叫 `IShellView::SelectItem`，給的是相對於資料夾的子項目識別碼（也接受完整的識別碼）；換成完整路徑後轉給介面執行緒，在作用中的那一欄選取並把視窗拉到前面。清單上還沒有這個檔案（剛下載好、自動重新整理還沒更新到）時重新讀取資料夾再選取；要選取的檔案不在作用中的資料夾時照一般的開啟要求處理。
- **執行緒**：登記與這些物件都在自己的執行緒（STA，有訊息迴圈）：呼叫 explorer.exe 可能要等，檔案總管沒有回應時也不會卡住介面。關閉時最多等 0.5 秒取消登記。
- **記錄**：每一步（含 HRESULT 與編號）、其他程式呼叫了哪些介面與方法（每種最多記 5 次）、選取的結果都寫進記錄資料夾的 `shell-windows.log`（開發版在 exe 旁；安裝版在 `%LOCALAPPDATA%\Stillfeather\logs`），超過 128 KB 時從頭寫。「在資料夾中顯示」沒有作用時先看這個檔案：有沒有「Register」、編號有沒有配對、自我檢查有沒有找到登記的視窗、有沒有收到 `QueryInterface`／`SelectItem`。
- **診斷**：`DiagnoseShowInFolder.cmd`（執行 `tools\DiagnoseShowInFolder.ps1`）在另一個程序裡列出殼層視窗清單、用四種參數呼叫 `FindWindowSW` 找「下載」資料夾的視窗，再比較三種方式取得的資料夾識別碼（`SHParseDisplayName`、Chrome 用的桌面 `ParseDisplayName`、Firefox 用的 `ILCreateFromPath`），以兩種識別碼呼叫 `FindWindowSW`，再以和 Chrome 相同的參數呼叫 `SHOpenFolderAndSelectItems` 並計時，最後附上 `shell-windows.log` 的最後幾行，結果寫到桌面的 `Stillfeather-ShowInFolder.txt`。和 `shell-windows.log` 一起看：另一個程序找不找得到 Stillfeather、找到之後有沒有呼叫進來。
- **關掉**：環境變數 `STILLFEATHER_SHELLWINDOWS=off`（偵錯用）。

### 攔截 Win+E（新版 Windows 11）

2026 年 10 月起，Windows 11 25H2／26H2（組建 26200／26300）陸續以功能旗標推出新的 Win+E：直接開 Windows 檔案總管，**不看**上面那個 `opennewwindow` 命令，所以登錄的方式對 Win+E 沒有作用（開啟資料夾不受影響；還沒拿到新行為的電腦照舊有效）。Directory Opus、RustyFiles 等也都改成攔截按鍵。

- **選項**：設定裡「設為預設檔案總管」底下的「攔截 Win+E 按鍵，改開 Stillfeather」，**預設開啟**；只在預設檔案總管是 Stillfeather 時有作用（沒勾預設檔案總管時這個選項停用）。選擇記在 `HKCU\Software\Stillfeather` 的 `WinEHook`（`1` 開、`0` 關，沒有這個值視為開啟）。
- **背景程序** `Stillfeather.exe --win-e`（`src/win/wine.rs`）：沒有視窗、不載入介面，同一使用者、同一工作階段只執行一份。以低階鍵盤攔截（`WH_KEYBOARD_LL`）看到 Win+E（沒有同時按 Ctrl／Alt／Shift）就吃掉，送出一個未指派的按鍵（`vkE8`，避免放開 Win 時跳出開始功能表），再像原本的 Win+E 一樣開 Stillfeather：已經開著就在新分頁開首頁，沒開就以 `--open-home` 啟動。長按只開一次；判斷邏輯在 `feather_core::wine`（有單元測試）。攔截程序只做判斷，開啟交給另一個執行緒，不拖慢鍵盤。
- **啟動與停止**：登入時由 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `Stillfeather`（`"…\Stillfeather.exe" --win-e`）啟動；主程式每次啟動與設定改變時依選項與預設檔案總管啟動、停止或換成正確的那一份（`wine::maintain`），並整理登入啟動命令；背景程序每分鐘確認一次，不再需要就自己結束，否則重新掛上攔截（Windows 會悄悄拿掉逾時的攔截，不會通知；每分鐘重掛，失效最多一分鐘）。安裝程式寫入 exe 前先請它結束（它鎖住 exe），裝好後以一般權限再啟動；解除安裝時結束它並拿掉登入啟動。`build.ps1` 建置前也會結束開發版的背景程序。
- **限制**：以系統管理員身分執行的視窗在最前面時，一般權限的攔截收不到按鍵，Win+E 會開 Windows 檔案總管。防毒軟體可能把鍵盤攔截當成可疑行為（沒有數位簽章時更容易）。

### 桌面的「檔案使用中」（同一個背景程序）

在桌面（Windows 檔案總管）刪除、搬移時，檔案被程式開著，Windows 跳出自己的「檔案使用中」；有些程式（例如 Word）會告訴 Windows 自己的名稱，很多程式不會，那時只寫「檔案已在另一個程式中開啟」。這個功能在它上面蓋一個 Stillfeather 的對話方塊（和 Stillfeather 自己的刪除、搬移用的同一個，`inuse::ask`）：列出是哪些程式、勾選要結束的、略過、全部略過、重試、取消。

- **選項**：設定的「Windows 整合」裡「設為預設檔案總管」底下的「桌面的『檔案使用中』也說出是哪個程式」，**預設開啟**，記在 `HKCU\Software\Stillfeather` 的 `ExplorerInUse`（`1` 開、`0` 關，沒有這個值視為開啟；`shellreg::in_use_choice`）。和攔截 Win+E 共用背景程序：兩個至少開一個（而且預設檔案總管是 Stillfeather）時背景程序才執行，各自的功能依選擇開關（`wine::sync_features`）；設定改了由 `wine::maintain` 送 `WM_RECHECK` 請它馬上重新看，不必等每分鐘的檢查。
- **偵測**：背景程序用 `SetWinEventHook(EVENT_OBJECT_SHOW, WINEVENT_OUTOFCONTEXT)` 看所有最上層視窗出現（`inuse::on_show`；回呼要很快：只看最上層視窗本身，標題用 `InternalGetWindowText`，不送訊息給那個視窗），標題是「檔案使用中」「資料夾使用中」「File In Use」「Folder In Use」（`feather_core::wine::is_in_use_title`）而且屬於 explorer.exe 時，啟動 `Stillfeather.exe --in-use=<視窗代碼>`。同一個對話方塊同時只處理一次。
- **補充說明的程序**（`inuse::run_helper`）：沒有主視窗，依設定建立主題（`app::init_standalone_theme`），對話方塊照樣跟著主題與文字大小。檔案總管的對話方塊是 DirectUI 畫的，沒有一般的按鈕視窗，所以用無障礙介面（`msaa.rs`：`AccessibleObjectFromWindow`、`AccessibleChildren`，`IAccessible` 的名稱、角色、狀態、`accDoDefaultAction`；函式表位置有單元測試）讀出所有文字與按鈕。檔名：對話方塊裡的文字在桌面（自己的與「公用」的，`FOLDERID_Desktop`、`FOLDERID_PublicDesktop`）找得到的那一個；找不到（不在桌面上、在資料夾裡面）、不是真的被鎖住、查不到是哪個程式時什麼都不做，只有檔案總管的對話方塊。按鈕依名稱找（重試／再試一次／Try again、略過／Skip、取消／Cancel；名稱後面可能有快速鍵），「對所有目前項目執行此動作」是唯一的核取方塊（有它才有「全部略過」）。
- **操作**：Stillfeather 的對話方塊以檔案總管的對話方塊為擁有者（蓋在它上面、置中），但**不停用它**（`dialog::Spec::keep_owner_enabled`）：Stillfeather 這邊萬一出問題，檔案總管的照樣能按。結束勾選的程式（`RmShutdown`，同 Stillfeather 自己的）或按「重試」後按檔案總管的「重試」；「略過」按它的「略過」；「全部略過」先勾「對所有目前項目執行此動作」再按「略過」；「取消」按它的「取消」（找不到時送 `WM_CLOSE`）；「切換到」把那個程式拉到前面，檔案總管的對話方塊留著。之後等 0.9 秒：檔案總管的對話方塊關了就結束，還在（還是被佔用，或換成下一個檔案）就再讀一次、再問。檔案總管的對話方塊自己關掉時（例如程式關檔後自動重試成功），Stillfeather 的也跟著關（另一個執行緒每 0.25 秒看一次）。

### 解除安裝

在「設定 › 應用程式 › 已安裝的應用程式」按 Stillfeather 的「解除安裝」，會開啟 Stillfeather 自己的解除安裝程式。確認後它會：

1. 關閉執行中的 Stillfeather 與背景攔截 Win+E，拿掉登入時的啟動。
2. **把預設的檔案總管改回 Windows 檔案總管**（或安裝前的設定），**其他程式的開啟檔案視窗改回 Windows 原本的**。
3. 刪除開始功能表與桌面捷徑、`Stillfeather.exe`、`StillfeatherPicker.dll`、`Uninstall.exe`，安裝資料夾空了就一併刪除（只刪 Stillfeather 自己的檔案，資料夾裡有別的東西就保留）。
4. **刪除下載與產生的資料**：`%LOCALAPPDATA%\Stillfeather`（設定、資料夾檢視記錄、記錄檔、啟動記號、Common Controls 資訊清單、登記用的取代元件；它還載入在其他程式裡而刪不掉時，先移到暫存資料夾）與舊版留下的 `%LOCALAPPDATA%\FeatherFiles`、暫存資料夾裡快速預覽留下的 `FeatherFiles-preview-*` 與更新提醒下載的 `Stillfeather-update`。
5. 移除「已安裝的應用程式」項目與 `HKCU\Software\Stillfeather`。

`Uninstall.exe` 會先把自己複製到暫存資料夾再執行，安裝資料夾裡就沒有執行中的檔案可以整個刪掉；結束後暫存的那一份也會自動刪除。裝在需要權限的位置時，刪除檔案那一步會請你允許。

注意：舊版（0.1.0 與 2026-11-22 最初發佈的 0.1.1）用的 `%LOCALAPPDATA%\FeatherFiles` 也是 C# 雛形的資料夾；在同時有 C# 雛形的電腦上，新版搬走設定或解除安裝後，C# 雛形會回到預設設定。

Stillfeather 打不開、或安裝資料夾被直接刪掉而沒有解除安裝時，見「救援」。

### 命令列（部署工具與商店）

| 參數 | 說明 |
| --- | --- |
| `/S`（也接受 `/SILENT`、`/VERYSILENT`、`/quiet`、`--silent`） | 不顯示畫面；結束代碼 0 成功、1 失敗、3 參數錯誤 |
| `/D=路徑`（最後一個參數，可含空白）、`--dir 路徑` | 安裝位置 |
| `--default-explorer`／`--no-default-explorer` | 設為／不設為預設檔案總管，並記下選擇。靜默安裝沒有指定時和畫面上一樣**設為預設**；`--update` 沒有指定時維持原狀 |
| `--file-picker`／`--no-file-picker` | 其他程式開啟或儲存檔案時也用／不用 Stillfeather。沒有指定時維持使用者原本的選擇；沒選過就是**關閉** |
| `--desktop`／`--no-desktop` | 桌面捷徑（靜默安裝預設不建立） |
| `--no-start-menu` | 不加入開始功能表 |
| `--launch` | 靜默安裝完成後開啟 Stillfeather |
| `--update` | 更新（Stillfeather 的更新提醒使用）：不顯示選項畫面，直接裝到 `--dir` 指定的位置並顯示進度；捷徑與預設檔案總管維持原狀，完成後重新開啟 Stillfeather。和 `/S` 一起用時不顯示畫面 |

靜默解除安裝：`"…\Stillfeather\Uninstall.exe" /S`（已登記在 `QuietUninstallString`）。

### 上架前要準備的

- **程式碼簽章**：見下方「程式碼簽章」。沒有簽章的安裝程式下載後會被 SmartScreen 擋下（「Windows 已保護您的電腦」），也比較容易被防毒誤判；上架到 Microsoft Store 也需要簽章。
- **Microsoft Store（Win32 安裝程式）**：需要可下載的固定網址（HTTPS）、靜默安裝參數（填 `/S`）、「已安裝的應用程式」項目（已提供），以及簽章。
- 版本號碼取自 `Cargo.toml` 的 `version`，會寫進 exe 的版本資訊與「已安裝的應用程式」，也是更新提醒比較新舊的依據。

## 自動更新

裝好的 Stillfeather 會檢查 GitHub Releases 上的最新正式版，有新版時用自己的對話方塊提醒，顯示目前版本、新版本、下載大小與更新說明：

- 讀的是 `https://github.com/Pity0125/Stillfeather/releases/latest/download/update.json`（不是 api.github.com，所以沒有每個 IP 每小時 60 次的限制）與旁邊的 `update.json.sig`。**簽章不正確或沒有簽章就不提醒、不更新**（見「更新資訊的簽章」）。
- **更新**：下載新的安裝程式，核對大小與 SHA-256 都和（已驗證簽章的）`update.json` 相符（目前這一版有數位簽章時，新版也必須有有效的簽章）後才執行。Stillfeather 會先關閉，安裝程式顯示「正在更新」的進度，裝到原本的位置、保留原本的捷徑與預設檔案總管設定，完成後自動重新開啟。失敗時顯示原因，按「關閉」會重新開啟原本那一版。
- **略過這個版本**：這一版不再提醒，有更新的版本時才會再提醒。
- **稍後**：這次執行不再提醒，下次開啟時再說。
- 開啟後約 10 秒在背景檢查，最多每 20 小時一次；Stillfeather 不在前景、或有對話方塊、選單開著時，等可以操作時才跳出來。沒有網路時不會有任何訊息。
- 設定 › 關於與更新的 **「啟動時提醒更新」**（以前是反向的「不要啟用更新提醒」；存的一直是 `UpdateReminders`，舊的選擇照樣保留）取消勾選就關掉自動檢查；上面的 **「檢查更新」** 隨時可以手動檢查（不管之前略過的版本），結果顯示在按鈕旁。找到新版本時按鈕變成重點色的 **「立即更新」**：按下會像「儲存」一樣儲存並關閉設定，接著直接下載更新（不再詢問）；沒按它就關閉設定的話，關閉後跳出更新提醒。
- **「接收 Beta 版更新」**（`UpdateBeta`，預設關閉，沒開時不寫進設定檔）：四段的版本號（`0.2.9.1`）是 Beta 版，三段的是大版本（`feather_core::update::is_beta`）。沒開時照舊讀 `releases/latest`，Beta 版以 pre-release 發佈所以不會被指到；萬一忘了勾，`offer` 也不提醒四段的。開著時先讀 GitHub API 的發佈清單（`api.github.com`，每個 IP 每小時 60 次；不傳任何使用者資料），取版本最新、有附 `update.json` 的那一個（Beta 和大版本一起比），再讀它的 `update.json` 與簽章；清單沒有簽章，只決定讀哪一份。用著 Beta 版的人取消勾選後不會退版，等下一個更新的大版本。在設定裡切換時，剛才「檢查更新」的結果作廢；儲存後馬上再自動檢查一次。
- 沒有安裝、直接從 `app\` 執行的開發版按「更新」時，只會開啟新版的安裝程式，讓你自己選位置。
- 上次檢查的時間與略過的版本記在 `%LOCALAPPDATA%\Stillfeather\update-state.json`（解除安裝時一起刪除）。

### 更新後提示新功能、第一次開啟的小技巧

更新後第一次開啟（主視窗；選擇器、拖出去的視窗不算）時跳出「已更新到 0.2.2」視窗（`App::on_whats_new_timer`，自己的對話方塊，資訊圖示）：內文列出這次加了什麼，跳過好幾版時列出那幾版（`feather_core::whatsnew::since`，最多 3 版、12 項，多的寫「還有 N 項」），依介面語言用中文或英文（`whatsnew::popup_text`）；按「看所有新功能」開說明的「新功能」那一頁（`help::Topic::WhatsNew`，`whats_new_page` 一版一段列出 `whatsnew::RELEASES` 裡不比目前版本新的），按「好」或 Esc 關掉。啟動時先設計時器（約 0.9 秒），等主視窗在前景、沒有在改名、拖曳或其他對話方塊開著、使用者 1.5 秒沒有操作（`ready_for_prompt`，同更新提醒）才跳，不然每 1.5 秒再試。跳出來的那一刻才把這一版記進設定檔的 `LastVersion`（記不進去就不跳）：還沒跳就關掉 Stillfeather、或一直開著設定視窗，下次開啟會再跳一次。這一版在 `RELEASES` 裡沒有段落時改用舊的方式：狀態列右邊顯示「已更新到 0.2.0 · 看看新功能」（取代分頁數；操作結果與進度照常優先），點了開說明的「新功能」、提示收起，這次執行不點就一直留著，下次開啟不再顯示。

- 設定檔記著上次開啟的是哪一版（`LastVersion`，`Settings::last_version`；看不懂就當成沒有）。啟動時（`App::check_whats_new`）和目前的版本不同就記下這一版，再依 `feather_core::whatsnew::should_show` 決定要不要提示：記著的版本比現在舊才提示；沒有記著但設定檔原本就在（從還沒有這個記錄的 0.1.8 以前更新上來）也提示；全新安裝、同一版、退回舊版不提示（有單元測試）。設定檔讀不懂或記不進去時不提示，免得每次開啟都出現。
- 全新安裝另有「三個小技巧」卡片（`App::paint_welcome`）：狀態列上方、清單卡片下面一張卡片（`Layout::welcome`，關掉後清單補滿），標題加三欄，每欄是按鍵小方塊與說明——按住預覽鍵（預設空白鍵）預覽選取的檔案、編輯路徑（照目前的快速鍵，預設 Ctrl+E；沒有快速鍵時寫「路徑列」）輸入路徑或指令、中鍵在新分頁開啟資料夾。刻意只有一張、一次看完，不做好幾步的導覽。右上角 × 關掉（`dismiss_welcome`）就記進設定檔的 `WelcomeTips`（`Settings::welcome_tips`）不再顯示；全新安裝的預設是 true，舊的設定檔沒有這一項時當成 false（已經在用的人不提示，有單元測試）。只在主視窗，選擇器與拖出去的視窗不顯示。
- 發佈新版時記得在 `feather_core::whatsnew::RELEASES` 最前面加上那一版的重點（中文、英文各一句；只挑使用者不看 CHANGELOG 就不會發現的）。跳出的視窗與說明的「新功能」都用它；比目前版本新的不顯示，所以可以邊開發邊寫。有單元測試檢查版本由新到舊、每項中英文都有，以及跳過好幾版時列哪幾版。
- 想在開發版看看跳出的視窗：先把 Stillfeather 完全關掉（開著時按設定的「儲存」會把記憶體裡的 `LastVersion` 寫回去），把設定檔（`%LOCALAPPDATA%\Stillfeather\settings.json`）的 `LastVersion` 改成舊一點的版本（例如 `"0.2.0"`），再開啟、滑鼠停一下。

### 更新資訊的簽章

`update.json` 和安裝程式放在同一個 Release；只靠裡面的 SHA-256 的話，GitHub 帳號被盜時攻擊者可以把兩個一起換掉。所以 `update.json` 另外以**離線保存的私鑰**簽章，公鑰在建置時嵌進 Stillfeather：

- **演算法**：ECDSA P-256 搭配 SHA-256，簽的是 `update.json` 的原始位元組，簽章（64 位元組，Base64）放在 `update.json.sig`。Windows 沒有內建 Ed25519，為了維持「零第三方套件、不自己實作密碼學」，驗證用 Windows 內建的 CNG（`bcrypt.dll` 的 `BCryptVerifySignature`），簽章用 PowerShell／.NET 內建的 `ECDsaCng`。
- **公鑰**：`assets/update-signing-key.txt`（BCRYPT_ECCPUBLIC_BLOB 的 Base64），要 commit。`feather_core::update::public_key` 以 `include_str!` 嵌入；沒有公鑰的建置不接受任何更新，`build.ps1 -Setup` 也會拒絕建置。
- **私鑰**：只在你自己手上（預設 `%USERPROFILE%\Stillfeather-signing\update-signing.key`，可以放隨身碟，用 `-KeyPath` 或環境變數 `STILLFEATHER_SIGNING_KEY` 指定）。不要放進專案資料夾（`*.key` 已列在 `.gitignore`）、不要上傳到 GitHub Actions。備份到另一個隨身碟或密碼管理器：私鑰不見了就不能再發佈更新。
- **第一次**：執行 `.\tools\New-UpdateSigningKey.ps1`（只需要一次），commit `assets\update-signing-key.txt`。之後**不要換金鑰**：換了之後，已經安裝的 Stillfeather 不會接受新金鑰簽的更新，使用者要手動重新安裝。私鑰外流時才用 `-Force` 換。
- **簽章**：`BuildSetup.cmd` 產生 `update.json` 後，私鑰在預設位置（或 `STILLFEATHER_SIGNING_KEY`）就自動執行 `tools\Sign-Update.ps1`；不在的話（例如私鑰在隨身碟），插上後手動執行 `.\tools\Sign-Update.ps1 -KeyPath E:\…\update-signing.key`。它會確認私鑰和公鑰是同一組，再用剛建置的 `app\FeatherFiles.exe --verify-update dist\update.json` 驗證一次，確認已安裝的版本會接受。簽完之後不要再改 `update.json`。
- **過渡**：0.1.1 在 2026-11-24 以同一個版本號重新發佈，從這一版開始檢查簽章，之後發佈的每一版都必須附上 `update.json.sig`。0.1.0 還不會檢查簽章，照舊以 SHA-256 更新到新的 0.1.1；裝了 2026-11-22 最初發佈的 0.1.1 的電腦版本號相同，不會收到這次更新，要手動重新安裝。
- **其他保護**：GitHub 帳號一定要開兩步驟驗證，最好用通行金鑰（passkey）或硬體金鑰；不要在 GitHub Actions 放任何簽章用的私鑰。

### 發佈新版本

1. 修改 `Cargo.toml` 的 `version`（必須比上一版大；只修小地方、不想跳到下一個版本號時，寫成 `0.2.3+1` 這樣，程式、`update.json` 與標籤都會是 `0.2.3.1`。不要寫成 `0.2.3-1`：那是預覽版，比 `0.2.3` 舊，已安裝的收不到更新），`picker-dll/Cargo.toml` 的版本跟著改；更新說明寫在 `release-notes.txt`，英文的寫在 `release-notes.en.txt`，日文的寫在 `release-notes.ja.txt`（分別放進 `update.json` 的 `notes`、`notes_en` 與 `notes_ja`，提醒對話方塊依介面語言顯示；沒有日文的就顯示英文的，沒有英文的就顯示中文的。0.1.2 以前的版本不認得 `notes_en`、0.2.7.1 以前的版本不認得 `notes_ja`，會直接略過），也加到 `CHANGELOG.md`。使用者不看更新紀錄就不會發現的功能，也加到說明的「新功能」（`help.rs` 的 `whats_new_page`，見「更新後提示新功能」）。
2. 執行 `test.ps1`，再執行 `BuildSetup.cmd`（或 `.\build.ps1 -Setup`）：產生 `dist\StillfeatherSetup.exe`、`dist\update.json`（版本、下載網址、大小與 SHA-256）、`dist\update.json.sig`（私鑰在預設位置時）與 `dist\RestoreExplorer.cmd`。有程式碼簽章時，先簽好 exe 再產生 `update.json`（簽完安裝程式後要重新產生，否則 SHA-256 會不符），最後才簽 `update.json`。
3. **掃毒**：把 `dist\StillfeatherSetup.exe`，以及裝好之後的 `Stillfeather.exe`、`StillfeatherPicker.dll`（在安裝資料夾）丟到 [VirusTotal](https://www.virustotal.com) 掃一次。有誤判就到 Microsoft 的 [WDSI 檔案提交](https://www.microsoft.com/wdsi/filesubmission) 以「軟體開發人員」身分回報（選 Incorrectly detected as malware），其他防毒廠商也大多有誤判回報頁。
4. **手動測試**：在乾淨的 Windows（例如 Windows 沙箱或虛擬機器）安裝、更新、解除安裝各一次；有改到開啟檔案視窗元件時，照「其他程式的開啟檔案視窗」的測試清單走一遍。
5. 在 GitHub 的 Releases 按「Draft a new release」，標籤填 `v0.2.0`（`v` 加上版本號碼），標題寫成 `v0.2.8 · Grouping, a Projects page and cloud sync status`（標籤、` · `、英文重點，重點用 `release-notes.en.txt` 的第一行、去掉冒號；標籤欄只填版本，不加後面的文字），**發佈說明寫實際改了什麼**（可以直接貼 `CHANGELOG.md` 這一版的段落），上傳 `StillfeatherSetup.exe`、`update.json`、`update.json.sig` 與 `RestoreExplorer.cmd` 四個檔案，大版本（三段，`v0.2.9`）以**正式版**發佈（不要勾 pre-release，最新的正式版才會被讀到）；**Beta 版（四段，`v0.2.9.1`）一定要勾「Set as a pre-release」**，只有開了「接收 Beta 版更新」的人會收到。0.2.8.3 以前的版本沒有這個選項，只收得到正式版。
6. 已安裝的 Stillfeather 會在下次開啟時（距離上次檢查超過 20 小時）提醒；在設定按「檢查更新」會立刻檢查。

測試時可以用環境變數 `STILLFEATHER_UPDATE_URL` 指定其他 https 網址的 `update.json`（旁邊一樣要有用同一把私鑰簽的 `update.json.sig`）。

### GitHub Actions

`.github/workflows/build.yml`：每次 push 到 main、Pull Request 或推送 `v*` 標籤時，在 GitHub 的 Windows 主機執行 `test.ps1`（包含以 CNG 驗證簽章測試向量）與 `build.ps1 -Setup`，產生的安裝程式、`update.json` 與 `RestoreExplorer.cmd` 在那次執行的 Artifacts 可以下載。這裡**不簽章**：`update.json` 仍然在自己的電腦上用離線的私鑰簽。

### 程式碼簽章

- **Azure Artifact Signing**（原名 Trusted Signing）：個人開發者目前只開放美國與加拿大，台灣的個人帳號申請不了。
- **SignPath Foundation**：對開源專案免費。條件包括 OSI 認可的授權（本專案是 GPL-3.0，見 `LICENSE`）、在 GitHub Actions 上自動建置（見上一節）、GitHub 與 SignPath 帳號都開兩步驟驗證，以及已經發佈過版本。申請通過後，在 `build.yml` 加上 SignPath 的上傳與簽章步驟，就改用 GitHub Actions 建置的檔案發佈。
- 簽章後 `download` 的檢查會自動生效：目前這一版有 Authenticode 簽章時，新版的安裝程式也必須有有效的簽章。

## 程式圖示

一隻扁平插畫風的貓頭鷹：淺咖啡色的身體、米白色的臉和肚子、深棕色的圓眼睛和小嘴，右下角是稍淺的翅膀，不加外框和陰影。造型照參考圖描成向量。`assets/FeatherFiles.ico` 內含 16～256 像素共 10 種尺寸，16～40 像素讓貓頭鷹佔滿一點、眼睛和嘴巴略放大，小尺寸才看得清楚；`assets/FeatherFiles-1024.png` 是大圖，`assets/FeatherFiles.svg` 是向量原稿。

- 建置時由 `build.rs` 把圖示與版本資訊（檔案描述、版本、著作權；工作管理員與檔案內容會顯示「Stillfeather」）嵌入 exe，檔案總管、捷徑與釘選到工作列都會顯示。主程式的資訊清單（`src/app.manifest`）只宣告支援 Windows 10／11：沒有宣告時，子視窗的半透明（`WS_EX_LAYERED`）沒有作用也不報錯；DPI 與 Common Controls v6 仍在執行時設定。安裝程式另有自己的資訊清單（一般權限、Windows 10／11、每個螢幕各自的 DPI）。不需要資源編譯器：`.res` 檔由 `src/winres.rs` 直接產生。
- MSVC 工具鏈直接連結；GNU 工具鏈需要 `windres`，找不到時只有 exe 檔案本身沒有圖示。
- 視窗標題列、工作列與 Alt+Tab 的圖示由程式執行時載入，所以不論哪種工具鏈都有。
- 嵌入圖示若導致連結失敗，`build.ps1` 會自動略過圖示重新建置。

## 介面風格

預設主題「陶土」：淺色模式以米白與白色為主、深色模式以近黑灰為主，重點色是柔和的陶土橘，搭配大圓角卡片與膠囊形按鈕。另有七組調好的主題可選（見下方「主題」）。

- **圖示樣式**（`src/win/placeicons.rs`，設定的 `WindowsIcons`）：側欄、收合側欄、分頁與拖曳中的小卡片、「本機」頁的位置圖示預設是自己畫的（圖示字型＋淡色底）；設定 › 主題與顏色 可以改成 Windows 的系統圖示，取不到時退回簡約的。「本機」、資源回收筒、使用者資料夾、最近使用的檔案用 shell 位置（`::{CLSID}`）取系統影像清單的索引，抽取式／網路／光碟用 `SHGetStockIconInfo`，本機磁碟與釘選的資料夾照實際路徑；網路路徑與清單裡的一般資料夾用通用資料夾圖示（不為了圖示去碰網路）。大小照畫的位置取系統影像清單（剛好是小圖示大小時用系統的小圖示）。資源回收筒的空／滿在視窗回到前景與回收筒變動時重讀（開著 Windows 樣式時另外監看各磁碟的回收筒）。
- **自訂圖示**（`src/customicons.rs`、`src/win/customicons.rs`、`src/win/iconpick.rs`，設定的 `CustomIcons`，預設關）：同一批位置圖示可以換成自己的圖片，一種 `tree::Place` 一張，沒換的照圖示樣式。圖片縮到最長邊 256，存在設定檔旁邊的 `icons\<代號>.bin`（格式同 `sidebar-logo.bin`）；有哪些圖以檔案為準，設定只記開關，所以關掉後圖還在。代號（`customicons::KINDS`）也用在匯出檔的 `Icons`，不能改名；加新的 `Place` 時 `Place::ALL`、`placeicons::kind`、`KINDS` 要一起加（有測試）。
  - 內建圖示（`src/iconart.rs`、`src/win/iconpalette.rs`）：圖形是自己用簡單形狀畫的（24 × 24 的格子，不用圖示字型），選好後畫成 128 像素的一般圖片存下來，所以存檔、匯出、舊版本讀取都不用另外處理。底色方塊是半透明的，深淺色主題共用同一張。
  - 畫的地方都走 `placeicons::look`＋`draw`：先試使用者的圖，再試 Windows 的，都沒有就回 false、由呼叫端畫簡約的。簡約樣式時圖片填滿底色方塊的大小，Windows 樣式時和系統圖示一樣大。
  - 關著時不碰檔案；開著時某一種第一次畫到才讀，縮好的圖示留在快取。`apply_settings` 會比對讀過的檔案的大小與時間，換過的才重讀。
  - 設定裡選好、還沒儲存的放在草稿（`customicons::set_draft`），蓋過檔案；設定視窗關掉時清掉，按「儲存」才寫檔。
  - 匯入時檔案裡有圖示就整套換掉；匯入前的備份不管開關都包含現在的圖示。
- **壓縮檔圖示**（`src/archiveicon.rs`、`src/win/icons.rs` 的 `own_archive_icon`）：Windows 給的是「拉鍊資料夾」（登錄的 DefaultIcon 是 `zipfldr.dll` 或 `cabview.dll`，沒裝壓縮軟體時的 zip，Windows 11 的 7z、rar 等也是）或空白檔案（系統影像清單索引和沒登錄的副檔名相同）時，清單、大圖示清單、快速預覽和拖曳圖示改用自己畫的圖示；壓縮軟體和光碟映像自己的圖示照用。顏色是「壓縮檔」分類的小圓點。開發機上裝了壓縮軟體時，要看到它得在測試副本把條件改掉。
- **圓角的反鋸齒**（`src/smooth.rs`、`src/win/smooth.rs`）：GDI 的 `RoundRect` 和 `FillPath` 不做反鋸齒，圓形按鈕和膠囊的邊看起來有毛邊。所有圓角都走 `theme::round_rect`／`circle`：直邊照舊用 `FillRect` 整像素填，四個角（圓形是整個圓）照每個像素 8×8 個取樣點算出的覆蓋率上色成預乘 alpha 的小圖，用 `AlphaBlend` 疊上去；分頁外形整個這樣畫。覆蓋率依大小快取（64 種），顏色每次現算。位置與尺寸和 GDI 畫的一樣。邊緣是半透明疊上去的，所以畫之前要先鋪底色，不要沒清背景就在同一塊上重畫。圖示字（私用區的單一字元）不直接畫：照 ClearType 畫到暫存圖上，再把三個子像素的覆蓋率平均成一個透明度疊上去（`win::smooth::glyph`），筆畫和原本一樣粗、沒有紅藍邊（改用灰階的 `ANTIALIASED_QUALITY` 會讓 1px 的橫線糊成兩列、淺色主題下明顯變淡）。文字仍是一般的 ClearType。安裝程式仍用 GDI 的 `RoundRect`。

- **捲軸**（`src/scrollbar.rs`、`src/win/scrollbar.rs`）：清單、側欄、「本機」頁、說明、快速鍵清單與批次重新命名的對照表只畫一條沒有底、沒有箭頭的圓角細線（平常寬 3、滑鼠在上面或拖曳時 6；顏色是 `muted` 和 `surface` 混 0.45／0.7／拖曳 0.9，側欄用側欄自己的兩色；最短 32；自己畫的選單也用同一組數值）。主視窗畫在卡片邊緣本來就空著的那一條，不疊在清單上（清單檢視的橫向細線在下緣）。Windows 自己的捲軸照舊在（滾輪、鍵盤、螢幕閱讀器照舊），只是把控制項加寬或加高一個捲軸、用 `SetWindowRgn` 裁掉。捲動位置真的變了、或滑鼠移到右緣才淡入（120 毫秒），停 1 秒後淡出（250 毫秒）；換資料夾、重新整理不閃。拖曳清單用 `LVM_SCROLL`、側欄用 `TVM_SELECTITEM`（不送只有 16 位元的 `WM_VSCROLL` 位置），按在細線前後的空隙翻一頁。Windows 打開「一律顯示捲軸」（`Control Panel\Accessibility` 的 `DynamicScrollbars` 是 0）時一直顯示；關掉動畫時直接出現和消失。意見回報的多行文字框照舊用 Windows 的捲軸。
- **全高側欄卡片**（左）：標頭（可以換成自己的圖片或整個不顯示，見「側欄的圖示與名稱」）是 Stillfeather 的程式圖示（與工作列同一隻貓頭鷹；.ico 沒有剛好的尺寸時自行從大一號的那張平滑縮小）與程式名稱：像用沾水筆寫的銅版草書 Stillfeather（下筆處粗、提筆處細的筆畫，見 `src/wordmark.rs`；依可用寬度與 DPI 即時畫出、跟著深淺色換墨色），與圖示垂直置中，右邊是平時淡色、懸停才變深的圓圈問號說明按鈕；資料夾樹（選取項目是平的淺色膠囊，淺色主題加很淡的框；不畫陰影，陰影會超出那一列而被下一列切成硬邊，「常用位置」「磁碟」是小字區段標題；使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive 與各種磁碟都有自己的彩色圖示，最上層放在淡色圓角方塊裡，一般資料夾是琥珀色資料夾），一路到側欄底部。以前底部的「個人化」卡片和右上角的齒輪重複，已經拿掉（設定檔的 `PersonalizeCollapsed` 照樣讀寫，不再使用）。
- **頂列**：返回／前進／上一層／重新整理、**麵包屑路徑**（最後一段就是目前資料夾，用較大的字顯示，取代原本另一列的大標題；點上層名稱直接前往；點最後一段、空白處或按 Ctrl+E 改成輸入框；太長時前段收成「…」；每一段右邊的箭頭（最後一段也有）和名稱分開點，點箭頭列出那一層的子資料夾，見下方「麵包屑的子資料夾選單」）佔去大部分寬度；搜尋平常只是一個放大鏡圓形按鈕，按下（或 Ctrl+F）才往左展開成膠囊輸入框（最寬 560 像素、跟著文字大小放大，最多佔這一列的 55%，路徑列跟著讓出寬度），離開（按 Esc、點清單，或點標題、分頁列、篩選籤等空白處）且沒有在搜尋時再收回去；路徑輸入框也一樣，點空白處就回到麵包屑；以及單欄／雙欄、設定兩個圓形按鈕（深淺色在設定 › 主題與顏色，不另外放按鈕）。
- **麵包屑的子資料夾選單**（`crumbmenu.rs`）：
  - 點某一段右邊的箭頭，列出那一層的直接子資料夾；目前位置經過的那個資料夾左邊有重點色短線、名稱用粗體，並且預先選好。例如在 `C:\Stillfeather\src` 時點 `Stillfeather` 右邊的箭頭，列出 `C:\Stillfeather` 底下的資料夾並標示 `src`。最後一段的箭頭列出目前資料夾的下一層。
  - 選一個資料夾就在目前分頁開啟，是一般的導覽，按「上一頁」回到原位置；選的是目前位置經過的資料夾時，到了那一層會選取原本所在的子資料夾（同點麵包屑的名稱）。
  - 展開時才在背景執行緒讀取（`fs::menu_folders`）：隱藏項目依「顯示隱藏的項目」，順序依分頁目前的排序（與清單相同），最多列出 10,000 個。120 毫秒內讀好就直接帶著內容出現；比較久（慢速或離線的網路磁碟）先顯示「讀取中…」，這段時間照樣可以關閉選單、切換分頁。同一個資料夾還在讀取時再展開，就等同一個結果，不會一直多開執行緒。
  - 不搶焦點（同快速預覽）：選單開著時，主視窗的按鍵處理把 ↑／↓、Home／End、PgUp／PgDn、Enter、Esc、←／→（換成相鄰那一段的選單）與打字跳到資料夾轉給選單；其他按鍵不作用在後面的清單上，只有切換、開關分頁、編輯路徑、搜尋與 Alt 組合鍵（上一頁等）會關掉選單後照常執行。滾輪在選單上捲動選單。
  - 點選單外面（含標題列、邊框；拖曳或連點標題列之前就會關閉）、主視窗失去作用、移動或縮放、換了分頁或資料夾時關閉；再點同一個箭頭也會關閉。另一段的選單開著時，滑鼠移到別段的箭頭就換成那一段的選單（同選單列）。
- **動作列**（第二列）：左邊是**篩選籤**（全部／資料夾／圖片／文件／影音／壓縮檔／其他，各附色點與數量，只顯示有項目的類型；點選即篩選目前清單，搜尋結果也適用），接著是「日期 ▾」「大小 ▾」兩個下拉按鈕（見「檔名搜尋」的篩選條件；放不下時先省略類型籤，這兩個一定留著）；以前搜尋時右側另有「含子資料夾」，已併進搜尋框的範圍選單。右邊是「新增資料夾」膠囊按鈕與剪下、複製、貼上、重新命名、刪除、複製到另一欄、內容等圓形按鈕（依情況停用，`App::update_action_states`：沒有選取時剪下、複製、重新命名、刪除、複製到另一欄、內容不能按；剪貼簿沒有檔案時貼上不能按；共用資料夾清單裡只有內容能按。選取改變、換內容、自動重新整理還原選取後，以及剪貼簿改變時更新——主視窗用 `AddClipboardFormatListener` 收 `WM_CLIPBOARDUPDATE`，不輪詢），最右邊是「排序 ⌄」「檢視 ⌄」兩個下拉選單（見下方「檢視與排序」）。篩選籤放不下時先拿掉「排序」「檢視」的文字（只留圖示和箭頭），還不夠再拿掉「新增資料夾」的文字（文字仍是提示），篩選籤不會被省略；換資料夾、開關搜尋時重新判斷（`App::sync_action_labels`）。
- **分頁**：Chrome 樣式的分頁列，緊接在清單卡片上方（中間沒有空隙）。選取的分頁是和卡片同色的分頁形狀：上緣兩個圓角，底下兩側往外彎成喇叭口（有反鋸齒，外形的算法在 `feather_core::smooth::tab`，`tabs.rs` 的 `tab_shape`），沿外形描和卡片相同顏色的外框（`App::card_border`：雙欄時作用中的一欄、拖放到這一欄時是重點色），底邊開著；主視窗畫卡片時把這個分頁（含喇叭口）底下那一段上框擦掉（`tabs::active_span`），分頁和卡片連成一片。選取的分頁換了位置（換分頁、捲動、縮放）時分頁列請主視窗重畫那一條。第一個分頁從左邊縮進來，喇叭口才會落在卡片上緣平直的地方。其他分頁沒有底色、文字較淡，滑鼠停著時有淡淡的圓角底色，拖放目標加上重點色外框；分頁之間不畫分隔線。每個分頁前面有圖示（資料夾；搜尋結果是放大鏡），分頁夠寬時每個都有關閉按鈕，窄的只有選取或滑鼠停著的才有。
  - 拖曳調整順序（`tabs.rs`）：按住分頁移動超過系統的拖曳距離（`SM_CXDRAG`／`SM_CYDRAG`）才開始，分頁列抓住滑鼠（`SetCapture`）；放下的位置畫重點色直線，放回原位或不能放時游標是「禁止」。雙欄時可以拖到另一欄的分頁列（`Workspace::move_tab_across`，移過去的分頁被選取、那一欄變成作用中）；一欄的最後一個分頁不能拖走。放開時以 `Action::Move` 交給主視窗；按 Esc（`tabs::cancel_drag`）、失去滑鼠（`WM_CAPTURECHANGED`）、在分頁列外面放開就取消。
- **路徑列的提示**：滑鼠停在麵包屑的空白處或最後一段（點了都是輸入路徑）時，右邊空著的地方淡入「點一下或按 Ctrl+E 輸入路徑」；放不下就不顯示。
- **檔案清單卡片**：白色圓角卡片，選取列是淡陶土橘膠囊、懸停列是淡色膠囊；欄位標題以小字次要色呈現，排序欄以重點色箭頭標示。雙欄時每張卡片底部各有一行自己的狀態（項目數、讀取中、錯誤）；單欄時清單直接填滿卡片。
- **底部狀態列**：視窗最下面一行（不是卡片），高度固定，選取改變時清單的高度與捲動位置都不變。左邊是作用中欄的狀態：沒有選取時是「N 個項目 · 幾個資料夾 · 幾個檔案 · 總大小」（有讀不到的項目時加「K 個無法讀取」，有篩選條件時加「篩選：圖片、本週 · 顯示 N 項 · 清除篩選」）；選取時是「已選取 N 個項目」，後面是選取的資料夾、檔案數與總大小（一個項目時是它的名稱、類型、大小與修改日期）；讀取中、讀不到、搜尋時是那個狀態。右邊是操作結果、分頁數與作用中的欄。
- **版面比例**：主視窗原本由上而下是頂列、大標題與摘要、分頁、篩選籤與排序、清單卡片、底部資訊卡，1280×720（100% 縮放）時清單第一列到最後可視位置只佔內容區高度的 41%（9 列）。大標題併進路徑列、摘要與資訊卡併成單行狀態列、篩選籤和動作按鈕併成一列、排序快速籤併進排序選單後，同樣的視窗約 70%（16 列）。量法見 `app\measure-layout.ps1`（開發時用的腳本，不在版本控制裡）。
- **拖曳分隔線**（側欄、雙欄之間）：每一步先 `DwmFlush` 對齊畫面更新，排版後用 `RedrawWindow(UPDATENOW | ALLCHILDREN)` 把所有子視窗一起畫完（`App::relayout_while_dragging`），不讓各控制項各畫各的造成撕裂。
- **對話方塊**：刪除確認、錯誤訊息、說明等都改用 App 自己的對話方塊：
  - 卡片色底，標題列與卡片同色（Windows 11），左側是重點色圓形圖示，按鈕是膠囊形。
  - 按鈕上標示的字母可以直接選，例如「移到資源回收筒 (Y)」「取消 (N)」（永久刪除的「永久刪除」按鈕沒有字母，焦點預設在「取消」）。Enter 確認、Esc 取消，Tab 或方向鍵切換按鈕，Ctrl+C 複製對話方塊文字。
- **安靜**：不再有 Windows 提示音。以下情況原本都會「叮」一聲：
  - 對話方塊開著時點到主視窗：現在改成讓對話方塊閃兩下並移到前面。
  - 按到沒有對應的 Alt＋字母。
  - 在清單或側欄打字卻找不到項目：打字跳轉改由 Stillfeather 自己處理，找不到就不動。
  - 設定對話方塊裡按到沒有作用的字母。
- **動畫**：
  - 按鈕、分頁、篩選籤、麵包屑的懸停底色淡入淡出；勾選方塊與分段選項交叉淡化。
  - 分頁底線與排序的白色膠囊會滑到新選取的位置。
  - 清單與側欄的選取、懸停膠囊淡入淡出。
  - 換資料夾、切換或開關分頁、篩選、排序、單雙欄切換時，舊內容淡成新內容；切換深淺色時整個視窗交叉淡化。
  - 會搬動版面的操作（預覽窗格、側欄、雙欄、功能列、關分頁）用 `App::crossfade_layout`：等覆蓋層真的顯示（`DwmFlush`，最多一格）才搬，不然清單和捲軸會先閃到新位置。換資料夾用 `crossfade`，不等。
  - 底部狀態列的文字更新時淡入；搜尋按鈕展開成輸入框、收回成按鈕時寬度與放大鏡位置平滑變化，取得焦點時外框淡入重點色；快速預覽淡入；對話方塊的圖示彈出。
  - 動畫跟隨 Windows 的「在 Windows 中顯示動畫」設定，關閉時一律直接切換。

**主題**（`src/themes.rs`，設定 › 主題與顏色）：八組調好的主題，每一組都有淺色與深色兩套配色，跟著「深淺色」（跟隨系統／淺色／深色）切換。底色只帶一點點主題的色調，顏色主要表現在重點色（選取、底線、主要按鈕），換主題看得出差別，又不會因為整片背景染色而難以閱讀。設定檔存在 `Theme`（不認得的名稱照樣保留、畫面用預設主題）。

| 主題 | 淺色：背景／重點色 | 深色：背景／重點色 |
|---|---|---|
| 陶土（預設） | `#F8F6F2`／`#D27656` | `#121212`／`#E89676` |
| 鼠尾草 | `#F4F6F1`／`#468056` | `#101411`／`#84BE92` |
| 海港 | `#F3F6F9`／`#2C6EBE` | `#0E1218`／`#70A6EA` |
| 薰衣草 | `#F6F4FA`／`#7658BE` | `#131119`／`#AE96EC` |
| 玫瑰 | `#FAF4F5`／`#BA4868` | `#171012`／`#EC84A0` |
| 琥珀 | `#F9F7EF`／`#A07014` | `#14120E`／`#E2B254` |
| 湖水綠 | `#F1F7F6`／`#128080` | `#0D1415`／`#56C4C0` |
| 石墨 | `#F4F4F5`／`#4A5870` | `#0D0D0E`／`#9CAAC4` |

每一組都有對比檢查的單元測試：文字對底色、卡片、側欄至少 7:1；重點色對底色與卡片至少 3:1（底線、選取框看得到）；主要按鈕上的字至少 4:1（深色或淺色文字取對比較高的那一個，`themes::text_on`）；深色模式的底色一定是暗的；卡片和底色分得出來但差不多。

「自訂顏色（進階）」勾選後才能填重點色與背景色，取代主題的顏色。自訂背景色時深淺跟著那個背景（主題的深色文字、淺色文字哪一個在上面比較清楚），卡片、側欄、文字都只從這個背景推導；以前會把主題的側欄色混進去，淺色模式配深色背景時側欄變成一片灰。**之前設定過重點色／背景色的人會繼續沿用**（「自訂顏色」顯示為已勾選）；取消勾選再按「儲存」就回到主題的顏色。

> 與 C# 版的版面不同：C# 版是「上方全寬工具列＋左下樹狀圖＋右下清單」的三區塊布局，這版改成側欄從上到下佔滿左側。

- **提示框**（`win/tooltip.rs`）：工具列按鈕、路徑列、清單被截斷的名稱與位置，外觀都照主題自己畫（卡片底色、細框、主題文字色；「名稱 · 快速鍵」的快速鍵用次要色）。仍然是系統的提示控制項，只接手 `WM_PAINT` 等繪製訊息並關掉它的視覺樣式；Windows 11 的圓角和框色交給 DWM，Windows 10 自己畫 1px 框。

## 狀態列的檢視按鈕

設定檔的 `StatusViews`（檢視名稱的清單，最多 `STATUS_VIEWS_MAX`＝4 個，空清單就不顯示；沒有這一項時是大圖示、清單、詳細資料）。八個低調樣式的按鈕先建好（`viewmenu::create_status_views`），`layout_status_views` 只把選到的幾個靠右排在狀態列上，右邊的文字往左讓開；目前的檢視打勾樣式。「本機」頁和選擇器裡不顯示。

## 螢幕閱讀器

主清單、資料夾樹、選單是原生控制項，朗讀程式（Narrator）、NVDA 讀得到。自繪的部分用 Dynamic Annotation（`IAccPropServices`，`src/win/access.rs`）補上：

- **按鈕**（`controls.rs`）：系統只把這個視窗類別當成一般的窗格（名稱是視窗文字，圖示按鈕的視窗文字就是提示文字）。補上角色：一般按鈕、下拉選單按鈕是「按鈕」，勾選方塊是「核取方塊」，分段選項（深淺色）與主題是「選項按鈕」；後兩者另外給狀態（勾選、焦點、停用），勾選或啟用改變時通知。
- **對話方塊**（`dialog.rs`）：標題、內文、資料列與附註都是自己畫的；把完整的文字設成工作區的名稱，角色設成對話方塊，焦點移到按鈕時一起念出來。
- **日曆**（`datepick.rs`）：整個是自己畫的，工作區名稱是「欄位名稱：目前的日期」加操作方式，日期變了就發名稱改變的事件。最上面的輸入框是真的編輯框（子視窗，關掉輸入法，打數字不會變成注音），Tab 在輸入框和日曆之間切換；打字的解析是 `calendar::parse`，沒寫年份時到期日取今天以後、搜尋取今天以前最近的那一天，看不懂的字按確定不會關視窗。快捷鈕、月份格子不是個別的子控制項，鍵盤用方向鍵、PageUp／PageDown、Home、Delete（範圍模式按空白鍵換端）操作。
- 只呼叫系統的元件、不實作自己的 COM 物件，任何一步失敗都只是少了這些資訊。視窗結束前清掉覆寫的屬性。
- **主題選項**（設定 › 主題與顏色）也是「選項按鈕」，名稱是主題名稱。
- 還沒處理：分頁列、路徑列、篩選籤、快速預覽等自繪的區域。

用朗讀程式（Ctrl+Win+Enter）測試：Tab 走過主視窗上方的按鈕（要念出名稱與「按鈕」）；設定裡的勾選方塊與主題（要念出「已勾選／未勾選」，按空白鍵後要念出新的狀態）；下拉選單與右鍵選單（用方向鍵移動時要念出每一項）；刪除確認、更新提醒等對話方塊（打開時要念出標題與內文，再念焦點所在的按鈕）。

## 介面語言

介面有繁體中文、简体中文、英文與日本語（`src/i18n.rs`）。文字直接寫在用到的地方，繁體中文、英文與日本語並列（简体中文不另外寫，見下面的「简体中文」）。日本語を省略した舊寫法も使え、日本語介面では英文を表示する（新しい文字列の日本語譯が追いつくまで壊れない）：

- `tr!("開啟", "Open", "開く")`：選一個字串（兩邊型別相同即可，例如 `&'static str`；數字等其他型別在简体中文照原樣，見 `i18n::Pick`）。
- `trf!("找不到 {name}", "Can't find {name}", "{name} が見つかりません")`：和 `format!` 一樣（可以用 `{name}`、`{}` 接參數，英文可以用 `{1} {0}` 換順序）；兩種語言都會被編譯器檢查格式。**參數不要寫字串或整數常值**（例如 `trf!("{} 個", "{} items", 3)`、`name = "檔案"`）：編譯器會把它們併進樣板，简体中文就對不上樣板的段落（單元測試 `format_arguments_are_not_literals` 會擋下來；改成變數或直接寫進樣板）。
- `trn!(n; "{} 個項目", "{} item", "{} items", n)`：英文分單複數。

語言在程序啟動時決定一次（`app::apply_language`：設定的 `Language`，`System` 時看 `GetUserDefaultUILanguage`：中国大陆、新加坡與「中文（简体）」用简体中文，其他中文用繁體中文，其他語言用英文，見 `i18n::lang_for_langid`），之後整個程序都用它；`const`、`static` 裡不能用 `tr!`（要改成函式，例如 `install::verb_text`、`pane::column_title`）。在設定換了語言要重新開啟才套用：儲存後問要不要立即重新開啟，新的一份帶 `--wait-pid=<pid>` 啟動，等舊的關閉（照常記下分頁）再接手。安裝程式依已經裝好的 Stillfeather 的設定，沒有時跟隨 Windows 的顯示語言；選擇器讀同一個設定檔。picker/ 的取代元件也引入 `src/i18n.rs`（`src/paths.rs`、`src/picker.rs` 用到 `tr!`），它不設定語言、沒有畫面。

狀態文字有被比對的地方（`t.status.starts_with(tr!("無法", "Couldn't"))`）：英文的錯誤狀態一律以「Couldn't」開頭，取消以「Cancelled」開頭；简体中文兩邊都經過同樣的轉換，照樣對得上。記錄檔（trace、crash.log）與效能量測維持繁體中文。

### 简体中文

简体中文不是另外翻譯的一份：選了简体中文時，繁體的字串在執行時轉換（`i18n::zhcn`，`src/zhcn.rs`），寫新字串時只要照常寫繁體與英文。

- **用詞**：`src/zhcn_terms.txt`，每行「繁體<Tab>简体」，臺灣和大陆說法不同的詞（檔案→文件、資料夾→文件夹、文件→文档、程式→程序、程序→进程、設定→设置、預設→默认、搜尋→搜索、剪貼簿→剪贴板、復原→撤销、貼上→粘贴、分頁→标签页、側欄→侧边栏、狀態列→状态栏、選單→菜单、滑鼠→鼠标、「列」（橫的）→「行」、「欄位」→「列」…）。從左到右、先比對最長的詞；換上去的結果不會再被轉一次，所以「檔案→文件」與「文件→文档」可以並存。
- **逐字**：`src/zhcn_chars.txt`，其餘的字轉成简体字（由 ICU 74 的 Traditional-Simplified 轉換產生，2,853 個字），引號「」『』→“”‘’。一字多義、逐字會轉錯的（「顯著」的著）在用詞表先處理。
- **依英文分辨**：同一個繁體字串在不同地方意思不同時（「內容」在選單是屬性、在檢視模式是內容；「檢視」選單是查看、檢視模式是视图），寫在 `zhcn::BY_ENGLISH`，依英文決定。
- **整句改寫的樣板**：`trf!` 的樣板要整句改的（「{} 列 × {} 欄」→「{} 行 × {} 列」）寫在 `zhcn::TEMPLATES`，`{}` 的數量與順序要相同。
- **`trf!`、`trn!`**：照繁體的樣板格式化，只把樣板本身的文字換成简体，填進去的值（檔名、路徑、錯誤訊息）照原樣，不會把使用者的「資料夾A」改成「资料夹A」：`format_args!` 寫出時樣板的每一段是單獨的一次寫入，和預先拆好的段落（`zhcn::template_pieces`）一一對上，對不上的就是填進去的值（`i18n::format_hans`）。
- 轉好的字串記下來，同一個字串只轉一次（`zhcn::convert_static`，以字串與英文的位置為鍵）。
- 不是 `tr!` 的介面文字也照樣轉：更新後的新功能（`whatsnew::popup_text`、說明的「新功能」頁）、主題名稱、清單的欄位標題、更新提醒的說明（`Manifest::notes_for`；`update.json` 只有繁體與英文，简体由繁體轉換）。意見回報的 `language` 欄寫「简体中文」，使用者寫的內容不轉換。
- 字型：简体中文用微軟雅黑（`i18n::ui_face`，「Microsoft YaHei UI」），字形照大陆的寫法；其他照舊用微軟正黑體。安裝程式、Office 預覽也一樣。
- 新建的資料夾、貼上的截圖、捷徑等名稱也經過 `tr!`，所以和简体中文的 Windows 一樣（新建文件夹、屏幕截图、快捷方式）。
- 單元測試（`zhcn` 的 tests）：讀出所有原始碼裡 `tr!`、`trf!`、`trn!` 的繁體字串（自己的簡單掃描，略過註解與測試），轉成简体後不能還有臺灣用語（更新後的新功能與主題名稱在 `whatsnew.rs`、`themes.rs` 的測試裡檢查：picker-dll 也引入 `zhcn.rs`，它的測試不能用到 picker-dll 沒有的模組）（`TAIWAN_TERMS`：资料夹、档案、视窗、设定、搜寻、程式…與「」）；新的字串用到新的臺灣用語時，在 `zhcn_terms.txt` 加上大陆的說法。另外檢查對照表的格式、整句樣板的 `{}`、`trf!` 參數沒有常值、README.zh-CN.md 沒有臺灣用語。
- **README.zh-CN.md**：現在直接手改，和其他語言的 README 內容保持一致；不要重新產生，會蓋掉人工潤飾過的用詞。最初由 README.zh-TW.md 用同一份轉換產生（`cargo run --example zhcn_readme`，規則已經過期、跑不完）：連到其他檔案的網址照原樣（那些文件是繁體的），頁內錨點跟著標題轉，`LOCALIZED` 裡有文字的圖片換成简体版（`docs/x.png` → `docs/x-cn.png`，新增這類圖片時要加進清單），語言切換那一行與幾句 README 才有、對照表處理不了的句子寫在 `examples/zhcn_readme.rs` 的 `FIXES`。改了 README.zh-TW.md 就重新產生一次。

## 檢視與排序

標題右側的兩個下拉選單，對應檔案總管命令列的同名選單：

- **檢視**：超大圖示、大圖示、中圖示、小圖示、清單、詳細資料、並排、內容（Ctrl+Shift+1～8）。目前的模式前面有勾號、整列淡重點色。
  - **每個資料夾記住自己的檢視**：在某個資料夾換檢視，只會改那個資料夾，下次（或在另一個分頁、另一欄）打開它時會用同樣的檢視；沒換過的資料夾用預設檢視。兩欄各自依顯示的資料夾套用，雙欄都開著同一個資料夾時一起換。搜尋結果另外記一份。
  - 「檢視 › 套用到所有資料夾」把目前的檢視設為預設，並清掉各資料夾的記錄（會先確認）；相片資料夾也改用這個檢視（關掉「相片資料夾用大圖示」）。
  - 記錄存在設定檔旁的 `folder-views.json`（Rust 版專用），不分大小寫比對路徑，最多記住 5,000 個資料夾，超過時移除最久沒改過的；檢視與排序都改回預設的資料夾不會留下記錄。
  - **排序也跟著資料夾記**（和檢視分開記，只記和預設不同的）：沒記住時依名稱遞增，「下載」依修改日期遞減（`app::default_sort`）。「套用到所有資料夾」只清檢視，排序留著。搜尋結果的排序不記。
- **名稱欄寬度**：詳細資料檢視拖欄位分隔線調整，單欄、雙欄各記一份（`NameWidth`、`NameWidthDual`，邏輯像素；0＝自動，見「留白從哪裡來」），視窗放不下時照舊縮窄；「檢視 › 欄寬回到自動」改回自動。
- **其他欄寬**：備註欄記在 `NoteWidth`／`NoteWidthDual`，其餘記在 `ColumnWidths`／`ColumnWidthsDual`（欄位名稱 → 邏輯像素）。寬度 0 的欄位（沒有到期日的「到期」、不在搜尋時的「所在位置」）會搶走前一欄分隔線的右半邊，標題列的子類別（`header_subclass`）把那裡換回前一欄。
- **分頁寬度**：分頁少時每個至少 160（邏輯像素，跟著文字大小），分頁多了照可用寬度縮到 88，再多就左右捲。
- **GIF 動畫**（`src/gif.rs`）：快速預覽與預覽窗格自己解碼，一次一格；只有兩格以上、畫面 ≤ 2048×2048、檔案 ≤ 64 MiB 才播，其餘照一般圖片。下一格的計時器在畫出目前這格時才設（`ANIM_TIMER`），看不到就停。
- **iCloud 雲碟**：從檔案總管導覽窗格的登記（HKCU `…\Explorer\Desktop\NameSpace`）找位置，找不到看使用者資料夾裡的 `iCloudDrive`／`iCloud Drive`；加進常用位置一次（`ICloudPinned`），取消釘選不再加回。
- **雲端圖示與同步狀態**：簡約樣式的 OneDrive 是實心雲、iCloud 是空心雲（`tree::cloud_stroke`，形狀在 `smooth.rs`，不用圖示字型）；Windows 樣式照資料夾問系統。同步狀態由列資料夾拿到的屬性判斷（`entry::cloud_state`：PINNED、RECALL_ON_*、OFFLINE、資料夾的 UNPINNED），不另外讀檔；只有在雲端同步資料夾裡（`tree::cloud_roots`：OneDrive 的幾個環境變數與已知資料夾、iCloud 雲碟）的項目才畫。看不出「同步中」。
- **分組方式**（`src/grouping.rs`、`src/win/pane/groups.rs`，只在詳細資料檢視）：虛擬清單沒有內建群組可用（`LVS_OWNERDATA`），所以把標題當成列插進 `Tab::rows`（值帶 `grouping::HEADER` 位元），`Tab::row` 對標題列回傳 None，其他用到列的程式不必知道分組。標題列自己畫、清單收不到它的滑鼠按下；選取掃到它時在 `flush_selection` 取消；方向鍵停在上面時往同方向走到項目（`skip_group_header`）。組內照清單目前的排序。分組方式記在 `folder-views.json`（和檢視、排序同一筆），收合狀態只在分頁裡、換資料夾就全部展開。建立日期來自列資料夾拿到的 `ftCreationTime`。依大小分組且「資料夾大小」打開時，資料夾用算出來的大小（`Tab::dir_sizes`）：畫面外和收合組裡的資料夾也排進背景計算（看得到的先），結果陸續到時最快每 0.6 秒重排一次，改名中、拖曳中、開著選單時延後。
  - 圖示類檢視用 Windows 的大尺寸系統圖示（256／48／32 像素）並依 DPI 縮放；舊式只有小尺寸的圖示會置中顯示，不放大到模糊。圖片、影片等另外顯示縮圖（見「清單縮圖」）。
  - **相片資料夾**：圖片與影片佔一半以上的資料夾（含子資料夾一起算），沒記住檢視時用大圖示，和檔案總管的「圖片」資料夾類型相同（`feather_core::thumbs::media_folder`）。預設檢視本來就有縮圖時照預設。換資料夾時判斷一次，自動重新整理不會讓檢視跳來跳去。在相片資料夾換成詳細資料會記住（和這個資料夾的預設不同）。
  - 並排：圖示右邊是名稱、類型與大小。內容：每個項目佔一整列，顯示類型、修改日期與大小。
- **文字大小**（檢視 › 文字大小，或設定 › 文字與語言的第一項，兩處是同一個設定）：標準（100%）、大（115%）、更大（130%）、最大（150%），放大檔名與欄位、側欄、分頁、狀態列、路徑列（麵包屑、子資料夾選單、輸入框）、篩選籤與搜尋框的字（`Fonts::body*`：`body`、`body_bold`、`body_small`、`body_heading`、`body_icon_small`），對話方塊（確認、錯誤、說明）與設定視窗的文字與版面也跟著放大（`dialog::DlgFonts`、`settings_dialog`，放不進螢幕的工作區時縮小，最小 100%）。下拉選單（排序、檢視、篩選籤的日期與大小、設定裡的選單）的字型、列高、欄寬也跟著放大（見「選單」）；右鍵選單跟著自己的「右鍵選單大小」。圖示按鈕的提示文字維持系統的大小。清單列高、側欄列高、欄寬、分頁列、第一列（`s(40)` 與路徑列大字高度 + 14 取大的）、動作列（`s(34)` 與內容文字高度 + 12 取大的）與狀態列高度都跟著文字加高或加寬（`Icons::new` 的 `text_px`、`Theme::st`、`App::top_row_height`、`App::action_row_height`）。
  - **原則**：看得到的文字一律用 `Fonts::body*`，不要用 `ui`／`small`／`heading` 這類固定大小的字型；新的對話方塊依文字大小建立自己的字型（`theme::ui_font`），尺寸用同一個比例換算。高度要容得下放大後的字：寫成 `s(固定值).max(字高 + 留白)`，不要只寫固定值。存在設定檔的 `TextSize`（百分比，100–200），重開後仍有效。
- **檢視 › 顯示**：精簡檢視、副檔名、隱藏的項目、資料夾大小（詳細資料檢視的「大小」欄寫資料夾的大小，預設關閉，見下面的「資料夾大小」），以及「相片資料夾用大圖示」（打勾表示開啟）。這幾項是**整體設定**，所有資料夾共用，不會記在個別資料夾裡；切換後立即存進設定檔，下次開啟 Stillfeather 仍維持。原本頂列的「顯示隱藏項目」圓形按鈕已併入這裡。
  - 「隱藏的項目」列哪些和檔案總管相同（`entry::is_listed`）：同時有隱藏和系統屬性的（受保護的作業系統檔案）還要檔案總管資料夾選項取消「隱藏保護的作業系統檔案」（登錄 `Explorer\Advanced\ShowSuperHidden`＝1，每次列舉讀一次，`fs::show_protected`）。清單、側欄子資料夾、麵包屑選單、搜尋都用它；手機上的項目沒有系統屬性。
- **名稱的順序**：啟動時把 `sorting::set_name_key` 設成 `win::collate::name_key`（`LCMapStringEx` 的排序鍵，`NORM_IGNORECASE`＋`SORT_DIGITSASNUMBERS`），和檔案總管一樣照系統地區：中文繁中依筆畫、簡中依拼音，不分大小寫，數字照大小。清單、側欄子資料夾、網路電腦、手機裡的項目、所在位置與備註欄都用它；每個名稱的鍵一次排序只算一次。沒有設定時（單元測試、其他平台）退回 `sorting::natural_cmp`。不要在新的地方用字串比較或 `natural_cmp` 排顯示給人看的名稱。
- **排序**：名稱、修改日期、大小、類型，「更多選項」裡有所在位置；下方選遞增或遞減。換欄位時用那一欄習慣的方向：修改日期、大小從新的、大的開始（遞減），名稱、類型、所在位置遞增（`sorting::default_desc`）；再選目前的欄位不改方向。原本篩選籤右側另有 A–Z／最新／大小三個排序快速籤，和這個選單重複，已併進選單（選「修改日期」就是原本的「最新」）。資料夾和檔案分開排，和檔案總管相同：遞增時資料夾在前面、遞減時在後面（例如依修改日期遞減，最新的檔案在最上面）；選單最下面的「資料夾一律排在最前面」（設定檔的 `FoldersOnTop`，預設關閉）開著時不論方向都在前面，切換時所有分頁一起重排。

## 選單

所有選單都是自己畫的視窗（`popup.rs` 的 `track`：顯示、等使用者選、回傳命令編號），不用 `TrackPopupMenuEx`——它的外框與動畫是 Windows 畫的，沒辦法照主題。

- **樣子**：卡片底色、圓角反白、重點色勾號，單選的那一項整列淡重點色；圓角、細框與陰影交給 Windows 11，Windows 10 自己畫細框（路徑列的子資料夾選單、拖曳分頁的卡片也一樣）。按鈕的下拉選單打開時約 0.16 秒從按鈕的位置展開並淡入（往上開時往上展開），Windows 關掉動畫效果時直接出現（`anim::enabled`）。右鍵選單（`Place::At`）和它的子選單一律直接出現：不做分層視窗，也用 `DWMWA_TRANSITIONS_FORCEDISABLED` 關掉 DWM 的淡入。
- **操作**：選單視窗不搶焦點，用滑鼠擷取收到外面的點擊；點外面會關閉並把那一下補送給下面的視窗（點原本的按鈕只是收起來），切到別的程式就關閉。滑鼠停約 0.2 秒展開子選單。鍵盤有方向鍵、Home、End、Enter、空白鍵、Esc、底線字母（只有一項時直接執行）、第一個字；輸入法開著時用 `ImmGetVirtualKey` 取回按鍵。列距由鬆到緊挑第一個整個放得下工作區的（`popup::densities`：Windows 11 由寬鬆起，Windows 10 直接從緊湊起），都放不下才捲動。
- **螢幕閱讀器**：視窗的角色是選單項目，名稱是反白的那一項，換項目時送 `EVENT_OBJECT_FOCUS`。
- **背景執行緒**（`shellworker.rs`）：向各程式要項目、展開子選單、執行命令都在 STA 背景執行緒做，介面執行緒只拿純資料，其他程式慢或卡住時視窗不會跟著「沒有回應」。開選單時最多等 `WAIT_MS`（450 毫秒；實測各種檔案第一次約 0.3～0.4 秒，之後 0.03～0.2 秒），等的期間只處理別的執行緒用 `SendMessage` 送來的訊息。來得及就照原本的位置排在選單裡，來不及就收在「其他程式的項目」子選單（先顯示「載入中…」，好了自己出現）。COM 物件只能在建立它的執行緒上用，所以展開和執行也送回同一條；一件工作超過 3 秒就改派別的執行緒（最多 4 條），排隊時選單已經關掉的直接略過。命令做完貼 `WM_APP_SHELL_DONE` 回主視窗（重新整理、顯示錯誤、繼續資料夾大小的計算；超過 60 秒沒回報就先放開計算），還在執行時關閉視窗會先詢問。`trace.log` 的「右鍵選單：其他程式的項目 毫秒」是每次向各程式要項目花的時間。右鍵拖曳的選單仍在介面執行緒上。
- **其他程式的項目**（`shellmenu.rs`）：照樣建立一個 HMENU 讓 `IContextMenu::QueryContextMenu` 填入，再由 `read_items` 讀出文字、狀態與圖示（純資料 `Item`，程式自己畫的項目先畫成圖）。每次按右鍵都重新問 Windows，所以不必認識個別程式，之後安裝的也會出現。支援的寫法：
  - 圖示：32 位元點陣圖、沒有 alpha 的舊點陣圖（和左上角同色當成透明）、`SetMenuItemBitmaps`、`HBMMENU_CALLBACK`（請程式在黑底與白底各畫一次，由差值算出透明度）。
  - 子選單展開時才送 `WM_INITMENUPOPUP`（只送一次）再讀，可以一層接一層；沒有文字的 `MFT_OWNERDRAW` 項目留一塊給程式自己畫。
  - 不照位置、插到整個選單最前面的項目（`gather_strays`）：重複的拿掉，其他的搬回 Windows 項目那一段。
- **測試清單**：檔案、多選、資料夾、空白處、側欄、分頁的右鍵選單；「新增 ▸」「傳送到 ▸」「開啟檔案 ▸」；7-Zip、Git 之類的項目要有圖示、按了要執行；程式開著時安裝一個會加右鍵項目的程式，不必重開就要出現；很慢的外掛（在測試版的 `Job::Build`、`Job::Invoke` 暫時加 `sleep`）：選單照樣很快出現、項目收在「其他程式的項目」、好了自己出現，命令執行中可以照常操作、關閉視窗會詢問；深色、150% 大小、選單靠近螢幕四邊、兩個不同縮放的螢幕。

### 精簡右鍵選單

**各處的「…設定」**：預覽視窗與窗格、清單空白處、欄位標題、側欄空白處與標籤標題、左上角圖示、分頁、自己畫的標題列，右鍵選單最下面有一項直接打開設定的那個分類（命令是 `id::SETTINGS_PAGE` 加分類編號，文字在 `settings_dialog::link_text`）。檔案、資料夾的選單不加；精簡選單一定留著；選擇器沒有。原本沒有選單的地方以 `WM_APP_SETTINGS_MENU` 交給主視窗開。預覽元件（PDF、Office）的內容是別的程式的視窗，右鍵由它自己處理，要按在預覽的標題或邊緣。

「設定 › 右鍵選單」（`CompactMenu`，預設關）打開時，清單、空白處和側欄資料夾的右鍵選單只顯示勾選的項目，最下面加「顯示其他選項」（`id::MORE_OPTIONS`）在同一個位置打開完整選單；按住 Shift 按右鍵直接開完整的（`shellmenu::popup_compact`、`keep_cmds`）。資源回收筒、網路的選單不變。

- **項目的代號**（`feather_core::menufilter`，有單元測試）：Stillfeather 自己的命令是 `BUILTINS` 裡固定的代號；其他程式的項目用 `v:動詞`，沒有穩定的動詞時用 `n:名稱`，名稱裡的檔名換成「…」（壓縮檔保留副檔名，「….zip」和「….7z」分開；引號裡不是檔名的字照舊），換一個檔案還認得出是同一項。同名的多個代號在設定裡併成一列。
- **預設**：沒動過的照預設（`BUILTINS` 的預設值、`shell_default`）；動過的記在 `CompactMenuShow`、`CompactMenuHide`。
- **清單怎麼來**：兩種選單出現時把其他程式的項目記進 `menu-items.json`；第一次打開「右鍵選單」這一頁時，再用 `%TEMP%\Stillfeather-menu-<程序>` 裡的範例檔案向背景執行緒要一次（`menuitems::Scan`，最多 15 秒，結束後刪掉範例），剛裝好的程式也列得出來。勾選清單是自己畫的子視窗（`checklist.rs`）。
- 空白處的「檢視」「排序方式」子選單由 `viewmenu::compact_submenus` 產生。

## 清單縮圖

和檔案總管一樣，只在圖示類的檢視（超大、大、中圖示、並排、內容）顯示，方格邊長就是那個檢視的圖示大小（依 DPI 縮放）。

- **哪些檔案**：圖片（包括相機 RAW）、影片，以及常有縮圖處理程式的 PDF、SVG、PSD、AI、EPS（`feather_core::thumbs::wants_ext`）。同一個副檔名連續三次取不到、一次都沒成功，就認定這台電腦沒有它的縮圖處理程式，這次執行不再試（例如沒裝 PDF 縮圖程式時）。
- **資料夾**（`feather_core::thumbs::folder_preview`）：工作程序先列舉資料夾第一層（最多 1,000 個項目，`FindFirstFileExW` 基本資訊），有圖片或影片才取 Windows 的資料夾縮圖（對資料夾呼叫同一個 `IShellItemImageFactory`，資料夾圖示裡露出相片，同檔案總管）；沒有就回報取不到，照常顯示資料夾圖示（沒有相片時 Windows 的資料夾縮圖也只是資料夾圖示）。找到的相片都還在雲端時加 `SIIGBF_INCACHEONLY`；內容還沒從雲端列出來（`FILE_ATTRIBUTE_RECALL_ON_OPEN`）的資料夾不列舉。資料夾沒有副檔名，不算進「同一個副檔名連續取不到」（沒有相片的資料夾很常見）。快取的鍵含資料夾的修改時間，裡面多了、少了檔案時會變，加了相片就重新取。
- **工作程序**（`src/win/thumbs.rs`）：縮圖在子程序產生（`Stillfeather.exe --thumb-worker`，從標準輸入一行一個要求，回傳標頭加 BGRA 像素；格式在 `feather_core::thumbs`，有單元測試）。第三方縮圖處理程式在裡面當掉或卡住時，只有子程序結束，那個檔案改顯示圖示；一個縮圖超過 15 秒就結束子程序，下一個要求再開新的。和快速預覽（每個檔案一個短命的子程序）不同，這個子程序一次處理很多個；最多同時兩個，閒置一分鐘就結束，以較低的優先順序執行。
- **怎麼取**：Windows Shell 的縮圖介面（`IShellItemImageFactory`，`SIIGBF_THUMBNAILONLY`），會用到系統的縮圖快取。雲端尚未下載的檔案加上 `SIIGBF_INCACHEONLY`，只用快取裡已有的，不觸發下載。
- **何時取**：清單自繪時才要求畫面上的項目，最後要求的先做（捲動後新出現的優先）。換資料夾、分頁或檢視時丟掉還沒開始做的要求。
- **怎麼畫**：有縮圖的項目，清單的圖示改成透明的那一格（`Icons::blank_index`，小圖示與大圖示清單用同一個索引），縮圖在自繪的最後（`CDDS_ITEMPOSTPAINT`）畫在圖示的位置：不放大，圖示檢視貼齊方格底部（靠近名稱），並排與內容垂直置中。沒有透明資訊的（JPEG 的 Alpha 全為 0）當成不透明直接複製；有透明的轉成預乘後用 `AlphaBlend`，選取與懸停的底色會透出來。收到結果後合併在 60 毫秒內重畫一次。
- **快取**：約 128 MiB、最多 1,500 張（每張是一個 GDI 物件）；鍵是路徑、修改時間、大小與邊長，所以檔案改過就重取。取不到的也記住，不重試。

## 屬性欄（拍攝日期、尺寸、長度）

詳細資料檢視的「拍攝日期」「尺寸」「長度」三欄（清單的第 5～7 欄，所在位置一律在最後）。手機或相機匯入的相片，修改日期常常是複製的時間，依拍攝日期排序才找得到。

- **何時顯示**（`App::media_sync`、`pane::MediaCols`）：相片資料夾（`Tab::media`，圖片與影片佔一半以上）、依這三欄排序，或搜尋了拍攝日期（`taken:`）時。拍攝日期與尺寸要有圖片或影片，長度要有影片或音樂；依哪一欄排序時那一欄一定顯示。欄寬在名稱保留 `NAME_MIN` 之後放得下才給（拍攝日期優先，再來尺寸、長度；放不下時先拿掉類型欄）。所在位置只有搜尋結果才顯示（`column_widths`，有單元測試）。
- **資料**（`src/win/media.rs`、`feather_core::media`）：跟 Windows 的屬性系統要（`SHGetPropertyStoreFromParsingName`）：System.Photo.DateTaken；影片沒有時用 System.Media.DateEncoded（媒體建立日期）；System.Image.HorizontalSize／VerticalSize，沒有時用 System.Video.FrameWidth／FrameHeight；System.Media.Duration（只讀影片與音樂）。和檔案總管的同名欄位是同一份資料。雲端尚未下載的檔案用 `GPS_FASTPROPERTIESONLY`，不觸發下載。
- **工作程序**：屬性在子程序讀（`Stillfeather.exe --media-worker`，從標準輸入一行一個「編號\t路徑」，回答一行「編號\t拍攝日期\t長度\t寬\t高」；格式在 `feather_core::media`，有單元測試）。第三方的屬性處理程式（影片解碼器、RAW）當掉或卡住時只有子程序結束；一個檔案超過 10 秒就結束子程序，那個檔案當成沒有資料。一個工作執行緒、一個子程序，閒置一分鐘就結束，以較低的優先順序執行。
- **何時讀、怎麼補上**：清單內容換了（`refresh_list`、`restore_view`）時，顯示屬性欄的分頁裡還沒有資料的項目依清單順序排進佇列，畫面上的先讀（從最上面看得到的那一列往下，再繞回開頭），左欄先、右欄後；換資料夾或分頁時丟掉還沒開始做的。結果放進快取（鍵是小寫的完整路徑，記下修改時間與大小，檔案改過就重讀；超過 30 萬項時整個清掉），每 150 毫秒合併一次補進顯示中的分頁（`Entry::media`）。依屬性欄排序時重新排序（保留選取與捲動位置），否則只重畫。自動重新整理讀回來的新項目直接從快取補上，不必再讀。
- **排序**（`feather_core::sorting`）：`COL_TAKEN`、`COL_DIMENSIONS`（像素數，相同時比寬度）、`COL_DURATION`；從選單選時從新的、大的、長的開始。沒有資料的項目（還沒讀到、讀不到）不論方向都排在最後面，彼此依名稱遞增（同檔案總管）。「排序」選單：相片資料夾的「拍攝日期」在第一層，其他在「更多選項」。
- **搜尋的 `taken:`**：寫法同 `dm:`（`taken:2024-07`、`taken:thisyear`、`taken:2024-07..2024-08`，也接受 `datetaken:`）。列舉的執行緒只先留下圖片與影片（`Filter::matches`），收集結果的執行緒再用同一種工作程序讀屬性篩選（`fs::search`），讀到的屬性跟著結果走。結果數的上限（5 萬）算的是篩選前的圖片與影片。

## 備註

使用者給檔案、資料夾寫的說明（例如路徑只能用英文時，用中文寫它是什麼）。右鍵「新增備註…」／「編輯備註…」，選多個時寫同一則；顯示在清單第 8 欄「備註」、並排與內容檢視的名稱下面、狀態列，欄位被截斷時滑鼠停上去看全文；可以依備註排序（沒有備註的排最後）。

- **存放**（`feather_core::notes`、`win/app/notes.rs`）：設定檔旁邊的 `notes.json`（路徑 → 文字，最長 500 字、最多 20,000 則），不寫進檔案、也不用 NTFS 的替代資料流。主視窗、分出去的視窗與選擇器可能同時開著：每次改都在 `notes.json.lock` 鎖定下重讀、套上這次的改動再寫回（原子寫入）；視窗回到前景時重讀。讀不懂的檔案啟動時提示，下次寫之前先備份成 `notes.json.bak`。
- **跟著走**：改名、批次重新命名、移到新資料夾、背景的複製與搬移（用 `OpReport::created` 對出實際的名稱，Windows 改名成「名稱 - 複製」也跟得上）、拖放（交給 Windows 後每秒看一次做完沒，最多等 10 分鐘）、刪到資源回收筒（先記在 `Binned`，還原或 Ctrl+Z 拿回來，最多 2,000 則）、永久刪除（拿掉）與各種復原。資料夾裡項目的備註跟著資料夾走。
- **限制**：用檔案總管等其他程式改名、搬移的跟不上（舊路徑的備註還留著，檔案回到原路徑時又看得到；同時標了狀態的項目例外，見下一節）；搜尋不比對備註。

## 狀態與到期日

檔案、資料夾可以標進行中、等待中、未開始、完成，另外可以有到期日（只有日期）。右鍵「狀態」子選單（選的都一樣時那一項打點）；「到期日…」在日曆上選（「不設日期」是沒有到期日），沒標過狀態的一起標成進行中，選的到期日各不相同時預設不選、直接按確定不改（那顆鈕寫「不更改」）。不進 Ctrl+Z。資源回收筒、「網路」、手機裡的項目不能標。

- **存放**（`feather_core::status`、`win/app/notes.rs`）：設定檔旁邊的 `status.json`，鎖定、重讀、原子寫入、`.bak` 和備註同一套（`Stored`）。路徑 → 狀態＋到期日（`Mark`，4 位元組；`Entry::status` 放在原有的空隙裡，清單每一列的大小沒有變大），選填磁碟序號與檔案識別碼。「逾期」不存，用 `util::local_today()` 現算。
- **路徑跟隨**（`feather_core::pathmap::PathMap<T>`）：備註和狀態共用改名、搬移、刪到回收筒、還原、永久刪除的規則；複製出來的不帶狀態。
- **別的程式改名、搬走**（`win/filekey.rs`）：本機 NTFS、ReFS（卸除式磁碟用磁碟序號認）記下 `FILE_ID_INFO`。路徑還在就以路徑為準（順便更新識別碼，「存檔時換掉原檔」的程式不會弄丟）；只有路徑不見了才用 `OpenFileById` 找（只要讀屬性的權限，不需要系統管理員），找到的在 `$Recycle.Bin` 裡當成刪掉，是暫存名稱（`~WRL….tmp`）不跟。啟動後在背景查一次；讀到的資料夾少了記著的項目時再查那幾個（`Statuses::missing_in`）。找到搬走的就照搬移處理（那個項目的備註一起跟）。沒掛上的磁碟不動。跨磁碟、FAT／exFAT、網路位置跟不上。
- **顯示**（`pane.rs`）：詳細資料的「狀態」「到期」欄只在清單裡有標過的項目時出現（`HiddenColumns` 可以關）；欄寬量最寬的字、不截斷，放不下時依序拿掉類型、屬性欄、備註、所在位置、到期、狀態（`column_widths`、`NAME_MIN_MARKED`，有單元測試）。只有有狀態的列用自訂繪製畫膠囊（`theme::status_colors`），文字照樣由 `LVN_GETDISPINFO` 給。並排、內容檢視多一行（`fit_tiles`），圖示檢視不畫。狀態列與預覽窗格的「狀態」列（可以關）。
- **排序、篩選**：`COL_STATUS`、`COL_DUE`（沒有的永遠排最後，資料夾仍在前）；篩選籤 `status::Filter`（不限、未完成、逾期、四種狀態），清單裡有標過或正在篩時才出現，不算進 `has_chip_conditions`（只靠它不能搜尋）。
- **匯出匯入**（`transfer.rs`）：`Statuses` 區段不含磁碟序號和識別碼；同一個路徑用匯入的，其他保留；匯入後重新記識別碼。

## 專案頁

側欄「最近使用的檔案」下面的「專案」列出 `status.json` 裡的每一個項目（`win/app/projects.rs`）。借用搜尋結果的清單（`Tab::projects`，和 `recent` 合稱 `Tab::page_list()`），所以有「所在位置」欄、可以排序和篩選，離開時回到原本的資料夾。

- **側欄**（`tree.rs` 的 `sync_projects_node`）：只在「沒有 ↔ 有」狀態時插入或刪掉這一列，不重建整棵樹，展開的資料夾和捲動位置不動。
- **先顯示、再讀**：列先用紀錄裡的路徑、狀態、到期日組出來（`status::project_entry`，是不是資料夾先看有沒有副檔名），修改日期、大小、存不存在由背景執行緒讀（`projects::read`）：本機磁碟一次回報，網路位置一個主機一條執行緒、逐個回報，所以斷線的網路磁碟不會拖住其他列。分頁關掉、重新整理時用 `cancel` 和世代編號丟掉舊結果。
- **排序**：`status::project_rank`（逾期 → 依日期 → 沒有到期日 → 完成），放在搜尋結果的相關性分數裡，排序選單叫「到期順序」。`sorting::sort_mixed` 不把資料夾排在前面。
- **找不到的項目**（`Tab::gone`）：列變淡；打開時說明原因，右鍵只有「從專案移除」。不自動刪紀錄。
- 狀態改變（這個視窗，或切回視窗時重讀到別的視窗改的）由 `projects_changed` 加減列，已經讀到的日期、大小留著，選取和捲動位置不動。
- 拉出新視窗時 `detach::Transfer` 帶 `projects` 旗標，新視窗自己重新列一次。

## 側欄的圖示與名稱

- **不顯示**（設定的 `ShowBrand` 是 false）：標頭沒有高度（`Layout::brand` 的上下緣相同），資料夾樹從側欄卡片上緣 14 像素開始，補滿原本的空白；側欄的說明按鈕不顯示，改成右上角圓形按鈕的第一個（`App::help_top`，在雙欄、設定的左邊）。F1 照樣開說明。
- **換成自己的圖片**（`CustomLogo`）：設定 › 側欄圖示 按「換成圖片…」，用 Stillfeather 自己的選擇器選（`picker::choose_file`：寫請求檔、在另一個程序開 `--pick`，等待期間設定視窗停用但照樣處理訊息；請求帶 `no_system=1`，不顯示「使用 Windows 視窗」）。選好的圖片交給快速預覽的工作程序解碼（`preview::decode_image`，縮到邊長 384 以內；第三方的解碼器出錯也不影響），整理透明度（沒有 Alpha 的當成不透明，預乘過的換回未預乘），按「儲存」時寫成設定檔旁的 `sidebar-logo.bin`（`feather_core::brand`：`SFL1`、寬、高、像素；有單元測試）。啟動時直接讀這個檔，不必再解碼，原本的圖片搬走或刪掉也不影響。「用原本的圖示」儲存時刪掉它。
- **大小**：預設和原本的圖示一樣高（40 像素，依 DPI），寬度照圖片的比例，最寬到標頭的 55%（再寬就整張等比縮小），剩下的給草書字樣（`Logo::fit`）；以面積平均縮放成圖示（`icons::logo_icon`）。大小或圖片換了才重建（`App::brand_icon_key`）。
- **只拿掉名稱、大小與位置**（`ShowBrandName`、`LogoSize`、`LogoOffsetX`、`LogoOffsetY`）：版面都在 `feather_core::brand::header`（有單元測試，包括預設值在各種縮放與側欄寬度下和以前的版面逐像素相同）。單位由呼叫的人決定：主視窗傳實際像素（`HeaderSpec::for_sidebar(側欄寬, theme.s)`，偏移先乘上 DPI），設定視窗傳邏輯像素。
  - 大小 50%～300%（一次 10%），原本的圖示與自訂圖片都適用；不顯示名稱時自訂圖片最寬可以到整個標頭（從圖示原本的左緣到說明按鈕前），顯示名稱時照舊 55%；方形的圖示放大到比標頭寬時縮到標頭的寬度。
  - 位置是相對於原本位置的偏移（邏輯像素，設定裡一次 2）：往上、往左最多超出標頭 8（不碰到側欄卡片 24 的圓角）；往右不超出標頭，顯示名稱時還要留 48 給名稱；往下不限（設定檔能存的範圍是 −16～40，`Look::clamped`）。
  - 標頭的高度：圖示加上原本上下的空隙（4），至少原本的 44；往下移時再加上偏移。資料夾樹從標頭下緣開始（`tree_rect`），所以放大、往下移都不會蓋住樹。名稱與側欄的說明按鈕垂直對齊圖示的中間（`Layout::brand_band`）；草書字樣維持原本的高度，不跟著圖示放大。
  - 設定視窗用同一個函式（邏輯像素、「檔案瀏覽」填的側欄寬度）把偏移收進放得下的範圍再存，按了看不出差別的按鈕停用（例如已經到最右邊時的 →），所以不會有按了沒反應的情形；換了圖片、大小、名稱或側欄寬度時也重新收一次。主視窗的視窗比較窄、側欄被縮窄時再依實際像素收一次。
  - 設定檔裡這四項只是外觀：型別不對時用預設值、超出範圍時收進範圍，不讓整個設定檔讀不進來（`logo_look_is_lenient`）。預覽換圖片時標頭的高度可能跟著變，所以 `preview_settings` 換上預覽的圖片後再排一次版面。

## 背景圖

設定 › 個人化 › 背景（`settings_dialog.rs` 的 `P_BACKGROUND`），預設關閉。計算在 `feather_core::background`（有單元測試），視窗的部分在 `src/win/background.rs`。**沒開時不讀檔、不建立任何東西，畫法和以前完全相同**（畫面要逐像素一樣）。

- **怎麼鋪**：主視窗先畫自己的卡片與按鈕，再把圖片以「100% − 不透明度」混上去，最後才畫文字與圖示，所以文字不會變淡。子視窗（樹、清單、預覽窗格、分頁、按鈕…）設成 `WS_EX_LAYERED`，由 Windows 混合，捲動時不必自己重畫背景。子視窗能用這個樣式要靠 `src/app.manifest` 宣告支援 Windows 8 以上，拿掉就會失效（做不到時維持純色）。
  - 主視窗因此不能有 `WS_CLIPCHILDREN`（子視窗後面也要有圖），由 `layer_children` 切換；子視窗移動、顯示、隱藏時由 `child_proc` 重畫後面那一塊。開著時才建立的子視窗由 `WM_PARENTNOTIFY` 補上。
  - 子視窗底下留的是沒有蓋上底色的原圖，搬走或藏起來後、主視窗重畫前會露出來，看起來是閃一下黑塊。換資料夾、關分頁時動作列的按鈕會換位置，所以 `relayout` 搬動前先用 `cover_toolbar` 蓋住那一列（`Crossfade::cover`，不影響外層的淡化），底下畫好才淡出；沒開動畫時也蓋，畫好就直接拿掉。只用 `DwmFlush` 對齊時間不夠，照樣會閃。其他會搬動子視窗的地方也要先蓋住。
  - 拖邊框時（`backdrop_sizing`）暫時把全黑當成透明：分層的子視窗變大時，多出來的地方在畫好之前是全黑的，不這樣做會閃黑塊。
- **圖片**：用選擇器選，交給快速預覽的工作程序解碼，縮到長邊 3840 以內，存成設定檔旁的 `background.jpg`（模糊前的圖，不記原本的路徑）。讀不到或壞掉時用純色，不跳錯誤。高對比模式不畫。
- **標題列**（`src/win/caption.rs`）：有圖而且 `BackgroundTitleBar` 開著時自己畫，其他時候是 Windows 原本的（`App::use_own_caption` 切換，外框大小不變）。
  - `WM_NCCALCSIZE` 只把上面併進用戶區，左右和下面的邊框照舊；高度 `caption.height` 和原本的標題列一樣，`relayout` 從它下面開始排。新的版面從最上面算起時要加上它。最大化時扣掉螢幕外那一圈；螢幕有自動隱藏的工作列時在那一邊留 2 像素，不然會被當成全螢幕、叫不出工作列。
  - 拖曳、連點、貼齊由 `WM_NCHITTEST` 回傳的位置交給 Windows；標題列右鍵的系統選單不會自己跳出來，由 `system_menu` 叫出；放大鈕要回傳 `HTMAXBUTTON` 才有 Windows 11 的貼齊版面選單。按鈕上的按下不能交給 `DefWindowProc`，會畫出舊樣式的按鈕。
  - 主視窗只畫三顆按鈕，選擇器另外畫標題文字。`caption_color`（圖片上緣的平均色）仍會設給 Windows 的標題列和外框。
  - **標題列模糊**（`BackgroundTitleBlur`，沒有另外調過時不寫、和 `BackgroundBlur` 相同）：讀圖時只對最上面那一段多算一次（`top_band`），再往下一個標題列的高度慢慢過渡（`background::mix_top`），存在同一張圖裡。
- **讀取**：在背景執行緒依視窗大小解碼、裁切（`cover`，九宮格決定保留哪裡）、模糊（縮小後 `box_blur` 再 `enlarge`）。啟動時和建立介面同時讀（`start_backdrop`）；主視窗先用 DWM 的 cloak 藏著，套上圖、全部畫好才亮出來（`startup::reveal`，沒有背景圖時也是畫好才亮出來），不然還沒畫的子視窗、換標題列、子視窗變半透明都會閃白。最多等 250 毫秒（`REVEAL_MS`，在進訊息迴圈之前等，後面的啟動步驟卡住時視窗也看得到），超過就先用純色再換上。藏著的時候不能開淡化的覆蓋層（另外的視窗，會自己先出現，見 `util::cloaked`）。代價是沒有 Windows 的開窗動畫；有背景圖時視窗晚約 0.1 秒出現，但一出現就是完整的。改視窗大小時先拉伸舊的，停下 120 毫秒後才重算。
- **設定**：`Background`、`BackgroundOpacity`（70～100）、`BackgroundBlur`（0～100）、`BackgroundAlign`、`BackgroundTitleBar`（預設開啟）、`BackgroundTitleBlur`；都是預設值時不寫進設定檔，值不對時用預設值。
- **預覽**：選好還沒儲存的圖放在暫存資料夾（`background::Draft`，用完就刪）。只改了這一頁時走 `App::preview_backdrop`，不重新套用整個主視窗，拉桿才跟得上。
- **拉桿**（`src/win/slider.rs`）：Windows 內建的 `msctls_trackbar32`，用 `NM_CUSTOMDRAW` 換掉外觀，鍵盤與螢幕閱讀器照舊。

- **負擔**（2560×1440、詳細資料檢視 2000 個檔案連續捲動，處理器週期）：沒開時和改動前相同；開著時一般視窗約 1.0 倍、最大化約 1.16 倍。記憶體多出「視窗用戶區 × 4 位元組」（1280×800 約 4 MB、最大化約 14 MB）。視窗有一部分在螢幕外時捲動本來就要整片重畫，開著時約 1.4 倍。4K 沒有實測。用 `TotalProcessorTime` 量捲動會和 15.6 毫秒的刻度同步而失準，要用 `QueryProcessCycleTime`。

改到主視窗的繪製、版面或子視窗時，開著背景圖（淺色、深色、不透明度 70%）看過：各種檢視、雙欄、「本機」頁、收合側欄、搜尋框、預覽窗格（圖片、PDF、Word）、開檔視窗；拖邊框、最大化；切換資料夾與分頁不能閃；沒開時的畫面和改動前相同。

## 起始畫面

設定 › 起始畫面（`settings_dialog.rs` 的 `P_STARTUP`，清單在 `src/win/startlist.rs`）決定啟動時開什麼，設定檔的 `Startup` 是 `Restore`（繼續上次的分頁，預設）、`Home`（起始資料夾）或 `Folders`（指定的資料夾，清單在 `StartupFolders`）。舊版只有 `RestoreTabs`：沒有 `Startup` 時 `true` 當成 `Restore`、`false` 當成 `Home`；儲存時兩個欄位都寫（`RestoreTabs` 只在 `Restore` 時是 `true`），退回舊版也照樣讀得懂。

- **指定的資料夾**（`settings::clean_startup_folders`）：最多 20 個（`MAX_STARTUP_FOLDERS`），可以是本機、網路（`\\電腦\共用`）或手機裡的資料夾與「本機」頁；去掉空白、相對路徑與重複的。啟動時（`App::open_startup_folders`）左欄一個資料夾開一個分頁，第一個沿用啟動時的分頁並馬上讀取，其他切過去才讀；本機硬碟上已經不在的略過、狀態列說明幾個，一個都開不了就開起始資料夾。用 Win+E 啟動（`--open-home`）照起始畫面開，不另外多開首頁分頁；已經開著時按 Win+E 照舊開起始資料夾。同時帶了位置的啟動（雙擊資料夾、命令列）先開起始畫面，再開那個位置。
- **清單**：自己畫的子視窗（`FeatherFiles.StartList`，圖示、名稱、位置兩行與「⋮」選單：上移、下移、更換資料夾…、移除），方向鍵、Enter／空白鍵開選單、Delete 移除、Alt+↑／↓ 移動；放不下時細線捲軸一直看得到（`Thin::keep_visible`）。改的是複本，按「儲存」才寫進設定。「使用目前開啟的分頁」（`App::open_tab_folders`）帶入兩欄開著的資料夾，不含「最近使用」與資源回收筒。

## 還原上次的分頁

起始畫面是「繼續上次的分頁」（預設）時，主視窗正常關閉或 Windows 登出、關機（`WM_ENDSESSION`）時把分頁寫到設定檔旁的 `session.json`：左右欄的資料夾路徑、各欄選取的分頁、雙欄與作用中的欄（格式在 `feather_core::session`，有單元測試）。只記路徑，不記上一頁、下一頁與搜尋。

**鎖定的分頁**（分頁右鍵「鎖定分頁」，`Tab::locked`）：只擋使用者關分頁（×、中鍵、Ctrl+W、右鍵選單，都走 `close_tab_unless_locked`），換資料夾、拖曳排序、拖到別的視窗照舊（移到別的視窗時鎖定跟著過去，`Transfer::locked`；移走用的是 `close_tab`，不能擋）。記在 `session.json` 的 `Locked`（`Tabs` 的索引，舊檔沒有就是沒鎖定）。起始畫面不是「繼續上次的分頁」時只記鎖定的，啟動時由 `add_locked_tabs` 排在左欄最前面，已經開著同一個資料夾就鎖定那一個。主視窗在鎖定、解除時和啟動 10 秒後先寫一次（`remember_locked`），當掉或被強制結束也不會忘記；等 10 秒是避免一開就當掉的資料夾每次都開回來。資料夾這次讀不到也留著。「最近使用」「專案」「資源回收筒」不能鎖定（只記路徑，開不回來）。

- **啟動時**：在顯示視窗之前還原，每欄最多 50 個分頁。只有顯示中的分頁馬上讀取，其他分頁切過去時才讀（`Tab::restored`）。本機硬碟上已經不在的資料夾不還原；網路與抽取式磁碟不檢查，避免啟動時等它們回應（打不開時那個分頁顯示原因）。
- **讀完就刪**：啟動時讀出後立刻刪掉記錄，正常關閉時再寫。某個分頁的資料夾讓 Stillfeather 當掉時，下次就不會再開回那個分頁而一直當掉（也不會因此觸發「救援」）。
- **同時要開某個位置**：從 Win+E、雙擊資料夾或命令列啟動時，先還原，再把要開的位置開在新分頁（已經開著同一個位置就切過去；Win+E 時已經有首頁的分頁就切到它）。
- **選擇器**不還原也不記錄。關掉這個設定時，下次關閉會刪掉舊的記錄。
- **不重複開同一個資料夾**（`App::tab_with_folder`、`open_tab`）：開啟要求（Win+E、雙擊資料夾、其他程式）、「在新分頁開啟」、中鍵開新分頁、一次開好幾個資料夾、從別的視窗拖來的分頁、還原時併進來的獨立視窗分頁，遇到已經有分頁開著同一個資料夾（不分大小寫、結尾反斜線不算；還沒讀取的分頁看它要開的位置；搜尋結果與「最近使用」不算，作用中的分頁優先）就切到那個分頁，狀態列說明。「新增分頁」（＋、Ctrl+T，開在目前的資料夾）、「複製分頁」與 Ctrl+Shift+T 是明確要多一個，照樣開。
- **拖曳分頁的卡片**（`tabs::show_ghost`）：拖曳分頁、滑鼠不在自己的分頁列上時，游標右下方跟著一張小卡片（分頁的圖示與名稱，下一行說明放開會怎樣：在新視窗開啟、移到這個視窗、把視窗移到這裡，或在視窗裡、沒有作用的地方提示怎麼拖）。分層、滑鼠穿透、不搶焦點的最上層小視窗（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST`，Windows 11 圓角、`CS_DROPSHADOW`），放在游標旁而不是游標下，不影響 `WindowFromPoint` 找另一個視窗；靠近螢幕邊緣時換到另一邊。在自己的分頁列上只畫插入線，不顯示卡片。
- **分頁拖回主視窗**（`tabs::peer_at`、`app/detach.rs`）：每個視窗是自己的程序，拖曳分頁時用 `WindowFromPoint` 找滑鼠下的最上層視窗，視窗類別是主視窗或獨立視窗（含使用者名稱，見 `instance::main_class`）、而且滑鼠在它看得見的分頁列上（`FindWindowEx` 找 `FeatherFiles.Tabs`，上下多留 16 像素）就是目標。拖曳中 `PostMessage` `WM_APP_TAB_PEER`（螢幕座標）請它在那裡畫插入線，換了視窗或結束拖曳時請原來那個清掉。放開時把和拖出獨立視窗相同的內容（路徑、上一頁／下一頁、選取、排序、篩選、搜尋；`Transfer` 的 x、y 改放放開的螢幕座標）以 `WM_COPYDATA`（dwData `"FFT1"`，UTF-16，上限 4 MiB）送過去，先 `AllowSetForegroundWindow`。對方在 `WM_COPYDATA` 裡只收下、回傳 1（選擇器回傳 0），再 `PostMessage` 給自己插入（不在對方等待回覆時做動畫與讀取；已經開著同一個資料夾就切到那個分頁，選取拖來的項目）：依座標找哪一欄第幾個縫（不在分頁列上就放在作用中那一欄的最後面），插入、切過去、讀取，讀完才套用篩選與搜尋（和獨立視窗收到分頁同一條路，`incoming_tabs`，只是不回報到標準輸出）。這邊收到 1 才關掉分頁；獨立視窗移走最後一個就關閉（還有別的視窗開著，不記分頁）。主視窗唯一的分頁不能移走（`app::tab_can_leave`），拖它仍是移動視窗，避免主視窗關掉後分頁記錄重複。
- **獨立視窗**（拖出去的分頁，另一個程序）各自寫一份 `session-window-<程序編號>.json`（格式同 `session.json`）：Windows 登出、關機時，或它是最後一個關掉的 Stillfeather 視窗時（`other_windows_open` 用視窗類別找主視窗與其他獨立視窗）。還有別的視窗開著時關掉它，就是不要這些分頁了，只留鎖定的，沒有鎖定的就刪掉自己的那一份。主視窗啟動還原時把這些記錄的分頁（兩欄都算）依序併到左欄最後面，當成額外的分頁（切過去才讀），讀完就刪；沒有 `session.json` 也照樣還原，狀態列說明併進來幾個。起始畫面改成其他選項時只留鎖定的分頁。

尚未提供檔案總管的「分組方式」與「詳細資料窗格／預覽窗格」（Stillfeather 的預覽是滑鼠停在項目上或按住預覽鍵的快速預覽，見下方）。

## 視窗位置與起始資料夾

- **視窗位置**（`feather_core::placement`、`App::save_placement`）：主視窗關閉時（和登出、關機時）把「還原」狀態的位置、大小與是否最大化寫到設定檔旁的 `window.json`。下次開啟時先確認標題列還在某個螢幕的工作區上（拔掉外接螢幕、改解析度後可能不在了），不在的話只沿用大小、位置照預設。選擇器不讀不寫；開著多個視窗時最後關掉的算數。
- **起始資料夾**（設定 › 起始畫面，設定檔的 `StartFolder`，沒有＝使用者資料夾）：`App::start_folder` 給啟動時（沒有要還原的分頁）、Win+E、選擇器的後備位置用。本機上資料夾不見了改用使用者資料夾；網路位置不先檢查。「新增分頁」（Ctrl+T、分頁列的 +）開在哪裡看「新分頁開啟」（設定 › 起始畫面，設定檔的 `NewTab`：`Current`（沒有就是它）目前的資料夾、`ThisPC`「本機」頁、`Start` 起始資料夾；`App::new_tab_path`）。選擇器沒有分頁和「本機」頁，一律照舊。`StartFolder` 是 `::this-pc`（`paths::DRIVES_PAGE`）時開「本機」頁；選擇器沒有這一頁，改用使用者資料夾。

## 「本機」頁

- 位置是 `paths::DRIVES_PAGE`（`::this-pc`），分頁、上一頁／下一頁、還原分頁都把它當一般位置；`paths::is_drives_alias` 認得路徑框打的「本機」「此電腦」「This PC」、`shell:MyComputerFolder` 與它的 CLSID（目前資料夾裡真的有同名子資料夾時以子資料夾為準，`App::wants_drives_page`）。磁碟根目錄的「往上一層」也到這裡。
- 側欄上磁碟和手機是「本機」節點的子節點（`fill_drives`），箭頭收起或展開，收合狀態記在設定檔的 `DrivesCollapsed`。程式自己展開（重建側欄、拖著檔案停在「本機」上）走 `expand_quietly`，不改記住的狀態；「本機」收起時不像資料夾節點那樣釋放子節點。收合成圖示列的側欄沒有箭頭，磁碟照舊排成一排，收起來時不列。選擇器沒有「本機」，磁碟直接在「磁碟」標籤下、一定列出。
- 畫面是蓋在清單位置的另一個視窗（`win/drives.rs`：一頁一個視窗、每個磁碟一張卡片子視窗，卡片可以用 Tab／方向鍵移動、有螢幕閱讀器名稱），清單本身不填東西。排版與剩餘空間的文字在 `drivepage.rs`（有單元測試）。網路磁碟機排在最後（`App::drive_list`），和其他磁碟都有時分成兩組、各有標題（`Grid::grouped`），標題畫在容器上，不是子視窗。
- **網路位置**（`win/netplaces.rs`）：檔案總管「新增網路位置」加的，在背景讀「Network Shortcuts」裡的捷徑（`App::scan_net_places`，和找手機同樣的時機），只讀本機上的檔案、不連線；目標不是 `\\` 開頭的（FTP、網頁）不列。不讀剩餘空間，卡片上寫位置。它只是捷徑，所以右鍵選單和快速鍵都不給剪下、刪除（會動到 NAS 上真正的資料夾），也不接 Windows 的選單和內容（離線時會卡住介面）。側欄不列。右鍵選單的「移除」（`App::remove_net_place`）一律先問，只把捷徑丟進資源回收筒，裡面有子資料夾的不處理。空白處右鍵選單的新增、連線用 `rundll32` 開 Windows 自己的視窗，切回來時重新讀。剩餘空間沿用側欄那一份背景讀取（`refresh_drive_space`），讀到後 `drives_changed` 更新卡片。分頁在這一頁時排序、檢視按鈕停用。

## 手機與其他沒有磁碟代號的裝置

- MTP／PTP 的手機、相機沒有磁碟代號，只出現在殼層的「本機」虛擬資料夾裡，`GetLogicalDriveStringsW` 列不到。Stillfeather 把它寫成虛擬路徑 `::this-pc\裝置名稱\資料夾…`（`paths::DEVICE_PREFIX`），分頁、上一頁／下一頁、還原分頁、麵包屑照一般路徑處理；路徑框顯示和接受「本機\裝置\…」（`paths::friendly`／`device_alias`）。裝置路徑不能交給 `GetFullPathNameW`，改用 `paths::normalize_device`。
- `win/device.rs`：裝置是「本機」底下是資料夾、不是檔案系統、剖析名稱含 `\\?\` 的項目。列目錄用 `IShellItem2` 讀名稱、大小、修改時間（同一層同名的第二個起加「 (2)」，`paths::unique_name`），走過的路徑記著 PIDL（裝置清單變了就清掉）。右鍵選單、拖放（Windows 的 `IDropTarget`）和剪貼簿用 PIDL；複製、搬移、刪除、改名、新增資料夾用 `IFileOperation`，和檔案總管相同（進度與覆蓋詢問是 Windows 的視窗）。
- 裝置清單在背景讀（`App::scan_devices`：啟動、切回視窗、磁碟有變動、F5「本機」頁時），顯示在側欄「磁碟」和「本機」頁；正在看的裝置拔掉了就回「本機」。
- 不支援的部分：搜尋子資料夾、資料夾大小、縮圖、預覽、備註、釘選、批次重新命名、在這裡開 PowerShell、復原；手機上刪除不進資源回收筒（刪除前照永久刪除詢問）。開啟手機裡的檔案、以及在選檔視窗選手機裡的檔案，都先複製到 `%TEMP%\Stillfeather\phone\` 再交給程式（超過 7 天的啟動時清掉）；另存新檔和選資料夾不能選手機。

## 「網路」

- 清單和檔案總管的「網路」是同一個殼層資料夾（`win/network.rs` 的 `NETWORK_FOLDER`），在背景執行緒列舉。電腦寫成網路路徑 `\\電腦名稱`（`paths::unc_server`，點兩下用 `fs::list_shares` 列分享的資料夾，需要帳號密碼時叫 Windows 的登入視窗），其他裝置寫成 `::network\名稱`（`paths::is_network_device`），點兩下用列舉時記下的 PIDL 交給 Windows 開。圖示、類型（`System.Category`）和 PIDL 跟著列舉記下來，右鍵選單、內容和開啟不必再上網路查。
- 「網路」頁（`paths::NETWORK_PAGE`＝`::network`）和伺服器的分享清單是虛擬清單（`paths::is_virtual_list`）：不能新增、貼上、搜尋、改名、刪除或放東西進去；不掛資料夾變更通知，改成進來後隔 2、3、5、10 秒各重讀一次（裝置是陸續回報的）。清單沒有大小、日期欄和篩選籤。
- 側欄的「網路」節點（選擇器沒有）展開只列電腦。網路探索沒開時清單是空的（檔案總管也一樣），空白處的按鈕開 `control.exe /name Microsoft.NetworkAndSharingCenter /page Advanced`。

## 收合側欄

- 收合時沿用同一個 TreeView（鍵盤、拖放、右鍵選單、螢幕閱讀器照舊），只換畫法（`win/tree/rail.rs`）：建樹時不放子資料夾、列高跟著圖示大小、每一列畫置中的圖示，標籤標題畫成分隔線，名稱改用自己的提示框（樹狀圖內建的提示用 `TVS_NOTOOLTIPS` 關掉）。切換用的小箭頭是側欄和內容之間、垂直置中的按鈕（`controls::Kind::Edge`），分隔線其他部分照舊可以拖，拖曳中先藏起來。寬度是 `rail_width(大小)`，不影響展開時記住的側欄寬度；分隔線不能拖。整排比視窗高時 `fit_rail_rows` 先把列距縮緊（最少比圖示底色大 4 點）；還是放不下就不顯示捲軸（捲軸會把圖示擠歪）：樹狀圖往右加寬一個捲軸寬、用 `SetWindowRgn` 把那一塊裁掉，滾輪照常捲。狀態與大小是設定檔的 `SidebarCollapsed`、`SidebarIconSize`。
- 自繪列只畫有範圍的：樹狀圖量提示文字時也會送 `CDDS_ITEMPREPAINT`、範圍是空的，照畫會在左上角露出圖示的一角。
- 拖寬度的殘影：TreeView 變寬時系統只重畫多出來的部分，靠右對齊的剩餘空間、用量條與膠囊會留下舊的，所以寬度改變時整棵樹重畫（`App::relayout`）。

## 收合功能列

- 功能列（篩選籤與新增、剪下…排序、檢視那一排）下緣中間有一個橫的小箭頭（`Kind::Edge`，`id::TOOLBAR`，快速鍵表的 `toggle-toolbar`，預設沒有按鍵）。收合時整排控制項隱藏（`App::toolbar_hidden`），分頁列與清單往上補，只留箭頭的高度（10 像素）；狀態記在設定檔的 `ToolbarCollapsed`。選擇器一律顯示、沒有箭頭。
- 「側欄緊湊排列」的列高是 28（平常 36，都至少容得下內容文字），磁碟列的用量條跟著貼近下緣，名稱才不會被切掉（`tree.rs` 的 `COMPACT_ROW`）。每一層縮排 14，圖示左緣對齊標籤標題；不要加 `TVS_LINESATROOT`，最左邊會多空一格。
- 展開的側欄圖示大小是 `SidebarOpenIconSize`（收合的是 `SidebarIconSize`）：影像清單的格子、圖示字型（`App::tree_fonts`）與列高一起放大，每層縮排不變。
- 側欄窄時磁碟列的名稱優先（`sidebar::free_label`）：整個名稱放得下才寫「剩 N GB」，不夠寫「N GB」，再窄就不寫、只留用量條（一百 GB 以上不寫小數，`format::sidebar_free_space`，縮排一層後「剩」字才放得下）；名稱要截短時代號「(C:)」留著（`sidebar::split_drive_letter`），連代號前面的名稱都放不下時只寫「C:」。`SidebarDriveSpace` 關掉時（設定 › 檔案瀏覽「側欄顯示磁碟容量」）磁碟列不畫用量條、不寫剩餘空間，收合側欄的提示也不寫。

## 預覽窗格

- 清單右邊的子視窗（`win/inspector.rs`，類別 `FeatherFiles.Inspector`），開關和要顯示什麼在 `app/inspect.rs`。設定檔：`PreviewPane`（預設關）、`PreviewPaneWidth`（220～900，預設 300）、`PreviewPaneHidden`（取消勾選的項目，`settings::PaneItem`）。開關：右上角按鈕、快速鍵表的 `preview-pane`（預設 Alt+P）、「檢視 › 顯示」、設定 › 預覽。選擇器沒有窗格。
- 寬度取記住的值，但清單要留得下（單欄 320、雙欄 520，依 DPI 縮放）；剩下不到 220 就先不顯示，視窗拉寬再出現。拖左邊的分隔線調寬（`Drag::Inspector`）；雙欄的分隔比例照兩欄實際佔的寬度算，不含窗格。
- 內容跟著作用中那一欄：一個項目＝內容預覽加資訊列，多個＝個數與大小，「本機」頁選到磁碟＝容量。`App::sync_inspector` 可以常常呼叫，內容沒變不重新載入（比對路徑、大小、修改時間）；換項目時停 90 毫秒才載入，按住方向鍵不會每個都載。
- 內容和快速預覽共用 `preview.rs` 的載入與繪製（`load_into`、`paint_content`、`wheel_in`），世代編號是全域的，兩邊的結果不會串到對方（`WorkerMsg::Preview` 先給窗格）。快速預覽不讀的照舊不讀：雲端還沒下載的檔案（圖示也只依副檔名取）、手機、「網路」上的電腦和裝置。建立日期在背景讀。

## 資源回收筒

側欄「常用位置」的「資源回收筒」（`::recycle`，`win/recyclebin.rs`、`app/recycle.rs`）讀各本機與卸除式磁碟 `$Recycle.Bin\<目前使用者的 SID>` 裡的 `$I` 紀錄（格式同復原用的，`feather_core::undo`），最多 5 萬項。分頁進入搜尋模式（和「最近使用的檔案」一樣），依刪除時間由新到舊，「大小」「刪除日期」「原始位置」就是那幾欄。

- 清單項目的「資料夾」欄放記號（`feather_core::recyclebin::marked_dir`，`\u{1}原始資料夾\u{1}編號`）：控制字元不能出現在路徑裡，任何檔案操作都找不到它，不會動到原位置上後來建立的同名檔案。
- 能做的是預覽、還原、永久刪除、清空：貼上、重新命名、拖放、中鍵都不動作或說明原因；Enter、雙擊是快速預覽（讀 `$R` 資料）；右鍵是還原、快速預覽、開啟原始位置、永久刪除（空白處是重新整理、全選、清空）。預覽視窗多一個「還原」按鈕。工具列只有「刪除」能按（提示換成「永久刪除」），「新增資料夾」的位置換成「清空回收筒」。
- 還原（`fileops::start_restore`，背景執行緒）：原位置已有同名項目就不動；缺的上層資料夾建回來；把 `$R` 改名回原位置、刪掉 `$I`，再通知 Windows 更新資源回收筒。不記進復原紀錄。
- 永久刪除（`fileops::start_purge`，背景執行緒）：Delete、Shift+Delete、工具列與右鍵都走這裡（`delete_selection` 在回收筒裡改呼叫 `purge_selected`）。只接受成對、在同一個 `$Recycle.Bin\<SID>\` 裡的 `$I`／`$R`（`BinItem::is_record`，有單元測試）；`$R` 用一次 `SHFileOperation`（`FO_DELETE` 不帶 `FOF_ALLOWUNDO`）刪掉，確定不在了才刪對應的 `$I`，取消或失敗的項目留在回收筒裡。
- 清空（`fileops::start_empty`）：`SHEmptyRecycleBinW`（所有磁碟、目前使用者，`SHERB_NOCONFIRMATION | SHERB_NOSOUND`，大量項目時 Windows 顯示進度、可取消）。數量：回收筒畫面照清單，側欄右鍵用 `SHQueryRecycleBinW`。
- 兩者都先 `dialog::confirm_danger`（預設焦點在「取消」），完成後重讀開著的回收筒分頁；不記進復原紀錄。

## 快速前往、路徑補完與即時篩選

- **最近去過的資料夾**（`feather_core::recentdirs`）：每次換資料夾在背景寫進設定檔旁的 `recent-folders.json`（最新的在前，最多 50 個）。
- **快速前往**（Ctrl+P，`app/suggest.rs`、`win/suggest.rs`）：路徑列清空後列出最近去過與釘選的資料夾（最多 12 個），空白分開的每個詞都要出現在名稱或路徑裡，名稱符合的排前面。↑↓ 選、Enter 前往、Ctrl+Enter 新分頁、Shift+Enter 開上一層並選取、Tab 補成完整路徑。本機上已經不在的不列。
- **路徑補完**：在路徑框打路徑（含 `\`、`/` 或以 `~` 開頭）時列出目前這一層符合的子資料夾；只打一個詞時只列開頭相符的。只列舉本機磁碟（網路位置離線時會卡住介面）。`~` 展開成使用者資料夾。
- **即時篩選**：在搜尋框打字就用 `searchquery::Filter` 篩目前的清單（資料夾、最近使用、資源回收筒；`taken:` 要讀相片屬性，按 Enter 才作用），按 Enter 才照範圍搜尋。離開資料夾或搜尋結果時清掉搜尋框；新增資料夾、貼上時清掉會把新項目藏起來的篩選。

## 拖放

清單裡的檔案和資料夾可以直接拖曳，也可以從檔案總管或桌面拖進來。

| 放在哪裡 | 結果 |
|---|---|
| 清單中的資料夾列 | 放進那個資料夾 |
| 清單中指向資料夾的捷徑（含搜尋結果） | 放進它指向的資料夾 |
| 清單的其他地方（另一欄也一樣） | 放進該欄目前的資料夾 |
| 側欄的資料夾、常用位置或磁碟 | 放進那裡；停留一下會自動展開 |
| 側欄的「常用位置」標題或空白處 | 把資料夾釘選成常用位置 |
| 側欄的「資源回收筒」 | 刪除，流程和 Delete 鍵相同（`App::delete_paths`）；只接受左鍵拖曳 |
| 路徑列的某一層（例如 `Desktop`） | 放進那一層資料夾 |
| 分頁 | 放進那個分頁目前的資料夾；停留約半秒會切換到那個分頁，可以接著放進它清單裡的資料夾 |
| 檔案總管、桌面、其他程式 | 依對方的方式處理（例如附加到郵件） |

- 捷徑（`.lnk`）用 `recent::folder_target` 解析（一次拖曳裡每個捷徑只解析一次）；網路上的目標在背景確認連得到才標示可以放，離線時不卡住視窗。拖的就是那個捷徑（或選取裡包含它）時，在它自己那一列放開沒有反應。壞掉、指向檔案或程式的捷徑和空白處一樣。
- 移動、複製與建立捷徑由 Windows 執行，規則和檔案總管一樣：同一個磁碟預設移動、不同磁碟預設複製；按住 Ctrl 複製、Shift 移動、Alt 建立捷徑。
- **右鍵拖曳**：放開時由 Stillfeather 顯示選單（`dragdrop.rs` 的 `right_drop`、`dropmenu.rs`），也可以放回原本的資料夾（沒有「移動到這裡」，預設「複製到這裡」）。
  - 放開時 `IDropTarget::Drop` 的按鍵狀態已經沒有右鍵，要在 `DragEnter`／`DragOver` 記下。Windows 的資料夾拖放目標也是這樣判斷左右鍵：轉交時 `Drop` 不帶右鍵，它就照左鍵處理、不出選單。
  - 粗體的預設項目：用左鍵（加目前的 Ctrl／Shift／Alt）對 Windows 的拖放目標做一次 `DragEnter` 問效果。選「複製／移動／建立捷徑」後用左鍵加 Ctrl／Shift／Ctrl+Shift 重新 `DragEnter`、`DragOver`、`Drop`。
  - 其他程式的項目（解壓縮等）：`HKCR\Directory`（磁碟是 `Drive`）與 `HKCR\Folder` 的 `shellex\DragDropHandlers`，略過 `Shell Extensions\Blocked` 裡停用的；每個建立後以 `IShellExtInit` 交給目的地資料夾與拖曳資料，再 `QueryContextMenu`（各分一段命令編號，選單訊息依編號與子選單分給它們）。只用 `IExplorerCommand` 或 MSIX 宣告拖放選單的程式查不到（NanaZip 沒有提供拖放選單）。
- 從 Stillfeather 拖出時，游標上會跟著一個半透明的「分身」：項目的大圖示加上名稱標籤，多選時最多疊三個圖示並在右上角顯示數量。拖曳中也會顯示說明（例如「移動到 下載」「釘選到 常用位置」），放置的位置以重點色外框標示；拖到清單或側欄的上下邊緣會自動捲動。
- **拖到資源回收筒**（`Zone::Recycle`）：放開後才由訊息迴圈刪除（`DELETE_DROPPED`），不在拖放的回呼裡跳對話方塊；回報給來源的效果是「沒有動作」，不然來源程式可能自己再刪一次。裡面有磁碟、共用資料夾本身、手機上的項目或已經在回收筒裡的，整批都不接受（`paths::recyclable`）。
- 不能放進被拖曳的資料夾本身或它的子資料夾；左鍵拖曳也不會放回原本所在的資料夾。
- **測試清單（右鍵拖曳）**：壓縮檔拖到同一個資料夾的空白處、拖到子資料夾、另一欄、側欄、路徑列、分頁；裝了 7-Zip／WinRAR／Bandizip 時有解壓縮項目、按了要執行；複製、移動、建立捷徑、取消、Esc；從檔案總管拖進 Stillfeather；Ctrl+Z 復原移動。
- 放開後會自動重新整理；在背景進行的大量複製，清單也會隨著進度自動更新（見「自動重新整理」）。

## 框選與空白處

詳細資料檢視和檔案總管一樣，一列的「項目本身」只到圖示左邊一點與最後一欄的右緣，旁邊沒有資訊的地方是空白處（`win/marquee.rs`）。

- **項目本身**：選取與懸停的底色只畫在這裡（`App::item_capsule`）。按在上面照舊交給清單：點選、整列任何一欄都可以拖放檔案、雙擊開啟、右鍵是項目的選單。
- **空白處**：圖示左邊的留白、最後一欄右側沒有資訊的地方、最後一列下面。按住拖曳拉出方框，選取碰到的項目；只點一下是取消選取（按著 Ctrl、Shift 時保留）；按右鍵先取消選取，再顯示資料夾空白處的選單。滑鼠在空白處不顯示懸停的底色、不預覽。
- **框選**：沒按按鍵時只選方框碰到的；按住 Ctrl 時反轉，Shift 時加進原本的選取（依按下時的按鍵）。只在空白處上下拖、還沒碰到項目時不會選到東西。方框半透明、重點色外框。起點記在內容座標（以第一列左上角為原點），拖到清單上下緣外會自動捲動、越遠越快，起點仍固定在原本的位置；每次只改有變化的列（`feather_core::marquee`）。
- **拖曳要跟得上滑鼠**：方框畫在兩個疊在清單上的透明視窗上（填色一個：透明色以外整窗半透明；外框一個：透明色以外不透明；都不接收滑鼠也不會被啟用），清單完全不用重畫（原本畫在清單裡，每次移動都要重畫方框蓋到的整片列）。這兩個視窗開始拖曳時就蓋滿放列的地方、之後不再改大小，滑鼠每動一下只把變動的部分設成要重畫並馬上畫好：填色是舊方框與新方框不重疊的部分，外框是新舊方框的四條邊（`feather_core::marquee::changed_area`、`edges`）。以前方框本身就是視窗，每動一下要改兩個分層視窗的大小、整片重畫，方框越大越卡。視窗建立時完全透明，第一次畫好透明色後才換成真正的透明度，不會閃一下。碰到的列直接換成選取、不播淡入動畫，並馬上重畫（滑鼠一直動時清單的重畫會一直排在滑鼠移動後面，選取的底色就跟不上方框）。狀態列最多每 0.1 秒更新一次，放開時再更新一次。
- **選取改變的通知要合併**：清單每改一列的選取就通知一次（`LVN_ITEMCHANGED`），框選、全選、Shift 點選時一次就是幾十、幾百次。`App::selection_changed` 只記下「這一欄的選取改了」並貼一個 `WM_APP_SELECTION` 給自己，同一輪訊息裡的通知合併成一次；拖曳選取中（自己的框選，或清單內建框選開始時送來的 `LVN_MARQUEEBEGIN`、到清單不再抓著滑鼠為止）最多每 0.1 秒更新一次（`TIMER_SELECTION`），選取直接換上、不播淡入。選取改變只重算、重畫狀態列那一行（`update_selection_footer`），不走會重畫整個主視窗與分頁列的 `update_chrome`；主視窗重畫時也只為需要重畫的範圍配緩衝點陣圖（`theme::Buffered::part`），狀態列淡入時不必每一格都重畫整個視窗。
- **點兩下回上一層**（`Settings::double_click_up`，設定檔 `DoubleClickUp`，預設開；勾選框在 設定 › 快速鍵 › 移動與搜尋「上一層」那一列，畫在 `win/keylist.rs`）：`blank_double_click` 在第一下按在空白處時記下欄與分頁，第二下（`WM_LBUTTONDBLCLK`）是同一個分頁、仍在空白處、沒按 Ctrl／Shift／Alt、不是正在改名，才貼 `WM_APP_BLANK_UP` 回上一層。第一下按在項目上（例如雙擊資料夾進去後原地又按一下）不算。四種檢視與空資料夾都一樣。
- **為什麼要自己接手**：清單是整列選取（`LVS_EX_FULLROWSELECT`），對清單來說圖示左邊的留白也算那一列，內建的框選又只能從最後一列下面開始，資料夾一滿一頁就沒地方拖。所以在空白處按下時由 `marquee.rs` 抓住滑鼠、自己畫方框與改選取；按在項目上的不攔。
- **留白從哪裡來**：名稱欄的項目往右縮排一格（`LVIF_INDENT`，一格是小圖示的寬度，只有詳細資料檢視有作用），圖示不貼著清單左緣，名稱欄的標題也跟著右移對齊。名稱欄不撐滿整個寬度：先給到 320 像素（依 DPI 縮放，含縮排；顯示備註欄時 280，多出來的給備註），檔名比較長時再照最長的檔名加寬（`widen_name`）：先用右邊多的空白，再向備註欄借（資料夾裡有備註時留 130，都沒寫時讓到 70），其他欄不動。最長的檔名由 `entry::widest_names` 依字數挑 24 個再用字型量，記在 `Tab::long_names`，項目換了（`refilter`）才重算。最後一欄右邊留下約清單寬度 1/6 的空白，可以點一下取消選取、從那裡框選；名稱欄不夠 180 像素（跟著文字大小放大）時才吃掉這段空白，最少留 32 像素。放不下時所在位置欄先縮窄，搜尋時再拿掉類型欄換位置，最後才拿掉所在位置；一般資料夾則拿掉類型欄。備註欄排在修改日期後面：名稱保留 180 之後放不下時，大小欄改窄、名稱欄最少讓到 150（日期照樣完整），再放不下就不顯示；有備註欄時右邊只留約 1/10 的空白。設定 › 清單欄位（`HiddenColumns`）可以把名稱以外的欄藏起來（`pane.rs` 的 `column_widths`，有單元測試）。
- **所在位置欄**：只有搜尋結果才有（一般資料夾每一列都一樣，不顯示）。搜尋目前的資料夾時寫成從搜尋起點開始的相對位置（`paths::relative_location`：起點資料夾本身寫它的名稱，起點外面的照舊寫完整路徑，有單元測試；`pane.rs` 的 `location_text`），搜尋整台電腦是完整路徑。預設 160 像素（跟著文字大小放大，以前是 280）；被截斷、或顯示的是相對位置時，滑鼠停在那一格就在格子正下方顯示完整位置（`App::update_location_tip`，獨立的追蹤式提示，不會蓋住滑鼠；滑鼠移到提示上時穿過去，懸停預覽照常換項目）。移到別格、離開清單、捲動、點擊或按鍵時收起。
- **欄位分隔只在標題上**：系統的清單主題在詳細資料檢視會畫貫穿清單的欄位直線（和欄位標題的分隔對不齊；淺色時最後一欄右邊還有一條藍線）。線連項目底下都有（畫在每一列的背景裡）。清單的自訂繪製在每一列的 `CDDS_ITEMPREPAINT`、畫選取底色與文字之前，只把各欄分界左右各 2 像素用卡片底色蓋掉（`clear_row_column_lines`；文字離分界都有留白，接著畫的選取、懸停底色照常蓋過去），`CDDS_POSTPAINT` 再把最後一列下面、最後一欄右邊蓋掉（`clear_beyond_rows`，這兩塊一定是空白）。Stillfeather 是作用中的視窗時，滑鼠換了懸停的項目，清單會不經 `WM_PAINT` 直接在畫面上重畫那幾列（系統的懸停淡入），所以不能有「先蓋掉、再畫回來」的中間狀態。試過但不行的做法：`CDDS_PREPAINT` 整片蓋——直接重畫時 DC 沒有剪到那幾列，其他列被擦掉；每一列整列蓋——滑鼠移過時會閃；只在 `WM_PAINT` 裡整片蓋、或自己用 `WM_PRINTCLIENT` 做雙重緩衝——直接重畫的那幾列沒蓋到，線會閃一下。
- **系統清單的轉場動畫一律停掉**（`pane.rs` 的 `stop_list_animations`）：Stillfeather 是作用中的視窗時，清單主題會播放懸停、選取的轉場（例如滑鼠離開一列時的淡出，用 BufferedPaint 動畫），第一格只畫一條底色、沒有文字與 Stillfeather 自己的選取底色，錄影看得到那一列閃一下（滑鼠移過時「閃一下」就是這個）。懸停與選取的淡入淡出本來就由 `list_fx` 自己畫。`list_subclass` 在滑鼠、按鍵、焦點、`WM_PAINT`、`WM_TIMER` 交給清單處理之後，用 `BufferedPaintRenderAnimation` 畫進一個看不到的記憶體 DC 檢查有沒有動畫在播放（有才傳回 TRUE），有就 `BufferedPaintStopAllAnimations` 並立刻同步重畫整個清單（`InvalidateRect` + `UpdateWindow`，重畫期間不再檢查），閃的那一格來不及顯示。
- **圖示檢視沒有選取時收走焦點**（`App::folded_focus`、`fold_focus`、`unfold_focus`，`win/pane.rs`）：清單會把有焦點的項目的名稱整個展開，取消選取後焦點還在，長檔名就壓在下面的圖示上。所以用滑鼠取消選取後收走焦點、記住是哪一列，按鍵時放回去，方向鍵從原本的項目繼續。要知道焦點在哪一列時用 `focused_row`，不要直接問清單。
- **清單的懸停自己追蹤**（`App::list_hot`、`set_list_hot`、`refresh_list_hot`）：只停轉場還不夠——錄影逐格看，滑鼠離開一列時，清單會先直接在畫面上畫一格只有系統懸停底色（帶欄位分隔）、沒有文字的列，下一格才由正常的重畫補回來。圖示等其他檢視則是懸停的項目一直蓋著系統主題的藍色（自訂繪製拿掉 `CDIS_HOT` 也沒用）。所以每一種檢視裡滑鼠沒按著時的 `WM_MOUSEMOVE` 不交給清單（`list_subclass`，按著時照常交給清單，拖曳等才正常），清單永遠沒有懸停項目（按著時記下的由 `drop_native_hot` 清掉；`LVM_SETHOTITEM` 送 -1 有時沒作用，雙擊開資料夾後會一直蓋著系統的藍色，這時改讓清單處理一次 `WM_MOUSELEAVE`）；滑鼠下的那一列由 `hover_row` 判斷（項目旁邊的空白不算），換了就把新舊兩列標成要重畫，`CDDS_ITEMPREPAINT` 用 `list_hot` 取代 `CDIS_HOT`，淡入淡出照常由 `list_fx` 畫。滑鼠離開清單、捲動、按鍵與清單內容換了之後依滑鼠目前的位置重新判斷。代價是清單自己的名稱提示（`LVS_EX_LABELTIP`）收不到滑鼠移動，改由 Stillfeather 自己顯示（見「名稱提示」），分隔只留欄位標題上那段淡淡的短線，和檔案總管相同。
- **詳細資料以外的檢視，清單沒有自己的底色**（`set_list_background`，`LVM_SETBKCOLOR` 設 `CLR_NONE`）：有底色時，清單畫圖示、並排與內容檢視的格子之前會先用它填一次，選取和懸停的底色就被蓋掉。整片底色改在 `CDDS_PREPAINT` 填；清單量文字大小時也會送 `CDDS_PREPAINT`（畫到一半也會），那時 `rc` 是空的，不能填，不然會蓋掉畫好的項目。
- **清單、小圖示檢視整格自己畫**（`draw_compact_item`）：清單自己畫的圖示緊貼格子左緣，選取底色左邊沒有留白，又沒有辦法只移動圖示。圖示和名稱的位置都從 `cell_parts` 來，疊在圖示上的標記用 `icon_rect`，不要直接用 `LVIR_ICON`。改名框由清單擺放，`rename_edit_proc` 把它往右推，不蓋住圖示。
- **清單空著時的說明**（`pane.rs` 的 `empty_message`、`App::paint_empty_message`，畫在 `CDDS_POSTPAINT`，各種檢視都有）：在欄位標題下面、略偏上置中寫「這個資料夾是空的」；有篩選條件（類型、日期、大小）卻沒有符合的項目時寫「沒有符合『圖片』的項目」，下面一個膠囊形的「清除篩選」按鈕（位置記在 `App::empty_clear`，`list_subclass` 在 `WM_LBUTTONDOWN` 判斷點中就呼叫 `clear_filters`，`WM_SETCURSOR` 換手形游標）；搜尋沒有結果寫「找不到符合『…』的項目」；讀不到、取消時把狀態寫在清單上；選擇器的檔案類型藏起全部檔案時另有說明。讀取中、搜尋中、還沒讀取的還原分頁不顯示。清單改變大小時整個重畫，字跟著置中。
- **其他檢視的框選**（圖示、並排、內容、清單、小圖示）：項目之間本來就有空白，但清單內建的框選固定是系統的藍色，所以左鍵一樣由 `marquee.rs` 接手（`Layout::Grid`；右鍵照舊交給清單）。按在哪裡算空白由 `LVM_HITTEST` 判斷。項目排成整齊的格子，量前幾個項目的位置就算得出方框碰到哪些（`feather_core::marquee::Grid`），不必一個一個問，兩萬個項目也不會卡；圖示檢視的項目有高有矮，只有方框上緣穿過的那一行另外問高度。清單檢視問不到 `LVM_GETITEMPOSITION`，改用項目的範圍；它只能左右捲、一次一欄，自動捲動每 `COLUMN_TICKS` 次捲一欄。
- 只能選一個的清單（選擇器開單一檔案時）沒有框選。換資料夾、重新整理或換檢視時取消進行中的框選（列號已經對不上）。

## 自動重新整理

畫面上顯示的資料夾（單欄一個、雙欄最多兩個）有變更時，清單會自己更新，不必按 F5。

- **通知來源**：`SHChangeNotifyRegister`，和檔案總管視窗相同。Stillfeather、檔案總管等透過 Windows Shell 的操作立即收到；其他程式直接寫入檔案系統的變更（下載、解壓縮、編譯輸出）也會收到。監看由 Windows 殼層（explorer.exe）代為進行，Stillfeather 自己不開啟資料夾的監看代號，所以不會因此多擋住資料夾改名、刪除或「安全地移除硬體」。
- **節奏**：收到通知後等 0.2 秒再讀，同一批變更一起處理；之後連續有變更時，同一個分頁約每秒更新一次（大量複製進行中，清單跟著進度增加，不會一直重讀）。重新讀取在背景執行緒，不顯示「正在讀取」，也不擋住其他操作。
- **不閃、不跳**：讀回來的內容（名稱、類型、大小、修改時間）和畫面上完全相同時什麼都不動。不同時才換掉，並以路徑還原選取與焦點；捲動位置不動，不會回到頂端。有焦點的項目被刪除時，焦點留在原來的位置附近，鍵盤可以接著操作。滑鼠下的項目換了，懸停預覽會關掉重新計時。
- **等使用者忙完**：正在重新命名、拖放、選單開著、按著滑鼠（框選、拖分隔線）或移動視窗時，先等 0.4 秒再試，不會在操作到一半時換掉清單。
- **資料夾本身**：正在看的資料夾（或它的上層）被改名、搬到別處時，分頁改顯示新的位置（路徑列與分頁標題一起更新）。被刪除（包括丟進資源回收筒）時改顯示還在的上一層，並在狀態列說明。只是暫時讀不到（例如網路斷線）時保留畫面，不會跳走；確認資料夾在不在是在背景執行緒做的，網路逾時不會卡住視窗。
- **側欄**：側欄裡已展開的同一個資料夾跟著加入新的子資料夾、移除不見的，其他已展開的子資料夾不會被收合。F5 或 Stillfeather 自己的檔案作業之後也一樣。
- **隱藏中的分頁**不監看；切回那個分頁（或雙欄重新顯示右欄）時在背景補讀一次，有變才更新。搜尋結果不自動更新。
- **資源回收筒畫面**：顯示中的回收筒分頁監看各本機與卸除式磁碟的 `$Recycle.Bin`（含子資料夾，`recyclebin::roots`），通知路徑在回收筒裡、或看不出是哪個資料夾時，在背景重讀清單（`WorkerMsg::RecycleAuto` → `on_auto_bin`），紀錄有變才換，選取、焦點與捲動位置以紀錄檔對回去（清單記號裡的編號每次讀都會變，見 `pane::row_key`）。切回分頁、切回視窗、插拔磁碟時也重讀；自己的還原、永久刪除、清空進行中先不讀。
- **自己做的刪除、移動**（`follow_moved_or_deleted`，判斷在 `feather_core::watch::redirect_after_op`）：完成後檢查每個分頁（左右兩欄，包含隱藏的，不含搜尋結果），顯示的資料夾是被刪掉或搬走的來源本身或在它底下時，刪除改顯示最近一個還在的上層，移動跟到新位置（`目的地\來源名稱\其餘`，找不到就退回上層）。顯示中的分頁直接前往並在狀態列說明；隱藏的分頁只改路徑、清空內容、保持過期，切回時讀取並說明（例如「『B』已被刪除，改為顯示『A』」）。按 Ctrl+Z 復原後分頁停在新位置，不跳回去。
- **重新讀取時才發現不在了**（其他程式在分頁隱藏期間刪掉資料夾、F5）：背景執行緒讀不到時順便確認資料夾還在不在，不在就往上找；重新讀取的是目前的資料夾時改顯示那一層（同自動重新整理）。讀不到目前的資料夾時清空清單，只顯示原因，不留著舊內容；換到別的資料夾失敗（例如輸入了不存在的路徑）時，畫面上仍是原本資料夾的內容，照舊顯示錯誤。
- 需要的 shell32 函式在執行期取得；取不到或某個資料夾無法註冊時，只是那裡不自動更新（仍可按 F5），程式照常啟動。`trace.log` 會記下原因。

## 其他程式的開啟檔案視窗（選擇器）

「其他程式開啟或儲存檔案時也用 Stillfeather（上傳、另存新檔）」**預設關閉**：開啟後，網頁的上傳按鈕、各種程式的「開啟舊檔」「另存新檔」與「選擇資料夾」都會跳出 Stillfeather 的精簡視窗。取代元件會被載入到每一個開檔的程式裡，出問題時當掉或卡住的是別人的程式，使用者很難聯想到 Stillfeather，所以只在使用者自己勾選後才登記。

- 使用者的選擇記在 `HKCU\Software\Stillfeather` 的 `FilePicker`（`1` 開、`0` 關）；**沒有這個值表示沒選過，視為關閉**（`install::picker_wanted`）。安裝程式的選項（預設不勾；之前選過的照原本的選擇）與設定的勾選會寫入它；主程式每次啟動依它登記或取消：舊版經過安裝程式而記下 `1` 的使用者維持開啟，沒有記錄的（開發版、沒經過安裝程式）會取消登記。另一個程式已經取代了這個視窗時不覆寫它。
- 設定裡的勾選框顯示的是這個選擇。

做法和 Files App 的「取代檔案選擇器」相同：

- **取代元件** `StillfeatherPicker.dll`（`picker-dll/`，獨立建置）：在目前使用者的登錄 `HKCU\Software\Classes\CLSID\{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}\InprocServer32`（Windows「開啟檔案」視窗元件 `CLSID_FileOpenDialog`）登記它。之後 64 位元、一般權限的程式建立這個視窗時，拿到的是它的物件。
  - 「另存新檔」視窗（`CLSID_FileSaveDialog`，`{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}`）登記的是同一份元件複製成另一個檔名的 `StillfeatherSavePicker.dll`（部署時一起放好）。原因：Windows 以完整路徑判斷 DLL 是否已經載入，同一個路徑會直接拿已經載入的那一份；更新前就開著的程式載入的是只會「開啟」的舊版，同一個路徑的話它一開存檔視窗就會失敗（`CLASS_E_CLASSNOTAVAILABLE`，程式完全存不了檔）。兩個檔名的內容相同，`DllGetClassObject` 兩種視窗都能建立。
  - 另存新檔的物件實作 `IFileSaveDialog`：`SetSaveAsItem` 記下起始資料夾與檔名；`SetProperties`／`SetCollectedProperties`（存檔時讓使用者填作者、標籤等）一用就改開 Windows 的視窗；`GetProperties`／`ApplyProperties` 轉交給 Windows 原本的物件。要存的檔案通常還不存在，結果以 `SHSimpleIDListFromPath`（執行時才以名稱或序號 162 取得，沒有也只是改用 Windows 的視窗）建立的「簡單」`IShellItem` 交回，和 Windows 的視窗相同。「要取代嗎？」由選擇器問，不呼叫程式的 `OnOverwrite`。
  - 它同時建立一個 Windows 原本的視窗物件（從 HKLM 登記的 `comdlg32.dll` 直接取得，不經過 COM 查表，所以不會繞回自己），程式的每個設定（類型、資料夾、選項、標題、自訂的勾選方塊與下拉選單 `IFileDialogCustomize`）都照樣交給它。
  - 程式呼叫 `Show` 時，把設定寫成請求檔，啟動 `Stillfeather.exe --pick <請求檔>`，等使用者選好（期間照常處理程式的視窗訊息、停用程式的視窗，和 Windows 的視窗一樣），再以 `IShellItem`／`IShellItemArray` 交回，並照 Windows 的做法呼叫程式的 `OnFileOk`（WinForms、WPF 等靠它取得檔名）。只有回傳 `S_FALSE` 才算拒絕（重新選）：Chrome、Edge 與 Electron 程式登記的 `AutoCloseDialogEventHandler` 回傳 `E_NOTIMPL`，Windows 的視窗照樣關閉，當成拒絕的話上傳時會一直重新跳出選擇器。
  - 找不到 Stillfeather、它無法啟動或異常結束、使用者按「使用 Windows 視窗」、要選的不是檔案系統項目（`FOS_ALLNONSTORAGEITEMS`，例如手機、媒體櫃）、程式在視窗裡加了自己的選項（`IFileDialogCustomize` 的 EnableOpenDropDown、AddMenu、AddPushButton、AddComboBox、AddRadioButtonList、AddCheckButton、AddEditBox，例如記事本的「編碼」、Office 的「開啟」下拉選單；Stillfeather 的視窗放不下它們，使用者選不到的話程式只會拿到預設值），或是 Stillfeather 自己的程式與 `explorer.exe` 要開檔時，直接顯示 Windows 原本的視窗：程式永遠選得到檔案。
  - 等待選擇器時以 `MsgWaitForMultipleObjectsEx`（`MWMO_INPUTAVAILABLE`）照常處理程式的視窗訊息：程式不會顯示「沒有回應」，之前被看過而沒取走的訊息也不會讓它一直等。收到 `WM_QUIT`（程式正在結束）時放回佇列、不再等，結果當作取消（選擇器還在執行，結束代碼是 `STILL_ACTIVE`，不能當成「改用 Windows 的視窗」，否則程式結束前又跳出一個開檔視窗）；選擇器發現程式結束會自己關閉。
  - 載入在別人的程式裡執行，所以獨立建置成 `panic = "unwind"`，每個 COM 方法都接住 panic、回傳錯誤。只支援 x64：`IFileDialogCustomize` 以「最多三個暫存器參數」原封轉交，這在 x64 的呼叫慣例下才成立。32 位元程式讀另一個登錄位置，照常用 Windows 的視窗；以系統管理員身分執行的程式不讀目前使用者的類別登記，也照常用 Windows 的視窗。
  - 登記的是複製到 `%LOCALAPPDATA%\Stillfeather\Picker` 的那一份（舊版是 `%LOCALAPPDATA%\FeatherFiles\Picker`，新版啟動時換過來），不是程式資料夾裡的：程式資料夾被移走或刪掉時，其他程式的開檔視窗仍然正常（找不到 Stillfeather 就用 Windows 的視窗）。要啟動的 Stillfeather 記在 `HKCU\Software\Stillfeather` 的 `PickerExe`。主程式每次啟動會把登記的那一份更新成這一版（重新建置、更新之後）；舊的還載入在其他程式裡時先改名讓位，下次再刪。
  - 另一個程式已經取代了這個視窗時不覆寫，在設定裡回報。
- **選擇器**（`Stillfeather.exe --pick`，`src/win/picker.rs`）：和一般的 Stillfeather 是不同的程序，不佔用單一實例、不檢查更新，記錄檔寫成 `picker-trace.log` 等。在裡面改的設定（隱藏項目、欄寬、側欄、釘選…）和每個資料夾的排序、檢視會寫回主視窗的設定檔與資料夾檢視記錄：主視窗可能同時開著，所以只把在選擇器裡改過的項目併進檔案目前的內容（`app::save_changes`、`Settings::merge_changes`、`FolderViews::apply_changes`，有單元測試），主視窗回到前景時重讀。Stillfeather 自己開的選擇器（請求帶 `no_system=1`）不寫。視窗蓋在要求的程式上（它的視窗是擁有者），置中在那個視窗上，預設 1100×720。
  - 只保留選檔需要的部分：上一頁／下一頁／上一層、重新整理、路徑列、搜尋、新增資料夾、排序與檢視、左側資料夾樹、檔案清單，底部是檔名欄、檔案類型、確定與取消，右上角是「使用 Windows 視窗」。沒有分頁、雙欄、篩選籤與設定按鈕；Ctrl+T 等分頁、雙欄、設定的快捷鍵不作用，「在新分頁開啟」改成在原地開啟。懸停預覽、右鍵選單、拖放、自動重新整理照常。
  - 雙擊或 Enter：資料夾就進去，檔案就選定（選資料夾時是進去，「選擇資料夾」才選定；沒有選取時選目前的資料夾）。只能選一個時清單是單選。
  - 檔名欄：選取檔案會自動填入（多個以引號分開）；也可以輸入名稱、相對或完整路徑（資料夾就進去）、或 `*.png` 這種萬用字元（當作臨時的類型篩選）。程式要求檔案必須存在時，打的名稱找不到會說明。在首頁（沒有目前的資料夾）只接受完整路徑：相對的名稱會提示先選一個資料夾（不交給程式相對路徑，也不拿它檢查是不是資料夾，否則會相對於選擇器程序的目前目錄）；另存新檔也一樣（Windows 的視窗在「本機」也不能存檔）。
  - 桌面和捷徑照 Windows 的視窗：「桌面」併入「公用桌面」（`fs::merge_public_desktop`，只有選擇器打開）；有類型篩選或選資料夾時，`.lnk` 捷徑另外照它指向的檔案判斷，指向資料夾的捷徑當資料夾進去，選定捷徑回傳指向的檔案（`shows_entry`、`as_folder`、`follow_link`；指向網路的目標不在介面執行緒上檢查）。程式要求 `FOS_NODEREFERENCELINKS` 時（請求的 `no_deref=1`）不跟著捷徑走。
  - 另存新檔（`mode=save`）：確定按鈕預設是「存檔」，檔名欄一開始就有焦點並選取主檔名。副檔名的規則照 Windows 的視窗（`picker::save_name`）：程式指定了預設副檔名才會補，補的是選中類型的第一個具體副檔名（「全部檔案」時用程式指定的）；名稱沒有副檔名、或副檔名是系統不認得的（`HKEY_CLASSES_ROOT\.副檔名` 不存在，例如「第 1.2 版」）時補上；`FOS_STRICTFILETYPES` 時副檔名不符合類型也補；加引號或結尾是點就照打的。換類型時檔名欄的副檔名跟著換。換資料夾時保留打好的檔名；雙擊已有的檔案就存成它。不能用的字元、裝置名稱（`CON`、`NUL`…）、資料夾不存在都先提示；檔案已經存在時依 `FOS_OVERWRITEPROMPT` 問要不要取代，唯讀檔案依 `FOS_NOREADONLYRETURN` 拒絕。
  - 檔案類型：依程式給的類型（例如「圖片 (*.jpg;*.png)」）篩選清單，資料夾一律顯示；底部狀態列的摘要會標示「顯示 N 項」。
  - 起始資料夾：程式指定一定要用的 → 這個程式上次用的（記在設定檔旁的 `picker-folders.txt`，每個程式一筆、最多 64 筆）→ 程式建議的 → 使用者資料夾。
  - Esc 或關閉視窗是取消。要求的程式結束了（例如當機），選擇器也跟著關閉。
- 請求與結果的格式、類型篩選、檔名欄解析與上次的資料夾在 `src/picker.rs`（有單元測試），取代元件以 `#[path]` 引入同一個檔案，兩邊格式不會不一致。
- **新舊版本混用**：已經開著的程式會一直用它當初載入的元件，直到重新開啟，所以新版 Stillfeather 一定會收到舊版元件的請求，舊版元件也會讀到新版 Stillfeather 的結果。請求與結果的第一行帶格式版本（`stillfeather-pick=1`、`stillfeather-picked=1`，`picker::PROTOCOL`）：只加欄位時版本不變（讀取端略過不認得的欄位）；改掉欄位的意思、或舊的讀取端會誤會的內容才加一，而且讀取端要能讀所有比自己舊的版本。讀到比自己新的請求時 Stillfeather 以結束代碼 2 結束，元件改開 Windows 的視窗；結果檔一律寫版本 1。請求用能表達它的最低版本：另存新檔是版本 2（舊版 Stillfeather 會把 `mode=save` 當成開啟檔案），開啟檔案與選擇資料夾仍是版本 1。`picker::tests` 保留了舊版元件寫出的請求與結果原文，之後的版本都必須讀得懂。

### 開啟檔案視窗的測試清單

改到 `picker-dll/` 或 `src/win/picker.rs` 時，發佈前在 Windows 上走一遍（每一項都要確認：選得到檔案、取消沒有副作用、程式沒有卡住或當掉）：

- 瀏覽器上傳：Chrome、Edge、Firefox（單選、多選、`accept` 限定類型的上傳欄位），以及 Electron 程式（VS Code「開啟檔案」「開啟資料夾」）。
- 檔案類型：有多種類型的程式（例如小畫家的「開啟」）切換類型、用 `*.png` 篩選；選資料夾模式（`FOS_PICKFOLDERS`）。
- 自訂選項：記事本（「編碼」下拉選單）、Office（「開啟」按鈕的下拉選單、「以唯讀開啟」）要出現 **Windows 原本的視窗**，選項照常可用。
- 另存新檔：Chrome、Edge 的「另存新檔」（網頁、下載詢問位置時）、小畫家的「另存新檔」（切換類型時副檔名跟著換）、VS Code 的「另存新檔」；存成新檔、取代已有的檔案（要先問）、按取消，三種都要確認程式真的存到選的位置。記事本（有「編碼」）要出現 Windows 的視窗。
- 新舊版本（另存新檔）：更新前就開著、而且開過「開啟檔案」視窗的程式，更新後按另存新檔要能正常出現視窗（Stillfeather 的或 Windows 的都可以，不能沒有反應或報錯）。
- OnFileOk：WinForms／WPF 程式（例如 Paint.NET、Notepad++ 以外的 .NET 程式）選定後要拿得到檔名；程式拒絕（`S_FALSE`）時會重新選。
- 模態：選擇器開著時，原本的程式不能操作、仍然會重畫（拖動選擇器時底下的視窗不會變白或顯示「沒有回應」）；關閉後焦點回到原本的程式。
- 失敗退回：選擇器開著時用工作管理員結束 `Stillfeather.exe --pick`，程式要改開 Windows 的視窗；設 `STILLFEATHER_PICKER=off` 的程式一律用 Windows 的視窗。
- 新舊版本：開著一個程式（例如記事本）不關，更新 Stillfeather 之後再從那個程式開檔，舊的元件和新版 Stillfeather 要能配合。
- 有反作弊的遊戲（Easy Anti-Cheat、BattlEye、Vanguard 等）會擋未簽章的 DLL 載入：確認遊戲裡需要選檔的地方不會因此當掉；如果會，就在說明裡請使用者對那個遊戲關掉這個功能。
- 解除安裝會取消登記。已經開著的程式可能保留著之前載入的元件，重新開啟後才會套用開啟或關閉。偵錯時可以設環境變數 `STILLFEATHER_PICKER=off`，讓那個程式一律用 Windows 的視窗。

## 已移植（與 C# 版相同的行為）

- **簡約按鈕**：導覽與工具按鈕平時無外框或只有細框。懸停、按下有低調底色，停用時淡化，鍵盤焦點以重點色細框表示。
- **單一主視窗**：同一使用者、同一登入工作階段只有一個主視窗。再次啟動時，會把路徑交給既有視窗並取得確認後才結束。相同路徑字串會直接聚焦既有分頁。
- **左右獨立分頁**：每欄各自有分頁、導覽歷史、清單、搜尋結果與尚未送出的搜尋文字。支援新增、關閉（含中鍵）、切換、複製分頁與調整順序。
  - 切回單欄會保留右欄分頁。
  - 關閉右欄最後一頁會收起右欄。
  - 雙欄時關閉左欄最後一頁，右欄分頁會移到左側。
  - 單欄最後一頁關閉時，主視窗也會關閉。
- **樹狀側欄**
  - 由上到下是幾個大標籤：「常用位置」、使用者自己新增的標籤、「磁碟」（`tree.rs` 的 `build_tree`）。點標題收起或展開（`toggle_section`；用方向鍵收起、展開也一樣），收起來的標籤記在設定檔的 `CollapsedSections`（名稱同 `SidebarOrder`，改名時跟著改，刪除標籤時拿掉）。標題平常不畫展開箭頭：收起來時名稱後面有「›」，展開時滑鼠移上來才淡淡顯示向下的箭頭。標題的按下由這裡接手（不交給樹狀圖），沒拖曳就放開才算點一下；連點兩下的第二下略過，不會又切回去。
  - **自訂標籤**：在側欄的空白處（樹狀圖最後一列下面，或側欄卡片上樹狀圖以外的地方）、標題按右鍵選「新增標籤…」。自訂標籤就是設定檔的 `BookmarkGroups`（名稱與放在裡面的資料夾；那些資料夾也都列在 `Favorites`，所以「是否已釘選」照舊只看 `Favorites`），以前是「常用位置」底下的小分類，現在和常用位置、磁碟同一層。名稱不能空白、不能超過 40 個字、不能和別的標籤（不分大小寫）或「常用位置」「磁碟」同名（`feather_core::sidebar::name_error`）；最多 50 個。刪除標籤時裡面的資料夾移回「常用位置」。空的標籤底下有一行「把資料夾拖到這裡」，拖放到那一行也算放進這個標籤。
  - **順序**：存在 `SidebarOrder`（標籤名稱，常用位置與磁碟用 `::favorites`、`::drives`）。順序裡沒列到的照預設補上（常用位置最前面、自訂標籤放在磁碟前面、磁碟最後），已經不存在的略過（`feather_core::sidebar::sections`），所以舊的設定檔照樣能用；改名時順序跟著改。按住標題上下拖曳（`section_press`／`section_move`／`section_release`，在樹狀圖的子類別程序裡接手，標題不交給樹狀圖處理）：移動超過系統的拖曳距離後開始，離滑鼠最近的縫畫一條重點色的線，放開就移過去；拖到上下緣會捲動，Esc 或滑鼠被搶走時取消。標題右鍵也有「往上移」「往下移」。
  - 寬度可拖曳調整。
  - 展開時才在背景載入子資料夾，每次最多 2,000 個；收合後釋放。
  - 磁碟清單依 Windows 裝置通知更新，沒有閒置輪詢。
- **預設釘選**：使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive（`tree::default_pin_paths`，存在的才加）在第一次開啟時加到 `Favorites` 最前面（`feather_core::sidebar::seed_pins`：已經釘選的留在原處、不重複、不超過上限），設定檔記下 `DefaultPins`，之後不再加——取消釘選就不會自己跑回來。以前這幾個是畫死的內建項目（不能移動、不能取消），現在和自己釘選的一樣。側欄上的名稱用 `tree::pin_label`：Windows 的常用資料夾用中文名稱（桌面、文件…），其他用資料夾名稱。設定檔讀不懂時不加（不覆寫它），選擇器不加。
- **在側欄拖曳釘選**（`tree.rs` 的 `PinDrag`）：樹狀圖偵測到拖曳（`TVN_BEGINDRAG`，釘選的資料夾、子資料夾、磁碟）時開始，在側欄裡抓住滑鼠由側欄自己追蹤（不是 OLE 拖放，在側欄裡放開只改釘選，不會搬到真的資料夾）。可以放的位置（`pin_targets`）是每個展開的大標籤（磁碟除外）裡每個釘選的上緣與最後一個下面，收起來的標籤是「放到最後面」（標題變成重點色的提示）；離滑鼠最近的那個畫一條重點色的線，放回原處不算。放開時 `feather_core::sidebar::place_pin`：照側欄上的順序（同一個標籤裡的釘選依 `Favorites` 的順序）決定插在 `Favorites` 的哪裡，並更新 `BookmarkGroups` 的成員；還沒釘選的會釘選（受 100 個的上限）。拖到上下緣會捲動，Esc 或滑鼠被搶走時取消。
  - **拖到另一個釘選的正中間**（`pin_merge_row`）：那一列畫框線和「＋組成標籤」，放開後貼 `WM_APP_PIN_GROUP`，問標籤名稱（`prompt_pin_group`，預設「新標籤」，重複時加編號 `sidebar::free_name`），由 `Settings::group_pins` 建標籤、把兩個放進去；取消就什麼都不改。
  - **拖出側欄**（`pin_drag_out`）：滑鼠離開側欄超過 6 像素就放開滑鼠、改成 OLE 拖放（`App::drag_out`，和從清單拖曳同一套：Shell 的資料物件、自己畫的拖曳圖示，名稱用側欄上的，磁碟才有名字），由放下的地方的拖放目標複製、移動或建立捷徑，同檔案總管的瀏覽窗格。拖放的 `IDropSource` 帶著側欄的範圍（`back_to`）：`QueryContinueDrag` 看到游標回到側欄裡就取消拖放（`DRAGDROP_S_CANCEL`）並記下來，`DoDragDrop` 回來後重新抓住滑鼠、繼續調整釘選；按鍵已經放開就不繼續。拖放每次移動都先問 `QueryContinueDrag` 再交給底下的拖放目標，所以側欄自己的拖放目標不會收到這次拖放（不會把資料夾移進側欄的資料夾）。進出的範圍差 6 像素，不會在邊緣來回切換。
- **常用位置**：把資料夾（從 Stillfeather 的清單或檔案總管）拖到側欄的「常用位置」標題或側欄空白處就會釘選，或在資料夾（清單、資料夾空白處或側欄）右鍵選「釘選到常用位置」。已釘選的資料夾，不論在清單、側欄的常用位置或磁碟樹裡按右鍵，都會出現「從常用位置取消釘選」；取消釘選只移除捷徑，不會動到資料夾本身。
- **瀏覽**：路徑輸入、上一層、上一頁／下一頁、重新整理（保留選取）、隱藏項目與欄位排序。資料夾和檔案分開排（遞增時資料夾在前、遞減時在後，見「檢視與排序」），名稱採自然排序（file2 在 file10 前面）。
  - **上一頁回到原本的位置**（同檔案總管）：離開一個資料夾時（`App::remember_history_view`，在 `navigate_with` 開始讀取新資料夾之前）記下選取項目的完整路徑（最多 5,000 個）、有焦點的項目與最上面那一列，存在分頁的 `history_views`（每個資料夾只留最新一份，不分大小寫，最多 64 個資料夾，`Tab::remember_view`／`recall_view`，有單元測試）。顯示中的分頁從清單讀，背景分頁用切走時記下的狀態；搜尋結果、讀取中、同一個資料夾不記。上一頁、下一頁（`go_history`）取出那一份交給 `pending_history`，讀好後 `refresh_list` 選回那些項目、把焦點放回去，再捲到原本最上面那一列（先捲到底再捲回來，那一列才會在最上面）；項目已經不在就略過。一般的導覽（點資料夾、麵包屑、路徑列）照舊從頭顯示。
- **虛擬化清單**：每欄只有一個清單控制項，切換分頁時只換資料，不另建控制項。一般檔案的圖示只依副檔名取得，不解碼檔案內容。
- **系統沒給圖示時再試**（`Icons::cached`、`retry_in`，`fileicons.rs` 的 `TIMER_RETRY`）：資料夾和同一種副檔名共用一個圖示，向系統要不到時不能把「沒有」記下來，不然到程式關閉前整排都沒有圖示。隔 0.25 秒再試，之後加倍、最多隔 8 秒；`trace.log` 會記「取不到圖示，稍後再試」。
- **捷徑、程式等每個檔案各自的圖示**（`fileicons.rs`）：.lnk、.url、.pif、.appref-ms、.website、.exe、.scr、.cpl、.ico、.cur、.ani 的圖示由檔案本身決定（捷徑自己指定的圖示，或沿用目標程式的圖示），不能依副檔名共用一個。
  - 以前清單只用假的檔名（`file.lnk`）加 `SHGFI_USEFILEATTRIBUTES` 向 Windows 要副檔名的圖示，快取的鍵也只有副檔名，所以每個捷徑都是同一個白色的通用捷徑圖示。
  - 現在清單畫到這些檔案時，先顯示副檔名的圖示，並把檔案排進背景佇列（同縮圖：最多兩個工作執行緒、最後要求的先做、換資料夾或分頁時丟掉還沒做的、收到結果後合併重畫）。工作執行緒用完整路徑呼叫 `SHGetFileInfo`（捷徑類加 `SHGFI_LINKOVERLAY`，保留捷徑箭頭），取到的圖示加進清單的影像清單。
  - 快取的鍵是完整路徑（不分大小寫）、修改時間與大小（`feather_core::fileicons::key`），每個捷徑各自一格，捷徑改過就重新取；一次執行最多 4,096 個，超過的顯示副檔名的圖示。清單是虛擬清單，每次畫都依檔案找索引，排序、捲動或換資料夾都不會把圖示畫到別的列。
  - 捷徑指向離線的網路位置時，等待的只是那個工作執行緒，介面照常。目前只有小圖示（詳細資料、清單、小圖示檢視）是檔案自己的圖示；中、大、超大圖示與並排、內容檢視仍顯示副檔名的圖示。
- **圖示上的標記**（`fileicons.rs`，設定 › 檔案瀏覽 可關）：和檔案總管一樣顯示 Windows 的覆蓋圖示（加密軟體、OneDrive 等用它標記檔案），NTFS 加密（EFS，`FILE_ATTRIBUTE_ENCRYPTED`）的另外在右上角畫鎖頭。
  - 清單畫到一列時（自繪的 `CDDS_ITEMPREPAINT`，`App::row_marks`）查快取（`feather_core::fileicons::BadgeCache`），沒查過、檔案改過、清單重新讀取過或收到該檔案的變更通知（`SHCNE_UPDATEITEM`、`SHCNE_ATTRIBUTES` 等）就排進背景查詢；舊的結果照樣先畫。背景用 `SHGetFileInfo` 加 `SHGFI_ADDOVERLAYS | SHGFI_OVERLAYINDEX` 取覆蓋圖示的編號；另開一組工作執行緒，第三方處理程式很慢時不拖住圖示。
  - 標記在 `CDDS_ITEMPOSTPAINT` 畫在圖示上（`Icons::draw_marks`，不改影像清單）：覆蓋圖示的圖用 `IImageList::GetOverlayImage`，鎖頭是系統的 `SIID_LOCK`。手機、「網路」清單與資源回收筒裡的項目不查；捷徑的箭頭本來就在圖示上，不重複畫。
- **檔名搜尋**：背景執行，可取消，結果分批顯示。搜尋時不沿目錄連結遞迴，最多 50,000 個結果。超過上限、部分失敗或已取消時，都會明確標示「未完整搜尋」。
  - **清除鈕（×）與回到資料夾**：正在搜尋（取消）、搜尋框有字，或分頁正在顯示搜尋結果、「最近使用的檔案」（`search_mode`）時都顯示（`App::clear_visible`；以前只看前兩項，清空搜尋框後 × 就不見了，搜尋結果卻還留著）。按 ×、在搜尋框按 Esc、清空搜尋框（也沒有篩選條件）後按 Enter：`App::exit_search` 清掉搜尋框、以不記上一頁的方式重新讀原本的資料夾（沒有資料夾時回首頁），讀完 `leave_search` 換回搜尋前的排序；篩選籤的條件留著。
  - **範圍**：搜尋框展開後清除鈕左邊的下拉按鈕（`Kind::Menu`，文字與圖示是目前的範圍：這個資料夾／含子資料夾／整台電腦，跟著 `sync_search_cue` 換，寬度跟著文字；膠囊太窄、輸入框剩不到 120 像素時不顯示），選單三選一（`App::scope_menu`，`search.rs` 的 `ScopeChoice`）。整台電腦記在 `App::search_global`（新的搜尋都套用），含不含子資料夾記在各分頁的 `recursive`；以前分在搜尋框的「全域搜尋」勾選與篩選籤列右側的「含子資料夾」，集中到這裡。已經有搜尋結果（或正在搜尋）時換範圍會用新的範圍重新搜尋。沒有資料夾的地方（「本機」）只能搜整台電腦，共用資料夾清單（`\\server`）不能搜尋（`App::search_scope` 回傳 None）。
  - **整台電腦**：所有本機磁碟與卸除式磁碟（不含網路磁碟與光碟機），標題顯示「在整台電腦搜尋」。整台電腦搜尋時略過各磁碟根目錄的 `$Recycle.Bin`、`System Volume Information`、`$WinREAgent` 與 `Windows\WinSxS`（系統元件存放區，內容龐大又幾乎不會要找）；隱藏項目依「顯示隱藏項目」的設定。讀不到的磁碟或資料夾計入「略過」。
  - **速度**：多個執行緒同時列舉資料夾（依處理器核心數，最多 8 個），直接比對 Windows 傳回的 UTF-16 檔名（不分大小寫，不符合的項目不配置記憶體），子資料夾的屬性沿用列舉時取得的資料，不再逐一查詢。
  - **篩選條件**（第一層，給大多數人）：篩選籤列在類型之後有「日期 ▾」「大小 ▾」兩個下拉按鈕（`chips.rs` 自己畫，選單用 `menu::drop_down_at` 開在按鈕下方，字型與寬度跟著文字大小）。日期：不限、今天、昨天、本週、本月、今年、自訂範圍…（`dialog::Field::Date`，Windows 內建的 `SysDateTimePick32`，前面的勾選框不勾是不限；`InitCommonControlsEx` 加了 `ICC_DATE_CLASSES`）；「本週」從地區設定的一週第一天開始（`GetLocaleInfoEx(LOCALE_IFIRSTDAYOFWEEK)`）。大小：不限、小於 1 MB、1～100 MB、100 MB～1 GB、大於 1 GB、自訂…（`dialog::Field::Text`，看不懂時說明寫法再問一次）；有大小條件時不顯示資料夾。選了條件時按鈕實心顯示條件與 ×，按 × 清除。條件存在分頁（`Tab::date`、`Tab::size`，和類型篩選 `Tab::filter` 一樣換資料夾時清掉），`Tab::refilter`／`shows` 一起判斷；篩選籤上的數字是符合日期、大小條件的數量（`Tab::counts`）。
  - **狀態列**：有篩選條件時是「找到 86 個 · 篩選：文件、本週、> 10 MB · 清除篩選」（資料夾裡是「… · 篩選：… · 顯示 N 項 · 清除篩選」），「清除篩選」是重點色、可以按（`FooterInfo::link`、`App::footer_link`）；沒有符合的項目時寫「找不到符合的項目」，後面一樣有「清除篩選」。
  - **搜尋框的條件**（第二層，`feather_core::searchquery::Query::parse`）：空白分開的詞都要有、順序不限；`"…"`（也接受 “…”、「…」）是完整的詞組；`-詞` 排除；`*.pdf`、`?` 萬用字元比對整個檔名（`namematch::Pattern`）；`ext:pdf;docx`；`size:>100mb`、`size:1mb..10mb`、`size:empty`（1024 進位）；`dm:today`、`dm:7d`、`dm:2w`、`dm:2026-11-01..2026-11-20`、`dm:2026-11`、`dm:>2026-11-01`（也可以寫 `datemodified:`）；`folder:`、`file:`。全形的冒號、比較符號與數字也認得，但只有前面是認得的條件名稱時才算條件（檔名本身可以有全形冒號）；看不懂的條件在狀態列說明寫法。日期在介面執行緒上換算成 UTC 的 FILETIME 範圍（`util::date_range`：本地的日界線，`TzSpecificLocalTimeToSystemTime`），模組本身只比數字，所以能在 Linux 上跑單元測試。
  - **在搜尋執行緒裡就篩選**：`fs::search` 收 `searchquery::Filter`，用 `WIN32_FIND_DATAW` 的檔名、大小、修改時間與屬性判斷，符合才建立 `Entry`，不符合的不配置記憶體、也不佔 50,000 個的上限；篩選籤的類型要看副檔名分類，建立項目後、計入上限前判斷。搜尋框沒有檔名（只有條件）時篩選籤的條件一起在搜尋執行緒裡套用（`Tab::baked`），不然會把整個資料夾都列出來；有檔名時結果通常不多，條件改變時直接篩選現有結果。只要有條件，搜尋框空著也可以搜尋。
  - **條件改變時**（`App::filters_changed`）：結果沒有被截斷、且搜尋時套用的條件涵蓋新的條件（`Baked::covers`，新的不比舊的寬）時，直接篩選現有結果（交叉淡化、保留選取）；結果被截斷時帶著條件重新搜尋，狀態列右邊說「結果太多，已用篩選條件重新搜尋」；條件放寬到超出搜尋時套用的範圍時也重新搜尋。只靠篩選條件搜尋、條件又全部清掉時回到資料夾。
  - **相關性排序**：搜尋結果預設依相關性（`sorting::COL_RELEVANCE`）。分數（`searchquery::Scorer`）：等級在高位——檔名不算副檔名完全相同、開頭相同、在詞的開頭出現（分隔符號、camelCase、字母與數字交界、英數與中文交界）、中間有出現，多個詞取最差的那一級；低位是路徑深度（淺的在前）；同分時新的在前，再比名稱。分數存在和 `Tab::entries` 對齊的 `Tab::scores`（不放進 `Entry`），移除項目時一起移除（`Tab::retain_entries`）。每批結果先排好再合併進已經排好的結果（`sorting::merge_scored`），清單用 `keep_view`／`restore_view` 保留選取、焦點與捲動位置。搜尋中也可以按欄位標題換排序（之後的結果照新的排序併進來）；「排序」選單在搜尋時多一個「相關性」換回來（相關性沒有遞增、遞減）。開始搜尋前的排序記在 `Tab::saved_sort`，回到資料夾時還原。
  - **說明**：說明頁（F1、右上角的 ?）的「搜尋」一頁有語法表，來自 `searchquery::syntax_rows`（README 的表格內容相同）；正在搜尋時按 F1 直接開在這一頁。
- **快速預覽（懸停或按住預覽鍵）**
  - **懸停**：滑鼠在清單的項目上停約 0.45 秒，游標旁就會出現小的預覽視窗（內容載好才出現；PDF、影片等較慢時先顯示「正在載入」）。不必先選取；移到別的項目約 0.15 秒後跟著換，移到空白處或清單外、點擊、捲動或按鍵就關閉。點擊或按鍵後，要移到別的項目才會再出現。預覽視窗不接收滑鼠，不會擋住清單；Stillfeather 不在前景、按著滑鼠按鍵（例如拖曳中）、正在重新命名或選單開著時不會跳出來。
  - **預覽鍵**：快速鍵表的 `Cmd::Preview`（`quick-preview`），預設空白鍵，可以在「設定 › 快速鍵」改；下面寫「預覽鍵」的地方都是它。按下與放開在 `handle_key`／`pretranslate` 分辨（放開時看是不是同一個鍵，`App::preview_vk`），按住時用 `GetAsyncKeyState` 補抓被輸入法吃掉的放開訊息（`preview::key_held`）。右鍵選單、預覽視窗下緣、設定與說明寫的按鍵都跟著快速鍵表。預覽鍵只能按一下，不能設成雙擊。
  - **按鍵預覽**（設定 › 預覽 › 預覽方式；設定檔照舊是 `SpacePreview`）：選了以後滑鼠停在項目上不會自動預覽，要按住預覽鍵才預覽滑鼠下的項目（游標旁的小視窗），放開就關閉；按住時移到別的項目約 0.15 秒就跟著換，滑鼠不在項目上時先按住再移過去也可以。這個模式不看選取，置中的預覽改從右鍵選單的「快速預覽」開啟。
  - **雙擊空白鍵**（快速鍵表裡 `Binding::double` 的命令；預設沒有命令用它，使用者可以自己設）：第一下照常處理（例如開預覽），要是輕點（按下不到 0.3 秒就放開），第二下在系統的連按兩下時間（`GetDoubleClickTime`）內按下才執行（`keymap::DoubleTap`，有單元測試）：關掉預覽鍵開的視窗與懸停預覽，再執行命令。中間按了別的鍵或滑鼠按鍵、第一下是拿來關掉開著的預覽時不算；只在清單、側欄、「本機」頁與主視窗（清單專用的命令只在清單），輸入框、改名框與打字找檔案時不觸發。
  - **換項目**：預覽已經開著時移到別的項目，視窗不會先消失再淡入，新內容載好就直接換上（載入超過約 0.14 秒才先顯示這個項目的「正在載入」）。最近預覽過的 24 個項目（約 32 MiB 以內）會記住，同一個檔案沒改過就直接重用，在幾個影片或圖片之間來回不必重新產生縮圖。
  - **名稱提示**：清單裡被截斷的名稱，滑鼠停上去在名稱正下方顯示完整名稱；預覽開著或按住預覽鍵時收起（`sync_label_tips`），免得和預覽疊在一起。預覽的標題也要看得到完整名稱：放不下就折行（最多 `TITLE_LINES` 行），標題列跟著加高（`State::title_extra`，在 `place` 算，`body_rect` 跟著往下）。名稱提示由 Stillfeather 自己顯示（和所在位置的提示同一個，貼在名稱正下方，`location_tip_target`），因為滑鼠移動不交給清單（見「清單的懸停自己追蹤」）；圖示檢視的名稱會折行，用同樣的寬度排一次，比顯示的高才算被截斷。
  - **按住預覽鍵**（預覽方式是懸停預覽時）：放大成置中顯示在 Stillfeather 上方的預覽，放開就關閉。懸停預覽開著時放大的是懸停的項目（已載入的內容直接沿用），否則是選取的項目。按住時鍵盤的自動重複會被忽略，不會一直開關閃爍；開著注音等中文輸入法時一樣有效（正在組字時除外）。
  - 也可以在項目上按右鍵選「快速預覽」，這樣開啟的預覽會一直開著，直到按預覽鍵、Esc 或 ×。
  - 置中的預覽開著時鍵盤仍在清單上：用方向鍵換選取，預覽跟著換（連續按住時只載入最後停下的項目）；Enter 或預覽上的「開啟」用預設程式開啟；文字、Office 文件與試算表可用滾輪捲動。
  - **圖片**：依視窗大小產生最長邊最多 1280 像素的預覽，標示原始尺寸；GIF、TIFF 顯示第 1 幀。WebP、HEIC 等只要系統裝有解碼器就能預覽。
  - **影片**：顯示 Windows 產生的縮圖，以及解析度與長度（系統缺少該格式的解碼器時無法產生縮圖）。
  - **PDF**：先用 Windows 的縮圖介面（電腦裝了 Acrobat 等 PDF 縮圖處理程式時約 0.1 秒）；沒有處理程式時改用 Windows 內建的 PDF 元件（Windows PowerShell 5.1 + Windows.Data.Pdf）顯示第 1 頁並標示總頁數（約 0.5 秒），這次執行期間之後的 PDF 直接走這條路；上限 64 MiB。
  - **文字與程式碼**：自動判斷 UTF-8、UTF-16 或系統字碼頁（例如 Big5），用等寬字型（Cascadia Mono 或 Consolas）顯示行號；置中的預覽可用滾輪捲動。讀取前 1 MiB、最多 5,000 行，過長的行會截斷。
  - **語法上色**：Rust、C／C++、C#、Java、Kotlin、JavaScript、TypeScript、Go、Swift、PHP、CSS、Python、Ruby、Shell、PowerShell、批次檔、SQL、Lua、HTML、XML（含 SVG、csproj）、JSON、YAML、TOML、INI 與 Markdown。關鍵字用重點色，字串、數字、註解、型別、函式、標籤與屬性各有顏色，深淺色主題各一組（不含綠色）。跨行的區塊註解與多行字串會延續上色。
  - **Word、Excel、PowerPoint 與 OpenDocument**（.docx／.docm／.dotx、.xlsx／.xlsm／.xltx、.pptx／.pptm／.ppsx／.potx、.odt、.ods、.odp 與它們的範本）：直接讀檔案裡的 XML，**不需要安裝 Office**，也不執行文件裡的巨集或任何內容，一般文件約數毫秒。
    - Word／文字文件：段落、標題（依樣式「標題 1～9」「Title」或大綱層級）、項目清單（含層級）與表格，自動換行；註解、追蹤修訂刪除的文字、功能變數代碼不顯示。最多約 2,000 個段落或 40 萬位元組的文字。
    - PowerPoint／簡報：依簡報裡的順序列出每張投影片的標題、內文（含層級）、文字方塊與表格；頁首頁尾、日期、頁碼與備忘稿不顯示。文件裡存了縮圖、而且電腦有簡報的縮圖處理程式（裝了 Office 或 LibreOffice）時，最上方另外顯示第 1 張投影片的影像。
    - Excel／試算表：第一個顯示中的工作表（隱藏的工作表跳過），有欄名（A、B、C…）與列號的格線，欄寬依內容；日期、時間與百分比依儲存格格式顯示（含 1904 日期系統），數字靠右、TRUE／FALSE 置中。公式顯示 Excel 上次存檔時算好的值。最多顯示前 500 列、40 欄，大型工作表只解壓開頭，五萬列的檔案也只要幾毫秒；底部顯示工作表名稱、工作表數與實際的列數、欄數。
    - 置中的預覽可用滾輪捲動；試算表按住 Shift 捲動滾輪（或用觸控板、滾輪左右撥）左右捲動。
    - 有密碼保護的文件、舊版二進位格式（.doc、.xls、.ppt）沒有內容預覽，會顯示說明；上限 64 MiB。只取文字與表格，不還原字型、版面與圖片。
  - 其他檔案與資料夾顯示圖示與說明（資料夾會顯示項目數）；沒有副檔名的小檔案（例如 LICENSE）會試著當純文字顯示。
  - 雲端尚未下載或離線的檔案不讀取內容，避免觸發下載。解碼在短命的子程序中進行，超過 8 秒會被終止。
  - 設定 › 預覽只有一個總開關「啟用快速預覽」（設定檔的 `Preview`），底下的「預覽方式」下拉選單選懸停預覽或按鍵預覽（`SpacePreview`）。關閉時滑鼠停留、預覽鍵都不預覽，清單的名稱提示照常顯示；右鍵選單的「快速預覽」照樣可以開，開著時預覽鍵、Esc 照樣關閉。以前「快速預覽圖片與影片」「快速預覽 PDF」的個別開關已經拿掉：開啟快速預覽時圖片、影片、PDF 一律預覽（PDF 照舊用 PowerShell 轉圖），`ImagePreview`、`PdfPreview` 照樣讀寫（C# 版用得到）但不再使用。
- **檔案操作**
  - 以系統關聯程式開啟、複製／剪下／貼上（與檔案總管互通）、複製到另一欄、新增資料夾、重新命名、複製路徑。
  - 複製與移動在背景執行緒進行，進度與衝突由 Windows Shell 對話方塊處理。
  - 開始前會做與 C# 版相同的路徑檢查：拒絕根目錄、系統資料夾、連結（junction、符號連結），以及自身或子目錄。
  - OneDrive 等雲端檔案雖然在檔案系統上也是重新解析點，但不是連結：類型照常顯示、側欄可以展開、可以搜尋、複製與移動（複製尚未下載的檔案時，Windows 會先下載）。
  - 剪下後貼上（移動）完成會清空剪貼簿，與檔案總管相同，不會再貼一次而全部失敗。
  - 刪除後選取原本的下一個項目，鍵盤可以接著操作。搜尋結果中被刪除或移走的項目會直接從結果拿掉。
  - 選取多個項目按 Enter（或雙擊）：檔案全部用預設程式開啟、資料夾各開一個新分頁；超過 15 個先確認。
- **設定**
  - 左邊是分類導覽、右邊是那一類的設定，開啟時顯示「文字與語言」（`settings_dialog.rs`）：
    - **文字與語言**：文字大小（第一項；下面的範例檔名用選到的大小即時顯示，和「檢視 › 文字大小」共用同一個值）、工具列圖示大小、右鍵選單大小（見下）、介面語言。三種大小和收合側欄的圖示大小（見「收合側欄」）是同一套程式（`SizeKind`、`set_size`、`pick_size`）：一個下拉選單、右邊的說明、下面的預覽；設定裡的下拉選單按鈕都用 `controls::set_combo`（圖示與文字靠左、箭頭靠右）。介面語言（下拉選單，`pick_language`，名稱用各語言自己的文字寫；重新開啟才套用）。
    - **工具列圖示大小**（設定檔的 `IconSize`，`settings::ICON_SIZES` 是 100／125／150／175，手改的其他值收進 100～200%，看不懂就用 100）：只影響動作列（檔案清單上方那一排：新增資料夾、七個圓形按鈕、排序、檢視），和文字大小各自獨立。這些按鈕建立時標成工具列（`controls::set_toolbar`），畫的時候圖示用 `Fonts::bar_icon`／`bar_icon_small`（`icon`、`icon_small` 放大 `Theme::icon_size`），膠囊與下拉選單裡圖示（22）與箭頭（18）佔的寬度用 `Theme::si` 放大；其他按鈕（第一列、搜尋、側欄、對話方塊）照舊。動作列的高度（圓形按鈕的直徑）是 34 放大後與篩選籤的字高取大的，「新增資料夾」「排序」「檢視」的寬度加上圖示多佔的寬度（`App::action_widths_at`）；篩選籤照舊垂直置中、不跟著變大，放不下時按鈕照舊先拿掉文字（`action_labels_fit`）。設定的大小是上限：視窗太窄或側欄太寬、連不帶文字的按鈕都放不下（還要留 140 給篩選籤，標準大小時最窄的視窗也至少有這麼多）時，每次縮 5% 直到放得下，最小 100%（`App::fitting_icon_size`，`relayout` 每次重算；視窗拉寬又放回設定的大小）。實際用的大小記在 `Theme::icon_size`：`relayout` 算完版面才換字型（`Theme::set_icon_size` 只重建這兩個字型，清單與樹狀圖的字型不動）並重畫這一列的按鈕；DPI 或文字大小改變時 `Fonts::new` 也照目前的圖示大小建立。設定視窗裡有一排圓形按鈕的預覽（放得下 175%），點選時主視窗同樣立刻套用。標準大小時所有尺寸和以前相同。
    - **右鍵選單大小**（設定檔的 `MenuSize`，`settings::MENU_SIZES` 是 100／115／130／150，手改的其他值收進 80～200%，看不懂就用 100）：存在 `Theme::menu_size`，每次打開右鍵選單時照它建立字型與尺寸；預覽是 `popup::paint_sample`，和真的選單同一套尺寸。
    - **主題與顏色**：深淺色（跟隨系統／淺色／深色）、主題（八個選項四個一列，每個畫出那個主題的小視窗預覽：側欄、底色、卡片、重點色底線與圓點，跟著選的深淺色換成淺色或深色那一套）、「自訂顏色（進階）」：勾選後才能填重點色與背景色（`#RRGGBB` 或「選色…」），沒勾時文字框停用、儲存時不保留（見「主題」）。兩個顏色後面各有「重設」：清空那一欄改回主題的顏色（按「儲存」才套用），那一欄已經是空的或沒勾自訂顏色時不能按。
      - **選色視窗**（`src/win/colorpick.rs`，換算在 `feather_core::colorpick`，有單元測試）：取代 Windows 的「色彩」對話方塊，外觀和其他對話方塊相同。左邊是色盤（橫軸飽和度、縱軸明度，依實際像素逐點畫出，圓角邊緣和底色混合）與直的色相條，兩者都是可以有焦點的子視窗（`FeatherFiles.ColorArea`，`WM_GETDLGCODE` 要方向鍵）：拖曳或點一下換顏色；方向鍵一次一格（色盤 1/255、色相 1 度），按住 Shift 一次 10 格；滑鼠滾輪也可以（色盤上是明度，按住 Shift 是飽和度）。右邊是新舊顏色（點舊的改回原本的）、放在這個顏色上的文字用深色還是淺色與 WCAG 對比（低於 4.5:1 標「偏低」）、色碼（`#RRGGBB` 或 `#RGB`）與 R G B、H S V 文字框，打字就即時更新（正在打字的那一格不會被改寫，離開時整理成標準寫法）。下面是各主題調好的重點色或背景色，以及這次執行期間最近選過的顏色（最多 16 個），點一下就換。灰色沒有色相：從灰色換回來時保留原本的色相，色盤不會跳回紅色。
    - **側欄圖示**：「在側欄上方顯示圖示與名稱」（設定檔的 `ShowBrand`），底下縮排的「顯示『Stillfeather』字樣」（`ShowBrandName`），預覽（側欄最上面的一小塊，寬度照「檔案瀏覽」填的側欄寬度、主視窗的縮放，用和主視窗同一個 `brand::header` 排；放不下時整塊等比縮小）、「換成圖片…」「用原本的圖示」、「大小」的 −、＋（`LogoSize`）與「重設大小與位置」、「位置」的四個箭頭（`LogoOffsetX`、`LogoOffsetY`）。見「側欄的圖示與名稱」。
    - **背景**：使用背景圖、「換成圖片…」「移除圖片」、不透明度、模糊與標題列模糊的拉桿、標題列配合背景圖、對齊的九宮格。見「背景圖」。
    - **起始畫面**：開啟起始資料夾（使用者資料夾／本機／其他資料夾…）、繼續上次的分頁、開啟指定的資料夾（清單與「新增資料夾…」「使用目前開啟的分頁」，選了才顯示）。見「起始畫面」。
    - **檔案瀏覽**：緊湊清單、顯示副檔名、側欄顯示磁碟容量（`SidebarDriveSpace`）、側欄寬度、雙欄模式的左欄比例、雙欄第二欄的位置（`SecondPane`：`Last` 沿用上次、`Same` 和左欄相同、`Start` 起始資料夾、`Folder`＝`SecondPaneFolder`，「本機」也記成資料夾）、狀態列的檢視按鈕。
    - **預覽**：「啟用快速預覽」（總開關，說明寫著關閉後仍可從右鍵選單開啟），底下縮排的「預覽方式」下拉選單（按鈕上寫目前的方式，點了用和「排序」「檢視」相同的選單選懸停預覽或按鍵預覽；沒啟用時停用），選單下面的說明跟著選的方式換。
    - **Windows 整合**：設為預設檔案總管、底下縮排的「攔截 Win+E 按鍵」（見「攔截 Win+E」；沒勾選預設檔案總管時停用，並在它下面說明原因）、其他程式開啟或儲存檔案時也用 Stillfeather（見「其他程式的開啟檔案視窗」）。這三項寫在登錄，不在設定檔。
    - **關於與更新**：目前版本、檢查更新、啟動時提醒更新、接收 Beta 版更新（見「自動更新」）。
    - **意見回報**（`feather_core::feedback`，有單元測試）：說明（最好在這裡回報、寄給誰、附上什麼、不附什麼、透過 FormSubmit、擔心沒寄到可以到 GitHub）、多行文字框（Enter 換行，最多 4,000 字）、狀態文字（在按鈕上面、佔滿寬度），最下面一列左邊「送出」、右邊「到 GitHub 回報」（備用管道：`ShellExecute` 開 `feedback::ISSUES_URL`，文字框有內容就先複製到剪貼簿，狀態寫「在那邊貼上即可」；失敗時的說明也提到它）。按「送出」或在文字框按 Ctrl+Enter：內容去掉前後空白、空的就提示先寫；在背景執行緒用 WinHTTP POST 一份 JSON 到 `feedback::ENDPOINT`（FormSubmit 的 AJAX 端點 `https://formsubmit.co/ajax/pity0125@gmail.com`，`update::post_json`；帶 `Referer`，FormSubmit 拒收沒有來源網頁的送出），欄位是 `_subject`（含版本）、`_template`、`_captcha`、`message`、`version`、`windows`（組建編號）、`language`，刻意不送 `email`／`_replyto`（使用者不必填，信上也沒有使用者的地址）。逾時：找伺服器、連線各 8 秒，送出 10 秒；內容送出後等回應最多 8 秒（`feedback::REPLY_WAIT_MS`，`WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT` 另外設，預設是 90 秒）。FormSubmit 收到後先寄信，常常 20 秒以上才回應（實測信已經寄到、回應還沒來），所以送出成功（`WinHttpSendRequest` 成功）後等回應逾時當成送到了（`update::PostError::NoReply`）；送不出去、或送出後連線被中斷才是沒送出。等的這幾秒內回應「要啟用」或其他錯誤時照樣說明。等待多半是 FormSubmit 那邊處理得慢，所以改成背景寄、不必等：傳送中文字框唯讀、「送出」不能按，說明寫「傳送中…（N 秒）可以直接關掉設定視窗，會在背景繼續傳送」（`feedback_tick` 每秒更新）。正在寄、寄好的結果與還沒寄出的文字放在 `settings_dialog::FEEDBACK`（靜態、有鎖）：關掉設定時記下文字框的內容（下次開啟 `restore_feedback` 放回去，還在寄就接著顯示傳送中），寄出了才清掉。寄好時設定開著就 `PostMessage` `WM_FEEDBACK_DONE` 給它，關掉了就給主視窗 `WM_APP_FEEDBACK`，在狀態列說「意見回報已送出」或失敗原因（內容還留在設定裡，可以再送）；設定剛好在關的時候寄好，關閉時（`keep_feedback`）把還沒顯示的結果轉給主視窗。整個 Stillfeather 關掉時還在寄：交出主視窗的身分（互斥鎖）後再等最多 30 秒（`wait_for_feedback`），重新開啟不受影響。trace.log 記下送出、HTTP 狀態或 WinHTTP 的錯誤代碼。不在訊息參數傳指標：寄出了就清空文字框、說「已送出」；`{"success":"false"}` 或連不上就說明原因、文字留著可以再送。FormSubmit 第一次收到時會寄啟用信給開發者，按「Activate Form」之前回應會說要啟用（`Failure::NeedsActivation`，使用者看到「回報信箱還沒啟用」）；啟用後可以把端點的信箱換成 FormSubmit 給的隨機代碼。這一頁和其他設定無關：不用按「儲存」、不觸發預覽，底部的「還原預設值」隱藏。
  - 切換分類只是顯示或隱藏控制項，還沒儲存的修改都留著；底部固定「儲存」「取消」，一次儲存全部分類。輸入有誤時切到那個分類並說明原因。Ctrl+Tab／Ctrl+Shift+Tab、Ctrl+PgDn／PgUp 換分類，焦點在左邊的導覽時 ↑／↓ 也可以。
  - **點選就預覽**（`settings_dialog::live_preview`、`App::preview_settings`）：每次 `WM_COMMAND` 之後（換分類、語言、快速鍵、檢查更新、Windows 整合、還原分頁、更新提醒除外；文字框只在 `EN_CHANGE`），目前填的設定都有效時（`collect` 成功；正在打的顏色、超出範圍的寬度先不動）套用到主視窗：`apply_settings`，還沒寫進設定檔；和上次預覽的一樣就不再套用。語言照舊（要重新開啟）。側欄圖片還沒存檔，直接把選的圖片交給主視窗（`App::logo`）。第一次預覽時主視窗記下原本的設定（`App::settings_backup`）；`open_settings` 在設定關閉後取出：按「取消」或關掉時改回去，按「儲存」時寫入新的設定再套用一次（圖片的檔案剛寫好，要重讀），寫不進去時改回去。「設定已在其他視窗變更」的檢查比對的是原本的設定。設定視窗和裡面的控制項都用主視窗的主題，預覽後整個重畫，跟著新的顏色；標題列由 `apply_theme_to_controls` 的 `restyle_thread_captions` 一起換。
  - 視窗的文字與版面跟著文字大小放大（`theme::ui_font`、`controls::set_fonts`）；整個視窗放不進螢幕的工作區時縮小到放得下（最小 100%）。
  - 底部左邊的按鈕寫明範圍：「還原『文字與語言』的預設值」等，只填入目前分類的預設值（Windows 整合是第一次執行時的狀態：設為預設檔案總管、攔截 Win+E 開啟，開檔視窗關閉），主視窗先預覽，需再按「儲存」才會寫入，常用位置不受影響。
- **深色模式**：標題列、清單、樹狀圖、捲軸與右鍵選單都跟著切換。系統切換深淺色時即時更新。深淺色只在設定 › 主題與顏色切換（以前頂列的月亮按鈕已經拿掉）。
- **高 DPI**：採 Per-Monitor V2，換到不同縮放的螢幕時，字型、圖示與布局會重新計算。

## 比 C# 版多的部分

- **刪除**：Delete、Ctrl+D 或工具列送到資源回收筒。要不要先確認照 Windows 自己的設定（資源回收筒「內容」的「顯示刪除確認對話方塊」，`SHGetSetSettings` 的 `fNoConfirmRecycle`；Windows 10／11 預設不確認）。目的地不支援回收筒（網路磁碟、檔案太大）時，Windows 會先警告將永久刪除（`FOF_WANTNUKEWARNING`）。
- **永久刪除**：Shift+Delete，或按住 Shift 點「刪除」（工具列、清單與側欄的右鍵選單），和檔案總管相同（`OpKind::DeletePermanently`：`FO_DELETE` 不帶 `FOF_ALLOWUNDO`）。一定先確認：警告圖示、「要永久刪除『X』嗎？」「不會放進資源回收筒，無法復原。」，預設焦點在「取消」（`dialog::confirm_danger`），一路按 Enter 不會誤刪。不記錄復原。
- **移動**（剪下貼上、拖放）不再先確認；目的地已有同名項目時 Windows 仍會詢問。刪除與移動完成後，狀態列寫「已把 N 個項目移到資源回收筒 · Ctrl+Z 可復原」「已移動 N 個項目 · Ctrl+Z 可復原」，用重點色粗體顯示 8 秒。
- **就地重新命名**：F2 或「新增資料夾」後直接在清單中編輯名稱，預設只選取主檔名。
  - 新增資料夾（按鈕、Ctrl+Shift+N、右鍵選單）不重新讀取整個資料夾：建好後直接把它加進清單（`fs::entry_of`、`App::add_new_item`）、選取，再以貼出的訊息（`WM_APP_BEGIN_RENAME`）進入改名。在按鈕或選單的點擊處理裡直接開始編輯時，滑鼠放開、焦點轉移會馬上把編輯框收掉。類型篩選（例如「圖片」）會把新資料夾藏起來時換回「全部」。每一步都寫進當機記錄（`改名新項目：…`），沒有進入改名時看 `trace.log` 停在哪一步。
  - Windows 右鍵選單的「新增 ▸」（資料夾、文字文件…）：資料夾空白處的選單有站台（`menusite.rs`，`IObjectWithSite::SetSite`；和選單一樣在背景執行緒上，用貼訊息交回主視窗）。「新增 ▸」以 `IServiceProvider::QueryService` 要 `INewMenuClient`（IID `dcb07fdc-3bb5-451c-90be-966644fed7b0`）：`IncludeItems` 回傳 3（檔案與資料夾都列出，少一個選單就少東西），建好後以 `SelectAndEditItem` 給完整的 PIDL 與旗標（`flags & 1` 是改名、0 是只選取；Windows 可能先送一次選取再送一次改名，實測 Windows 11 送 4、再送 7）。路徑用站台記的資料夾加上檔名組成（桌面、OneDrive 這類位置的寫法才對得上），交給主視窗（`WM_APP_BEGIN_RENAME`）：清單還沒有它就補上，分頁還在讀取（命令後的重新整理）就等讀好再改名；正在改名時，命令後 1.2 秒的那次重新整理略過這一欄。類型篩選或搜尋框正在篩選時換回「全部」。站台另外提供 `IShellView`（有些處理程式走 `SelectItem`）；Windows 要過哪些介面、有沒有給都記在 `trace.log`。7-Zip 解壓縮等其他命令不呼叫這些介面，不會跳進改名。
  - 轉給清單的編輯框通知（`WM_COMMAND`，`EN_*`）不當成命令：以前搜尋框篩選中或換回「全部」時，改名框會馬上被收掉。
- **批次重新命名**：選多個項目按 F2（或右鍵「批次重新命名…」）開對話方塊（`src/win/batchrename.rs`）：尋找、取代為（可以區分大小寫、連副檔名一起改；尋找留空時整個主檔名換成「取代為」），編號（不加／前面／後面、起始、位數、分隔字），下面即時列出改名前後的對照（虛擬清單）。規則與檢查在 `feather_core::batchrename`（有單元測試）：名稱空的、無效、保留名稱、這批裡重複、和清單上看得到的其他項目同名的以重點色標出、不改。編號照清單上的順序；位數預設是最大編號的位數（至少 2）。
  - 實際改名（`fileops::rename_all`）：目標剛好是這批另一個項目原本的名稱（a、b 互換，或整批往後編號）時，先改成暫時的名稱（同一個資料夾的 `.stillfeather-rename-<程序>-<序號>`），其他的改完再改成最後的名稱（`batchrename::steps`）；卡在暫時名稱的會改回原本的名稱。改好的記成一個復原操作（`undo::Action::Renames`），按一次 Ctrl+Z 用同樣的方法全部改回來（原本的名稱被這批裡另一個佔著也算能改回，見 `undo::restorable`）。搜尋結果直接改那幾列的名稱（各分頁、兩欄都改；改名的是資料夾時，裡面找到的項目的位置也換掉，見 `App::rename_search_rows`），資料夾清單重新讀取並選取改好的項目。
- **用裡面的檔名命名**（右鍵，選的都是資料夾時；搜尋結果也可以，資源回收筒、「網路」、共用資料夾清單、手機沒有）：名稱規則在 `feather_core::foldername`（有單元測試；繁簡體的版本、複製記號和自動產生的名稱都認得，和介面語言無關），只看資料夾裡直接放的檔案名稱，一個檔案都沒有才用子資料夾名稱；隱藏、系統和暫存檔不算。只列名稱、不打開檔案（雲端檔案不會下載），在背景讀，每個資料夾最多 2,000 個檔案、3 秒。
  - 選一個：讀完直接進入改名並填好（`App::edit_row_with`）：和自己打好的字一樣，按 Enter 或點別的地方就套用，Esc 才取消（不像改名失敗後填回的字，沒按 Enter 離開就放棄）。讀的期間換了資料夾、選取或正在改別的名稱就不跳出來。不能命名時在狀態列說原因。
  - 選多個：對照表視窗（`win/foldernames.rs`，和批次重新命名共用 `win/tabledialog.rs`）。同名加 (2)、(3)、手動改的名稱照 `batchrename::Problem` 檢查（`batchrename::plan_names`）；清單上同時選了上層和它底下的資料夾時底下的不改。全部讀完才能按「重新命名」，之後走批次重新命名同一條路（`App::apply_renames`）；裡面有檔案被其他程式開著的資料夾，先說出是哪個程式。
  - 「移到新資料夾」用同一套規則取名（`App::common_name_of`，只用清單上已經有的名稱），找不到照舊叫「新增資料夾」。
- **改名後跟著換**（`App::follow_renames`，重新命名、批次重新命名、「用裡面的檔名命名」和它們的復原）：側欄的釘選與自訂標籤、各資料夾的檢視記錄裡，改到的資料夾和它底下的路徑換成新的；沒有相關的路徑不寫設定檔。搬移不處理。
- **復原（Ctrl+Z）**：可以復原重新命名（含批次重新命名，一次全部改回來）、移動（剪下貼上、拖放到資料夾、分頁、路徑列或側欄）、刪除到資源回收筒，以及剛新增的資料夾和檔案，最多記住最近 30 個操作，一次復原一個。
  - 剛新增的（「新增資料夾」按鈕、Ctrl+Shift+N、右鍵「新增資料夾」與「新增 ▸」；`undo::Action::Created` 記路徑、是不是資料夾、建好時的大小與修改時間）直接刪掉，不確認、不進資源回收筒。只刪沒動過的（`undo::created_state`：資料夾是空的、檔案的大小與修改時間和剛建好時相同）；動過的在狀態列說明原因，這次到此為止、不接著復原更早的；已經不在原處的略過。第一次取的名字記在同一筆（打好名稱按 Enter，一次 Ctrl+Z 就刪掉），之後另外改名是獨立一筆。改名框還沒打字時按 Ctrl+Z：關掉框並刪掉（打了字的是復原打字）。被其他程式開著時和刪除一樣列出是哪個程式。Windows 通知兩次只記一筆。「貼上」存成的檔案不記。
  - 刪除的項目會從資源回收筒搬回原位（依原路徑與刪除時間找出這次刪掉的那一個）；已永久刪除、資源回收筒已清空、或網路位置上刪除的項目無法復原。
  - 復原前會先檢查現況：原位置已有同名項目時不會覆蓋，該項目會列在「沒有還原」的清單裡；整筆已被其他程式改動的紀錄會略過，直接復原更早的一筆。
  - 在路徑或搜尋輸入框裡按 Ctrl+Z 是復原輸入的文字；資料夾空白處的右鍵選單最上面也有「復原…」。復原完成後會選取還原的項目。
  - 不記錄複製（不會刪掉複製出來的檔案）；從 Stillfeather 拖到檔案總管或其他程式的移動，請在那個程式裡復原。
- **在同一資料夾貼上**：會由 Windows 自動建立「- 複製」副本。C# 版會拒絕這個操作。
- **網路位置**（UNC、NAS）：
  - 路徑列輸入 `\\nas`（只有電腦名稱）時列出那台電腦分享的資料夾（`fs::list_shares`，NetShareEnum level 1；只列磁碟共用，C$、ADMIN$ 這類特殊共用只在「顯示隱藏的項目」時列出）。`\\nas\`、`//nas`、`\\?\UNC\nas` 都視為同一個位置（`paths::unc_server`）。
  - 麵包屑把網路路徑分成電腦（`\\nas`）與共用資料夾（`share`）兩段，點電腦那一段回到共用資料夾清單，它的箭頭也列出共用資料夾；在共用資料夾的根目錄按「上一層」也回到清單（`paths::up_target`）。
  - 共用資料夾清單不是真的資料夾：不能新增資料夾、貼上、搜尋、拖放進來（工具列的「新增資料夾」「貼上」停用，用快速鍵時狀態列說明原因），共用資料夾本身不能刪除、移動、改名（要在分享它的那台電腦上管理；複製可以），也不監看變動（F5 照樣重新列出）。
  - 讀取時需要帳號密碼（錯誤碼 5 存取被拒、86 密碼錯誤、1326 登入失敗、1244 尚未驗證）：叫出 Windows 自己的登入視窗（`fs::connect_interactive`，`WNetAddConnection3W` 加 `CONNECT_INTERACTIVE | CONNECT_PROMPT`，有「記住我的認證」），登入成功後自動再讀一次；只有電腦名稱時連到 `\\nas\IPC$`。不加 `CONNECT_UPDATE_PROFILE`，不會變成永久的網路磁碟機對應。按取消時寫「需要登入才能開啟 …（已取消）」。都在背景執行緒做，等登入、等逾時都不會卡住視窗。
  - `fs::FsError::Message` 帶著 Win32 錯誤碼（`fs::Msg`），介面依錯誤碼分辨要不要登入。常見的網路錯誤補上說明（`util::error_text`）：53／67 找不到電腦或共用資料夾、1219 已經用另一組帳號連到這台電腦、1272 Windows 封鎖訪客存取（Windows 11 24H2 之後很多 NAS 訪客共用都會遇到）。
- **內容**：Alt+Enter 或右鍵開啟 Windows「內容」對話方塊；選了好幾個項目時用 `SHMultiFileProperties` 開「全部項目」的那一個（屬性勾選套用到每一個），開不起來（手機上的項目等）才只開第一個。清單靠自動重新整理跟上屬性的變化（`watch::same_entries` 連隱藏屬性一起比）。
- **右鍵選單的版面**：Stillfeather 自己的命令都有圖示，分成幾段放在上面，接著是 Windows 與已安裝程式的項目，「內容」固定在最下面：
  - 清單項目：開啟、在新分頁開啟（搜尋結果另有開啟所在位置；只選了一個資料夾時另有在這裡開啟 PowerShell 視窗）／剪下、複製、貼上、重新命名、刪除／釘選到常用位置或取消釘選、複製路徑
  - 資料夾空白處：重新整理、全選／貼上、新增資料夾／釘選或取消釘選這個資料夾、複製目前資料夾路徑、在這裡開啟 PowerShell 視窗（搜尋結果沒有）
  - 側欄：開啟、在新分頁開啟、在這裡開啟 PowerShell 視窗／剪下、複製、刪除（磁碟根目錄不能剪下或刪除）／釘選或取消釘選、複製路徑
- **在這裡開啟 PowerShell 視窗**（`feather_core::terminal`、`fileops::open_powershell`）：裝了 PowerShell 7 時用它（`%ProgramFiles%\PowerShell\7\pwsh.exe`，或 Microsoft Store 版的應用程式執行別名），否則用內建的 Windows PowerShell 5.1。開在 Windows 終端機還是傳統主控台視窗，由 Windows 的「預設終端機應用程式」設定決定。參數是 `-NoExit -Command "Set-Location -LiteralPath '…'"`：整個命令放在雙引號裡（路徑裡連續的空白不會被壓成一個），單引號（含 ‘ ’ ‚ ‛）重複一次跳脫；路徑不太長時也當作工作目錄。Windows 自己的延伸項目「在這裡開啟 PowerShell 視窗」（Shift+右鍵）因此不再重複出現。
- **右鍵選單包含已安裝程式的項目**：Windows 提供的那一段與檔案總管「顯示其他選項」相同來源。例如：
  - 在終端中開啟、使用 Visual Studio 開啟、Open Git GUI／Git Bash here、7-Zip
  - 開啟檔案的應用程式、傳送到 ▸、新增 ▸、建立捷徑、授與存取權給
  - 按住 Shift 再按右鍵，會多出延伸項目（例如「複製為路徑」）
  - 開啟、剪下、複製、貼上、刪除、重新命名、內容這些 Stillfeather 本來就有的命令，不會重複出現，仍由 Stillfeather 處理（刪除一樣走 Stillfeather 的確認對話方塊）；Windows 的「釘選到快速存取」「釘選到開始」是檔案總管與開始功能表的釘選，和 Stillfeather 的常用位置不同
  - 執行 Windows 項目後會自動重新整理，稍後再整理一次給在背景完成的命令
  - 搜尋結果若同時選了不同資料夾的項目，只顯示 Stillfeather 自己的項目
- **其他**：輸入框自動全選、Backspace 返回上一頁、Ctrl+Shift+C 複製路徑、在路徑列輸入檔案路徑時會開啟所在資料夾並選取該檔案；路徑列也接受以目前資料夾為準的相對路徑（`..`、子資料夾名稱、`\Windows`）。焦點在側欄時，Ctrl+C／Ctrl+X／Ctrl+Shift+C／Alt+Enter 針對側欄選取的資料夾。
- **狀態保留**：切換分頁時保留每個分頁的選取與捲動位置。
- **最近使用的檔案**（`win/recent.rs`、`App::show_recent`）：側欄「常用位置」第一項（`NodeKind::Recent`，path 是 `::recent`，不是資料夾，不能拖放進去、沒有右鍵選單）。在背景執行緒（初始化 COM）讀 `FOLDERID_Recent` 裡的捷徑：依修改時間由新到舊取最新 400 個，用 `IShellLinkW::GetPath`（不解析、不碰網路）取目標，留下還在的本機檔案，最多 150 個。分頁進入搜尋模式（`tab.recent`），用 `COL_RELEVANCE` 排序、分數就是順序，所以有「所在位置」欄、可以篩選；換資料夾或開始搜尋就離開。
- **資料夾大小**（`feather_core::foldersize`、`fs::DirLister`、`win/foldersize.rs`、`app/sizecol.rs`、`App::folder_size_text`）：
  - 走訪（`Walk`）：`FindFirstFileExW` 的大小；不跟著連結走；雲端還沒同步的資料夾（屬性有 `RECALL_ON_OPEN` 或 `RECALL_ON_DATA_ACCESS`）不進去，當成讀不到；開不了或列舉到一半出錯的資料夾記數（整個讀不到寫「無法讀取內容」／「—」，一部分讀不到寫在狀態列）。最多 40 萬個項目或 20 秒（只算真正在算的時間），之後寫「超過 …」／「> …」。開每個資料夾前、每 512 個項目檢查一次取消。
  - 狀態列：選取剛好一個資料夾時在自己的執行緒（一般優先順序）算，先等 0.2 秒；一分鐘內算好的直接用。
  - 清單的「大小」欄（「檢視 › 顯示 › 資料夾大小」，`ShowFolderSizes`）：只有詳細資料檢視，「本機」頁、選擇器不變；資源回收筒寫刪除時記下的大小；連結、網路位置、光碟寫「—」。開資料夾或捲動停下 0.2 秒後，用 `LVM_GETTOPINDEX`、`LVM_GETCOUNTPERPAGE` 決定要算哪些（`App::scan_folder_sizes`，雙欄兩邊都算、作用中的先），捲走的取消；0.3 秒還沒算好才寫「計算中」。選項打開時，大小欄依清單字型量出「> 999 GB」「999.9 MB」「計算中」的寬度當下限（`widest_cells`；简中字型比較寬，雙欄、文字 150% 的窄欄否則會截掉），名稱欄讓出來；關閉時欄寬不變。最多兩個執行緒，`THREAD_MODE_BACKGROUND_BEGIN`（CPU、磁碟讓給前景），算超過 1 秒就讓給後面的、輪過一遍再接著算（讓出時沒有開著任何資料夾），閒置一分鐘結束；算的時候不握著佇列的鎖。結果約 0.1 秒合併一次，只重畫有變的列，不重新排序。
  - 快取約 2,000 筆（`thumbs::Cache`，以 `paths::path_key` 為鍵），狀態列共用。重算（先留著舊數字）：F5（`sizes_recompute`）、檔案作業與右鍵選單改到的地方、資料夾的修改時間變了（同一個資料夾 30 秒最多一次）、重新進入而且超過 5 分鐘、狀態列超過一分鐘。改名成功（含批次、復原、移到新資料夾）把結果搬到新的路徑。
  - 改名、搬移、刪除、復原、拖放、執行右鍵選單的 Windows 命令之前，先取消和來源有關的計算（來源、上層、裡面的），最多等 0.5 秒讓執行緒放開資料夾；背景的檔案作業進行中不算這些，拖放中不開始新的。
  - 已知限制：更深層的檔案變了（資料夾本身的修改時間沒變）不會馬上反映，按 F5 才重算；正在算的那幾秒，其他程式要替那個資料夾改名，或從 Windows 退出隨身碟，仍可能被擋。
- **插拔磁碟**（`tree.rs` 的 `refresh_drives`）：三個來源都會觸發檢查：`WM_DEVICECHANGE`（`DBT_DEVICEARRIVAL`、`DBT_DEVICEREMOVECOMPLETE`、`DBT_DEVNODES_CHANGED`）、殼層的磁碟通知（`watch::register_drive_events`：對桌面遞迴註冊 `SHCNE_DRIVEADD`／`DRIVEREMOVED`／`MEDIAINSERTED`／`MEDIAREMOVED`，訊息 `WM_APP_DRIVE_EVENT`）、切回視窗。收到裝置通知後 0.4 秒看一次 `GetLogicalDriveStrings`，沒變就每秒再看，共四次（`App::schedule_drive_check`），因為磁碟代號可能晚一點才指派。清單有變才重建「磁碟」底下的節點並重讀剩餘空間。
- **磁碟剩餘空間**（`fs::disk_space`、`App::refresh_drive_space`）：`GetDiskFreeSpaceExW` 在背景一個磁碟一個磁碟讀（光碟機略過）；本機與網路磁碟各用一個執行緒（`space_reads`），斷線的網路磁碟不會拖住本機的。重建側欄、檔案作業完成、按 F5 時馬上讀；切回視窗與視窗在最前面時每 3 秒（`TIMER_SPACE`）也讀，這時網路磁碟最多每 30 秒一次；不在最前面時計時器自己停掉。讀取中又要求更新時，讀完再讀一次。畫出來沒有差別（`format::same_space`）就不重畫。側欄的磁碟列名稱往上移，下面畫細的用量條、右邊「剩 45 GB」（`format::free_space`），剩不到一成（`format::low_space`）用 `theme::danger` 的紅色；沒有選取時狀態列加上「C: 剩 45 GB」。
- **檔案正在使用中**（`win/locks.rs`、`App::resolve_in_use`）：刪除、搬移（`run_operation`，複製不檢查）、重新命名失敗、移到新資料夾之前，先找出真的擋住的檔案：用 `DELETE` 權限、允許別人讀寫刪除、`FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT` 開一次，`ERROR_SHARING_VIOLATION` 才算（允許刪除的開檔不擋操作，不列出）；資料夾掃描裡面最多 600 個檔案、0.3 秒，不跟著連結，只看本機磁碟。再用 Restart Manager（`RmStartSession`、`RmRegisterResources`、`RmGetList`，`RM_PROCESS_INFO` 668 位元組有版面測試）查是哪些程式；是 Stillfeather 自己（或預覽的工作程式，`preview::is_worker`）就先關預覽再看一次。對話方塊（`dialog::Field::Check` 勾選方塊，一個程式一列，最多 8 列；同名的程序併成一列）：只有一個程式而且找得到主視窗（`EnumWindows`：看得到、沒有擁有者）時有「切換到」；「結束勾選的程式」在 `dialog::confirm_danger` 確認後，把勾選的程序（程序代號加開始時間的 `RM_UNIQUE_PROCESS`）註冊到新的 Restart Manager 工作階段再 `RmShutdown(0)`，只關那幾個（像登出時請程式自己關，不強制；服務、檔案總管、系統程序的勾選方塊是灰的）；不只一個項目時有「略過」（`InUse::Skip`：本身或裡面有檔案被佔用的項目從這次操作拿掉，其他照常）；「重試」重新檢查，勾選保留。找不到是哪個程式時照舊交給 Windows 的訊息。
- **移到新資料夾**（`App::move_to_new_folder`）：只搬直接在目前資料夾裡的選取項目，建資料夾（`create_folder_named`，名稱見上面「用裡面的檔名命名」）後逐一 `MoveFileExW`（同一個磁碟，直接改路徑）；一個都沒搬成就刪掉空資料夾。記成 `Action::NewFolder`，接著馬上的改名由 `History::renamed` 更新同一筆，所以一次 Ctrl+Z 就全部搬回原處並刪掉（空了的）資料夾。
- **剪貼簿貼成檔案**（`App::paste_content`、`clipboard::content`、`feather_core::pastefile`、`win/wic.rs`）：剪貼簿沒有 `CF_HDROP` 時，有「PNG」格式（截圖工具、瀏覽器）就照原樣寫入；只有 `CF_DIBV5`／`CF_DIB` 而且沒有文字（按 PrtScn）時轉成像素（24／32 位元，Alpha 全 0 當不透明），用 WIC 編碼成 PNG（不透明 24 位元、有透明度 32 位元）；有文字時（Word、Excel 也會附點陣圖）存文字：一個 http(s) 網址存成 `.url`，其他存成 UTF-8、CRLF 的 `.txt`。先用 `create_new` 佔住名稱（重複時加「 (2)」），寫好後加進清單並進入改名。`has_content` 不開剪貼簿，給「貼上」按鈕與右鍵選單判斷能不能按。

## 操作方式

快速鍵集中在一張表（`src/keymap.rs`）：每一筆記下按鍵、修飾鍵、在哪裡有效（全域、不在輸入框裡、清單）與對應的命令。主視窗的按鍵處理查這張表（`src/win/app/keys.rs` 的 `handle_key` → `run_key_command`），說明頁（F1、右上角的 ?）的快速鍵一覽也從這張表產生（`Keymap::help_sections`：依分頁與雙欄、檢視、移動與搜尋、檔案與資料夾、其他分段）；選擇器用同一張表判斷哪些是分頁、雙欄、設定的快速鍵。修飾鍵必須完全相同才算。單元測試確認同一個地方沒有兩筆一樣的按鍵組合，以及 D 鍵只有 Ctrl+D（刪除，清單）、Alt+D（編輯路徑）、Ctrl+Shift+D（只提示雙欄改成 Ctrl+\）三種。快速預覽的鍵（`Cmd::Preview`）和「雙擊空白鍵」（`Binding::double`）也在表裡，按住、輕點與連按在 `handle_key` 分辨；輸入框裡的 Enter／Esc、Tab 換焦點、打字跳到項目、選擇器與麵包屑選單自己的按鍵不在表裡。新增快速鍵時加在這張表。

**自訂快速鍵**：主視窗用的是 `Keymap`（`App::keymap`，啟動與套用設定時載入），按鍵處理、選擇器、說明一覽都查它，不再直接讀常數表。每個命令有不會變的英文代號（`Cmd::id`：`new-tab`、`go-to-tab-3`、`view-2`、`delete-permanently`…；舊快速鍵的提示不能自訂），按法用說明裡的寫法（`parse_combo`：`Ctrl+Shift+T`、`Alt+←`／`Alt+Left`、`Ctrl+PageDown`、`F1`～`F24`、雙擊空白鍵寫成 `Space×2`，不分大小寫、可以有空白），`label` 寫回同樣的字，畫面上用 `display_label`（「空白鍵」「雙擊空白鍵」）。`Keymap::with_overrides([(代號, [按法…])])` 套上自訂：那個命令原本的按法（包括不列在說明裡的）全部換掉，空的表示不用快速鍵；範圍沿用預設（刪除、重新命名只在清單上）；和別的命令撞在一起時自訂的優先，被拿走的那個命令會在回傳的訊息裡說明；沒有 Ctrl 或 Alt 的字母、數字、空白鍵、Esc、Tab 與標點不能自訂（打字跳到項目、離開輸入框、換焦點要用）；單按空白鍵只能給快速預覽，任何其他命令都可以用「雙擊空白鍵」（等按法時按兩次空白鍵）。`Keymap::conflicts` 列出同一個地方兩筆一樣的按法。「設定 › 快速鍵」（`win/keylist.rs`）：上面一排功能分類按鈕（依 `keymap::Section`：分頁與雙欄、檢視、移動與搜尋、檔案與資料夾、其他，有改過的分類後面標「•」），下面是那個分類的命令與目前的按法（自己畫、可以捲動的清單）。點一個命令（或用方向鍵選到按 Enter）就開始等按法：清單在 `WM_GETDLGCODE` 要所有按鍵（Tab、Esc、Enter、Alt 組合都收得到），設定視窗的換分類按鍵（Ctrl+Tab 等）這時也不攔；只按了 Ctrl、Shift、Alt 繼續等，Esc 取消，點到別的地方也取消。按下的組合換掉這個命令原本所有的按法；不能用的（`Combo::reserved`）或存不進設定檔的（`Combo::round_trips`，例如數字鍵台的按鍵）在那一列說明原因；已經是別的命令的按法（`Keymap::taken_by`）時先問，同意就從那個命令拿走。改過的命令前面有重點色小圓點與「還原」，等按法時可以按「不用快速鍵」停用。改的是清單自己的複本，按「儲存」才寫進 `settings.json` 的 `Shortcuts`；「還原『快速鍵』的預設值」清空所有自訂。

| 按鍵／操作 | 功能 |
|---|---|
| Ctrl+T、Ctrl+N、分頁列 ＋、雙擊分頁列空白處 | 在作用中欄新增分頁 |
| Ctrl+W、分頁中鍵、分頁上的 × | 關閉分頁 |
| Ctrl+Tab、Ctrl+Shift+Tab、Ctrl+PgUp／PgDn、在分頁列滾動滑鼠 | 切換分頁 |
| Ctrl+1～8、Ctrl+9 | 跳到作用中那一欄的第 1～8 個分頁、最後一個分頁（同瀏覽器；Ctrl+Shift+1～8 仍是切換檢視） |
| Ctrl+Shift+T | 重新開啟剛關掉的分頁（Ctrl+W、中鍵、× 關掉的，最多記 20 個；放回原來的位置，上一頁／下一頁紀錄與選取的項目也還原） |
| Ctrl+Shift+PgUp／PgDn、分頁右鍵、拖曳分頁 | 調整分頁順序（雙欄時可以拖到另一欄的分頁列；一欄的最後一個分頁不能拖走）；拖到另一個 Stillfeather 視窗的分頁列就移過去（主視窗唯一的分頁不行，拖它是移動視窗） |
| Ctrl+P | 快速前往最近去過或釘選的資料夾 |
| 上一頁／下一頁按鈕按右鍵 | 列出去過的資料夾（最多 15 個），點了直接跳過去 |
| 搜尋框打字 | 即時篩選目前的清單（Enter 才搜尋） |
| 改名時按 Tab／Shift+Tab | 存好後改下一個／上一個（名稱不能用時留著打好的字） |
| 滑鼠停在項目上 | 快速預覽，移開就關閉（預覽方式是按鍵預覽時要再按住預覽鍵，放開就關閉；關閉快速預覽時不預覽） |
| 按住預覽鍵（預設空白鍵） | 放大預覽（懸停的項目或選取的項目），放開就關閉（按住時方向鍵換項目） |
| 輕點預覽鍵（0.3 秒內放開） | 放大預覽並留著，再按一次或 Esc 關閉 |
| Alt+↑、在清單的空白處點兩下 | 上一層（點兩下可以在 設定 › 快速鍵 › 移動與搜尋「上一層」旁邊關掉） |
| Ctrl+Z | 復原重新命名、移動或刪除到資源回收筒 |
| Ctrl+\\（同 VS Code 的分割編輯器）、頂列雙欄按鈕 | 切換單欄／雙欄。舊的 Ctrl+Shift+D 保留一兩個版本，按了只在狀態列提示改成 Ctrl+\\ |
| Ctrl+E、Alt+D、點麵包屑最後一段或空白處 | 編輯路徑（Enter 前往或執行，見下方「路徑列執行程式」；Esc 取消；舊的 Ctrl+L 只在狀態列提示改成 Ctrl+E） |
| 麵包屑子資料夾選單開著時：↑／↓、Home／End、PgUp／PgDn、打字 | 選擇資料夾（Enter 開啟，Esc 關閉，←／→ 換成相鄰那一段的選單） |
| Ctrl+F | 展開搜尋；Enter 開始，Esc 取消搜尋；正在看搜尋結果時 Esc、搜尋框的 ×、清空後按 Enter 都回到原本的資料夾（`App::exit_search`），沒有在搜尋就收回成按鈕 |
| Alt+←／→／↑、Backspace、滑鼠側鍵、鍵盤的上一頁／下一頁鍵 | 上一頁／下一頁／上一層 |
| F5 | 重新整理（搜尋結果會回到資料夾清單） |
| F2 | 重新命名 |
| Delete、Ctrl+D | 刪除到資源回收筒（與檔案總管相同；清單有焦點時） |
| Shift+Delete | 永久刪除（先確認，無法復原） |
| Ctrl+C／X／V | 複製／剪下／貼上 |
| Ctrl+Shift+C | 複製路徑 |
| Ctrl+Shift+N、「新增資料夾」 | 新增資料夾並馬上改名（同檔案總管） |
| Alt+Enter | 內容 |
| F12、Ctrl+, | 設定 |
| F1 | 說明頁 |
| 點篩選籤 | 只顯示該類型 |
| 點欄位標題、「排序」選單 | 排序（再點一次欄位標題反向） |
| 檢視 › 文字大小（或設定 › 文字與語言） | 放大檔名、欄位、側欄、分頁與狀態列的字 |
| Ctrl+Shift+1～8、「檢視」選單 | 超大圖示、大圖示、中圖示、小圖示、清單、詳細資料、並排、內容（記在目前的資料夾） |
| 在清單或側欄直接打字 | 跳到名稱開頭相符的項目（連打同一個字母會依序切換） |
| 拖曳檔案或資料夾到資料夾、另一欄、側欄、路徑列的某一層、分頁 | 移動或複製（規則同檔案總管，見下方「拖放」） |
| 在詳細資料檢視的空白處（項目左右兩側、最後一列下面）按住拖曳 | 框選（Ctrl 反轉、Shift 加入；只點一下是取消選取；見「框選與空白處」） |
| 拖曳資料夾到側欄「常用位置」或自訂標籤的標題 | 釘選在那個標籤裡（已經在別的標籤裡的移過去） |
| 側欄的空白處、標籤的標題按右鍵 | 新增標籤；自訂標籤可以改名、刪除；往上移、往下移 |
| 按住側欄標籤的標題上下拖曳 | 調整大標籤的順序（Esc 取消） |
| 用中鍵點資料夾（清單、側欄、路徑列的一段） | 在新分頁開啟：插在目前分頁的後面、不切過去（同瀏覽器；按住 Shift 時切過去），分頁切過去時才讀取（同還原的分頁，`open_in_background_tab`） |
| 搜尋框按 ↓（或 Alt+↓） | 最近搜尋 |
| 拖曳側欄或兩欄之間的分隔線 | 調整布局（自動儲存） |

**路徑列執行程式**（`App::address_enter`，判斷的規則在 `feather_core::runline`）：按 Enter 時依序判斷——
`shell:startup`、`shell:::{CLSID}`、`::{CLSID}` 用 `SHParseDisplayName` 解析，是檔案系統裡的資料夾就在 Stillfeather 開啟，否則（控制台、應用程式等虛擬資料夾）把解析出來的項目交給 `ShellExecuteExW`（`SEE_MASK_IDLIST`）；
`https:`、`mailto:`、`ms-settings:` 這類通訊協定（至少兩個字的協定名稱，`C:` 不算）交給 `ShellExecuteExW`；
程式、批次檔、捷徑（`.exe`、`.com`、`.bat`、`.cmd`、`.lnk`、`.url`、`.pif`、`.appref-ms`、`.msi`、`.msc`、`.cpl`）直接執行，工作資料夾是它所在的資料夾（網路上的不先檢查存不存在，免得離線時視窗凍住）；
資料夾照舊開啟，其他檔案照舊開啟所在的資料夾並選取它；
都不是時當成指令列：第一段（引號包起來的或到第一個空白）是本機存在的程式就帶著後面的參數執行，不含路徑的指令（`cmd`、`notepad`、`cmd /k dir`）交給 Windows 去 PATH、App Paths 找，工作資料夾是目前的資料夾（同檔案總管的路徑列：輸入 `cmd` 就在這裡開命令提示字元）。
資料夾名稱優先：目前的資料夾裡剛好有叫 `notepad` 的子資料夾時是開啟它。執行用 `fileops::run`（`SEE_MASK_FLAG_NO_UI`，錯誤由 Stillfeather 自己說明；UAC 視窗按「否」不算錯誤）。

**Shift+Enter 只顯示位置**（`App::address_reveal`）：貼上程式、捷徑的路徑只是想找到它時用，一律不執行。存在的檔案或資料夾：開啟所在的資料夾並選取它（資料夾也是選取，不是進去；磁碟根目錄直接開啟）。本機找不到時試著當成「程式＋參數」，選取程式本身；還是找不到就照一般的方式前往（顯示找不到的說明）。網路上的位置不先檢查存不存在，讀取所在資料夾後找得到就選取。`shell:` 位置照樣開啟；網址只在狀態列說明要按 Enter。

**最近搜尋**（`feather_core::recent`，設定檔的 `RecentSearches`）：每次開始搜尋時記下搜尋框的文字、篩選條件（類型、日期、大小）與範圍（整台電腦、含不含子資料夾），最新的在前面、一樣的不重複、最多 10 筆；搜尋結果改了篩選條件（同一次搜尋）時取代最前面那一筆，不另外多一筆。搜尋框按 ↓ 列出（`App::recent_search_menu`，選單開著時先選好第一項：開選單前貼一個做了記號的 ↓ 給自己，選單沒開成時在 `handle_key` 收掉），選一個就把這些全部換回去再搜一次；最下面可以清除。存不進設定檔（例如另一個視窗剛改了設定）時不打擾使用者。看不懂的紀錄略過，不讓整個設定檔讀不進來。

**搜尋框的提示**（`App::sync_search_cue`，每次 `update_chrome` 時比對，換了才送 `EM_SETCUEBANNER`；範圍按鈕的文字與圖示也在這裡更新）：範圍是整台電腦是「搜尋整台電腦…」，否則依作用中分頁的資料夾與「含子資料夾」寫成「在「下載」及子資料夾中搜尋…」「只在「下載」中搜尋…」；沒有資料夾的地方（「本機」）是「搜尋整台電腦…」，共用資料夾清單是「搜尋檔名…」。

## 救援

預設檔案總管、Win+E、開啟檔案視窗都交給 Stillfeather 時，如果某台電腦上它一啟動就當掉（常見原因是第三方的右鍵選單、縮圖或圖示擴充在它的程式裡出錯），使用者會連資料夾都打不開。所以有兩層救援：

- **自動**（`feather_core::crashguard`、`src/win/rescue.rs`）：主程式每次啟動先在 `%LOCALAPPDATA%\Stillfeather\startup` 放一個 `<開始時間毫秒>-<程序代號>` 的空檔案，正常結束或撐過 20 秒就刪掉（每次啟動各自一個檔案，同時開好幾個資料夾也不會互相覆寫）。下次啟動時如果一分鐘內已經留下三個，就不開 Stillfeather：改回 Windows 檔案總管與 Windows 的開啟檔案視窗、停止背景攔截 Win+E，並把選擇記成「關」（之後啟動不會又設回去；「攔截 Win+E」的選擇不動），用 Windows 檔案總管開啟這次要開的位置，再用最簡單的 Windows 訊息方塊說明（Stillfeather 自己的對話方塊可能正是出問題的地方），並把 `crash.log`、`trace.log` 複製成 `*-before-rescue.log`（下一次正常啟動會重新開始記錄）。選擇器（`--pick`）、背景攔截（`--win-e`）與 `--perf` 不經過這個檢查。
  - 測試方法：在命令提示字元執行三次「`start "" "…\Stillfeather.exe"`，等兩秒，`taskkill /f /im Stillfeather.exe`」（一分鐘內完成），第四次開啟就會救援。
- **手動**：`RestoreExplorer.cmd`（隨每個 Release 上傳，`build.ps1 -Setup` 會複製到 `dist\`）。不需要 Stillfeather 還在：結束 Stillfeather（包含背景攔截）、拿掉登入時的啟動、把開啟資料夾／磁碟與 Win+E 改回 Windows 檔案總管（安裝前另一套檔案管理程式的設定從 `HKCU\Software\Stillfeather\DefaultFileManagerBackup` 還原）、開啟檔案視窗改回 Windows 原本的；程式已經不在時也拿掉「已安裝的應用程式」裡留下的項目。只改 HKCU，不需要系統管理員權限。寫的是和 `shellreg::restore_default_file_manager`、`disable_picker` 同樣的登錄位置，改了那邊要一起改這裡。

## 設定檔

設定與常用位置存放在 `%LOCALAPPDATA%\Stillfeather\settings.json`，欄位格式與 C# 雛形相同。舊版（0.1.0 與 2026-11-22 最初發佈的 0.1.1）存在 `%LOCALAPPDATA%\FeatherFiles`（和 C# 雛形共用）：新版啟動時把 `install::MIGRATED_FILES`（設定、備份、資料夾檢視、更新狀態、每個程式上次的資料夾）搬到新資料夾（新資料夾已經有的不蓋掉），取代元件換到新資料夾登記之後，再刪掉舊資料夾剩下的記錄與舊元件（`rescue::migrate_data_dir`、`remove_old_data_dir`）。從此不再和 C# 雛形共用設定。寫入時會先寫暫存檔、清空緩衝再改名取代，避免檔案寫到一半而損毀。也可以用環境變數 `FEATHER_SETTINGS_PATH` 指定其他完整路徑。Rust 版另外記錄 `SidebarOrder`（側欄大標籤的順序，見「樹狀側欄」）、`CollapsedSections`（收起來的側欄大標籤）、`RecentSearches`（最近搜尋，見「操作方式」）、`ViewMode`（沒有個別記錄的資料夾所用的預設檢視）、`ShowHidden`（顯示隱藏的項目）、`Theme`（主題，見「主題」）、`PersonalizeCollapsed`（以前的個人化卡片收合，已不使用）、`Preview`（啟用快速預覽）、`SpacePreview`（預覽方式是空白鍵預覽）、`UpdateReminders`（更新提醒）、`RestoreTabs`（還原上次的分頁）、`MediaFolderIcons`（相片資料夾用大圖示）、`FoldersOnTop`（資料夾一律排在最前面）與 `Language`（介面語言：`System`、`zh-TW`、`zh-CN`、`en`；`zh-Hans`、`zh-SG` 也當成 `zh-CN`，不認得的值當成 `System`）；每個資料夾的檢視與排序另外存在同一個資料夾的 `folder-views.json`，上次的分頁存在 `session.json`，視窗位置在 `window.json`，最近去過的資料夾在 `recent-folders.json`。其他新欄位：`NameWidth`、`NameWidthDual`（名稱欄寬度）、`StartFolder`（起始資料夾）、`SidebarCollapsed`、`SidebarIconSize`（收合側欄與圖示大小）、`StatusViews`（狀態列的檢視按鈕）、`WindowsIcons`（圖示樣式用 Windows 的）、`HiddenColumns`（詳細資料不顯示的欄，例如 `["Type", "Note"]`）、`NoteWidth`、`NoteWidthDual`（拉過的備註欄寬度）、`CompactMenu`、`CompactMenuShow`、`CompactMenuHide`（精簡右鍵選單，見「精簡右鍵選單」；看過的其他程式項目在 `menu-items.json`）。備註另外存在同一個資料夾的 `notes.json`（見「備註」）。

設定檔讀不懂（例如手動改壞）時會改用預設值啟動，並先把原檔備份成同一個資料夾的 `settings.json.bak`，常用位置等內容不會在下次儲存時被預設值蓋掉而消失。

兩個版本使用不同的單一實例名稱，可以同時開著，不會互相攔截。

## 匯出、匯入與複製檔案總管的釘選

「設定 › 匯入與匯出」。這三個按鈕不經過「儲存」。

- **匯出檔**（`feather_core::transfer`，有單元測試）：一個 JSON，裝設定、`folder-views.json`、`notes.json`（只帶還存在的檔案的備註）、自訂側欄圖片、背景圖和自訂圖示。使用者資料夾、桌面、文件等位置底下的路徑寫成 `%USERPROFILE%`、`%DESKTOP%` 之類的代號，匯入時換成那台電腦的位置。不帶 Windows 整合（登錄）、最近搜尋、分頁與視窗位置。
- **匯入**（`backup.rs`、`App::import_settings`）：先讀檔、列出內容請使用者確認；把目前的狀態另存成 `before-import.json`（同樣的格式，可以再匯入回來），再寫入。設定整個換掉（本機才有的狀態保留），備註與資料夾檢視併進目前的。
- **複製檔案總管的釘選**（`quickaccess.rs`）：讀「常用資料夾」殼層資料夾，只取釘選的（`System.Home.IsPinned`，讀不到時看右鍵有沒有取消釘選），在背景執行緒做；由 `Settings::add_pins` 加到「常用位置」，已經有的略過。只讀，不改檔案總管。

## 尚未移植或刻意不同

- C# 版的 `--smoke-test` UI 自動檢查尚未移植。效能與閒置 CPU 改用 `perf.ps1` 量測（見下方「效能量測」）。
- 設定對話方塊沒有「中鍵拖曳數值即時預覽布局」。改為直接拖曳分隔線，放開後就會儲存。
- 預覽記憶體上限：C# 版會監看工作程序的 Private Bytes，超過 192 MiB 就終止；這版只保留 8 秒逾時。
- 預覽方式：C# 版是滑鼠停在圖片或 PDF 上的懸停預覽；這版改成按住預覽鍵（預設空白鍵）的快速預覽，並增加文字、程式碼（語法上色）與影片縮圖。
- 圖片預覽改用 Windows Shell 縮圖介面（`IShellItemImageFactory`），不再用 GDI+ 自行解碼。因此 WebP、HEIC 等只要系統裝有解碼器就能預覽，EXIF 方向也由系統處理；第一次預覽可能寫入系統縮圖快取。
- 與 C# 版相同，仍然沒有索引搜尋（搜尋直接掃描資料夾）。清單縮圖、還原上次的分頁、接管預設資料夾開啟方式是這版才有的。

## 驗證狀態

Stillfeather 在 Windows 11 上建置與日常使用，0.1.0 起以安裝程式在 GitHub Releases 發佈。程式碼在 Linux 上也能做大部分的檢查（Win32 宣告以 `cfg_attr(windows, link(...))` 標註，所以整個專案在 Linux 上也能 `cargo check`），GitHub Actions 則在 Windows 上執行全部測試並建置安裝程式（見「GitHub Actions」）。

- 整個專案（含所有 Win32 程式碼、安裝程式與 picker-dll）通過 `cargo check` 與 `cargo clippy` 型別檢查，沒有錯誤。
- 460 個核心單元測試通過，涵蓋：從檔名算共同名稱（需求列的繁簡例子、版本與複製記號、自動產生的名稱、詞的邊界、80 字上限）、改名表的同名編號與手動名稱檢查、批次改名互換名稱的復原、改名後路徑與資料夾檢視記錄跟著換、匯出檔（路徑代號換到另一台電腦、整顆磁碟上的資料夾、除了本機狀態以外的設定都帶走、拒絕別的檔案、壞掉的圖片略過）、精簡右鍵選單的項目代號（不同檔案認得是同一項、有穩定動詞時用動詞、常用的預設顯示、使用者的選擇蓋過預設、看過的項目存取）、複製檔案總管的釘選、拖釘選到釘選上組成標籤與標籤名稱不重複、受保護的系統檔何時列出、名稱排序鍵（邊讀邊合併和整個重排結果相同）、新分頁開啟與預覽窗格的設定值、雙擊空白鍵的判斷與範圍、側欄磁碟列的剩餘空間寫法、取捨與代號保留、側欄磁碟容量與收合／功能列／第二欄位置的設定值、資料夾排序與檢視分開記、貼上後要選取哪些名稱、視窗位置是否還在螢幕上、最近去過的資料夾與快速前往的排序、路徑補完與 `~`、資源回收筒清單記號與永久刪除只接受回收筒裡成對的紀錄、跳多步上一頁、磁碟名稱、简体中文（所有介面字串轉換後沒有臺灣用語、用詞與逐字對照的格式、依英文分辨的字串、整句改寫的樣板與 `{}`、格式化時填進去的值照原樣、`trf!` 參數沒有常值、Windows 顯示語言對應的介面語言、README.zh-CN.md）、工具列圖示大小的設定值（四個級距、範圍與看不懂的值）、側欄標頭的版面（大小、位置都沒動時在各種縮放與側欄寬度下和以前逐像素相同、放大縮小與移動的範圍、不顯示名稱時圖片可以用的寬度，以及設定檔裡看不懂或超出範圍的值）、更新後介紹哪幾版的新功能與視窗內文（依介面語言、上限）、意見回報（內容整理、JSON 不含使用者的 email、FormSubmit 的回應與要啟用時）、資料夾縮圖（第一層有相片或影片才取、相片都在雲端時只用快取、沒有相片的資料夾不算進副檔名的失敗次數）、命令列路徑結尾的引號、預設檔案總管也接手 explore 動詞（含 `Folder` 底下的命令與蓋過系統 `DelegateExecute` 的順序，`Folder` 底下不動其他動詞）、檔案總管「檔案使用中」對話方塊的標題、預設釘選只加一次與在側欄拖曳釘選的位置（同一個標籤換順序、移到別的標籤、空的標籤、放回原處不算）、剪貼簿貼成檔案（網址判斷、檔名、.url 與 .txt 內容、DIB 轉像素）、磁碟空間的文字與不足判斷、「移到新資料夾」與緊接著的改名的復原、更新後要不要提示新功能（`whatsnew`）、連續啟動失敗的判斷（一分鐘內三次、太舊或看不懂的記號、時鐘調整）、更新簽章與公鑰的格式（以 Python cryptography 產生的 ECDSA P-256 測試向量）、Base64、資料夾搬移的清單、選擇器（請求與結果的格式與版本、舊版元件寫出的請求與結果仍然讀得懂、比自己新的格式改用 Windows 的視窗、換行與定位字元不會破壞格式、類型的顯示名稱、萬用字元與類型篩選、檔名欄的多個名稱與路徑解析、每個程式上次用的資料夾與上限）、自動重新整理（讀取排程與節流、讀取中又有變更不會漏掉、變更通知對應到哪個資料夾、資料夾改名與搬移後的新路徑、丟進資源回收筒視為刪除、往上找還在的資料夾、清單是否相同、側欄子資料夾的增減）、更新提醒（版本比較含預覽版、`update.json` 的解析與檢查，包括 Windows PowerShell 寫出的格式、https 網址拆解、檢查間隔與略過的版本、SHA-256 與標準測試向量）、安裝程式參數（含更新模式）、Office 文件的內容擷取（以 Python 產生、含真實命名空間與樣式的 .docx／.xlsx／.pptx／.odt／.ods／.odp 測試檔，以及隨機破壞的檔案不會閃退）、DEFLATE 解壓（stored、固定與動態 Huffman，與 zlib 輸出比對；壓縮炸彈會被上限擋下）、ZIP 讀取、容錯的 XML 讀取、Excel 日期序號與數字格式、快速預覽的檔案分類、文字編碼判斷與各語言語法上色、復原紀錄與資源回收筒紀錄檔解析、檢視模式與大圖示縮放、設定檔讀寫（含 C# 版寫出的 `\uXXXX` 跳脫、文字大小，以及更新提醒的舊選擇照樣保留）、路徑處理與麵包屑分段（含網路位置：只有電腦名稱、共用資料夾根目錄、上一層回到共用資料夾清單）、快速鍵表（同一個地方沒有重複的組合、D 鍵的用法）、拖曳與重新開啟分頁的位置、Windows 組建對應的深色標題列屬性、主題配色的對比（文字、重點色、按鈕上的字）、哪些檔案的圖示是各自的與圖示快取的鍵（不同捷徑不會共用）、刪除或移動資料夾後分頁該顯示哪裡、自然排序、檔案類型分類與篩選統計、動畫補間與列動畫狀態、打字跳轉、.ico 轉資源檔、拖放目標檢查、分頁與雙欄規則、單一實例資料格式、檔案作業前的路徑檢查、路徑列的相對路徑、重新解析點標籤判斷（連結與雲端檔案）、刪除後的選取位置、框選碰到的列與選取的合併、方框移動時要重畫的範圍、側欄大標籤的順序與拖曳排序、標籤名稱、最近搜尋的去重與設定檔格式、路徑列的指令判斷（shell: 位置、通訊協定、要執行的檔案、指令列拆法）、背景開分頁時選取不變、預覽快取的淘汰規則、自然排序與舊版結果完全相同、「本機」頁（卡片隨視窗寬度排列、卡片之間點不到東西、方向鍵移動、剩餘空間的描述）、資料夾大小（略過連結與雲端還沒下載的資料夾、整個或一部分讀不到、每進一個資料夾前都能取消、只算實際在算的時間與項目上限、什麼時候重算、檔案作業影響到哪些資料夾、改名後跟著改、畫面上看得到的列由上往下排、捲走的不算、讓給別的再回來、停下計算等它放開資料夾）、收合側欄與狀態列檢視按鈕的設定值、反鋸齒圓角與分頁外形（圓的面積、左右上下對稱、角落和整塊大小無關、框線與直邊、預乘顏色）、圖示字（哪些字串算圖示、子像素換透明度、淺色的判斷）；設定檔解析另以隨機輸入測試，不會因格式錯誤而閃退。
- 取代元件（picker-dll）52 個測試通過：哪些 IFileDialogCustomize 方法會讓它改用 Windows 的視窗、COM 結構與函式表的大小（IFileOpenDialog 29 格、IFileDialogCustomize 30 格、STARTUPINFOW、MSG）、HRESULT 與登錄根機碼的值，以及它引入的路徑與選擇器格式測試。實際載入到其他程式、與瀏覽器等的互動都要在 Windows 上才能確認。
- 46 個 Windows 端測試（`cargo test --bin FeatherFiles`；右鍵與下拉選單的位置、鍵盤與圖示換算、無障礙介面 `IAccessible`、WIC 編碼器、Restart Manager 結構的函式表與版面，以 CNG 驗證簽章測試向量、殼層視窗清單物件的介面與參考計數這兩個只在 Windows 上執行）：殼層視窗清單（`IShellWindows`）、`IWebBrowserApp`、`IShellView` 函式表的大小與方法位置，PIDL 大小、記錄裡的 GUID 名稱，Windows 內建的 CNG 接受和 PowerShell／.NET 相同格式的簽章與公鑰、竄改內容／簽章／公鑰都驗證不過、更新說明的截斷、變更通知的旗標處理、詳細資料各欄的寬度（名稱欄優先保留）、麵包屑子資料夾選單的鍵盤移動與捲動、設定視窗在小螢幕上的縮放與「還原預設值」按鈕寫明範圍、說明的「新功能」頁的位置，以及 Win32 結構的版面（含變更通知註冊用的 `SHChangeNotifyEntry`）——40 個結構與數位簽章檢查用的 `WINTRUST_DATA`、`GUITHREADINFO`（含清單與樹狀圖自繪用的 `NMLVCUSTOMDRAW`、`NMTVCUSTOMDRAW`）的大小與 x64 Windows SDK 相符，GUID 版面正確。
- 介面、拖放、預覽、預設檔案總管、Win+E 攔截、在資料夾中顯示與開啟檔案視窗的實際行為以手動測試確認（開啟檔案視窗見上方的測試清單）。

若程式發生未預期的錯誤，會跳出訊息，並把詳細內容寫入 `%LOCALAPPDATA%\Stillfeather\rust-crash.log`，方便回報修正。程式若被系統直接結束而沒有任何訊息（存取違規、堆疊用盡、堆積損壞等），請看記錄資料夾（開發版是 `app\` 資料夾裡 exe 旁邊；用安裝程式裝的是 `%LOCALAPPDATA%\Stillfeather\logs`）：`trace.log` 逐步記下操作經過（最後一行就是出事的位置）、`crash.log` 記下例外代碼與位置、`stderr.log` 收集執行環境的錯誤訊息；每次啟動會重新開始記錄。效能與資源占用可用 `perf.ps1` 量測（見「效能量測」）。

## 效能量測

```powershell
.\perf.ps1            # 先建置，再量測；結果寫到 app\perf-report.txt（也可以直接雙擊 perf.cmd）
.\perf.ps1 -NoBuild   # 直接用現有的 app\FeatherFiles.exe
cargo run --release --example perf_core   # 只量核心邏輯（任何平台）
```

`perf.ps1` 量三部分，量測期間會開一個 Stillfeather 視窗並自動操作約 1 分鐘（請不要動它），只讀取、不修改任何檔案：

1. **核心邏輯**（`examples/perf_core.rs`）：一千到十萬個項目的排序、類型篩選與統計、一百萬個檔名的搜尋比對、打字跳轉、1 MiB 文字的解碼與語法上色、設定檔與資料夾檢視記錄、圖示縮放、預覽快取。
2. **Windows 程式路徑**（`FeatherFiles.exe --perf`，不開視窗）：常見資料夾與 System32、WinSxS 的列舉（第一次與再讀一次）、側欄展開、使用者資料夾與 Windows 資料夾的檔名搜尋、清單圖示、快速預覽（產生的 1 MiB 程式碼與 1920×1080 圖片，以及在你的資料夾找到的一個影片、圖片、PDF；第一次／Windows 已有縮圖／Stillfeather 快取命中）。
3. **實際開啟 Stillfeather**：啟動到主視窗出現、到第一個資料夾顯示；閒置 CPU（30 秒；Windows 以 15.6 ms 為單位記錄 CPU 時間，容許一個單位）；開 System32 與 WinSxS；重複重新讀取 20 次前後的 GDI／USER 物件、核心物件代號與私用記憶體（檢查資源洩漏）；記憶體；關閉所需時間。

Stillfeather 會把啟動時間、每次資料夾讀取與搜尋的耗時寫進 `app\trace.log`（以「效能：」開頭的行），`perf.ps1` 讀這些行計時。

排序在 Linux 量測機（2.1 GHz、2 核心）上的改善：自然排序每次比較 212 → 27 ns（不再配置記憶體）；一萬個項目依名稱排序 44 → 10 ms、依類型 38 → 10 ms；十萬個項目依名稱 572 → 115 ms、依類型 483 → 163 ms。

## 專案結構

```text
Cargo.toml          無任何依賴
build.rs            把圖示、版本資訊與資訊清單嵌入 exe
assets/             程式圖示（.ico、1024 像素原圖與 SVG 原稿）；update-signing-key.txt 是更新簽章的公鑰
src/
  lib.rs            平台無關核心（任何平台都可執行 cargo test --lib）
    json.rs         設定檔用的小型 JSON 解析／輸出
    lru.rs          依位元組預算淘汰的小型快取（快速預覽重用最近的結果）
    marquee.rs      框選的計算：方框碰到哪些列、和原本的選取怎麼合併、自動捲動的速度、方框移動時要重畫的範圍
    recent.rs       最近搜尋：記下、去重、最多 10 筆，設定檔裡的格式
    runline.rs      路徑列按 Enter 時怎麼處理：shell: 位置、通訊協定、要直接執行的檔案、指令列的拆法
    sidebar.rs      側欄的大標籤（常用位置、自訂標籤、磁碟）：順序的補齊、拖曳排序、標籤名稱的檢查；預設釘選、在側欄拖曳釘選的位置
    smooth.rs       反鋸齒圓角與分頁外形的覆蓋率、合成預乘 alpha 的像素、圖示字的透明度
    namematch.rs    搜尋用的檔名比對（UTF-16、不分大小寫、不配置記憶體；`*`、`?` 萬用字元與多個詞都要符合）
    searchquery.rs  搜尋條件：搜尋框文字解析成 Query（詞、排除、副檔名、大小、日期、只要資料夾或檔案），搜尋執行緒用的 Filter，篩選籤的日期與大小，相關性分數
    settings.rs     設定模型與驗證規則（與 C# 版相同）
    paths.rs        Windows 路徑字串處理
    dropext.rs      右鍵拖曳選單要查的登錄類別、處理常式的 CLSID
    entry.rs        清單項目、顯示名稱與類型
    category.rs     篩選籤的檔案類型分類與統計
    archiveicon.rs  自己畫的壓縮檔圖示，以及什麼時候用它取代系統圖示
    crashguard.rs   連續啟動失敗的判斷（啟動記號的檔名、一分鐘內三次）
    base64.rs       Base64 編碼與解碼（PowerShell 參數、更新簽章與公鑰）
    anim.rs         動畫補間、緩動曲線、清單列的選取與懸停動畫狀態
    typeahead.rs    清單與側欄的打字跳轉
    undo.rs         復原紀錄（含「移到新資料夾」、剛新增的項目與緊接著的改名）、批次改名能改回哪些、資源回收筒 $I 紀錄檔解析
    notes.rs        備註：格式（notes.json）、跟著改名／搬移／複製／刪除／還原的規則
    status.rs       狀態與到期日：格式（status.json）、顯示文字、篩選、檔案識別碼的記錄、匯出匯入
    pathmap.rs      「路徑 → 資料」：備註和狀態共用的跟著改名、搬移、刪除、還原
    menufilter.rs   精簡右鍵選單：項目的代號、預設與使用者的選擇、看過的項目
    transfer.rs     設定匯出檔的格式與路徑代號
    scrollbar.rs    細線捲軸：尺寸與顏色比例、長度與位置的換算、淡入淡出的狀態
    quicklook.rs    快速預覽：檔案分類、文字解碼、語法上色
    update.rs       更新提醒：版本比較、update.json 解析與檢查、簽章與公鑰的格式、檢查間隔、SHA-256
    office.rs       快速預覽的 Office 文件：讀出 Word／PowerPoint／Excel／OpenDocument 的段落、標題、清單、投影片與表格
    inflate.rs      DEFLATE 解壓（ZIP 用；有輸出上限，可只解壓開頭）
    zip.rs          ZIP 讀取（中央目錄、stored／deflate 項目）
    xml.rs          容錯的 XML 讀取器（Office 文件用；不合法的輸入不會閃退）
    view.rs         檢視模式（八種）與大圖示的縮放、置中
    winres.rs       產生 Windows 資源檔（.res）：圖示、版本資訊、資訊清單，供 build.rs 嵌入 exe；圖示面積平均縮小
    install.rs      安裝／解除安裝與預設檔案總管的純邏輯：登錄值、備份還原清單、安裝位置檢查、安裝程式參數
    wordmark.rs     側欄的沾水筆草書字樣：筆畫資料與反鋸齒掃描線填色
    sorting.rs      自然排序、資料夾與檔案分開排
    terminal.rs     「在這裡開啟 PowerShell 視窗」：選哪一個 PowerShell、參數與單引號跳脫
    workspace.rs    左右分頁與雙欄的狀態模型
    plan.rs         複製／移動／刪除前的路徑檢查
    ipc.rs          單一實例的開啟要求格式
    picker.rs       選擇器：取代元件與 Stillfeather 之間的請求／結果格式、檔案類型篩選（萬用字元）、檔名欄解析、每個程式上次用的資料夾（picker-dll 也引入）
    watch.rs        自動重新整理：重新讀取的排程與節流、變更通知對顯示中資料夾的影響（改名、搬移、資源回收筒）、清單是否相同、側欄子資料夾的增減
    whatsnew.rs     更新後第一次開啟要不要提示新功能（設定檔記著的上一版）、各版的新功能（RELEASES）、跳出的視窗列哪幾版、內文
    feedback.rs     設定 › 意見回報：寄到哪裡（FormSubmit）、內容整理、送出的 JSON、看回應
    wine.rs         攔截 Win+E：按鍵判斷（開一次、長按與放開吃掉、組合鍵放行）、選擇值、登入啟動命令；「檔案使用中」對話方塊的標題
    folderviews.rs  每個資料夾的檢視與排序記錄（folder-views.json）
    foldersize.rs   資料夾大小：可以暫停續算的走訪（上限、雲端與讀不到的資料夾）、欄位與狀態列的字、什麼時候重算、
                    結果快取（改名後搬移）、背景佇列的順序與取消
    placement.rs    主視窗上次的大小、位置與最大化（window.json），還在不在螢幕上
    recentdirs.rs   最近去過的資料夾（recent-folders.json）、快速前往的挑選順序、路徑補完與 `~`
    recyclebin.rs   資源回收筒清單的記號（原始資料夾與紀錄編號）
    thumbs.rs       清單縮圖：哪些檔案取縮圖、相片資料夾的判斷、工作程序的傳輸格式、像素整理（預乘）、快取、置中
    fileicons.rs    哪些檔案的圖示是各自的（捷徑、程式、圖示檔）、哪些要加捷徑箭頭、圖示快取的鍵；圖示標記的快取
    gif.rs          GIF 動畫解碼：一次一格、合成目前畫面
    grouping.rs     詳細資料檢視的分組：分段、標題、清單列（純邏輯）
    keymap.rs       快速鍵表（按鍵、修飾鍵、範圍、命令）、查表、說明的快速鍵一覽、命令代號與按法的解析、自訂快速鍵（Keymap::with_overrides）
    themes.rs       預先調好的主題（每一組有淺色與深色的底色、卡片、側欄、文字、重點色）、WCAG 對比
    winver.rs       依 Windows 組建編號決定用哪些系統功能（深色標題列的屬性編號、要不要自己觸發標題列重畫）
    session.rs      還原上次的分頁：session.json（與獨立視窗的 session-window-*.json）的格式與整理
    colorpick.rs    選色視窗：HSV 與 RGB 的換算、色碼的解析、最近用過的顏色
    calendar.rs     日曆的計算：一個月的格子、換天換月、下週一、範圍兩端、各語言的標題
    brand.rs        側欄的自訂圖示：檔案格式（sidebar-logo.bin）、透明度的整理、在側欄上的大小
    iconart.rs      自訂圖示的內建圖形：形狀、顏色、畫成圖片
    customicons.rs  自訂的位置圖示：種類的代號、檔案檢查、匯出匯入
    background.rs   背景圖：設定值、裁切與對齊、模糊、放大
    media.rs        屬性欄（拍攝日期、尺寸、長度）：哪些檔案要讀、顯示格式、工作程序的傳輸格式
    batchrename.rs  批次重新命名：尋找取代、編號、檢查新名稱、互換名稱時經過暫時名稱的順序
    foldername.rs   從一串檔名算出共同名稱（「移到新資料夾」、「用裡面的檔名命名」），「裡面的檔案」欄放不下時怎麼縮短
    format.rs       大小、數字與日期格式、磁碟剩餘空間（「剩 45 GB」、不到一成算空間不足）
    pastefile.rs    剪貼簿貼成檔案：文字是不是一個網址、.url 與 .txt 的內容、檔名（截圖的時間、主機名稱、重複時加編號）、DIB 轉成像素
  main.rs           程式入口
  win/              Windows 介面層
    sys.rs          手寫 Win32 FFI 宣告（raw-dylib）與結構版面測試；沒用到的宣告會有 dead_code 警告（只有安裝程式用到的放 setup/ffi.rs）
    app.rs          主視窗本體：App 的欄位、建立控制項與套用主題、路徑輸入框、工具列狀態同步、命令與說明
    app/            主視窗依功能拆開的部分（app 的子模組，多半是 `impl App`；看得到 app.rs 的私有欄位）
      startup.rs    啟動：建立主視窗、還原位置與分頁、訊息迴圈、顯示之後的登錄維護與清理舊版
      persist.rs    設定、視窗位置、工作階段與資料夾檢視的讀寫（先寫暫存檔再換上；多個視窗合併修改）
      layout.rs     版面：上方各列的高度、控制項位置（relayout）、工具列收合、拖曳分隔線
      paint.rs      主視窗的繪製與換內容時淡入的範圍
      footer.rs     狀態列文字（項數、選取、資料夾大小）與磁碟剩餘空間的讀取、定時更新
      welcome.rs    第一次啟動的歡迎畫面、更新後的更新內容視窗
      crumbcmd.rs   麵包屑的子資料夾選單、右鍵選單、複製路徑
      tab.rs        分頁的狀態（Tab）：顯示中的項目、篩選條件、排序與相關性分數、導覽歷史、背景工作的世代
      projects.rs   側欄的「專案」頁：列出標了狀態的項目、背景讀日期與大小
      recycle.rs    側欄的資源回收筒：列出、右鍵選單、還原
      suggest.rs    路徑列的建議清單：快速前往（Ctrl+P）與路徑補完、記下去過的資料夾
      nav.rs        導覽：背景讀取資料夾、讀好後換上清單、上一頁／下一頁／上一層、重新整理
      search.rs     搜尋：搜尋框的展開收合、開始搜尋、分批結果與相關性、篩選籤的條件與選單、自訂範圍、搜尋語法；「最近使用的檔案」也用搜尋結果的清單顯示
      tabmgr.rs     分頁與雙欄：新增、關閉、重新開啟、切換、調整順序、拖放分頁、單欄／雙欄、外部開啟要求、還原上次的分頁
      fileactions.rs  檔案操作：新增資料夾、移到新資料夾、剪貼簿（含圖片與文字貼成檔案）、刪除、檔案正在使用中的對話方塊、背景執行與完成後的更新、開啟、內容、複製路徑、PowerShell、常用位置
      config.rs     設定與系統變更：設定視窗、套用設定、隱藏的項目、語言、預設檔案總管、DPI 與深淺色、殼層命令後的重新整理
      keys.rs       鍵盤：按鍵處理（查 keymap 的表）、打字跳到項目、訊息迴圈的前置處理（pretranslate）
      winproc.rs    主視窗的視窗程序
      mediacols.rs  屬性欄：哪些分頁顯示、補上背景讀到的屬性、依屬性欄排序時重新排序
      sizecol.rs    詳細資料檢視的資料夾大小：看畫面上的列決定要算哪些、欄位的字、合併重畫、改名與檔案作業前先停
      notes.rs      備註與狀態：讀寫 notes.json、status.json、右鍵「新增備註」、跟著檔案作業、拖放與復原走、背景找回搬走的項目
      status.rs     右鍵「狀態」子選單與「到期日…」
      inspect.rs    預覽窗格：開關，以及跟著作用中那一欄的選取決定顯示什麼
    pane.rs         虛擬化檔案清單與檢視模式切換
    marquee.rs      空白處與框選（詳細資料檢視裡項目本身的範圍、各種檢視從空白處拖曳）
    viewmenu.rs     「排序」「檢視」下拉選單
    menuitems.rs    精簡右鍵選單設定裡要列的其他程式項目：記下看過的、用範例檔案再問一次
    checklist.rs    設定視窗裡可以捲動的勾選清單
    iconpalette.rs  「選圖示…」視窗：挑內建圖示的圖形與顏色，或改選自己的圖片
    netplaces.rs    「本機」頁的網路位置：讀檔案總管「新增網路位置」加的捷徑
    iconpick.rs     設定的「選擇圖示…」視窗：每種位置選圖片、還原
    customicons.rs  自訂的位置圖示：讀寫檔案、草稿、縮放與快取
    backup.rs       匯出、匯入設定（檔案讀寫與確認）
    quickaccess.rs  讀檔案總管釘選的資料夾
    suggest.rs      路徑列下面的建議清單視窗（不搶焦點）
    recyclebin.rs   讀各磁碟 $Recycle.Bin 裡目前使用者的 $I 紀錄
    popup.rs        自己畫的選單視窗：下拉選單與右鍵選單共用（下拉的展開動畫、滑鼠、鍵盤、子選單、捲動、位置）
    menu.rs         下拉選單與簡單的右鍵選單：把項目交給 popup.rs
    tree.rs         樹狀側欄（自繪膠囊選取）、常用位置與「最近使用的檔案」、磁碟的用量條
    tabs.rs         自繪分頁列（Chrome 樣式：選取的分頁和清單卡片連成一片）、拖曳調整順序
    anim.rs         動畫時鐘、逐格重畫、視窗淡入淡出、交叉淡化覆蓋層
    dialog.rs       App 風格的對話方塊（取代 MessageBox），可以帶日期、文字欄位與勾選方塊；按鈕放不下時加寬或換列
    datepick.rs     自己畫的日曆（單一日期或起訖範圍），取代 Windows 的日期挑選器
    help.rs         說明頁：獨立的視窗（不是強制回應），左邊分類、右邊可捲動的內容；快速鍵一覽從快速鍵表產生
    modal.rs        自繪對話方塊（設定、批次重新命名、選色）與說明頁共用：螢幕工作區、版面縮放比例、建立置中的視窗、強制回應的訊息迴圈
    shellmenu.rs    右鍵選單：Stillfeather 的命令（附圖示）與 Windows 項目（已安裝程式）合併，讀出每一項交給 popup.rs
    shellworker.rs  背景執行緒：向各程式要右鍵選單的項目、展開子選單、執行命令
    menusite.rs     資料夾空白處右鍵選單的站台（IServiceProvider／INewMenuClient／IShellView）：「新增 ▸」建好項目後選取並改名
    scrollbar.rs    清單、側欄、「本機」頁的細線捲軸：裁掉 Windows 的捲軸、畫在卡片邊緣、滑鼠拖曳
    startlist.rs    設定 › 起始畫面的資料夾清單（圖示、名稱、位置、「⋮」選單）
    dragdrop.rs     拖放（拖出清單項目、清單／側欄／路徑列／分頁的拖放目標、釘選）
    dropmenu.rs     右鍵拖曳的選單：複製／移動／捷徑，加上各程式的拖放處理常式（7-Zip 等的解壓縮）
    chips.rs        篩選籤、「日期」「大小」下拉按鈕
    crumbs.rs       麵包屑路徑列
    crumbmenu.rs    麵包屑箭頭的子資料夾選單（背景讀取、不搶焦點、鍵盤操作）
    controls.rs     自繪圓形／膠囊按鈕、勾選方塊與分段選項
    tooltip.rs      照主題自己畫的提示框（工具列按鈕、路徑列、清單的名稱與位置）
    fs.rs           列舉、多執行緒檔名搜尋（目前資料夾或整台電腦）、磁碟與剩餘空間、資料夾大小的列舉、已知資料夾
    foldersize.rs   資料夾大小的背景執行緒（最多兩個、背景模式、閒置一分鐘結束）與狀態列選取的計算
    recent.rs       「最近使用的檔案」：讀 Windows 的最近清單（FOLDERID_Recent 裡的捷徑），解析出還在的本機檔案
    locks.rs        檔案正在使用中：找出真的擋住刪除的檔案（資料夾掃描裡面，有上限），用 Restart Manager（rstrtmgr.dll）查是哪些程式、請它們結束、找程式的主視窗
    wic.rs          用 WIC 把像素編碼成 PNG（剪貼簿的點陣圖貼成檔案）、存 JPEG 與只解碼需要的部分（背景圖）
    caption.rs      自己畫的標題列（開著背景圖時）
    background.rs   背景圖：讀取、鋪在主視窗後面、子視窗半透明、設定視窗的預覽
    slider.rs       設定視窗的拉桿（內建的拉桿，外觀自己畫）
    filekey.rs      檔案識別碼（NTFS、ReFS）：別的程式改名、搬走時找回有狀態的項目
    watch.rs        自動重新整理：向殼層註冊顯示中資料夾的變更通知、背景重新讀取、等使用者忙完再更新
    wine.rs         背景程序（--win-e）：攔截 Win+E（低階鍵盤攔截、遮罩鍵、開啟 Stillfeather）與看檔案總管的「檔案使用中」；主程式啟動／停止它、請它重新看選項
    inuse.rs        「檔案正在使用中」的對話方塊（Stillfeather 自己的操作與桌面共用）；--in-use 補充說明的程序；背景程序的 WinEvent 偵測
    msaa.rs         無障礙介面（MSAA）：讀出別的程式的對話方塊裡的文字與按鈕、按下按鈕（檔案總管的「檔案使用中」用）
    picker.rs       選擇器模式（--pick）：精簡的介面、檔名欄與類型、選定後寫結果；設定裡的開啟／關閉與取代元件的更新
    fileops.rs      Shell 檔案作業、重新命名、新增資料夾、復原移動與刪除
    undo.rs         Ctrl+Z：記錄操作、檢查現況後復原
    clipboard.rs    檔案與文字剪貼簿；沒有檔案時可以貼成檔案的圖片（PNG、CF_DIB／CF_DIBV5）與文字
    crashlog.rs     當機診斷：步驟記錄、未處理例外、標準錯誤導到記錄檔（開發版在 exe 旁，安裝版在 %LOCALAPPDATA%\Stillfeather\logs）；效能記錄
    rescue.rs       連續啟動失敗時改回 Windows 檔案總管；舊版資料夾（FeatherFiles）的搬移
    perf.rs         --perf：在這台電腦上量測資料夾列舉、搜尋、圖示與快速預覽
    preview.rs      快速預覽視窗（懸停、按住預覽鍵、右鍵選單）與 --preview-worker 子程序
    inspector.rs    右側的預覽窗格（子視窗；載入與繪製和快速預覽共用）
    thumbs.rs       清單縮圖：--thumb-worker 子程序、背景佇列與當掉隔離、在清單上畫縮圖；工作子程序的啟動與結束（屬性欄也用）
    media.rs        屬性欄：--media-worker 子程序（Windows 屬性系統）、背景佇列與快取；搜尋 taken: 也用它
    batchrename.rs  批次重新命名的對話方塊（尋找取代、編號、即時對照）
    foldernames.rs  「用裡面的檔名命名」：背景讀名稱、一個資料夾要填的名稱、多個資料夾的對照表視窗
    tabledialog.rs  上面兩個對照表視窗共用的字型、控制項、清單與繪製
    colorpick.rs    選色視窗（色盤、色相條、色碼與 RGB／HSV、主題的顏色與最近用過的顏色）
    fileicons.rs    捷徑、程式等每個檔案各自的圖示：背景佇列、SHGetFileInfo（含捷徑箭頭）、加進影像清單後重畫；覆蓋圖示與加密標記的查詢
    settings_dialog.rs  設定視窗（左側分類導覽、右側內容；點選就在主視窗預覽）
    update.rs       更新提醒：背景檢查、update.json 的簽章驗證（CNG）、提醒對話方塊、WinHTTP 下載、核對與數位簽章、啟動安裝程式更新
    instance.rs     單一實例（具名互斥鎖 + WM_COPYDATA）
    shellreg.rs     登錄（HKCU）讀寫、設為／取消預設檔案總管；安裝程式也共用
    shellwin.rs     「在資料夾中顯示」：主視窗登記到殼層視窗清單（IShellWindows），提供 IWebBrowserApp／IShellView 選取檔案；記錄寫進 shell-windows.log
    theme.rs        配色、字型、圓角卡片繪製、深色模式
    smooth.rs       反鋸齒圓角與分頁外形的繪製（直邊 FillRect、圓角 AlphaBlend）、去掉彩色邊的圖示字
    icons.rs        系統圖示快取（小圖示與大圖示兩份索引一致的清單）、壓縮檔改用自己的圖示、程式圖示載入
  setup/            安裝程式 StillfeatherSetup.exe（--features setup；安裝後也複製成 Uninstall.exe）
    main.rs         進入點、參數、從安裝資料夾啟動解除安裝時換成暫存資料夾的那一份
    ui.rs           安裝／解除安裝畫面（自繪，跟隨淺色／深色模式）
    ops.rs          寫入檔案、捷徑、「已安裝的應用程式」、關閉執行中的 Stillfeather、以系統管理員身分重新執行
    ffi.rs          安裝程式另外需要的 Win32／COM 宣告
    setup.manifest  安裝程式的資訊清單
picker-dll/         StillfeatherPicker.dll：取代其他程式的「開啟檔案」視窗（獨立的 cdylib，panic = "unwind"，無任何依賴）
  src/lib.rs        COM 類別工廠、IFileOpenDialog 與 IFileDialogCustomize（轉交給 Windows 原本的物件）、啟動選擇器並等待
build.ps1           建置並輸出到 app\（含 StillfeatherPicker.dll）；-Setup 另外產生 dist\StillfeatherSetup.exe、update.json（與簽章）、RestoreExplorer.cmd
tools/
  New-UpdateSigningKey.ps1  產生更新簽章的金鑰（只需要一次）：私鑰寫到專案以外的位置，公鑰寫進 assets\update-signing-key.txt
  Sign-Update.ps1   用私鑰簽 dist\update.json，產生 update.json.sig，並用建置好的 exe 驗證
  DiagnoseShowInFolder.ps1  DiagnoseShowInFolder.cmd 執行的診斷（殼層視窗清單、FindWindowSW、SHOpenFolderAndSelectItems）
RestoreExplorer.cmd 救援：不需要 Stillfeather 還在，把開啟資料夾、Win+E 與開啟檔案視窗改回 Windows 的（見「救援」）
.github/workflows/build.yml  GitHub Actions：在 Windows 上測試並建置安裝程式
LICENSE             GPL-3.0
CHANGELOG.md        各版本的變更
BuildSetup.cmd      雙擊產生安裝程式
DiagnoseWinE.cmd    設為預設檔案總管後 Win+E 仍開 Windows 檔案總管時，在那台電腦上雙擊：把相關設定寫到桌面的 Stillfeather-WinE.txt（只讀取，可選擇重新啟動檔案總管再測）
DiagnoseShowInFolder.cmd  「在資料夾中顯示」沒有選取檔案時，先在 Stillfeather 開著「下載」再雙擊：測試 Windows 找不找得到 Stillfeather，結果寫到桌面的 Stillfeather-ShowInFolder.txt（只讀取；最後會實際顯示「下載」裡最新的檔案）
perf.ps1            效能量測（見「效能量測」），結果寫到 app\perf-report.txt
examples/perf_core.rs  核心邏輯的效能量測
testdata/           單元測試用的檔案；make_deflate.py、make_zip.py、make_office.py 重新產生（需要 Python 3）
test.ps1            執行測試
Launch.cmd          以此資料夾為起始位置啟動
```

## 技術備註

- **Common Controls v6**：沒有資源編譯器可嵌入 manifest，因此在執行期以 activation context 啟用 v6。manifest 檔寫在 `%LOCALAPPDATA%\Stillfeather\Stillfeather.comctl6.manifest`；失敗時退回 shell32 內建的 manifest。comctl32 的函式也在啟用之後才以 `GetProcAddress` 載入，確保拿到的是 v6。
- **深色模式**：使用 Windows 10 1809 起的 uxtheme 未公開序數（#133、#135、#136）；更舊的版本不呼叫（`winver::has_dark_mode_api`）。#135 在 1809 是 `AllowDarkModeForApp(BOOL)`，1903 起才是 `SetPreferredAppMode(int)`，要傳的值不同（`winver::app_mode_value`）；找不到時自動略過，不影響其他功能。
- **Windows 10**：和 Windows 11 是同一個執行檔、同一個安裝程式，差異在執行時判斷。匯入的系統函式最高要求 1703（`SetProcessDpiAwarenessContext`），深色模式要 1809 以後。沒有 Segoe Fluent Icons 時用 Segoe MDL2 Assets（`theme::glyph` 的字形兩套都有），DWM 不接受圓角外框時浮動選單自己畫細框。
- **C 執行庫**：`build.ps1` 以 `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS` 讓 MSVC 建置把 vcruntime 併進執行檔（UCRT 仍用系統的 `ucrtbase.dll`），使用者不必另外安裝 Visual C++ 可轉散發套件。直接執行 `cargo build`（或另外設了 `RUSTFLAGS`）不會套用。
- **深色標題列**（`theme::apply_title_bar`）：`DWMWA_USE_IMMERSIVE_DARK_MODE` 的編號依組建不同（`RtlGetVersion`，`feather_core::winver`）：18985 以後是 20，Windows 10 1809～1909（17763～18984）是 19，更舊的沒有。已經顯示的視窗換深淺色時以 `SWP_FRAMECHANGED` 要求重畫框線；Windows 10 的標題列還要等啟用狀態改變才換色，所以再送一次相反、再送回原本的 `WM_NCACTIVATE`。開著的對話方塊（例如跟著 Windows 換深淺色時開著的設定）一起換（`theme::restyle_thread_captions`）。Windows 10 不支援自訂標題列底色（`DWMWA_CAPTION_COLOR` 是 Windows 11 才有），標題列只會是系統的深色或淺色，和視窗內容的顏色不完全一樣。
- **動畫**：沒有動畫框架，以一次性計時器逐格重畫（約每秒 60 格）。繪圖時若還有動畫在進行，就預約下一格；動畫結束就不再預約，閒置時不耗 CPU。內容切換的交叉淡化是先擷取目前畫面（`PrintWindow` 搭配 `PW_RENDERFULLCONTENT`），蓋一層不接收滑鼠的分層視窗，更新底下內容後再讓這層淡出。這層只蓋主視窗：上面開著自己的視窗（設定、選色、對話框、快速預覽）時排在它們下面（`anim::window_above`）——新建的視窗預設排在最上面，設定裡的即時預覽會因此整個閃一下。擷取失敗時直接切換，不播放動畫。
- **平台**：只支援 x64（`raw-dylib` 依 x64 呼叫慣例宣告）。
