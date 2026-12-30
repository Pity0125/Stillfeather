---
name: release
description: 發佈 Stillfeather 新版本：改版號、寫四語發佈說明、測試、commit，push 前確認，最後檢查安裝檔。只在使用者明說要發版時使用。
---

# 發佈 Stillfeather

參數是版本號。三段（`0.3.0`）是大版本，四段（`0.3.0.1`）是 Beta 版。細節以 DEVELOPMENT.md「發佈新版本」為準。

## 1. 準備（Claude）
1. 有沒 commit 的改動先告訴使用者，不要混進來。
2. 版本號：`Cargo.toml`、`Cargo.lock`、`picker-dll/Cargo.toml`、`picker-dll/Cargo.lock`。四段寫成 `0.3.0+1`，不能寫 `-1`。
3. `CHANGELOG.md`：「未發佈」改成 `## 版本（日期）`。
4. `release-notes.txt`、`.en.txt`、`.ja.txt`：第一行是重點加冒號，下面用 `•` 列出。
5. `src/whatsnew.rs` 最前面加一段（中、英、日），只放不看更新紀錄就不會發現的功能。
6. `docs/release-v<版本>.md`：照上一版的格式，見下面。
7. 設定名稱照程式裡的 `tr!`，不要自己翻。
8. 跑 `test.ps1`、`build.ps1 -Yes`，確認 exe 的版本號，再 commit：`v<版本>：<重點>`。

## 2. Push
使用者確認說明內容後才 push `main`，再看 GitHub Actions 有沒有過。

## 3. 安裝檔（使用者自己跑）
請使用者雙擊 `BuildSetup.cmd`。會用到私鑰，Claude 不執行 `BuildSetup.cmd`、`build.ps1 -Setup`、`tools\Sign-Update.ps1`。

跑完由 Claude 檢查 `dist`：
- 四個檔案都是新的：`StillfeatherSetup.exe`、`update.json`、`update.json.sig`、`RestoreExplorer.cmd`
- `update.json` 的版本、下載網址、大小、SHA-256 和安裝程式相符

然後請使用者掃毒（VirusTotal），並實際安裝更新一次。

## 4. GitHub Release（使用者在網頁上建立）
- 標籤：`v<版本>`，不加後面的文字
- 標題：`v<版本> · <英文重點>`，用 `release-notes.en.txt` 第一行，去掉冒號
- 內文：`docs/release-v<版本>.md` 全部
- 附檔：上面四個
- 大版本不勾「Set as a pre-release」；Beta 版一定要勾

發佈後由 Claude 用 GitHub 的公開 API 確認標籤、附檔和 pre-release 都對。

## 發佈說明的格式
開頭 `# Stillfeather v<版本>`，四種語言用 `---` 隔開，順序：繁中、英文、日文、简体中文。
每種語言依序是（沒有內容的段落省略）：

| 繁中 | 英文 | 日文 | 简体中文 |
|---|---|---|---|
| 新增 | New | 新機能 | 新增 |
| 改進 | Improvements | 改善 | 改进 |
| 修正 | Fixes | 修正 | 修复 |
| 下載 | Downloads | ダウンロード | 下载 |

「下載」那段每一版都一樣，從上一版複製。
