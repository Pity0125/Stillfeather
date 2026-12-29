//! 自己畫的日曆（到期日、搜尋的自訂日期範圍）的純邏輯：一個月的格子、換天換月、快捷日期、標題。
//! 畫面在 `win/datepick.rs`。

use crate::searchquery::Ymd;

/// 一個月的畫面固定 6 週（換月時視窗高度不變）
pub const CELLS: usize = 42;

/// Windows 的 FILETIME 從 1601 年開始；再往後最多到 9999 年
const FIRST: Ymd = Ymd { y: 1601, m: 1, d: 1 };
const LAST: Ymd = Ymd { y: 9999, m: 12, d: 31 };

fn clamp(d: Ymd) -> Ymd {
    d.clamp(FIRST, LAST)
}

/// `month` 那個月的 6 週：第一格是 1 號那一週的第一天。
/// `first_day_of_week`：0 是星期一……6 是星期日。超出可用年份的格子是 None。
pub fn grid(month: Ymd, first_day_of_week: u32) -> [Option<Ymd>; CELLS] {
    let first = month.first_of_month();
    let back = (first.weekday() + 7 - first_day_of_week % 7) % 7;
    let start = first.add_days(-i64::from(back));
    let mut cells = [None; CELLS];
    for (i, cell) in cells.iter_mut().enumerate() {
        let d = start.add_days(i as i64);
        *cell = (FIRST..=LAST).contains(&d).then_some(d);
    }
    cells
}

/// 前後 `n` 天
pub fn add_days(d: Ymd, n: i64) -> Ymd {
    clamp(d.add_days(n))
}

/// 前後 `n` 個月：那個月沒有這一天時用月底（1/31 往後一個月是 2/28）
pub fn add_months(d: Ymd, n: i32) -> Ymd {
    let total = d.y * 12 + d.m as i32 - 1 + n;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    if y < FIRST.y {
        return FIRST;
    }
    if y > LAST.y {
        return LAST;
    }
    (1..=d.d).rev().find_map(|day| Ymd::new(y, m, day)).unwrap_or(d)
}

/// 下一個星期一（今天就是星期一時是下週的）
pub fn next_monday(today: Ymd) -> Ymd {
    add_days(today, i64::from(7 - today.weekday()))
}

/// 自訂範圍裡點了一天：改目前那一端；另一端跑到不合理的那一邊時跟著換成同一天
pub fn set_end(from: Option<Ymd>, to: Option<Ymd>, editing_to: bool, day: Ymd) -> (Option<Ymd>, Option<Ymd>) {
    if editing_to {
        (from.map(|f| f.min(day)), Some(day))
    } else {
        (Some(day), to.map(|t| t.max(day)))
    }
}

/// 打字輸入的日期：`2027/1/15`、`2027-01-15`、`2027年1月15日`、`1/15/2027`、`20270115`，
/// 不寫年份的 `1/15`、`0115`。看不懂或沒有這一天時是 None。
///
/// 沒寫年份時：`past` 為 true（找以前修改的檔案）用今天以前最近的那一天，否則（到期日）用今天以後最近的。
pub fn parse(text: &str, today: Ymd, past: bool) -> Option<Ymd> {
    let text = text.trim();
    let text = text.strip_suffix('日').unwrap_or(text).trim_end();
    let parts: Vec<&str> = text.split(['/', '-', '.', '年', '月']).map(str::trim).collect();
    if parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    // 年份要寫滿四位，月、日一或兩位（打到一半的 `2027/1` 才不會被當成別的日期）
    let year = |p: &str| (p.len() == 4).then(|| p.parse::<i32>().ok()).flatten();
    let small = |p: &str| (p.len() <= 2).then(|| p.parse::<u32>().ok()).flatten();
    let without_year = |m: u32, d: u32| {
        // 2/29 要往前後找到閏年
        let step = if past { -1 } else { 1 };
        (0..=8).filter_map(|i| Ymd::new(today.y + step * i, m, d)).find(|&x| if past { x <= today } else { x >= today })
    };
    let day = match parts[..] {
        [a, b, c] if a.len() == 4 => Ymd::new(year(a)?, small(b)?, small(c)?),
        [a, b, c] => Ymd::new(year(c)?, small(a)?, small(b)?),
        [a, b] => without_year(small(a)?, small(b)?),
        [a] if a.len() == 8 => Ymd::new(year(&a[..4])?, small(&a[4..6])?, small(&a[6..])?),
        [a] if a.len() == 4 => without_year(small(&a[..2])?, small(&a[2..])?),
        _ => None,
    };
    day.filter(|d| (FIRST..=LAST).contains(d))
}

/// 輸入框裡的寫法（和清單的「到期」欄一樣）
pub fn input_text(d: Ymd) -> String {
    format!("{:04}/{:02}/{:02}", d.y, d.m, d.d)
}

/// 星期的欄位標題，從一週的第一天開始
pub fn weekday_names(first_day_of_week: u32) -> [&'static str; 7] {
    // 0 是星期一
    let names = [
        tr!("一", "Mo", "月"),
        tr!("二", "Tu", "火"),
        tr!("三", "We", "水"),
        tr!("四", "Th", "木"),
        tr!("五", "Fr", "金"),
        tr!("六", "Sa", "土"),
        tr!("日", "Su", "日"),
    ];
    std::array::from_fn(|i| names[(i + first_day_of_week as usize) % 7])
}

fn english_month(m: u32) -> &'static str {
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    NAMES[(m.clamp(1, 12) - 1) as usize]
}

/// 標題裡月份那顆鈕的字：「12 月」／"December"
pub fn month_name(m: u32) -> String {
    let name = english_month(m);
    trf!("{m} 月", "{name}", "{m}月")
}

/// 標題是不是月份寫在年份前面（英文的「December 2026」）
pub fn month_first() -> bool {
    tr!("年", "month", "年") == "month"
}

/// 選年份那一頁有幾年
pub const YEARS: usize = 12;

/// 選年份時第一格的年份：目前那年的前五年到後六年（到期日看以後、搜尋看以前都用得到）
pub fn years_start(year: i32) -> i32 {
    (year - 5).clamp(FIRST.y, LAST.y + 1 - YEARS as i32)
}

/// 選月份那一頁的格子：「12 月」
pub fn month_label(m: u32) -> String {
    let name = &english_month(m)[..3];
    trf!("{m} 月", "{name}", "{m}月")
}

/// 「2026 年」
pub fn year_title(y: i32) -> String {
    trf!("{y} 年", "{y}", "{y}年")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Ymd {
        Ymd::new(y, m, day).unwrap()
    }

    #[test]
    fn grid_starts_on_first_day_of_week() {
        // 2026-12-01 是星期二
        let monday = grid(d(2026, 12, 15), 0);
        assert_eq!(monday[0], Some(d(2026, 11, 30)));
        assert_eq!(monday[1], Some(d(2026, 12, 1)));
        assert_eq!(monday[31], Some(d(2026, 12, 31)));
        assert_eq!(monday[41], Some(d(2027, 1, 10)));
        let sunday = grid(d(2026, 12, 15), 6);
        assert_eq!(sunday[0], Some(d(2026, 11, 29)));
        assert_eq!(sunday[2], Some(d(2026, 12, 1)));
        // 1 號剛好是第一天：從第一格開始
        assert_eq!(grid(d(2027, 2, 1), 0)[0], Some(d(2027, 2, 1)));
    }

    #[test]
    fn grid_stops_at_the_year_limits() {
        assert!(grid(d(1601, 1, 1), 6)[0].is_none());
        assert!(grid(d(9999, 12, 1), 0)[41].is_none());
    }

    #[test]
    fn months_clamp_to_month_end() {
        assert_eq!(add_months(d(2026, 1, 31), 1), d(2026, 2, 28));
        assert_eq!(add_months(d(2028, 1, 31), 1), d(2028, 2, 29));
        assert_eq!(add_months(d(2026, 12, 31), 1), d(2027, 1, 31));
        assert_eq!(add_months(d(2026, 1, 15), -1), d(2025, 12, 15));
        assert_eq!(add_months(d(2028, 2, 29), 12), d(2029, 2, 28));
        assert_eq!(add_months(d(1601, 1, 5), -1), d(1601, 1, 1));
        assert_eq!(add_months(d(9999, 12, 5), 1), d(9999, 12, 31));
        assert_eq!(add_days(d(1601, 1, 1), -1), d(1601, 1, 1));
    }

    #[test]
    fn next_monday_is_always_later() {
        // 2026-12-28 是星期一
        assert_eq!(next_monday(d(2026, 12, 28)), d(2027, 1, 4));
        assert_eq!(next_monday(d(2026, 12, 29)), d(2027, 1, 4));
        assert_eq!(next_monday(d(2027, 1, 3)), d(2027, 1, 4));
    }

    #[test]
    fn range_ends_never_cross() {
        let (a, b, c) = (d(2026, 12, 1), d(2026, 12, 10), d(2026, 12, 20));
        assert_eq!(set_end(Some(a), Some(b), false, c), (Some(c), Some(c)));
        assert_eq!(set_end(Some(b), Some(c), true, a), (Some(a), Some(a)));
        assert_eq!(set_end(Some(a), Some(c), false, b), (Some(b), Some(c)));
        // 另一端是「不限」時維持不限
        assert_eq!(set_end(None, None, false, b), (Some(b), None));
        assert_eq!(set_end(None, None, true, b), (None, Some(b)));
    }

    #[test]
    fn year_pages_stay_in_range() {
        assert_eq!(years_start(2026), 2021);
        assert_eq!(years_start(1601), 1601);
        assert_eq!(years_start(9999), 9988);
    }

    #[test]
    fn typed_dates() {
        let today = d(2026, 12, 29);
        let p = |t: &str| parse(t, today, false);
        for t in ["2027/1/15", "2027-01-15", "2027.1.15", "2027年1月15日", " 2027 / 1 / 15 ", "1/15/2027", "20270115", "1/15", "0115"] {
            assert_eq!(p(t), Some(d(2027, 1, 15)), "{t}");
        }
        // 到期日：今天和以後；找舊檔案：今天和以前
        assert_eq!(p("12/29"), Some(d(2026, 12, 29)));
        assert_eq!(p("12/28"), Some(d(2027, 12, 28)));
        assert_eq!(parse("12/30", today, true), Some(d(2025, 12, 30)));
        assert_eq!(parse("1/15", today, true), Some(d(2026, 1, 15)));
        assert_eq!(p("2/29"), Some(d(2028, 2, 29)));
        assert_eq!(parse("2/29", today, true), Some(d(2024, 2, 29)));
        for t in ["", "2027", "2027/1", "2027/1/", "27/1/15", "2027/13/1", "2027/2/30", "2027//1", "abc", "1/15日日", "202701", "1600/1/1"] {
            assert_eq!(p(t), None, "{t}");
        }
        assert_eq!(input_text(d(2027, 1, 5)), "2027/01/05");
    }

    #[test]
    fn weekday_header_rotates() {
        assert_eq!(weekday_names(0)[0], tr!("一", "Mo", "月"));
        assert_eq!(weekday_names(6)[0], tr!("日", "Su", "日"));
        assert_eq!(weekday_names(6)[1], tr!("一", "Mo", "月"));
    }
}
