//! Transfer a tab over private pipes. The source closes only after the destination has loaded it.
//!
//! 拖到另一個已經開著的 Stillfeather 視窗（見 tabs::peer_at）：同樣的內容以 WM_COPYDATA（[`MERGE_TAG`]）送過去，
//! 那個視窗收下（回傳 1）後這邊才關掉分頁；它在放開的位置插入新分頁、載入完再套用篩選與搜尋。
use super::*;
use feather_core::json::{self, Value};
use feather_core::searchquery::Ymd;
use std::io::{BufRead, Read, Write};
use std::process::{Command, Stdio};

/// WM_COPYDATA 的 dwData（"FFT1"）：把分頁移到這個視窗，內容是 UTF-16 的 [`Transfer`]（x、y 是放開的螢幕座標）
pub(super) const MERGE_TAG: usize = 0x4646_5431;
/// 移過去的分頁資料上限（上一頁／下一頁紀錄很長時）
const MERGE_MAX_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct Transfer {
    pub x: i32,
    pub y: i32,
    path: String,
    back: Vec<String>,
    forward: Vec<String>,
    selected: Vec<String>,
    query: String,
    search: bool,
    global: bool,
    recursive: bool,
    sort: usize,
    desc: bool,
    category: Category,
    date: Option<DateSpec>,
    size: Option<SizeRange>,
    /// 分頁顯示的是資源回收筒（`path` 是原本的資料夾）
    recycle: bool,
    /// 分頁顯示的是「專案」頁（`path` 是原本的資料夾）
    projects: bool,
    /// 鎖定的分頁（見 `Tab::locked`）
    locked: bool,
}

fn encode_date(date: Option<DateSpec>) -> String {
    match date {
        None => "-".into(),
        Some(DateSpec::LastDays(n)) => format!("days {n}"),
        Some(DateSpec::Range { from, to }) => {
            let endpoint = |d: Option<Ymd>| d.map_or("-".into(), |d| d.text());
            format!("range {} {}", endpoint(from), endpoint(to))
        }
        Some(d) => DATE_PRESETS.iter().position(|p| *p == d).unwrap().to_string(),
    }
}

fn decode_date(text: &str) -> Option<Option<DateSpec>> {
    fn endpoint(s: &str) -> Option<Option<Ymd>> {
        if s == "-" { return Some(None) }
        let mut n = s.split('-');
        Ymd::new(n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?).map(Some)
    }
    if text == "-" { return Some(None) }
    let fields: Vec<_> = text.split_whitespace().collect();
    Some(Some(match fields.as_slice() {
        ["range", a, b] => DateSpec::Range { from: endpoint(a)?, to: endpoint(b)? },
        ["days", n] => DateSpec::LastDays(n.parse().ok()?),
        [n] => *DATE_PRESETS.get(n.parse::<usize>().ok()?)?,
        _ => return None,
    }))
}

impl Transfer {
    fn encode(&self) -> String {
        let strings = |v: &[String]| format!("[{}]", v.iter().map(|s| json::quote(s)).collect::<Vec<_>>().join(","));
        let flags = format!("{} {} {} {} {} {} {} {} {} {} {}", self.x, self.y, self.search, self.global, self.recursive, self.sort, self.desc, self.category as usize, self.recycle, self.projects, self.locked);
        let size = self.size.map_or("-".into(), |s| format!("{} {}", s.min, s.max));
        [flags, size, encode_date(self.date), json::quote(&self.path), json::quote(&self.query),
            strings(&self.back), strings(&self.forward), strings(&self.selected)].join("\n")
    }

    /// 另一個 Stillfeather 視窗以 WM_COPYDATA 送來的分頁；不是的話回傳 None
    pub(super) unsafe fn from_copydata(lparam: LPARAM) -> Option<Self> {
        let cds = (lparam as *const COPYDATASTRUCT).as_ref()?;
        if cds.dwData != MERGE_TAG || cds.cbData % 2 != 0 || cds.cbData as usize > MERGE_MAX_BYTES || cds.lpData.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2);
        Self::decode(&String::from_utf16(data).ok()?)
    }

    fn decode(data: &str) -> Option<Self> {
        let mut lines = data.lines();
        let mut flags = lines.next()?.split_whitespace();
        let mut sizes = lines.next()?.split_whitespace();
        let min = sizes.next()?;
        let size = if min == "-" { None } else { Some(SizeRange { min: min.parse().ok()?, max: sizes.next()?.parse().ok()? }) };
        let date = decode_date(lines.next()?)?;
        let string = |s: &str| match json::parse(s).ok()? { Value::Str(s) => Some(s), _ => None };
        let list = |s: &str| {
            let Value::Arr(v) = json::parse(s).ok()? else { return None };
            v.into_iter().map(|v| match v { Value::Str(s) => Some(s), _ => None }).collect::<Option<Vec<_>>>()
        };
        Some(Self { x: flags.next()?.parse().ok()?, y: flags.next()?.parse().ok()?,
            search: flags.next()?.parse().ok()?, global: flags.next()?.parse().ok()?, recursive: flags.next()?.parse().ok()?,
            sort: flags.next()?.parse().ok()?, desc: flags.next()?.parse().ok()?,
            category: *category::ALL.get(flags.next()?.parse::<usize>().ok()?)?, size, date,
            // 舊版送來的沒有這一項
            recycle: flags.next() == Some("true"),
            projects: flags.next() == Some("true"),
            locked: flags.next() == Some("true"),
            path: string(lines.next()?)?, query: string(lines.next()?)?, back: list(lines.next()?)?,
            forward: list(lines.next()?)?, selected: list(lines.next()?)?,
        })
    }
}

pub(in crate::win) fn run_detached() -> i32 {
    let mut data = String::new();
    if std::io::stdin().read_to_string(&mut data).is_err() { return 1 }
    let Some(t) = Transfer::decode(&data) else { return 1 };
    run_window(Vec::new(), None, Some(t))
}

fn launch(transfer: Transfer) -> Result<(), String> {
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("--detached-tab").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    child.stdin.take().unwrap().write_all(transfer.encode().as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut reply).map_err(|e| e.to_string())?;
    if reply.trim() == "ready" { Ok(()) } else {
        Err(tr!("新視窗未能載入分頁。", "The new window could not load the tab.", "新しいウィンドウでタブを読み込めませんでした。").into())
    }
}

/// 把分頁送給另一個 Stillfeather 視窗；它收下了回傳 true
fn send_merge(peer: HWND, transfer: &Transfer) -> bool {
    let data: Vec<u16> = transfer.encode().encode_utf16().collect();
    if data.len() * 2 > MERGE_MAX_BYTES {
        return false;
    }
    let cds = COPYDATASTRUCT { dwData: MERGE_TAG, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as *const std::ffi::c_void };
    let mut result: usize = 0;
    unsafe {
        // 使用者正在這個視窗拖曳（前景）：讓那個視窗可以把自己拉到前面
        let mut pid = 0u32;
        GetWindowThreadProcessId(peer, &mut pid);
        AllowSetForegroundWindow(pid);
        let ok = SendMessageTimeoutW(peer, WM_COPYDATA, 0, &cds as *const COPYDATASTRUCT as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut result);
        ok != 0 && result == 1
    }
}

impl App {
    /// 要移到別的視窗的分頁的內容；`x`、`y` 是新視窗的位置或放開的螢幕座標
    fn transfer_of(&self, id: TabId, x: i32, y: i32) -> Option<Transfer> {
        let tab = self.tabs.get(&id)?;
        Some(Transfer { x, y, path: tab.display_path(), back: tab.back.clone(), forward: tab.forward.clone(),
            selected: self.bound_selection_paths(id), query: tab.query.clone(), search: tab.search_mode && tab.recycle.is_none() && !tab.projects, global: tab.search_global,
            recursive: tab.recursive, sort: tab.sort_col, desc: tab.desc, category: tab.filter, date: tab.date.map(|d| d.0), size: tab.size,
            recycle: tab.recycle.is_some(), projects: tab.projects, locked: tab.locked })
    }

    /// 分頁拖到另一個 Stillfeather 視窗的分頁列放開（見 tabs::peer_at）：送過去，那個視窗收下了就關掉這邊的
    /// （獨立視窗移走最後一個分頁就關閉視窗）
    pub(super) fn merge_tab(&mut self, side: Side, index: usize, pt: POINT) {
        let Some(peer) = tabs::peer_at(pt) else { return };
        let Some(&id) = self.ws.group(side).tabs.get(index) else { return };
        if self.detaching.contains(&id) { return }
        let Some(transfer) = self.transfer_of(id, pt.x, pt.y) else { return };
        if !send_merge(peer, &transfer) {
            self.show_error(tr!("無法把分頁移到另一個視窗。", "Couldn't move the tab to the other window.", "タブを別のウィンドウに移動できませんでした。"));
            return;
        }
        crate::win::crashlog::crumb("分頁：移到另一個視窗");
        bring_to_front(peer);
        // 鎖定跟著分頁過去了：獨立視窗的最後一個分頁關掉時不要再記下來
        if let Some(t) = self.tabs.get_mut(&id) {
            t.locked = false;
        }
        if let Some(i) = self.ws.group(side).tabs.iter().position(|t| *t == id) {
            self.close_tab(side, i);
        }
    }

    /// 另一個 Stillfeather 視窗以 WM_COPYDATA 送來分頁：先收下，稍後（WM_APP_MERGE）再插入，不在對方等待回覆時做
    pub(super) fn accept_merge(&mut self, transfer: Transfer) -> bool {
        if self.picker_mode() || self.merges.len() >= 16 {
            return false;
        }
        self.merges.push(transfer);
        unsafe { PostMessageW(self.hwnd, WM_APP_MERGE, 0, 0) != 0 }
    }

    /// 插入收下的分頁：放在放開的位置（不在分頁列上時放在作用中那一欄的最後面）並切過去，載入完再套用篩選與搜尋
    pub(super) fn receive_merged_tabs(&mut self) {
        tabs::peer_hover(None);
        let merges = std::mem::take(&mut self.merges);
        if merges.is_empty() {
            return;
        }
        for mut transfer in merges {
            // 這個視窗已經開著同一個資料夾：切到那個分頁就好，不再多一個一樣的（拖過來的分頁照樣從原來的視窗移走）
            if !transfer.search {
                if let Some(id) = self.tab_with_folder(&transfer.path) {
                    self.switch_to_tab(id);
                    if let Some(t) = self.tabs.get_mut(&id) {
                        t.locked |= transfer.locked;
                    }
                    if !transfer.selected.is_empty() {
                        let path = self.tabs[&id].display_path();
                        self.navigate(id, &path, NavKind::NoHistory, std::mem::take(&mut transfer.selected));
                    }
                    continue;
                }
            }
            let (side, gap) = tabs::peer_drop_target(POINT { x: transfer.x, y: transfer.y }).unwrap_or((self.active_side(), usize::MAX));
            let side = if self.ws.dual { side } else { Side::Left };
            self.hide_preview();
            let _fade = self.crossfade(self.content_fade_areas(side), anim::CROSSFADE_MS);
            let id = self.ws.insert_tab(side, gap);
            let mut tab = Tab::new();
            tab.back = std::mem::take(&mut transfer.back);
            tab.forward = std::mem::take(&mut transfer.forward);
            tab.recursive = transfer.recursive;
            tab.locked = transfer.locked;
            if !transfer.search && !transfer.recycle && !transfer.projects { tab.preset_sort = Some((transfer.sort, transfer.desc)); }
            self.tabs.insert(id, tab);
            let path = transfer.path.clone();
            self.incoming_tabs.push((id, transfer, false));
            self.navigate(id, &path, NavKind::NoHistory, Vec::new());
            // 「本機」頁不用讀資料夾，馬上就好了
            if let Some(ok) = self.tabs.get(&id).filter(|t| !t.loading).map(|t| t.drives) { self.finish_incoming_tab(id, ok); }
            self.footer_sticky = false;
            self.bind(side);
            self.update_chrome();
        }
        self.remember_locked_later();
        bring_to_front(self.hwnd);
    }

    pub(super) fn detach_tab(&mut self, side: Side, index: usize, pt: POINT) {
        let Some(&id) = self.ws.group(side).tabs.get(index) else { return };
        if !self.tabs.contains_key(&id) { return }
        if self.detaching.contains(&id) { return }
        let x = pt.x - self.s(50);
        let y = pt.y - self.s(15);
        // A sole tab already owns its window. Moving it keeps the primary shell endpoint alive.
        if self.ws.group(Side::Left).tabs.len() == 1 && !self.ws.dual {
            unsafe {
                if IsZoomed(self.hwnd) != 0 { ShowWindow(self.hwnd, SW_RESTORE); }
                SetWindowPos(self.hwnd, 0, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            return;
        }
        let generation = self.tabs[&id].generation;
        let Some(transfer) = self.transfer_of(id, x, y) else { return };
        self.detaching.push(id);
        std::thread::spawn(move || post(WorkerMsg::Detached(id, generation, launch(transfer))));
    }

    pub(super) fn finish_detach(&mut self, id: TabId, generation: u64, result: Result<(), String>) {
        self.detaching.retain(|t| *t != id);
        if let Err(error) = result { self.show_error(&error); return }
        if self.tabs.get(&id).is_none_or(|t| t.generation != generation) { return }
        if let Some(side) = self.ws.side_of(id) {
            if let Some(i) = self.ws.group(side).tabs.iter().position(|t| *t == id) { self.close_tab(side, i); }
        }
    }

    pub(super) fn receive_tab(&mut self, mut transfer: Transfer) {
        let id = self.active_tab_id();
        let tab = self.tabs.get_mut(&id).unwrap();
        tab.locked = transfer.locked;
        tab.back = std::mem::take(&mut transfer.back);
        tab.forward = std::mem::take(&mut transfer.forward);
        tab.recursive = transfer.recursive;
        if !transfer.search && !transfer.recycle && !transfer.projects { tab.preset_sort = Some((transfer.sort, transfer.desc)); }
        let path = transfer.path.clone();
        self.incoming_tabs.push((id, transfer, true));
        self.navigate(id, &path, NavKind::NoHistory, Vec::new());
        if !self.tabs[&id].loading { self.finish_incoming_tab(id, self.tabs[&id].drives); }
    }

    pub(super) fn finish_incoming_tab(&mut self, id: TabId, ok: bool) {
        let Some(at) = self.incoming_tabs.iter().position(|(incoming, _, _)| *incoming == id) else { return };
        let (_, transfer, reply) = self.incoming_tabs.remove(at);
        if ok && self.tabs.contains_key(&id) {
            // 資源回收筒：先切過去（會清掉篩選），下面再套用帶過來的篩選
            if transfer.recycle {
                self.show_recycle(id);
                if let Some(tab) = self.tabs.get_mut(&id) {
                    tab.sort_col = transfer.sort;
                    tab.desc = transfer.desc;
                }
            }
            if transfer.projects {
                self.show_projects(id);
                if let Some(tab) = self.tabs.get_mut(&id) {
                    tab.sort_col = transfer.sort;
                    tab.desc = transfer.desc;
                }
            }
            let folders_on_top = self.settings.folders_on_top;
            let tab = self.tabs.get_mut(&id).unwrap();
            tab.filter = transfer.category;
            tab.date = transfer.date.map(|d| (d, date_range(&d)));
            tab.size = transfer.size;
            if tab.projects {
                tab.resort(folders_on_top);
            }
            // 邊打邊篩的字跟著分頁過去
            if !transfer.search {
                tab.query = transfer.query.clone();
                tab.live = search::live_of(&tab.query).ok().flatten();
            }
            tab.refilter();
            tab.resummarize();
            if transfer.search {
                tab.sort_col = transfer.sort;
                tab.desc = transfer.desc;
                self.run_search(id, transfer.query, transfer.global, true, None);
                let folder_sort = self.sort_for(&transfer.path);
                let tab = self.tabs.get_mut(&id).unwrap();
                // 離開搜尋時回到這個資料夾記住的排序
                tab.saved_sort = Some(folder_sort);
                tab.pending_select = transfer.selected;
            } else {
                tab.pending_select = transfer.selected;
                if let Some(side) = self.ws.side_of(id) {
                    self.refresh_list(side, true);
                }
            }
            self.update_chrome();
        }
        // 獨立視窗：告訴啟動它的程序載入好了沒（那邊才關掉原來的分頁）
        if reply {
            let _ = writeln!(std::io::stdout(), "{}", if ok { "ready" } else { "failed" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_search_tab_with_unc_history_and_selection() {
        let t = Transfer {
            x: -1500, y: 20, path: r"\\nas\專案".into(), back: vec![r"C:\舊資料".into()], forward: vec![],
            selected: vec![r"\\nas\專案\新檔案.txt".into()], query: "word \"two words\"".into(),
            search: true, global: false, recursive: true, sort: 2, desc: true, category: Category::Document,
            date: Some(DateSpec::Range { from: Ymd::new(2026, 11, 1), to: None }), size: Some(SizeRange { min: 1, max: u64::MAX }),
            recycle: true, projects: true, locked: true,
        };
        let data = t.encode();
        assert_eq!(Transfer::decode(&data).unwrap().encode(), data);
        assert!(Transfer::decode(&data[..data.find('\n').unwrap()]).is_none());
    }
}
