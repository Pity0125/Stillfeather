<p align="center"><img src="docs/banner-en.png" width="100%" alt="Stillfeather: silently, keeping files organized. A free, open-source Windows 11 file manager"></p>

<p align="center">
  <a href="https://github.com/Pity0125/Stillfeather/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20x64-b5553a?style=for-the-badge" alt="Download for Windows"></a>
</p>
<p align="center">Windows 10 / 11 · GPL-3.0 · <b>English</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a></p>

> [!WARNING]
> **If you use Kaspersky, do not install Stillfeather.** Kaspersky may wrongly flag the installer as a trojan, and the app can then stop responding and be impossible to close.

<p align="center">The small things File Explorer can't do, in a quiet, good-looking and very light window.<br>It takes over <b>Win+E</b> and double-clicked folders as soon as it's installed. To go back, untick one box.</p>

![Stillfeather's main window, light on the left half and dark on the right: proposal documents in the left pane and photo thumbnails in the right pane](docs/main-window-en.png)

<table align="center">
  <tr>
    <td align="center"><b>0.15 s</b><br><sub>to open the window</sub></td>
    <td align="center"><b>0.1 s</b><br><sub>to open 32,000 items</sub></td>
    <td align="center"><b>0 %</b><br><sub>CPU when idle</sub></td>
    <td align="center"><b>36 MB</b><br><sub>memory at launch</sub></td>
    <td align="center"><b>4.8 MB</b><br><sub>main program</sub></td>
  </tr>
</table>
<p align="center"><sub>All measured on a real PC. Conditions and full numbers under <a href="#performance">Performance</a></sub></p>

<a name="toc"></a>

## Contents

<table>
  <tr><td align="center">01</td><td><a href="#takeover"><b>Take over File Explorer</b></a></td><td>Win+E, folders and upload dialogs open here</td></tr>
  <tr><td align="center">02</td><td><a href="#in-use"><b>See who has your file open</b></a></td><td>Named at a glance, closed with a tick</td></tr>
  <tr><td align="center">03</td><td><a href="#tabs"><b>Tabs, panes and windows</b></a></td><td>Drag a tab out into a window, and back in</td></tr>
  <tr><td align="center">04</td><td><a href="#sidebar"><b>Sidebar</b></a></td><td>Pins, your own sections, drive space, or just icons</td></tr>
  <tr><td align="center">05</td><td><a href="#navigate"><b>Get around fast</b></a></td><td>The path bar, Ctrl+P, and commands too</td></tr>
  <tr><td align="center">06</td><td><a href="#search"><b>Search and filter</b></a></td><td>Filter as you type, then by type, date and size</td></tr>
  <tr><td align="center">07</td><td><a href="#list"><b>The list and views</b></a></td><td>Status and due dates, notes, folder sizes, eight views</td></tr>
  <tr><td align="center">08</td><td><a href="#preview"><b>Quick preview</b></a></td><td>Look without opening, even without Office</td></tr>
  <tr><td align="center">09</td><td><a href="#clipboard"><b>Drag, copy and clipboard</b></a></td><td>Right-drag to extract; paste as a file</td></tr>
  <tr><td align="center">10</td><td><a href="#files"><b>Create, rename, delete, undo</b></a></td><td>Batch rename, Recycle Bin, Ctrl+Z</td></tr>
  <tr><td align="center">11</td><td><a href="#personalize"><b>Make it yours</b></a></td><td>Your logo, colors, sizes, keys, language and moving PCs</td></tr>
  <tr><td align="center">12</td><td><a href="#performance"><b>Performance</b></a></td><td>How fast, how light</td></tr>
</table>

<p align="center"><a href="#rescue">If something goes wrong</a> · <a href="#install">Install</a> · <a href="#shortcuts">Shortcuts</a> · <a href="#update">Updates &amp; uninstall</a> · <a href="#privacy">Privacy &amp; feedback</a> · <a href="#build">Building &amp; license</a></p>

<a name="takeover"></a>

## 01　Take over File Explorer

**Set as default file manager** is ticked by default in the installer. While it's on:

- **Win+E** opens Stillfeather
- Double-clicking a folder or drive on the desktop, or in other programs, opens it here too
- "Show in folder" in your browser and "Open containing folder" in other programs open it with the file selected
- If it's already open, you get a new tab (or the tab that already shows that folder), not a pile of windows
- Folders and drives get **Open with Stillfeather** in their right-click menu

![Pressing Win+E opens Stillfeather; double-clicking a folder on the desktop opens it as a tab in the same window](docs/win-e-en.gif)

To go back to File Explorer, untick it in Settings and it takes effect right away; uninstalling restores it too. If you later switch to another file manager, Stillfeather won't take over again.

### Open and Save dialogs too (optional)

Tick **Use Stillfeather for other programs' Open and Save dialogs** as well (off by default), and uploading files on the web, **Open**, **Save As** and choosing a folder use a compact Stillfeather window:

- Previews, drag and drop, the right-click menu, search and New folder all work there
- It remembers the last folder for each program
- **Use Windows dialog** in the top-right corner switches back at any time

<p align="center"><img src="docs/takeover-en.png" width="80%" alt="The Windows integration page in Settings: set as default file manager, intercept Win+E, and use Stillfeather for other programs' file dialogs"></p>

<details>
<summary><b>Integration details and safety nets</b></summary>

- These settings only affect the current user, and you can turn any of them off in Stillfeather's Settings (F12).
- Windows 11 updates rolling out since October 2026 make Win+E open File Explorer directly (double-clicking folders isn't affected). So there's also **Intercept Win+E and open Stillfeather** (on by default): a small windowless background helper catches Win+E. It only checks whether E is pressed together with the Windows key and never records or sends any keystrokes. When a window running as administrator is in front, Win+E still opens File Explorer. Some antivirus software may treat the interception as suspicious; untick it if you'd rather not.
- Open and Save dialogs: programs running as administrator, 32-bit programs, and dialogs with their own extra options (an encoding drop-down, say) get the standard Windows dialog. This feature loads a Stillfeather component into other programs; if one misbehaves when opening files, untick it.
- Safety nets: if Stillfeather fails to start three times within a minute, it hands folders back to File Explorer and still opens what you asked for. If it's open but not responding, File Explorer opens the location instead.

</details>

<a name="rescue"></a>

### If something goes wrong: RestoreExplorer.cmd

Use it when Stillfeather won't open, its folder was deleted without uninstalling, or folders and Win+E have stopped opening. It's a standalone script, so Stillfeather doesn't need to be there: [download `RestoreExplorer.cmd`](https://github.com/Pity0125/Stillfeather/releases/latest/download/RestoreExplorer.cmd) and double-click it. It will:

1. Close any running Stillfeather, including the background Win+E helper.
2. Remove the helper from the programs that start at sign-in.
3. Point folders, drives and Win+E back to Windows File Explorer. If another file manager was set before Stillfeather, its settings are restored.
4. Give other programs their standard Windows Open and Save As dialogs again. Programs that are already open need a restart.
5. If Stillfeather's program files are already gone, remove the leftover entry from “Installed apps”.

It only changes the current user's registry (HKCU), needs no administrator rights and never touches your files. Your Stillfeather settings stay, and it won't make itself the default again unless you turn that back on in Settings.

<a name="wps"></a>

### WPS “Open file location” shows a permission error

The message is “Windows cannot access the specified device, path, or file”. The likely cause: WPS's protection only lets it start programs installed in places such as `Program Files` or `Windows`. Stillfeather now installs into `Program Files` by default. If your copy is still in your user folder, the next update (or running the latest installer yourself) asks whether to move it:

- **Move it**: installs into `C:\Program Files\Stillfeather` and removes the old program files. Settings and notes are kept. Windows integration (default file manager, Open and Save dialogs) is turned off; turn it back on in Settings. The install, and every later update, asks for administrator permission.
- **Keep it here**: updates won't ask again. Run the installer yourself if you change your mind.

If you'd rather not reinstall, turn off “Set as default file manager” in Settings, and WPS opens File Explorer as usual.

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="in-use"></a>

## 02　See who has your file open

When a delete, move or rename hits a file that's in use, File Explorer often just says it's "open in another program" and leaves you to guess. Stillfeather tells you **which program**, checking the files inside a folder too:

| Situation | What you can do |
|---|---|
| One program has it | **Switch to** takes you there; close the file and press **Try again** |
| Several programs | Tick the ones to close and press **Close ticked programs**; you're asked again first, and each program is asked to close, never forced |
| Many items at once | **Skip** or **Skip all** leaves the busy ones and handles the rest |
| Deleting or moving on the desktop | As your default file manager, it also names the program in Windows' own "File In Use" box |

![Deleting an estimate that's open in Excel: the dialog names Microsoft Excel; switching there, closing the file and pressing Try again deletes it, and Ctrl+Z brings it back](docs/inuse-en.gif)

<p align="center"><img src="docs/inuse-en.png" width="80%" alt="The dialog when two files are open in Word and Excel, with a checkbox for each program to close"></p>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="tabs"></a>
<a name="dual-pane"></a>

## 03　Tabs, panes and windows

Keep several tabs in one window, split it in two when you want to compare, and drag a tab out into its own window, or back again.

![Two panes with different folders: dragging a photo from the right pane to the left, then pressing Ctrl+Z to move it back](docs/dual-en.gif)

### Tabs

| Do this | What happens |
|---|---|
| Ctrl+T, Ctrl+N, the **+** button, or double-click an empty part of the tab bar | New tab, showing the current folder; **Settings › On startup** can make it open This PC or your start folder instead |
| Ctrl+W, middle-click a tab, or its **×** | Close tab |
| Ctrl+Tab, Ctrl+PgUp / PgDn, or scroll the wheel on the tab bar | Switch tabs (when they don't all fit, the wheel and ‹ › scroll the row without switching) |
| Ctrl+1–8, Ctrl+9 | Go to tab 1–8, or the last tab |
| Ctrl+Shift+T | Reopen the tab you just closed (up to 20, with its place, history and selection) |
| Right-click a tab | New, duplicate, copy path, move left, move right, lock (a locked tab can't be closed and is still there next time), close, startup settings |
| Right-click the preview, a column heading, or empty space in the list or sidebar | The item at the bottom opens the settings for that part |
| Middle-click a folder (list, sidebar or path bar) | Open it in a new tab (hold Shift to open it in the background) |
| Select several items and press Enter | Files open in their default apps, each folder in its own tab (asks first above 15) |

![Right-clicking a tab and choosing Lock tab: the × turns into a padlock, and Ctrl+W leaves it open](docs/lock-en.gif)

![Right-clicking the preview pane: “Preview settings…” opens that page of the settings](docs/setlink-en.gif)

### Dragging tabs

| Drag it to | When you let go |
|---|---|
| Elsewhere on the same tab bar | Reorders; a line shows where it will land |
| The other pane | Moves it there |
| Another Stillfeather window's tab bar | Joins that window |
| Outside the window | Opens a new window |

A small card next to the pointer says what will happen when you let go, and Esc cancels. A moved tab keeps its history, selection, sorting, filters and search results.

### Two panes

| Do this | What happens |
|---|---|
| Ctrl+\\ or the button at the top right | One or two panes, each with its own tabs and back/forward history |
| Drag files to the other pane, or **Copy to the other pane** | Moves or copies them there; Ctrl+Z if it was a mistake |
| Drag the divider | Resizes the panes, and stays that way |
| **Settings › Browsing › Second pane in dual-pane mode** | Where the second pane opens: where it was last (default), the same folder as the left pane, the start folder, This PC or a folder you pick |

### Back where you left off

- Your tabs, both panes and the selected tab come back next time (the default)
- The window's size, position and maximized state are remembered
- Or choose **Settings › On startup** to open the same set of folders every time, like a browser's startup pages: up to 20, one tab each, reorder or replace them with “⋮”, or grab them all with “Use open tabs”; folders that are gone are skipped and reported
- Or open just one start folder: your user folder, This PC, or any folder (Win+E opens it too)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="sidebar"></a>

## 04　Sidebar

Your folders, drives and recently used files on the left, grouped the way you like.

![Right-clicking the sidebar to add a section called "Work", dragging folders into it, then collapsing the sidebar to icons](docs/sidebar-en.gif)

### Pinned folders

| Do this | What happens |
|---|---|
| Right-click a folder › **Pin to Favorites**, or right-click the empty list › **Pin this folder to Favorites** | Adds it to the sidebar (up to 100) |
| Drag a folder or drive onto a section heading, or between two pins | Pins it there; a line shows the spot |
| Drag pins up and down in the sidebar | Reorders them or moves them to another section (only the pins change, never the folders) |
| Right-click a pin › **Move to another section…** | Moves it |
| Drag files or folders onto **Recycle Bin** | Deletes them; Ctrl+Z brings them back |
| Drag a sidebar folder to the list, File Explorer, the desktop or another program | Copies or moves the actual folder |

User folder, Desktop, Documents, Downloads, Pictures, Music, Videos, OneDrive and iCloud Drive are pinned to start with (iCloud Drive is added even if you install it later), and you can reorder, move or unpin them like your own.

### Your own sections (say "Work" or "Photos")

| Do this | What happens |
|---|---|
| Right-click empty space or any heading › **New section…** | Adds a heading on the same level as Favorites and Drives (up to 50, names up to 40 characters) |
| Drag one pin onto the middle of another (it is outlined and shows “+ New section”) and let go | Name it, and both become a new section |
| Right-click a heading › **Rename section…** | Renames it |
| Right-click a heading › **Delete section (folders go back to Favorites)** | Removes the heading; its pins move back to Favorites and the folders stay put |
| Drag a heading, or right-click › **Move up** / **Move down** | Reorders sections (Favorites and Drives too) |
| Click a heading | Collapses or expands it; a "›" marks a closed one, and it stays that way |

![Dragging one pin onto another and naming it to make a new section](docs/tag-en.gif)

### The folder tree

- Pinned folders and drives expand to show subfolders, and the highlight follows the folder you're in
- Right-click a folder: Open, Open in new tab, PowerShell here, Cut, Copy, Delete, pin or unpin, Move to another section, Copy path, items added by other programs, Properties
- Just start typing to jump to the first name that matches

### Special entries

| Entry | What it is |
|---|---|
| Recent files | Files any program opened lately, as Windows records them, newest first, up to 150 |
| Projects | Appears once something has a status: marked files and folders from every drive in one list (see [Status and due dates](#list)) |
| Recycle Bin | Browse and restore deleted items; right-click to empty it (see [section 10](#files)) |
| Drives | Named as in File Explorer ("Windows (C:)"), with a usage bar and free space that turns red under 10%; updated every 3 seconds while the window is in front. In a narrow sidebar the name comes first and the free space is shortened or left out; turn off **Show drive space in the sidebar** in **Settings › Sidebar** to list just the names |
| This PC | Sidebar drives and phones sit under it, and its arrow tucks them away. Click it for one page with every drive and its usage, network drives and network locations in their own group (right-click an empty area to add one); going up from a drive's root or typing "This PC" in the path bar gets there too, and it can be your start folder |
| Phones and cameras | Plugged in with USB (set to "File transfer"), they show up under Drives and on This PC: browse, drag and drop, copy and paste, rename, delete and make folders; opening a file copies it to your PC first. No subfolder search, previews, notes or statuses |
| Network | The same list as Network in File Explorer: computers and devices on your local network, with the computers also listed when you expand Network in the sidebar. Double-click a computer for its shared folders (Windows asks you to sign in if needed); other devices are opened by Windows. Computers can be opened in a new tab, pinned, or have their path copied; right-click empty space or the sidebar entry to map or disconnect a network drive or open advanced sharing settings. With network discovery off the page is empty and offers a button to turn it on |

<p align="center"><img src="docs/drives-en.png" width="80%" alt="The This PC page lists every drive with its usage bar and free space"></p>

### Just icons

- Click the small arrow on the sidebar's right edge, or press **Ctrl+B**, to shrink it to icons; drives and your pinned folders show a letter in the corner, and hovering shows the full name and free space
- Clicking, right-clicking, middle-clicking and dragging work as before; icon size is adjustable (100–175%), and it stays collapsed next time
- When expanded, drag its right edge to change the width

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="navigate"></a>
<a name="jump"></a>

## 05　Get around fast

A few letters take you to the folders you use, and the path bar takes commands as well as paths.

![Filtering the list by typing in the search box, then pressing Ctrl+P and typing a few letters to jump to another folder](docs/quick-en.gif)

### Back, forward and the path bar

| Do this | What happens |
|---|---|
| Alt+← / → / ↑, Backspace, mouse side buttons | Back, forward, up |
| Double-click empty space in the list | Up one level (there’s a switch next to “Up one level” in the shortcut settings) |
| Right-click Back or Forward | The folders you've been to (up to 15); click one to jump there |
| Go back to a folder | Scroll position and selection come back too |
| Click a part of the path, or the arrow after it | Go there, or list its subfolders (type to pick; ← → move to the neighboring level) |
| Right-click a part of the path | Copy that level's path (right-click the blank area for the current folder) |
| Ctrl+E, Alt+D, or click the last part | Type a path, with suggestions; Tab completes |

### What the path bar understands

| Type | What happens |
|---|---|
| A folder path (full or relative), `~` | Opens that folder |
| The path of an ordinary file | Opens its folder with the file selected |
| `\\computer\share` | Opens the network location, asking you to sign in if needed |
| `Network` | Opens the Network page; going up from `\\computer` gets there too |
| Programs, batch files, shortcuts, or `cmd`, `notepad`, `cmd /k dir` | Runs them, with the current folder as the working directory |
| A web address, or places like `shell:startup` | Opens them |
| Shift+Enter after typing | Only shows the location; nothing runs |

### Quick go and more

| Do this | What happens |
|---|---|
| **Ctrl+P**, then a few letters | Jump to a recent (up to 50) or pinned folder; Ctrl+Enter opens it in a new tab, Shift+Enter goes to its parent with it selected |
| Type in the list or sidebar | Jump to the first item whose name starts with what you typed |
| Double-click a shortcut to a folder | Opens it in the same tab |
| F5 | Refresh; the list also updates by itself when a folder changes |

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="search"></a>

## 06　Search and filter

Typing narrows the list right away; press Enter to search deeper.

<p align="center"><img src="docs/search-filters-en.png" width="90%" alt="Search results with the type chips and date and size filters above, and each file's location in the list"></p>

### How to search

| Do this | What happens |
|---|---|
| Ctrl+F or the magnifier, then type | The list shows only matches (Recent files and the Recycle Bin too) |
| Press Enter | Searches the chosen scope; results appear as they're found |
| The scope button in the search box | This folder only, Include subfolders (default), or Whole PC |
| ↓ in the search box | Your last 10 searches, with their filters and scope; you can clear them |
| Esc, **×**, or clear the box and press Enter | Stops searching and returns to the list |

### Filters

| Filter | Choices |
|---|---|
| Type (chips above the list) | All, Folders, Images, Documents, Media, Archives, Other, each with a count |
| Date | Today, yesterday, this week, this month, this year, or a range of your own |
| Size | Under 1 MB, 1–100 MB, 100 MB–1 GB, over 1 GB, or your own (folders are left out) |
| Status (appears when something in the list has one) | Not done, Overdue, In progress, Waiting, Not started, Done |

Filters apply as soon as you change them, work with an empty search box, and **Clear filters** removes them all. Results are sorted by relevance, with a **Location** column; right-click › **Open file location**.

<details>
<summary><b>Search syntax</b> (full-width colons work too; press F1 during a search to see it)</summary>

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

</details>

<details>
<summary><b>What search covers, and its limits</b></summary>

- It searches file names, without an index: folders are scanned each time
- Up to 50,000 results are shown; past that it says the search is incomplete
- It doesn't follow junctions or symbolic links
- A whole-PC search skips the Recycle Bin, System Volume Information and Windows\WinSxS

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="list"></a>

## 07　The list and views

Show the list your way; each folder remembers its own.

![Right-clicking a file, adding a note, and seeing it appear in the Notes column](docs/notes-en.gif)

### Notes

| Do this | What happens |
|---|---|
| Right-click a file or folder › **Add note…** | Write yourself a line about it (say, what a file with an English-only path really is) |
| Select several, then add | They all get the same note |
| **Edit note…** and clear the text | Removes the note |

Notes show in the **Notes** column (which you can sort by), under the name in Tiles and Content views, in the status bar and in the tooltip. They live only in Stillfeather's own data, so **your files aren't changed**; renaming, moving, copying, or deleting and undoing in Stillfeather takes the note along.

### Status and due dates

| Do this | What happens |
|---|---|
| Right-click files or folders › **Status** | Mark them In progress, Waiting, Not started or Done (several at once if you like) |
| **Status › Due date…** | Give them a date; anything not marked yet becomes In progress |
| **Status › Clear status** | Removes the status and the due date |

![Right-clicking to set a status and a due date, then seeing them all under "Projects" in the sidebar](docs/status-en.gif)

**Status** and **Due** columns appear only in lists that have something marked (you can turn them off in **Settings › List columns**), so other folders look as before. Due dates read "Today" or "Tomorrow", and past ones show in red, like "3 days overdue" (never for Done). Sort by either column, or use **Status** above the list to see only what isn't done or is overdue. Tiles and Content views show it under the name, and so do the status bar and preview pane. Statuses live only in Stillfeather's own data, so **your files aren't changed**; renaming, moving, or deleting and undoing in Stillfeather takes them along (copies start without one). On local NTFS drives they also follow files you rename or move in File Explorer or other programs, as long as they stay on the same drive.

Once something has a status, **Projects** appears in the sidebar and lists those items from all drives on one page: overdue first, then due soon, then undated, with Done at the bottom. Items on unplugged drives or deleted since are dimmed; right-click › **Remove from Projects** forgets the record without touching files.

### Views and sorting

| Do this | What happens |
|---|---|
| Ctrl+Shift+1–8, or the **View** button | Extra large, Large, Medium or Small icons, List, Details, Tiles, Content |
| Buttons at the right of the status bar | Switch views in one click (Large, List and Details by default; up to 4, or none) |
| Each folder | Remembers its own view and sorting; Downloads starts with the newest on top |
| **View › Apply to all folders** | Makes them all use the current view |
| Sort button or column headings | Name, date modified, size, type, date taken, dimensions, length, status, due date or notes; either direction, folders always first |
| Sort › Group by | Details view grouped by name, date modified, type, size or date created, as in File Explorer; click the arrow or double-click a heading to collapse it, click a heading to select the group; remembered per folder |
| **Settings › List columns** | Choose the columns in Details view (Name always shows) |
| Drag the right edge of a column header | Resize any column and remember it; the View menu can reset the widths |

![Choosing "Group by" from the right-click menu and grouping the list by date modified](docs/group-en.gif)

### Folder sizes and more

| Feature | Details |
|---|---|
| Folder size column | **View › Show › Folder sizes** (off by default): sizes are worked out in the background, top to bottom; very large ones show "> what's counted so far", links, network places and discs show "—"; cloud files aren't downloaded |
| Selected folder | The status bar shows its size and file count |
| Status bar | Item count, selection count and size, and free space on the drive |
| Photo folders | Add Date taken, Dimensions and Length columns, use large icons by default (you can turn that off), and folder icons show the photos inside |
| Thumbnails | Images and videos, plus PDF and PSD when a handler is installed |
| Archives | Without an archive program they get Stillfeather’s own icon, so they don’t look like folders; with Bandizip, 7-Zip and the like installed, theirs is shown |
| Icon marks | Marks that encryption software, OneDrive and others put on icons show as in File Explorer, and Windows-encrypted (EFS) files get a lock at the top right, so you can tell which files are encrypted; turn it off in **Settings › Browsing** |
| Cloud sync status | Items in OneDrive and iCloud Drive show it at the bottom right of the icon: a blue cloud for online only, a check for on this PC, a solid green check for always kept on this device; same switch as icon marks |

### Display and selection

| Do this | What happens |
|---|---|
| **View › Show** | Hidden items, file name extensions, compact view (apply everywhere) |
| The small arrow under the row above the list | Hides the filters and buttons to give the list more room; press it again to bring them back (remembered) |
| Cut or hidden items | Faded |
| Scroll bars | Thin lines that appear when you scroll or point at the edge (always visible if Windows is set that way) |
| Compressed files | Without an archive program, Windows draws .zip like a folder and unknown formats as blank pages, so Stillfeather shows its own zipped-page icon instead; your archive program's icons are left as they are |
| Ctrl / Shift+click, Ctrl+A | Add to the selection, select a range, select all |
| Drag over empty space | Box select (Ctrl inverts, Shift adds) |

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="preview"></a>

## 08　Quick preview

Rest the pointer on a file and a preview appears beside it, without opening anything.

![Hovering over a Word document, a slide deck, a PDF and photos to preview them, then holding Space to enlarge a photo](docs/preview-en.gif)

| Do this | What happens |
|---|---|
| Rest the pointer on an item for half a second | A preview appears beside it and closes when you move away |
| **Hold Space** | Enlarges it in the middle; release to close; ↑ ↓ change items while holding |
| Tap Space, or right-click › **Quick preview** | Stays open; ↑ ↓ change items, Enter opens, Space or Esc closes |
| Scroll the wheel while enlarged | Scrolls text and documents (hold Shift to move sideways in spreadsheets and zoomed text) |
| Ctrl + wheel while enlarged (Ctrl + Alt + wheel works too) | Zooms in and out; drag a zoomed picture to move around, double-click to go back |

| Type | What you see |
|---|---|
| Word, Excel, PowerPoint, OpenDocument | Paragraphs, tables and slides, **without Office installed** |
| CSV, TSV | Shown as a table |
| PDF | The first page and the page count (the preview pane shows the whole file) |
| Text and code | Line numbers, syntax highlighting for 20+ languages (UTF-8, UTF-16, Big5) |
| Images and video | A large picture (WebP and HEIC need a codec); animated GIFs play; videos show resolution and length |

Quick preview reads Office documents for text and tables only; macros never run. Cloud files that aren't downloaded yet aren't downloaded just to preview them. If you'd rather not have previews pop up on hover, choose **Preview with a key** under **Settings › Preview** (only while the key is held), or turn them off. The preview key is Space by default; change it under **Settings › Keyboard shortcuts**.

### Preview pane

To keep the contents in view, press the **Preview pane** button at the top right, or **Alt+P**: the selected item's contents and details stay to the right of the list, like in File Explorer.

![Opening the preview pane from the toolbar and clicking files to see inside; GIFs play](docs/pane-en.gif)

- Drag its left edge to resize it; in dual-pane mode it follows the active pane
- Where Windows has a preview component for the file (from Office, the built-in PDF one and so on), PDF, Word, Excel, PowerPoint and RTF files show with their real layout, every page; so do other types whose apps install one. Without one, the simple preview above is used
- Large files preview too: the old 64 MB limit is gone
- **Ctrl + wheel** (or Ctrl + Alt + wheel) zooms; drag to move around, double-click to go back to the original size
- As in File Explorer, files downloaded from the internet get the simple preview until you tick **Unblock** in their Properties, or turn on **Full preview for downloaded files** under **Settings › Preview**
- Several items show a count and total size; the This PC page shows drive capacity
- Choose which details to show (size, date modified, dimensions, date taken, location, status, note and more) in **Settings › Preview**

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="clipboard"></a>
<a name="paste"></a>

## 09　Drag, copy and clipboard

Drop files wherever you want them, and turn what's on the clipboard into a file.

### Drag and drop

| Drop onto | What happens |
|---|---|
| A folder, the other pane, the sidebar, or a part of the path bar | Goes there |
| A tab (hover to switch to it) | Goes into that tab's folder |
| A shortcut to a folder | Goes into the folder it points to |
| Between Stillfeather and other programs | Works both ways |

On the same drive files are moved, across drives copied; hold Ctrl to copy, Shift to move, Alt to make a shortcut.

### Right-drag

Let go and choose: copy here, move here, create shortcuts here, or cancel; for archives, 7-Zip, WinRAR and Bandizip extract options appear too (dropping on empty space in the same folder works as well).

### Copy and paste

| Do this | What happens |
|---|---|
| Ctrl+C / X / V | Copy, cut, paste; pasted items are selected and scrolled into view |
| Ctrl+Shift+C | Copy the path of the selected items |
| Right-click empty space › **Copy current folder path** | Copies the folder's path |
| Lots of files | Windows' own progress and conflict windows, and you can keep browsing |

### Paste the clipboard as a file

A fresh screenshot, a picture copied from a web page, a bit of text or a link: press **Ctrl+V** in a folder and it's saved as a file, ready to rename. No need to open Paint or Notepad first.

| On the clipboard | Saved as |
|---|---|
| A picture | `Screenshot 2026-12-06 160212.png` |
| A single web address | An internet shortcut (such as `youtube.com.url`) you can double-click |
| Other text | A `.txt` file |

![Pressing Ctrl+V to save a screenshot on the clipboard as an image file, then renaming it](docs/paste-en.gif)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="files"></a>
<a name="rename"></a>

## 10　Create, rename, delete, undo

Renamed, deleted or created the wrong thing? One **Ctrl+Z** usually takes it back.

![Selecting ten photos, pressing F2, giving them a new numbered name, checking the list, renaming them all, then undoing with Ctrl+Z](docs/rename-en.gif)

### Create

| Do this | What happens |
|---|---|
| The **New folder** button, Ctrl+Shift+N, or right-click › New folder | Creates it and starts renaming |
| Right-click › **New ▸** (text file, Office documents and so on) | Creates it and starts renaming too |
| Select some items, right-click › **Move to new folder…** | Makes a folder (named after what their file names share), moves them in and lets you rename it; one Ctrl+Z moves everything back |

### Rename

| Do this | What happens |
|---|---|
| F2 | Rename in place; Tab / Shift+Tab move to the next / previous; an invalid name stays in the box; click elsewhere to give up |
| Select several and press F2, or right-click › **Rename all…** | Find and replace (match case, include extensions), or add numbers before or after names (start, digits, separator) |
| Select folders, right-click › **Name from files inside** | Names each folder after what its file names share (SpringCafe_menu.ai + SpringCafe_quote.xlsx → SpringCafe). One folder: the name is filled in, and Enter or a click elsewhere applies it (Esc keeps the old name); several: a table you can edit first, and one Ctrl+Z undoes it all |

![Right-clicking folders and choosing "Name from files inside": the shared name is filled in](docs/name-en.gif)

Batch rename shows every name before and after as you type, flags duplicates and invalid names in orange and leaves them alone, and one Ctrl+Z restores all the old names. Rename a folder and its sidebar pins and remembered view follow it.

### Delete and undo

| Do this | What happens |
|---|---|
| Delete, Ctrl+D | To the Recycle Bin (asks first if Windows is set to) |
| Shift+Delete | Deletes permanently, always asking first (Cancel is the default) |
| Ctrl+Z | Undoes the last 30 operations: renames, moves, deletes and new items (removed only if untouched); never overwrites a file of the same name |

### Recycle Bin

**Recycle Bin** in the sidebar lists deleted items (name, size, type, deletion date and original location, newest first); type to filter and preview them, and the list updates when something new is deleted.

| Do this | What happens |
|---|---|
| Right-click › **Restore** | Puts it back (recreating the folder if needed, never overwriting) |
| Right-click › **Open original location** | Goes to where it was |
| Delete permanently, or **Empty bin** | Always asks first |

### Right-click menu

- Windows' items and ones added by other programs (7-Zip, Git, Send to…) sit in the same menu by default, with no "Show more options"
- **Want it shorter?** Settings › Right-click menu › "Use the compact right-click menu" shows only the items you check (common ones are pre-checked, and other programs' items can be checked too). "Show more options" at the bottom opens the full menu; Shift+right-click goes straight to it
- **Open PowerShell window here** (PowerShell 7 if you have it)
- Programs and shortcuts have **Pin to Start in File Explorer**: it opens File Explorer with the item selected, so you can right-click it there and choose Pin to Start (only File Explorer is allowed to do that)
- Alt+Enter opens Properties; Shift+F10 opens the menu from the keyboard

![The compact right-click menu with only common items; view, sort and group on empty space](docs/menu-en.gif)

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="personalize"></a>

## 11　Make it yours

Make it look the way you like. Changes show in the main window right away (**Cancel** undoes them), and every page can be reset to defaults.

### Your own sidebar logo

The top-left corner starts with an owl and the name "Stillfeather". Swap in your company logo, a seal or any picture you like (Settings › Personalization › Top-left logo).

![In Settings › Personalization, choosing a picture, hiding the "Stillfeather" name, then adjusting size and position](docs/logo-en.gif)

- PNG, JPG, BMP, GIF, ICO and other common pictures work; a PNG with a transparent background looks best
- Hide the name to give the picture the full width; nudge its size (50–300%) and position with the buttons
- A resized copy is stored, so moving the original is fine, and the owl is one click away
- Don't want that corner at all? Turn it off and the folder tree moves up

### Your own background picture

Put a photo or wallpaper behind the main window and the open/save windows (Settings › Personalization › Background). It's off until you turn it on.

![Settings › Personalization › Background: picking a picture, lowering the opacity so more of it shows through, blurring the title bar, and saving](docs/background-en.gif)

- **Opacity** sets how much of the picture shows through; **Blur** calms a busy picture so file names stay readable. The main window shows changes as you drag
- The picture always fills the window; a nine-way grid chooses which part to keep when some is cut off
- The picture runs right to the top of the window, behind the minimize and close buttons. **Title bar blur** can blur just that strip, and the whole thing can be turned off to keep the standard title bar
- One picture for both light and dark. A resized copy is stored, so moving the original is fine

### Eight themes, or your own colors

Choose under Settings › Personalization › Theme & colors. An off-white base with a soft terracotta accent, plus Sage, Harbor, Lavender, Rose, Amber, Teal and Graphite. Each comes in light and dark, and can follow Windows.

![The eight themes, each tile split into light on the left and dark on the right: Clay, Sage, Harbor, Lavender, Rose, Amber, Teal and Graphite](docs/themes-en.png)

- **Custom colors** replaces the accent or background: pick from the color picker or type hex, RGB or HSV values (arrow keys step by 1, with Shift by 10); a note says whether text stays readable
- Sidebar, tab and This PC icons are drawn to match the theme, or switch them to the Windows icons
- Or turn on **Custom icons** and give any of 22 places a built-in icon (35 shapes, 8 colors) or your own picture, such as Desktop, Downloads, drives and the Recycle Bin; the rest keep their style

![Turning on Custom icons, choosing pictures for the Desktop, Downloads, drives and more, and seeing the sidebar change](docs/icons-en.gif)

### Sizes, layout and language

| Setting | Settings page | Range |
|---|---|---|
| Text size (file names, sidebar, tabs, menus, dialogs) | Text & language | 100–150%, also from the View menu |
| Toolbar icon size | Browsing | 100–175% |
| Right-click menu size | Right-click menu | 100–150% |
| Sidebar icon size | Sidebar | 100–175% (open sidebar) |
| Collapsed sidebar icon size | Sidebar | 100–175% |
| Compact list | Browsing | Shorter rows, more on screen |
| Compact sidebar | Sidebar | Shorter rows, arrows next to the icons and a smaller indent per level, like File Explorer |
| Language | Text & language | English, 繁體中文, 简体中文 (mainland wording), 日本語, or follow the system |

### Keys and help

- **Settings › Keyboard shortcuts**: click a command and press the keys you want; clashes are pointed out, and you can turn keys off or reset them. The quick preview key is there too, and pressing Space twice assigns “Space ×2” to a command; “Double-click empty space” next to “Up one level” controls whether double-clicking a blank area goes up
- F1 opens help (including What's new); three tips greet new users, and after an update you're told what changed
- Custom-drawn buttons have names, so screen readers can read them

### Moving to another PC, or over from File Explorer

No need to set everything up again. It's all in Settings › Import & export:

| Button | What it does |
|---|---|
| Export settings… | Saves settings, sidebar pins and sections, per-folder views, notes, statuses and your sidebar picture, background picture and custom icons to one file |
| Import settings… | Brings them back on another PC, matching Desktop, Documents, Downloads and so on to that PC; your previous settings are kept as `before-import.json` |
| Copy File Explorer's pins | Adds the folders pinned in File Explorer to Favorites, skipping ones you have; File Explorer isn't changed |

Windows integration options (taking over File Explorer and so on) aren't carried over; turn them on there.

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="performance"></a>

## 12　Performance

Written in Rust straight on the Windows API, with no third-party libraries, and no .NET or other runtime to install. When there's nothing to do, it does nothing.

**Opening and browsing**

| What | Measured |
|---|---|
| Launch to window on screen | 0.15 s |
| Launch to start folder listed | 0.25 s |
| Open System32 (4,723 items) | 0.05 s |
| Open WinSxS (32,087 items) | 0.11 s |
| Read a folder of 100,000 files | 0.16 s |
| Sort 100,000 items by name | 0.06 s |

**Searching file names (with subfolders)**

| Where | First time | After that |
|---|---|---|
| User folder (about 140,000 items) | 1.6 s | 0.2 s |
| Windows folder (about 280,000 items) | 5.5 s | 0.7 s |

The first results show up within 0.1–0.3 s, more arrive as they're found, and you can cancel at any time.

**Quick preview**

| File | First time | Again |
|---|---|---|
| 1 MB of code | 0.06 s | 0.001 s |
| 1920×1080 image | 0.14 s | 0.001 s |
| First page of a PDF | 0.9 s | 0.002 s |

**Resources**

| What | Measured |
|---|---|
| CPU over 30 s idle | 0 % |
| Memory right after launch | 36 MB, of which 10 MB private |
| Memory after opening big folders | 47 MB, of which 22 MB private |
| Closing the window to process exit | 0.05 s |
| Main program size | 4.8 MB |

<sub>Measured on an Intel Core Ultra 5 245KF, 32 GB RAM, NVMe SSD, Windows 11 Home (build 26200), 2026-12-30 (search and preview on 2026-12-25; the two 100,000-item figures on 2026-12-23). Other hardware, disk caching, antivirus and file contents will change the numbers. Most of them can be measured again on your PC with `perf.ps1` from this repository.</sub>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="install"></a>

## Install

**Requirements**: Windows 10 (version 1809 or later) or Windows 11, 64-bit (x64). Developed and tested mainly on Windows 11. No .NET, Office, Visual C++ Redistributable or other runtime needed.

1. Download `StillfeatherSetup.exe` from [Releases](https://github.com/Pity0125/Stillfeather/releases/latest). It's a single file and needs no network to install.
2. Run it and choose a location. The default is `C:\Program Files\Stillfeather`, which asks for administrator permission when installing and updating. Without that permission, pick a folder of your own. Settings and shortcuts are always for the current user only.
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

Press `F1` to see your current keys (during a search, `F1` opens the syntax guide). These are the defaults; you can change them under Settings › Keyboard shortcuts.

<details>
<summary><b>Show all shortcuts</b></summary>

**Tabs and window**

| Keys | Action |
|---|---|
| Ctrl+T, Ctrl+N | New tab |
| Ctrl+W, middle-click a tab | Close tab |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PgUp / PgDn | Switch tabs |
| Ctrl+1–8, Ctrl+9 | Go to tab 1–8, or the last tab |
| Ctrl+Shift+T | Reopen the tab you just closed |
| Ctrl+Shift+PgUp / PgDn | Reorder tabs |
| Ctrl+\\ | Toggle single/dual pane |
| Ctrl+B | Collapse / expand the sidebar |

**Browsing and search**

| Keys | Action |
|---|---|
| Alt+← / → / ↑, Backspace, mouse side buttons | Back / forward / up |
| Double-click empty space in the list | Up one level |
| Ctrl+E, Alt+D | Edit path |
| Ctrl+P | Quick go to a recent or pinned folder |
| Ctrl+F | Search |
| Typing / Enter / ↓ in the search box | Filter the list / search / recent searches |
| Middle-click a folder | Open in a new tab |
| Type in the list or sidebar | Jump to the first matching name |
| Ctrl+Shift+1–8 | Switch view (remembered for the current folder) |
| F5 | Refresh |

**Files**

| Keys | Action |
|---|---|
| Enter | Open |
| F2 | Rename (batch rename when several are selected) |
| Tab / Shift+Tab while renaming | Rename the next / previous item |
| Delete, Ctrl+D | Delete to Recycle Bin |
| Shift+Delete | Delete permanently (asks first) |
| Ctrl+C / X / V | Copy / cut / paste |
| Ctrl+Z | Undo |
| Ctrl+A | Select all |
| Ctrl+Shift+C | Copy path |
| Ctrl+Shift+N | New folder |
| Alt+Enter | Properties |
| Shift+F10, Menu key | Right-click menu |

**Preview and more**

| Keys | Action |
|---|---|
| Hold Space | Enlarged preview, release to close (arrow keys change items while held) |
| Tap Space | Enlarged preview that stays open; press again or Esc to close |
| Alt+P | Show or hide the preview pane |
| Ctrl + wheel over a preview | Zoom in or out |
| F12, Ctrl+, | Settings |
| F1 | Help |

</details>

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="update"></a>

## Updates and uninstall

Stillfeather checks for new versions in the background (at most once every 20 hours) and shows what changed, with **Update**, **Skip this version** or **Later**. You can turn the reminders off under Settings › About & updates.

- If your copy is installed outside `Program Files`, updating first asks whether to move it there (see [WPS](#wps)).
- A release is only accepted if it carries Stillfeather's signature, made with a key that's kept offline rather than on GitHub, and a downloaded installer only runs if its size and SHA-256 match exactly.
- To uninstall, go to Windows **Settings › Apps › Installed apps** and find Stillfeather. It restores your File Explorer settings and removes the program, shortcuts and its own settings and logs. **Your files are never touched.**

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="privacy"></a>

## Privacy and feedback

- No usage data is collected or uploaded. The only regular connection is the update check against GitHub, which you can turn off.
- Only when you press **Send** under Settings › Feedback is your note sent to the developer through the FormSubmit service, with the Stillfeather version, Windows version and interface language. Your email address isn't needed or sent, nor are your account, computer name, files or folder names.
- Settings, notes, statuses and logs stay on your PC in `%LOCALAPPDATA%\Stillfeather`.

The easiest way to report a problem or ask for a feature is Settings › Feedback: write it and press **Send** (or Ctrl+Enter). If you're worried it didn't arrive, **Report on GitHub** on the same page opens [Issues](https://github.com/Pity0125/Stillfeather/issues) and copies what you wrote first.

If Stillfeather closes unexpectedly, `trace.log` and `crash.log` in `%LOCALAPPDATA%\Stillfeather\logs` help find the cause (after an automatic switch back to File Explorer, they're `trace-before-rescue.log` and `crash-before-rescue.log`). Logs may contain folder paths, so look them over before attaching them.

<p align="right"><a href="#toc">↑ Back to contents</a></p>

<a name="build"></a>

## Building and license

On Windows, double-click `Launch.cmd` to build and run (it offers to install Rust if it's missing), `BuildSetup.cmd` to make the installer, or run `.\test.ps1` in PowerShell for all tests. Details are in [DEVELOPMENT.md](DEVELOPMENT.md) and changes in [CHANGELOG.md](CHANGELOG.md) (both in Chinese).

Stillfeather is licensed under the [GNU General Public License v3.0](LICENSE) or later: you're free to use, modify and share it, and if you distribute a modified version you must publish its source under the same license.

<p align="right"><a href="#toc">↑ Back to contents</a></p>
