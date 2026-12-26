//! 右鍵選單裡 Windows 與其他程式的項目（IContextMenu）：在背景的 STA 執行緒上取得、展開子選單、執行。
//!
//! 取得項目時 Windows 會載入並呼叫使用者安裝的相關程式（壓縮軟體、網盤、Git…），任何一個慢或卡住，
//! 原本整個視窗跟著「沒有回應」。現在主視窗最多等 [`WAIT_MS`]：來得及就照原本的位置排在選單裡；
//! 來不及就先顯示 Stillfeather 自己的項目，其他程式的收在「其他程式的項目」子選單，好了自己出現。
//!
//! 外掛的物件只能在建立它的執行緒上用，所以展開子選單和執行命令也送回那條執行緒；執行完貼
//! [`WM_APP_SHELL_DONE`] 回主視窗。一件工作超過 [`STUCK_MS`] 還沒做完就當那條執行緒卡住了：
//! 改用別的執行緒（最多 [`MAX_WORKERS`] 條），卡住的做完會回來繼續用。
//!
//! 介面執行緒和背景執行緒之間只傳純資料（[`Item`]、編號），COM 物件和 HMENU 只在背景執行緒上碰。

use super::crashlog;
use super::shellmenu::{self, Item, ShellMenu};
use super::sys::*;
use super::util::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// 開選單時最多等 Windows 的項目多久。各種檔案第一次叫出時要載入相關程式（實測 0.3～0.4 秒），
/// 等這麼久大多還能直接排在選單裡
pub const WAIT_MS: u32 = 450;
/// 一件工作超過這麼久還沒做完：當那條執行緒卡住了
const STUCK_MS: u64 = 3000;
/// 背景執行緒最多開幾條
const MAX_WORKERS: usize = 4;
const CLASS: &str = "FeatherFiles.ShellMenu";
const WM_JOB: u32 = WM_APP + 1;
/// 命令執行完貼給主視窗（`lparam`：`Box<Done>`）
pub const WM_APP_SHELL_DONE: u32 = WM_APP + 28;

pub struct Done {
    pub token: u64,
    /// Windows 回報的錯誤（HRESULT）
    pub error: Option<u32>,
}

/// 要 Windows 給哪一種選單
pub enum Source {
    /// 選取的項目（同一個資料夾裡的）
    Items(Vec<String>),
    /// 資料夾空白處
    Background(String),
}

pub struct Request {
    pub source: Source,
    /// 要藏起來的 Windows 動詞（Stillfeather 已有同樣的命令）
    pub hide: Vec<String>,
    pub item_menu: bool,
    /// 按著 Shift：多列出延伸命令
    pub extended: bool,
    /// 圖示邊長（像素）
    pub px: i32,
    /// 主視窗：「新增 ▸」建好項目後通知它
    pub owner: HWND,
}

/// 背景執行緒把結果放進來，介面執行緒等一下或隨時看一下
struct Slot<T> {
    value: Mutex<Option<T>>,
    event: HANDLE,
    /// 介面端不要這個結果了
    abandoned: AtomicBool,
}

impl<T> Slot<T> {
    fn new() -> Arc<Slot<T>> {
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        Arc::new(Slot { value: Mutex::new(None), event, abandoned: AtomicBool::new(false) })
    }

    fn put(&self, v: T) {
        *self.value.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
        unsafe { SetEvent(self.event) };
    }

    fn take(&self) -> Option<T> {
        self.value.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// 等到有結果或超過 `ms`。等的期間只處理別的執行緒用 SendMessage 送來的訊息（例如外掛問主視窗），
    /// 滑鼠、鍵盤和排隊中的訊息原封不動
    fn wait(&self, ms: u32) -> Option<T> {
        unsafe {
            let end = GetTickCount64() + ms as u64;
            loop {
                let left = end.saturating_sub(GetTickCount64()) as u32;
                if MsgWaitForMultipleObjectsEx(1, &self.event, left, QS_SENDMESSAGE, 0) != WAIT_OBJECT_0 + 1 || left == 0 {
                    break;
                }
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, 0, 0, 0, PM_NOREMOVE | (QS_SENDMESSAGE << 16));
            }
        }
        self.take()
    }
}

impl<T> Drop for Slot<T> {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.event) };
    }
}

#[derive(Clone)]
struct Worker {
    hwnd: HWND,
    /// 手上這件工作開始的時刻；0 是閒著
    busy: Arc<AtomicU64>,
}

thread_local! {
    // 介面執行緒
    static WORKERS: RefCell<Vec<Worker>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    // 背景執行緒
    static HELD: RefCell<Vec<(u64, Rc<Held>)>> = const { RefCell::new(Vec::new()) };
    static BUSY: RefCell<Option<Arc<AtomicU64>>> = const { RefCell::new(None) };
}

/// 派給哪一條執行緒：閒著的優先；都在忙但剛開始就排在後面；都卡住了才另開一條
fn worker() -> Option<Worker> {
    let now = unsafe { GetTickCount64() };
    let busy_for = |w: &Worker| match w.busy.load(Ordering::Acquire) {
        0 => 0,
        since => now.saturating_sub(since).max(1),
    };
    let found = WORKERS.with(|list| {
        let list = list.borrow();
        let idle = list.iter().find(|w| busy_for(w) == 0);
        let soon = || list.iter().find(|w| busy_for(w) <= STUCK_MS);
        // 開滿了就排在最後開的那條後面
        let full = || (list.len() >= MAX_WORKERS).then(|| list.last()).flatten();
        idle.or_else(soon).or_else(full).cloned()
    });
    if found.is_some() {
        return found;
    }
    if WORKERS.with(|l| !l.borrow().is_empty()) {
        crashlog::crumb("右鍵選單：背景執行緒卡住，另開一條");
    }
    let w = spawn()?;
    WORKERS.with(|l| l.borrow_mut().push(w.clone()));
    Some(w)
}

fn spawn() -> Option<Worker> {
    let ready = Slot::<HWND>::new();
    let busy = Arc::new(AtomicU64::new(0));
    let (r, b) = (ready.clone(), busy.clone());
    std::thread::Builder::new().name("shell-menu".into()).spawn(move || unsafe { run(&r, b) }).ok()?;
    let hwnd = ready.wait(3000)?;
    (hwnd != 0).then_some(Worker { hwnd, busy })
}

unsafe fn run(ready: &Slot<HWND>, busy: Arc<AtomicU64>) {
    OleInitialize(std::ptr::null_mut());
    let instance = GetModuleHandleW(std::ptr::null());
    register_class(instance, CLASS, 0, window_proc, IDC_ARROW);
    let class = wide(CLASS);
    let hwnd = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, 0, instance, std::ptr::null());
    BUSY.with(|b| *b.borrow_mut() = Some(busy));
    ready.put(hwnd);
    if hwnd == 0 {
        return;
    }
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

enum Job {
    Build { id: u64, request: Request, reply: Arc<Slot<Vec<Item>>> },
    Expand { id: u64, sub: HMENU, pos: u32, px: i32, reply: Arc<Slot<Vec<Item>>> },
    Invoke { id: u64, cmd: u32, directory: String, pt: POINT, shift: bool, ctrl: bool, owner: HWND, token: u64 },
    Release { id: u64 },
}

fn post(hwnd: HWND, job: Job) -> bool {
    let p = Box::into_raw(Box::new(job));
    let ok = unsafe { PostMessageW(hwnd, WM_JOB, 0, p as LPARAM) } != 0;
    if !ok {
        drop(unsafe { Box::from_raw(p) });
    }
    ok
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_JOB {
        let job = *Box::from_raw(lparam as *mut Job);
        let busy = BUSY.with(|b| b.borrow().clone());
        // 外掛在工作中跑自己的訊息迴圈時會再進來：只有最外層記開始、記結束
        let outermost = busy.as_ref().is_some_and(|b| b.compare_exchange(0, GetTickCount64(), Ordering::AcqRel, Ordering::Acquire).is_ok());
        work(hwnd, job);
        if let (true, Some(b)) = (outermost, busy) {
            b.store(0, Ordering::Release);
        }
        return 0;
    }
    if let Some(r) = shellmenu::handle_menu_msg(msg, wparam, lparam) {
        return r;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// 背景執行緒上的一個選單
struct Held {
    menu: ShellMenu,
    /// 已經請 Windows 填過的子選單
    opened: RefCell<HashSet<HMENU>>,
}

fn get(id: u64) -> Option<Rc<Held>> {
    HELD.with(|h| h.borrow().iter().find(|e| e.0 == id).map(|e| e.1.clone()))
}

/// 拿走：呼叫端用完就放掉（借用在回傳前就結束，放掉時可能再跑外掛的程式）
fn take(id: u64) -> Option<Rc<Held>> {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        h.iter().position(|e| e.0 == id).map(|i| h.swap_remove(i).1)
    })
}

// 呼叫外掛時不借著 HELD：它可能跑訊息迴圈，又有工作進來
unsafe fn work(hwnd: HWND, job: Job) {
    match job {
        Job::Build { id, request, reply } => {
            // 排隊時選單就關掉了：不用再去問各程式，別讓下一個選單排在後面
            if reply.abandoned.load(Ordering::Acquire) {
                reply.put(Vec::new());
                return;
            }
            let start = GetTickCount64();
            let built = shellmenu::build(hwnd, &request);
            crashlog::crumb_value("右鍵選單：其他程式的項目 毫秒", GetTickCount64().saturating_sub(start));
            let items = match built {
                Some((menu, items)) => {
                    // 選單早就關掉了的話直接放掉
                    if !reply.abandoned.load(Ordering::Acquire) {
                        HELD.with(|h| h.borrow_mut().push((id, Rc::new(Held { menu, opened: RefCell::default() }))));
                    }
                    items
                }
                None => Vec::new(),
            };
            reply.put(items);
        }
        Job::Expand { id, sub, pos, px, reply } => {
            let held = get(id);
            let items = held.map(|h| {
                let first = h.opened.borrow_mut().insert(sub);
                shellmenu::expand(&h.menu, sub, pos, first, px)
            });
            reply.put(items.unwrap_or_default());
        }
        Job::Invoke { id, cmd, directory, pt, shift, ctrl, owner, token } => {
            let error = take(id).and_then(|h| h.menu.invoke_with(owner, cmd, &directory, pt, shift, ctrl).err());
            let done = Box::into_raw(Box::new(Done { token, error }));
            if PostMessageW(owner, WM_APP_SHELL_DONE, 0, done as LPARAM) == 0 {
                drop(Box::from_raw(done));
            }
        }
        Job::Release { id } => drop(take(id)),
    }
}

/// 背景執行緒手上的一個選單（介面執行緒拿著）；放掉時請它釋放
pub struct Menu {
    worker: Worker,
    id: u64,
    px: i32,
    reply: Arc<Slot<Vec<Item>>>,
    items: RefCell<Option<Vec<Item>>>,
}

impl Menu {
    /// 開始在背景取得 Windows 的項目
    pub fn request(request: Request) -> Option<Rc<Menu>> {
        let worker = worker()?;
        let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
        let reply = Slot::new();
        let px = request.px;
        post(worker.hwnd, Job::Build { id, request, reply: reply.clone() }).then(|| Rc::new(Menu { worker, id, px, reply, items: RefCell::new(None) }))
    }

    /// Windows 的項目；還沒好時最多等 `ms` 毫秒
    pub fn items(&self, ms: u32) -> Option<Vec<Item>> {
        let cached = self.items.borrow().clone();
        if cached.is_some() {
            return cached;
        }
        let got = if ms == 0 { self.reply.take() } else { self.reply.wait(ms) }?;
        *self.items.borrow_mut() = Some(got.clone());
        Some(got)
    }

    /// 請背景執行緒展開第 `pos` 項的子選單 `sub`
    pub fn expand(&self, sub: HMENU, pos: u32) -> Pending {
        let reply = Slot::new();
        if !post(self.worker.hwnd, Job::Expand { id: self.id, sub, pos, px: self.px, reply: reply.clone() }) {
            reply.put(Vec::new());
        }
        Pending(reply)
    }

    /// 在背景執行緒執行命令，做完貼 [`WM_APP_SHELL_DONE`] 給 `owner`。送不出去時回傳 false
    pub fn invoke(&self, owner: HWND, cmd: u32, directory: &str, pt: POINT, token: u64) -> bool {
        // 按鍵狀態是各執行緒自己的：在這裡讀好帶過去
        let (shift, ctrl) = (key_down(VK_SHIFT), key_down(VK_CONTROL));
        post(self.worker.hwnd, Job::Invoke { id: self.id, cmd, directory: directory.to_string(), pt, shift, ctrl, owner, token })
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        self.reply.abandoned.store(true, Ordering::Release);
        post(self.worker.hwnd, Job::Release { id: self.id });
    }
}

/// 展開中的子選單
pub struct Pending(Arc<Slot<Vec<Item>>>);

impl Pending {
    pub fn wait(&self, ms: u32) -> Option<Vec<Item>> {
        self.0.wait(ms)
    }

    pub fn take(&self) -> Option<Vec<Item>> {
        self.0.take()
    }
}
