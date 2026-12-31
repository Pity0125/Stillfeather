//! 左側樹狀導覽：大標籤（常用位置、使用者自己新增的標籤、磁碟）與底下的資料夾。展開時才在背景讀取子資料夾，
//! 收合後釋放；磁碟清單依 Windows 裝置通知更新，沒有閒置輪詢。
//!
//! 點大標籤的標題收起或展開（記在設定檔），平常不顯示展開箭頭，收起來時標題後面有「›」；
//! 按住標題拖曳可以調整順序（順序見 feather_core::sidebar）；
//! 在標題或側欄的空白處按右鍵可以新增標籤，自訂標籤可以改名、刪除。把資料夾拖到標籤上就放進那個標籤。
//! 側欄可以收合成只剩圖示（見 tree/rail.rs）。

mod rail;
pub(super) use rail::{paint_place_sample, paint_size_sample, rail_width};

use super::app::{self, id, App, NavKind, Node, NodeKind, WorkerMsg, WM_APP_TREE_RESET};
use super::anim;
use super::shellmenu::{self, Cmd, Part, Pick};
use super::shellworker::Source;

/// 側欄的 Windows 右鍵選單中藏起來的項目：Stillfeather 已有的命令，以及在側欄無法使用的「重新命名」。
const TREE_HIDDEN_VERBS: &[&str] = &["open", "explore", "opennewwindow", "opennewprocess", "opennewtab", "rename", "properties", "copyaspath", "cut", "copy", "delete", "powershell", "pintostartscreen", "unpinfromstartscreen", "startpin", "startunpin"];
use super::clipboard;
use super::fileops;
use super::dropmenu::RegKey;
use super::placeicons;
use super::settings_dialog;
use super::fs::{self, FolderListing, FsError};
use super::sys::*;
use super::theme::{self, glyph};
use super::util::*;
use feather_core::paths;
use feather_core::sidebar::{self, free_label, split_drive_letter, FreeLabel, Section};
use feather_core::typeahead;
use feather_core::watch::{self, Step};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub(super) const FAVORITES_KEY: &str = "::favorites";
/// 側欄「最近使用的檔案」節點的 path（不是真的路徑）
pub(super) const RECENT_KEY: &str = "::recent";
/// 側欄「專案」（設了狀態的項目，見 app/projects.rs）
pub(super) const PROJECTS_KEY: &str = "::projects";

fn projects_label() -> &'static str {
    tr!("專案", "Projects", "プロジェクト")
}

fn projects_node() -> Node {
    Node { path: PROJECTS_KEY.into(), kind: NodeKind::Projects, loaded: true, token: 0 }
}
/// 側欄「資源回收筒」節點的 path（不是真的路徑）
pub(super) const RECYCLE_KEY: &str = "::recycle";
const BOOKMARK_MOVE: u16 = 450;
const PLACE_REMOVE: u16 = 451;
/// 樹狀圖偵測到用左鍵拖曳項目（TVN_FIRST - 56）
const TVN_BEGINDRAGW: u32 = 0u32.wrapping_sub(456);
const DRIVES_KEY: &str = "::drives";
/// 自訂標籤標題節點的路徑：後面接 `BookmarkGroups` 的索引
pub(super) const GROUP_PREFIX: &str = "::bookmark-group/";

/// 在側欄拖曳資料夾：放進某個大標籤的某個位置（釘選，或把已經釘選的搬過去、換順序）。
/// 樹狀圖偵測到拖曳（TVN_BEGINDRAG）時開始，在側欄裡由側欄自己追蹤滑鼠，不是 OLE 拖放：
/// 在側欄裡放開只會調整釘選，不會搬動真的資料夾。拖出側欄就改成一般的拖放（[`App::drag_out`]），
/// 可以把這個資料夾複製或移動到清單、檔案總管、桌面或其他程式（同檔案總管的瀏覽窗格）；又拖回側欄時繼續調整釘選。
pub(super) struct PinDrag {
    path: String,
    /// 側欄上顯示的名稱（狀態列的訊息用）
    label: String,
    /// 放開後會放到哪裡（None：不在可以放的地方，或就是原來的位置）
    target: Option<PinTarget>,
    /// 停在常用位置另一個釘選的中段（那一列）：放開是兩個組成新標籤
    merge: Option<HTREEITEM>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PinTarget {
    /// 自訂標籤的索引；None 是「常用位置」
    group: Option<usize>,
    /// 這個標籤裡的第幾個縫（usize::MAX：最後面）
    slot: usize,
    /// 畫插入線的高度（放到收起來的標籤時是 None，改成標示標題）
    y: Option<i32>,
    /// 收起來的標籤的標題
    header: HTREEITEM,
}

/// 側欄大標籤的拖曳排序：按住標題、移動超過拖曳距離後開始，放開時移到最近的縫
pub(super) struct SectionDrag {
    item: HTREEITEM,
    /// 第幾個大標籤（由上到下）
    from: usize,
    start: POINT,
    active: bool,
    /// 要放進第幾個縫（0 是最上面）
    slot: Option<usize>,
}

/// 緊湊排列時每一層的縮排（也是展開箭頭的寬度）：圖示的左緣剛好對齊標籤標題
const COMPACT_INDENT: i32 = 14;
/// 側欄的列高與文字上下的留白（邏輯像素）：平常、緊湊排列
const ROW: (i32, i32) = (36, 16);
const COMPACT_ROW: (i32, i32) = (28, 8);

/// 比對箭頭檢查結果用的路徑鍵（不分大小寫、不管結尾的反斜線）
fn arrow_key(path: &str) -> String {
    paths::trim_end_sep(path).to_lowercase()
}

impl App {
    pub(super) fn create_tree(&mut self) -> HWND {
        let class = wide("SysTreeView32");
        let name = wide(tr!("資料夾樹狀導覽", "Folder tree", "フォルダーツリー"));
        let tree = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                name.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS | TVS_HASBUTTONS | TVS_SHOWSELALWAYS | TVS_TRACKSELECT | TVS_FULLROWSELECT | TVS_NOHSCROLL,
                0,
                0,
                10,
                10,
                self.hwnd,
                id::TREE as HMENU,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        let ex = TVS_EX_DOUBLEBUFFER;
        send(tree, TVM_SETEXTENDEDSTYLE, ex, ex as LPARAM);
        send(tree, TVM_SETIMAGELIST, TVSIL_NORMAL, self.icons.tree);
        self.tree_indent_extra = send(tree, TVM_GETINDENT, 0, 0) as i32 - self.icons.tree_slot;
        unsafe {
            // 拖放改由 OLE 拖放目標處理（dragdrop.rs）：放進資料夾或釘選成常用位置
            (comctl().set_window_subclass)(tree, tree_subclass, 0, 0);
        }
        tree
    }

    /// 「側欄緊湊排列」開著（收合成圖示列時用不到）
    fn tree_compact(&self) -> bool {
        self.settings.sidebar_compact && !self.rail()
    }

    /// 開啟時：建樹、選取目前資料夾那時樹還沒有大小，會捲過頭。回到最上面，選取的那一列看不到才捲過去
    pub(super) fn tree_from_top(&self) {
        let first = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0);
        if first != 0 && !self.rail() {
            send(self.tree, TVM_SELECTITEM, TVGN_FIRSTVISIBLE, first);
            let selected = send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0);
            if selected != 0 {
                send(self.tree, TVM_ENSUREVISIBLE, 0, selected);
            }
        }
    }

    pub(super) fn style_tree(&mut self) {
        let p = self.theme.pal;
        // 樹狀圖底色跟著側欄卡片。
        theme::apply_explorer_theme(self.tree, theme::is_dark_color(p.sidebar));
        send(self.tree, TVM_SETBKCOLOR, 0, p.sidebar as LPARAM);
        send(self.tree, TVM_SETTEXTCOLOR, 0, p.sidebar_ink as LPARAM);
        send(self.tree, TVM_SETLINECOLOR, 0, p.sidebar_muted as LPARAM);
        // 列高至少容得下內容文字（文字調大時跟著加高）；收合時跟著圖示大小
        let compact = self.tree_compact();
        let (row_h, room) = if compact { COMPACT_ROW } else { ROW };
        // 圖示放大時也跟著加高
        let item_h = if self.rail() { self.rail_row_height() } else { self.s(row_h).max(self.theme.fonts.body_height + self.s(room)).max(self.icons.tree_slot + self.s(room / 2)) };
        send(self.tree, TVM_SETITEMHEIGHT, item_h as usize, 0);
        // 「側欄緊湊排列」：列高較矮，每一層只縮排一點，展開箭頭緊貼圖示（像檔案總管）
        // 圖示放大時縮排不變（樹狀圖自己會跟著圖示加寬）
        let indent = if compact { self.s(COMPACT_INDENT) } else { self.s(crate::win::icons::TREE_SLOT) + self.tree_indent_extra };
        send(self.tree, TVM_SETINDENT, indent.max(0) as usize, 0);
        // 收合時名稱用自己的提示框（rail_hover），關掉樹狀圖內建的那一個
        unsafe {
            let style = GetWindowLongPtrW(self.tree, GWL_STYLE);
            let tips = TVS_NOTOOLTIPS as isize;
            let want = if self.rail() { style | tips } else { style & !tips };
            if want != style {
                SetWindowLongPtrW(self.tree, GWL_STYLE, want);
            }
        }
        self.fit_rail_rows();
        invalidate(self.tree);
    }

    fn insert_node(&mut self, parent: HTREEITEM, text: &str, image: i32, children: bool, bold: bool, node: Node) -> HTREEITEM {
        self.insert_node_after(parent, TVI_LAST, text, image, children, bold, node)
    }

    /// 插在 `after` 之後（TVI_FIRST 表示最前面）。
    #[allow(clippy::too_many_arguments)]
    fn insert_node_after(&mut self, parent: HTREEITEM, after: HTREEITEM, text: &str, image: i32, children: bool, bold: bool, node: Node) -> HTREEITEM {
        let mut t = wide(text);
        let ins = TVINSERTSTRUCTW {
            hParent: parent,
            hInsertAfter: after,
            item: TVITEMW {
                mask: TVIF_TEXT | TVIF_IMAGE | TVIF_SELECTEDIMAGE | TVIF_CHILDREN | TVIF_STATE,
                hItem: 0,
                state: if bold { TVIS_BOLD } else { 0 },
                stateMask: TVIS_BOLD,
                pszText: t.as_mut_ptr(),
                cchTextMax: 0,
                iImage: image,
                iSelectedImage: image,
                cChildren: children as i32,
                lParam: 0,
            },
            _ex: [0; 24],
        };
        let item = send_ptr(self.tree, TVM_INSERTITEMW, 0, &ins);
        if item != 0 {
            self.nodes.insert(item, node);
        }
        item
    }

    fn info_node(&mut self, parent: HTREEITEM, text: &str) {
        let blank = self.icons.tree_blank;
        self.insert_node(parent, text, blank, false, false, Node { path: String::new(), kind: NodeKind::Info, loaded: true, token: 0 });
    }

    fn root_by_key(&self, key: &str) -> Option<HTREEITEM> {
        self.nodes.iter().find(|(_, n)| n.kind == NodeKind::Header && n.path == key).map(|(h, _)| *h)
    }

    fn children_of(&self, item: HTREEITEM) -> Vec<HTREEITEM> {
        let mut out = Vec::new();
        let mut child = send(self.tree, TVM_GETNEXTITEM, TVGN_CHILD, item);
        while child != 0 {
            out.push(child);
            child = send(self.tree, TVM_GETNEXTITEM, TVGN_NEXT, child);
        }
        out
    }

    fn delete_children(&mut self, item: HTREEITEM) {
        for c in self.children_of(item) {
            send(self.tree, TVM_DELETEITEM, 0, c);
            self.forget_subtree(c);
        }
    }

    /// TVN_DELETEITEM 也會移除，這裡保險再清一次（被刪除的節點不再使用）。
    fn forget_subtree(&mut self, item: HTREEITEM) {
        self.nodes.remove(&item);
    }

    fn set_has_children(&self, item: HTREEITEM, has: bool) {
        let tv = TVITEMW {
            mask: TVIF_CHILDREN | TVIF_HANDLE,
            hItem: item,
            state: 0,
            stateMask: 0,
            pszText: std::ptr::null_mut(),
            cchTextMax: 0,
            iImage: 0,
            iSelectedImage: 0,
            cChildren: has as i32,
            lParam: 0,
        };
        send_ptr(self.tree, TVM_SETITEMW, 0, &tv);
        // 只改箭頭時那一列不一定重畫
        if let Some(r) = self.tree_row_rect(item) {
            unsafe {
                InvalidateRect(self.tree, &r, 0);
            }
        }
    }

    fn insert_header(&mut self, text: &str, key: String) -> HTREEITEM {
        let blank = self.icons.tree_blank;
        self.insert_node(TVI_ROOT, text, blank, true, true, Node { path: key, kind: NodeKind::Header, loaded: true, token: 0 })
    }

    /// 釘選項目在側欄上的名稱：磁碟根目錄和磁碟清單一樣
    pub(super) fn favorite_label(&self, path: &str) -> String {
        if paths::is_drive_root(path) {
            self.location_title(path)
        } else {
            pin_label(path)
        }
    }

    /// 重建整棵樹：照設定的順序放大標籤——常用位置（內建的資料夾與沒放進標籤的釘選）、自訂標籤、磁碟。
    pub(super) fn build_tree(&mut self) {
        send(self.tree, TVM_DELETEITEM, 0, TVI_ROOT);
        self.nodes.clear();
        self.tree_leaves.clear();
        self.tree_fx.clear();
        self.tree_top = 0;
        // 拖曳標籤或資料夾到一半側欄重建了（例如另一個視窗改了設定）：取消拖曳、放開滑鼠
        self.cancel_section_drag();
        self.cancel_pin_drag();
        let folder = self.icons.tree_blank;
        let favorites = self.settings.favorites.clone();
        let groups = self.settings.bookmark_groups.clone();
        let in_group = |p: &str| groups.iter().position(|(_, members)| members.iter().any(|m| paths::eq_ignore_case(m, p)));
        // 收合時子資料夾不展開
        let open = !self.rail();
        for section in self.settings.sidebar_sections() {
            let header = match section {
                Section::Favorites => {
                    let fav = self.insert_header(tr!("常用位置", "Favorites", "お気に入り"), FAVORITES_KEY.into());
                    // 最近使用的檔案：Windows 自己的最近清單（任何程式開過的檔案），放在常用位置的最前面
                    self.insert_node(fav, tr!("最近使用的檔案", "Recent files", "最近使用したファイル"), folder, false, false, Node { path: RECENT_KEY.into(), kind: NodeKind::Recent, loaded: true, token: 0 });
                    // 專案：有項目設了狀態才出現（之後的增減見 sync_projects_node）
                    if !self.note_store.statuses.live_is_empty() {
                        self.insert_node(fav, projects_label(), folder, false, false, projects_node());
                    }
                    // 使用者、桌面、文件…也是一般的釘選（第一次開啟時加進設定檔，見 default_pin_paths），可以拖曳、取消釘選
                    for p in favorites.iter().filter(|p| in_group(p).is_none()) {
                        let label = self.favorite_label(p);
                        self.insert_node(fav, &label, folder, open, false, Node { path: p.clone(), kind: NodeKind::Favorite { custom: true }, loaded: false, token: 0 });
                    }
                    // 資源回收筒放在常用位置的最後面（當作選取視窗時不給選裡面的東西）
                    if !self.picker_mode() {
                        self.insert_node(fav, tr!("資源回收筒", "Recycle Bin", "ごみ箱"), folder, false, false, Node { path: RECYCLE_KEY.into(), kind: NodeKind::Recycle, loaded: true, token: 0 });
                    }
                    fav
                }
                Section::Group(i) => {
                    let Some((name, _)) = groups.get(i) else { continue };
                    let node = self.insert_header(name, format!("{GROUP_PREFIX}{i}"));
                    let mut any = false;
                    for p in favorites.iter().filter(|p| in_group(p) == Some(i)) {
                        let label = self.favorite_label(p);
                        self.insert_node(node, &label, folder, open, false, Node { path: p.clone(), kind: NodeKind::Favorite { custom: true }, loaded: false, token: 0 });
                        any = true;
                    }
                    if !any && open {
                        // 空的標籤：提示怎麼放資料夾進來（拖放到這一行也算放進這個標籤）
                        self.info_node(node, tr!("把資料夾拖到這裡", "Drag folders here", "フォルダーをここにドラッグ"));
                    }
                    node
                }
                Section::Drives => {
                    let drives = self.insert_header(tr!("磁碟", "Drives", "ドライブ"), DRIVES_KEY.into());
                    self.fill_drives(drives);
                    drives
                }
            };
            if !self.settings.is_collapsed(section) {
                send(self.tree, TVM_EXPAND, TVE_EXPAND, header);
            }
        }
        // 磁碟的用量條（插拔隨身碟後側欄也會重建）
        self.refresh_drive_space(true);
        self.resync_sidebar_selection();
        self.fit_rail_rows();
        self.bar_reset(super::scrollbar::TREE_BAR);
        self.probe_root_arrows();
    }

    /// 第一個項目設了狀態時在「最近使用的檔案」下面加上「專案」，全部清掉時拿掉。只動這一列：
    /// 展開的資料夾和捲動位置照舊
    pub(super) fn sync_projects_node(&mut self) {
        if self.tree == 0 {
            return;
        }
        let want = !self.note_store.statuses.live_is_empty();
        let has = self.nodes.iter().find(|(_, n)| n.kind == NodeKind::Projects).map(|(h, _)| *h);
        match has {
            Some(item) if !want => {
                send(self.tree, TVM_DELETEITEM, 0, item);
                self.nodes.remove(&item);
            }
            None if want => {
                let Some(recent) = self.nodes.iter().find(|(_, n)| n.kind == NodeKind::Recent).map(|(h, _)| *h) else { return };
                let fav = send(self.tree, TVM_GETNEXTITEM, TVGN_PARENT, recent) as HTREEITEM;
                let blank = self.icons.tree_blank;
                self.insert_node_after(fav, recent, projects_label(), blank, false, false, projects_node());
            }
            _ => return,
        }
        self.resync_sidebar_selection();
        self.fit_rail_rows();
        self.bar_reset(super::scrollbar::TREE_BAR);
        invalidate(self.tree);
    }

    /// 釘選的資料夾和磁碟：裡面沒有子資料夾的不畫展開箭頭
    fn probe_root_arrows(&self) {
        let paths = self.nodes.values().filter(|n| matches!(n.kind, NodeKind::Favorite { .. } | NodeKind::Drive)).map(|n| n.path.clone()).collect();
        self.probe_arrows(paths);
    }

    /// 檔案作業之後：原本沒有子資料夾的可能有了，重查沒畫箭頭的節點
    pub(super) fn recheck_leaf_arrows(&self) {
        let paths = self.tree_leaves.iter().filter_map(|h| self.nodes.get(h)).map(|n| n.path.clone()).collect();
        self.probe_arrows(paths);
    }

    /// 在背景查這些資料夾有沒有子資料夾（結果交給 `on_tree_arrows`）。收合成圖示列時沒有箭頭，不用查
    fn probe_arrows(&self, paths: Vec<String>) {
        if paths.is_empty() || self.rail() {
            return;
        }
        let show_hidden = self.show_hidden;
        std::thread::spawn(move || {
            let mut todo: VecDeque<String> = paths.into();
            let found = fs::probe_child_folders(&mut todo, show_hidden, None);
            app::post(WorkerMsg::TreeArrows { show_hidden, found });
        });
    }

    pub(super) fn on_tree_arrows(&mut self, show_hidden: bool, found: Vec<(String, bool)>) {
        // 查的途中切換了「隱藏的項目」：那次重建會重查
        if show_hidden == self.show_hidden && !found.is_empty() {
            self.apply_arrows(&found.iter().map(|(p, has)| (arrow_key(p), *has)).collect());
        }
    }

    /// 剛讀過 `path` 的內容：側欄裡這個資料夾的箭頭跟著有沒有子資料夾
    pub(super) fn note_tree_folder(&mut self, path: &str, has: bool) {
        self.apply_arrows(&HashMap::from([(arrow_key(path), has)]));
    }

    fn apply_arrows(&mut self, found: &HashMap<String, bool>) {
        if self.rail() {
            return;
        }
        let targets: Vec<(HTREEITEM, bool, bool)> = self
            .nodes
            .iter()
            .filter(|(_, n)| matches!(n.kind, NodeKind::Folder | NodeKind::Favorite { .. } | NodeKind::Drive))
            .filter_map(|(h, n)| found.get(&arrow_key(&n.path)).map(|has| (*h, *has, n.loaded)))
            .collect();
        for (item, has, loaded) in targets {
            if loaded {
                // 展開過、當時是空的，現在有子資料夾了：放回箭頭，展開時重讀
                if has && self.children_of(item).is_empty() {
                    self.reset_tree_node(item);
                }
            } else if has {
                // 只放回自己拿掉的（連結資料夾本來就沒有箭頭）
                if self.tree_leaves.remove(&item) {
                    self.set_has_children(item, true);
                }
            } else if self.has_arrow(item) {
                self.set_has_children(item, false);
                self.tree_leaves.insert(item);
            }
        }
    }

    fn has_arrow(&self, item: HTREEITEM) -> bool {
        let mut it: TVITEMW = unsafe { std::mem::zeroed() };
        it.mask = TVIF_CHILDREN | TVIF_HANDLE;
        it.hItem = item;
        send(self.tree, TVM_GETITEMW, 0, &mut it as *mut TVITEMW as LPARAM) != 0 && it.cChildren != 0
    }

    /// 側欄反白跟著目前的資料夾：清單、路徑列、切換分頁或欄位換了位置，反白跟著換。只標看得到的項目
    /// （不展開收起來的節點）；找不到就不反白。位置沒變時不動，側欄裡用方向鍵瀏覽不會被拉回來
    pub(super) fn sync_sidebar_selection(&mut self) {
        if self.tree == 0 {
            return;
        }
        let id = self.active_tab_id();
        let Some(tab) = self.tabs.get(&id) else { return };
        let key = if tab.recent {
            RECENT_KEY.to_string()
        } else if tab.projects {
            PROJECTS_KEY.to_string()
        } else if tab.recycle.is_some() {
            RECYCLE_KEY.to_string()
        } else if tab.drives {
            paths::DRIVES_PAGE.to_string()
        } else if tab.loading && tab.path.is_empty() {
            // 新分頁還在讀：先用要開的位置，不然選取會消失一下再回來
            tab.display_path()
        } else {
            tab.path.clone()
        };
        if self.sidebar_key.as_deref() == Some(key.as_str()) {
            return;
        }
        let current = send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0) as HTREEITEM;
        // 同一個資料夾在常用位置和磁碟底下都有時，留在原本點的那一個
        if current == 0 || !self.shows_location(current, &key) {
            let mut item = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0) as HTREEITEM;
            while item != 0 && !self.shows_location(item, &key) {
                item = send(self.tree, TVM_GETNEXTITEM, TVGN_NEXTVISIBLE, item) as HTREEITEM;
            }
            send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
            invalidate(self.tree);
            // 跟著目前資料夾捲過去不算使用者捲動
            self.bar_reset(super::scrollbar::TREE_BAR);
        }
        self.sidebar_key = Some(key);
    }

    /// 側欄的內容換了（重建、展開讀到子資料夾）：重新對齊反白
    fn resync_sidebar_selection(&mut self) {
        if self.tree_keyboard && unsafe { GetFocus() } == self.tree {
            return;
        }
        self.sidebar_key = None;
        self.sync_sidebar_selection();
    }

    /// 這個節點代表的就是 `key` 這個位置
    fn shows_location(&self, item: HTREEITEM, key: &str) -> bool {
        self.nodes.get(&item).is_some_and(|n| match n.kind {
            NodeKind::Header | NodeKind::Info => false,
            NodeKind::Recent => key == RECENT_KEY,
            NodeKind::Projects => key == PROJECTS_KEY,
            NodeKind::Recycle => key == RECYCLE_KEY,
            NodeKind::ThisPc => key == paths::DRIVES_PAGE,
            _ => !key.is_empty() && key != RECENT_KEY && key != PROJECTS_KEY && key != RECYCLE_KEY && paths::same_path(&n.path, key),
        })
    }

    /// 點大標籤的標題（或在標題上按 Enter）：收起或展開
    fn toggle_section(&mut self, item: HTREEITEM) {
        let expanded = send(self.tree, TVM_GETITEMSTATE, item as usize, TVIS_EXPANDED as LPARAM) as u32 & TVIS_EXPANDED != 0;
        send(self.tree, TVM_EXPAND, if expanded { TVE_COLLAPSE } else { TVE_EXPAND }, item);
        self.remember_section_state(item);
        self.fit_rail_rows();
    }

    /// 記下大標籤現在是收起來還是展開（存不進設定檔時就算了，下次開啟照舊展開）
    fn remember_section_state(&mut self, item: HTREEITEM) {
        let Some(section) = self.section_of(item) else { return };
        let expanded = send(self.tree, TVM_GETITEMSTATE, item as usize, TVIS_EXPANDED as LPARAM) as u32 & TVIS_EXPANDED != 0;
        let mut settings = self.settings.clone();
        if settings.set_collapsed(section, !expanded) && app::write_settings(&settings).is_ok() {
            self.settings = settings;
        }
        invalidate(self.tree);
    }

    /// 標題節點是哪一個大標籤
    pub(super) fn section_of(&self, item: HTREEITEM) -> Option<Section> {
        let n = self.nodes.get(&item).filter(|n| n.kind == NodeKind::Header)?;
        match n.path.as_str() {
            FAVORITES_KEY => Some(Section::Favorites),
            DRIVES_KEY => Some(Section::Drives),
            p => p.strip_prefix(GROUP_PREFIX)?.parse().ok().map(Section::Group),
        }
    }

    /// 拖放到這一列就放進哪個自訂標籤：標籤的標題，或空標籤裡的提示。回傳標籤名稱與標題節點
    pub(super) fn group_drop_target(&self, item: HTREEITEM) -> Option<(String, HTREEITEM)> {
        let header = match self.nodes.get(&item)?.kind {
            NodeKind::Header => item,
            NodeKind::Info => send(self.tree, TVM_GETNEXTITEM, TVGN_PARENT, item) as HTREEITEM,
            _ => return None,
        };
        match self.section_of(header)? {
            Section::Group(i) => self.settings.bookmark_groups.get(i).map(|(name, _)| (name.clone(), header)),
            _ => None,
        }
    }

    /// 由上到下的大標籤標題
    fn section_headers(&self) -> Vec<HTREEITEM> {
        let mut out = Vec::new();
        let mut h = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0) as HTREEITEM;
        while h != 0 {
            out.push(h);
            h = send(self.tree, TVM_GETNEXTITEM, TVGN_NEXT, h) as HTREEITEM;
        }
        out
    }

    /// 項目的整列範圍（樹狀圖用戶區座標）
    fn tree_row_rect(&self, item: HTREEITEM) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe {
            (&mut r as *mut RECT as *mut HTREEITEM).write_unaligned(item);
        }
        (send(self.tree, TVM_GETITEMRECT, 0, &mut r as *mut RECT as LPARAM) != 0).then_some(r)
    }

    /// 大標籤之間的縫的高度（第 k 個是第 k 個標題的上緣，最後一個是最後一列的下緣）
    fn section_slots(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.section_headers().into_iter().filter_map(|h| self.tree_row_rect(h).map(|r| r.top)).collect();
        let last = send(self.tree, TVM_GETNEXTITEM, TVGN_LASTVISIBLE, 0) as HTREEITEM;
        if let Some(r) = (last != 0).then(|| self.tree_row_rect(last)).flatten() {
            v.push(r.bottom);
        }
        v
    }

    fn fill_drives(&mut self, root: HTREEITEM) {
        let drives: Vec<String> = fs::drives().into_iter().map(|d| d.0).collect();
        self.tree_drives = drives.iter().cloned().chain(self.devices.iter().map(|d| d.path.clone())).collect();
        // 「本機」放在磁碟的最前面（當作選取視窗時沒有這一頁）。磁碟和手機掛在它底下，按它前面的箭頭收起來；
        // 收合的側欄只有圖示、沒有箭頭，照樣排成一排，收起來時不列
        let mut parent = root;
        let collapsed = !self.picker_mode() && self.settings.drives_collapsed;
        if !self.picker_mode() {
            let blank = self.icons.tree_blank;
            let nest = !self.rail();
            let arrow = nest && !self.tree_drives.is_empty();
            let this_pc = self.insert_node(root, paths::drives_page_title(), blank, arrow, false, Node { path: paths::DRIVES_PAGE.into(), kind: NodeKind::ThisPc, loaded: true, token: 0 });
            if nest && this_pc != 0 {
                parent = this_pc;
            }
        }
        if !(collapsed && parent == root) {
            for drive in drives {
                let image = self.icons.tree_blank;
                let name = self.location_title(&drive);
                let open = !self.rail();
                self.insert_node(parent, &name, image, open, false, Node { path: drive.clone(), kind: NodeKind::Drive, loaded: false, token: 0 });
            }
            for device in self.devices.clone() {
                let image = self.icons.tree_blank;
                let open = !self.rail();
                self.insert_node(parent, &device.name, image, open, false, Node { path: device.path, kind: NodeKind::Device, loaded: false, token: 0 });
            }
        }
        // 「網路」放在最後：展開列出找到的電腦，同檔案總管的側欄（當作選取視窗時沒有）
        if !self.picker_mode() {
            let blank = self.icons.tree_blank;
            let open = !self.rail();
            self.insert_node(root, paths::network_page_title(), blank, open, false, Node { path: paths::NETWORK_PAGE.into(), kind: NodeKind::Network, loaded: false, token: 0 });
        }
        if parent != root && !collapsed {
            self.expand_quietly(parent);
        }
    }

    /// 程式自己展開節點（重建側欄、拖著檔案停在上面）：「本機」記住的收合狀態不跟著改
    pub(super) fn expand_quietly(&mut self, item: HTREEITEM) {
        self.tree_auto = true;
        send(self.tree, TVM_EXPAND, TVE_EXPAND, item);
        self.tree_auto = false;
    }

    /// 記下「本機」底下的磁碟現在是收起來還是展開（存不進設定檔時就算了，下次開啟照舊）
    fn remember_drives_state(&mut self, item: HTREEITEM) {
        let expanded = send(self.tree, TVM_GETITEMSTATE, item as usize, TVIS_EXPANDED as LPARAM) as u32 & TVIS_EXPANDED != 0;
        if self.settings.drives_collapsed != expanded {
            return;
        }
        let mut settings = self.settings.clone();
        settings.drives_collapsed = !expanded;
        if app::write_settings(&settings).is_ok() {
            self.settings = settings;
        }
        // 收起時系統會把游標移到「本機」：反白回到目前的資料夾
        self.resync_sidebar_selection();
    }

    /// 這個點（螢幕座標）下面是不是側欄的「本機」
    pub(super) fn this_pc_at(&self, pt: POINT) -> Option<HTREEITEM> {
        let mut p = pt;
        unsafe {
            ScreenToClient(self.tree, &mut p);
        }
        let mut ht = TVHITTESTINFO { pt: p, flags: 0, hItem: 0 };
        let item = send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM) as HTREEITEM;
        self.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::ThisPc).then_some(item)
    }

    /// 讀到磁碟區名稱（或改了名稱）：側欄的磁碟和釘選的磁碟根目錄換上新名稱
    pub(super) fn rename_drive_nodes(&mut self) {
        let drives: Vec<(HTREEITEM, String)> = self
            .nodes
            .iter()
            .filter(|(_, n)| matches!(n.kind, NodeKind::Drive | NodeKind::Favorite { .. }) && paths::is_drive_root(&n.path))
            .map(|(h, n)| (*h, self.location_title(&n.path)))
            .collect();
        for (item, name) in drives {
            let mut text = wide(&name);
            let tv = TVITEMW {
                mask: TVIF_TEXT | TVIF_HANDLE,
                hItem: item,
                state: 0,
                stateMask: 0,
                pszText: text.as_mut_ptr(),
                cchTextMax: 0,
                iImage: 0,
                iSelectedImage: 0,
                cChildren: 0,
                lParam: 0,
            };
            send_ptr(self.tree, TVM_SETITEMW, 0, &tv);
        }
    }

    /// 插拔 USB 等裝置後更新磁碟清單；有變時回傳 true（也重新讀剩餘空間）。
    pub(super) fn refresh_drives(&mut self) -> bool {
        let Some(root) = self.root_by_key(DRIVES_KEY) else { return false };
        let current: Vec<String> = fs::drives().into_iter().map(|d| d.0).chain(self.devices.iter().map(|d| d.path.clone())).collect();
        // 和上次列的比（磁碟收起來沒列出時，「本機」頁和資源回收筒照樣要跟著更新）
        if current == self.tree_drives {
            return false;
        }
        crate::win::crashlog::crumb("側欄：磁碟清單變了");
        self.delete_children(root);
        self.fill_drives(root);
        self.probe_root_arrows();
        // 收起來的「磁碟」標籤維持收起
        if !self.settings.is_collapsed(Section::Drives) {
            send(self.tree, TVM_EXPAND, TVE_EXPAND, root);
        }
        self.refresh_drive_space(true);
        self.resync_sidebar_selection();
        self.bin_drives_changed();
        // 開著的「本機」頁
        self.drives_changed();
        true
    }

    pub(super) fn tree_notify(&mut self, code: u32, lparam: LPARAM) -> LRESULT {
        unsafe {
            match code {
                NM_CUSTOMDRAW => self.tree_custom_draw(lparam),
                TVN_ITEMEXPANDINGW => {
                    let nm = &*(lparam as *const NMTREEVIEWW);
                    if nm.action as usize & TVE_EXPAND != 0 {
                        self.expand_node(nm.itemNew.hItem);
                    }
                    0
                }
                TVN_ITEMEXPANDEDW => {
                    let nm = &*(lparam as *const NMTREEVIEWW);
                    let item = nm.itemNew.hItem;
                    if nm.action as usize & TVE_COLLAPSE != 0 && self.nodes.get(&item).is_some_and(|n| !matches!(n.kind, NodeKind::Header | NodeKind::ThisPc) && n.loaded) {
                        PostMessageW(self.hwnd, WM_APP_TREE_RESET, 0, item);
                    }
                    // 按「本機」的箭頭收起、展開磁碟：記下來
                    if !self.tree_auto && self.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::ThisPc) {
                        self.remember_drives_state(item);
                    }
                    // 用方向鍵收起、展開大標籤：記下來
                    if self.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::Header) {
                        self.remember_section_state(item);
                    }
                    0
                }
                // 拖曳資料夾：釘選到某個大標籤，或把釘選的換位置、移到別的標籤
                TVN_BEGINDRAGW => {
                    let nm = &*(lparam as *const NMTREEVIEWW);
                    self.begin_pin_drag(nm.itemNew.hItem);
                    0
                }
                TVN_DELETEITEMW => {
                    let nm = &*(lparam as *const NMTREEVIEWW);
                    self.nodes.remove(&nm.itemOld.hItem);
                    self.tree_leaves.remove(&nm.itemOld.hItem);
                    self.tree_fx.forget(nm.itemOld.hItem);
                    0
                }
                NM_CLICK => {
                    let mut p = cursor_pos();
                    ScreenToClient(self.tree, &mut p);
                    let mut ht = TVHITTESTINFO { pt: p, flags: 0, hItem: 0 };
                    let item = send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM);
                    if item != 0 && ht.flags & self.tree_hit_flags() != 0 {
                        self.tree_navigate(item);
                        // 點標題收起、展開後，反白回到目前的資料夾
                        if self.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::Header) {
                            self.resync_sidebar_selection();
                        }
                    }
                    0
                }
                TVN_KEYDOWN => {
                    self.tree_keyboard = true;
                    let nm = &*(lparam as *const NMTVKEYDOWN);
                    if nm.wVKey as u32 == VK_RETURN {
                        self.tree_navigate_selected();
                    }
                    0
                }
                _ => 0,
            }
        }
    }

    /// 參考圖的側欄：選取項目是平的淺色膠囊（不畫陰影），懸停是淡色膠囊（皆以短動畫淡入淡出）；
    /// 「常用位置」「磁碟」這類標題用小字次要色，像區段標籤。
    unsafe fn tree_custom_draw(&mut self, lparam: LPARAM) -> LRESULT {
        let cd = &mut *(lparam as *mut NMTVCUSTOMDRAW);
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => {
                let top = send(self.tree, TVM_GETNEXTITEM, TVGN_FIRSTVISIBLE, 0) as HTREEITEM;
                if top != self.tree_top {
                    self.tree_top = top;
                    self.tree_fx.reset_seen();
                }
                CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT
            }
            CDDS_ITEMPREPAINT => {
                // 每一列都由 Stillfeather 自己畫（底色、膠囊、展開箭頭、圖示、文字）。
                // 樹狀圖在「整列選取＋檔案總管主題」下會在預設繪製時蓋上自己的整列底色，
                // 先畫的膠囊與圖示會被蓋掉，所以這裡完全取代預設繪製（CDRF_SKIPDEFAULT）。
                // 樹狀圖量自己的文字提示時也會發這個通知，範圍是空的：照畫的話圖示會以左上角為中心
                // 畫出來，露出右下角那一塊
                let r = cd.nmcd.rc;
                if r.right <= r.left || r.bottom <= r.top {
                    return CDRF_SKIPDEFAULT;
                }
                let item = cd.nmcd.dwItemSpec as HTREEITEM;
                let hot = cd.nmcd.uItemState & CDIS_HOT != 0;
                self.draw_tree_row(cd.nmcd.hdc, item, cd.nmcd.rc, hot);
                CDRF_SKIPDEFAULT
            }
            CDDS_POSTPAINT => {
                // 拖曳大標籤或資料夾：放開後會放到的縫畫一條重點色的線
                if let Some(y) = self.section_drop_y().or_else(|| self.pin_drop_y()) {
                    let c = client_rect(self.tree);
                    let bar = RECT { left: c.left + self.s(10), top: y - self.s(1), right: c.right - self.s(10), bottom: y + self.s(2) };
                    theme::round_rect(cd.nmcd.hdc, &bar, self.s(3), Some(self.theme.pal.accent), None);
                }
                let busy = self.tree_fx.animating(anim::now());
                let rects: Vec<RECT> = busy
                    .into_iter()
                    .filter_map(|item| {
                        // TVM_GETITEMRECT：RECT 開頭先放項目代碼
                        let mut r = RECT::default();
                        (&mut r as *mut RECT as *mut HTREEITEM).write_unaligned(item);
                        (send(self.tree, TVM_GETITEMRECT, 0, &mut r as *mut RECT as LPARAM) != 0).then_some(r)
                    })
                    .collect();
                anim::request_rects(self.tree, rects);
                CDRF_DODEFAULT
            }
            _ => CDRF_DODEFAULT,
        }
    }

    fn expand_node(&mut self, item: HTREEITEM) {
        let show_hidden = self.show_hidden;
        self.node_token += 1;
        let token = self.node_token;
        let Some(node) = self.nodes.get_mut(&item) else { return };
        if node.kind == NodeKind::Header || node.loaded {
            return;
        }
        node.loaded = true;
        node.token = token;
        let path = node.path.clone();
        self.info_node(item, tr!("讀取中…", "Loading…", "読み込んでいます…"));
        std::thread::spawn(move || {
            let cancel = AtomicBool::new(false);
            let result = fs::child_folders(&path, show_hidden, &cancel);
            // 子資料夾裡面還有沒有資料夾：先查一小段時間再一起送出，沒有的一開始就不畫箭頭；查不完的隨後補上
            let mut todo: VecDeque<String> = result.as_ref().map(|l| l.folders.iter().filter(|f| !f.is_link).map(|f| f.path.clone()).collect()).unwrap_or_default();
            let found = fs::probe_child_folders(&mut todo, show_hidden, Some(Duration::from_millis(100)));
            app::post(WorkerMsg::Tree { item, token, result });
            app::post(WorkerMsg::TreeArrows { show_hidden, found });
            if !todo.is_empty() {
                let found = fs::probe_child_folders(&mut todo, show_hidden, None);
                app::post(WorkerMsg::TreeArrows { show_hidden, found });
            }
        });
    }

    pub(super) fn on_tree_children(&mut self, item: HTREEITEM, token: u64, result: Result<FolderListing, FsError>) {
        if !self.nodes.get(&item).is_some_and(|n| n.token == token && n.loaded) {
            return;
        }
        self.delete_children(item);
        let folder = self.icons.tree_blank;
        let network = self.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::Network);
        match result {
            Ok(listing) => {
                if listing.folders.is_empty() && network {
                    // 電腦可能晚一點才找到（見 sync_tree_folder）：留著提示，收合再展開會重找
                    self.info_node(item, tr!("沒有找到電腦", "No computers found", "コンピューターが見つかりません"));
                } else if listing.folders.is_empty() {
                    self.set_has_children(item, false);
                }
                for f in listing.folders {
                    self.insert_node(item, &f.name, folder, !f.is_link, false, Node { path: f.path, kind: NodeKind::Folder, loaded: false, token: 0 });
                }
                if listing.truncated {
                    self.info_node(item, &trf!("僅顯示前 {} 個資料夾", "Only the first {} folders are shown", "最初の {} 個のフォルダーだけが表示されています", feather_core::format::group_digits(fs::TREE_MAX_CHILDREN as u64)));
                }
            }
            Err(FsError::Cancelled) => {}
            Err(FsError::Message(e)) => self.info_node(item, &trf!("無法讀取：{e}", "Couldn't read: {e}", "読み取れませんでした：{e}")),
        }
        self.resync_sidebar_selection();
    }

    /// 清單重新讀取了某個資料夾（自動重新整理或 Stillfeather 自己的檔案作業之後）：
    /// 側欄裡已展開的同一個資料夾跟著加入新的子資料夾、移除不見的。
    /// 其他子資料夾的節點原封不動，已經展開的不會被收合；還在讀取、讀取失敗或只顯示部分時不動。
    /// `folders`：資料夾裡的子資料夾名稱與是否為連結（與側欄相同，已依顯示隱藏項目的設定過濾）。
    pub(super) fn sync_tree_folder(&mut self, path: &str, folders: &[(String, bool)]) {
        let targets: Vec<(HTREEITEM, String)> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.loaded && !matches!(n.kind, NodeKind::Header | NodeKind::Info) && paths::same_path(&n.path, path))
            .map(|(h, n)| (*h, n.path.clone()))
            .collect();
        if targets.is_empty() || folders.len() > fs::TREE_MAX_CHILDREN {
            return;
        }
        let mut sorted: Vec<&(String, bool)> = folders.iter().collect();
        feather_core::sorting::sort_by_name(&mut sorted, |f| &f.0);
        let new: Vec<&str> = sorted.iter().map(|f| f.0.as_str()).collect();
        let image = self.icons.tree_blank;
        for (item, node_path) in targets {
            // 「網路」下面是電腦（`\\名稱`）；「沒有找到電腦」的提示在找到後換掉
            let network = node_path == paths::NETWORK_PAGE;
            let mut children = self.children_of(item);
            if network && !new.is_empty() && children.len() == 1 && self.nodes.get(&children[0]).is_some_and(|n| n.kind == NodeKind::Info) {
                send(self.tree, TVM_DELETEITEM, 0, children[0]);
                self.forget_subtree(children[0]);
                children.clear();
            }
            if children.iter().any(|c| self.nodes.get(c).is_none_or(|n| n.kind != NodeKind::Folder)) {
                continue;
            }
            let names: Vec<String> = children.iter().map(|c| paths::file_name(&self.nodes[c].path).to_string()).collect();
            let old: Vec<&str> = names.iter().map(String::as_str).collect();
            let plan = watch::plan_children(&old, &new);
            if plan.is_noop() {
                continue;
            }
            for &i in &plan.remove {
                send(self.tree, TVM_DELETEITEM, 0, children[i]);
                self.forget_subtree(children[i]);
            }
            let mut after = TVI_FIRST;
            let mut added = Vec::new();
            for step in &plan.steps {
                match *step {
                    Step::Keep(i) => after = children[i],
                    Step::Insert(j) => {
                        let (name, is_link) = sorted[j];
                        let path = if network { format!("\\\\{name}") } else { paths::join(&node_path, name) };
                        if !*is_link {
                            added.push(path.clone());
                        }
                        let node = Node { path, kind: NodeKind::Folder, loaded: false, token: 0 };
                        let h = self.insert_node_after(item, after, name, image, !*is_link, false, node);
                        if h != 0 {
                            after = h;
                        }
                    }
                }
            }
            if network && new.is_empty() {
                self.info_node(item, tr!("沒有找到電腦", "No computers found", "コンピューターが見つかりません"));
            } else {
                self.set_has_children(item, !new.is_empty());
            }
            self.probe_arrows(added);
        }
        self.resync_sidebar_selection();
        // 監看到變動而更新子資料夾：使用者正在捲的細線照常
        self.bar_note(super::scrollbar::TREE_BAR);
    }

    /// 展開過的節點重新讀一次子資料夾（「網路」的重新整理）
    pub(super) fn reload_tree_node(&mut self, item: HTREEITEM) {
        if self.nodes.get(&item).is_some_and(|n| n.loaded) {
            self.reset_tree_node(item);
            send(self.tree, TVM_EXPAND, TVE_EXPAND, item);
        }
    }

    /// 收合後釋放子節點，下次展開再重新讀取。
    pub(super) fn reset_tree_node(&mut self, item: HTREEITEM) {
        if !self.nodes.get(&item).is_some_and(|n| !matches!(n.kind, NodeKind::Header | NodeKind::ThisPc) && n.loaded) {
            return;
        }
        if let Some(n) = self.nodes.get_mut(&item) {
            n.loaded = false;
            n.token = 0;
        }
        send(self.tree, TVM_EXPAND, TVE_COLLAPSE | TVE_COLLAPSERESET, item);
        self.delete_children(item);
        self.tree_leaves.remove(&item);
        self.set_has_children(item, true);
    }

    fn node_path(&self, item: HTREEITEM) -> Option<String> {
        self.nodes.get(&item).filter(|n| !matches!(n.kind, NodeKind::Header | NodeKind::Info | NodeKind::Recent | NodeKind::Projects | NodeKind::Recycle | NodeKind::ThisPc)).map(|n| n.path.clone())
    }

    pub(super) fn tree_navigate(&mut self, item: HTREEITEM) {
        match self.nodes.get(&item).map(|n| n.kind) {
            // 大標籤：收起或展開（按住可以拖曳調整順序）
            Some(NodeKind::Header) => self.toggle_section(item),
            Some(NodeKind::Info) | None => {}
            Some(NodeKind::Recent) => {
                send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
                let id = self.active_tab_id();
                self.show_recent(id);
            }
            Some(NodeKind::Projects) => {
                send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
                let id = self.active_tab_id();
                self.show_projects(id);
            }
            Some(NodeKind::Recycle) => {
                send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
                let id = self.active_tab_id();
                self.show_recycle(id);
            }
            Some(NodeKind::ThisPc) => {
                send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
                let id = self.active_tab_id();
                self.navigate(id, paths::DRIVES_PAGE, NavKind::Normal, vec![]);
            }
            Some(_) => {
                send(self.tree, TVM_SELECTITEM, TVGN_CARET, item);
                if let Some(p) = self.node_path(item) {
                    let id = self.active_tab_id();
                    self.navigate(id, &p, NavKind::Normal, vec![]);
                }
            }
        }
    }

    /// 畫側欄的一列。版面沿用樹狀圖自己的計算（縮排、圖示位置、文字起點），
    /// 所以點選、展開箭頭的感應範圍與畫出來的位置一致。
    unsafe fn draw_tree_row(&mut self, hdc: HDC, item: HTREEITEM, row: RECT, hot: bool) {
        if self.rail() {
            self.draw_rail_row(hdc, item, row, hot);
            return;
        }
        self.sync_tree_fonts();
        let p = self.theme.pal;
        let f = &self.theme.fonts;
        theme::fill(hdc, &row, p.sidebar);
        let kind = self.nodes.get(&item).map(|n| n.kind);
        let state = send(self.tree, TVM_GETITEMSTATE, item as usize, (TVIS_SELECTED | TVIS_EXPANDED | TVIS_DROPHILITED) as LPARAM) as u32;
        let selected = state & TVIS_SELECTED != 0;
        let expanded = state & TVIS_EXPANDED != 0;
        let drop_target = state & TVIS_DROPHILITED != 0;
        // 拖另一個資料夾停在這個釘選上：放開會組成新標籤
        let merge = self.pin_merging(item);
        let label = self.tree_item_text(item);

        if kind == Some(NodeKind::Header) {
            // 大標籤的標題：小字標籤。點一下收起或展開，按住可以拖曳調整順序。平常不顯示展開箭頭：
            // 收起來時後面有「›」，展開時滑鼠移上來才淡淡顯示可以收起的箭頭
            let group = self.nodes.get(&item).is_some_and(|n| n.path.starts_with(GROUP_PREFIX));
            let tr = RECT { left: row.left + self.s(16), top: row.top + self.s(6), ..row };
            let pill = RECT { left: row.left + self.s(4), top: row.top + self.s(4), right: row.right - self.s(4), bottom: row.bottom };
            let pin_here = self.drop_pin && self.nodes.get(&item).is_some_and(|n| n.path == FAVORITES_KEY);
            // 在側欄拖曳資料夾到收起來的標籤上
            let drag_here = self.pin_drop_header() == Some(item);
            if pin_here || (group && drop_target) || drag_here {
                // 拖曳資料夾到這裡：標題變成重點色並提示放開即可放進來
                theme::round_rect(hdc, &pill, self.s(12), Some(theme::blend(p.accent, p.sidebar, 0.14)), Some(p.accent));
                let hint = if pin_here || (drag_here && !group) { tr!("放開即可釘選到常用位置", "Release to pin to Favorites", "離すとお気に入りにピン留め").to_string() } else { trf!("放開即可放進「{label}」", "Release to add to “{label}”", "離すと「{label}」に追加") };
                theme::draw_text(hdc, &hint, &tr, f.body_small_bold, p.accent, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                return;
            }
            let dragging = self.section_drag.as_ref().is_some_and(|d| d.active && d.item == item);
            if dragging {
                theme::round_rect(hdc, &pill, self.s(12), Some(theme::blend(p.accent, p.sidebar, 0.10)), Some(p.accent));
            }
            let color = if dragging { p.accent } else if hot { p.sidebar_ink } else { p.sidebar_muted };
            theme::draw_text(hdc, &label, &tr, f.body_small_bold, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            if !dragging && (!expanded || hot) {
                let w = theme::text_width(hdc, &label, f.body_small_bold).min(tr.width());
                let cr = RECT { left: tr.left + w + self.s(4), right: tr.left + w + self.s(20), ..tr };
                let g = if expanded { glyph::SORT_DOWN } else { glyph::CHEVRON_RIGHT };
                let c = if expanded { theme::blend(p.sidebar_muted, p.sidebar, 0.75) } else { color };
                theme::draw_text(hdc, &g.to_string(), &cr, f.icon_small, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            return;
        }

        // 圖示緊接在這一層的縮排後面。不用樹狀圖算的文字位置：縮排比圖示窄時它會在圖示左邊補空白，
        // 而展開箭頭的感應範圍仍照縮排算，兩邊會對不上
        let indent = send(self.tree, TVM_GETINDENT, 0, 0) as i32;
        let slot = self.icons.tree_slot;
        // 6：樹狀圖在圖示與文字前面各固定留 3 像素（不跟 DPI 放大），位置和它算的一樣
        let icon = RECT::new(row.left + self.tree_level(item) * indent + 6 - self.s(3), row.top + (row.height() - slot) / 2, slot, slot);
        let text_left = icon.right + self.s(3);

        if kind == Some(NodeKind::Info) {
            let r = RECT { left: icon.left, right: row.right - self.s(8), ..row };
            theme::draw_text(hdc, &label, &r, f.body_small, p.sidebar_muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            return;
        }

        // 選取與懸停的膠囊（淡入淡出）
        let (sv, hv) = self.tree_fx.observe(item, selected, hot, anim::now(), anim::dur(anim::ROW_MS), anim::dur(anim::HOVER_MS));
        let fill = anim::mix(anim::mix(p.sidebar, p.sidebar_hover, hv), p.sidebar_selected, sv);
        let pill = RECT { left: row.left + self.s(4), top: row.top + self.s(2), right: row.right - self.s(4), bottom: row.bottom - self.s(2) };
        if drop_target || merge {
            // 拖放到這個資料夾：重點色外框
            theme::round_rect(hdc, &pill, self.s(14), Some(theme::blend(p.accent, p.sidebar, 0.16)), Some(p.accent));
        } else if fill != p.sidebar {
            // 選取的膠囊不畫陰影：陰影會超出這一列，下一列沒有重畫時被切成一條硬邊（看起來像奇怪的陰影），
            // 而且淡入到一半才突然出現。淺色時加一圈很淡的框，和側欄的底色分得開。
            let border = (!p.dark && sv > 0.0).then(|| theme::blend(p.sidebar_ink, fill, 0.08 * sv));
            theme::round_rect(hdc, &pill, self.s(14), Some(fill), border);
        }

        // 展開箭頭：放在樹狀圖的按鈕區（圖示左邊一個縮排寬），點這裡就會展開或收合
        let mut it: TVITEMW = std::mem::zeroed();
        it.mask = TVIF_CHILDREN;
        it.hItem = item;
        send(self.tree, TVM_GETITEMW, 0, &mut it as *mut TVITEMW as LPARAM);
        if it.cChildren != 0 {
            let br = RECT { left: icon.left - indent, top: row.top, right: icon.left, bottom: row.bottom };
            let g = if expanded { glyph::SORT_DOWN } else { glyph::CHEVRON_RIGHT };
            theme::draw_text(hdc, &g.to_string(), &br, f.icon_small, p.sidebar_muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        if let Some((node, place)) = self.nodes.get(&item).and_then(|n| Some((n, place_of(n)?))) {
            let badge = matches!(kind, Some(NodeKind::Favorite { .. }) | Some(NodeKind::Drive) | Some(NodeKind::Device) | Some(NodeKind::Recent) | Some(NodeKind::Projects) | Some(NodeKind::Recycle) | Some(NodeKind::ThisPc) | Some(NodeKind::Network));
            // 自訂的圖片或系統的小圖示（和清單一樣大），不加底色方塊；沒有時畫簡約的
            let pinned = matches!(kind, Some(NodeKind::Favorite { .. }));
            if !placeicons::look(place, &node.path, pinned).is_some_and(|l| placeicons::draw(hdc, &icon, &l, self.tree_icon_px(16))) {
                self.draw_place_icon(hdc, &icon, place, badge, fill);
            }
        }

        let mut text = RECT { left: text_left + self.s(2), right: row.right - self.s(10), ..row };
        let font = if selected { f.body_bold } else { f.body };
        if merge {
            // 右邊寫放開會怎樣；側欄窄到放不下名稱時只靠外框
            let hint = tr!("＋組成標籤", "+ New section", "+ 新しいセクション");
            let w = theme::text_width(hdc, hint, f.body_small_bold) + self.s(1);
            if text.width() > w + self.s(48) {
                theme::draw_text(hdc, hint, &RECT { left: text.right - w, ..text }, f.body_small_bold, p.accent, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                text.right -= w + self.s(4);
            }
        }
        let space = (kind == Some(NodeKind::Drive) && self.settings.sidebar_drive_space).then(|| self.nodes.get(&item).and_then(|n| paths::drive_root(&n.path)).and_then(|r| self.drive_space.get(&r).copied())).flatten();
        // 側欄太窄（例如換文字大小、重新排版的途中，列的寬度可能是負的）就不畫用量條，只畫名稱
        let room = row.right - self.s(10) - text.left;
        if let Some((free, total)) = space.filter(|_| room >= self.s(40)) {
            // 磁碟：名稱往上移一點，下面畫細的用量條，右邊「剩 45 GB」（剩不到一成時變紅色）。
            // 側欄窄時名稱優先：整個名稱放不下時寫短的「45 GB」，再窄就不寫（只留用量條）
            let low = feather_core::format::low_space(free, total);
            let warn = theme::danger(p.dark);
            let bar_h = self.s(3).max(2);
            // 緊湊排列的列比較矮：用量條貼近下緣，名稱才放得下
            let (bar_up, text_down) = if self.tree_compact() { (self.s(6), 0) } else { (self.s(9), self.s(2)) };
            let bar = RECT { left: text.left, top: row.bottom - bar_up, right: row.right - self.s(10), bottom: row.bottom - bar_up + bar_h };
            text.bottom = bar.top - if self.tree_compact() { 0 } else { self.s(1) };
            text.top = row.top + text_down;
            let (long, short) = feather_core::format::sidebar_free_space(free);
            let width = |t: &str| theme::text_width(hdc, t, f.body_small) + self.s(1);
            let (long_w, short_w) = (width(&long), width(&short));
            let gap = self.s(4);
            let shown = match free_label(room, theme::text_width(hdc, &label, font), long_w, short_w, gap) {
                FreeLabel::Long => Some((long, long_w)),
                FreeLabel::Short => Some((short, short_w)),
                FreeLabel::Hidden => None,
            };
            if let Some((free_text, w)) = shown {
                // 右邊和用量條對齊；左邊從同一個右緣往回量（以前從名稱的右緣量，比用量條多 4 像素，「剩」字被裁掉）
                let fr = RECT { left: bar.right - w, right: bar.right, ..text };
                // 不裁切：量出來的寬度和畫出來的差一點（中文字由連結的字型畫）時也不會切掉「剩」
                theme::draw_text(hdc, &free_text, &fr, f.body_small, if low { warn } else { p.sidebar_muted }, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | 0x100 /* DT_NOCLIP */);
                text.right = fr.left - gap;
            }
            let track = theme::blend(p.sidebar_muted, fill, if p.dark { 0.28 } else { 0.22 });
            theme::round_rect(hdc, &bar, bar_h, Some(track), None);
            let used = total.saturating_sub(free) as f64 / total as f64;
            let filled = ((bar.width() as f64 * used).round() as i32).clamp(0, bar.width().max(0));
            if filled > 0 {
                let ur = RECT { right: bar.left + filled.max(bar_h), ..bar };
                theme::round_rect(hdc, &ur, bar_h, Some(if low { warn } else { p.accent }), None);
            }
        }
        if text.right > text.left {
            const FLAGS: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
            // 磁碟名稱要截短時代號「(C:)」留著，只截前面
            let (head, tail) = if kind == Some(NodeKind::Drive) { split_drive_letter(&label) } else { (label.as_str(), "") };
            let tail_w = if tail.is_empty() || theme::text_width(hdc, &label, font) <= text.width() { 0 } else { theme::text_width(hdc, tail, font) };
            if tail_w > 0 && tail_w < text.width() * 3 / 4 {
                theme::draw_text(hdc, head, &RECT { right: text.right - tail_w, ..text }, font, p.sidebar_ink, FLAGS);
                theme::draw_text(hdc, tail, &RECT { left: text.right - tail_w, ..text }, font, p.sidebar_ink, FLAGS);
            } else if tail_w > 0 {
                // 窄到名稱和代號放不下：只寫「C:」，比「本…」分得出是哪一顆
                theme::draw_text(hdc, &tail[2..4], &RECT { right: row.right - self.s(2), ..text }, font, p.sidebar_ink, FLAGS);
            } else {
                theme::draw_text(hdc, &label, &text, font, p.sidebar_ink, FLAGS);
            }
        }
    }

    /// 在第幾層（標籤標題是 0）
    fn tree_level(&self, item: HTREEITEM) -> i32 {
        let up = |i: HTREEITEM| send(self.tree, TVM_GETNEXTITEM, TVGN_PARENT, i) as HTREEITEM;
        std::iter::successors(Some(up(item)), |&i| Some(up(i))).take_while(|&i| i != 0).count() as i32
    }

    /// 側欄圖示裡的長度（邏輯像素）照「側欄圖示大小」放大
    fn tree_icon_px(&self, v: i32) -> i32 {
        self.s(v * self.settings.tree_icon_size as i32 / 100)
    }

    /// 圖示大小或 DPI 換了：重建側欄圖示的字型
    fn sync_tree_fonts(&mut self) {
        let (pct, dpi) = (self.settings.tree_icon_size, self.theme.dpi);
        let key = if pct == 100 { 0 } else { (pct as u64) << 32 | dpi as u64 };
        if self.tree_fonts.0 == key {
            return;
        }
        for font in self.tree_fonts.1 {
            if font != 0 {
                unsafe {
                    DeleteObject(font);
                }
            }
        }
        let make = |points: i32| if key == 0 { 0 } else { theme::icon_font(self.theme.fonts.icon_face, points, pct, dpi) };
        self.tree_fonts = (key, [make(11), make(8)]);
    }

    /// 位置圖示：最上層（常用位置、磁碟）放在淡色圓角方塊裡，子資料夾只畫彩色圖形。
    unsafe fn draw_place_icon(&self, hdc: HDC, icon: &RECT, place: Place, badge: bool, background: COLORREF) {
        let p = &self.theme.pal;
        let icon = *icon;
        let (g, base) = place.style(p.accent);
        // 深色模式稍微提亮，在深灰側欄上才清楚
        let color = if p.dark { theme::blend(rgb(255, 255, 255), base, 0.2) } else { base };
        if badge {
            let tint = theme::blend(color, background, if p.dark { 0.26 } else { 0.18 });
            theme::round_rect(hdc, &icon, self.tree_icon_px(7), Some(tint), None);
        }
        if let Some(stroke) = cloud_stroke(place) {
            super::smooth::cloud(hdc, &icon, self.tree_icon_px(if badge { 14 } else { 15 }), stroke, color);
        } else {
            let f = &self.theme.fonts;
            let [icon_font, small_font] = if self.tree_fonts.0 == 0 { [f.icon, f.icon_small] } else { self.tree_fonts.1 };
            let font = if badge { small_font } else { icon_font };
            theme::draw_text(hdc, &g.to_string(), &icon, font, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }

    fn tree_item_text(&self, item: HTREEITEM) -> String {
        let mut buf = [0u16; 260];
        let mut it: TVITEMW = unsafe { std::mem::zeroed() };
        it.mask = TVIF_TEXT;
        it.hItem = item;
        it.pszText = buf.as_mut_ptr();
        it.cchTextMax = buf.len() as i32;
        send(self.tree, TVM_GETITEMW, 0, &mut it as *mut TVITEMW as LPARAM);
        from_wide(&buf)
    }

    /// 打字跳到側欄中名稱開頭相符的項目（只看目前展開可見的項目，略過區段標題）。
    pub(super) fn tree_type_ahead(&mut self, query: &str) {
        let mut items = Vec::new();
        let mut h = send(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0) as HTREEITEM;
        while h != 0 && items.len() < 20_000 {
            if !matches!(self.nodes.get(&h).map(|n| n.kind), Some(NodeKind::Header) | Some(NodeKind::Info)) {
                items.push(h);
            }
            h = send(self.tree, TVM_GETNEXTITEM, TVGN_NEXTVISIBLE, h) as HTREEITEM;
        }
        let sel = send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0) as HTREEITEM;
        let current = items.iter().position(|x| *x == sel);
        let found = typeahead::find(items.len(), current, query, |i| Some(self.tree_item_text(items[i])));
        if let Some(i) = found {
            send(self.tree, TVM_SELECTITEM, TVGN_CARET, items[i]);
            send(self.tree, TVM_ENSUREVISIBLE, 0, items[i]);
        }
    }

    /// 側欄目前選取（游標所在）的資料夾路徑；標題列與說明列沒有路徑。
    pub(super) fn tree_caret_path(&self) -> Option<String> {
        let item = send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0);
        (item != 0).then(|| self.node_path(item)).flatten()
    }

    pub(super) fn tree_navigate_selected(&mut self) {
        let item = send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0);
        if item != 0 {
            self.tree_navigate(item);
        }
    }

    /// 存下側欄標籤的變更並重建側欄；`message` 顯示在狀態列
    fn save_sections(&mut self, settings: feather_core::settings::Settings, message: String) {
        match app::write_settings(&settings) {
            Ok(()) => {
                self.settings = settings;
                self.build_tree();
                self.set_footer(message);
            }
            Err(error) => self.show_error(&error),
        }
    }

    /// 大標籤的選單（在標題上按右鍵，或在側欄的空白處）：新增標籤（放在這個標籤下面）；
    /// 自訂標籤可以改名、刪除；往上移、往下移（同拖曳標題）。
    /// 最下面是「側欄設定」，按在左上角的圖示上（`logo`）時多「左上角圖示設定」。
    pub(super) fn section_menu(&mut self, section: Option<Section>, pt: POINT, logo: bool) {
        const ADD: u16 = 1;
        const RENAME: u16 = 2;
        const REMOVE: u16 = 3;
        const UP: u16 = 4;
        const DOWN: u16 = 5;
        self.hide_preview();
        let sections = self.settings.sidebar_sections();
        let pos = section.and_then(|s| sections.iter().position(|x| *x == s));
        let mut items = vec![(ADD, tr!("新增標籤…", "New section…", "新しいセクション…"), true)];
        if let Some(Section::Group(_)) = section {
            items.push((RENAME, tr!("重新命名標籤…", "Rename section…", "セクションの名前を変更…"), true));
            items.push((REMOVE, tr!("刪除標籤（資料夾移回常用位置）", "Delete section (folders go back to Favorites)", "セクションを削除（フォルダーはお気に入りに戻ります）"), true));
        }
        if let Some(p) = pos {
            items.push((0, "", true));
            items.push((UP, tr!("往上移", "Move up", "上へ移動"), p > 0));
            items.push((DOWN, tr!("往下移", "Move down", "下へ移動"), p + 1 < sections.len()));
        }
        if !self.picker_mode() {
            items.push((0, "", true));
            for page in [settings_dialog::P_BRAND, settings_dialog::P_SIDEBAR] {
                if logo || page == settings_dialog::P_SIDEBAR {
                    items.push((id::SETTINGS_PAGE + page as u16, settings_dialog::link_text(page), true));
                }
            }
        }
        let Some(cmd) = app::popup_menu(self.hwnd, &items, pt) else { return };
        match (cmd, section, pos) {
            (c, _, _) if c >= id::SETTINGS_PAGE => self.open_settings((c - id::SETTINGS_PAGE) as usize),
            (ADD, _, _) => self.new_section(section),
            (RENAME, Some(Section::Group(i)), _) => self.rename_section(i),
            (REMOVE, Some(Section::Group(i)), _) => self.remove_section(i),
            (UP, _, Some(p)) if p > 0 => self.move_section(p, p - 1),
            (DOWN, _, Some(p)) => self.move_section(p, p + 2),
            _ => {}
        }
    }

    /// 問標籤名稱；名稱不能用時說明原因再問一次（保留打好的字）。取消時回傳 None。
    fn ask_section_name(&mut self, title: &str, current: &str, check: impl Fn(&feather_core::settings::Settings, &str) -> Option<String>) -> Option<String> {
        let mut text = current.to_string();
        loop {
            let name = super::dialog::text_input(self.hwnd, title, tr!("標籤名稱", "Section name", "セクション名"), &text, tr!("例如：工作、專案、照片", "For example: Work, Projects, Photos", "例: 仕事、プロジェクト、写真"))?;
            match check(&self.settings, &name) {
                None => return Some(name.trim().to_string()),
                Some(e) => {
                    self.show_error(&e);
                    text = name;
                }
            }
        }
    }

    fn group_names(&self) -> Vec<&str> {
        self.settings.bookmark_groups.iter().map(|(n, _)| n.as_str()).collect()
    }

    /// 新增標籤：放在 `after` 那個標籤下面（從空白處新增時放在磁碟前面）
    fn new_section(&mut self, after: Option<Section>) {
        if self.settings.bookmark_groups.len() >= sidebar::MAX_GROUPS {
            self.show_error(&trf!("側欄最多 {} 個自訂標籤。", "Up to {} custom sections are allowed.", "カスタムセクションは最大 {} 個までです。", sidebar::MAX_GROUPS));
            return;
        }
        let Some(name) = self.ask_section_name(tr!("新增標籤", "New section", "新しいセクション"), "", |s, n| sidebar::name_error(n, &s.bookmark_groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), None)) else { return };
        let mut settings = self.settings.clone();
        match settings.add_group(&name, after) {
            Ok(_) => self.save_sections(settings, trf!("已新增標籤「{name}」：把資料夾拖到標籤上就能放進去", "Added the section “{name}”. Drag folders onto it to add them", "セクション「{name}」を追加しました。フォルダーをドラッグして追加できます")),
            Err(e) => self.show_error(&e),
        }
    }

    fn rename_section(&mut self, index: usize) {
        let Some(current) = self.group_names().get(index).map(|s| s.to_string()) else { return };
        let Some(name) = self.ask_section_name(tr!("重新命名標籤", "Rename section", "セクションの名前を変更"), &current, move |s, n| {
            sidebar::name_error(n, &s.bookmark_groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), Some(index))
        }) else { return };
        if name == current {
            return;
        }
        let mut settings = self.settings.clone();
        match settings.rename_group(index, &name) {
            Ok(()) => self.save_sections(settings, trf!("已把標籤「{current}」改名為「{name}」", "Renamed the section “{current}” to “{name}”", "セクション「{current}」の名前を「{name}」に変更しました")),
            Err(e) => self.show_error(&e),
        }
    }

    fn remove_section(&mut self, index: usize) {
        let Some(name) = self.group_names().get(index).map(|s| s.to_string()) else { return };
        let mut settings = self.settings.clone();
        settings.remove_group(index);
        self.save_sections(settings, trf!("已刪除標籤「{name}」，裡面的資料夾移回常用位置（資料夾本身沒有刪除）", "Deleted the section “{name}”; its folders went back to Favorites (the folders themselves weren't deleted)", "セクション「{name}」を削除しました。そのフォルダーはお気に入りに戻りました（フォルダー自体は削除されていません）"));
    }

    /// 第 `from` 個大標籤移到第 `slot` 個縫（0 是最上面）
    fn move_section(&mut self, from: usize, slot: usize) {
        let sections = self.settings.sidebar_sections();
        let Some(moved) = sidebar::move_to_slot(&sections, from, slot) else { return };
        let header = self.section_headers().get(from).map(|h| self.tree_item_text(*h)).unwrap_or_default();
        let mut settings = self.settings.clone();
        settings.set_sidebar_sections(&moved);
        self.save_sections(settings, trf!("已移動「{header}」", "Moved “{header}”", "「{header}」を移動しました"));
    }

    // ---------------------------------------------------------------- 拖曳大標籤

    /// 這個位置（樹狀圖用戶區座標）在大標籤的標題上
    fn section_at(&self, lparam: LPARAM) -> bool {
        let mut ht = TVHITTESTINFO { pt: POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }, flags: 0, hItem: 0 };
        let item = send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM);
        item != 0 && self.section_of(item).is_some()
    }

    /// 在大標籤的標題上按下左鍵：準備拖曳排序，沒有拖曳就是收起或展開（由這裡處理時回傳 true，樹狀圖不再處理這次按下）
    fn section_press(&mut self, lparam: LPARAM) -> bool {
        let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        let mut ht = TVHITTESTINFO { pt, flags: 0, hItem: 0 };
        let item = send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM);
        if item == 0 || self.section_of(item).is_none() {
            return false;
        }
        let Some(from) = self.section_headers().iter().position(|h| *h == item) else { return false };
        unsafe {
            SetFocus(self.tree);
            SetCapture(self.tree);
        }
        self.section_drag = Some(SectionDrag { item, from, start: pt, active: false, slot: None });
        true
    }

    fn section_move(&mut self, lparam: LPARAM) -> bool {
        let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        let Some(d) = self.section_drag.as_ref() else { return false };
        if !d.active {
            let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
            if (pt.x - d.start.x).abs() <= dx && (pt.y - d.start.y).abs() <= dy {
                return true;
            }
        }
        // 拖到側欄上下緣：捲動
        let c = client_rect(self.tree);
        if pt.y < c.top + self.s(16) {
            send(self.tree, WM_VSCROLL, SB_LINEUP, 0);
        } else if pt.y > c.bottom - self.s(16) {
            send(self.tree, WM_VSCROLL, SB_LINEDOWN, 0);
        }
        let slots = self.section_slots();
        let slot = slots.iter().enumerate().min_by_key(|(_, y)| (**y - pt.y).abs()).map(|(i, _)| i);
        let Some(d) = self.section_drag.as_mut() else { return true };
        if !d.active || d.slot != slot {
            d.active = true;
            d.slot = slot;
            invalidate(self.tree);
        }
        true
    }

    fn section_release(&mut self) -> bool {
        let Some(d) = self.section_drag.take() else { return false };
        unsafe {
            if GetCapture() == self.tree {
                ReleaseCapture();
            }
        }
        invalidate(self.tree);
        match (d.active, d.slot) {
            (true, Some(slot)) => self.move_section(d.from, slot),
            // 沒有拖曳，只是點一下：收起或展開
            (false, _) => self.toggle_section(d.item),
            _ => {}
        }
        true
    }

    /// 滑鼠被搶走、按了 Esc：取消拖曳，標籤留在原位。有在拖曳時回傳 true
    pub(super) fn cancel_section_drag(&mut self) -> bool {
        let Some(d) = self.section_drag.take() else { return false };
        unsafe {
            if GetCapture() == self.tree {
                ReleaseCapture();
            }
        }
        invalidate(self.tree);
        d.active
    }

    // ---------------------------------------------------------------- 拖曳資料夾釘選

    /// 樹狀圖偵測到拖曳（TVN_BEGINDRAG）：資料夾（釘選的、子資料夾、磁碟）可以拖到大標籤裡釘選或換位置
    fn begin_pin_drag(&mut self, item: HTREEITEM) {
        let Some(node) = self.nodes.get(&item) else { return };
        if !matches!(node.kind, NodeKind::Favorite { .. } | NodeKind::Folder | NodeKind::Drive) {
            return;
        }
        let path = node.path.clone();
        let label = self.tree_item_text(item);
        self.cancel_section_drag();
        unsafe {
            SetCapture(self.tree);
        }
        self.pin_drag = Some(PinDrag { path, label, target: None, merge: None });
        let mut p = cursor_pos();
        unsafe {
            ScreenToClient(self.tree, &mut p);
        }
        self.pin_move_to(p);
    }

    /// 可以放的位置：每個展開的大標籤（磁碟除外）裡，每個釘選的上緣與最後一個的下面；收起來的標籤放到最後面
    fn pin_targets(&self) -> Vec<PinTarget> {
        let headers = self.section_headers();
        let mut out = Vec::new();
        for (hi, &h) in headers.iter().enumerate() {
            let group = match self.section_of(h) {
                Some(Section::Favorites) => None,
                Some(Section::Group(i)) => Some(i),
                _ => continue,
            };
            let expanded = send(self.tree, TVM_GETITEMSTATE, h as usize, TVIS_EXPANDED as LPARAM) as u32 & TVIS_EXPANDED != 0;
            let Some(hr) = self.tree_row_rect(h) else { continue };
            if !expanded {
                out.push(PinTarget { group, slot: usize::MAX, y: None, header: h });
                continue;
            }
            let children = self.children_of(h);
            let pins: Vec<HTREEITEM> = children.iter().copied().filter(|c| self.nodes.get(c).is_some_and(|n| matches!(n.kind, NodeKind::Favorite { .. }))).collect();
            // 這個標籤的下緣：下一個標題的上緣，或最後一列的下緣
            let end = headers.get(hi + 1).and_then(|n| self.tree_row_rect(*n)).map(|r| r.top).or_else(|| {
                let last = send(self.tree, TVM_GETNEXTITEM, TVGN_LASTVISIBLE, 0) as HTREEITEM;
                (last != 0).then(|| self.tree_row_rect(last)).flatten().map(|r| r.bottom)
            });
            for (k, p) in pins.iter().enumerate() {
                if let Some(r) = self.tree_row_rect(*p) {
                    out.push(PinTarget { group, slot: k, y: Some(r.top), header: h });
                }
            }
            // 最後面：最後一個釘選（或「最近使用的檔案」、空標籤的提示）下面；「資源回收筒」在最後面時插在它上面
            let bin_row = children.last().filter(|c| self.nodes.get(c).is_some_and(|n| n.kind == NodeKind::Recycle)).and_then(|c| self.tree_row_rect(*c));
            let after = match (pins.last(), children.last()) {
                _ if bin_row.is_some() => bin_row.map(|r| r.top),
                (Some(_), _) => end,
                // 空的標籤：插在「把資料夾拖到這裡」那一列上
                (None, Some(c)) if self.nodes.get(c).is_some_and(|n| n.kind == NodeKind::Info) => self.tree_row_rect(*c).map(|r| r.top),
                (None, Some(c)) => self.tree_row_rect(*c).map(|r| r.bottom),
                (None, None) => Some(hr.bottom),
            };
            if let Some(y) = after {
                out.push(PinTarget { group, slot: pins.len(), y: Some(y), header: h });
            }
        }
        out
    }

    /// 拖曳中移動滑鼠：找最近的位置；在側欄外面就是沒有位置（放開是取消）
    fn pin_move_to(&mut self, pt: POINT) {
        let c = client_rect(self.tree);
        let inside = pt.x >= c.left && pt.x < c.right && pt.y >= c.top - self.s(4) && pt.y < c.bottom + self.s(4);
        if inside {
            if pt.y < c.top + self.s(16) {
                send(self.tree, WM_VSCROLL, SB_LINEUP, 0);
            } else if pt.y > c.bottom - self.s(16) {
                send(self.tree, WM_VSCROLL, SB_LINEDOWN, 0);
            }
        }
        let merge = if inside { self.pin_merge_row(pt) } else { None };
        let target = if inside && merge.is_none() {
            self.pin_targets()
                .into_iter()
                .min_by_key(|t| {
                    let y = t.y.unwrap_or_else(|| self.tree_row_rect(t.header).map(|r| (r.top + r.bottom) / 2).unwrap_or(i32::MAX / 2));
                    (y - pt.y).abs()
                })
                .filter(|t| self.pin_target_moves(t))
        } else {
            None
        };
        unsafe {
            SetCursor(LoadCursorW(0, (if target.is_some() || merge.is_some() { IDC_ARROW } else { IDC_NO }) as *const u16));
        }
        let Some(d) = self.pin_drag.as_mut() else { return };
        if d.target != target || d.merge != merge {
            d.target = target;
            d.merge = merge;
            invalidate(self.tree);
        }
    }

    /// 游標停在常用位置某個釘選的中段時回傳那一列（放開是和它組成新標籤）。上下各四分之一照舊是插在它前後
    fn pin_merge_row(&self, pt: POINT) -> Option<HTREEITEM> {
        let d = self.pin_drag.as_ref()?;
        if self.settings.bookmark_groups.len() >= sidebar::MAX_GROUPS {
            return None;
        }
        let path = paths::trim_end_sep(&d.path);
        if !paths::is_fully_qualified(path) && paths::unc_server(path).is_none() {
            return None;
        }
        let header = self.section_headers().into_iter().find(|h| self.section_of(*h) == Some(Section::Favorites))?;
        self.children_of(header).into_iter().find(|c| {
            let Some(n) = self.nodes.get(c).filter(|n| matches!(n.kind, NodeKind::Favorite { .. })) else { return false };
            let Some(r) = self.tree_row_rect(*c) else { return false };
            let edge = r.height() / 4;
            pt.y >= r.top + edge && pt.y < r.bottom - edge && !paths::eq_ignore_case(paths::trim_end_sep(&n.path), path)
        })
    }

    /// 放到這裡會不會改變什麼（拖回自己原來的位置不算）
    fn pin_target_moves(&self, t: &PinTarget) -> bool {
        let Some(d) = self.pin_drag.as_ref() else { return false };
        let mut favorites = self.settings.favorites.clone();
        let mut groups = self.settings.bookmark_groups.clone();
        sidebar::place_pin(&mut favorites, &mut groups, paths::trim_end_sep(&d.path), t.group, t.slot)
    }

    fn pin_move(&mut self, lparam: LPARAM) -> bool {
        if self.pin_drag.is_none() {
            return false;
        }
        let pt = POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) };
        let c = client_rect(self.tree);
        let m = self.s(6);
        if pt.x < c.left - m || pt.x >= c.right + m || pt.y < c.top - m || pt.y >= c.bottom + m {
            self.pin_drag_out();
        } else {
            self.pin_move_to(pt);
        }
        true
    }

    /// 拖出側欄：改成一般的拖放（可以複製或移動這個資料夾）。拖回側欄時拖放取消、繼續調整釘選。
    fn pin_drag_out(&mut self) {
        let Some(d) = self.pin_drag.take() else { return };
        unsafe {
            if GetCapture() == self.tree {
                ReleaseCapture();
            }
        }
        invalidate(self.tree);
        let path = d.path.clone();
        if !paths::is_fully_qualified(&path) {
            return;
        }
        // 一回到側欄裡面就取消拖放（拖出去要超過邊緣幾個像素，所以不會在邊緣來回切換）。
        // 拖放每次移動都先問要不要繼續、再交給底下的拖放目標，所以側欄自己的拖放目標不會收到這次拖放
        let mut back = RECT::default();
        let mut edge = POINT { x: client_rect(self.tree).right, y: 0 };
        unsafe {
            GetWindowRect(self.tree, &mut back);
            // 視窗右邊裁掉的捲軸那一段不算側欄
            ClientToScreen(self.tree, &mut edge);
        }
        back.right = edge.x;
        crate::win::crashlog::crumb("側欄：拖出資料夾");
        let returned = self.drag_out(self.tree, &[path], Some(&d.label), false, Some(back));
        if !returned {
            return;
        }
        unsafe {
            SetCapture(self.tree);
        }
        self.pin_drag = Some(PinDrag { path: d.path, label: d.label, target: None, merge: None });
        // 取消拖放的那一刻按鍵還按著；之後才放開的話樹狀圖收得到放開的訊息，已經放開了就不必繼續
        if !key_down(VK_LBUTTON) {
            self.cancel_pin_drag();
            return;
        }
        let mut p = cursor_pos();
        unsafe {
            ScreenToClient(self.tree, &mut p);
        }
        self.pin_move_to(p);
    }

    /// 放開：釘選到那個位置，或把已經釘選的搬過去
    fn pin_release(&mut self) -> bool {
        let Some(d) = self.pin_drag.take() else { return false };
        unsafe {
            if GetCapture() == self.tree {
                ReleaseCapture();
            }
        }
        invalidate(self.tree);
        let onto = d.merge.and_then(|row| self.nodes.get(&row)).map(|n| n.path.clone());
        if d.target.is_none() && onto.is_none() {
            return true;
        }
        let path = paths::trim_end_sep(&d.path).to_string();
        let pinned = self.is_pinned(&path);
        if !pinned && paths::unc_server(&path).is_none() && (!fs::is_dir(&path) || !paths::is_fully_qualified(&path)) {
            return true;
        }
        if !pinned && self.settings.favorites.len() >= feather_core::settings::MAX_FAVORITES {
            self.set_footer(trf!("最多只能釘選 {} 個資料夾", "You can pin up to {} folders", "ピン留めできるフォルダーは最大 {} 個です", feather_core::settings::MAX_FAVORITES));
            return true;
        }
        if let Some(onto) = onto {
            // 名稱視窗等滑鼠放開的訊息處理完再開（現在還在樹狀圖的訊息裡）
            self.pin_group_request = Some((onto, path));
            unsafe {
                PostMessageW(self.hwnd, app::WM_APP_PIN_GROUP, 0, 0);
            }
            return true;
        }
        let Some(t) = d.target else { return true };
        let mut settings = self.settings.clone();
        if !sidebar::place_pin(&mut settings.favorites, &mut settings.bookmark_groups, &path, t.group, t.slot) {
            return true;
        }
        let target = t.group.and_then(|g| settings.bookmark_groups.get(g)).map(|(n, _)| n.clone()).unwrap_or_else(|| tr!("常用位置", "Favorites", "お気に入り").into());
        let title = if pinned { pin_label(&path) } else { d.label };
        let message = if pinned && self.settings.group_of(&path) == t.group {
            trf!("已移動「{title}」", "Moved “{title}”", "「{title}」を移動しました")
        } else if pinned {
            trf!("已把「{title}」移到「{target}」", "Moved “{title}” to “{target}”", "「{title}」を「{target}」へ移動しました")
        } else {
            trf!("已把「{title}」釘選到「{target}」", "Pinned “{title}” to “{target}”", "「{title}」を「{target}」にピン留めしました")
        };
        crate::win::crashlog::crumb("側欄：拖曳釘選");
        self.save_sections(settings, message);
        true
    }

    /// 把一個資料夾拖到常用位置的另一個釘選上之後：問新標籤的名稱，兩個一起放進去
    pub(super) fn prompt_pin_group(&mut self) {
        let Some((onto, dragged)) = self.pin_group_request.take() else { return };
        let default = sidebar::free_name(tr!("新標籤", "New section", "新しいセクション"), &self.group_names());
        let check = |s: &feather_core::settings::Settings, n: &str| sidebar::name_error(n, &s.bookmark_groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), None);
        let Some(name) = self.ask_section_name(tr!("組成新標籤", "New section from two folders", "2つのフォルダーから新しいセクションを作成"), &default, check) else { return };
        let mut settings = self.settings.clone();
        match settings.group_pins(&name, &onto, &dragged) {
            Ok(_) => {
                let (first, second) = (pin_label(&onto), pin_label(&dragged));
                self.save_sections(settings, trf!("已把「{first}」和「{second}」組成標籤「{name}」", "Put “{first}” and “{second}” into the new section “{name}”", "「{first}」と「{second}」を新しいセクション「{name}」に入れました"));
            }
            Err(e) => self.show_error(&e),
        }
    }

    /// 滑鼠被搶走、按了 Esc：取消拖曳。有在拖曳時回傳 true
    pub(super) fn cancel_pin_drag(&mut self) -> bool {
        let Some(_) = self.pin_drag.take() else { return false };
        unsafe {
            if GetCapture() == self.tree {
                ReleaseCapture();
            }
        }
        invalidate(self.tree);
        true
    }

    /// 正在拖曳的資料夾停在 `item` 上、放開會和它組成新標籤
    fn pin_merging(&self, item: HTREEITEM) -> bool {
        self.pin_drag.as_ref().is_some_and(|d| d.merge == Some(item))
    }

    /// 拖曳資料夾時，放開後會插入的位置的高度
    fn pin_drop_y(&self) -> Option<i32> {
        self.pin_drag.as_ref().and_then(|d| d.target).and_then(|t| t.y)
    }

    /// 拖曳資料夾到收起來的標籤上：標示那個標題
    fn pin_drop_header(&self) -> Option<HTREEITEM> {
        self.pin_drag.as_ref().and_then(|d| d.target).filter(|t| t.y.is_none()).map(|t| t.header)
    }

    /// 拖曳大標籤時，放開後會移到的縫的高度（放回原處時沒有）
    fn section_drop_y(&self) -> Option<i32> {
        let d = self.section_drag.as_ref().filter(|d| d.active)?;
        let slot = d.slot.filter(|s| *s != d.from && *s != d.from + 1)?;
        let c = client_rect(self.tree);
        self.section_slots().get(slot).map(|y| (*y).clamp(c.top + self.s(2), (c.bottom - self.s(2)).max(c.top + self.s(2))))
    }

    /// 側欄「資源回收筒」的右鍵選單：開啟、清空（空的時候不能按）
    fn recycle_node_menu(&mut self, item: HTREEITEM, pt: POINT) {
        let empty = crate::win::recyclebin::count() == Some(0);
        let items = vec![
            Cmd::new(id::OPEN, tr!("開啟", "Open", "開く"), glyph::OPEN),
            Cmd::new(id::EMPTY_BIN, tr!("清空資源回收筒", "Empty Recycle Bin", "ごみ箱を空にする"), glyph::DELETE).enabled(!empty),
        ];
        match shellmenu::popup(self.hwnd, &[Part::Ours(items)], None, true, &[], Some(id::OPEN), pt) {
            Some(Pick::Ours(id::OPEN)) => self.tree_navigate(item),
            Some(Pick::Ours(id::EMPTY_BIN)) => self.empty_recycle_bin(),
            _ => {}
        }
    }

    pub(super) fn tree_context_menu(&mut self, pt: POINT, keyboard: bool) {
        self.hide_preview();
        let item = if keyboard {
            send(self.tree, TVM_GETNEXTITEM, TVGN_CARET, 0)
        } else {
            let mut p = pt;
            unsafe {
                ScreenToClient(self.tree, &mut p);
            }
            let mut ht = TVHITTESTINFO { pt: p, flags: 0, hItem: 0 };
            send(self.tree, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM)
        };
        let pt = if keyboard {
            let r = client_rect(self.tree);
            let mut p = POINT { x: r.left + self.s(40), y: r.top + self.s(20) };
            unsafe {
                ClientToScreen(self.tree, &mut p);
            }
            p
        } else {
            pt
        };
        // 側欄的空白處、大標籤的標題、空標籤裡的提示：標籤的選單（新增、改名、刪除、移動）
        let Some(node) = self.nodes.get(&item) else {
            self.section_menu(None, pt, false);
            return;
        };
        if node.kind == NodeKind::Info || node.kind == NodeKind::Header {
            let header = if node.kind == NodeKind::Header { item } else { send(self.tree, TVM_GETNEXTITEM, TVGN_PARENT, item) };
            let section = self.section_of(header);
            if node.kind == NodeKind::Header || section.is_some_and(|s| matches!(s, Section::Group(_))) {
                self.section_menu(section, pt, false);
            }
            return;
        }
        if node.kind == NodeKind::Recycle {
            self.recycle_node_menu(item, pt);
            return;
        }
        if node.kind == NodeKind::ThisPc {
            self.this_pc_menu(item, pt);
            return;
        }
        if node.kind == NodeKind::Network {
            self.network_node_menu(item, pt);
            return;
        }
        let Some(path) = self.node_path(item) else { return };
        let kind = self.nodes.get(&item).map(|n| n.kind);
        // 內建的常用位置（桌面、文件、下載…）一直都在，不需要釘選
        let builtin = matches!(kind, Some(NodeKind::Favorite { custom: false }));
        self.location_menu(path, builtin, Some(item), pt);
    }

    /// 側欄「本機」的右鍵選單
    fn this_pc_menu(&mut self, item: HTREEITEM, pt: POINT) {
        let items = vec![
            Cmd::new(id::OPEN, tr!("開啟", "Open", "開く"), glyph::OPEN),
            Cmd::new(id::OPEN_NEW_TAB, tr!("在新分頁開啟", "Open in new tab", "新しいタブで開く"), glyph::OPEN_NEW_TAB),
        ];
        match shellmenu::popup(self.hwnd, &[Part::Ours(items)], None, true, &[], Some(id::OPEN), pt) {
            Some(Pick::Ours(id::OPEN)) => self.tree_navigate(item),
            Some(Pick::Ours(id::OPEN_NEW_TAB)) => {
                let side = self.active_side();
                self.open_tab(side, paths::DRIVES_PAGE);
            }
            _ => {}
        }
    }

    /// 資料夾位置（側欄的資料夾與磁碟、「本機」頁的磁碟卡片）的右鍵選單。
    /// `tree_item`：從側欄開的（刪除後要跟著更新側欄）
    pub(super) fn location_menu(&mut self, path: String, builtin: bool, tree_item: Option<HTREEITEM>, pt: POINT) {
        let pinned = self.is_pinned(&path);
        let is_root = paths::parent(&path).is_none();
        // 手機等裝置上的資料夾：Windows 的命令列、釘選用不上
        let device = paths::is_device_path(&path);
        // 網路上的電腦（`\\nas`）不是資料夾：沒有剪下、複製、刪除和 PowerShell；內容用 Windows 自己的
        let server = paths::unc_server(&path).is_some();
        // 「本機」頁上的網路位置只是捷徑：不給剪下和刪除（會動到真正的資料夾），也沒有 PowerShell、內容和 Windows 的選單（要先連過去，離線時會卡住）
        let link = tree_item.is_none() && self.is_net_place(&path);
        // 版面同清單的右鍵選單：開啟／編輯／整理，接著是 Windows 與已安裝程式的項目，最後是內容
        let mut open = vec![
            Cmd::new(id::OPEN, tr!("開啟", "Open", "開く"), glyph::OPEN),
            Cmd::new(id::OPEN_NEW_TAB, tr!("在新分頁開啟", "Open in new tab", "新しいタブで開く"), glyph::OPEN_NEW_TAB),
        ];
        if !device && !server && !link {
            open.push(Cmd::new(id::OPEN_POWERSHELL, super::pane::powershell_text(), glyph::TERMINAL));
        }
        let edit = if server {
            Vec::new()
        } else if link {
            vec![Cmd::new(id::COPY, tr!("複製", "Copy", "コピー"), glyph::COPY)]
        } else {
            vec![
                Cmd::new(id::CUT, tr!("剪下", "Cut", "切り取り"), glyph::CUT).enabled(!is_root),
                Cmd::new(id::COPY, tr!("複製", "Copy", "コピー"), glyph::COPY).enabled(!(device && is_root)),
                Cmd::new(id::DELETE, tr!("刪除", "Delete", "削除"), glyph::DELETE).enabled(!is_root),
            ]
        };
        let mut organize = Vec::new();
        if pinned {
            if !self.settings.bookmark_groups.is_empty() {
                organize.push(Cmd::new(BOOKMARK_MOVE, tr!("移到其他標籤…", "Move to another section…", "別のセクションへ移動…"), glyph::FOLDER));
            }
            organize.push(Cmd::new(id::REMOVE_FAVORITE, tr!("從常用位置取消釘選", "Unpin from Favorites", "お気に入りからピン留めを外す"), glyph::UNPIN));
        } else if !builtin && !device {
            organize.push(Cmd::new(id::ADD_FAVORITE, tr!("釘選到常用位置", "Pin to Favorites", "お気に入りにピン留め"), glyph::PIN));
        }
        organize.push(Cmd::new(id::COPY_PATH, tr!("複製路徑", "Copy path", "パスのコピー"), glyph::LINK));
        let last = if link {
            vec![Cmd::new(PLACE_REMOVE, tr!("移除這個網路位置…", "Remove this network location…", "このネットワークの場所を削除…"), glyph::DELETE)]
        } else if server {
            Vec::new()
        } else { vec![Cmd::new(id::PROPERTIES, tr!("內容", "Properties", "プロパティ"), glyph::PROPERTIES)] };
        // 網路上的電腦只在列出過時接 Windows 的選單：沒列出過要先連到那台電腦，離線時整個視窗會卡住
        let shell = (!link && (!server || super::network::info(&path).is_some())).then(|| Source::Items(vec![path.clone()]));
        let parts = [Part::Ours(open), Part::Ours(edit), Part::Ours(organize), Part::Shell, Part::Ours(last)];
        let hidden = if server { super::pane::NETWORK_HIDDEN_VERBS } else { TREE_HIDDEN_VERBS };
        // 精簡右鍵選單（按住 Shift 直接開完整的）
        let picked = if self.settings.compact_menu && !key_down(VK_SHIFT) {
            let (show, hide) = (self.settings.compact_show.clone(), self.settings.compact_hide.clone());
            let key: fn(u16) -> &'static str = |cmd| match cmd {
                BOOKMARK_MOVE => "pin",
                PLACE_REMOVE => "delete",
                _ => super::pane::menu_key(cmd),
            };
            let compact = parts.iter().map(|p| match p { Part::Ours(c) => Part::Ours(shellmenu::keep_cmds(c, key, &show, &hide)), _ => Part::Shell }).collect();
            shellmenu::popup_compact(self.hwnd, compact, &parts, (show, hide), shell, true, hidden, Some(id::OPEN), pt)
        } else {
            shellmenu::popup(self.hwnd, &parts, shell, true, hidden, Some(id::OPEN), pt)
        };
        let cmd = match picked {
            None => return,
            Some(Pick::Shell(menu, cmd)) => {
                self.run_shell_command(&menu, cmd, vec![path.clone()], &path, pt);
                return;
            }
            Some(Pick::Ours(cmd)) => cmd,
        };
        match cmd {
            BOOKMARK_MOVE => {
                let current = self.settings.group_of(&path);
                let names: Vec<String> = self.group_names().iter().map(|s| s.to_string()).collect();
                let mut choices = vec![super::menu::Item::radio(1, tr!("常用位置", "Favorites", "お気に入り"), current.is_none())];
                for (i, name) in names.iter().enumerate() {
                    choices.push(super::menu::Item::radio((i + 2) as u16, name, current == Some(i)));
                }
                if let Some(choice) = super::menu::popup_at(self.hwnd, pt, &choices) {
                    let group = (choice >= 2).then(|| choice as usize - 2);
                    if group != current {
                        let mut settings = self.settings.clone();
                        settings.move_bookmark(&path, group);
                        let target = group.and_then(|g| names.get(g).cloned()).unwrap_or_else(|| tr!("常用位置", "Favorites", "お気に入り").into());
                        let title = pin_label(&path);
                        self.save_sections(settings, trf!("已把「{title}」移到「{target}」", "Moved “{title}” to “{target}”", "「{title}」を「{target}」へ移動しました"));
                    }
                }
            }
            id::OPEN => {
                let tab = self.active_tab_id();
                self.navigate(tab, &path, NavKind::Normal, vec![]);
            }
            id::OPEN_NEW_TAB => {
                let side = self.active_side();
                self.open_tab(side, &path);
            }
            id::OPEN_POWERSHELL => self.open_powershell(&path),
            id::ADD_FAVORITE => self.add_favorites(vec![path]),
            id::REMOVE_FAVORITE => self.remove_favorite(&path),
            id::CUT | id::COPY => self.clipboard_paths(vec![path], cmd == id::CUT),
            // 按住 Shift 點「刪除」：永久刪除
            id::DELETE => {
                if self.delete_paths(vec![path.clone()], key_down(VK_SHIFT)) {
                    if let Some(item) = tree_item {
                        self.pending_tree_delete = Some((item, path));
                    }
                }
            }
            id::COPY_PATH => {
                if let Err(e) = clipboard::set_text(self.hwnd, &paths::friendly(&path)) {
                    self.show_error(&e);
                }
            }
            PLACE_REMOVE => self.remove_net_place(&path),
            id::PROPERTIES => fileops::show_properties(self.hwnd, &path),
            _ => {}
        }
    }
}

unsafe extern "system" fn tree_subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if let Some(a) = app::app_opt() {
        // 細線捲軸（收合的側欄照舊不顯示，見 scrollbar.rs）
        match msg {
            WM_NCCALCSIZE if !a.rail() => {
                let window = *(lparam as *const RECT);
                let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
                super::scrollbar::reserve_right(lparam, window, super::scrollbar::native_size(a.theme.dpi).0);
                return result;
            }
            WM_MOUSEMOVE => a.bar_pointer_from(hwnd, lparam),
            WM_MOUSELEAVE => a.bar_pointer(None),
            _ => {}
        }
        match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL => {
                a.hide_preview();
                a.hide_rail_tip();
            }
            // 收合的側欄：游標停著顯示名稱
            WM_MOUSEMOVE if a.rail() => {
                track_mouse_leave(hwnd);
                a.rail_hover(get_x_lparam(lparam), get_y_lparam(lparam));
            }
            WM_MOUSELEAVE | WM_KEYDOWN => a.hide_rail_tip(),
            _ => {}
        }
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
            a.tree_keyboard = false;
        }
        // 大標籤的標題：按住拖曳調整順序（點一下不收合）
        match msg {
            WM_LBUTTONDOWN if a.section_press(lparam) => return 0,
            // 連點兩下的第二下：已經收起又展開過一次，不再交給樹狀圖切換
            WM_LBUTTONDBLCLK if a.section_at(lparam) => return 0,
            WM_MOUSEMOVE if a.section_move(lparam) => return 0,
            WM_LBUTTONUP if a.section_release() => return 0,
            // 拖曳資料夾到大標籤裡（TVN_BEGINDRAG 開始後由側欄追蹤滑鼠）
            WM_MOUSEMOVE if a.pin_move(lparam) => return 0,
            WM_LBUTTONUP if a.pin_release() => return 0,
            WM_CAPTURECHANGED => {
                a.cancel_section_drag();
                // 自己放開滑鼠（pin_release）時已經拿掉了；這裡是被別的視窗搶走
                if lparam as HWND != hwnd {
                    a.cancel_pin_drag();
                }
            }
            _ => {}
        }
        // 中鍵點資料夾：在新分頁開啟
        if msg == WM_MBUTTONUP {
            let mut ht = TVHITTESTINFO { pt: POINT { x: get_x_lparam(lparam), y: get_y_lparam(lparam) }, flags: 0, hItem: 0 };
            let item = send(hwnd, TVM_HITTEST, 0, &mut ht as *mut TVHITTESTINFO as LPARAM);
            if item != 0 && ht.flags & a.tree_hit_flags() != 0 {
                let this_pc = a.nodes.get(&item).is_some_and(|n| n.kind == NodeKind::ThisPc);
                if let Some(path) = a.node_path(item).or_else(|| this_pc.then(|| paths::DRIVES_PAGE.to_string())) {
                    a.open_from_middle_click(a.active_side(), &path);
                }
            }
            return 0;
        }
    }
    let result = (comctl().def_subclass_proc)(hwnd, msg, wparam, lparam);
    // 滾輪、鍵盤、打字跳到資料夾、拖放到邊緣自動捲動：重畫時看位置變了沒
    if msg == WM_PAINT {
        if let Some(a) = app::app_opt() {
            a.bar_observe(super::scrollbar::TREE_BAR);
        }
    }
    result
}

// ---------------------------------------------------------------- 位置圖示

/// 側欄項目的圖示種類。常用資料夾（桌面、文件、下載…）不論出現在哪一層都用自己的圖示。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    ThisPc,
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    /// OneDrive
    Cloud,
    ICloud,
    Folder,
    Recent,
    Projects,
    RecycleBin,
    SystemDrive,
    Drive,
    Removable,
    NetworkDrive,
    Disc,
    /// 手機等沒有磁碟代號的裝置
    Phone,
    /// 「網路」
    Network,
    /// 網路上的電腦（`\\名稱`）
    Computer,
}

impl Place {
    /// 全部的種類，照設定「自訂圖示」列出的順序（同 feather_core::customicons::KINDS）
    pub(super) const ALL: [Place; 22] = [
        Place::ThisPc,
        Place::Home,
        Place::Desktop,
        Place::Documents,
        Place::Downloads,
        Place::Pictures,
        Place::Music,
        Place::Videos,
        Place::Cloud,
        Place::ICloud,
        Place::Folder,
        Place::Recent,
        Place::Projects,
        Place::RecycleBin,
        Place::SystemDrive,
        Place::Drive,
        Place::Removable,
        Place::NetworkDrive,
        Place::Disc,
        Place::Phone,
        Place::Network,
        Place::Computer,
    ];

    /// 圖形與顏色（避開綠色，與篩選籤的色點同一系列）。
    pub(super) fn style(self, accent: COLORREF) -> (char, COLORREF) {
        use theme::glyph;
        match self {
            Place::ThisPc => (glyph::THIS_PC, accent),
            Place::Home => (glyph::HOME, accent),
            Place::Desktop => (glyph::MONITOR, rgb(84, 136, 208)),
            Place::Documents => (glyph::DOCUMENT, rgb(104, 118, 196)),
            Place::Downloads => (glyph::DOWNLOAD, rgb(46, 146, 190)),
            Place::Pictures => (glyph::PHOTO, rgb(222, 104, 112)),
            Place::Music => (glyph::MUSIC, rgb(204, 96, 156)),
            Place::Videos => (glyph::VIDEO, rgb(140, 108, 206)),
            // 簡約樣式下兩朵雲是自己畫的（實心、空心，見 cloud_stroke），這裡的字只在畫不出來時用
            Place::Cloud => (glyph::CLOUD, rgb(56, 128, 220)),
            Place::ICloud => (glyph::CLOUD, rgb(28, 160, 196)),
            Place::Folder => (glyph::FOLDER_FILL, rgb(218, 160, 48)),
            Place::Recent => (glyph::HISTORY, rgb(46, 146, 190)),
            Place::Projects => (glyph::STATUS, rgb(214, 118, 52)),
            Place::RecycleBin => (glyph::DELETE, rgb(112, 122, 140)),
            Place::SystemDrive => (glyph::HARD_DRIVE, accent),
            Place::Drive => (glyph::HARD_DRIVE, rgb(112, 122, 140)),
            Place::Removable => (glyph::USB, rgb(212, 136, 56)),
            Place::NetworkDrive => (glyph::MAP_DRIVE, rgb(70, 128, 200)),
            Place::Disc => (glyph::HARD_DRIVE, rgb(150, 110, 190)),
            Place::Phone => (glyph::PHONE, rgb(212, 136, 56)),
            Place::Network => (glyph::NETWORK, accent),
            Place::Computer => (glyph::MONITOR, rgb(70, 128, 200)),
        }
    }
}

/// 預設釘選的資料夾（第一次開啟時加進常用位置，見 sidebar::seed_pins）：使用者、桌面、文件、下載、圖片、音樂、影片、OneDrive，
/// 存在的才加
pub(super) fn default_pin_paths() -> Vec<String> {
    known_places().iter().map(|(p, _)| paths::trim_end_sep(p).to_string()).filter(|p| fs::is_dir(p)).collect()
}

/// 釘選在側欄上的名稱：Windows 的常用資料夾用中文名稱（桌面、文件…，不管實際的資料夾名稱是不是 Desktop），
/// 其他用資料夾名稱
pub(super) fn pin_label(path: &str) -> String {
    let known = known_places().iter().find(|(p, _)| paths::same_path(p, path)).map(|(_, place)| *place);
    match known {
        Some(Place::Home) => tr!("使用者", "User", "ユーザー").into(),
        Some(Place::Desktop) => tr!("桌面", "Desktop", "デスクトップ").into(),
        Some(Place::Documents) => tr!("文件", "Documents", "ドキュメント").into(),
        Some(Place::Downloads) => tr!("下載", "Downloads", "ダウンロード").into(),
        Some(Place::Pictures) => tr!("圖片", "Pictures", "ピクチャ").into(),
        Some(Place::Music) => tr!("音樂", "Music", "音楽").into(),
        Some(Place::Videos) => tr!("影片", "Videos", "ビデオ").into(),
        Some(Place::ICloud) => tr!("iCloud 雲碟", "iCloud Drive", "iCloud Drive").into(),
        Some(Place::Cloud) => "OneDrive".into(),
        _ => paths::tab_title(path),
    }
}

fn known_places() -> &'static [(String, Place)] {
    static KNOWN: std::sync::OnceLock<Vec<(String, Place)>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(|| {
        let mut v = vec![(fs::profile_dir(), Place::Home)];
        for (id, place) in [
            (&fs::FOLDERID_DESKTOP, Place::Desktop),
            (&fs::FOLDERID_DOCUMENTS, Place::Documents),
            (&fs::FOLDERID_DOWNLOADS, Place::Downloads),
            (&fs::FOLDERID_PICTURES, Place::Pictures),
            (&fs::FOLDERID_MUSIC, Place::Music),
            (&fs::FOLDERID_VIDEOS, Place::Videos),
            (&fs::FOLDERID_SKYDRIVE, Place::Cloud),
        ] {
            if let Some(path) = fs::known_folder(id) {
                v.push((path, place));
            }
        }
        if let Some(path) = icloud_dir() {
            v.push((path.to_string(), Place::ICloud));
        }
        v
    })
}

/// iCloud 雲碟的資料夾：先看檔案總管導覽窗格登記的位置（改過位置的找得到），再看使用者資料夾裡的預設位置
pub(super) fn icloud_dir() -> Option<&'static str> {
    static DIR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        const NAMESPACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";
        let registered = RegKey::open(HKEY_CURRENT_USER, NAMESPACE).map(|k| k.subkeys()).unwrap_or_default().into_iter().find_map(|id| {
            let class = format!(r"Software\Classes\CLSID\{id}");
            let name = RegKey::open(HKEY_CURRENT_USER, r"Software\Classes\CLSID")?.default_value(&id).unwrap_or_default();
            let target = reg_string(HKEY_CURRENT_USER, &format!(r"{class}\Instance\InitPropertyBag"), "TargetFolderPath")?;
            (feather_core::sidebar::is_icloud_drive(&name, &target) && fs::is_dir(&target)).then_some(target)
        });
        registered.or_else(|| ["iCloudDrive", "iCloud Drive"].iter().map(|n| paths::join(&fs::profile_dir(), n)).find(|p| fs::is_dir(p)))
    })
    .as_deref()
}

/// 兩種雲端資料夾在簡約樣式下的畫法：`Some(0.0)` 是實心雲，大於 0 是空心雲（外框粗細，相對於寬度）
pub(super) fn cloud_stroke(place: Place) -> Option<f32> {
    match place {
        Place::Cloud => Some(0.0),
        Place::ICloud => Some(0.12),
        _ => None,
    }
}

/// 這台電腦上的雲端同步資料夾（OneDrive 的個人與公司資料夾、iCloud 雲碟）：裡面的項目標同步狀態
pub(super) fn cloud_roots() -> &'static [String] {
    static ROOTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut v: Vec<String> = Vec::new();
        let env = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"].iter().filter_map(|n| std::env::var(n).ok());
        for path in env.chain(fs::known_folder(&fs::FOLDERID_SKYDRIVE)).chain(icloud_dir().map(str::to_string)) {
            let path = paths::trim_end_sep(&path).to_string();
            if !path.is_empty() && !v.iter().any(|p| paths::same_path(p, &path)) && fs::is_dir(&path) {
                v.push(path);
            }
        }
        v
    })
}

/// 磁碟的圖示種類（系統磁碟、其他磁碟、USB、網路、光碟）
pub(super) fn drive_place(path: &str) -> Place {
    let w = wide(path);
    let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
    let system = std::env::var("SystemDrive").is_ok_and(|d| !d.is_empty() && path.to_ascii_uppercase().starts_with(&d.to_ascii_uppercase()));
    match kind {
        DRIVE_REMOVABLE => Place::Removable,
        DRIVE_REMOTE => Place::NetworkDrive,
        DRIVE_CDROM => Place::Disc,
        _ if system => Place::SystemDrive,
        _ => Place::Drive,
    }
}

fn place_of(node: &Node) -> Option<Place> {
    match node.kind {
        NodeKind::Header | NodeKind::Info => None,
        NodeKind::Recent => Some(Place::Recent),
        NodeKind::Projects => Some(Place::Projects),
        NodeKind::Recycle => Some(Place::RecycleBin),
        NodeKind::ThisPc => Some(Place::ThisPc),
        NodeKind::Drive => Some(drive_place(&node.path)),
        NodeKind::Device => Some(Place::Phone),
        NodeKind::Network => Some(Place::Network),
        NodeKind::Favorite { .. } | NodeKind::Folder => Some(folder_place(&node.path)),
    }
}

/// 資料夾的圖示種類：Windows 的常用資料夾用自己的，其他是一般資料夾
pub(super) fn folder_place(path: &str) -> Place {
    if paths::is_device_root(path) {
        return Place::Phone;
    }
    if path == paths::NETWORK_PAGE {
        return Place::Network;
    }
    if paths::unc_server(path).is_some() {
        return Place::Computer;
    }
    known_places().iter().find(|(p, _)| paths::same_path(p, path)).map(|(_, place)| *place).unwrap_or(Place::Folder)
}
