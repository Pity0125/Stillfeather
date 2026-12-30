//! 右側的預覽窗格：開關，以及跟著作用中那一欄的選取決定要顯示什麼（畫面和載入見 inspector.rs）。

use super::*;
use crate::win::inspector::{Row, Source, View};
use crate::win::theme::glyph;
use feather_core::media;
use feather_core::recyclebin;
use feather_core::settings::PaneItem;

impl App {
    /// 預覽窗格開關（右上角按鈕、Alt+P、「檢視 › 顯示」）；選擇器沒有窗格
    pub(in crate::win) fn toggle_preview_pane(&mut self) {
        if self.picker_mode() {
            return;
        }
        let mut settings = self.settings.clone();
        settings.preview_pane = !settings.preview_pane;
        // 存不進設定檔時照樣開關，只是下次開啟回到原本的樣子
        if let Err(e) = write_settings(&settings) {
            self.set_footer(trf!("布局未儲存：{e}", "The layout wasn't saved: {e}", "レイアウトが保存されませんでした: {e}"));
        }
        let _fade = self.crossfade_layout(vec![client_rect(self.hwnd)], anim::CROSSFADE_MS);
        self.settings = settings;
        controls::set_checked(self.pane_btn, self.settings.preview_pane);
        self.relayout();
        self.sync_inspector();
        if self.settings.preview_pane && self.layout.inspector.width() <= 0 {
            self.set_footer(tr!("視窗太窄，放不下預覽窗格：把視窗拉寬就會出現", "The window is too narrow for the preview pane. Widen it to see the pane.", "ウィンドウが狭すぎてプレビューペインを表示できません。ペインを表示するにはウィンドウを広げてください。").into());
        }
    }

    /// 窗格跟上作用中那一欄的選取。內容沒變時不重新載入，可以常常呼叫
    pub(in crate::win) fn sync_inspector(&mut self) {
        if self.layout.inspector.width() <= 0 {
            self.inspector.show(View::Empty, Source::None);
            return;
        }
        let (view, source) = self.inspector_subject(self.active_side());
        self.inspector.show(view, source);
    }

    fn inspector_subject(&mut self, side: Side) -> (View, Source) {
        // 「本機」頁選到的磁碟
        if let Some(info) = self.drive_footer(side) {
            return (View::Summary { mark: self.drive_mark(side), title: info.title, detail: info.detail }, Source::None);
        }
        let count = self.selected_count(side);
        if count == 0 {
            return (View::Empty, Source::None);
        }
        if count > 1 {
            let title = trn!(count; "已選取 {} 個項目", "{} item selected", "{} items selected", "{} 件を選択中", group_digits(count as u64));
            let detail = if self.active_in_network() { String::new() } else { self.selection_detail(side, count) };
            return (View::Summary { mark: glyph::SELECT_ALL, title, detail }, Source::None);
        }
        let Some(e) = self.selected_entries(side).into_iter().next() else { return (View::Empty, Source::None) };
        // 「網路」上的電腦和裝置沒有可以看的內容（要連到那台機器才有）
        let network = paths::is_network_listing_dir(&e.dir);
        let target = self.quicklook_target(side);
        let rows = self.inspector_rows(&e, target.as_ref().map(|t| t.path.as_str()), network);
        let content = !self.settings.preview_pane_hidden.contains(&PaneItem::Content);
        let source = match target {
            Some(target) if content => Source::Preview { target, stamp: (e.size, e.modified) },
            target => Source::Icon { path: target.map(|t| t.path).unwrap_or_default(), is_dir: e.is_dir || network },
        };
        (View::Item { name: e.name, rows }, source)
    }

    /// 窗格的資訊列：設定裡勾選的、而且這個項目有的
    fn inspector_rows(&mut self, e: &Entry, data: Option<&str>, network: bool) -> Vec<Row> {
        let hidden = self.settings.preview_pane_hidden.clone();
        let on = |item: PaneItem| !hidden.contains(&item);
        let recycle = self.active_in_recycle();
        let mut rows: Vec<Row> = Vec::new();
        let mut row = |label: &'static str, value: String, wrap: bool| {
            if !value.is_empty() {
                rows.push(Row { label, value, wrap });
            }
        };
        if on(PaneItem::Type) {
            row(tr!("類型", "Type", "種類"), e.type_label(), false);
        }
        if on(PaneItem::Size) && !network {
            // 資源回收筒的資料夾：大小用刪除時記下的
            let size = if !e.is_dir || (recycle && e.size > 0) { Some(format_size(Some(e.size))) } else { self.folder_size_text(e) };
            row(tr!("大小", "Size", "サイズ"), size.unwrap_or_default(), false);
        }
        if on(PaneItem::Modified) && e.modified != 0 {
            let label = if recycle { tr!("刪除日期", "Deleted", "削除日時") } else { tr!("修改日期", "Modified", "更新日時") };
            row(label, format_filetime(e.modified), false);
        }
        // 建立日期、尺寸等要讀檔案：資源回收筒和「網路」的項目不讀
        let file = data.filter(|_| !recycle && !network);
        if on(PaneItem::Created) {
            if let Some(t) = file.and_then(|p| self.inspector.created(p)) {
                row(tr!("建立日期", "Created", "作成日時"), format_filetime(t), false);
            }
        }
        let wants_media = [PaneItem::Dimensions, PaneItem::Duration, PaneItem::Taken].into_iter().any(on);
        if wants_media && file.is_some() && media::wants(e) {
            let known = e.media.clone().or_else(|| self.media_props.lookup(e)).or_else(|| self.inspector.media.lookup(e));
            match known {
                Some(m) => {
                    if on(PaneItem::Dimensions) {
                        row(tr!("尺寸", "Dimensions", "大きさ"), media::format_dimensions(&m), false);
                    }
                    if on(PaneItem::Duration) {
                        row(tr!("長度", "Length", "長さ"), media::format_duration(&m), false);
                    }
                    if let Some(t) = m.taken().filter(|_| on(PaneItem::Taken)) {
                        row(tr!("拍攝日期", "Date taken", "撮影日時"), format_filetime(t), false);
                    }
                }
                None => {
                    let hwnd = self.inspector.hwnd;
                    self.inspector.media.request(hwnd, std::iter::once(e));
                }
            }
        }
        if on(PaneItem::Location) && !network {
            let dir = if recycle { recyclebin::shown_dir(&e.dir).to_string() } else { paths::friendly(&e.dir) };
            row(tr!("位置", "Location", "場所"), dir, true);
        }
        if on(PaneItem::Status) {
            if let Some(mark) = e.status {
                row(tr!("狀態", "Status", "状態"), feather_core::status::summary_with_date(mark, local_today()), true);
            }
        }
        if on(PaneItem::Note) {
            if let Some(note) = &e.note {
                row(tr!("備註", "Note", "メモ"), note.to_string(), true);
            }
        }
        rows
    }
}
