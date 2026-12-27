//! 從一串檔名算出共同名稱：「移到新資料夾」自動帶名稱、右鍵「用裡面的檔名命名」共用。
//! 只看名稱，不讀檔案內容、不連網路；隱藏和系統檔由呼叫的地方先濾掉。
//!
//! 繁體和簡體的記號都認得，和介面語言無關。
//! 做法：每個名稱先去掉副檔名和結尾的版本、複製記號，相機和系統自動取的名稱不算；剩下兩個以上時，
//! 找最多檔案（至少兩個，而且超過一半）共用的開頭，只在「詞的邊界」切（分隔字元旁、中英數交界、
//! 小寫接大寫、兩個中文字之間、名稱結尾）。算不出像樣的名稱就回傳 None，不硬湊。

use crate::paths;

/// 名稱最長幾個字
const MAX_CHARS: usize = 80;

/// 這個項目完全不看：系統檔、暫存檔、`.` 開頭和 Office 的暫存檔
pub fn ignored(name: &str, is_dir: bool) -> bool {
    let lower = name.to_lowercase();
    name.starts_with('.')
        || name.starts_with("~$")
        || (!is_dir && (lower == "desktop.ini" || lower == "thumbs.db" || [".tmp", ".part", ".crdownload"].iter().any(|e| lower.ends_with(e))))
}

/// 一串（名稱, 是不是資料夾）算出的名稱；找不到回傳 None。寫法（大小寫）照排在最前面的那個。
pub fn common_name<'a>(items: impl IntoIterator<Item = (&'a str, bool)>) -> Option<String> {
    let names: Vec<Vec<char>> = items.into_iter().filter(|(n, d)| !ignored(n, *d)).filter_map(|(n, d)| topic(n, d)).collect();
    match names.len() {
        0 => None,
        1 => finish(&names[0], false),
        _ => shared(&names).or_else(|| {
            // 開頭的流水號或日期（「01_」「3. 」「20261227_」）讓大家的開頭不同：去掉再找一次
            let trimmed: Vec<Vec<char>> = names.iter().map(|n| strip_sequence(n).to_vec()).collect();
            (trimmed != names).then(|| shared(&trimmed)).flatten()
        }),
    }
}

/// 一個項目拿來比的部分：主檔名去掉版本、複製記號；自動產生的名稱回傳 None
fn topic(name: &str, is_dir: bool) -> Option<Vec<char>> {
    let stem = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => &name[..i],
        _ => name,
    };
    let stem = stem.trim();
    if generated(stem) {
        return None;
    }
    let chars: Vec<char> = stem.chars().collect();
    let kept = &chars[..without_markers(&chars)];
    if kept.is_empty() || generated(&kept.iter().collect::<String>()) {
        return None;
    }
    Some(kept.to_vec())
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '_' | '-' | '.' | '、' | ',' | '，' | '+' | '&' | '~' | '～' | '–' | '—' | '－' | '＿' | '．' | ';' | '；' | '·' | '・' | '‧' | '|' | '｜')
}

const BRACKETS: [(char, char); 11] = [('(', ')'), ('（', '）'), ('[', ']'), ('［', '］'), ('【', '】'), ('{', '}'), ('「', '」'), ('『', '』'), ('《', '》'), ('〈', '〉'), ('〔', '〕')];

fn is_open(c: char) -> bool {
    BRACKETS.iter().any(|b| b.0 == c)
}

fn is_close(c: char) -> bool {
    BRACKETS.iter().any(|b| b.1 == c)
}

/// 切開詞的字元：分隔字元和括號
fn is_break(c: char) -> bool {
    is_separator(c) || is_open(c) || is_close(c)
}

/// 中文（和日文假名）：字和字之間可以切
fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{3007}' | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF66}'..='\u{FF9D}' | '\u{20000}'..='\u{3FFFF}')
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic() && !is_cjk(c)
}

/// 名稱結尾的版本、複製記號之前有幾個字（反覆去到沒有為止，記號前面的分隔字元一起去掉）
fn without_markers(name: &[char]) -> usize {
    let mut len = name.len();
    while let Some(start) = marker_start(&name[..len]) {
        len = start;
        while len > 0 && (is_separator(name[len - 1]) || is_open(name[len - 1])) {
            len -= 1;
        }
    }
    len
}

/// 結尾的記號從第幾個字開始；沒有記號回傳 None
fn marker_start(name: &[char]) -> Option<usize> {
    let len = name.len();
    let last = *name.last()?;
    // 「(2)」「（定稿）」「【v2】」：括號裡整個是記號或編號
    if is_close(last) {
        let open = BRACKETS.iter().find(|b| b.1 == last)?.0;
        let at = name.iter().rposition(|&c| c == open)?;
        let inside: Vec<char> = name[at + 1..len - 1].to_vec();
        let number = !inside.is_empty() && inside.iter().all(|c| c.is_numeric());
        return (number || (!inside.is_empty() && marker_start(&inside) == Some(0))).then_some(at);
    }
    let ends = |suffix: &str| {
        let n = suffix.chars().count();
        (len >= n && name[len - n..].iter().zip(suffix.chars()).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))).then(|| len - n)
    };
    // 複製出來的檔案、版本記號（繁簡都認，和介面語言無關）
    const SUFFIXES: [&str; 17] = [
        " - 副本", " - copy", "複製", "复制", "拷貝", "拷贝",
        "最終版", "最终版", "終稿", "终稿", "定稿", "初稿", "草稿", "修改版", "修正版", "修訂版", "修订版",
    ];
    if let Some(at) = SUFFIXES.iter().find_map(|s| ends(s)) {
        return Some(at);
    }
    // 「第3版」「第三版」
    if last == '版' {
        let mut i = len - 1;
        while i > 0 && (name[i - 1].is_numeric() || "一二三四五六七八九十".contains(name[i - 1])) {
            i -= 1;
        }
        return (i < len - 1 && i > 0 && name[i - 1] == '第').then(|| i - 1);
    }
    // 英文記號前面緊接著英文或數字時不算（semifinal、rev2 是名稱的一部分）
    let alone = |at: usize| at == 0 || !(is_letter(name[at - 1]) || name[at - 1].is_numeric());
    for word in ["final", "draft"] {
        if let Some(at) = ends(word).filter(|&at| alone(at)) {
            return Some(at);
        }
    }
    // 「v3」「v2.1」
    let digits = |mut i: usize| {
        while i > 0 && name[i - 1].is_ascii_digit() {
            i -= 1;
        }
        i
    };
    let mut i = digits(len);
    if i == len {
        return None;
    }
    while i >= 2 && name[i - 1] == '.' && name[i - 2].is_ascii_digit() {
        i = digits(i - 1);
    }
    (i > 0 && matches!(name[i - 1], 'v' | 'V') && alone(i - 1)).then(|| i - 1)
}

/// 相機、掃描器、截圖和系統自己取的名稱（沒有主題可言）
fn generated(stem: &str) -> bool {
    let low = stem.trim().to_lowercase();
    let filler = |c: char| c.is_numeric() || is_break(c);
    // 只有數字（加上分隔字元、括號）
    if low.chars().all(filler) {
        return true;
    }
    const STARTS: [&str; 15] = [
        "螢幕擷取畫面", "螢幕截圖", "螢幕快照", "屏幕截图", "screenshot", "screen shot",
        "微信图片", "微信圖片", "微信截图", "微信截圖", "qq图片", "qq圖片", "qq截图", "qq截圖", "mmexport",
    ];
    if STARTS.iter().any(|p| low.starts_with(p)) {
        return true;
    }
    // 代號加數字：IMG_2031、DSC01234、PXL_20261227_101112
    const CAMERA: [&str; 12] = ["img_e", "img", "_dsc", "dscn", "dscf", "dsc", "pxl", "vid", "mvi", "scan", "image", "photo"];
    if CAMERA.iter().any(|p| low.strip_prefix(p).is_some_and(|rest| rest.chars().all(filler) && rest.chars().any(char::is_numeric))) {
        return true;
    }
    const UNNAMED: [&str; 12] = [
        "未命名", "未标题", "无标题", "無標題", "untitled", "new text document", "new folder", "新增資料夾", "新建文件夹",
        "new microsoft word document", "new microsoft excel worksheet", "new microsoft powerpoint presentation",
    ];
    // 後面的編號不算：「未命名-1」「新建文本文档 (2)」
    let base = low.trim_end_matches(filler);
    UNNAMED.contains(&base) || windows_new_file(base)
}

/// Windows 右鍵「新增」的預設名稱：「新增文字文件」「新建 DOCX 文档」「新建 Microsoft Excel 工作表」
fn windows_new_file(name: &str) -> bool {
    let tight: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(rest) = tight.strip_prefix("新增").or_else(|| tight.strip_prefix("新建")) else { return false };
    let kinds = ["文件", "文档", "工作表", "簡報", "演示文稿"];
    // 中間只會是空的、「文字」「文本」，或副檔名、程式名稱這類英數字
    kinds.iter().filter_map(|k| rest.strip_suffix(k)).any(|mid| mid == "文字" || mid == "文本" || mid.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// 開頭的流水號或日期之後的部分
fn strip_sequence(name: &[char]) -> &[char] {
    let mut i = 0;
    loop {
        let bracketed = name.get(i).is_some_and(|&c| is_open(c));
        let from = i + usize::from(bracketed);
        let mut j = from;
        while j < name.len() && name[j].is_numeric() {
            j += 1;
        }
        let closes = name.get(j).is_some_and(|&c| if bracketed { is_close(c) } else { is_separator(c) || is_close(c) });
        if j == from || !closes {
            return &name[i..];
        }
        i = j + 1;
        while i < name.len() && is_separator(name[i]) {
            i += 1;
        }
    }
}

/// 第 `p` 個字前面能不能切：`None` 不行（英文單字或數字中間），`Some(true)` 只是兩個中文字中間
fn boundary(name: &[char], p: usize) -> Option<bool> {
    if p == name.len() {
        return Some(false);
    }
    let (a, b) = (name[p - 1], name[p]);
    let word = |c: char| is_letter(c) || c.is_numeric();
    let strong = is_break(a)
        || is_break(b)
        || (is_cjk(a) && word(b))
        || (word(a) && is_cjk(b))
        || (is_letter(a) && b.is_numeric())
        || (a.is_numeric() && is_letter(b))
        || (a.is_lowercase() && b.is_uppercase());
    if strong {
        Some(false)
    } else {
        (is_cjk(a) && is_cjk(b)).then_some(true)
    }
}

/// 最多名稱（至少兩個、超過一半）共用的開頭；一樣多時取最長的
fn shared(names: &[Vec<char>]) -> Option<String> {
    let folded: Vec<Vec<char>> = names.iter().map(|n| n.iter().map(|&c| paths::fold_char(c)).collect()).collect();
    // 超過一半的名稱共用的開頭，一定也是排序後正中間那個名稱的開頭：只要拿它的每個開頭去數
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&a, &b| folded[a].cmp(&folded[b]));
    let middle = &folded[order[order.len() / 2]];
    let common: Vec<usize> = folded.iter().map(|n| n.iter().zip(middle).take_while(|(a, b)| a == b).count()).collect();
    let mut count = vec![0usize; middle.len() + 1];
    for (name, &n) in names.iter().zip(&common) {
        for (p, slot) in count.iter_mut().enumerate().take(n + 1).skip(1) {
            if boundary(name, p).is_some() {
                *slot += 1;
            }
        }
    }
    let p = (1..count.len()).filter(|&p| count[p] >= 2 && count[p] * 2 > names.len()).max_by_key(|&p| (count[p], p))?;
    let sharing: Vec<&Vec<char>> = names.iter().zip(&common).filter(|(name, &n)| n >= p && boundary(name, p).is_some()).map(|(name, _)| name).collect();
    let first = sharing.first()?;
    let mut end = p;
    // 只能切在兩個中文字中間、前面又有分隔字元：退回那個分隔字元
    if sharing.iter().all(|name| boundary(name, p) == Some(true)) {
        if let Some(at) = first[..p].iter().rposition(|&c| is_break(c)) {
            end = if is_close(first[at]) { at + 1 } else { at };
        }
    }
    finish(&first[..end], sharing.iter().any(|name| name.len() > end))
}

/// 整理並檢查：`cut`＝這是從比較長的名稱切下來的（結尾可能留著半截的記號）
fn finish(name: &[char], cut: bool) -> Option<String> {
    let mut v = name.to_vec();
    tidy(&mut v, cut);
    if v.len() > MAX_CHARS {
        let at = v[..=MAX_CHARS].iter().rposition(|&c| is_break(c))?;
        v.truncate(if is_close(v[at]) && at < MAX_CHARS { at + 1 } else { at });
        tidy(&mut v, true);
    }
    let s: String = v.iter().collect();
    (v.len() >= 2 && !v.iter().all(|c| c.is_numeric()) && paths::valid_name(&s) && !paths::is_reserved_device_name(&s)).then_some(s)
}

/// 去掉結尾的分隔字元、沒有關上的左括號（連後面），和切剩一半的「v」「ver」「no」「ep」「第」
fn tidy(v: &mut Vec<char>, cut: bool) {
    loop {
        let before = v.len();
        while v.last().is_some_and(|&c| is_separator(c) || is_open(c)) {
            v.pop();
        }
        let mut open: Vec<(usize, char)> = Vec::new();
        for (i, &c) in v.iter().enumerate() {
            if let Some(b) = BRACKETS.iter().find(|b| b.0 == c) {
                open.push((i, b.1));
            } else if let Some(at) = open.iter().rposition(|o| o.1 == c) {
                open.truncate(at);
            }
        }
        if let Some(&(i, _)) = open.first() {
            v.truncate(i);
        }
        if cut {
            if v.last() == Some(&'第') {
                v.pop();
            }
            for half in ["ver", "no", "ep", "v"] {
                let n = half.len();
                if v.len() >= n && v[v.len() - n..].iter().zip(half.chars()).all(|(a, b)| a.to_ascii_lowercase() == b) && (v.len() == n || !is_letter(v[v.len() - n - 1])) {
                    v.truncate(v.len() - n);
                    break;
                }
            }
        }
        if v.len() == before {
            break;
        }
    }
}

/// 「檔名、檔名（共 12 個）」放不下時縮短檔名（中間換成「…」），後面的數量一定看得到。
/// `measure` 回傳一段文字的寬度，`max` 是放得下的寬度。
pub fn fit_listing(names: &[&str], separator: &str, suffix: &str, max: i32, measure: impl Fn(&str) -> i32) -> String {
    /// 再短就看不出是哪個檔案了
    const MIN_KEPT: usize = 6;
    let full: Vec<Vec<char>> = names.iter().map(|n| n.chars().collect()).collect();
    let mut keep: Vec<usize> = full.iter().map(Vec::len).collect();
    loop {
        let shown: Vec<String> = full.iter().zip(&keep).map(|(name, &k)| middle(name, k)).collect();
        let text = format!("{}{suffix}", shown.join(separator));
        if measure(&text) <= max {
            return text;
        }
        // 從目前最長的那個再拿掉一個字
        match (0..keep.len()).filter(|&i| keep[i] > MIN_KEPT).max_by_key(|&i| keep[i]) {
            Some(i) => keep[i] -= 1,
            // 兩個都縮到底了還放不下：只留第一個
            None if names.len() > 1 => return fit_listing(&names[..1], separator, &format!("…{suffix}"), max, measure),
            None => return text,
        }
    }
}

/// 只留 `keep` 個字：開頭加結尾（副檔名和前面的流水號通常在結尾）
fn middle(name: &[char], keep: usize) -> String {
    if keep >= name.len() {
        return name.iter().collect();
    }
    let ext = name.iter().rev().position(|&c| c == '.').map_or(0, |p| p + 1);
    let tail = (keep / 2).max((ext + 2).min(keep.saturating_sub(2)));
    let head = keep - tail;
    name[..head].iter().chain(std::iter::once(&'…')).chain(&name[name.len() - tail..]).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn listings_keep_the_count() {
        // 一個字算一格寬
        let width = |s: &str| s.chars().count() as i32;
        let fit = |names: &[&str], max: i32| super::fit_listing(names, "、", "（共 4 個）", max, width);
        assert_eq!(fit(&["甲.txt", "乙.txt"], 40), "甲.txt、乙.txt（共 4 個）");
        let names = ["晨光書店_企劃_v1.pptx", "晨光書店_企劃_v2.pptx"];
        let short = fit(&names, 30);
        assert!(width(&short) <= 30, "{short}");
        assert!(short.ends_with("（共 4 個）") && short.contains("1.pptx") && short.contains("2.pptx") && short.starts_with("晨光"), "{short}");
        // 很窄：只留第一個檔名，數量還在
        let one = fit(&names, 17);
        assert!(one.ends_with("…（共 4 個）") && width(&one) <= 17, "{one}");
        // 再窄也不會當掉
        assert!(fit(&names, 0).ends_with("（共 4 個）"));
        assert_eq!(super::fit_listing(&[], "、", "（空的）", 0, width), "（空的）");
    }

    use super::*;

    fn name(files: &[&str]) -> Option<String> {
        common_name(files.iter().map(|f| (*f, false)))
    }

    #[track_caller]
    fn check(files: &[&str], want: Option<&str>) {
        assert_eq!(name(files).as_deref(), want, "{files:?}");
    }

    #[test]
    fn the_cases_from_the_requirements() {
        check(&["春日咖啡_菜單_v3.ai", "春日咖啡_菜單_v3.pdf", "春日咖啡_菜單_照片.jpg"], Some("春日咖啡_菜單"));
        check(&["春日咖啡_菜單_v3.ai", "春日咖啡_菜單_v3.pdf", "春日咖啡_報價.xlsx"], Some("春日咖啡"));
        check(&["客戶A_LOGO_v1.ai", "客戶A_LOGO_v2.ai", "客戶A_名片.ai", "說明.txt"], Some("客戶A"));
        check(&["報告.docx", "報告 - 複製.docx", "報告 (2).docx", "報告_最終版.docx"], Some("報告"));
        check(&["報告_20261201.docx", "報告_20261215.docx"], Some("報告"));
        check(&["會議_20261227.docx", "會議_20261227.m4a"], Some("會議_20261227"));
        check(&["01_春日咖啡_封面.psd", "02_春日咖啡_內頁.psd"], Some("春日咖啡"));
        check(&["會議記錄.docx", "IMG_2031.jpg", "IMG_2032.jpg"], Some("會議記錄"));
        check(&["Project Alpha - budget.xlsx", "Project Alpha - plan.docx"], Some("Project Alpha"));
        check(&["MyProjectPlan.docx", "MyProjectBudget.xlsx"], Some("MyProject"));
        check(&["春日咖啡（菜單）.ai", "春日咖啡（報價）.xlsx"], Some("春日咖啡"));
        check(&["春日咖啡_菜單.ai", "春日咖啡_菜色.jpg"], Some("春日咖啡"));
        check(&["專案第1章.docx", "專案第2章.docx"], Some("專案"));
        check(&["semifinal.mp4"], Some("semifinal"));
        check(&["會議記錄.docx", "報價單.xlsx"], None);
        check(&["contract.pdf", "contacts.xlsx"], None);
        check(&["IMG_2031.jpg", "DSC01234.jpg"], None);
        check(&["001.jpg", "002.jpg"], None);
        check(&["Thumbs.db", "~$報價.xlsx"], None);
    }

    #[test]
    fn markers_and_generated_names() {
        check(&["提案_ver2.docx", "提案_ver3.docx"], Some("提案"));
        check(&["合約 - Copy (2).docx"], Some("合約"));
        check(&["合約（定稿）.docx"], Some("合約"));
        check(&["Plan_FINAL.pptx", "Plan draft.pptx"], Some("Plan"));
        check(&["手冊第3版.pdf"], Some("手冊"));
        check(&["rev2.txt"], Some("rev2"));
        check(&["螢幕擷取畫面 (12).png", "Screenshot 2026-12-27 101112.png", "微信图片_20261227.jpg"], None);
        check(&["未命名-1.ai", "Untitled 2.psd", "新增文字文件 (2).txt", "New Text Document.txt"], None);
        check(&["PXL_20261227_101112123.jpg", "VID_20261227_101112.mp4", "photo_2026-12-27.jpg", "image (3).png"], None);
        check(&["final.docx", "draft.docx"], None);
        check(&[".gitignore", "desktop.ini", "下載.crdownload", "暫存.tmp"], None);
    }

    #[test]
    fn simplified_chinese_names() {
        check(&["春日咖啡_菜单_v3.ai", "春日咖啡_报价.xlsx"], Some("春日咖啡"));
        check(&["报告.docx", "报告 - 副本.docx", "报告_最终版.docx"], Some("报告"));
        check(&["合同_定稿.docx", "合同_修订版.docx", "合同_终稿.docx"], Some("合同"));
        check(&["项目第1章.docx", "项目第2章.docx"], Some("项目"));
        check(&["会议记录.docx", "mmexport1700000000000.jpg"], Some("会议记录"));
        check(&["新建 DOCX 文档.docx"], None);
        check(&["新建文本文档.txt", "新建文本文档 (2).txt"], None);
        check(&["微信截图_20261227101010.png"], None);
        check(&["QQ图片20261227101010.jpg", "QQ截图20261227101010.png"], None);
        check(&["方案 拷贝.pptx", "方案_修正版.pptx", "方案草稿.pptx"], Some("方案"));
    }

    #[test]
    fn windows_new_file_names_are_not_topics() {
        check(&["新建 Microsoft Word 文档.docx", "新建 XLSX 工作表.xlsx", "新建 PPTX 演示文稿 (2).pptx", "无标题.png"], None);
        check(&["新增 文字文件.txt", "新增 Microsoft Excel 工作表.xlsx", "新增 Microsoft PowerPoint 簡報.pptx"], None);
        // 自己取的名稱照算
        check(&["新建项目文档.docx"], Some("新建项目文档"));
    }

    #[test]
    fn prefixes_are_cut_at_word_edges() {
        // 一半不夠、要超過一半
        check(&["甲案_a.txt", "甲案_b.txt", "乙案_a.txt", "乙案_b.txt"], None);
        check(&["Report2025.pdf", "Report2026.pdf"], Some("Report"));
        check(&["Projector.txt", "Project.txt"], None);
        check(&["影集S01EP01.mkv", "影集S01EP02.mkv"], Some("影集S01"));
        check(&["作品No.1.jpg", "作品No.2.jpg"], Some("作品"));
        // 單字裡的 v、no、ep 不是半截記號
        check(&["Dev_a.txt", "Dev_b.txt"], Some("Dev"));
        check(&["Piano-1.mp3", "Piano-2.mp3"], Some("Piano"));
        // 括號成對的留著
        check(&["會議（週一）.docx"], Some("會議（週一）"));
        check(&["會議（週一）_逐字稿.docx", "會議（週一）_投影片.pptx"], Some("會議（週一）"));
        // 寫法照排在最前面的
        check(&["ALPHA_one.txt", "alpha_two.txt"], Some("ALPHA"));
    }

    #[test]
    fn results_must_be_usable_names() {
        check(&["a.txt"], None);
        check(&["CON.txt"], None);
        check(&["2026_報告.docx", "2026_菜單.docx"], None);
        let long = format!("{}_尾巴.txt", "很長的名稱".repeat(20));
        assert_eq!(name(&[&long]), None, "超過 80 字又沒有地方可以切");
        let words = format!("{}.txt", vec!["word"; 30].join(" "));
        let got = name(&[&words]).unwrap();
        assert!(got.chars().count() <= 80 && got.ends_with("word"), "{got}");
    }

    #[test]
    fn folders_keep_their_whole_name() {
        let items = [("春日咖啡.2026", true), ("春日咖啡.2027", true)];
        assert_eq!(common_name(items).as_deref(), Some("春日咖啡"));
        assert_eq!(common_name([(".git", true), ("素材_v2", true)]).as_deref(), Some("素材"));
    }

    #[test]
    fn many_files_are_fast() {
        let files: Vec<String> = (0..2000).map(|i| format!("春日咖啡_素材_{i:04}.png")).collect();
        assert_eq!(common_name(files.iter().map(|f| (f.as_str(), false))).as_deref(), Some("春日咖啡_素材"));
    }
}
