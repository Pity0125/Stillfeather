# Stillfeather v0.2.2

## 新增功能
- 更新後第一次開啟時跳出「已更新到 …」視窗，列出這次更新了什麼（跳過好幾版時列出那幾版），依介面語言顯示中文或英文；按「看所有新功能」開說明的「新功能」。
- 設定 › 意見回報：寫下遇到的問題、想要的功能或建議，按「送出」（或 Ctrl+Enter）直接寄給開發者，不用填自己的 email。送出後可以直接關掉設定視窗，會在背景繼續傳送，寄好時狀態列說明；沒寄出的內容下次開啟設定還在。也可以按「到 GitHub 回報」開 GitHub 的回報頁面（寫好的內容會先複製起來）。信裡只有寫的內容，加上 Stillfeather 版本、Windows 版本與介面語言，不附帳號、電腦名稱、檔案或資料夾名稱；透過 FormSubmit 服務轉寄。

## 修正
- 搜尋完沒辦法回到原本的資料夾：清空搜尋框後 × 就不見了，空著按 Enter 只說「請輸入要搜尋的檔案名稱」，清單還留著上一次的結果。現在看搜尋結果（或「最近使用的檔案」）時 × 一直都在，按了就回到原本的資料夾；在搜尋框按 Esc、或清空搜尋框後按 Enter 也一樣。篩選條件會留著，變成資料夾清單的篩選。
- 批次重新命名：有問題、不會改名的項目還佔著原本的名稱，其他項目要改成那個名稱時，預覽卻顯示可以，按下去才失敗。現在預覽就標示「資料夾裡已經有這個名稱」，連帶改不了的也一起標示。
- 搜尋的日期範圍寫反、而且兩端是整個月或整年時（例如 `dm:2026-12..2026-11`、`taken:2024-08..2024-07`）只找到頭尾那幾天，現在會對調成完整的範圍。「自訂日期範圍」的開始日期晚於結束日期時也自動對調。
- 搜尋的大小用逗號當小數點（`size:>1,5mb`）以前被當成 15 MB，現在是 1.5 MB；千分位（`1,024kb`）照常。

## 下載
- StillfeatherSetup.exe：安裝程式（已安裝的 Stillfeather 會自動提醒更新）
- RestoreExplorer.cmd：Stillfeather 打不開時，把資料夾、Win+E 與開啟檔案視窗改回 Windows 的
- update.json、update.json.sig：自動更新用，不需要下載

---

## New features
- The first time you open Stillfeather after an update, an “Updated to …” window lists what changed (covering every version you skipped), in Chinese or English to match the interface; All new features opens What's new in Help.
- Settings › Feedback: describe a problem, a feature you'd like or a suggestion, and press Send (or Ctrl+Enter) to email it straight to the developer, with no email address of your own needed. You can close Settings right after sending; it keeps going in the background and the status line says when it's sent, and anything not yet sent is still there next time you open Settings. Report on GitHub opens GitHub's issue page instead (your text is copied first). The message contains only what you wrote, plus the Stillfeather version, Windows version and interface language, with no account, computer, file or folder names; it's forwarded through the FormSubmit service.

## Fixes
- There was no way back to the folder after a search: clearing the search box removed its ×, pressing Enter with it empty only asked for a file name, and the list kept the old results. Now the × stays while you're looking at search results (or Recent files) and takes you back to the folder, as do Esc in the search box and Enter with it cleared. Filters stay on and apply to the folder list.
- Batch rename: an item that couldn't be renamed still held its old name, so another item being renamed to that name looked fine in the preview and only failed when applied. The preview now marks it with “Another item in the folder already has this name”, along with anything else that can't be renamed as a result.
- Reversed date ranges whose ends were whole months or years (such as `dm:2026-12..2026-11` or `taken:2024-08..2024-07`) only matched a few days at either end; they're now swapped into the full range. Custom date range swaps a start date that's later than the end date too.
- A size with a decimal comma (`size:>1,5mb`) used to mean 15 MB; it now means 1.5 MB, while thousands separators (`1,024kb`) work as before.

## Downloads
- StillfeatherSetup.exe: the installer (installed copies of Stillfeather offer the update automatically)
- RestoreExplorer.cmd: switches folders, Win+E and file dialogs back to Windows if Stillfeather won't open
- update.json, update.json.sig: used by automatic updates, no need to download
