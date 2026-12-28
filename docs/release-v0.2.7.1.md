# Stillfeather v0.2.7.1

## 新增功能
- 新增日文介面（翻譯：giorno3247）

## 改進
- 在檔案清單的空白處點兩下回到上一層（四種檢視和空資料夾都可以）。「設定 › 快速鍵 › 移動與搜尋」的「上一層」旁邊多一個勾選框「雙擊空白處返回」，預設勾選。
- 「上一層」的預設快速鍵不再包含「雙擊空白鍵」，保留 Alt+↑；自己改過快速鍵的照舊。
- 滑鼠停在按鈕、路徑列和被截斷名稱上的提示框，改成跟著主題的樣式。
- 啟動和切回視窗時比較省資源：沒有接手機或相機時不再向 Windows 列舉裝置（插著隨身碟也一樣），少載入十幾個系統元件；圖示上的標記平常只用一條背景執行緒查。功能不變。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- A Japanese interface (translated by giorno3247).

## Improvements
- Double-click empty space in the file list to go up a level (in all four views and in empty folders). In Settings › Shortcuts › Navigation, Up one level has a new “Double-click empty space” checkbox next to it, ticked by default.
- Space ×2 is no longer one of Up one level's default shortcuts; Alt+↑ stays, and shortcuts you've changed yourself stay as they are.
- Tooltips on buttons, the path bar and cut-off names now follow your theme.
- Starting up and switching back to the window use fewer resources: without a phone or camera connected, Stillfeather no longer asks Windows to list devices (even with a USB drive plugged in), so a dozen or so fewer system components are loaded, and icon overlays are normally looked up on a single background thread. Nothing else changes.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
