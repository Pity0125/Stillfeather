<p align="center"><img src="docs/banner-en.png" width="100%" alt="Stillfeather: silently, keeping files organized. A free, open-source Windows 11 file manager"></p>

<p align="center">
  <a href="https://github.com/Pity0125/Stillfeather/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20x64-b5553a?style=for-the-badge" alt="Download for Windows"></a>
</p>
<p align="center">Windows 11 · GPL-3.0 · <b>English</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">The small things File Explorer can't do, in a quiet, good-looking and very light window.<br>It takes over <b>Win+E</b> and double-clicked folders as soon as it's installed. To go back, untick one box.</p>

![Stillfeather's main window, light on the left half and dark on the right: proposal documents in the left pane and photo thumbnails in the right pane](docs/main-window-en.png)

<table align="center">
  <tr>
    <td align="center"><b>0.13 s</b><br><sub>to open the window</sub></td>
    <td align="center"><b>0.06 s</b><br><sub>to open 32,000 items</sub></td>
    <td align="center"><b>0 %</b><br><sub>CPU when idle</sub></td>
    <td align="center"><b>26 MB</b><br><sub>memory at launch</sub></td>
    <td align="center"><b>3.1 MB</b><br><sub>main program</sub></td>
  </tr>
</table>
<p align="center"><sub>All measured on a real PC. Conditions and full numbers under <a href="#performance">Performance</a></sub></p>

<a name="toc"></a>

## Contents

<table>
  <tr><td align="center">01</td><td><a href="#takeover"><b>Take over File Explorer</b></a></td><td>Win+E, folders and upload dialogs open here</td></tr>
  <tr><td align="center">02</td><td><a href="#in-use"><b>See who has your file open</b></a></td><td>Named at a glance, closed with a tick</td></tr>
  <tr><td align="center">03</td><td><a href="#dual-pane"><b>Two panes</b></a></td><td>Two folders, one window</td></tr>
  <tr><td align="center">04</td><td><a href="#preview"><b>Look without opening</b></a></td><td>Even Office files, without Office</td></tr>
  <tr><td align="center">05</td><td><a href="#rename"><b>Batch rename</b></a></td><td>Find, replace, number, and check before you commit</td></tr>
  <tr><td align="center">06</td><td><a href="#jump"><b>Type and you're there</b></a></td><td>Filter as you type, jump with Ctrl+P</td></tr>
  <tr><td align="center">07</td><td><a href="#paste"><b>Paste the clipboard as a file</b></a></td><td>Pictures, text and links, with Ctrl+V</td></tr>
  <tr><td align="center">08</td><td><a href="#more"><b>Small time-savers</b></a></td><td>Folder sizes, the full right-click menu, filter chips…</td></tr>
  <tr><td align="center">09</td><td><a href="#personalize"><b>Make it yours</b></a></td><td>Your logo, colors, sizes and shortcuts</td></tr>
  <tr><td align="center">10</td><td><a href="#performance"><b>Performance</b></a></td><td>How fast, how light</td></tr>
</table>

<p align="center"><a href="#install">Install</a> · <a href="#shortcuts">Shortcuts</a> · <a href="#update">Updates &amp; uninstall</a> · <a href="#privacy">Privacy &amp; feedback</a> · <a href="#build">Building &amp; license</a></p>

<a name="takeover"></a>

## 01　Take over File Explorer

**Set as default file manager** is ticked by default in the installer. While it's on:

- **Win+E** opens Stillfeather
- Double-clicking a folder or drive on the desktop, or in other programs, opens it here too
- "Show in folder" in your browser and "Open containing folder" in other programs open it with the file selected
- If it's already open, you get a new tab (or the tab that already shows that folder), not a pile of windows

![Pressing Win+E opens Stillfeather; double-clicking a folder on the desktop opens it as a tab in the same window](docs/win-e-en.gif)

To go back to File Explorer, untick it in Settings and it takes effect right away; uninstalling restores it too. If you later switch to another file manager, Stillfeather won't take over again.

Tick **Use Stillfeather for other programs' Open and Save dialogs** as well (off by default) and uploading files on the web, **Open** and **Save As** use a compact Stillfeather window, with previews, drag and drop and the right-click menu.

<p align="center"><img src="docs/takeover-en.png" width="80%" alt="The Windows integration page in Settings: set as default file manager, intercept Win+E, and use Stillfeather for other programs' file dialogs"></p>

<details>
<summary><b>Integration details and safety nets</b></summary>

- These settings only affect the current user, and you can turn any of them off in Stillfeather's Settings (F12).
- Windows 11 updates rolling out since October 2026 make Win+E open File Explorer directly (double-clicking folders isn't affected). So there's also **Intercept Win+E and open Stillfeather** (on by default): a small windowless background helper catches Win+E. It only checks whether E is pressed together with the Windows key and never records or sends any keystrokes. When a window running as administrator is in front, Win+E still opens File Explorer. Some antivirus software may treat the interception as suspicious; untick it if you'd rather not.
- Open and Save dialogs: programs running as administrator, 32-bit programs, and dialogs with their own extra options (an encoding drop-down, say) get the standard Windows dialog, and **Use Windows dialog** in the top-right corner switches back at any time. This feature loads a Stillfeather component into other programs; if one misbehaves when opening files, untick it.
- Safety nets: if Stillfeather fails to start three times within a minute, it hands folders back to File Explorer and still opens what you asked for. If it's open but not responding, File Explorer opens the location instead.
- If it won't open at all, or its folder was deleted without uninstalling: download `RestoreExplorer.cmd` from [Releases](https://github.com/Pity0125/Stillfeather/releases/latest) and double-click it. It only puts the current user's settings back; your files are never touched.

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="in-use"></a>

## 02　See who has your file open

When a delete, move or rename hits a file that's in use, File Explorer often just says it's "open in another program" and leaves you to guess. Stillfeather tells you **which program**, checking every file inside a folder too:

- One program: **Switch to** takes you there; close the file and press **Try again**
- Several programs: tick the ones to close, or press **Skip** to leave those files and handle the rest
- As your default file manager, it also names the program on top of Windows' own "File In Use" box when you delete from the desktop

![Deleting an estimate that's open in Excel: the dialog names Microsoft Excel; switching there, closing the file and pressing Try again deletes it, and Ctrl+Z brings it back](docs/inuse-en.gif)

<p align="center"><img src="docs/inuse-en.png" width="80%" alt="The dialog when two files are open in Word and Excel, with a checkbox for each program to close"></p>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="dual-pane"></a>

## 03　Two panes

Press **Ctrl+\\** to split the window. Each pane has its own tabs and back/forward history. Drag files straight across, or use **Copy to the other pane** on the toolbar; if you move the wrong thing, **Ctrl+Z** puts it back.

![Two panes with different folders: dragging a photo from the right pane to the left, then pressing Ctrl+Z to move it back](docs/dual-en.gif)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="preview"></a>

## 04　Look without opening

Rest the pointer on a file and a preview appears beside it. **Hold Space** to enlarge it, release to close (use the arrow keys to move to the next item while holding). Tap Space and it stays open.

![Hovering over a Word document, a slide deck, a PDF and photos to preview them, then holding Space to enlarge a photo](docs/preview-en.gif)

| Type | What you see |
|---|---|
| Word, Excel, PowerPoint, OpenDocument | Paragraphs, tables and slides, **without Office installed** |
| PDF | The first page and the page count |
| Text and code | Line numbers, syntax highlighting for 20+ languages (UTF-8, UTF-16, Big5) |
| Images and video | A large picture; videos show resolution and length |

Office documents are read for text and tables only; macros never run. Cloud files that aren't downloaded yet aren't downloaded just to preview them. If you'd rather not have previews pop up on hover, set them to Space only in Settings, or turn them off.

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="rename"></a>

## 05　Batch rename

Select several files and press **F2**: find and replace, add numbers (before or after the name, with your own start, digits and separator), and see every name before and after, with duplicates flagged. One **Ctrl+Z** undoes the whole batch.

![Selecting ten photos, pressing F2, giving them a new numbered name, checking the list, renaming them all, then undoing with Ctrl+Z](docs/rename-en.gif)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="jump"></a>

## 06　Type and you're there

- **Filter as you type**: the list shrinks to the matching names as you type in the search box. Press Enter to search the chosen scope (this folder, its subfolders, or the whole PC); results appear as they're found.
- **Quick go, Ctrl+P**: type a few letters to jump to a folder you visited recently or pinned (Ctrl+Enter opens it in a new tab).

![Filtering the list by typing in the search box, then pressing Ctrl+P and typing a few letters to jump to another folder](docs/quick-en.gif)

<details>
<summary><b>Search syntax</b> (full-width colons work too)</summary>

| Syntax | Meaning |
|---|---|
| `report 2025` | Names containing all of these words, in any order |
| `"annual report"` | The exact phrase |
| `-draft` | Exclude names containing the word |
| `*.pdf` | Wildcards match the whole name: `*` is any text, `?` is one character |
| `ext:pdf;docx` | By extension |
| `size:>100mb`, `size:1mb..10mb` | By size (also `<`, `>=`, `<=`; `size:empty` for empty files) |
| `dm:today`, `dm:7d`, `dm:2026-11-01..2026-11-20` | By date modified (`yesterday`, `thisweek`, `thismonth`, `thisyear`, `2w`) |
| `taken:2024-07`, `taken:thisyear` | By the date photos and videos were taken |
| `folder:`, `file:` | Folders only / files only |

Switch the scope with the button inside the search box. Results are sorted by relevance; press ↓ in the box for your last 10 searches.

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="paste"></a>

## 07　Paste the clipboard as a file

A fresh screenshot, a picture copied from a web page, a bit of text or a link: press **Ctrl+V** in a folder and it's saved as a file, ready to rename. No need to open Paint or Notepad first.

| On the clipboard | Saved as |
|---|---|
| A picture | `Screenshot 2026-12-06 160212.png` |
| A single web address | An internet shortcut (such as `youtube.com.url`) you can double-click |
| Other text | A `.txt` file |

![Pressing Ctrl+V to save a screenshot on the clipboard as an image file, then renaming it](docs/paste-en.gif)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="more"></a>

## 08　Small time-savers

- **Folder sizes**: select a folder and the status bar shows its size and file count, or turn on View › Show › Folder sizes to list every folder's size in the Size column
- **The full right-click menu**: 7-Zip, Git, Send to… are right there, without "Show more options"
- **Move to new folder**: select some files, right-click, and they're moved into a new folder you name right away
- **Filter chips**: show only folders, images, documents, media or archives in one click, with a count for each
- **Back where you left off**: both panes, their tabs and the selected tab come back next time

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="personalize"></a>

## 09　Make it yours

Put your own logo in the corner, pick the colors you like, and size text and buttons to suit your eyes.

### Your own sidebar logo

The top-left corner starts with an owl and the name "Stillfeather". Swap in your company logo, a seal or any picture you like (Settings › Sidebar logo).

![In Settings › Sidebar logo, choosing a picture, hiding the "Stillfeather" name, then adjusting size and position](docs/logo-en.gif)

- PNG, JPG, BMP, GIF, ICO and other common pictures work; a PNG with a transparent background looks best
- Hide the name to give the picture the full width; nudge its size and position and watch the main window change
- A resized copy is stored, so moving the original is fine, and the owl is one click away
- Don't want that corner at all? Turn it off and the folder tree moves up

### Eight themes, or your own colors

An off-white base with a soft terracotta accent, plus Sage, Harbor, Lavender, Rose, Amber, Teal and Graphite. Each comes in light and dark, and can follow Windows. Mix your own with **Custom colors**; a note tells you whether text stays readable. Sidebar, tab and drive icons are drawn to match, or switch them to the Windows icons.

![The eight themes, each tile split into light on the left and dark on the right: Clay, Sage, Harbor, Lavender, Rose, Amber, Teal and Graphite](docs/themes-en.png)

### Sizes, keys and language

- Text, toolbar icons and right-click menus each have their own size setting
- Every command can have the keys you like
- Add sidebar sections such as "Current" or "Done" and drop folders into them
- The interface comes in English, Traditional Chinese and Simplified Chinese

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="performance"></a>

## 10　Performance

Written in Rust straight on the Windows API, with no third-party libraries, and no .NET or other runtime to install. When there's nothing to do, it does nothing.

**Opening and browsing**

| What | Measured |
|---|---|
| Launch to window on screen | 0.13 s |
| Launch to start folder listed | 0.2 s |
| Open System32 (4,725 items) | 0.03 s |
| Open WinSxS (32,087 items) | 0.06 s |
| Read a folder of 100,000 files | 0.16 s |
| Sort 100,000 items by name | 0.06 s |

**Searching file names (with subfolders)**

| Where | First time | After that |
|---|---|---|
| User folder (about 160,000 items) | 1.2 s | 0.2 s |
| Windows folder (about 280,000 items) | 3.7 s | 0.7 s |

The first results show up within 0.1–0.16 s, more arrive as they're found, and you can cancel at any time.

**Quick preview**

| File | First time | Again |
|---|---|---|
| 1 MB of code | 0.07 s | 0.001 s |
| 1920×1080 image | 0.16 s | 0.001 s |
| First page of a PDF | 0.8 s | 0.001 s |

**Resources**

| What | Measured |
|---|---|
| CPU over 30 s idle | 0–0.05 % |
| Memory right after launch | 26 MB, of which 6 MB private |
| Memory after opening big folders | 40 MB, of which 14 MB private |
| Closing the window to process exit | 0.07 s |
| Main program size | 3.1 MB |

<sub>Measured on an Intel Core Ultra 5 245KF, 32 GB RAM, NVMe SSD, Windows 11 Home (build 26200), 2026-12-23. Other hardware, disk caching, antivirus and file contents will change the numbers. Most of them can be measured again on your PC with `perf.ps1` from this repository.</sub>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="install"></a>

## Install

**Requirements**: Windows 11, 64-bit (x64). No .NET, Office or other runtime needed.

1. Download `StillfeatherSetup.exe` from [Releases](https://github.com/Pity0125/Stillfeather/releases/latest). It's a single file and needs no network to install.
2. Run it and choose a location. The default is `%LOCALAPPDATA%\Programs\Stillfeather`, for the current user only, with no administrator rights needed.
3. Tick what you want (default file manager, Open and Save dialogs, desktop shortcut, Start menu) and click **Install**. To try it without replacing File Explorer, untick **Set as default file manager**.

Installing over an existing copy upgrades it and keeps your settings and pinned folders.

> [!NOTE]
> If Windows shows "Windows protected your PC", that's SmartScreen warning about a program that is new or not code-signed. First make sure you downloaded the file from this project's [Releases](https://github.com/Pity0125/Stillfeather/releases) page, then click "More info" → "Run anyway".
>
> A few antivirus products may also flag new programs that aren't code-signed yet. Every release is checked on [VirusTotal](https://www.virustotal.com) before it's published; if you run into a false positive, please [report it](https://github.com/Pity0125/Stillfeather/issues).

<details>
<summary><b>Command-line install (for deployment)</b></summary>

| Option | Description |
|---|---|
| `/S` | Silent install, no UI (sets Stillfeather as the default file manager, same as the UI default) |
| `/D=path` (must be last) or `--dir path` | Install location |
| `--no-default-explorer` | Don't set as the default file manager |
| `--file-picker` | Use Stillfeather for other programs' file dialogs (off by default) |
| `--desktop` | Create a desktop shortcut (not created by default in silent installs) |
| `--no-start-menu` | Don't add to the Start menu |
| `--launch` | Open Stillfeather when the install finishes |

Silent uninstall: `"…\Stillfeather\Uninstall.exe" /S`. See [DEVELOPMENT.md](DEVELOPMENT.md) (in Chinese) for every option.

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="shortcuts"></a>

## Keyboard shortcuts

Press `F1` or click `?` at the top right to see your current keys (during a search, `F1` opens the syntax guide). These are the defaults; you can change them in Settings.

<details>
<summary><b>Show all shortcuts</b></summary>

| Keys | Action |
|---|---|
| Ctrl+T, Ctrl+N | New tab |
| Ctrl+W, middle-click a tab | Close tab |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PgUp / PgDn | Switch tabs |
| Ctrl+1–8, Ctrl+9 | Go to tab 1–8, or the last tab |
| Ctrl+Shift+T | Reopen the tab you just closed |
| Ctrl+Shift+PgUp / PgDn, drag a tab | Reorder tabs |
| Ctrl+\\ | Toggle single/dual pane |
| Ctrl+E, Alt+D | Edit path |
| Ctrl+P | Quick go to a recent or pinned folder |
| Ctrl+F | Search |
| Typing / Enter in the search box | Filter the list / search |
| ↓ in the search box | Recent searches |
| Middle-click a folder | Open in a new tab |
| Alt+← / → / ↑, Backspace | Back / forward / up |
| F5 | Refresh |
| F2 | Rename (batch rename when several are selected) |
| Tab / Shift+Tab while renaming | Rename the next / previous item |
| Delete, Ctrl+D | Delete to Recycle Bin |
| Shift+Delete | Delete permanently (asks first) |
| Ctrl+C / X / V | Copy / cut / paste |
| Ctrl+Z | Undo |
| Ctrl+Shift+C | Copy path |
| Ctrl+Shift+N | New folder |
| Alt+Enter | Properties |
| Hold Space | Enlarged preview, release to close (arrow keys change items while held) |
| Tap Space | Enlarged preview that stays open; press again or Esc to close |
| Ctrl+Shift+1–8 | Switch view (remembered for the current folder) |
| F12, Ctrl+, | Settings |
| F1 | Help |
| Right-click Back / Forward | Folders you've been to |
| Type in the list or sidebar | Jump to the first item whose name starts with what you typed |

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="update"></a>

## Updates and uninstall

Stillfeather checks for new versions in the background (at most once every 20 hours) and shows what changed, with **Update**, **Skip this version** or **Later**. You can turn the reminders off under Settings › About & updates.

- A release is only accepted if it carries Stillfeather's signature, made with a key that's kept offline rather than on GitHub, and a downloaded installer only runs if its size and SHA-256 match exactly.
- To uninstall, go to Windows **Settings › Apps › Installed apps** and find Stillfeather. It restores your File Explorer settings and removes the program, shortcuts and its own settings and logs. **Your files are never touched.**

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="privacy"></a>

## Privacy and feedback

- No usage data is collected or uploaded. The only regular connection is the update check against GitHub, which you can turn off.
- Only when you press **Send** under Settings › Feedback is your note sent to the developer through the FormSubmit service, with the Stillfeather version, Windows version and interface language. Your email address isn't needed or sent, nor are your account, computer name, files or folder names.
- Settings and logs stay on your PC in `%LOCALAPPDATA%\Stillfeather`.

The easiest way to report a problem or ask for a feature is Settings › Feedback: write it and press **Send** (or Ctrl+Enter). If you're worried it didn't arrive, **Report on GitHub** on the same page opens [Issues](https://github.com/Pity0125/Stillfeather/issues) and copies what you wrote first.

If Stillfeather closes unexpectedly, `trace.log` and `crash.log` in `%LOCALAPPDATA%\Stillfeather\logs` help find the cause (after an automatic switch back to File Explorer, they're `trace-before-rescue.log` and `crash-before-rescue.log`). Logs may contain folder paths, so look them over before attaching them.

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="build"></a>

## Building and license

On Windows, double-click `Launch.cmd` to build and run (it offers to install Rust if it's missing), `BuildSetup.cmd` to make the installer, or run `.\test.ps1` in PowerShell for all tests. Details are in [DEVELOPMENT.md](DEVELOPMENT.md) and changes in [CHANGELOG.md](CHANGELOG.md) (both in Chinese).

Stillfeather is licensed under the [GNU General Public License v3.0](LICENSE) or later: you're free to use, modify and share it, and if you distribute a modified version you must publish its source under the same license.

<p align="right"><a href="#toc">↑ Back to contents</a></p>
