//! 「用裡面的檔名命名」（右鍵選單，選取的都是資料夾時）。名稱規則見 `feather_core::foldername`，
//! 重複、同名的檢查和批次重新命名共用。只列名稱、不打開檔案（不會觸發雲端下載），在背景讀。
//! 一個資料夾：[`propose`] 算好後直接進入改名（app/fileactions.rs）。多個：[`show`] 的對照表視窗。

use super::app;
use super::controls::{self, Kind};
use super::fs::{self, Contents};
use super::modal;
use super::scrollbar::Thin;
use super::sys::*;
use super::tabledialog::{self as table, Fonts};
use super::theme;
use super::util::*;
use feather_core::batchrename::{self, Item, Planned};
use feather_core::{foldername, paths};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const CLASS: &str = "FeatherFiles.FolderNames";
/// 背景讀到名稱了（到 `inbox` 拿）
const WM_NAMES_READ: u32 = WM_APP + 3;
/// 對話方塊裡按下的鍵：wparam 是按鍵、lparam 是收到的控制項，回傳 1 表示處理掉了
const WM_NAMES_KEY: u32 = WM_APP + 4;
const NM_DBLCLK: u32 = -3i32 as u32;
const VK_F2: u32 = 0x71;
const EM_GETMODIFY: u32 = 0xB8;
const EM_SETMODIFY: u32 = 0xB9;
/// 讀到的結果最多隔這麼久放進對照表一次：資料夾很多時，每讀一個就重算整張表會讓畫面停住
const TIMER_READ: usize = 1;
const READ_BATCH_MS: u32 = 100;

/// 每個資料夾最多看的檔案數與時間
const MAX_FILES: usize = 2000;
const READ_WAIT: Duration = Duration::from_secs(3);

// 未縮放的版面
const BASE_W: i32 = 700;
const BASE_H: i32 = 560;
const MARGIN: i32 = 24;
const LABEL_W: i32 = 70;
const ROW_H: i32 = 34;

const ID_LIST: u16 = 340;
const ID_NAME: u16 = 341;
const ID_SUMMARY: u16 = 342;
/// 說明文字（次要文字色）
const ID_NOTE: u16 = 343;

/// 在另一個執行緒做 `work`，最多等 [`READ_WAIT`]：卡住的網路資料夾不會一直拖住呼叫的一方
fn with_limit<T: Send + 'static>(work: impl FnOnce(Instant) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work(Instant::now() + READ_WAIT));
    });
    rx.recv_timeout(READ_WAIT + Duration::from_millis(500)).ok()
}

/// 讀一個資料夾裡要拿來命名的名稱；讀不到回傳 None
fn read(path: &str, cancel: &Arc<AtomicBool>) -> Option<Contents> {
    let (path, cancel) = (path.to_string(), cancel.clone());
    with_limit(move |deadline| fs::content_names(&path, MAX_FILES, deadline, &cancel)).flatten()
}

/// 為什麼不會改名
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    Unreadable,
    Empty,
    NoCommon,
    Same,
}

/// 看過裡面之後要改成什麼（還沒檢查同名）
fn suggest(current: &str, contents: Option<&Contents>) -> Result<String, Why> {
    let Some(c) = contents else { return Err(Why::Unreadable) };
    if c.names.is_empty() {
        return Err(if c.more { Why::Unreadable } else { Why::Empty });
    }
    let name = foldername::common_name(c.names.iter().map(|n| (n.as_str(), c.are_dirs))).ok_or(Why::NoCommon)?;
    if paths::eq_ignore_case(&name, current) {
        return Err(Why::Same);
    }
    Ok(name)
}

/// 一個資料夾要填進改名框的名稱（已經有同名的加 (2)、(3)）。會讀磁碟，在背景執行緒呼叫
pub fn propose(path: &str, cancel: &Arc<AtomicBool>) -> Result<String, Why> {
    let current = paths::file_name(path);
    let name = suggest(current, read(path, cancel).as_ref())?;
    let dir = paths::parent(path).ok_or(Why::Unreadable)?;
    let item = Item { dir, name: current.to_string(), is_dir: true };
    let plan = batchrename::plan_names(&[item], &[Some(name)], &[None], |dir, key| fs::attributes(&paths::join(dir, key)).is_some());
    plan.into_iter().next().filter(Planned::will_rename).map(|p| p.new_name).ok_or(Why::Same)
}

struct Row {
    dir: String,
    name: String,
    /// 上層也在這次要改的裡面：不改
    nested: bool,
    /// 讀到的內容（None：還沒讀到；Some(None)：讀不到）
    contents: Option<Option<Contents>>,
    /// 從裡面算出來的名稱，或為什麼不改（讀到之後才有）
    auto: Option<Result<String, Why>>,
    /// 使用者自己打的
    typed: Option<String>,
}

enum Read {
    /// 這個資料夾（name_key）裡原有的名稱
    Parent(String, HashSet<String>),
    Folder(usize, Option<Contents>),
}

#[derive(Clone, Copy)]
enum Tone {
    Ink,
    Muted,
    Accent,
}

struct State {
    rows: Vec<Row>,
    /// 各資料夾裡原有的名稱（name_key）
    known: HashMap<String, HashSet<String>>,
    plan: Vec<Planned>,
    inbox: Arc<Mutex<Vec<Read>>>,
    /// 還沒讀到的資料夾數
    waiting: usize,
    /// 已經通知過、還沒收：背景執行緒這段時間不再貼訊息（貼個不停的話，計時器和重畫永遠輪不到）
    pending: Arc<AtomicBool>,
    /// 「新名稱」框裡是哪一列的
    editing: Option<usize>,
    percent: u32,
    fonts: Fonts,
    heading: String,
    list: HWND,
    list_rect: RECT,
    thin: Thin,
    name_edit: HWND,
    summary: HWND,
    ok: HWND,
    frames: Vec<(RECT, HWND)>,
    done: bool,
    accepted: bool,
}

impl State {
    fn selected(&self) -> Option<usize> {
        let i = send(self.list, LVM_GETNEXTITEM, -1isize as WPARAM, LVNI_SELECTED as LPARAM);
        usize::try_from(i).ok().filter(|i| *i < self.rows.len())
    }

    /// 重算對照表、更新摘要與清單
    fn update(&mut self) {
        let items: Vec<Item> = self.rows.iter().map(|r| Item { dir: r.dir.clone(), name: r.name.clone(), is_dir: true }).collect();
        let auto: Vec<Option<String>> = self.rows.iter().map(|r| r.auto.as_ref().and_then(|a| a.clone().ok()).filter(|_| !r.nested)).collect();
        let typed: Vec<Option<String>> = self.rows.iter().map(|r| r.typed.clone()).collect();
        let known = &self.known;
        self.plan = batchrename::plan_names(&items, &auto, &typed, |dir, key| known.get(&batchrename::name_key(dir)).is_some_and(|s| s.contains(key)));
        let total = self.rows.len();
        let changes = self.plan.iter().filter(|p| p.will_rename()).count();
        let problems = self.plan.iter().filter(|p| p.problem.is_some()).count();
        let text = if self.waiting > 0 {
            trf!("正在讀資料夾裡的名稱…（{}／{}）", "Reading the folders… ({} of {})", "フォルダー内の名前を読み取っています…（{}/{}）", total - self.waiting, total)
        } else {
            let mut text = trn!(changes; "會改名 {} 個資料夾。", "{} folder will be renamed.", "{} folders will be renamed.", "{}個のフォルダーの名前が変更されます。", changes);
            let kept = total - changes - problems;
            if kept > 0 {
                text.push_str(&trf!(" {} 個不會改（淡色）。", " Not renaming {} (dimmed).", " {}件は変更されません（淡色）。", kept));
            }
            if problems > 0 {
                text.push_str(&trf!(" {} 個有問題（標成橘色），不會改名。", " {} have problems (in orange) and won't be renamed.", " {}件に問題があるため（オレンジ色で表示）、名前は変更されません。", problems));
            }
            text
        };
        set_window_text(self.summary, &text);
        controls::set_enabled(self.ok, self.waiting == 0 && changes > 0);
        table::set_count(self.list, total, &mut self.thin);
        self.load_editor(false);
    }

    /// 把選取那一列的新名稱放進「新名稱」框。`force` 為 false 時，打到一半（還沒收下）的不動
    fn load_editor(&mut self, force: bool) {
        let sel = self.selected();
        let modified = send(self.name_edit, EM_GETMODIFY, 0, 0) != 0;
        if !force && modified && sel == self.editing {
            return;
        }
        self.editing = sel;
        let (text, on) = match sel.and_then(|i| Some((self.rows.get(i)?, self.plan.get(i)?))) {
            Some((r, p)) => (r.typed.clone().unwrap_or_else(|| if p.will_rename() { p.new_name.clone() } else { r.name.clone() }), !r.nested),
            None => (String::new(), false),
        };
        if force || modified || window_text(self.name_edit) != text {
            set_window_text(self.name_edit, &text);
            send(self.name_edit, EM_SETMODIFY, 0, 0);
        }
        unsafe {
            if (IsWindowEnabled(self.name_edit) != 0) != on {
                EnableWindow(self.name_edit, on as BOOL);
                InvalidateRect(GetParent(self.name_edit), std::ptr::null(), 0);
            }
        }
    }

    /// 收下「新名稱」框裡打的名稱（清空：改回算出來的）
    fn commit(&mut self) {
        let Some(i) = self.editing else { return };
        if send(self.name_edit, EM_GETMODIFY, 0, 0) == 0 {
            return;
        }
        send(self.name_edit, EM_SETMODIFY, 0, 0);
        let text = window_text(self.name_edit);
        if let Some(row) = self.rows.get_mut(i).filter(|r| !r.nested) {
            row.typed = paths::renamed(&text, &row.name, false);
            self.update();
        }
    }

    /// F2 或點兩下：到「新名稱」框改選取的那一列
    fn edit_selected(&mut self) {
        self.load_editor(false);
        if unsafe { IsWindowEnabled(self.name_edit) } != 0 {
            unsafe {
                SetFocus(self.name_edit);
            }
            send(self.name_edit, EM_SETSEL, 0, -1);
        }
    }

    /// 一格的文字與顏色
    fn cell(&self, i: usize, column: i32) -> (String, Tone) {
        let (Some(r), Some(p)) = (self.rows.get(i), self.plan.get(i)) else { return (String::new(), Tone::Ink) };
        let name_tone = if r.nested || (p.problem.is_none() && !p.will_rename()) {
            Tone::Muted
        } else if p.problem.is_some() {
            Tone::Accent
        } else {
            Tone::Ink
        };
        let text = match column {
            0 => r.name.clone(),
            1 if r.nested => tr!("上層也在這次要改的裡面", "Its parent is also being renamed", "親フォルダーも今回の変更対象です").to_string(),
            1 => match p.problem {
                Some(problem) => trf!("{}（{}）", "{} ({})", "{}（{}）", p.new_name, problem.label()),
                None if p.will_rename() => p.new_name.clone(),
                None => match (&r.typed, &r.auto) {
                    (None, None) => tr!("讀取中…", "Reading…", "読み込んでいます…").to_string(),
                    (None, Some(Err(Why::Unreadable))) => tr!("讀不到", "Can't read", "読み取れません").to_string(),
                    (None, Some(Err(Why::Empty | Why::NoCommon))) => tr!("找不到共同名稱", "No common name", "共通の名前がありません").to_string(),
                    _ => tr!("名稱已經一樣", "Already named that", "名前はすでに同じです").to_string(),
                },
            },
            _ => match &r.contents {
                // 時間到了一個都還沒讀到的不是空的
                Some(Some(c)) if c.names.is_empty() && !c.more => tr!("（空的）", "(empty)", "（空）").to_string(),
                Some(Some(c)) if c.names.is_empty() => String::new(),
                Some(Some(c)) => {
                    let head: Vec<&str> = c.names.iter().take(2).map(String::as_str).collect();
                    let n = c.names.len();
                    let count = match (c.are_dirs, c.more) {
                        (false, false) => trf!("（共 {} 個）", " ({} in total)", "（全{}件）", n),
                        (false, true) => trf!("（超過 {} 個）", " (more than {})", "（{}件超）", n),
                        (true, false) => trf!("（子資料夾共 {} 個）", " (subfolders, {} in total)", "（サブフォルダー、全{}件）", n),
                        (true, true) => trf!("（子資料夾超過 {} 個）", " (subfolders, more than {})", "（サブフォルダー、{}件超）", n),
                    };
                    self.fitted(&head, &count)
                }
                _ => String::new(),
            },
        };
        (text, name_tone)
    }

    /// 「裡面的檔案」那一格：欄寬放不下時縮短檔名，數量不會被切掉
    fn fitted(&self, names: &[&str], count: &str) -> String {
        let max = send(self.list, LVM_GETCOLUMNWIDTH, 2, 0) as i32 - table::px(16, self.percent);
        unsafe {
            let dc = GetDC(self.list);
            let text = foldername::fit_listing(names, tr!("、", ", ", "、"), count, max, |s| theme::text_width(dc, s, self.fonts.normal));
            ReleaseDC(self.list, dc);
            text
        }
    }

    /// 背景讀到的東西放進對照表
    fn take_read(&mut self) {
        let got = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        if got.is_empty() {
            return;
        }
        for read in got {
            match read {
                Read::Parent(key, names) => {
                    self.known.insert(key, names);
                }
                Read::Folder(i, contents) => {
                    if let Some(row) = self.rows.get_mut(i) {
                        row.auto = Some(suggest(&row.name, contents.as_ref()));
                        row.contents = Some(contents);
                        self.waiting = self.waiting.saturating_sub(1);
                    }
                }
            }
        }
        self.update();
    }
}

/// 一個接一個讀：先是各上層資料夾原有的名稱，再是每個資料夾裡面。關掉視窗（`cancel`）就停
fn start_reading(dlg: HWND, dirs: Vec<String>, folders: Vec<String>, inbox: Arc<Mutex<Vec<Read>>>, pending: Arc<AtomicBool>, cancel: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let push = |read: Read| {
            inbox.lock().unwrap_or_else(|e| e.into_inner()).push(read);
            if !pending.swap(true, Ordering::SeqCst) {
                unsafe {
                    PostMessageW(dlg, WM_NAMES_READ, 0, 0);
                }
            }
        };
        for dir in dirs {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let key = batchrename::name_key(&dir);
            let stop = cancel.clone();
            let names = with_limit(move |deadline| fs::all_names(&dir, deadline, &stop)).unwrap_or_default();
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            push(Read::Parent(key, names.iter().map(|n| batchrename::name_key(n)).collect()));
        }
        for (i, path) in folders.iter().enumerate() {
            let contents = read(path, &cancel);
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            push(Read::Folder(i, contents));
        }
    });
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, 0, dialog_proc, IDC_ARROW);
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 顯示對照表（強制回應）。`folders` 是要改名的資料夾完整路徑（清單上的順序）。按「重新命名」時回傳要改的
/// （來源, 目的地）完整路徑。
pub fn show(owner: HWND, folders: Vec<String>) -> Option<Vec<(String, String)>> {
    // 上層也在裡面的：往上一層層查（選幾千個時兩兩比對會停住）
    let chosen: HashSet<String> = folders.iter().map(|p| paths::path_key(p)).collect();
    let rows: Vec<Row> = folders
        .iter()
        .filter_map(|p| {
            let dir = paths::parent(p)?;
            let nested = std::iter::successors(Some(dir.clone()), |d| paths::parent(d)).any(|d| chosen.contains(&paths::path_key(&d)));
            Some(Row { dir, name: paths::file_name(p).to_string(), nested, contents: None, auto: None, typed: None })
        })
        .collect();
    let full: Vec<String> = rows.iter().map(|r| paths::join(&r.dir, &r.name)).collect();
    let mut dirs: Vec<String> = rows.iter().map(|r| r.dir.clone()).collect();
    dirs.sort();
    dirs.dedup_by_key(|d| batchrename::name_key(d));

    let t = app::theme();
    let work = modal::work_area(owner);
    let percent = modal::layout_percent(t.text_size, &work, t.dpi, BASE_W, BASE_H);
    let k = |v: i32| table::px(v, percent);
    let (cw, ch) = (k(BASE_W), k(BASE_H));
    let dlg = modal::create(owner, CLASS, tr!("用裡面的檔名命名", "Name from files inside", "中のファイル名から名前を付ける"), cw, ch, &work);
    if dlg == 0 {
        return None;
    }
    theme::style_caption(dlg, &t.pal, t.pal.surface);
    let count = rows.len();
    let inbox = Arc::new(Mutex::new(Vec::new()));
    let mut st = Box::new(State {
        waiting: count,
        pending: Arc::new(AtomicBool::new(false)),
        rows,
        known: HashMap::new(),
        plan: Vec::new(),
        inbox: inbox.clone(),
        editing: None,
        percent,
        fonts: Fonts::new(percent),
        heading: trf!("用裡面的檔名命名 {} 個資料夾", "Name {} folders from the files inside", "中のファイル名から{}個のフォルダーに名前を付ける", count),
        list: 0,
        list_rect: RECT::default(),
        thin: Thin::new(),
        name_edit: 0,
        summary: 0,
        ok: 0,
        frames: Vec::new(),
        done: false,
        accepted: false,
    });
    let x0 = k(MARGIN);
    let right = cw - k(MARGIN);
    let bar_top = ch - k(68);
    let summary_h = k(40);
    let edit_y = bar_top - k(14) - summary_h - k(6) - k(ROW_H);
    let top = k(64);
    let list_rect = RECT::new(x0, top, right - x0, edit_y - k(12) - top);
    st.list_rect = list_rect;
    let columns = [(tr!("原本的名稱", "Current name", "現在の名前"), 27), (tr!("新名稱", "New name", "新しい名前"), 31), (tr!("裡面的檔案", "Files inside", "中のファイル"), 42)];
    st.list = table::list(dlg, ID_LIST, list_rect, &columns, st.fonts.normal, k(4), &mut st.thin);
    table::label(dlg, tr!("新名稱", "New name", "新しい名前"), RECT::new(x0, edit_y, k(LABEL_W), k(ROW_H)), st.fonts.normal, 0);
    let frame = RECT::new(x0 + k(LABEL_W), edit_y, right - x0 - k(LABEL_W), k(ROW_H));
    st.name_edit = table::edit(dlg, ID_NAME, frame, k(8), st.fonts.normal, ES_AUTOHSCROLL, tr!("選上面的一列，在這裡改（按 Enter 收下）", "Select a row above and edit it here (Enter to accept)", "上の行を選ぶと、ここで編集できます（Enterで確定）"));
    st.frames.push((frame, st.name_edit));
    st.summary = table::label(dlg, "", RECT::new(x0, edit_y + k(ROW_H) + k(6), right - x0, summary_h), st.fonts.normal, ID_SUMMARY);
    // 底部：重新命名、取消
    let by = bar_top + (k(68) - k(36)) / 2;
    table::button(dlg, IDCANCEL as u16, Kind::Text, tr!("取消", "Cancel", "キャンセル"), RECT::new(right - k(96), by, k(96), k(36)), &st.fonts);
    st.ok = table::button(dlg, IDOK as u16, Kind::Text, tr!("重新命名", "Rename", "名前の変更"), RECT::new(right - k(96) - k(10) - k(120), by, k(120), k(36)), &st.fonts);
    controls::set_primary(st.ok);
    table::label(dlg, tr!("按一次 Ctrl+Z 就全部改回來。", "Press Ctrl+Z once to undo all of it.", "Ctrl+Zを 1 回押すと、すべて元に戻ります。"), RECT::new(x0, by, right - k(96) - k(10) - k(120) - k(12) - x0, k(36)), st.fonts.normal, ID_NOTE);

    let cancel = Arc::new(AtomicBool::new(false));
    let raw = Box::into_raw(st);
    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, raw as isize);
        super::access::set_role(dlg, super::access::ROLE_DIALOG);
        super::access::set_name(dlg, &(*raw).heading);
        (*raw).update();
        super::pane::select_only((*raw).list, 0);
        (*raw).load_editor(true);
        let owner_enabled = IsWindowEnabled(owner) != 0;
        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus((*raw).list);
        start_reading(dlg, dirs, full, inbox, (*raw).pending.clone(), cancel.clone());
        // 對話方塊程序透過同一個指標設定 done；以 volatile 讀取，明確表示它會在迴圈外被改變。
        let quit = modal::run(
            dlg,
            || std::ptr::read_volatile(std::ptr::addr_of!((*raw).done)),
            |msg| SendMessageW(dlg, WM_NAMES_KEY, msg.wParam, msg.hwnd as LPARAM) != 0,
        );
        cancel.store(true, Ordering::Relaxed);
        if owner_enabled {
            EnableWindow(owner, 1);
        }
        SetForegroundWindow(owner);
        SetWindowLongPtrW(dlg, GWLP_USERDATA, 0);
        super::access::clear(dlg);
        DestroyWindow(dlg);
        // 控制項都銷毀了才刪字型（State 的 Fonts 在這裡 Drop）
        let st = Box::from_raw(raw);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        if !st.accepted {
            return None;
        }
        let pairs: Vec<(String, String)> =
            st.rows.iter().zip(&st.plan).filter(|(_, p)| p.will_rename()).map(|(r, p)| (paths::join(&r.dir, &r.name), paths::join(&r.dir, &p.new_name))).collect();
        (!pairs.is_empty()).then_some(pairs)
    }
}

unsafe fn on_notify(st: &mut State, lparam: LPARAM) -> Option<LRESULT> {
    let hdr = &*(lparam as *const NMHDR);
    if hdr.hwndFrom != st.list {
        return None;
    }
    match hdr.code {
        LVN_GETDISPINFOW => {
            let info = &mut *(lparam as *mut NMLVDISPINFOW);
            if info.item.mask & LVIF_TEXT != 0 {
                let (text, _) = st.cell(info.item.iItem.max(0) as usize, info.item.iSubItem);
                copy_to_buffer(&text, info.item.pszText, info.item.cchTextMax);
            }
            Some(0)
        }
        LVN_ITEMCHANGED => {
            if st.selected() != st.editing {
                st.commit();
                st.load_editor(false);
            }
            Some(0)
        }
        NM_DBLCLK => {
            st.edit_selected();
            Some(0)
        }
        NM_CUSTOMDRAW => {
            let cd = &mut *(lparam as *mut NMLVCUSTOMDRAW);
            match cd.nmcd.dwDrawStage {
                CDDS_PREPAINT => Some(CDRF_NOTIFYITEMDRAW),
                CDDS_ITEMPREPAINT => {
                    let p = &app::theme().pal;
                    cd.clrText = match st.cell(cd.nmcd.dwItemSpec, 0).1 {
                        Tone::Accent => p.accent,
                        Tone::Muted => p.muted,
                        Tone::Ink => p.ink,
                    };
                    Some(table::CDRF_NEWFONT)
                }
                _ => Some(0),
            }
        }
        _ => None,
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    if let Some(r) = table::thin_message(hwnd, msg, wparam, lparam, &mut st.thin, st.list) {
        return r;
    }
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            table::paint(hwnd, &st.heading, &st.fonts, st.percent, &st.frames, st.list_rect, &st.thin);
            return 0;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => return table::ctl_color(wparam, lparam, ID_NOTE),
        WM_NOTIFY => {
            if let Some(r) = on_notify(st, lparam) {
                return r;
            }
        }
        WM_NAMES_READ => {
            SetTimer(hwnd, TIMER_READ, READ_BATCH_MS, std::ptr::null());
            return 0;
        }
        WM_TIMER if wparam == TIMER_READ => {
            KillTimer(hwnd, TIMER_READ);
            // 先放下旗標再收：收完之後才讀到的一定會再通知一次
            st.pending.store(false, Ordering::SeqCst);
            st.take_read();
            return 0;
        }
        WM_NAMES_KEY => {
            // 在「新名稱」框按 Enter 只收下這一格，Esc 改回原本的；都回到清單
            let from = lparam as HWND;
            match wparam as u32 {
                VK_F2 if from == st.list => st.edit_selected(),
                VK_RETURN if from == st.name_edit => {
                    st.commit();
                    SetFocus(st.list);
                }
                VK_ESCAPE if from == st.name_edit => {
                    send(st.name_edit, EM_SETMODIFY, 0, 0);
                    st.load_editor(true);
                    SetFocus(st.list);
                }
                _ => return 0,
            }
            return 1;
        }
        WM_COMMAND => {
            let id = loword(wparam);
            let code = hiword(wparam) as u32;
            match id {
                ID_NAME => {
                    if code == EN_KILLFOCUS {
                        st.commit();
                    }
                    if code == EN_SETFOCUS || code == EN_KILLFOCUS {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                c if c == IDOK as u16 => {
                    st.commit();
                    // 全部讀完、有要改的才關
                    if st.waiting == 0 && st.plan.iter().any(Planned::will_rename) {
                        st.accepted = true;
                        st.done = true;
                    }
                }
                c if c == IDCANCEL as u16 => st.done = true,
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
