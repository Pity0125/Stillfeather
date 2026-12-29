//! 詳細資料檢視的分組：標題列的畫法、按一下與雙擊、方向鍵跳過、分組方式改變時重排。
//! 哪些列是標題由分頁決定（`Tab::header`，見 feather_core::grouping）。

use super::*;
use crate::win::marquee::item_rect;
use crate::win::menu::{self, Item, Mark};
use feather_core::grouping::GroupBy;

/// 標題列右鍵選單
const TOGGLE: u16 = 1;
const EXPAND_ALL: u16 = 2;
const COLLAPSE_ALL: u16 = 3;

thread_local! {
    /// 右鍵按在哪一欄的哪一列標題上（放開時出現選單）
    static HEADER_RCLICK: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

impl App {
    fn bound_tab(&self, side: Side) -> Option<&app::Tab> {
        self.bound[side.index()].and_then(|id| self.tabs.get(&id))
    }

    pub(super) fn grouped(&self, side: Side) -> bool {
        self.bound_tab(side).is_some_and(|t| t.group.is_some())
    }

    /// 這一欄現在該怎麼分組，和記住收合狀態用的資料夾
    fn group_wanted(&self, side: Side) -> (String, Option<(GroupBy, bool)>) {
        let Some(tab) = self.bound_tab(side) else { return (String::new(), None) };
        let key = if tab.search_mode { folderviews::SEARCH_KEY.to_string() } else { tab.path.clone() };
        let group = if self.view[side.index()] == ViewMode::Details && !tab.drives { self.views.group(&key) } else { None };
        (key, group)
    }

    /// 把分頁的分組換成現在該用的。換了資料夾時收合的組全部展開。回傳列是否重排了
    pub(super) fn apply_group(&mut self, side: Side) -> bool {
        let (key, group) = self.group_wanted(side);
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get_mut(&id)) else { return false };
        let mut changed = tab.group != group;
        if tab.group_key != key {
            changed |= !tab.collapsed.is_empty();
            tab.collapsed.clear();
            tab.group_key = key;
        }
        tab.group = group;
        // 依大小分組：算過的資料夾大小直接用上，不必等
        let resized = self.sync_group_sizes(side);
        if changed || resized {
            if let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get_mut(&id)) {
                tab.refilter();
            }
        }
        // 還沒算過的排進背景（含畫面外的）
        if changed && matches!(group, Some((GroupBy::Size, _))) {
            self.sizes_touch(false);
        }
        changed || resized
    }

    /// 清單內容沒換、分組方式或檢視改了：重排列，選取和焦點跟著項目走。回傳是否重排了
    pub(in crate::win) fn regroup(&mut self, side: Side) -> bool {
        let (key, group) = self.group_wanted(side);
        let stale = self.bound_tab(side).is_some_and(|t| t.group != group || (t.group_key != key && !t.collapsed.is_empty()));
        if !stale {
            return false;
        }
        let kept = self.keep_view(side);
        self.apply_group(side);
        self.restore_view(side, kept);
        true
    }

    /// 資料夾大小到了、項目換組之後重排。和 `regroup` 不同：沒有選取時焦點留在原地、不跟著換組的項目跑，
    /// 原本在最上面的清單也留在最上面
    pub(in crate::win) fn regroup_sizes(&mut self, side: Side) -> bool {
        // 先看有沒有資料夾要換組，有才記選取（選了很多項時記一次不便宜）；這一步不動清單的列
        if !self.sync_group_sizes(side) {
            return false;
        }
        let mut kept = self.keep_view(side);
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get_mut(&id)) else { return false };
        tab.refilter();
        if kept.selected.is_empty() {
            kept.focused = None;
        }
        let at_top = kept.top <= 0;
        self.restore_view(side, kept);
        if at_top {
            send(self.lists[side.index()], LVM_ENSUREVISIBLE, 0, 0);
        }
        true
    }

    /// 分組方式選單：記在這個資料夾，兩欄開著同一個資料夾時一起換
    pub(in crate::win) fn set_grouping(&mut self, by: GroupBy, desc: bool) {
        let (key, _) = self.group_wanted(self.active_side());
        if key.is_empty() || !self.views.set_group(&key, (by, desc)) {
            return;
        }
        for side in [Side::Left, Side::Right] {
            if side == Side::Left || self.ws.dual {
                self.regroup(side);
            }
        }
        match app::write_folder_views(&self.views) {
            Ok(()) => self.set_footer(tr!("已記住這個資料夾的分組方式", "Grouping remembered for this folder", "このフォルダーのグループ化を記憶しました").into()),
            Err(e) => self.set_footer(trf!("分組方式已切換，但無法儲存資料夾檢視記錄：{e}", "The grouping changed, but the folder view record couldn't be saved: {e}", "グループ化は変更されましたが、フォルダー表示のレコードを保存できませんでした: {e}")),
        }
    }

    /// 目前分頁選的分組方式（選單打勾用）
    pub(in crate::win) fn current_grouping(&self) -> (GroupBy, bool) {
        self.group_wanted(self.active_side()).1.unwrap_or((GroupBy::None, false))
    }

    /// 要選取或改名的項目在收合的組裡：展開它
    pub(in crate::win) fn reveal_path(&mut self, id: TabId, path: &str) {
        if !self.tabs.get(&id).is_some_and(|t| t.groups.iter().any(|g| g.collapsed)) {
            return;
        }
        let side = self.ws.side_of(id).filter(|s| self.bound[s.index()] == Some(id));
        let kept = side.map(|s| self.keep_view(s));
        let Some(tab) = self.tabs.get_mut(&id) else { return };
        let before = tab.row_count();
        tab.reveal(|e| paths::same_path(&e.full_path(), path));
        if tab.row_count() == before {
            return;
        }
        if let (Some(side), Some(kept)) = (side, kept) {
            self.restore_view(side, kept);
        }
    }

    /// 改收合狀態後重排列
    fn refold(&mut self, side: Side, change: impl FnOnce(&mut app::Tab)) {
        let kept = self.keep_view(side);
        let Some(tab) = self.bound[side.index()].and_then(|id| self.tabs.get_mut(&id)) else { return };
        change(tab);
        tab.refilter();
        self.restore_view(side, kept);
    }

    /// 展開／收合第 `row` 列的那一組，焦點留在標題上
    fn toggle_group(&mut self, side: Side, row: usize) {
        let Some(key) = self.bound_tab(side).and_then(|t| t.header(row)).map(|g| g.key.clone()) else { return };
        self.refold(side, |tab| {
            if !tab.collapsed.remove(&key) {
                tab.collapsed.insert(key);
            }
        });
        let list = self.lists[side.index()];
        set_item_state(list, -1, 0, LVIS_FOCUSED);
        set_item_state(list, row as isize, LVIS_FOCUSED, LVIS_FOCUSED);
        send(list, LVM_SETSELECTIONMARK, 0, row as LPARAM);
    }

    /// 清單上按下滑鼠：按在分組標題列時在這裡處理。箭頭或雙擊＝收合、展開；按名稱＝選整組（Ctrl 加選）
    pub(super) fn group_header_press(&mut self, side: Side, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        if !self.grouped(side) {
            return false;
        }
        let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
        let Some((row, left)) = self.row_at(side, y) else { return false };
        let Some(group) = self.bound_tab(side).and_then(|t| t.header(row)) else { return false };
        let (count, folded) = (group.count, group.collapsed);
        let list = self.lists[side.index()];
        self.blank_click = None;
        unsafe {
            SetFocus(list);
        }
        match msg {
            WM_LBUTTONDBLCLK => self.toggle_group(side, row),
            WM_LBUTTONDOWN if x < left + self.s(26) => self.toggle_group(side, row),
            WM_LBUTTONDOWN => {
                if wparam as u32 & MK_CONTROL == 0 {
                    set_item_state(list, -1, 0, LVIS_SELECTED);
                }
                set_item_state(list, -1, 0, LVIS_FOCUSED);
                if !folded {
                    for i in row + 1..=row + count {
                        set_item_state(list, i as isize, LVIS_SELECTED, LVIS_SELECTED);
                    }
                }
                set_item_state(list, row as isize, LVIS_FOCUSED, LVIS_FOCUSED);
                send(list, LVM_SETSELECTIONMARK, 0, (row + 1) as LPARAM);
                self.selection_changed(side);
            }
            WM_RBUTTONDOWN => HEADER_RCLICK.with(|c| c.set(Some((side.index(), row)))),
            _ => {}
        }
        true
    }

    /// 右鍵放開：標題列的選單
    pub(super) fn group_header_rrelease(&mut self, side: Side, lparam: LPARAM) -> bool {
        let Some((at, row)) = HEADER_RCLICK.with(|c| c.take()) else { return false };
        if at != side.index() {
            return false;
        }
        let mut pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        unsafe {
            ClientToScreen(self.lists[side.index()], &mut pt);
        }
        let Some(folded) = self.bound_tab(side).and_then(|t| t.header(row)).map(|g| g.collapsed) else { return true };
        let item = |id, text| Item::Command { id, text, glyph: None, mark: Mark::None, on: false, enabled: true };
        let toggle = if folded { tr!("展開這個群組", "Expand this group", "このグループを展開") } else { tr!("收合這個群組", "Collapse this group", "このグループを折りたたむ") };
        let items = [
            item(TOGGLE, toggle),
            Item::Separator,
            item(EXPAND_ALL, tr!("展開所有群組", "Expand all groups", "すべてのグループを展開")),
            item(COLLAPSE_ALL, tr!("收合所有群組", "Collapse all groups", "すべてのグループを折りたたむ")),
        ];
        match menu::popup_at(self.hwnd, pt, &items) {
            Some(TOGGLE) => self.toggle_group(side, row),
            Some(EXPAND_ALL) => self.refold(side, |tab| tab.collapsed.clear()),
            Some(COLLAPSE_ALL) => self.refold(side, |tab| tab.collapsed = tab.groups.iter().map(|g| g.key.clone()).collect()),
            _ => {}
        }
        true
    }

    /// 選取裡的標題列取消掉
    pub(super) fn deselect_headers(&self, side: Side) {
        let Some(tab) = self.bound_tab(side).filter(|t| t.group.is_some()) else { return };
        let list = self.lists[side.index()];
        for g in &tab.groups {
            if send(list, LVM_GETITEMSTATE, g.row, LVIS_SELECTED as LPARAM) as u32 & LVIS_SELECTED != 0 {
                set_item_state(list, g.row as isize, 0, LVIS_SELECTED);
            }
        }
    }

    /// 方向鍵停在標題列上：往同一個方向走到項目，選取照 Shift、Ctrl 的意思跟過去
    pub(super) fn skip_group_header(&mut self, side: Side, key: u16) {
        let list = self.lists[side.index()];
        let focused = next_item(list, -1, LVNI_FOCUSED);
        if focused < 0 {
            return;
        }
        let Some(tab) = self.bound_tab(side) else { return };
        if tab.header(focused as usize).is_none() {
            return;
        }
        let up = matches!(key as u32, VK_UP | VK_PRIOR | VK_END);
        // 全部收合時沒有項目可走：焦點留在標題上
        let Some(target) = tab.item_beside(focused as usize, up) else { return };
        if !key_down(VK_CONTROL) {
            let single = unsafe { GetWindowLongPtrW(list, GWL_STYLE) } as u32 & LVS_SINGLESEL != 0;
            let mark = send(list, LVM_GETSELECTIONMARK, 0, 0);
            set_item_state(list, -1, 0, LVIS_SELECTED);
            if key_down(VK_SHIFT) && !single && mark >= 0 {
                let (a, b) = ((mark as usize).min(target), (mark as usize).max(target));
                for i in (a..=b).filter(|&i| tab.row(i).is_some()) {
                    set_item_state(list, i as isize, LVIS_SELECTED, LVIS_SELECTED);
                }
            } else {
                set_item_state(list, target as isize, LVIS_SELECTED, LVIS_SELECTED);
                send(list, LVM_SETSELECTIONMARK, 0, target as LPARAM);
            }
        }
        set_item_state(list, target as isize, LVIS_FOCUSED, LVIS_FOCUSED);
        // 往上走時連標題一起露出來
        if up && target > 0 && tab.header(target - 1).is_some() {
            send(list, LVM_ENSUREVISIBLE, target - 1, 0);
        }
        send(list, LVM_ENSUREVISIBLE, target, 0);
        self.selection_changed(side);
    }

    /// 第 `index` 列是分組標題時畫出來（整列寬：箭頭、名稱、數量、一條細線），回傳 true
    pub(super) fn draw_group_header(&self, side: Side, hdc: HDC, index: usize) -> bool {
        let Some(group) = self.bound_tab(side).and_then(|t| t.header(index)) else { return false };
        let list = self.lists[side.index()];
        let Some(b) = item_rect(list, index, LVIR_BOUNDS) else { return true };
        let p = self.theme.pal;
        let right = client_rect(list).right;
        theme::fill(hdc, &RECT { left: 0, top: b.top, right: right.max(b.right), bottom: b.bottom }, p.surface);
        if self.list_hot[side.index()] == Some(index) {
            let r = RECT { left: b.left.max(0) + self.s(2), top: b.top + 1, right: right - self.s(2), bottom: b.bottom - 1 };
            theme::round_rect(hdc, &r, self.s(12), Some(p.hover), None);
        }
        let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let chevron = if group.collapsed { glyph::CHEVRON_RIGHT } else { glyph::SORT_DOWN };
        let at = |left: i32| RECT { left, top: b.top, right, bottom: b.bottom };
        theme::draw_text(hdc, &chevron.to_string(), &at(b.left + self.s(10)), self.theme.fonts.body_icon_small, p.muted, flags);
        let mut x = b.left + self.s(28);
        theme::draw_text(hdc, &group.label, &at(x), self.theme.fonts.body_bold, p.ink, flags);
        x += theme::text_width(hdc, &group.label, self.theme.fonts.body_bold) + self.s(6);
        let count = format!("({})", feather_core::format::group_digits(group.count as u64));
        theme::draw_text(hdc, &count, &at(x), self.theme.fonts.body, p.muted, flags);
        x += theme::text_width(hdc, &count, self.theme.fonts.body) + self.s(10);
        let mid = (b.top + b.bottom) / 2;
        if right - self.s(12) > x {
            theme::fill(hdc, &RECT { left: x, top: mid, right: right - self.s(12), bottom: mid + 1 }, theme::blend(p.ink, p.surface, 0.14));
        }
        true
    }
}
