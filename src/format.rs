//! 數字、大小與日期的顯示格式（對齊 C# 版的 N0／N1 輸出）。

pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn one_decimal(value: f64) -> String {
    let tenths = (value * 10.0).round() as u64;
    format!("{}.{}", group_digits(tenths / 10), tenths % 10)
}

/// `—`、`39 B`、`2.3 KB`、`102.3 KB`、`1.5 MB`、`1,234.5 GB`。
pub fn format_size(size: Option<u64>) -> String {
    match size {
        None => "—".to_string(),
        Some(s) if s < 1024 => format!("{s} B"),
        Some(s) if s < 1_048_576 => format!("{} KB", one_decimal(s as f64 / 1024.0)),
        Some(s) if s < 1_073_741_824 => format!("{} MB", one_decimal(s as f64 / 1_048_576.0)),
        Some(s) => format!("{} GB", one_decimal(s as f64 / 1_073_741_824.0)),
    }
}

/// 磁碟的剩餘空間：「剩 45.2 GB」
pub fn free_space(free: u64) -> String {
    trf!("剩 {}", "{} free", "空き {}", format_size(Some(free)))
}

/// 側欄磁碟列的剩餘空間，寫得下和比較窄時的兩種寫法：（「剩 436 GB」, 「436 GB」）。
/// 磁碟在「本機」底下又縮排一層，列比較窄，一百 GB 以上不寫小數。
pub fn sidebar_free_space(free: u64) -> (String, String) {
    const GB: u64 = 1 << 30;
    let size = if free >= 100 * GB { format!("{} GB", group_digits((free + GB / 2) / GB)) } else { format_size(Some(free)) };
    (trf!("剩 {}", "{} free", "空き {}", size.clone()), size)
}

/// 剩餘空間低於一成（側欄的用量條與文字變成紅色，同 Windows 的磁碟用量條）
pub fn low_space(free: u64, total: u64) -> bool {
    total > 0 && free.saturating_mul(10) < total
}

/// 兩次讀到的（剩餘, 總共）畫出來是不是一樣：文字、紅色，以及用量條（差不到千分之一看不出來）。
/// 系統隨時都在寫一點東西，不必每次都重畫。
pub fn same_space(a: (u64, u64), b: (u64, u64)) -> bool {
    let bar = |(free, total): (u64, u64)| free as u128 * 1000 / (total as u128).max(1);
    a.1 == b.1 && format_size(Some(a.0)) == format_size(Some(b.0)) && low_space(a.0, a.1) == low_space(b.0, b.1) && bar(a) == bar(b)
}

pub fn format_date(year: u16, month: u16, day: u16, hour: u16, minute: u16) -> String {
    format!("{year:04}/{month:02}/{day:02} {hour:02}:{minute:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_free_space_drops_the_decimal_on_large_drives() {
        const GB: u64 = 1 << 30;
        let shown = |free: u64| sidebar_free_space(free).1;
        assert_eq!(shown(436 * GB + GB / 3), "436 GB");
        assert_eq!(shown(1863 * GB + GB / 2), "1,864 GB");
        assert_eq!(shown(99 * GB + GB / 2), "99.5 GB");
        assert_eq!(shown(45 * GB + GB / 5), "45.2 GB");
        let (long, short) = sidebar_free_space(353 * GB);
        assert!(long.contains(&short));
    }

    #[test]
    fn digits() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1000), "1,000");
        assert_eq!(group_digits(50_000), "50,000");
        assert_eq!(group_digits(1_234_567), "1,234,567");
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(None), "—");
        assert_eq!(format_size(Some(39)), "39 B");
        assert_eq!(format_size(Some(946)), "946 B");
        assert_eq!(format_size(Some(2313)), "2.3 KB");
        assert_eq!(format_size(Some(104_763)), "102.3 KB");
        assert_eq!(format_size(Some(1_048_575)), "1,024.0 KB");
        assert_eq!(format_size(Some(5 * 1_048_576)), "5.0 MB");
        assert_eq!(format_size(Some(3 * 1_073_741_824)), "3.0 GB");
    }

    #[test]
    fn dates() {
        assert_eq!(format_date(2026, 10, 27, 18, 53), "2026/10/27 18:53");
        assert_eq!(format_date(2026, 1, 2, 3, 4), "2026/01/02 03:04");
    }

    #[test]
    fn disk_space() {
        assert!(low_space(9, 100));
        assert!(!low_space(10, 100));
        assert!(!low_space(0, 0));
        assert!(free_space(48_535_150_182).contains("45.2 GB"));
        const GB: u64 = 1 << 30;
        assert!(same_space((45 * GB, 500 * GB), (45 * GB, 500 * GB)));
        assert!(same_space((45 * GB, 500 * GB), (45 * GB + 4096, 500 * GB)));
        assert!(!same_space((45 * GB, 500 * GB), (44 * GB, 500 * GB)));
        assert!(!same_space((45 * GB, 500 * GB), (45 * GB, 400 * GB)));
        // 剛好跨過一成：要變紅色
        assert!(!same_space((50 * GB, 500 * GB), (50 * GB - 4096, 500 * GB)));
    }
}
