//! 屬性欄（拍攝日期、尺寸、長度）：哪些分頁顯示、補上背景讀到的屬性、依這些欄位排序時重新排序。
//! 讀取本身見 win/media.rs。

use super::*;
use crate::win::pane::MediaCols;
use feather_core::media;

impl App {
    /// 這個分頁要顯示哪些屬性欄：相片資料夾（圖片與影片佔一半以上）、依屬性欄排序，或搜尋了拍攝日期（taken:）時。
    /// 拍攝日期與尺寸要有圖片或影片，長度要有影片或音樂；依那一欄排序時一定顯示。
    fn media_cols_for(tab: &Tab) -> MediaCols {
        let sorted = sorting::is_media_col(tab.sort_col);
        let taken_query = tab.search_mode && Query::parse(&tab.query).is_ok_and(|q| !q.taken.is_empty());
        let folder = tab.media && !tab.search_mode;
        if !(folder || sorted || taken_query) {
            return MediaCols::default();
        }
        let (mut visual, mut av) = (false, false);
        for e in tab.entries.iter().filter(|e| !e.is_dir) {
            let ext = paths::extension_lower(&e.name);
            visual |= feather_core::thumbs::is_media_ext(&ext);
            av |= media::is_av_ext(&ext);
            if visual && av {
                break;
            }
        }
        MediaCols {
            taken: visual || tab.sort_col == sorting::COL_TAKEN,
            dims: visual || tab.sort_col == sorting::COL_DIMENSIONS,
            duration: av || tab.sort_col == sorting::COL_DURATION,
        }
    }

    /// 清單的內容換了（換資料夾、重新讀取、一批搜尋結果）：決定要不要顯示屬性欄，補上快取裡已有的屬性
    /// （依屬性欄排序時重新排序），還沒有的排進背景讀取。在設定清單筆數之前呼叫。
    pub(in crate::win) fn media_sync(&mut self, side: Side) {
        let Some(id) = self.bound[side.index()] else { return };
        let folders_on_top = self.settings.folders_on_top;
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let cols = Self::media_cols_for(tab);
        tab.media_cols = cols;
        if cols.any() && !tab.loading && self.media_props.fill(&mut tab.entries) > 0 && sorting::is_media_col(tab.sort_col) {
            tab.resort(folders_on_top);
            tab.refilter();
        }
        // 兩欄一起重排佇列（不需要的資料夾的要求一併丟掉）
        self.media_request();
    }

    /// 把顯示中的分頁裡還沒有屬性的項目排進背景讀取：畫面上的先讀（從最上面看得到的那一列往下，再繞回開頭），
    /// 左欄先、右欄後
    fn media_request(&mut self) {
        let mut order: Vec<(TabId, Vec<usize>)> = Vec::new();
        for side in [Side::Left, Side::Right] {
            if side == Side::Right && !self.ws.dual {
                continue;
            }
            let Some(id) = self.bound[side.index()] else { continue };
            let Some(tab) = self.tabs.get(&id) else { continue };
            if !tab.media_cols.any() || tab.loading {
                continue;
            }
            let n = tab.row_count();
            let top = (send(self.lists[side.index()], LVM_GETTOPINDEX, 0, 0).max(0) as usize).min(n);
            order.push((id, (top..n).chain(0..top).collect()));
        }
        let tabs = &self.tabs;
        let wanted = order.iter().flat_map(|(id, rows)| {
            let tab = tabs.get(id);
            rows.iter().filter_map(move |i| tab.and_then(|t| t.row(*i)))
        });
        self.media_props.request(self.hwnd, wanted);
    }

    /// 收到背景讀到的屬性（合併計時到了）：補進顯示中的分頁。依屬性欄排序時重新排序（保留選取與捲動位置），
    /// 否則只重畫。
    pub(in crate::win) fn merge_media(&mut self) {
        self.media_props.merge_due(self.hwnd);
        let folders_on_top = self.settings.folders_on_top;
        for side in [Side::Left, Side::Right] {
            if side == Side::Right && !self.ws.dual {
                continue;
            }
            let Some(id) = self.bound[side.index()] else { continue };
            let Some(tab) = self.tabs.get_mut(&id) else { continue };
            if !tab.media_cols.any() || tab.loading {
                continue;
            }
            if self.media_props.fill(&mut tab.entries) == 0 {
                continue;
            }
            if sorting::is_media_col(tab.sort_col) {
                let kept = self.keep_view(side);
                if let Some(tab) = self.tabs.get_mut(&id) {
                    tab.resort(folders_on_top);
                    tab.refilter();
                }
                self.restore_view(side, kept);
            } else {
                invalidate(self.lists[side.index()]);
            }
        }
        self.sync_inspector();
    }
}
