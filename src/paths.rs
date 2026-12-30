//! Windows 路徑的純字串處理（不碰檔案系統）。

pub fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// `\\?\` 或 `\\.\` 開頭的延伸／裝置路徑。
pub fn is_extended(p: &str) -> bool {
    p.starts_with("\\\\?\\") || p.starts_with("\\\\.\\")
}

/// 網路共用的路徑：`\\server\share\...` 或 `\\?\UNC\server\share\...`（裝置路徑 `\\.\` 不算）。
pub fn is_unc(p: &str) -> bool {
    if p.len() >= 8 && p.is_char_boundary(8) && p[..8].eq_ignore_ascii_case("\\\\?\\UNC\\") {
        return true;
    }
    let b = p.as_bytes();
    b.len() >= 2 && is_sep(b[0] as char) && is_sep(b[1] as char) && !is_extended(p)
}

/// 只有電腦名稱、沒有共用資料夾名稱的網路路徑（`\\nas`、`\\nas\`、`\\192.168.1.10`、`//nas`、
/// `\\?\UNC\nas`）：回傳電腦名稱（`nas`）。這一層要列出那台電腦的共用資料夾，不是真的資料夾。
/// 後面有共用資料夾名稱（`\\nas\share`）、裝置路徑（`\\.\`、`\\?\C:\`）時回傳 None。
pub fn unc_server(p: &str) -> Option<&str> {
    let rest = if p.len() >= 8 && p.is_char_boundary(8) && normalize_separators(&p[..8]).eq_ignore_ascii_case("\\\\?\\UNC\\") {
        &p[8..]
    } else {
        let b = p.as_bytes();
        if b.len() < 3 || !is_sep(b[0] as char) || !is_sep(b[1] as char) {
            return None;
        }
        &p[2..]
    };
    let rest = rest.trim_end_matches(is_sep);
    if rest.is_empty() || rest.contains(is_sep) || rest == "?" || rest == "." {
        return None;
    }
    Some(rest)
}

/// 網路路徑的共用資料夾根目錄（`\\nas\share\sub` → `\\nas\share`），連線、登入時用。
/// 只有電腦名稱時回傳 None。
pub fn unc_share_root(p: &str) -> Option<String> {
    let p = normalize_separators(p);
    let p = p.strip_prefix("\\\\?\\UNC\\").map(|r| format!("\\\\{r}")).unwrap_or(p);
    if !is_unc(&p) || is_extended(&p) {
        return None;
    }
    let rl = root_len(&p);
    (rl > 2).then(|| trim_end_sep(&p[..rl]).to_string())
}

/// 「上一層」要去的地方：一般是 [`parent`]；在共用資料夾的根目錄（`\\nas\share`）時是那台電腦的共用資料夾清單（`\\nas`），
/// 共用資料夾清單再往上是「網路」頁。
pub fn up_target(p: &str) -> Option<String> {
    parent(p)
        .or_else(|| {
            let root = unc_share_root(p).filter(|r| same_path(r, p))?;
            let server = &root[2..root[2..].find(is_sep)? + 2];
            Some(format!("\\\\{server}"))
        })
        .or_else(|| unc_server(p).map(|_| NETWORK_PAGE.to_string()))
}

/// 是不是共用資料夾本身（`\\nas\share`）：在共用資料夾清單裡那一列，不能刪除、移動、重新命名
pub fn is_share_root(p: &str) -> bool {
    unc_share_root(p).is_some_and(|r| same_path(&r, p))
}

/// 磁碟機路徑（`C:\...`、`\\?\C:\...`）的根目錄（`C:\`，給 GetDriveTypeW 用）；
/// 網路共用、裝置路徑、不完整的路徑回傳 None。
pub fn drive_root(p: &str) -> Option<String> {
    let p = p.strip_prefix("\\\\?\\").unwrap_or(p);
    let b = p.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':').then(|| format!("{}:\\", (b[0] as char).to_ascii_uppercase()))
}

pub fn normalize_separators(p: &str) -> String {
    p.replace('/', "\\")
}

/// 根目錄長度：`C:\` → 3、`C:` → 2、`\\server\share` → 到 share 結尾。
/// 不是完整路徑時回傳 0。
pub fn root_len(p: &str) -> usize {
    // 手機等裝置：「::this-pc\裝置名稱」是根目錄（見 [`is_device_path`]）
    if let Some(rest) = p.strip_prefix(DEVICE_PREFIX) {
        return if rest.is_empty() { 0 } else { DEVICE_PREFIX.len() + rest.find(is_sep).unwrap_or(rest.len()) };
    }
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return if b.len() >= 3 && (b[2] == b'\\' || b[2] == b'/') { 3 } else { 2 };
    }
    if b.len() >= 2 && (b[0] == b'\\' || b[0] == b'/') && (b[1] == b'\\' || b[1] == b'/') {
        // \\server\share
        let rest = &p[2..];
        let mut parts = 0;
        let mut idx = 2;
        for (i, c) in rest.char_indices() {
            if is_sep(c) {
                parts += 1;
                if parts == 2 {
                    return 2 + i;
                }
            }
            idx = 2 + i + c.len_utf8();
        }
        if parts == 1 && idx > 2 && !p.ends_with(is_sep) {
            return p.len();
        }
        return 0;
    }
    0
}

/// `C:\...` 或 `\\server\share\...` 這種不依賴目前目錄的完整路徑。
/// 命令列傳進來的路徑。結尾是反斜線又加了引號的參數（`"D:\"`，例如開磁碟、或程式給的 `C:\資料夾\`）
/// 照 Windows 的拆法會把 `\"` 當成字面的引號，變成 `D:"`：把結尾那個引號改回反斜線。也去掉前後的空白。
pub fn clean_arg(arg: &str) -> String {
    let a = arg.trim();
    match a.strip_suffix('"') {
        Some(rest) if !rest.is_empty() && !rest.contains('"') => format!("{rest}\\"),
        _ => a.to_string(),
    }
}

pub fn is_fully_qualified(p: &str) -> bool {
    if is_extended(p) {
        return false;
    }
    let b = p.as_bytes();
    if b.len() >= 3 && b[1] == b':' && b[0].is_ascii_alphabetic() && (b[2] == b'\\' || b[2] == b'/') {
        return true;
    }
    if b.len() >= 5 && (b[0] == b'\\') && (b[1] == b'\\') {
        let rl = root_len(p);
        if rl > 2 {
            let root = &p[2..rl];
            let mut it = root.split(is_sep);
            let server = it.next().unwrap_or("");
            let share = it.next().unwrap_or("");
            return !server.is_empty() && !share.is_empty();
        }
    }
    false
}

/// 去掉結尾分隔符號，但保留磁碟根目錄的 `\`（`C:\`）。
pub fn trim_end_sep(p: &str) -> &str {
    let mut end = p.len();
    while end > 0 && p[..end].ends_with(is_sep) {
        let candidate = &p[..end - 1];
        // 保留 "C:\"
        if candidate.len() == 2 && candidate.as_bytes()[1] == b':' {
            break;
        }
        // 不要把 "\\" 開頭吃光
        if candidate.is_empty() || candidate == "\\" {
            break;
        }
        end -= 1;
    }
    &p[..end]
}

pub fn is_root(p: &str) -> bool {
    let t = trim_end_sep(p);
    let rl = root_len(t);
    rl > 0 && rl >= t.len()
}

pub fn parent(p: &str) -> Option<String> {
    let t = trim_end_sep(p);
    let rl = root_len(t);
    if rl == 0 || t.len() <= rl {
        return None;
    }
    let idx = t.rfind(is_sep)?;
    if idx < rl {
        // 父層就是根目錄
        let root = &t[..rl];
        return Some(if root.len() == 2 { format!("{root}\\") } else { root.to_string() });
    }
    let parent = &t[..idx];
    if parent.len() == 2 && parent.as_bytes()[1] == b':' {
        return Some(format!("{parent}\\"));
    }
    if parent.len() < rl {
        return Some(t[..rl].to_string());
    }
    Some(parent.to_string())
}

/// 最後一個路徑元件；根目錄回傳空字串。
pub fn file_name(p: &str) -> &str {
    let t = trim_end_sep(p);
    if is_root(t) {
        return "";
    }
    match t.rfind(is_sep) {
        Some(i) => &t[i + 1..],
        None => t,
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        return name.to_string();
    }
    if dir.ends_with(is_sep) {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

fn fold(c: char) -> char {
    // Windows 檔名比較採大寫對照；單一字元對照即可涵蓋常見情況。
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// 不分大小寫比較用的字元（同 Windows 比較檔名的方式）
pub fn fold_char(c: char) -> char {
    fold(c)
}

/// 不分大小寫比較用的字串（同 Windows 比較檔名的方式）：兩個名稱的 fold_case 相同就是同一個名稱
pub fn fold_case(s: &str) -> String {
    s.chars().map(fold).collect()
}

pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    let mut ia = a.chars();
    let mut ib = b.chars();
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) => {
                if x != y && fold(x) != fold(y) {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn starts_with_ignore_case(s: &str, prefix: &str) -> Option<usize> {
    let mut is = s.char_indices();
    for pc in prefix.chars() {
        let (_, sc) = is.next()?;
        if sc != pc && fold(sc) != fold(pc) {
            return None;
        }
    }
    Some(is.next().map(|(i, _)| i).unwrap_or(s.len()))
}

/// 檔案系統語意的「同一路徑」（Windows 預設不分大小寫）。
pub fn same_path(a: &str, b: &str) -> bool {
    eq_ignore_case(trim_end_sep(&normalize_separators(a)), trim_end_sep(&normalize_separators(b)))
}

/// 一批改名（`names`：原路徑的 [`path_key`] → 新名稱）之後 `path` 在哪裡：它自己和上層裡改了名的那幾層
/// 換掉。每一層都照原本的路徑比對，名稱互換、上下層一起改都對。沒有受影響時是 None
pub fn after_renames(path: &str, names: &std::collections::HashMap<String, String>) -> Option<String> {
    let whole = path_key(path);
    // 自己和上層都沒改名（大多數是這樣）就不用拆開路徑。一層一層查表：改幾千個、又要比對幾萬條路徑時也不會慢
    if !whole.match_indices('\\').map(|(i, _)| &whole[..i]).chain([whole.as_str()]).any(|p| names.contains_key(p)) {
        return None;
    }
    let mut current = trim_end_sep(path).to_string();
    // 從最裡層往外
    let mut tail = Vec::new();
    let mut changed = false;
    while let Some(up) = parent(&current) {
        tail.push(match names.get(&path_key(&current)) {
            Some(new) => {
                changed = true;
                new.clone()
            }
            None => file_name(&current).to_string(),
        });
        current = up;
    }
    changed.then(|| tail.iter().rev().fold(current, |dir, name| join(&dir, name)))
}

/// 查表用的鍵：兩個路徑 [`same_path`] 時鍵相同。要在很多項目裡找路徑時先做成集合或對照表，
/// 一項一項比對的話項目多時畫面會卡住
pub fn path_key(p: &str) -> String {
    fold_case(trim_end_sep(&normalize_separators(p)))
}

/// 兩份清單是不是同一批路徑（順序不拘；比對方式同 [`same_path`]）。項目很多時也只花線性時間
pub fn same_path_set(a: &[String], b: &[String]) -> bool {
    let b_keys: std::collections::HashSet<String> = b.iter().map(|p| path_key(p)).collect();
    a.len() == b.len() && a.iter().all(|p| b_keys.contains(&path_key(p)))
}

/// 拖放目標檢查：不能放進被拖曳的項目本身或它的子資料夾，
/// 也不必放回它們原本所在的資料夾（全部都已經在那裡）。
pub fn drop_target_ok(target: &str, sources: &[String]) -> bool {
    // 「網路」頁和共用資料夾清單（`\\nas`）不是真的資料夾
    if is_virtual_list(target) {
        return false;
    }
    if sources.iter().any(|s| is_same_or_descendant(s, target)) {
        return false;
    }
    !all_in_folder(target, sources)
}

/// 拖到側欄的資源回收筒可以刪除：全都是真的檔案或資料夾。磁碟、共用資料夾本身、手機上的項目（沒有回收筒）、
/// 已經在回收筒裡的都不行
pub fn recyclable(sources: &[String]) -> bool {
    !sources.is_empty()
        && sources.iter().all(|s| {
            is_fully_qualified(s)
                && !is_device_path(s)
                && parent(s).is_some_and(|p| !is_virtual_list(&p))
                && !s.split(is_sep).any(|part| part.eq_ignore_ascii_case("$Recycle.Bin"))
        })
}

/// 右鍵拖曳的放置目標：和 [`drop_target_ok`] 一樣，但可以放回原本的資料夾（同檔案總管，
/// 在空白處放開會出現選單：建立捷徑、複製一份、壓縮程式的解壓縮…）。
pub fn right_drop_target_ok(target: &str, sources: &[String]) -> bool {
    drop_target_ok(target, sources) || (!is_virtual_list(target) && all_in_folder(target, sources))
}

/// 來源全都直接在 `folder` 裡（拖放到原本的位置）
pub fn all_in_folder(folder: &str, sources: &[String]) -> bool {
    !sources.is_empty() && sources.iter().all(|s| parent(s).is_some_and(|p| same_path(&p, folder)))
}

/// candidate 等於 ancestor 或位於其下。
pub fn is_same_or_descendant(ancestor: &str, candidate: &str) -> bool {
    let a = normalize_separators(ancestor);
    let c = normalize_separators(candidate);
    let a = trim_end_sep(&a);
    let c = trim_end_sep(&c);
    match starts_with_ignore_case(c, a) {
        Some(end) if end == c.len() => true,
        Some(end) => a.ends_with('\\') || c[end..].starts_with('\\'),
        None => false,
    }
}

/// 搜尋結果的「所在位置」：相對於搜尋起點的路徑，比完整路徑短很多（完整位置在滑鼠停著時顯示）。
/// 就在起點裡的項目顯示起點資料夾的名稱；起點之外（不應該發生）照樣顯示完整路徑。
pub fn relative_location(root: &str, dir: &str) -> String {
    let r = normalize_separators(root);
    let d = normalize_separators(dir);
    let r = trim_end_sep(&r);
    let d = trim_end_sep(&d);
    match starts_with_ignore_case(d, r) {
        Some(end) if end == d.len() => {
            let name = file_name(r);
            if name.is_empty() { r.to_string() } else { name.to_string() }
        }
        Some(end) if r.ends_with('\\') => d[end..].to_string(),
        Some(end) if d[end..].starts_with('\\') => d[end + 1..].to_string(),
        _ => dir.to_string(),
    }
}

const INVALID_NAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// 新名稱是否可用：不可為空、`.`、`..`，不含保留字元，結尾不可是空白或句點。
pub fn valid_name(name: &str) -> bool {
    if name.trim().is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.chars().any(|c| (c as u32) < 32 || INVALID_NAME_CHARS.contains(&c)) {
        return false;
    }
    !(name.ends_with(' ') || name.ends_with('.'))
}

const RESERVED_DEVICE_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// 是否為 Windows 保留裝置名稱（CON、NUL、COM1…，不論副檔名）。
pub fn is_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    RESERVED_DEVICE_NAMES.iter().any(|r| r.eq_ignore_ascii_case(stem))
}

/// 清單上就地改名打完字後的新檔名：去掉頭尾空白；副檔名沒顯示時（`keep_ext`）把原本的副檔名接回去。
/// 名稱清空時回傳 None（不然會改成只剩副檔名，例如「.docx」）。
pub fn renamed(typed: &str, old_name: &str, keep_ext: bool) -> Option<String> {
    let mut name = typed.trim().to_string();
    if name.is_empty() {
        return None;
    }
    if keep_ext {
        if let Some(i) = old_name.rfind('.').filter(|i| *i > 0) {
            name.push_str(&old_name[i..]);
        }
    }
    Some(name)
}

/// 路徑每個元件都不含 Shell 不支援、或會被 Windows 自動正規化的名稱。
pub fn components_valid(p: &str) -> bool {
    let rl = root_len(p);
    if rl == 0 {
        return false;
    }
    p[rl..].split(is_sep).filter(|c| !c.is_empty()).all(valid_name)
}

/// 重新解析點標籤是否為「連結」（符號連結、junction、掛載點、WSL 連結等名稱代理）。
///
/// 只看 FILE_ATTRIBUTE_REPARSE_POINT 會把 OneDrive 等雲端檔案（IO_REPARSE_TAG_CLOUD_*）、
/// 重複資料刪除、App 執行別名也當成連結：類型顯示成「連結」、側欄展不開、搜尋與複製被拒絕。
/// 這些都不是名稱代理（IsReparseTagNameSurrogate 的 0x20000000 位元為 0），照一般項目處理即可。
pub fn reparse_is_link(tag: u32) -> bool {
    tag & 0x2000_0000 != 0
}

/// 路徑列輸入的相對路徑（`..`、`子資料夾`、`\Windows`）以目前資料夾 `base` 為準組成完整路徑；
/// 已經是完整路徑（`C:\…`、`C:`、`\\server\share`、延伸格式）時回傳 None。
/// `..` 等元件交給 GetFullPathNameW 正規化。
pub fn resolve_relative(base: &str, input: &str) -> Option<String> {
    if input.is_empty() || root_len(input) > 0 || is_extended(input) {
        return None;
    }
    let rl = root_len(base);
    if rl == 0 {
        return None;
    }
    if input.starts_with(is_sep) {
        // `\\server` 這種不完整的 UNC 不猜
        if input.len() >= 2 && input[1..].starts_with(is_sep) {
            return None;
        }
        // `\Windows`：目前磁碟（或網路共用）的根目錄底下
        return Some(format!("{}{}", trim_end_sep(&base[..rl]).trim_end_matches(is_sep), input));
    }
    Some(join(base, input))
}

/// 磁碟種類（沒有磁碟區名稱時決定顯示什麼）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveKind {
    Fixed,
    Removable,
    Optical,
    Network,
    /// 「新增網路位置」加的，沒有磁碟代號
    NetworkPlace,
    RamDisk,
    /// 手機、相機等沒有磁碟代號的裝置
    Device,
}

/// 磁碟顯示的名稱，和檔案總管相同：「Windows (C:)」；沒有磁碟區名稱時依種類，例如「本機磁碟 (D:)」。
/// 不是磁碟代號根目錄時回傳 None
pub fn drive_name(root: &str, label: &str, kind: DriveKind) -> Option<String> {
    let root = drive_root(root)?;
    let letter = &root[..2];
    let label = label.trim();
    let name = if !label.is_empty() {
        label.to_string()
    } else {
        match kind {
            DriveKind::Fixed => tr!("本機磁碟", "Local Disk", "ローカル ディスク"),
            DriveKind::Removable => tr!("USB 磁碟機", "USB Drive", "USBドライブ"),
            DriveKind::Optical => tr!("DVD 光碟機", "DVD Drive", "DVDドライブ"),
            DriveKind::Network => tr!("網路磁碟機", "Network Drive", "ネットワーク ドライブ"),
            DriveKind::NetworkPlace => tr!("網路位置", "Network Location", "ネットワークの場所"),
            DriveKind::RamDisk => tr!("RAM 磁碟", "RAM Disk", "RAMディスク"),
            DriveKind::Device => tr!("行動裝置", "Portable Device", "ポータブルデバイス"),
        }
        .to_string()
    };
    Some(format!("{name} ({letter})"))
}

/// 路徑就是磁碟代號的根目錄（「C:\」「c:」），不是它底下的項目
pub fn is_drive_root(path: &str) -> bool {
    let p = path.strip_prefix("\\\\?\\").unwrap_or(path);
    drive_root(p).is_some() && p[2..].chars().all(is_sep)
}

/// 「本機」頁（列出所有磁碟和剩餘空間）：分頁、上一頁／下一頁紀錄、分頁記錄與起始資料夾設定裡用這個記號代替路徑
pub const DRIVES_PAGE: &str = "::this-pc";

/// 「網路」頁（區域網路上的電腦和裝置）：和 [`DRIVES_PAGE`] 一樣用記號代替路徑
pub const NETWORK_PAGE: &str = "::network";

/// 路徑列裡代表「網路」頁的寫法（不分大小寫，結尾的反斜線不算）
pub fn is_network_alias(text: &str) -> bool {
    let t = text.trim().trim_matches('"').trim_end_matches('\\');
    ["網路", "网络", "network", NETWORK_PAGE, "shell:networkplacesfolder", "::{f02c1a0d-be21-4350-88b0-7367fc96ef3c}"]
        .iter()
        .any(|a| t.eq_ignore_ascii_case(a))
}

/// 清單上不是真的資料夾：「網路」頁和一台電腦的共用資料夾清單（`\\nas`）。這兩層不能新增、貼上、刪除、改名或搜尋子資料夾
pub fn is_virtual_list(p: &str) -> bool {
    p == NETWORK_PAGE || unc_server(p).is_some()
}

/// 「網路」頁上電腦以外的裝置（`::network\名稱`，見 win/network.rs）
pub fn is_network_device(p: &str) -> bool {
    p.strip_prefix(NETWORK_PAGE).is_some_and(|rest| rest.starts_with('\\'))
}

/// 手機、相機等沒有磁碟代號的裝置：在 Stillfeather 裡寫成「::this-pc\裝置名稱\資料夾…」。
/// 這不是 Win32 路徑，不能交給檔案 API；瀏覽和檔案作業走殼層（win/device.rs）
pub const DEVICE_PREFIX: &str = "::this-pc\\";

pub fn is_device_path(p: &str) -> bool {
    p.len() > DEVICE_PREFIX.len() && p.starts_with(DEVICE_PREFIX)
}

/// 裝置管理員列出的「可攜裝置」介面路徑裡，有沒有可能是手機、相機這類裝置。
/// 插著的隨身碟、記憶卡也會登記成可攜裝置（路徑是「\\?\SWD#WPDBUSENUM#…」），它們有磁碟代號，不算。
pub fn may_be_phone_interface(path: &str) -> bool {
    !path.to_ascii_uppercase().contains("SWD#WPDBUSENUM#")
}

/// 裝置路徑整理：分隔符號統一、去掉「.」「..」和多餘的反斜線（不能交給 GetFullPathNameW）
pub fn normalize_device(path: &str) -> String {
    let path = normalize_separators(path);
    let Some(rest) = path.strip_prefix(DEVICE_PREFIX) else { return path };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        DRIVES_PAGE.to_string()
    } else {
        format!("{DEVICE_PREFIX}{}", parts.join("\\"))
    }
}

/// 裝置本身（不是裡面的資料夾）
pub fn is_device_root(p: &str) -> bool {
    is_device_path(p) && !trim_end_sep(p)[DEVICE_PREFIX.len()..].contains(is_sep)
}

/// 裝置資料夾裡的名稱：不含路徑分隔符號；同一層裡同名的第二個起加上「 (2)」（手機允許重複的名稱）
pub fn unique_name(name: &str, seen: &mut std::collections::HashSet<String>) -> String {
    let name: String = name.chars().map(|c| if is_sep(c) { '_' } else { c }).collect();
    if seen.insert(name.clone()) {
        return name;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name.as_str(), ""),
    };
    let mut n = 2;
    loop {
        let next = format!("{stem} ({n}){ext}");
        if seen.insert(next.clone()) {
            return next;
        }
        n += 1;
    }
}

/// 給人看的寫法：裝置路徑寫成「本機\裝置\資料夾」，「網路」頁寫成「網路」，其他照原樣
pub fn friendly(p: &str) -> String {
    if let Some(rest) = p.strip_prefix(DEVICE_PREFIX) {
        return format!("{}\\{rest}", drives_page_title());
    }
    match p.strip_prefix(NETWORK_PAGE) {
        Some(rest) if rest.is_empty() || rest.starts_with('\\') => format!("{}{rest}", network_page_title()),
        _ => p.to_string(),
    }
}

/// 路徑列輸入的「本機\裝置\…」換回裝置路徑
pub fn device_alias(text: &str) -> Option<String> {
    let t = text.trim().trim_matches('"');
    let i = t.find(is_sep)?;
    let (head, rest) = (&t[..i], t[i + 1..].trim_matches(is_sep));
    (!rest.is_empty() && is_drives_alias(head)).then(|| join(DRIVES_PAGE, &normalize_separators(rest)))
}

/// 「網路」頁清單上的項目：電腦記在 `\\` 底下（完整路徑是 `\\名稱`），其他裝置記在「::network」底下
pub fn is_network_listing_dir(dir: &str) -> bool {
    dir == "\\\\" || dir == NETWORK_PAGE
}

/// 路徑列裡代表「本機」頁的寫法（不分大小寫，結尾的反斜線不算）
pub fn is_drives_alias(text: &str) -> bool {
    let t = text.trim().trim_end_matches('\\');
    ["本機", "本机", "此電腦", "此电脑", "this pc", "pc", DRIVES_PAGE, "shell:mycomputerfolder", "::{20d04fe0-3aea-1069-a2d8-08002b30309d}"]
        .iter()
        .any(|a| t.eq_ignore_ascii_case(a))
}

/// 「本機」頁的名稱（简体中文版和檔案總管一樣叫「此电脑」）
pub fn drives_page_title() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::Simplified => "此电脑",
        _ => tr!("本機", "This PC", "PC"),
    }
}

/// 「網路」頁的名稱（和檔案總管一樣）
pub fn network_page_title() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::Simplified => "网络",
        _ => tr!("網路", "Network", "ネットワーク"),
    }
}

/// 分頁標題：資料夾名稱，根目錄則顯示整個根路徑。
pub fn tab_title(path: &str) -> String {
    if path.is_empty() {
        return tr!("新分頁", "New tab", "新しいタブ").to_string();
    }
    if path == DRIVES_PAGE {
        return drives_page_title().to_string();
    }
    if path == NETWORK_PAGE {
        return network_page_title().to_string();
    }
    if is_device_root(path) {
        return trim_end_sep(path)[DEVICE_PREFIX.len()..].to_string();
    }
    let name = file_name(path);
    if name.is_empty() {
        trim_end_sep(path).to_string() + if root_len(path) == 2 { "\\" } else { "" }
    } else {
        name.to_string()
    }
}

/// 超過傳統 MAX_PATH 時改用 `\\?\` 延伸格式，讓列舉與屬性查詢不受 260 字元限制。
pub fn to_long_path(p: &str) -> String {
    if p.len() < 240 || is_extended(p) {
        return p.to_string();
    }
    if let Some(rest) = p.strip_prefix("\\\\") {
        format!("\\\\?\\UNC\\{rest}")
    } else {
        format!("\\\\?\\{p}")
    }
}

/// 不分大小寫的副檔名（不含句點，小寫）。".gitignore" 的副檔名為 "gitignore"，與 .NET 相同。
pub fn extension_lower(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// 麵包屑：把路徑拆成（顯示名稱, 完整路徑）。
/// `C:\Users\a` → [("C:", "C:\"), ("Users", "C:\Users"), ("a", "C:\Users\a")]；
/// 網路路徑和檔案總管一樣從「網路」開始，接著是電腦（`nas`，點了列出它的共用資料夾）與共用資料夾（`share`）。
pub fn segments(path: &str) -> Vec<(String, String)> {
    let p = normalize_separators(path);
    let p = trim_end_sep(&p);
    if is_device_path(p) {
        let mut out = vec![(drives_page_title().to_string(), DRIVES_PAGE.to_string())];
        let mut current = DRIVES_PAGE.to_string();
        for part in p[DEVICE_PREFIX.len()..].split(is_sep).filter(|c| !c.is_empty()) {
            current = join(&current, part);
            out.push((part.to_string(), current.clone()));
        }
        return out;
    }
    let network = || (network_page_title().to_string(), NETWORK_PAGE.to_string());
    if p == NETWORK_PAGE {
        return vec![network()];
    }
    if let Some(server) = unc_server(p).filter(|_| !is_extended(p)) {
        return vec![network(), (server.to_string(), p.to_string())];
    }
    let rl = root_len(p);
    if rl == 0 {
        return if p.is_empty() { vec![] } else { vec![(p.to_string(), p.to_string())] };
    }
    let root = &p[..rl];
    let mut out = Vec::new();
    let mut current = if root.len() <= 3 && root.as_bytes().get(1) == Some(&b':') {
        let current = format!("{}\\", &root[..2]);
        out.push((root[..2].to_string(), current.clone()));
        current
    } else {
        let root = trim_end_sep(root);
        // \\server\share：電腦一段、共用資料夾一段
        match root[2..].find(is_sep) {
            Some(i) if root.starts_with("\\\\") && !is_extended(root) => {
                let server = &root[..2 + i];
                out.push(network());
                out.push((server[2..].to_string(), server.to_string()));
                out.push((root[2 + i + 1..].to_string(), root.to_string()));
            }
            _ => out.push((root.to_string(), root.to_string())),
        }
        root.to_string()
    };
    for part in p[rl..].split(is_sep).filter(|c| !c.is_empty()) {
        current = join(&current, part);
        out.push((part.to_string(), current.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn paths_follow_renames() {
        use super::{after_renames, path_key};
        let names = |pairs: &[(&str, &str)]| pairs.iter().map(|(from, to)| (path_key(from), to.to_string())).collect::<std::collections::HashMap<_, _>>();
        let one = names(&[(r"C:\案子\舊名", "新名")]);
        assert_eq!(after_renames(r"C:\案子\舊名", &one), Some(r"C:\案子\新名".into()));
        assert_eq!(after_renames(r"c:\案子\舊名\子資料夾", &one), Some(r"c:\案子\新名\子資料夾".into()));
        // 只是開頭一樣的不算
        assert_eq!(after_renames(r"C:\案子\舊名 2", &one), None);
        assert_eq!(after_renames(r"C:\案子\舊名 2\子資料夾", &one), None);
        assert_eq!(after_renames("C:\\案子\\舊名\\子\\", &one), Some(r"C:\案子\新名\子".into()));
        assert_eq!(after_renames(r"C:\案子", &one), None);
        // 互換名稱、上下層一起改
        let swap = names(&[(r"D:\A", "B"), (r"D:\B", "A"), (r"D:\A\x", "y")]);
        assert_eq!(after_renames(r"D:\A\x\檔案", &swap), Some(r"D:\B\y\檔案".into()));
        assert_eq!(after_renames(r"D:\B", &swap), Some(r"D:\A".into()));
        let share = names(&[(r"\\nas\共用\a", "b")]);
        assert_eq!(after_renames(r"\\nas\共用\a\1", &share), Some(r"\\nas\共用\b\1".into()));
    }

    #[test]
    fn command_line_paths() {
        use super::clean_arg;
        // "D:\" 照 Windows 的拆法變成 D:"
        assert_eq!(clean_arg(r#"D:""#), r"D:\");
        assert_eq!(clean_arg(r#"C:\Users\a\repo""#), r"C:\Users\a\repo\");
        assert_eq!(clean_arg(r"  C:\Users\a  "), r"C:\Users\a");
        assert_eq!(clean_arg(r"C:\Users\a\"), r"C:\Users\a\");
        assert_eq!(clean_arg(r#"""#), r#"""#);
    }

    #[test]
    fn relative_locations() {
        use super::relative_location as rel;
        assert_eq!(rel(r"C:\Users\pity0", r"C:\Users\pity0\下載\專案企劃"), r"下載\專案企劃");
        assert_eq!(rel(r"C:\Users\pity0\", r"c:\users\PITY0\下載"), "下載");
        // 就在起點裡：起點資料夾的名稱
        assert_eq!(rel(r"C:\Users\pity0", r"C:\Users\pity0"), "pity0");
        assert_eq!(rel(r"C:\", r"C:\"), r"C:\");
        assert_eq!(rel(r"C:\", r"C:\Windows\System32"), r"Windows\System32");
        assert_eq!(rel(r"\\nas\share", r"\\nas\share\相片\2024"), r"相片\2024");
        // 名稱只是開頭相同的另一個資料夾、起點之外：完整路徑
        assert_eq!(rel(r"C:\Data", r"C:\Database\x"), r"C:\Database\x");
        assert_eq!(rel(r"D:\a", r"C:\a\b"), r"C:\a\b");
    }

    use super::*;

    #[test]
    fn network_and_drive_roots() {
        assert!(is_unc("\\\\nas\\share\\下載"));
        assert!(is_unc("//nas/share"));
        assert!(is_unc("\\\\?\\UNC\\nas\\share\\x"));
        assert!(is_unc("\\\\?\\unc\\nas\\share"));
        assert!(!is_unc("\\\\?\\C:\\x"));
        assert!(!is_unc("\\\\.\\PhysicalDrive0"));
        assert!(!is_unc("C:\\Users"));
        assert!(!is_unc("\\"));
        assert!(!is_unc(""));
        assert_eq!(drive_root("C:\\Users\\a").as_deref(), Some("C:\\"));
        assert_eq!(drive_root("z:").as_deref(), Some("Z:\\"));
        assert_eq!(drive_root("\\\\?\\D:\\很長的路徑").as_deref(), Some("D:\\"));
        assert_eq!(drive_root("\\\\nas\\share"), None);
        assert_eq!(drive_root("\\\\?\\UNC\\nas\\share"), None);
        assert_eq!(drive_root("\\\\?\\Volume{1234}\\"), None);
        assert_eq!(drive_root("relative\\x"), None);
        assert_eq!(drive_name("c:", "Windows", DriveKind::Fixed).as_deref(), Some("Windows (C:)"));
        assert_eq!(drive_name("D:\\", "  ", DriveKind::Fixed).as_deref(), Some("本機磁碟 (D:)"));
        assert_eq!(drive_name("E:\\", "", DriveKind::Removable).as_deref(), Some("USB 磁碟機 (E:)"));
        assert_eq!(drive_name("\\\\nas\\share", "x", DriveKind::Network), None);
        assert!(is_drive_root("C:\\") && is_drive_root("c:"));
        assert!(!is_drive_root("C:\\a") && !is_drive_root("\\\\nas\\share"));
        assert_eq!(drive_root("下載"), None);
    }

    #[test]
    fn roots() {
        assert_eq!(root_len("C:\\a"), 3);
        assert_eq!(root_len("C:"), 2);
        assert_eq!(root_len("\\\\srv\\share\\x"), 11);
        assert_eq!(root_len("\\\\srv\\share"), 11);
        assert_eq!(root_len("relative\\x"), 0);
        assert!(is_root("C:\\"));
        assert!(is_root("C:"));
        assert!(is_root("\\\\srv\\share\\"));
        assert!(!is_root("C:\\Users"));
    }

    #[test]
    fn qualified() {
        assert!(is_fully_qualified("C:\\x"));
        assert!(is_fully_qualified("\\\\srv\\share\\x"));
        assert!(is_fully_qualified("\\\\srv\\share"));
        assert!(!is_fully_qualified("C:x"));
        assert!(!is_fully_qualified("\\x"));
        assert!(!is_fully_qualified("\\\\srv"));
        assert!(!is_fully_qualified("\\\\?\\C:\\x"));
    }

    #[test]
    fn parents() {
        assert_eq!(parent("C:\\Users\\pity0\\Desktop").as_deref(), Some("C:\\Users\\pity0"));
        assert_eq!(parent("C:\\Users\\").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\Users").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(parent("\\\\srv\\share\\a\\b").as_deref(), Some("\\\\srv\\share\\a"));
        assert_eq!(parent("\\\\srv\\share\\a").as_deref(), Some("\\\\srv\\share"));
        assert_eq!(parent("\\\\srv\\share"), None);
    }

    #[test]
    fn names_and_titles() {
        assert_eq!(file_name("C:\\Users\\pity0\\Desktop\\win11\\"), "win11");
        assert_eq!(file_name("C:\\"), "");
        assert_eq!(tab_title("C:\\"), "C:\\");
        assert_eq!(tab_title("D:"), "D:\\");
        assert_eq!(tab_title("C:\\Users\\pity0\\桌面"), "桌面");
        assert_eq!(tab_title(""), "新分頁");
        assert_eq!(tab_title(DRIVES_PAGE), "本機");
        assert!(["本機", " This PC ", "此电脑", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "shell:MyComputerFolder", DRIVES_PAGE].iter().all(|a| is_drives_alias(a)));
        assert!(!is_drives_alias("C:\\本機") && !is_drives_alias("本機板") && !is_drives_alias(""));
        assert_eq!(parent(DRIVES_PAGE), None);
        assert!(!is_fully_qualified(DRIVES_PAGE) && !is_drive_root(DRIVES_PAGE));
        assert_eq!(join("C:\\", "a"), "C:\\a");
        assert_eq!(join("C:\\a", "b"), "C:\\a\\b");
        assert_eq!(trim_end_sep("C:\\a\\\\"), "C:\\a");
        assert_eq!(trim_end_sep("C:\\"), "C:\\");
    }

    #[test]
    fn comparisons() {
        assert!(same_path("C:\\Data\\", "c:\\data"));
        assert!(same_path("C:/Data", "C:\\DATA"));
        assert!(!same_path("C:\\Data", "C:\\Data2"));
        assert!(is_same_or_descendant("C:\\Data", "C:\\data\\x\\y"));
        assert!(is_same_or_descendant("C:\\Data", "C:\\Data"));
        assert!(!is_same_or_descendant("C:\\Data", "C:\\Database"));
        assert!(is_same_or_descendant("C:\\", "C:\\Database"));
        assert!(eq_ignore_case("ÄBC", "äbc"));
    }

    #[test]
    fn name_validation() {
        assert!(valid_name("報告.txt"));
        assert!(!valid_name(""));
        assert!(!valid_name(" "));
        assert!(!valid_name(".."));
        assert!(!valid_name("a:b"));
        assert!(!valid_name("a."));
        assert!(!valid_name("a "));
        assert!(!valid_name("a\u{7}"));
        assert!(is_reserved_device_name("con"));
        assert!(is_reserved_device_name("NUL.txt"));
        assert!(!is_reserved_device_name("console"));
        assert!(components_valid("C:\\a\\b c\\d.txt"));
        assert!(!components_valid("C:\\a\\b.\\d"));
    }

    #[test]
    fn server_only_paths() {
        for p in ["\\\\nas", "\\\\nas\\", "//nas", "//nas/", "\\\\?\\UNC\\nas", "\\\\?\\unc\\nas\\"] {
            assert_eq!(unc_server(p), Some("nas"), "{p}");
        }
        assert_eq!(unc_server("\\\\192.168.1.10"), Some("192.168.1.10"));
        for p in ["\\\\nas\\share", "//nas/share/x", "\\\\?\\UNC\\nas\\share", "C:\\", "\\\\?\\C:\\", "\\\\.\\pipe", "\\\\", "\\\\?\\", "nas", ""] {
            assert_eq!(unc_server(p), None, "{p}");
        }
        assert_eq!(unc_share_root("\\\\nas\\share\\sub\\x").as_deref(), Some("\\\\nas\\share"));
        assert_eq!(unc_share_root("//nas/share").as_deref(), Some("\\\\nas\\share"));
        assert_eq!(unc_share_root("\\\\?\\UNC\\nas\\share\\a").as_deref(), Some("\\\\nas\\share"));
        assert_eq!(unc_share_root("\\\\nas"), None);
        assert_eq!(unc_share_root("C:\\x"), None);
        assert!(is_share_root("\\\\nas\\share"));
        assert!(is_share_root("\\\\NAS\\Share\\"));
        assert!(!is_share_root("\\\\nas\\share\\sub"));
        assert!(!is_share_root("\\\\nas"));
        assert_eq!(up_target("\\\\nas\\share").as_deref(), Some("\\\\nas"));
        assert_eq!(up_target("\\\\nas\\share\\a").as_deref(), Some("\\\\nas\\share"));
        assert_eq!(up_target("\\\\nas").as_deref(), Some(NETWORK_PAGE));
        assert_eq!(up_target(NETWORK_PAGE), None);
        assert_eq!(up_target("C:\\"), None);
        // 共用資料夾清單的分頁標題是電腦名稱；共用資料夾根目錄照舊是整個 \\nas\share
        assert_eq!(tab_title("\\\\nas"), "nas");
        assert_eq!(tab_title("\\\\nas\\share"), "\\\\nas\\share");
        // 共用資料夾清單那一層不接受拖放；共用資料夾本身可以
        assert!(!drop_target_ok("\\\\nas", &["C:\\a.txt".to_string()]));
        assert!(drop_target_ok("\\\\nas\\share", &["C:\\a.txt".to_string()]));
    }

    #[test]
    fn network_page() {
        for t in ["網路", "网络", "Network", "NETWORK", " network\\ ", "\"網路\"", "shell:NetworkPlacesFolder", "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", NETWORK_PAGE] {
            assert!(is_network_alias(t), "{t}");
        }
        assert!(!is_network_alias("networks") && !is_network_alias("C:\\network"));
        assert!(is_virtual_list(NETWORK_PAGE) && is_virtual_list("\\\\nas") && !is_virtual_list("\\\\nas\\share") && !is_virtual_list("C:\\"));
        assert!(is_network_device("::network\\Living Room TV") && !is_network_device(NETWORK_PAGE) && !is_network_device("\\\\nas"));
        assert_eq!(join("\\\\", "nas"), "\\\\nas");
        assert!(is_network_listing_dir("\\\\") && is_network_listing_dir(NETWORK_PAGE) && !is_network_listing_dir("\\\\nas"));
        assert_eq!(tab_title(NETWORK_PAGE), "網路");
        assert_eq!(tab_title("::network\\TV"), "TV");
        assert_eq!(friendly(NETWORK_PAGE), "網路");
        assert_eq!(friendly("::network\\TV"), "網路\\TV");
        assert_eq!(parent(NETWORK_PAGE), None);
        assert!(!is_fully_qualified(NETWORK_PAGE) && !is_drive_root(NETWORK_PAGE) && !is_unc(NETWORK_PAGE));
        assert!(!drop_target_ok(NETWORK_PAGE, &["C:\\a.txt".to_string()]));
    }

    #[test]
    fn breadcrumb_segments() {
        let v = segments("C:\\Users\\pity0\\桌面\\");
        assert_eq!(v.len(), 4);
        assert_eq!(v[0], ("C:".to_string(), "C:\\".to_string()));
        assert_eq!(v[1], ("Users".to_string(), "C:\\Users".to_string()));
        assert_eq!(v[3], ("桌面".to_string(), "C:\\Users\\pity0\\桌面".to_string()));
        assert_eq!(segments("D:\\"), vec![("D:".to_string(), "D:\\".to_string())]);
        // 網路路徑：電腦、共用資料夾、子資料夾各一段（點電腦那一段列出它的共用資料夾）
        let u = segments("\\\\nas\\share\\photos");
        let network = ("網路".to_string(), NETWORK_PAGE.to_string());
        assert_eq!(u[0], network);
        assert_eq!(u[1], ("nas".to_string(), "\\\\nas".to_string()));
        assert_eq!(u[2], ("share".to_string(), "\\\\nas\\share".to_string()));
        assert_eq!(u[3], ("photos".to_string(), "\\\\nas\\share\\photos".to_string()));
        assert_eq!(segments("\\\\nas"), vec![network.clone(), ("nas".to_string(), "\\\\nas".to_string())]);
        assert_eq!(segments(NETWORK_PAGE), vec![network]);
        assert!(segments("").is_empty());
    }

    #[test]
    fn long_paths_and_extensions() {
        let long = format!("C:\\{}", "a".repeat(260));
        assert!(to_long_path(&long).starts_with("\\\\?\\C:\\"));
        let unc = format!("\\\\srv\\share\\{}", "b".repeat(260));
        assert!(to_long_path(&unc).starts_with("\\\\?\\UNC\\srv\\share\\"));
        assert_eq!(to_long_path("C:\\short"), "C:\\short");
        assert_eq!(extension_lower("Photo.JPG"), "jpg");
        assert_eq!(extension_lower(".gitignore"), "gitignore");
        assert_eq!(extension_lower("noext"), "");
        assert_eq!(extension_lower("trail."), "");
    }

    #[test]
    fn what_can_be_dropped_on_the_recycle_bin() {
        let ok = |list: &[&str]| recyclable(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(ok(&["C:\\Work\\a.txt", "D:\\Photos"]));
        assert!(ok(&["\\\\nas\\share\\a.txt"]));
        for bad in ["C:\\", "C:", "\\\\nas\\share", "\\\\nas", "::network", "a.txt", "C:\\$RECYCLE.BIN\\S-1-5\\$R1.txt"] {
            assert!(!ok(&[bad]), "{bad}");
            // 混在裡面也不行：不會只刪掉一部分
            assert!(!ok(&["C:\\Work\\a.txt", bad]), "{bad}");
        }
        assert!(!ok(&[]));
    }

    #[test]
    fn drop_targets() {
        let src = vec!["C:\\Work\\a.txt".to_string(), "C:\\Work\\Photos".to_string()];
        assert!(drop_target_ok("D:\\Backup", &src));
        assert!(drop_target_ok("C:\\Work\\Other", &src));
        // 放回原本的資料夾：沒有意義
        assert!(!drop_target_ok("C:\\Work", &src));
        assert!(!drop_target_ok("c:\\work\\", &src));
        // 放進自己或自己的子資料夾
        assert!(!drop_target_ok("C:\\Work\\Photos", &src));
        assert!(!drop_target_ok("C:\\Work\\Photos\\2024", &src));
        // 只有部分項目在目標資料夾：仍然可以
        let mixed = vec!["C:\\Work\\a.txt".to_string(), "D:\\b.txt".to_string()];
        assert!(drop_target_ok("C:\\Work", &mixed));
        // 虛擬項目（沒有路徑）：交給 Windows 判斷
        assert!(drop_target_ok("C:\\Work", &[]));
    }

    #[test]
    fn right_drops_may_return_to_the_same_folder() {
        let src = vec!["C:\\Work\\a.zip".to_string()];
        assert!(right_drop_target_ok("C:\\Work", &src));
        assert!(right_drop_target_ok("c:\\work\\", &src));
        assert!(right_drop_target_ok("D:\\Backup", &src));
        assert!(all_in_folder("C:\\Work", &src));
        assert!(!all_in_folder("D:\\Backup", &src));
        assert!(!all_in_folder("C:\\Work", &[]));
        // 放進自己或子資料夾、共用資料夾清單仍然不行
        let dir = vec!["C:\\Work\\Photos".to_string()];
        assert!(!right_drop_target_ok("C:\\Work\\Photos", &dir));
        assert!(!right_drop_target_ok("C:\\Work\\Photos\\2024", &dir));
        assert!(!right_drop_target_ok("\\\\nas", &["\\\\nas\\share".to_string()]));
    }

    #[test]
    fn reparse_tags() {
        // 連結：junction／掛載點、符號連結、WSL 符號連結
        assert!(reparse_is_link(0xA000_0003));
        assert!(reparse_is_link(0xA000_000C));
        assert!(reparse_is_link(0xA000_001D));
        // 不是連結：OneDrive 雲端檔案（含各種子類型）、OneDrive 舊標籤、重複資料刪除、App 執行別名、投影檔案系統
        for tag in [0x9000_001A, 0x9000_101A, 0x9000_F01A, 0x8000_0021, 0x8000_0013, 0x8000_001B, 0x9000_001C] {
            assert!(!reparse_is_link(tag), "{tag:#x}");
        }
    }

    #[test]
    fn same_set_of_paths() {
        use super::same_path_set;
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(same_path_set(&v(&["C:\\a", "C:\\B\\"]), &v(&["c:/b", "C:\\A"])));
        assert!(!same_path_set(&v(&["C:\\a"]), &v(&["C:\\a", "C:\\b"])));
        assert!(!same_path_set(&v(&["C:\\a", "C:\\c"]), &v(&["C:\\a", "C:\\b"])));
    }

    #[test]
    fn renaming_in_place() {
        use super::renamed;
        assert_eq!(renamed(" b ", "a.docx", true).as_deref(), Some("b.docx"));
        assert_eq!(renamed("b.txt", "a.docx", false).as_deref(), Some("b.txt"));
        // 清空名稱：不能只剩副檔名
        assert_eq!(renamed("", "a.docx", true), None);
        assert_eq!(renamed("  ", "a.docx", true), None);
        // 開頭是句點的名稱整個是主檔名
        assert_eq!(renamed("x", ".gitignore", true).as_deref(), Some("x"));
    }

    #[test]
    fn relative_address_input() {
        let base = "C:\\Users\\pity0\\Desktop";
        assert_eq!(resolve_relative(base, "..").as_deref(), Some("C:\\Users\\pity0\\Desktop\\.."));
        assert_eq!(resolve_relative(base, "win11-rust\\src").as_deref(), Some("C:\\Users\\pity0\\Desktop\\win11-rust\\src"));
        assert_eq!(resolve_relative(base, "\\Windows").as_deref(), Some("C:\\Windows"));
        assert_eq!(resolve_relative("C:\\", "\\Windows").as_deref(), Some("C:\\Windows"));
        assert_eq!(resolve_relative("C:\\", "Users").as_deref(), Some("C:\\Users"));
        assert_eq!(resolve_relative("\\\\nas\\share\\a", "\\b").as_deref(), Some("\\\\nas\\share\\b"));
        assert_eq!(resolve_relative("\\\\nas\\share\\a", "b").as_deref(), Some("\\\\nas\\share\\a\\b"));
        // 已經是完整路徑：不動
        assert_eq!(resolve_relative(base, "D:\\x"), None);
        assert_eq!(resolve_relative(base, "D:"), None);
        assert_eq!(resolve_relative(base, "\\\\nas\\share"), None);
        assert_eq!(resolve_relative(base, "\\\\nas"), None);
        assert_eq!(resolve_relative(base, "\\\\?\\C:\\x"), None);
        // 沒有目前資料夾（新分頁還沒讀完）
        assert_eq!(resolve_relative("", "abc"), None);
    }

    #[test]
    fn storage_volumes_are_not_phones() {
        // 手機（MTP）與相機
        assert!(may_be_phone_interface(r"\\?\usb#vid_18d1&pid_4ee1#0123#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
        assert!(may_be_phone_interface(r"\\?\usb#vid_05ac&pid_12a8&mi_00#6&1&0&0000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
        // 隨身碟、記憶卡的磁碟區
        assert!(!may_be_phone_interface(r"\\?\SWD#WPDBUSENUM#_??_USBSTOR#Disk&Ven_A&Prod_B#1&0#{53f56307-b6bf-11d0-94f2-00a0c91efb8b}#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
        assert!(!may_be_phone_interface(r"\\?\swd#wpdbusenum#{8c1a}#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
    }

    #[test]
    fn device_paths_behave_like_folders() {
        let dcim = "::this-pc\\Pixel 7\\Internal\\DCIM";
        assert!(is_device_path(dcim) && !is_device_root(dcim));
        assert!(is_device_root("::this-pc\\Pixel 7") && !is_device_path(DRIVES_PAGE));
        assert!(!is_fully_qualified(dcim) && !is_drive_root("::this-pc\\Pixel 7"));
        assert_eq!(parent(dcim).as_deref(), Some("::this-pc\\Pixel 7\\Internal"));
        assert_eq!(parent("::this-pc\\Pixel 7\\Internal").as_deref(), Some("::this-pc\\Pixel 7"));
        assert_eq!(parent("::this-pc\\Pixel 7"), None);
        assert!(is_root("::this-pc\\Pixel 7"));
        assert_eq!(file_name(dcim), "DCIM");
        assert_eq!(tab_title("::this-pc\\Pixel 7"), "Pixel 7");
        assert_eq!(join("::this-pc\\Pixel 7", "Internal"), "::this-pc\\Pixel 7\\Internal");
        let labels: Vec<String> = segments(dcim).into_iter().map(|s| s.0).collect();
        assert_eq!(labels, ["本機", "Pixel 7", "Internal", "DCIM"]);
        assert_eq!(segments(dcim)[0].1, DRIVES_PAGE);
        assert_eq!(friendly(dcim), "本機\\Pixel 7\\Internal\\DCIM");
        assert_eq!(friendly("C:\\a"), "C:\\a");
        assert_eq!(device_alias("本機\\Pixel 7\\Internal\\DCIM").as_deref(), Some(dcim));
        assert_eq!(device_alias("This PC/Pixel 7").as_deref(), Some("::this-pc\\Pixel 7"));
        assert_eq!(device_alias("C:\\Users"), None);
        assert_eq!(device_alias("本機"), None);
    }

    #[test]
    fn names_inside_devices_are_unique() {
        let mut seen = std::collections::HashSet::new();
        assert_eq!(unique_name("a.jpg", &mut seen), "a.jpg");
        assert_eq!(unique_name("a.jpg", &mut seen), "a (2).jpg");
        assert_eq!(unique_name("a.jpg", &mut seen), "a (3).jpg");
        assert_eq!(unique_name("x/y", &mut seen), "x_y");
        assert_eq!(normalize_device(r"::this-pc\Phone\DCIM\..\Music\"), r"::this-pc\Phone\Music");
        assert_eq!(normalize_device("::this-pc\\Phone/./x"), r"::this-pc\Phone\x");
        assert_eq!(normalize_device(r"::this-pc\Phone\.."), DRIVES_PAGE);
        assert_eq!(unique_name(".nomedia", &mut seen), ".nomedia");
        assert_eq!(unique_name(".nomedia", &mut seen), ".nomedia (2)");
    }
}
