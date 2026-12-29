//! 動作列右側的「排序」「檢視」下拉選單（對應檔案總管命令列的同名選單）。
//! 檢視模式記在各個資料夾；「檢視 › 顯示」裡的精簡檢視、副檔名與隱藏的項目，以及「檢視 › 文字大小」是整體設定。
//! 排序原本另有 A–Z／最新／大小 三個快速籤，和這個選單重複，已併進來：選修改日期、大小時從新的、大的開始。

use super::anim;
use super::app::{default_sort, id, write_folder_views, write_settings, App};
use super::controls::{self, Kind, Surface};
use super::dialog::{self, Icon};
use super::menu::{self, Item, Mark};
use super::popup::Entry;
use super::sys::*;
use super::theme::glyph;
use feather_core::folderviews;
use feather_core::grouping::GroupBy;
use feather_core::settings::{Settings, TEXT_SIZES};
use feather_core::sorting;
use feather_core::view::{self, ViewMode};
use feather_core::workspace::Side;

/// 檢視選單各項目前面的圖示
pub(super) fn view_glyph(m: ViewMode) -> char {
    match m {
        ViewMode::ExtraLarge => glyph::PHOTO,
        ViewMode::Large => glyph::VIEW_LARGE,
        ViewMode::Medium => glyph::VIEW_MEDIUM,
        ViewMode::Small => glyph::VIEW_SMALL,
        ViewMode::List => glyph::VIEW_LIST,
        ViewMode::Details => glyph::VIEW_DETAILS,
        ViewMode::Tiles => glyph::VIEW_TILES,
        ViewMode::Content => glyph::VIEW_CONTENT,
    }
}

impl App {
    /// 狀態列右邊的檢視按鈕：八種各一個，只顯示設定裡選的
    pub(super) fn create_status_views(&self) -> [HWND; 8] {
        std::array::from_fn(|i| {
            let mode = view::ALL[i];
            let btn = controls::create(self.hwnd, id::VIEW_FIRST + i as u16, Kind::Icon(view_glyph(mode)), mode.label(), Surface::Page, false);
            controls::set_subtle(btn);
            btn
        })
    }

    /// 檢視按鈕排在狀態列最右邊（順序照設定），回傳整排的範圍（沒有按鈕時是空的）
    pub(super) fn layout_status_views(&self, footer: RECT, height: i32, pos: &mut Vec<(HWND, RECT, bool)>) -> RECT {
        let shown: Vec<usize> = if self.picker_mode() {
            vec![]
        } else {
            self.settings.status_views.iter().filter_map(|m| view::ALL.iter().position(|a| a == m)).collect()
        };
        let side = height.min(self.theme.s(28));
        let gap = self.theme.s(2);
        let width = shown.len() as i32 * (side + gap) - if shown.is_empty() { 0 } else { gap };
        let area = RECT::new(footer.right - width - self.theme.s(2), (footer.top + footer.bottom - side) / 2, width, side);
        let visible = !self.shows_drives(self.active_side());
        for (i, btn) in self.status_view_btns.iter().enumerate() {
            match shown.iter().position(|&v| v == i) {
                Some(k) => pos.push((*btn, RECT::new(area.left + k as i32 * (side + gap), area.top, side, side), visible)),
                None => pos.push((*btn, RECT::default(), false)),
            }
        }
        if shown.is_empty() {
            RECT::default()
        } else {
            area
        }
    }

    /// 檢視按鈕：目前的檢視亮起來；「本機」頁沒有清單可以換，整排收起來
    pub(super) fn sync_status_views(&self) {
        let side = self.active_side();
        let visible = !self.picker_mode() && !self.shows_drives(side);
        for (i, &btn) in self.status_view_btns.iter().enumerate() {
            if btn == 0 {
                continue;
            }
            let mode = view::ALL[i];
            controls::set_checked(btn, self.view[side.index()] == mode);
            let show = visible && self.settings.status_views.contains(&mode);
            unsafe {
                ShowWindow(btn, if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    /// 目前分頁的排序欄位與方向
    fn current_sort(&self) -> (usize, bool) {
        self.active_tab().map(|t| (t.sort_col, t.desc)).unwrap_or((0, false))
    }

    /// 「分組方式」子選單：和檔案總管一樣的五種，只在詳細資料檢視分組
    fn group_items(&self) -> Vec<Item<'static>> {
        if self.view[self.active_side().index()] != ViewMode::Details {
            let text = tr!("只能在詳細資料檢視分組", "Grouping works in Details view", "グループ化は詳細表示で使えます");
            return vec![Item::Command { id: id::GROUP_FIRST, text, glyph: None, mark: Mark::None, on: false, enabled: false }];
        }
        let (by, desc) = self.current_grouping();
        let mut items: Vec<Item> = [
            (GroupBy::Name, tr!("名稱", "Name", "名前")),
            (GroupBy::Modified, tr!("修改日期", "Date modified", "更新日時")),
            (GroupBy::Type, tr!("類型", "Type", "種類")),
            (GroupBy::Size, tr!("大小", "Size", "サイズ")),
            (GroupBy::Created, tr!("建立日期", "Date created", "作成日時")),
            (GroupBy::None, tr!("（無）", "(None)", "(なし)")),
        ]
        .into_iter()
        .map(|(g, label)| Item::radio(id::GROUP_FIRST + group_slot(g), label, g == by))
        .collect();
        items.push(Item::Separator);
        let grouped = by != GroupBy::None;
        for (cmd, label, on) in [(id::GROUP_ASC, tr!("遞增", "Ascending", "昇順"), !desc), (id::GROUP_DESC, tr!("遞減", "Descending", "降順"), desc)] {
            items.push(Item::Command { id: cmd, text: label, glyph: None, mark: Mark::Radio, on: on && grouped, enabled: grouped });
        }
        items
    }

    pub(super) fn group_command(&mut self, cmd: u16) {
        let (by, desc) = self.current_grouping();
        let (by, desc) = match cmd {
            id::GROUP_ASC => (by, false),
            id::GROUP_DESC => (by, true),
            _ => match GroupBy::ALL.into_iter().find(|g| id::GROUP_FIRST + group_slot(*g) == cmd) {
                Some(g) => (g, if g == by { desc } else { g.default_desc() }),
                None => return,
            },
        };
        self.set_grouping(by, desc);
    }

    /// 精簡右鍵選單空白處的「檢視」「排序方式」子選單（`view`、`sort`：使用者要不要顯示）
    pub(super) fn compact_submenus(&self, view: bool, sort: bool) -> Box<dyn Fn() -> Vec<Entry>> {
        let current = self.view[self.active_side().index()];
        let (col, desc) = self.current_sort();
        let (hidden, extensions) = (self.show_hidden, self.settings.show_extensions);
        let labels: Vec<String> = view::ALL.iter().map(|m| self.keymap.with_hint(m.label(), feather_core::keymap::Cmd::View(m.digit()), "\t")).collect();
        let grouping = self.group_items();
        Box::new(move || {
            let mut out = Vec::new();
            if view {
                let mut items: Vec<Item> = view::ALL
                    .iter()
                    .zip(labels.iter())
                    .enumerate()
                    .map(|(i, (m, label))| Item::radio(id::VIEW_FIRST + i as u16, label, *m == current).with_glyph(view_glyph(*m)))
                    .collect();
                items.push(Item::Separator);
                items.push(Item::check(id::SHOW_EXTENSIONS, tr!("副檔名", "File name extensions", "ファイル名拡張子"), extensions));
                items.push(Item::check(id::HIDDEN, tr!("隱藏的項目", "Hidden items", "隠し項目"), hidden));
                out.push(menu::submenu(tr!("檢視", "View", "表示"), glyph::VIEW_MEDIUM, &items));
            }
            if sort {
                let items = [
                    Item::radio(id::SORT_NAME, tr!("名稱", "Name", "名前"), col == sorting::COL_NAME),
                    Item::radio(id::SORT_DATE, tr!("修改日期", "Date modified", "更新日時"), col == sorting::COL_MODIFIED),
                    Item::radio(id::SORT_SIZE, tr!("大小", "Size", "サイズ"), col == sorting::COL_SIZE),
                    Item::radio(id::SORT_TYPE, tr!("類型", "Type", "種類"), col == sorting::COL_TYPE),
                    Item::Separator,
                    Item::radio(id::SORT_ASC, tr!("遞增", "Ascending", "昇順"), !desc),
                    Item::radio(id::SORT_DESC, tr!("遞減", "Descending", "降順"), desc),
                ];
                out.push(menu::submenu(tr!("排序方式", "Sort by", "並べ替え項目"), glyph::SORT, &items));
                out.push(menu::submenu(tr!("分組方式", "Group by", "グループで表示"), glyph::VIEW_DETAILS, &grouping));
            }
            out
        })
    }

    pub(super) fn sort_menu(&mut self) {
        self.hide_preview();
        let (col, desc) = self.current_sort();
        let searching = self.active_tab().is_some_and(|t| t.search_mode);
        let relevance = col == sorting::COL_RELEVANCE;
        // 相片資料夾：拍攝日期放在第一層（手機、相機匯入的相片，修改日期常常不準）
        let photos = self.active_tab().is_some_and(|t| t.media && !t.search_mode);
        let taken = Item::radio(id::SORT_TAKEN, tr!("拍攝日期（新的在前）", "Date taken (newest first)", "撮影日時（新しい順）"), col == sorting::COL_TAKEN);
        // 資源回收筒：時間是刪除時間，位置是原本的資料夾
        let recycle = self.active_in_recycle();
        let location = if recycle { tr!("原始位置", "Original location", "元の場所") } else { tr!("所在位置", "Location", "場所") };
        let mut more = vec![Item::radio(id::SORT_LOCATION, location, col == sorting::COL_LOCATION)];
        let mut taken = Some(taken);
        if !photos {
            more.extend(taken.take());
        }
        more.push(Item::radio(id::SORT_DIMENSIONS, tr!("尺寸（大的在前）", "Dimensions (largest first)", "大きさ（大きい順）"), col == sorting::COL_DIMENSIONS));
        more.push(Item::radio(id::SORT_DURATION, tr!("長度（長的在前）", "Length (longest first)", "長さ（長い順）"), col == sorting::COL_DURATION));
        if !recycle {
            // 清單裡有設了狀態、到期日的項目（或正在依它排序）才列出
            let tab = self.active_tab();
            if col == sorting::COL_STATUS || tab.is_some_and(|t| t.entries.iter().any(|e| e.status.is_some())) {
                more.push(Item::radio(id::SORT_STATUS, tr!("狀態", "Status", "状態"), col == sorting::COL_STATUS));
            }
            if col == sorting::COL_DUE || tab.is_some_and(|t| t.entries.iter().any(|e| e.status.is_some_and(|m| m.due().is_some()))) {
                more.push(Item::radio(id::SORT_DUE, tr!("到期日（近的在前）", "Due date (soonest first)", "期限日（近い順）"), col == sorting::COL_DUE));
            }
            more.push(Item::radio(id::SORT_NOTE, tr!("備註", "Notes", "メモ"), col == sorting::COL_NOTE));
        }
        let mut items = Vec::new();
        // 搜尋結果：相關性（檔名完全相同的在前，再來是開頭相同、在詞的開頭出現、中間有出現）
        if searching && !recycle {
            // 最近使用的檔案：分數是使用的先後
            let recent = self.active_tab().is_some_and(|t| t.recent);
            let projects = self.active_tab().is_some_and(|t| t.projects);
            let label = if recent {
                tr!("使用時間（最近的在前）", "Last used (newest first)", "最後に使用した日時（新しい順）")
            } else if projects {
                tr!("到期順序", "Due order", "期限順")
            } else {
                tr!("相關性", "Relevance", "関連度")
            };
            items.push(Item::radio(id::SORT_RELEVANCE, label, relevance));
        }
        items.push(Item::radio(id::SORT_NAME, tr!("名稱", "Name", "名前"), col == sorting::COL_NAME));
        let date = if recycle { tr!("刪除日期（新的在前）", "Date deleted (newest first)", "削除日時（新しい順）") } else { tr!("修改日期（新的在前）", "Date modified (newest first)", "更新日時（新しい順）") };
        items.push(Item::radio(id::SORT_DATE, date, col == sorting::COL_MODIFIED));
        items.extend(taken);
        // 「專案」頁資料夾和檔案混著排，「資料夾一律排在最前面」在這裡沒有作用
        let projects = self.active_tab().is_some_and(|t| t.projects);
        items.extend([
            Item::radio(id::SORT_SIZE, tr!("大小（大的在前）", "Size (largest first)", "サイズ（大きい順）"), col == sorting::COL_SIZE),
            Item::radio(id::SORT_TYPE, tr!("類型", "Type", "種類"), col == sorting::COL_TYPE),
            Item::Submenu { text: tr!("更多選項", "More options", "その他のオプション"), glyph: None, items: more },
            Item::Separator,
            // 相關性沒有方向
            Item::Command { id: id::SORT_ASC, text: tr!("遞增", "Ascending", "昇順"), glyph: None, mark: Mark::Radio, on: !desc && !relevance, enabled: !relevance },
            Item::Command { id: id::SORT_DESC, text: tr!("遞減", "Descending", "降順"), glyph: None, mark: Mark::Radio, on: desc && !relevance, enabled: !relevance },
            Item::Separator,
            Item::Command { id: id::SORT_FOLDERS_ON_TOP, text: tr!("資料夾一律排在最前面", "Keep folders on top", "フォルダーを常に先頭に表示"), glyph: None, mark: Mark::Check, on: self.settings.folders_on_top && !projects, enabled: !projects },
            Item::Separator,
        ]);
        items.push(Item::Submenu { text: tr!("分組方式", "Group by", "グループで表示"), glyph: None, items: self.group_items() });
        if let Some(cmd) = menu::drop_down(self.hwnd, self.sort_btn, &items) {
            if cmd == id::SORT_FOLDERS_ON_TOP {
                self.toggle_folders_on_top();
            } else if (id::GROUP_FIRST..=id::GROUP_DESC).contains(&cmd) {
                self.group_command(cmd);
            } else {
                self.sort_command(cmd);
            }
        }
    }

    /// 排序選單的「資料夾一律排在最前面」：關著時和檔案總管相同（遞增時資料夾在前、遞減時在後）。
    /// 每個分頁都照新的規則重新排好。
    fn toggle_folders_on_top(&mut self) {
        self.change_setting(|s| s.folders_on_top = !s.folders_on_top);
        let on = self.settings.folders_on_top;
        // 顯示中的分頁：保留選取、重畫清單
        for side in [Side::Left, Side::Right] {
            if let Some(t) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) {
                let (col, desc) = (t.sort_col, t.desc);
                self.sort_to(side, col, desc);
            }
        }
        // 其他分頁：直接重排，切換過去時就是新的順序
        let shown: Vec<_> = self.bound.iter().flatten().copied().collect();
        for (id, t) in self.tabs.iter_mut() {
            if !shown.contains(id) && !t.loading {
                t.resort(on);
                t.refilter();
            }
        }
        self.update_chrome();
        self.set_footer(if on {
            tr!("資料夾一律排在最前面", "Folders are always kept on top", "フォルダーは常に先頭に表示されます").into()
        } else {
            tr!("資料夾跟著排序方向：遞增在前、遞減在後（和檔案總管相同）", "Folders follow the sort order: first when ascending, last when descending (like File Explorer)", "フォルダーは並べ替え順に従います。昇順では先頭、降順では末尾です（エクスプローラーと同じ）").into()
        });
    }

    /// 換排序欄位時用那一欄習慣的方向（修改日期、大小從新的、大的開始，同原本的「最新」「大小」快速籤）；
    /// 選目前的欄位不改方向；遞增、遞減只換方向。
    pub(super) fn sort_command(&mut self, cmd: u16) {
        let side = self.active_side();
        let (col, desc) = self.current_sort();
        let pick = |target: usize| if target == col { (col, desc) } else { (target, sorting::default_desc(target)) };
        let (col, desc) = match cmd {
            id::SORT_NAME => pick(sorting::COL_NAME),
            id::SORT_SIZE => pick(sorting::COL_SIZE),
            id::SORT_TYPE => pick(sorting::COL_TYPE),
            id::SORT_DATE => pick(sorting::COL_MODIFIED),
            id::SORT_LOCATION => pick(sorting::COL_LOCATION),
            id::SORT_TAKEN => pick(sorting::COL_TAKEN),
            id::SORT_DIMENSIONS => pick(sorting::COL_DIMENSIONS),
            id::SORT_DURATION => pick(sorting::COL_DURATION),
            id::SORT_NOTE => pick(sorting::COL_NOTE),
            id::SORT_STATUS => pick(sorting::COL_STATUS),
            id::SORT_DUE => pick(sorting::COL_DUE),
            id::SORT_RELEVANCE => (sorting::COL_RELEVANCE, false),
            id::SORT_ASC => (col, false),
            id::SORT_DESC => (col, true),
            _ => return,
        };
        self.sort_to(side, col, desc);
        self.remember_sort(side);
        self.update_chrome();
    }

    /// 資料夾記住的排序；沒有記錄時用這個資料夾的預設
    pub(super) fn sort_for(&self, path: &str) -> (usize, bool) {
        self.views.sort(path).unwrap_or_else(|| default_sort(path))
    }

    /// 使用者改了排序：記在目前的資料夾（搜尋結果不記）
    pub(super) fn remember_sort(&mut self, side: Side) {
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get(&id)) else { return };
        if tab.search_mode || tab.loading || tab.path.is_empty() {
            return;
        }
        let (path, sort) = (tab.path.clone(), (tab.sort_col, tab.desc));
        if !self.views.set_sort(&path, sort, default_sort(&path)) {
            return;
        }
        match write_folder_views(&self.views) {
            Ok(()) => self.set_footer(tr!("已記住這個資料夾的排序", "Sort order remembered for this folder", "このフォルダーの並べ替え順を記憶しました").into()),
            Err(e) => self.set_footer(trf!("排序已切換，但無法儲存資料夾檢視記錄：{e}", "The sort order changed, but the folder view record couldn't be saved: {e}", "並べ替え順は変更されましたが、フォルダー表示のレコードを保存できませんでした: {e}")),
        }
    }

    pub(super) fn view_menu(&mut self) {
        self.hide_preview();
        let current = self.view[self.active_side().index()];
        let labels: Vec<String> = view::ALL.iter().map(|m| self.keymap.with_hint(m.label(), feather_core::keymap::Cmd::View(m.digit()), "\t")).collect();
        let mut items: Vec<Item> = view::ALL
            .iter()
            .zip(labels.iter())
            .enumerate()
            .map(|(i, (m, label))| Item::radio(id::VIEW_FIRST + i as u16, label, *m == current).with_glyph(view_glyph(*m)))
            .collect();
        items.push(Item::Separator);
        let mut show = vec![
            Item::check(id::SHOW_COMPACT, tr!("精簡檢視", "Compact view", "コンパクト表示"), self.settings.compact_rows),
            Item::check(id::SHOW_EXTENSIONS, tr!("副檔名", "File name extensions", "ファイル名拡張子"), self.settings.show_extensions),
            Item::check(id::HIDDEN, tr!("隱藏的項目", "Hidden items", "隠し項目"), self.show_hidden),
        ];
        // 選擇器視窗的大小欄不寫資料夾大小
        let pane_label = self.keymap.with_hint(tr!("預覽窗格", "Preview pane", "プレビューウィンドウ"), feather_core::keymap::Cmd::PreviewPane, "\t");
        if !self.picker_mode() {
            show.push(Item::check(id::SHOW_FOLDER_SIZES, tr!("資料夾大小", "Folder sizes", "フォルダーのサイズ"), self.settings.show_folder_sizes));
            show.push(Item::check(id::PREVIEW_PANE, &pane_label, self.settings.preview_pane));
        }
        show.push(Item::Separator);
        show.push(Item::check(id::SHOW_MEDIA_ICONS, tr!("相片資料夾用大圖示", "Large icons for photo folders", "写真フォルダーでは大アイコンを使う"), self.settings.media_folder_icons));
        items.push(Item::Submenu { text: tr!("顯示", "Show", "表示"), glyph: Some(glyph::HIDDEN), items: show });
        // 文字大小：檔名、欄位、側欄與狀態列的字（存在設定裡，重開後仍有效）
        let size_labels = [tr!("標準", "Standard", "標準"), tr!("大", "Large", "大"), tr!("更大", "Larger", "大きめ"), tr!("最大", "Largest", "最大")];
        let sizes: Vec<String> = TEXT_SIZES.iter().zip(size_labels).map(|(pct, label)| format!("{label}\t{pct}%")).collect();
        items.push(Item::Submenu {
            text: tr!("文字大小", "Text size", "テキストサイズ"),
            glyph: Some(glyph::FONT_SIZE),
            items: sizes.iter().enumerate().map(|(i, label)| Item::radio(id::TEXT_SIZE_FIRST + i as u16, label, self.settings.text_size == TEXT_SIZES[i])).collect(),
        });
        if current == ViewMode::Details && (self.user_name_width() > 0 || self.user_note_width() > 0 || !self.user_column_widths().is_empty()) {
            items.push(Item::Command { id: id::NAME_WIDTH_AUTO, text: tr!("欄寬回到自動", "Reset column widths", "列の幅をリセット"), glyph: None, mark: Mark::None, on: false, enabled: true });
        }
        items.push(Item::Command { id: id::VIEW_APPLY_ALL, text: tr!("套用到所有資料夾", "Apply to all folders", "すべてのフォルダーに適用"), glyph: None, mark: Mark::None, on: false, enabled: true });
        let Some(cmd) = menu::drop_down(self.hwnd, self.view_btn, &items) else { return };
        match cmd {
            id::SHOW_COMPACT => self.toggle_compact(),
            id::SHOW_EXTENSIONS => self.toggle_extensions(),
            id::HIDDEN => self.toggle_hidden(),
            id::SHOW_FOLDER_SIZES => self.change_setting(|s| s.show_folder_sizes = !s.show_folder_sizes),
            id::PREVIEW_PANE => self.toggle_preview_pane(),
            id::SHOW_MEDIA_ICONS => self.toggle_media_icons(),
            c if (id::TEXT_SIZE_FIRST..id::TEXT_SIZE_FIRST + TEXT_SIZES.len() as u16).contains(&c) => self.set_text_size(TEXT_SIZES[(c - id::TEXT_SIZE_FIRST) as usize]),
            id::VIEW_APPLY_ALL => self.apply_view_to_all(),
            id::NAME_WIDTH_AUTO => self.reset_column_widths(),
            c if (id::VIEW_FIRST..id::VIEW_FIRST + 8).contains(&c) => {
                if let Some(mode) = ViewMode::from_digit((c - id::VIEW_FIRST + 1) as u8) {
                    self.set_view_mode(mode);
                }
            }
            _ => {}
        }
    }

    /// 作用中那一欄的檢視模式；記在目前的資料夾（搜尋時記在「搜尋結果」）。
    /// 另一欄顯示同一個資料夾時一起換。
    pub(super) fn set_view_mode(&mut self, mode: ViewMode) {
        let side = self.active_side();
        // 「本機」頁沒有清單可以換檢視
        if self.shows_drives(side) || self.view[side.index()] == mode {
            return;
        }
        let key = self.active_tab().map(|t| if t.search_mode { folderviews::SEARCH_KEY.to_string() } else { t.path.clone() }).unwrap_or_default();
        let searching = key == folderviews::SEARCH_KEY;
        let other = side.other();
        let other_same = self.ws.dual && self.bound[other.index()].and_then(|id| self.tabs.get(&id)).is_some_and(|t| {
            let k = if t.search_mode { folderviews::SEARCH_KEY.to_string() } else { t.path.clone() };
            !key.is_empty() && folderviews::key(&k) == folderviews::key(&key)
        });
        let mut areas = vec![self.layout.panes[side.index()].inflate(self.s(4), self.s(6))];
        if other_same {
            areas.push(self.layout.panes[other.index()].inflate(self.s(4), self.s(6)));
        }
        let _fade = self.crossfade(areas, anim::CROSSFADE_MS);
        // 和這個資料夾的預設（相片資料夾是大圖示）一樣就不必記
        let folder_default = self.active_tab().map(|t| self.folder_default_view(t)).unwrap_or(self.settings.view_mode);
        let changed = self.views.set(&key, mode, folder_default);
        self.view[side.index()] = mode;
        self.sync_status_views();
        self.apply_view_side(side);
        // 分組只在詳細資料檢視
        self.regroup(side);
        if other_same {
            self.sync_view(other);
            self.regroup(other);
        }
        let place = if searching { tr!("搜尋結果", "search results", "検索結果") } else { tr!("這個資料夾", "this folder", "このフォルダー") };
        if !changed {
            self.set_footer(trf!("檢視：{}", "View: {}", "表示：{}", mode.label()));
        } else {
            match write_folder_views(&self.views) {
                Ok(()) => self.set_footer(trf!("檢視：{}（記在{place}）", "View: {} (remembered for {place})", "表示：{}（{place} で記憶）", mode.label())),
                Err(e) => self.set_footer(trf!("檢視已切換，但無法儲存資料夾檢視記錄：{e}", "The view changed, but the folder view record couldn't be saved: {e}", "表示は変更されましたが、フォルダー表示のレコードを保存できませんでした: {e}")),
            }
        }
        for s in [Side::Left, Side::Right] {
            self.refresh_list(s, false);
        }
    }

    /// 「套用到所有資料夾」：目前的檢視變成預設，清掉個別資料夾的記錄；相片資料夾也不再另外用大圖示。
    pub(super) fn apply_view_to_all(&mut self) {
        let mode = self.view[self.active_side().index()];
        if self.views.view_count() > 0 {
            let body = trf!("所有資料夾都會改用「{}」，各資料夾記住的 {} 個檢視會清除。", "Every folder will use “{}”, and the {} views remembered by individual folders will be cleared.", "すべてのフォルダーで「{}」を使用し、個別のフォルダーが記憶している{}件の表示設定は消去されます。", mode.label(), self.views.view_count());
            if !dialog::confirm(self.hwnd, Icon::Info, tr!("套用到所有資料夾？", "Apply to all folders?", "すべてのフォルダーに適用しますか？"), &body, tr!("套用", "Apply", "適用")) {
                return;
            }
        }
        self.views.clear_views();
        let saved_views = write_folder_views(&self.views);
        let mut new = self.settings.clone();
        new.view_mode = mode;
        new.media_folder_icons = false;
        match (write_settings(&new), saved_views) {
            (Ok(()), Ok(())) => {
                self.settings = new;
                self.set_footer(trf!("所有資料夾都改用「{}」", "Every folder now uses “{}”", "すべてのフォルダーで「{}」を使用するようになりました", mode.label()));
            }
            (Err(e), _) | (_, Err(e)) => {
                self.settings = new;
                self.set_footer(trf!("已套用，但無法儲存：{e}", "Applied, but couldn't save: {e}", "適用しましたが、保存できませんでした：{e}"));
            }
        }
        let areas: Vec<_> = (0..if self.ws.dual { 2 } else { 1 }).map(|i| self.layout.panes[i].inflate(self.s(4), self.s(6))).collect();
        let _fade = self.crossfade(areas, anim::CROSSFADE_MS);
        for s in [Side::Left, Side::Right] {
            self.sync_view(s);
            self.refresh_list(s, false);
        }
    }

    fn change_setting(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.clone();
        change(&mut new);
        match write_settings(&new) {
            Ok(()) => self.apply_settings(new),
            Err(e) => self.show_error(&trf!("設定未儲存，保留先前設定：{e}", "Settings weren't saved; the previous settings are kept: {e}", "設定は保存されませんでした。以前の設定が保持されます: {e}")),
        }
    }

    /// 「檢視 › 文字大小」
    pub(super) fn set_text_size(&mut self, pct: u32) {
        if self.settings.text_size != pct {
            self.change_setting(|s| s.text_size = pct);
        }
    }

    pub(super) fn toggle_compact(&mut self) {
        self.change_setting(|s| s.compact_rows = !s.compact_rows);
    }

    pub(super) fn toggle_extensions(&mut self) {
        self.change_setting(|s| s.show_extensions = !s.show_extensions);
    }

    /// 「檢視 › 顯示 › 相片資料夾用大圖示」：沒記住檢視的相片資料夾用大圖示顯示縮圖
    pub(super) fn toggle_media_icons(&mut self) {
        self.change_setting(|s| s.media_folder_icons = !s.media_folder_icons);
        let on = self.settings.media_folder_icons;
        self.set_footer(if on { tr!("相片資料夾會用大圖示顯示縮圖", "Photo folders show thumbnails in large icons", "写真フォルダーでは大きなアイコンでサムネイルを表示").into() } else { tr!("相片資料夾改用預設的檢視", "Photo folders use the default view", "写真フォルダーでは既定の表示を使用").into() });
    }
}

/// 分組方式在命令編號裡的位置
fn group_slot(g: GroupBy) -> u16 {
    GroupBy::ALL.iter().position(|x| *x == g).unwrap_or(0) as u16
}
