//! 简体中文（中国大陆的用語）：介面的中文都只以繁體寫在程式裡（`tr!("開啟", "Open")`），選了简体中文時
//! 在執行時轉換，不必每個字串再寫一份。
//!
//! 轉換分兩層：
//! 1. 用詞（[`zhcn_terms.txt`](../zhcn_terms.txt)）：臺灣和大陆說法不同的詞，例如 檔案→文件、資料夾→文件夹、
//!    文件→文档、程式→程序、程序→进程、設定→设置、搜尋→搜索、剪貼簿→剪贴板。從左到右、先比對最長的詞；
//!    換上去的結果不會再被轉一次，所以「檔案→文件」與「文件→文档」可以並存。
//! 2. 逐字（[`zhcn_chars.txt`](../zhcn_chars.txt)）：其餘的字轉成简体字（由 ICU 的繁簡轉換產生），引號「」→“”。
//!
//! 只看繁體分不出意思的短字串（同樣是「內容」，在選單是「屬性」、在檢視模式是「內容」）依英文另外寫在
//! [`BY_ENGLISH`]；`trf!` 的樣板要整句改寫時（例如臺灣的「列」是大陆的「行」）寫在 [`TEMPLATES`]。
//!
//! `trf!` 只轉換樣板本身的文字，填進去的值（檔名、路徑、錯誤訊息）照原樣，見 `i18n::format_hans`。
//! 轉換過的字串記下來（[`convert_static`]），同一個字串只轉一次。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TERMS_TXT: &str = include_str!("zhcn_terms.txt");
static CHARS_TXT: &str = include_str!("zhcn_chars.txt");

/// 只看繁體分不出意思的字串：（繁體, 英文, 简体）。繁體與英文都相同時才用
pub const BY_ENGLISH: &[(&str, &str, &str)] = &[
    ("內容", "Properties", "属性"),
    ("內容\tAlt+Enter", "Properties\tAlt+Enter", "属性\tAlt+Enter"),
    ("檢視", "View", "查看"),
];

/// 整句改寫的 `trf!` 樣板：（繁體, 简体）。`{}` 的數量、順序與寫法要和繁體相同，
/// 繁體某一段有字時简体那一段也要有字（單元測試檢查）
pub const TEMPLATES: &[(&str, &str)] = &[
    ("{} 列 × {} 欄", "{} 行 × {} 列"),
    ("超過 {} 列 × {} 欄", "超过 {} 行 × {} 列"),
    ("只顯示前 {} 列、{} 欄", "只显示前 {} 行、{} 列"),
];

struct Tables {
    /// 逐字對照，依繁體字排序
    chars: Vec<(char, char)>,
    terms: HashMap<&'static str, &'static str>,
    /// 最長的詞有幾個字
    longest: usize,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut chars = Vec::with_capacity(3000);
        for line in CHARS_TXT.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let mut it = line.chars();
            while let (Some(t), Some(s)) = (it.next(), it.next()) {
                chars.push((t, s));
            }
        }
        chars.sort_unstable();
        let mut terms = HashMap::new();
        let mut longest = 1;
        for line in TERMS_TXT.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            if let Some((tw, cn)) = line.split_once('\t') {
                longest = longest.max(tw.chars().count());
                terms.insert(tw, cn);
            }
        }
        Tables { chars, terms, longest }
    })
}

/// 一個繁體字的简体字（沒有對照的照原樣）
pub fn char_hans(c: char) -> char {
    let t = tables();
    match t.chars.binary_search_by(|p| p.0.cmp(&c)) {
        Ok(i) => t.chars[i].1,
        Err(_) => c,
    }
}

/// 繁體中文的文字轉成简体中文（大陆用語）
pub fn convert(text: &str) -> String {
    let t = tables();
    // 每個字的位元組位置（最後多一個結尾），比對詞時取任意長度的片段
    let at: Vec<usize> = text.char_indices().map(|(i, _)| i).chain(std::iter::once(text.len())).collect();
    let n = at.len() - 1;
    let mut out = String::with_capacity(text.len());
    let mut k = 0;
    'outer: while k < n {
        for len in (1..=t.longest.min(n - k)).rev() {
            if let Some(cn) = t.terms.get(&text[at[k]..at[k + len]]) {
                out.push_str(cn);
                k += len;
                continue 'outer;
            }
        }
        let c = text[at[k]..].chars().next().unwrap_or_default();
        out.push(char_hans(c));
        k += 1;
    }
    out
}

/// 依英文決定意思的字串（[`BY_ENGLISH`]），其他照一般的轉換
pub fn convert_with(text: &str, en: &str) -> String {
    match BY_ENGLISH.iter().find(|(tw, e, _)| *tw == text && *e == en) {
        Some((_, _, cn)) => cn.to_string(),
        None => convert(text),
    }
}

/// `trf!` 整句改寫的樣板
pub fn template(tw: &str) -> Option<&'static str> {
    TEMPLATES.iter().find(|(t, _)| *t == tw).map(|(_, cn)| *cn)
}

/// 程式裡寫死的字串（`tr!`）轉成简体：記下來，同一個字串只轉一次（介面上的字串有限，轉好的不釋放）
pub fn convert_static(text: &'static str, en: &'static str) -> &'static str {
    type Key = (usize, usize, usize, usize);
    static CACHE: Mutex<Option<HashMap<Key, &'static str>>> = Mutex::new(None);
    // 同樣的繁體字串在不同地方可能指向同一份資料，英文不同時意思可能不同：英文也算進去
    let key = (text.as_ptr() as usize, text.len(), en.as_ptr() as usize, en.len());
    if let Ok(mut cache) = CACHE.lock() {
        let map = cache.get_or_insert_with(HashMap::new);
        if let Some(s) = map.get(&key) {
            return s;
        }
        let s: &'static str = Box::leak(convert_with(text, en).into_boxed_str());
        map.insert(key, s);
        return s;
    }
    Box::leak(convert_with(text, en).into_boxed_str())
}

/// 格式字串（`format!` 的樣板）拆成 `{…}` 之間的文字段落：n 個 `{…}` 有 n + 1 段（可能是空的），
/// `{{`、`}}` 換回 `{`、`}`
pub fn template_segments(template: &str) -> Vec<String> {
    let mut segs = vec![String::new()];
    let mut it = template.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' if it.peek() == Some(&'{') => {
                it.next();
                segs.last_mut().unwrap().push('{');
            }
            '{' => {
                for c in it.by_ref() {
                    if c == '}' {
                        break;
                    }
                }
                segs.push(String::new());
            }
            '}' if it.peek() == Some(&'}') => {
                it.next();
                segs.last_mut().unwrap().push('}');
            }
            c => segs.last_mut().unwrap().push(c),
        }
    }
    segs
}

/// 一個樣板的段落（繁體, 简体）
type Pieces = &'static [(String, String)];

/// `trf!` 的樣板轉成简体時，每一段文字（繁體, 简体）：只留繁體有字的段落（`format_args!` 只會寫出這些）。
/// 記下來，同一個樣板只拆一次
pub fn template_pieces(tw: &'static str) -> Pieces {
    static CACHE: Mutex<Option<HashMap<(usize, usize), Pieces>>> = Mutex::new(None);
    let build = || -> Pieces {
        let segs = template_segments(tw);
        let cn: Vec<String> = match template(tw) {
            Some(t) => template_segments(t),
            None => segs.iter().map(|s| convert(s)).collect(),
        };
        let pieces: Vec<(String, String)> = segs.into_iter().zip(cn).filter(|(t, _)| !t.is_empty()).collect();
        Box::leak(pieces.into_boxed_slice())
    };
    let key = (tw.as_ptr() as usize, tw.len());
    match CACHE.lock() {
        Ok(mut cache) => {
            let map = cache.get_or_insert_with(HashMap::new);
            map.entry(key).or_insert_with(build)
        }
        Err(_) => build(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn tables_are_well_formed() {
        let t = tables();
        assert!(t.chars.len() > 2500, "逐字對照只有 {} 個", t.chars.len());
        // 每個繁體字只出現一次，對照是一個字對一個字
        assert!(t.chars.windows(2).all(|w| w[0].0 < w[1].0), "逐字對照有重複的繁體字");
        // 用詞：每行剛好一個 Tab、左右都不空、左邊不重複
        let mut seen = std::collections::HashSet::new();
        for line in TERMS_TXT.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert_eq!(parts.len(), 2, "用詞的格式不對：{line:?}");
            assert!(!parts[0].is_empty() && !parts[1].is_empty(), "用詞有空的一邊：{line:?}");
            assert!(seen.insert(parts[0]), "用詞重複：{}", parts[0]);
            // 右邊要已經是简体（逐字轉也不會再變；「著」是故意留的：显著、著作）
            assert!(parts[1].chars().all(|c| char_hans(c) == c || c == '著'), "用詞的右邊還有繁體字：{line:?}");
        }
    }

    #[test]
    fn mainland_terms() {
        for (tw, cn) in [
            ("新增資料夾", "新建文件夹"),
            ("在檔案總管開啟", "在文件资源管理器打开"),
            ("設為預設檔案總管", "设为默认文件管理器"),
            ("移到資源回收筒", "移到回收站"),
            ("複製檔案到剪貼簿", "复制文件到剪贴板"),
            ("文件、下載、圖片", "文档、下载、图片"),
            ("背景程序與程式", "后台进程与程序"),
            ("搜尋結果", "搜索结果"),
            ("重新命名", "重命名"),
            ("剪下、貼上、復原", "剪切、粘贴、撤销"),
            ("找不到「報告」", "找不到“报告”"),
            ("滑鼠停在項目上", "鼠标停在项目上"),
            ("狀態列、工具列與側欄", "状态栏、工具栏与侧边栏"),
            ("每一列的高度", "每一行的高度"),
            ("新增分頁", "新建标签页"),
            ("右鍵選單", "右键菜单"),
            ("十張投影片", "十张幻灯片"),
            ("效果顯著", "效果显著"),
            ("輕點一下讓預覽留著", "轻点一下让预览留着"),
        ] {
            assert_eq!(convert(tw), cn, "{tw}");
        }
        // 英文、數字與符號照原樣
        assert_eq!(convert("Ctrl+Shift+N · 100% · C:\\Users"), "Ctrl+Shift+N · 100% · C:\\Users");
        assert_eq!(convert(""), "");
    }

    #[test]
    fn meaning_from_english() {
        assert_eq!(convert_with("內容", "Properties"), "属性");
        assert_eq!(convert_with("內容", "Content"), "内容");
        assert_eq!(convert_with("檢視", "View"), "查看");
        assert_eq!(convert_with("檢視模式", "View mode"), "视图模式");
        // 同一份繁體字串、英文不同：分開記
        let tw: &'static str = "內容";
        assert_eq!(convert_static(tw, "Properties"), "属性");
        assert_eq!(convert_static(tw, "Content"), "内容");
        assert!(std::ptr::eq(convert_static(tw, "Content"), convert_static(tw, "Content")));
    }

    #[test]
    fn templates_keep_their_placeholders() {
        assert_eq!(template_segments("找不到 {name}。"), ["找不到 ", "。"]);
        assert_eq!(template_segments("{} 列 × {} 欄"), ["", " 列 × ", " 欄"]);
        assert_eq!(template_segments("{{x}} {:>5} {0:?}"), ["{x} ", " ", ""]);
        for (tw, cn) in TEMPLATES {
            let (a, b) = (template_segments(tw), template_segments(cn));
            assert_eq!(a.len(), b.len(), "{tw} 與 {cn} 的 {{}} 數量不同");
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.is_empty(), y.is_empty(), "{tw} 與 {cn} 有字的段落不同");
            }
            let placeholders = |s: &str| s.match_indices('{').map(|(i, _)| s[i..].split('}').next().unwrap_or("").to_string()).collect::<Vec<_>>();
            assert_eq!(placeholders(tw), placeholders(cn), "{tw} 與 {cn} 的 {{}} 寫法不同");
        }
        let pieces = template_pieces("{} 列 × {} 欄");
        assert_eq!(pieces, [(" 列 × ".to_string(), " 行 × ".to_string()), (" 欄".to_string(), " 列".to_string())]);
    }

    /// 原始碼裡所有介面字串：`tr!`、`trf!`、`trn!` 的繁體字串（不含 `#[cfg(test)]` 之後的測試）。
    /// 回傳（檔案, 巨集, 繁體, `trf!`/`trn!` 的參數有沒有字串或整數常值）
    fn source_strings() -> Vec<(String, &'static str, String, bool)> {
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        // picker-dll 也引入這個檔案：它的 CARGO_MANIFEST_DIR 在下一層
        let root = if manifest.join("src/zhcn.rs").exists() { manifest } else { manifest.join("..") };
        let mut files = Vec::new();
        let mut dirs = vec![root.join("src"), root.join("picker-dll/src")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    files.push(p);
                }
            }
        }
        assert!(files.len() > 50, "找不到原始碼（{}）", root.display());
        let mut out = Vec::new();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let body = match text.find("\n#[cfg(test)]") {
                Some(i) => &text[..i],
                None => &text[..],
            };
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            for (mac, zh, literal_arg) in scan_macros(body) {
                out.push((name.clone(), mac, zh, literal_arg));
            }
        }
        out
    }

    /// 簡單的 Rust 掃描：略過註解、字串、字元常值，找出 tr!( trf!( trn!( 與它們的參數
    fn scan_macros(src: &str) -> Vec<(&'static str, String, bool)> {
        let b: Vec<char> = src.chars().collect();
        let mut found = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if let Some(end) = skip_trivia(&b, i) {
                i = end;
                continue;
            }
            let ident_before = i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_');
            let mac = ["trf!(", "trn!(", "tr!("].into_iter().find(|m| !ident_before && b[i..].starts_with(&m.chars().collect::<Vec<_>>()));
            if let Some(m) = mac {
                let (args, end) = split_args(&b, i + m.chars().count());
                let kind: &'static str = &m[..m.len() - 2];
                let first = if kind == "trn" { args.first().and_then(|a| a.split_once(';').map(|x| x.1.to_string())).unwrap_or_default() } else { args.first().cloned().unwrap_or_default() };
                // 樣板は繁體・英文・日本語（日本語は省略可）：日本語の樣板があればその次からが參數
                let templates = if kind == "trf" { 2 } else { 3 };
                let has_ja = args.get(templates).is_some_and(|a| string_literal(a.trim()).is_some());
                let rest = if kind == "tr" { &[][..] } else { args.get(templates + usize::from(has_ja)..).unwrap_or(&[]) };
                let literal_arg = rest.iter().any(|a| {
                    let v = a.trim();
                    let v = match v.split_once('=') {
                        Some((k, x)) if k.trim().chars().all(|c| c.is_alphanumeric() || c == '_') && !x.starts_with('=') => x.trim(),
                        _ => v,
                    };
                    v.starts_with('"') || v.starts_with("r\"") || v.starts_with("r#") || v.chars().next().is_some_and(|c| c.is_ascii_digit())
                });
                if let Some(zh) = string_literal(first.trim()) {
                    found.push((kind, zh, literal_arg));
                }
                i = end;
                continue;
            }
            i += 1;
        }
        found
    }

    /// 從 i 開始是註解、字串或字元常值時回傳它結束的位置
    fn skip_trivia(b: &[char], i: usize) -> Option<usize> {
        let at = |k: usize| b.get(k).copied().unwrap_or('\0');
        if at(i) == '/' && at(i + 1) == '/' {
            let mut k = i;
            while k < b.len() && b[k] != '\n' {
                k += 1;
            }
            return Some(k);
        }
        if at(i) == '/' && at(i + 1) == '*' {
            let mut k = i + 2;
            while k + 1 < b.len() && !(b[k] == '*' && b[k + 1] == '/') {
                k += 1;
            }
            return Some(k + 2);
        }
        let ident_before = i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_');
        if at(i) == 'r' && !ident_before && (at(i + 1) == '"' || (at(i + 1) == '#' && (at(i + 2) == '"' || at(i + 2) == '#'))) {
            let mut k = i + 1;
            let mut hashes = 0;
            while at(k) == '#' {
                hashes += 1;
                k += 1;
            }
            k += 1;
            loop {
                if k >= b.len() {
                    return Some(k);
                }
                if b[k] == '"' && (0..hashes).all(|h| at(k + 1 + h) == '#') {
                    return Some(k + 1 + hashes);
                }
                k += 1;
            }
        }
        if at(i) == '"' {
            let mut k = i + 1;
            while k < b.len() && b[k] != '"' {
                k += if b[k] == '\\' { 2 } else { 1 };
            }
            return Some(k + 1);
        }
        if at(i) == '\'' {
            // 字元常值（'a'、'\n'、'\u{E000}'）；生命週期（'a）不是
            if at(i + 1) == '\\' {
                let mut k = i + 2;
                while k < b.len() && b[k] != '\'' {
                    k += 1;
                }
                return Some(k + 1);
            }
            if at(i + 2) == '\'' {
                return Some(i + 3);
            }
        }
        None
    }

    /// 從 i（左括號後面）開始切出頂層的參數，回傳參數與右括號後的位置
    fn split_args(b: &[char], mut i: usize) -> (Vec<String>, usize) {
        let mut args = Vec::new();
        let mut cur = String::new();
        let mut depth = 0;
        while i < b.len() {
            if let Some(end) = skip_trivia(b, i) {
                cur.extend(&b[i..end.min(b.len())]);
                i = end;
                continue;
            }
            match b[i] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => {
                    args.push(cur);
                    return (args, i + 1);
                }
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    args.push(std::mem::take(&mut cur));
                    i += 1;
                    continue;
                }
                _ => {}
            }
            cur.push(b[i]);
            i += 1;
        }
        (args, i)
    }

    /// 一般的字串常值（含跳脫字元、行尾的 \ 接續）或原始字串；其他（數字、變數）回傳 None
    fn string_literal(src: &str) -> Option<String> {
        if let Some(rest) = src.strip_prefix('r') {
            let hashes = rest.chars().take_while(|c| *c == '#').count();
            let inner = rest.get(hashes + 1..rest.len().checked_sub(hashes + 1)?)?;
            return Some(inner.to_string());
        }
        let inner = src.strip_prefix('"')?.strip_suffix('"')?;
        let mut out = String::new();
        let mut it = inner.chars().peekable();
        while let Some(c) = it.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match it.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '0' => out.push('\0'),
                'u' => {
                    let hex: String = it.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                '\n' => {
                    while it.peek().is_some_and(|c| c.is_whitespace()) {
                        it.next();
                    }
                }
                c => out.push(c),
            }
        }
        Some(out)
    }

    /// 轉成简体後不該出現的臺灣用語（逐字轉成简体字的樣子）。新的字串用到這些詞時，在 zhcn_terms.txt 加上大陆的說法
    const TAIWAN_TERMS: &[&str] = &[
        "资料夹", "档案", "档名", "视窗", "设定", "预设", "搜寻", "萤幕", "滑鼠", "伺服器", "网路", "储存", "程式", "资讯", "讯息", "捷径", "剪贴簿", "列印", "游标", "选单", "功能表", "对话方块", "核取",
        "进阶", "自订", "停用", "套用", "撷取", "侦测", "载入", "存取", "执行", "软体", "硬体", "记忆体", "位元", "快取", "物件", "介面", "使用者", "支援", "品质", "透过", "范本", "范例", "回报", "帐号",
        "帐户", "凭证", "签章", "金钥", "连线", "线上", "影片", "相片", "音讯", "视讯", "简报", "试算表", "纪录", "身分", "装置", "全形", "巨集", "橘色", "选取", "复原", "贴上", "剪下", "重新命名",
        "重新整理", "递增", "递减", "建立", "新增", "拖曳", "点选", "字型", "字元", "重点色", "侧栏", "状态列", "工具列", "路径列", "标题列", "分页", "卷动", "回收筒", "总管", "磁碟", "硬碟", "光碟",
        "缩图", "图示", "清单", "钉选", "逾时", "专案", "原档", "目前", "巢状", "字串", "指令", "常值", "跳脱", "辨识", "活页簿", "元件", "进位", "树状", "导览", "版面", "字码页", "命令列", "纯文字",
        "色码", "批次", "重设", "汇入", "「", "」", "『", "』",
    ];

    pub(crate) fn taiwan_terms_in(text: &str) -> Vec<&'static str> {
        TAIWAN_TERMS.iter().copied().filter(|t| text.contains(t)).collect()
    }

    #[test]
    fn every_interface_string_reads_as_mainland_chinese() {
        let strings = source_strings();
        assert!(strings.len() > 1000, "只找到 {} 個介面字串", strings.len());
        let mut problems = Vec::new();
        for (file, mac, zh, _) in &strings {
            // trf!／trn! 是一段一段轉的（見 template_pieces）
            let cn = if *mac == "tr" {
                convert(zh)
            } else {
                match template(zh) {
                    Some(t) => t.to_string(),
                    None => template_segments(zh).iter().map(|s| convert(s)).collect::<Vec<_>>().join("{}"),
                }
            };
            let bad = taiwan_terms_in(&cn);
            if !bad.is_empty() {
                problems.push(format!("{file}：{zh:?} → {cn:?}（{bad:?}）"));
            }
        }
        // 不是 tr! 的介面文字（更新後的新功能、主題名稱）在 whatsnew.rs、themes.rs 的測試裡檢查：
        // picker-dll 也引入這個檔案，這裡不能用到它沒有的模組
        assert!(problems.is_empty(), "轉成简体後還有臺灣用語（在 src/zhcn_terms.txt 加上大陆的說法）：\n{}", problems.join("\n"));
    }

    #[test]
    fn simplified_readme_reads_as_mainland_chinese() {
        // README.zh-CN.md 是 README.zh-TW.md 用同一份對照轉換後再人工調整的：連到其他檔案的網址（繁體文件的錨點）不算
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("README.zh-CN.md").exists() { manifest } else { manifest.join("..") };
        let Ok(text) = std::fs::read_to_string(root.join("README.zh-CN.md")) else { panic!("找不到 README.zh-CN.md") };
        let mut body = String::new();
        let mut rest = text.as_str();
        // 拿掉 ](網址) 與 href="…"、src="…"
        while let Some(i) = rest.find("](").into_iter().chain(rest.find("href=\"")).chain(rest.find("src=\"")).min() {
            body.push_str(&rest[..i]);
            let after = &rest[i..];
            let end = if after.starts_with("](") { after.find(')') } else { after[6..].find('"').map(|k| k + 6) };
            rest = &after[end.map_or(after.len(), |e| e + 1)..];
        }
        body.push_str(rest);
        let bad = taiwan_terms_in(&body);
        assert!(bad.is_empty(), "README.zh-CN.md 還有臺灣用語：{bad:?}");
        assert!(text.contains("<b>简体中文</b>") && text.contains("href=\"README.zh-TW.md\"") && text.contains("href=\"README.md\""));
    }

    #[test]
    fn format_arguments_are_not_literals() {
        // 編譯器會把字串、整數常值併進樣板，简体中文就對不上樣板的段落（見 i18n::format_hans）
        let bad: Vec<String> = source_strings().into_iter().filter(|s| s.3).map(|(file, mac, zh, _)| format!("{file}：{mac}!({zh:?}, …)")).collect();
        assert!(bad.is_empty(), "trf!／trn! 的參數不要寫字串或整數常值（改成變數或寫進樣板）：\n{}", bad.join("\n"));
    }

    #[test]
    fn the_scanner_finds_strings() {
        let src = "let a = tr!(\"開啟\", \"Open\"); // tr!(\"註解\", \"x\")\nlet b = trf!(\"找不到 {}\", \"Can't find {}\", \"{} が見つかりません\", \"常值\");\nlet c = trn!(n; \"{} 個\", \"{} item\", \"{} items\", n); let d = str!(\"x\");\nlet e = tr!(\"一\\\n   二\", \"x\");";
        let found = scan_macros(src);
        assert_eq!(found, [("tr", "開啟".to_string(), false), ("trf", "找不到 {}".to_string(), true), ("trn", "{} 個".to_string(), false), ("tr", "一二".to_string(), false)]);
    }
}
