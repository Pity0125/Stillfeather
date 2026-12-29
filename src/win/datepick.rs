//! 自己畫的日曆：取代 Windows 內建的日期挑選器，放在對話方塊裡（到期日、搜尋的自訂日期範圍）。
//!
//! - 最上面是可以直接打日期的輸入框；範圍模式是「從」「到」兩格，點哪一格日曆就改哪一端，
//!   在日曆上點了「從」的日期後自動換到「到」。看不懂的字按確定不會關視窗，外框變紅。
//! - 中間是快捷鈕（今天、明天、下週一、不設日期）。
//! - 下面是一個月的日曆：‹ › 或滾輪換月；標題的年和月是兩顆鈕，點了列出 12 年或 12 個月直接選
//!   （選年份時 ‹ › 一次跳 12 年）。
//! - 鍵盤：Tab 在輸入框和日曆之間切換；日曆上方向鍵換天、PageUp／PageDown 換月（加 Ctrl 換年）、
//!   Home 回今天、Delete 清掉，範圍模式按空白鍵換「從／到」。Enter、Esc 由對話方塊處理。
//!
//! 日期的計算和打字的解析在 `feather_core::calendar`（有單元測試）。

use super::access;
use super::app;
use super::sys::*;
use super::theme::{self, glyph, Buffered};
use super::util::*;
use feather_core::calendar as cal;
use feather_core::searchquery::Ymd;

pub const CLASS: &str = "FeatherFiles.DatePicker";
const FIRST_INPUT_ID: u16 = 1;

/// 一個日期，或起訖兩個日期
pub enum Mode {
    /// `clear` 是清掉日期那顆鈕的字
    Single { clear: String },
    Range,
}

/// 用對話方塊的字型（對話方塊關閉、視窗銷毀後才刪除）與比例
#[derive(Clone, Copy)]
pub struct Style {
    pub body: HFONT,
    pub bold: HFONT,
    pub small: HFONT,
    pub icon: HFONT,
    /// `body` 的單行高度（像素）
    pub line: i32,
    /// 文字大小（百分比）
    pub percent: u32,
    pub dpi: u32,
}

impl Style {
    fn k(&self, v: i32) -> i32 {
        scale(v * self.percent as i32 / 100, self.dpi)
    }

    fn input_h(&self) -> i32 {
        self.k(34).max(self.line + self.k(14))
    }

    fn chip_h(&self) -> i32 {
        self.k(28).max(self.line + self.k(10))
    }

    fn header_h(&self) -> i32 {
        self.k(32).max(self.line + self.k(12))
    }

    fn weekday_h(&self) -> i32 {
        self.k(22).max(self.line + self.k(4))
    }

    fn cell_h(&self) -> i32 {
        self.k(30).max(self.line + self.k(10))
    }

    /// 整個控制項需要的高度
    pub fn height(&self) -> i32 {
        self.input_h() + self.k(8) + self.chip_h() + self.k(10) + self.k(6) * 2 + self.header_h() + self.weekday_h() + 6 * self.cell_h()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chip {
    Today,
    Tomorrow,
    NextMonday,
    Clear,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    /// 輸入框的外框：0 是「從」（或唯一的日期），1 是「到」
    Box(usize),
    Chip(usize),
    Previous,
    Next,
    YearTitle,
    MonthTitle,
    Day(usize),
    Month(u32),
    /// 選年份那一頁的第幾格
    Year(usize),
}

/// 日曆現在顯示的內容
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Days,
    Months,
    Years,
}

struct Layout {
    /// 輸入框的外框與裡面的編輯框
    boxes: Vec<(RECT, RECT)>,
    chips: Vec<(RECT, Chip, String)>,
    /// 日曆的外框
    panel: RECT,
    previous: RECT,
    next: RECT,
    year_title: RECT,
    month_title: RECT,
    weekdays: [RECT; 7],
    days: [RECT; cal::CELLS],
    months: [RECT; 12],
}

struct State {
    range: bool,
    style: Style,
    layout: Layout,
    /// 欄位名稱（螢幕閱讀器念的）
    label: String,
    /// 單一日期時只用 `from`
    from: Option<Ymd>,
    to: Option<Ymd>,
    /// 範圍模式：現在改的是「到」
    editing_to: bool,
    /// 畫面上的月份（那個月的 1 號）
    view: Ymd,
    page: Page,
    /// 選年份那一頁第一格的年份
    years_start: i32,
    today: Ymd,
    first_day: u32,
    hot: Option<Hit>,
    /// 累積的滾輪量（觸控板一次送很小的值）
    wheel: i32,
    inputs: Vec<HWND>,
    /// 輸入框裡打的字看不懂
    bad: [bool; 2],
    /// 外框變紅（打完離開或按確定之後才提醒，打到一半不提醒）
    warn: [bool; 2],
    /// 正在把日期寫進輸入框：送來的 EN_CHANGE 不要再解析
    syncing: bool,
}

impl State {
    fn active(&self) -> Option<Ymd> {
        if self.editing_to {
            self.to
        } else {
            self.from
        }
    }

    /// 改目前這一端
    fn set(&mut self, day: Option<Ymd>) {
        match (self.range, day) {
            (false, _) => self.from = day,
            (true, Some(d)) => (self.from, self.to) = cal::set_end(self.from, self.to, self.editing_to, d),
            (true, None) if self.editing_to => self.to = None,
            (true, None) => self.from = None,
        }
        if let Some(d) = day {
            self.view = d.first_of_month();
        }
        self.page = Page::Days;
    }

    /// 用滑鼠選了一天：範圍模式選完「從」接著選「到」
    fn choose(&mut self, day: Ymd) {
        self.set(Some(day));
        if self.range {
            self.editing_to = true;
        }
    }

    /// 輸入框的字變了：看得懂就跟著換日期（兩端寫反不在這裡動，打到一半不能改到另一端）
    fn typed(&mut self, i: usize, text: &str) {
        let text = text.trim();
        let day = cal::parse(text, self.today, self.range);
        self.bad[i] = day.is_none() && !text.is_empty();
        self.warn[i] = false;
        if self.bad[i] {
            return;
        }
        if i == 0 {
            self.from = day;
        } else {
            self.to = day;
        }
        if let Some(d) = day {
            self.view = d.first_of_month();
        }
        self.page = Page::Days;
    }

    /// 日期從日曆或快捷鈕改了：寫回輸入框
    fn sync(&mut self) {
        self.syncing = true;
        for (i, edit) in self.inputs.clone().into_iter().enumerate() {
            let day = if i == 0 { self.from } else { self.to };
            set_window_text(edit, &day.map(cal::input_text).unwrap_or_default());
            self.bad[i] = false;
            self.warn[i] = false;
        }
        self.syncing = false;
    }

    fn show_segment(&mut self, to: bool) {
        self.editing_to = to;
        if let Some(d) = self.active() {
            self.view = d.first_of_month();
        }
        self.page = Page::Days;
    }

    /// ‹ › 和滾輪：看日子時換月、選月份時換年、選年份時換一整頁
    fn turn(&mut self, steps: i32) {
        let months = match self.page {
            Page::Days => steps,
            Page::Months => steps * 12,
            Page::Years => {
                self.years_start = cal::years_start(self.years_start + 5 + steps * cal::YEARS as i32);
                return;
            }
        };
        self.view = cal::add_months(self.view, months).first_of_month();
    }

    /// 點標題的年或月：打開那一頁，再點一次回到日曆
    fn open(&mut self, page: Page) {
        self.page = if self.page == page { Page::Days } else { page };
        self.years_start = cal::years_start(self.view.y);
    }

    fn chip_date(&self, chip: Chip) -> Option<Ymd> {
        match chip {
            Chip::Today => Some(self.today),
            Chip::Tomorrow => Some(cal::add_days(self.today, 1)),
            Chip::NextMonday => Some(cal::next_monday(self.today)),
            Chip::Clear => None,
        }
    }

    fn click(&mut self, hit: Hit) {
        match hit {
            // 外框由視窗處理（焦點移到那一格）
            Hit::Box(_) => {}
            Hit::Chip(i) => {
                if let Some(chip) = self.layout.chips.get(i).map(|c| c.1) {
                    match self.chip_date(chip) {
                        Some(d) => self.choose(d),
                        None => self.set(None),
                    }
                }
            }
            Hit::Previous => self.turn(-1),
            Hit::Next => self.turn(1),
            Hit::YearTitle => self.open(Page::Years),
            Hit::MonthTitle => self.open(Page::Months),
            Hit::Day(i) => {
                if let Some(d) = cal::grid(self.view, self.first_day)[i] {
                    self.choose(d);
                }
            }
            Hit::Month(m) => {
                if let Some(d) = Ymd::new(self.view.y, m, 1) {
                    self.view = d;
                    self.page = Page::Days;
                }
            }
            Hit::Year(i) => {
                if let Some(d) = Ymd::new(self.years_start + i as i32, self.view.m, 1) {
                    self.view = d;
                    self.page = Page::Days;
                }
            }
        }
    }

    /// 回傳 false 表示不是日曆用的鍵
    fn key(&mut self, vk: u32, ctrl: bool) -> bool {
        let months = if ctrl { 12 } else { 1 };
        let step: &dyn Fn(Ymd) -> Ymd = match vk {
            VK_LEFT => &|d| cal::add_days(d, -1),
            VK_RIGHT => &|d| cal::add_days(d, 1),
            VK_UP => &|d| cal::add_days(d, -7),
            VK_DOWN => &|d| cal::add_days(d, 7),
            VK_PRIOR => &move |d| cal::add_months(d, -months),
            VK_NEXT => &move |d| cal::add_months(d, months),
            VK_HOME => {
                self.set(Some(self.today));
                return true;
            }
            VK_DELETE | VK_BACK => {
                self.set(None);
                return true;
            }
            VK_SPACE if self.range => {
                self.show_segment(!self.editing_to);
                return true;
            }
            _ => return false,
        };
        // 還沒有日期：第一下先選到今天
        let day = self.active().map_or(self.today, step);
        self.set(Some(day));
        true
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let l = &self.layout;
        let inside = |r: &RECT| r.contains(x, y);
        if let Some(i) = l.boxes.iter().position(|b| inside(&b.0)) {
            return Some(Hit::Box(i));
        }
        if let Some(i) = l.chips.iter().position(|c| inside(&c.0)) {
            return Some(Hit::Chip(i));
        }
        if inside(&l.previous) {
            return Some(Hit::Previous);
        }
        if inside(&l.next) {
            return Some(Hit::Next);
        }
        if inside(&l.year_title) {
            return Some(Hit::YearTitle);
        }
        if inside(&l.month_title) {
            return Some(Hit::MonthTitle);
        }
        match self.page {
            Page::Days => l.days.iter().position(inside).map(Hit::Day),
            Page::Months => l.months.iter().position(inside).map(|i| Hit::Month(i as u32 + 1)),
            Page::Years => l.months.iter().position(inside).map(Hit::Year),
        }
    }

    fn date_text(&self, d: Option<Ymd>) -> String {
        match d {
            Some(d) => cal::input_text(d),
            None if self.range => tr!("不限", "Any", "指定なし").into(),
            None => tr!("沒有日期", "No date", "日付なし").into(),
        }
    }

    fn accessible_name(&self) -> String {
        let label = &self.label;
        if self.range {
            let (from, to) = (self.date_text(self.from), self.date_text(self.to));
            let side = if self.editing_to { tr!("到", "To", "終了日") } else { tr!("從", "From", "開始日") };
            trf!(
                "{label}：從 {from}，到 {to}，正在改「{side}」。方向鍵選日期，空白鍵換另一端，Delete 清除",
                "{label}: from {from}, to {to}, editing “{side}”. Arrow keys pick a date, Space switches ends, Delete clears",
                "{label}：{from} から {to} まで、「{side}」を編集中。矢印キーで日付を選択、スペースキーで切り替え、Deleteで消去"
            )
        } else {
            let date = self.date_text(self.from);
            trf!(
                "{label}：{date}。方向鍵選日期，PageUp、PageDown 換月份，Delete 清除",
                "{label}: {date}. Arrow keys pick a date, PageUp and PageDown change month, Delete clears",
                "{label}：{date}。矢印キーで日付を選択、PageUp／PageDownで月を移動、Deleteで消去"
            )
        }
    }
}

fn layout(width: i32, mode: &Mode, style: &Style) -> Layout {
    let k = |v: i32| style.k(v);
    let mut y = 0;
    // 輸入框：單一日期佔整排（右邊留給格式提示），範圍是左右兩格（左邊留給「從」「到」）
    let eh = style.line + k(2);
    let top = y + (style.input_h() - eh) / 2;
    let edit = |r: RECT, left: i32, right: i32| (r, RECT { left: r.left + left, top, right: r.right - right, bottom: top + eh });
    let boxes = match mode {
        Mode::Single { .. } => vec![edit(RECT::new(0, y, width, style.input_h()), k(12), k(160))],
        Mode::Range => {
            let w = (width - k(8)) / 2;
            [0, width - w].iter().map(|&x| edit(RECT::new(x, y, w, style.input_h()), k(36), k(8))).collect()
        }
    };
    y += style.input_h() + k(8);
    let items: Vec<(Chip, String)> = match mode {
        Mode::Single { clear } => vec![
            (Chip::Today, tr!("今天", "Today", "今日").into()),
            (Chip::Tomorrow, tr!("明天", "Tomorrow", "明日").into()),
            (Chip::NextMonday, tr!("下週一", "Next Monday", "来週の月曜").into()),
            (Chip::Clear, clear.clone()),
        ],
        Mode::Range => vec![(Chip::Today, tr!("今天", "Today", "今日").into()), (Chip::Clear, tr!("不限", "Any", "指定なし").into())],
    };
    let gap = k(6);
    let hdc = unsafe { GetDC(0) };
    let texts: Vec<i32> = items.iter().map(|(_, t)| theme::text_width(hdc, t, style.body)).collect();
    unsafe {
        ReleaseDC(0, hdc);
    }
    // 四顆鈕分掉整排的寬度（字長的比較寬）；兩顆鈕就照字寬靠左
    let spread = items.len() > 2;
    let pad = if spread { (width - gap * (items.len() as i32 - 1) - texts.iter().sum::<i32>()).max(0) / items.len() as i32 } else { k(30) };
    let mut x = 0;
    let count = items.len();
    let chips = items
        .into_iter()
        .zip(texts)
        .enumerate()
        .map(|(i, ((chip, text), tw))| {
            let right = if spread && i + 1 == count { width } else { (x + tw + pad).min(width) };
            let r = RECT { left: x, top: y, right, bottom: y + style.chip_h() };
            x = right + gap;
            (r, chip, text)
        })
        .collect();
    y += style.chip_h() + k(10);

    let inner = k(6);
    let panel = RECT { left: 0, top: y, right: width, bottom: y + inner * 2 + style.header_h() + style.weekday_h() + 6 * style.cell_h() };
    let (left, right) = (inner, width - inner);
    y += inner;
    let head = style.header_h();
    let previous = RECT::new(left, y, head, head);
    let next = RECT::new(right - head, y, head, head);
    // 標題：年和月兩顆鈕（字後面有往下的小箭頭），寬度取最長的字
    let hdc = unsafe { GetDC(0) };
    let year_w = theme::text_width(hdc, &cal::year_title(8888), style.bold) + k(34);
    let month_w = (1..=12).map(|m| theme::text_width(hdc, &cal::month_name(m), style.bold)).max().unwrap_or(0) + k(34);
    unsafe {
        ReleaseDC(0, hdc);
    }
    let space = k(4);
    let x = (width - year_w - month_w - space) / 2;
    let (first_w, second_w) = if cal::month_first() { (month_w, year_w) } else { (year_w, month_w) };
    let first = RECT::new(x, y + k(2), first_w, head - k(4));
    let second = RECT::new(x + first_w + space, y + k(2), second_w, head - k(4));
    let (year_title, month_title) = if cal::month_first() { (second, first) } else { (first, second) };
    y += head;
    let cw = (right - left) / 7;
    let x0 = left + (right - left - cw * 7) / 2;
    let weekdays = std::array::from_fn(|i| RECT::new(x0 + cw * i as i32, y, cw, style.weekday_h()));
    y += style.weekday_h();
    let days = std::array::from_fn(|i| RECT::new(x0 + cw * (i as i32 % 7), y + style.cell_h() * (i as i32 / 7), cw, style.cell_h()));
    // 選月份、年份的格子 3 列 4 欄，佔星期標題加日期的位置
    let top = y - style.weekday_h();
    let (mw, mh) = (cw * 7 / 4, (style.weekday_h() + style.cell_h() * 6) / 3);
    let months = std::array::from_fn(|i| RECT::new(x0 + mw * (i as i32 % 4), top + mh * (i as i32 / 4), mw, mh));
    Layout { boxes, chips, panel, previous, next, year_title, month_title, weekdays, days, months }
}

pub fn register(hinst: HINSTANCE) {
    register_class(hinst, CLASS, CS_HREDRAW | CS_VREDRAW, picker_proc, IDC_ARROW);
}

/// 建立日曆。`from`、`to` 是起始值（單一日期只用 `from`）。
#[allow(clippy::too_many_arguments)]
pub fn create(parent: HWND, id: u16, r: RECT, mode: Mode, label: &str, from: Option<Ymd>, to: Option<Ymd>, style: Style) -> HWND {
    let class = wide(CLASS);
    let today = local_today();
    let range = matches!(mode, Mode::Range);
    let state = Box::new(State {
        range,
        style,
        layout: layout(r.width(), &mode, &style),
        label: label.into(),
        from,
        to,
        editing_to: false,
        view: from.or(to).unwrap_or(today).first_of_month(),
        page: Page::Days,
        years_start: cal::years_start(today.y),
        today,
        first_day: first_day_of_week(),
        hot: None,
        wheel: 0,
        inputs: Vec::new(),
        bad: [false; 2],
        warn: [false; 2],
        syncing: false,
    });
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPCHILDREN,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd != 0 {
            access::set_name(hwnd, &state.accessible_name());
            let inputs = create_inputs(hwnd, &state);
            let state = Box::into_raw(state);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
            (*state).inputs = inputs;
            (*state).sync();
        }
        hwnd
    }
}

unsafe fn create_inputs(parent: HWND, s: &State) -> Vec<HWND> {
    let class = wide("Edit");
    let names = if s.range { vec![tr!("從", "From", "開始日"), tr!("到", "To", "終了日")] } else { vec![s.label.as_str()] };
    let cue = wide(if s.range { tr!("不限", "Any", "指定なし") } else { tr!("輸入日期", "Type a date", "日付を入力") });
    let mut inputs = Vec::new();
    for (i, ((_, r), name)) in s.layout.boxes.iter().zip(names).enumerate() {
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            r.left,
            r.top,
            r.width(),
            r.height(),
            parent,
            (FIRST_INPUT_ID + i as u16) as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if h != 0 {
            SendMessageW(h, WM_SETFONT, s.style.body as WPARAM, 1);
            SendMessageW(h, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
            SendMessageW(h, EM_LIMITTEXT, 20, 0);
            ImmAssociateContext(h, 0);
            access::set_name(h, name);
            inputs.push(h);
        }
    }
    inputs
}

unsafe fn focus_input(edit: HWND) {
    SetFocus(edit);
    SendMessageW(edit, EM_SETSEL, 0, -1);
}

/// 焦點從外面移進來（`back`：按 Shift+Tab 回來，停在最後面的日曆）
pub fn enter(hwnd: HWND, back: bool) {
    unsafe {
        match state(hwnd).and_then(|s| s.inputs.first().copied()).filter(|_| !back) {
            Some(edit) => focus_input(edit),
            None => {
                SetFocus(hwnd);
            }
        }
    }
}

/// Tab：控制項裡（輸入框 → 日曆）還有下一個就移過去並回傳 true
pub fn tab(hwnd: HWND, focus: HWND, back: bool) -> bool {
    unsafe {
        let Some(s) = state(hwnd) else { return false };
        let mut order = s.inputs.clone();
        order.push(hwnd);
        let Some(cur) = order.iter().position(|h| *h == focus) else { return false };
        let next = if back { cur.checked_sub(1) } else { Some(cur + 1) };
        match next.and_then(|i| order.get(i).copied()) {
            Some(h) if h == hwnd => {
                SetFocus(h);
                true
            }
            Some(h) => {
                focus_input(h);
                true
            }
            None => false,
        }
    }
}

/// 按確定前：有看不懂的日期就把焦點移過去、外框變紅，回傳 true（不要關視窗）
pub fn reject_invalid(hwnd: HWND) -> bool {
    unsafe {
        let Some(s) = state(hwnd) else { return false };
        let Some(i) = s.bad.iter().position(|b| *b) else { return false };
        s.warn[i] = true;
        if let Some(edit) = s.inputs.get(i).copied() {
            focus_input(edit);
        }
        invalidate(hwnd);
        true
    }
}

/// 目前選的日期（單一日期時在第一個）
pub fn value(hwnd: HWND) -> Option<(Option<Ymd>, Option<Ymd>)> {
    unsafe { state(hwnd) }.map(|s| (s.from, s.to))
}

unsafe fn state<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// 操作之後：重畫，日期有變就更新螢幕閱讀器念的字
fn changed(hwnd: HWND, s: &State, before: (Option<Ymd>, Option<Ymd>, bool)) {
    if before != (s.from, s.to, s.editing_to) {
        access::set_name(hwnd, &s.accessible_name());
    }
    invalidate(hwnd);
}

unsafe extern "system" fn picker_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(s) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let before = (s.from, s.to, s.editing_to);
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(hwnd, s);
            return 0;
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (get_x_lparam(lparam), get_y_lparam(lparam));
            let hit = s.hit(x, y);
            if let Some(Hit::Box(i)) = hit {
                if let Some(edit) = s.inputs.get(i).copied() {
                    focus_input(edit);
                }
                return 0;
            }
            // 移焦點時輸入框會送通知進來，之後重新取一次狀態
            SetFocus(hwnd);
            let Some(s) = state(hwnd) else { return 0 };
            if let Some(hit) = hit {
                let dates = (s.from, s.to);
                s.click(hit);
                if (s.from, s.to) != dates || matches!(hit, Hit::Chip(_) | Hit::Day(_)) {
                    s.sync();
                }
                // 換月之後游標下可能是別的東西
                s.hot = s.hit(x, y);
                changed(hwnd, s, before);
            }
            return 0;
        }
        WM_COMMAND => {
            let edit = lparam as HWND;
            if let Some(i) = s.inputs.iter().position(|h| *h == edit) {
                match hiword(wparam) as u32 {
                    EN_CHANGE if !s.syncing => {
                        s.typed(i, &window_text(edit));
                        changed(hwnd, s, before);
                    }
                    EN_SETFOCUS => {
                        if s.range {
                            s.show_segment(i == 1);
                        }
                        changed(hwnd, s, before);
                    }
                    EN_KILLFOCUS => {
                        // 打完離開：看得懂的整理成一樣的寫法，看不懂的外框變紅
                        if s.bad[i] {
                            s.warn[i] = true;
                        } else {
                            s.syncing = true;
                            let day = if i == 0 { s.from } else { s.to };
                            set_window_text(edit, &day.map(cal::input_text).unwrap_or_default());
                            s.syncing = false;
                        }
                        invalidate(hwnd);
                    }
                    _ => {}
                }
            }
            return 0;
        }
        WM_CTLCOLOREDIT => {
            let t = app::theme();
            let hdc = wparam as HDC;
            SetTextColor(hdc, t.pal.ink);
            SetBkColor(hdc, t.pal.surface);
            return t.brushes.surface;
        }
        WM_MOUSEMOVE => {
            let hot = s.hit(get_x_lparam(lparam), get_y_lparam(lparam));
            if hot != s.hot {
                s.hot = hot;
                invalidate(hwnd);
            }
            track_mouse_leave(hwnd);
            return 0;
        }
        WM_MOUSELEAVE => {
            s.hot = None;
            invalidate(hwnd);
            return 0;
        }
        WM_MOUSEWHEEL => {
            s.wheel += i32::from(hiword(wparam) as i16);
            let notches = s.wheel / 120;
            s.wheel %= 120;
            if notches != 0 {
                // 往下捲是下一個月
                s.turn(-notches);
                invalidate(hwnd);
            }
            return 0;
        }
        WM_KEYDOWN => {
            let dates = (s.from, s.to);
            if s.key(wparam as u32, key_down(VK_CONTROL)) {
                if (s.from, s.to) != dates {
                    s.sync();
                }
                changed(hwnd, s, before);
                return 0;
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS => invalidate(hwnd),
        WM_NCDESTROY => {
            access::clear(hwnd);
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn paint(hwnd: HWND, s: &State) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rect = client_rect(hwnd);
    {
        let buf = Buffered::new(hdc, rect);
        let dc = buf.hdc;
        let p = &app::theme().pal;
        let st = &s.style;
        let k = |v: i32| st.k(v);
        let l = &s.layout;
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        let hover = |c: COLORREF| theme::blend(p.ink, c, 0.07);
        theme::fill(dc, &rect, p.surface);

        // 輸入框：現在改的那一端（或有焦點的）外框是重點色，看不懂的字是紅色
        let focus = GetFocus();
        for (i, (r, edit)) in l.boxes.iter().enumerate() {
            let on = if s.range { (i == 1) == s.editing_to } else { s.inputs.first() == Some(&focus) };
            let border = if s.warn[i] {
                theme::danger(p.dark)
            } else if on {
                p.accent
            } else {
                p.line
            };
            theme::round_rect(dc, r, k(12), Some(p.surface), Some(border));
            if s.range {
                let side = if i == 0 { tr!("從", "From", "開始日") } else { tr!("到", "To", "終了日") };
                let sr = RECT { left: r.left + k(10), right: edit.left, ..*r };
                theme::draw_text(dc, side, &sr, st.small, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            } else {
                let (hint, ink) = if s.warn[i] {
                    (tr!("看不懂這個日期", "Not a date", "日付を読み取れません"), theme::danger(p.dark))
                } else {
                    (tr!("例如 1/15、2027/1/15", "e.g. 1/15, 2027/1/15", "例: 1/15、2027/1/15"), p.muted)
                };
                let hr = RECT { left: edit.right + k(4), right: r.right - k(10), ..*r };
                theme::draw_text(dc, hint, &hr, st.small, ink, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }

        // 快捷鈕：和目前日期相同的那顆亮起來
        for (i, (r, chip, text)) in l.chips.iter().enumerate() {
            let on = s.chip_date(*chip) == s.active();
            let base = if on { p.selected_tint } else { p.chip };
            let fill = if s.hot == Some(Hit::Chip(i)) { hover(base) } else { base };
            theme::round_rect(dc, r, r.height(), Some(fill), Some(if on { p.accent } else { p.line }));
            theme::draw_text(dc, text, r, st.body, p.ink, center | DT_END_ELLIPSIS);
        }

        let focused = focus == hwnd;
        theme::round_rect(dc, &l.panel, k(14), Some(p.surface), Some(if focused { p.accent } else { p.line }));
        for (r, g, hit) in [(&l.previous, glyph::CHEVRON_LEFT, Hit::Previous), (&l.next, glyph::CHEVRON_RIGHT, Hit::Next)] {
            if s.hot == Some(hit) {
                theme::circle(dc, &r.inflate(-k(3), -k(3)), Some(hover(p.surface)), None);
            }
            theme::draw_text(dc, &g.to_string(), r, st.icon, theme::blend(p.ink, p.surface, 0.7), center);
        }
        let titles = [
            (&l.year_title, cal::year_title(s.view.y), Hit::YearTitle, Page::Years),
            (&l.month_title, cal::month_name(s.view.m), Hit::MonthTitle, Page::Months),
        ];
        for (r, text, hit, page) in titles {
            let open = s.page == page;
            let fill = if open { Some(p.selected_tint) } else if s.hot == Some(hit) { Some(hover(p.surface)) } else { Some(p.chip) };
            theme::round_rect(dc, r, r.height(), fill, Some(if open { p.accent } else { p.line }));
            let label = RECT { right: r.right - k(18), ..*r };
            theme::draw_text(dc, &text, &label, st.bold, p.ink, center);
            let arrow = RECT { left: r.right - k(24), right: r.right - k(6), ..*r };
            theme::draw_text(dc, &glyph::CHEVRON_DOWN_SMALL.to_string(), &arrow, st.icon, p.muted, center);
        }

        let faded = theme::blend(p.ink, p.surface, 0.34);
        if s.page != Page::Days {
            let chosen = s.active();
            let years = s.page == Page::Years;
            for (i, r) in l.months.iter().enumerate() {
                let (text, on, now, hit) = if years {
                    let y = s.years_start + i as i32;
                    (y.to_string(), chosen.is_some_and(|d| d.y == y), s.today.y == y, Hit::Year(i))
                } else {
                    let m = i as u32 + 1;
                    let on = chosen.is_some_and(|d| d.y == s.view.y && d.m == m);
                    (cal::month_label(m), on, s.today.y == s.view.y && s.today.m == m, Hit::Month(m))
                };
                let pill = r.inflate(-k(5), -((r.height() - st.cell_h()) / 2).max(k(3)));
                let fill = if on {
                    Some(p.accent)
                } else if s.hot == Some(hit) {
                    Some(hover(p.surface))
                } else {
                    None
                };
                if fill.is_some() || now {
                    theme::round_rect(dc, &pill, pill.height(), fill, (now && !on).then_some(p.accent));
                }
                let ink = if on { theme::contrast_text(p.accent) } else { p.ink };
                theme::draw_text(dc, &text, r, st.body, ink, center);
            }
        } else {
            for (r, name) in l.weekdays.iter().zip(cal::weekday_names(s.first_day)) {
                theme::draw_text(dc, name, r, st.small, p.muted, center);
            }
            let cells = cal::grid(s.view, s.first_day);
            let d = l.days[0].width().min(l.days[0].height()) - k(2);
            let dot = |r: &RECT| RECT::new(r.left + (r.width() - d) / 2, r.top + (r.height() - d) / 2, d, d);
            // 範圍：兩端之間鋪一條淡色帶
            if let (true, Some(from), Some(to)) = (s.range, s.from, s.to) {
                for (r, day) in l.days.iter().zip(cells) {
                    let Some(day) = day.filter(|day| from != to && *day >= from && *day <= to) else { continue };
                    let c = dot(r);
                    let mid = (r.left + r.right) / 2;
                    let band = RECT { left: if day == from { mid } else { r.left }, top: c.top, right: if day == to { mid } else { r.right }, bottom: c.bottom };
                    theme::fill(dc, &band, p.selected_tint);
                }
            }
            for (i, (r, day)) in l.days.iter().zip(cells).enumerate() {
                let Some(day) = day else { continue };
                let on = s.from == Some(day) || (s.range && s.to == Some(day));
                let in_band = s.range && matches!((s.from, s.to), (Some(a), Some(b)) if day > a && day < b);
                let c = dot(r);
                if on {
                    theme::circle(dc, &c, Some(p.accent), None);
                } else if s.hot == Some(Hit::Day(i)) {
                    theme::circle(dc, &c, Some(hover(if in_band { p.selected_tint } else { p.surface })), None);
                }
                if day == s.today && !on {
                    theme::circle(dc, &c, None, Some(p.accent));
                }
                let ink = if on {
                    theme::contrast_text(p.accent)
                } else if day.m != s.view.m {
                    faded
                } else {
                    p.ink
                };
                theme::draw_text(dc, &day.d.to_string(), r, if on { st.bold } else { st.body }, ink, center);
            }
        }
    }
    EndPaint(hwnd, &ps);
}
