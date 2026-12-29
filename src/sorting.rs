//! 清單排序：資料夾和檔案分開排，名稱照檔案總管的順序（file2 < file10）。
//!
//! 名稱比較用 [`NameKey`]：Windows 上啟動時設成系統的地區排序（`win::collate`，簡中依拼音、繁中依筆畫、
//! 重音字母和原字母排在一起，和檔案總管相同）。沒有設定時（其他平台、單元測試）退回 [`natural_cmp`]。
//!
//! 和檔案總管相同：遞增時資料夾在前面，遞減時資料夾在後面（例如依修改日期遞減，最新的檔案排在最上面）。
//! 「資料夾一律排在最前面」（`folders_on_top`，在排序選單）開著時，不論方向資料夾都在前面。

use crate::entry::Entry;
use std::cell::OnceCell;
use std::cmp::Ordering;
use std::sync::OnceLock;

/// 名稱的排序鍵：位元組直接比大小就是要的順序
pub type NameKey = fn(&str) -> Vec<u8>;

static NAME_KEY: OnceLock<NameKey> = OnceLock::new();

/// 指定名稱的排序鍵（程式啟動時、還沒排任何清單之前呼叫一次）
pub fn set_name_key(key: NameKey) {
    let _ = NAME_KEY.set(key);
}

fn name_key() -> Option<NameKey> {
    NAME_KEY.get().copied()
}

/// 兩段文字照名稱的順序比較；鍵用到才算，算過記在 `ka`、`kb`
fn cmp_text(key: Option<NameKey>, a: &str, ka: &OnceCell<Vec<u8>>, b: &str, kb: &OnceCell<Vec<u8>>) -> Ordering {
    match key {
        // 鍵相同（只差大小寫）時逐字比較，順序固定
        Some(f) => ka.get_or_init(|| f(a)).cmp(kb.get_or_init(|| f(b))).then_with(|| a.cmp(b)),
        None => natural_cmp(a, b),
    }
}

/// 名稱比較（少量比較時用；整批排序用 [`sort_by_name`]）
pub fn name_cmp(a: &str, b: &str) -> Ordering {
    cmp_text(name_key(), a, &OnceCell::new(), b, &OnceCell::new())
}

/// 依名稱排序任意清單（側欄的子資料夾、網路上的電腦…），每個名稱的鍵只算一次
pub fn sort_by_name<T>(items: &mut [T], name: impl Fn(&T) -> &str) {
    sort_by_name_with(name_key(), items, name)
}

fn sort_by_name_with<T>(key: Option<NameKey>, items: &mut [T], name: impl Fn(&T) -> &str) {
    let order = {
        let cached: Vec<(&str, OnceCell<Vec<u8>>)> = items.iter().map(|i| (name(i), OnceCell::new())).collect();
        sorted_order(cached.len(), |i, j| cmp_text(key, cached[i].0, &cached[i].1, cached[j].0, &cached[j].1))
    };
    apply_order(items, &order);
}

/// 排好後的索引順序（穩定排序）
fn sorted_order(n: usize, mut compare: impl FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| compare(i, j));
    order
}

/// 照 `order`（新位置 → 原索引）原地重排
fn apply_order<T>(items: &mut [T], order: &[usize]) {
    let mut to = vec![0usize; order.len()];
    for (new, &old) in order.iter().enumerate() {
        to[old] = new;
    }
    for i in 0..items.len() {
        while to[i] != i {
            let j = to[i];
            items.swap(i, j);
            to.swap(i, j);
        }
    }
}

pub const COL_NAME: usize = 0;
pub const COL_SIZE: usize = 1;
pub const COL_TYPE: usize = 2;
pub const COL_MODIFIED: usize = 3;
pub const COL_LOCATION: usize = 4;
/// 搜尋結果的相關性（不是清單的欄位；分數見 `searchquery::Scorer`，和項目分開存在分頁裡）
pub const COL_RELEVANCE: usize = 5;
/// 圖片、影片的屬性欄（見 media.rs）：拍攝日期、尺寸、長度。沒有資料的項目不論方向都排在最後面（同檔案總管）
pub const COL_TAKEN: usize = 6;
pub const COL_DIMENSIONS: usize = 7;
pub const COL_DURATION: usize = 8;
/// 使用者寫的備註（見 notes.rs）。沒有備註的項目不論方向都排在最後面
pub const COL_NOTE: usize = 9;
/// 狀態（進行中 → 等待中 → 未開始 → 完成）和到期日（最近的在前），見 status.rs。沒有的一律排最後
pub const COL_STATUS: usize = 10;
pub const COL_DUE: usize = 11;

/// 這一欄是圖片、影片的屬性欄
pub fn is_media_col(column: usize) -> bool {
    matches!(column, COL_TAKEN | COL_DIMENSIONS | COL_DURATION)
}

/// 屬性欄排序用的值（沒有資料時是 None）
fn media_key(e: &Entry, column: usize) -> Option<(u64, u64)> {
    let m = e.media.as_deref()?;
    match column {
        COL_TAKEN => m.taken().map(|t| (t, 0)),
        COL_DIMENSIONS => m.pixels().map(|(p, w)| (p, w as u64)),
        COL_DURATION => m.duration().map(|d| (d, 0)),
        _ => None,
    }
}

/// 狀態欄、到期欄排序用的值（沒有時是 None）
fn status_key(e: &Entry, column: usize) -> Option<i64> {
    let mark = e.status?;
    match column {
        COL_STATUS => Some(mark.state() as i64),
        _ => mark.due().map(|d| d.days()),
    }
}

fn lower(c: char) -> char {
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// 不分大小寫的自然排序；完全相同時再以逐字比較決定，確保結果穩定。
///
/// 不配置記憶體：排序一萬個項目要比較十幾萬次，舊版每次比較都把兩個名稱轉成字元陣列、
/// 數字段再各建一個字串，十萬個項目要半秒以上。這裡直接在 UTF-8 位元組上比較，
/// ASCII 走快速路徑，其他字元才解碼；結果與舊版完全相同（見測試）。
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < ab.len() && j < bb.len() {
        let (x, y) = (ab[i], bb[j]);
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let si = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let ta = trim_leading_zeros(&ab[si..i]);
            let tb = trim_leading_zeros(&bb[sj..j]);
            let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
            if ord != Ordering::Equal {
                return ord;
            }
            continue;
        }
        if x < 0x80 && y < 0x80 {
            let ord = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
            continue;
        }
        // 非 ASCII：解出完整字元再比較（i、j 一定落在字元邊界）
        let (Some(cx), Some(cy)) = (a[i..].chars().next(), b[j..].chars().next()) else { break };
        let ord = lower(cx).cmp(&lower(cy));
        if ord != Ordering::Equal {
            return ord;
        }
        i += cx.len_utf8();
        j += cy.len_utf8();
    }
    a[i..].chars().count().cmp(&b[j..].chars().count()).then_with(|| a.cmp(b))
}

fn trim_leading_zeros(digits: &[u8]) -> &[u8] {
    let n = digits.iter().take_while(|d| **d == b'0').count();
    &digits[n..]
}

/// 不分大小寫比較（與比較兩者的小寫字串相同），ASCII 不必解碼、不配置記憶體。
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a.bytes().map(|c| c.to_ascii_lowercase()).cmp(b.bytes().map(|c| c.to_ascii_lowercase()));
    }
    a.chars().flat_map(char::to_lowercase).cmp(b.chars().flat_map(char::to_lowercase))
}

/// 類型欄比較用的副檔名（不含句點、不轉小寫，不配置記憶體）；資料夾與沒有副檔名時為空字串。
/// 與 Entry::extension 取同一段文字。
fn raw_extension(e: &Entry) -> &str {
    if e.is_dir {
        return "";
    }
    match e.name.rfind('.') {
        Some(i) if i + 1 < e.name.len() => &e.name[i + 1..],
        _ => "",
    }
}

/// 排序中的一個項目：名稱（和所在位置或備註欄）的排序鍵用到才算、只算一次
struct Item<'a> {
    e: &'a Entry,
    /// 搜尋相關性分數（只有 [`COL_RELEVANCE`] 用）
    score: u32,
    name: OnceCell<Vec<u8>>,
    /// 目前排序欄位的第二段文字（所在位置、備註）的鍵
    extra: OnceCell<Vec<u8>>,
    /// 資料夾和檔案混在一起排（專案頁）
    mixed: bool,
}

impl<'a> Item<'a> {
    fn new(e: &'a Entry, score: u32) -> Self {
        Item { e, score, name: OnceCell::new(), extra: OnceCell::new(), mixed: false }
    }

    fn cmp_name(&self, other: &Item, key: Option<NameKey>) -> Ordering {
        cmp_text(key, &self.e.name, &self.name, &other.e.name, &other.name)
    }
}

fn compare_items(a: &Item, b: &Item, column: usize, descending: bool, folders_on_top: bool, key: Option<NameKey>) -> Ordering {
    let (x, y) = (a.e, b.e);
    if x.is_dir != y.is_dir && !a.mixed {
        let folders_first = if x.is_dir { Ordering::Less } else { Ordering::Greater };
        return if descending && !folders_on_top { folders_first.reverse() } else { folders_first };
    }
    if column == COL_NOTE {
        match (&x.note, &y.note) {
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => return a.cmp_name(b, key),
            _ => {}
        }
    }
    // 沒設狀態（或沒有到期日）的不論方向都排在最後面，依名稱
    if matches!(column, COL_STATUS | COL_DUE) {
        match (status_key(x, column), status_key(y, column)) {
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => return a.cmp_name(b, key),
            _ => {}
        }
    }
    if is_media_col(column) {
        match (media_key(x, column), media_key(y, column)) {
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            // 都沒有資料：依名稱遞增（不跟著方向）
            (None, None) => return a.cmp_name(b, key),
            _ => {}
        }
    }
    let primary = match column {
        COL_SIZE => x.size().cmp(&y.size()),
        COL_TAKEN | COL_DIMENSIONS | COL_DURATION => media_key(x, column).cmp(&media_key(y, column)),
        // 不分大小寫比較副檔名，不為每次比較建立小寫字串
        COL_TYPE => cmp_ignore_case(raw_extension(x), raw_extension(y)),
        COL_MODIFIED => x.modified.cmp(&y.modified),
        COL_LOCATION => cmp_text(key, &x.dir, &a.extra, &y.dir, &b.extra),
        COL_NOTE => cmp_text(key, x.note.as_deref().unwrap_or(""), &a.extra, y.note.as_deref().unwrap_or(""), &b.extra),
        COL_STATUS | COL_DUE => status_key(x, column).cmp(&status_key(y, column)),
        _ => Ordering::Equal,
    };
    let ord = primary.then_with(|| a.cmp_name(b, key));
    if descending {
        ord.reverse()
    } else {
        ord
    }
}

fn compare_scored_items(a: &Item, b: &Item, column: usize, descending: bool, folders_on_top: bool, key: Option<NameKey>) -> Ordering {
    if column != COL_RELEVANCE {
        return compare_items(a, b, column, descending, folders_on_top, key);
    }
    let (x, y) = (a.e, b.e);
    if folders_on_top && x.is_dir != y.is_dir {
        return if x.is_dir { Ordering::Less } else { Ordering::Greater };
    }
    a.score
        .cmp(&b.score)
        .then_with(|| y.modified.cmp(&x.modified))
        .then_with(|| a.cmp_name(b, key))
        .then_with(|| cmp_text(key, &x.dir, &a.extra, &y.dir, &b.extra))
}

pub fn compare(a: &Entry, b: &Entry, column: usize, descending: bool, folders_on_top: bool) -> Ordering {
    compare_items(&Item::new(a, 0), &Item::new(b, 0), column, descending, folders_on_top, name_key())
}

/// 欄位在 `folder-views.json` 裡的名稱（相關性只用在搜尋結果，不記）
const COLUMN_KEYS: [(usize, &str); 11] = [
    (COL_NAME, "Name"),
    (COL_SIZE, "Size"),
    (COL_TYPE, "Type"),
    (COL_MODIFIED, "Modified"),
    (COL_LOCATION, "Location"),
    (COL_TAKEN, "Taken"),
    (COL_DIMENSIONS, "Dimensions"),
    (COL_DURATION, "Duration"),
    (COL_NOTE, "Note"),
    (COL_STATUS, "Status"),
    (COL_DUE, "Due"),
];

pub fn column_key(column: usize) -> Option<&'static str> {
    COLUMN_KEYS.iter().find(|(c, _)| *c == column).map(|(_, k)| *k)
}

pub fn column_from_key(key: &str) -> Option<usize> {
    COLUMN_KEYS.iter().find(|(_, k)| k.eq_ignore_ascii_case(key)).map(|(c, _)| *c)
}

/// 從選單選一個排序欄位時先用的方向：修改日期、大小從新的、大的開始（遞減），名稱、類型、所在位置遞增；
/// 拍攝日期、尺寸、長度也從新的、大的、長的開始
pub fn default_desc(column: usize) -> bool {
    matches!(column, COL_SIZE | COL_MODIFIED) || is_media_col(column)
}

pub fn sort_entries(entries: &mut [Entry], column: usize, descending: bool, folders_on_top: bool) {
    sort_entries_with(name_key(), entries, column, descending, folders_on_top);
}

fn sort_entries_with(key: Option<NameKey>, entries: &mut [Entry], column: usize, descending: bool, folders_on_top: bool) {
    let order = {
        let items: Vec<Item> = entries.iter().map(|e| Item::new(e, 0)).collect();
        sorted_order(items.len(), |i, j| compare_items(&items[i], &items[j], column, descending, folders_on_top, key))
    };
    apply_order(entries, &order);
}

/// 帶相關性分數比較（搜尋結果）。相關性：分數小的在前（等級、路徑深度），同分時新的在前，再比名稱；
/// 不分資料夾與檔案（同檔案總管），「資料夾一律排在最前面」開著時才把資料夾放前面。其他欄位同 [`compare`]。
pub fn compare_scored(a: (&Entry, u32), b: (&Entry, u32), column: usize, descending: bool, folders_on_top: bool) -> Ordering {
    compare_scored_items(&Item::new(a.0, a.1), &Item::new(b.0, b.1), column, descending, folders_on_top, name_key())
}

/// 排序項目與和它對齊的分數（搜尋結果）。`scores` 和 `entries` 不一樣長時（沒有分數）只排項目。
pub fn sort_scored(entries: &mut [Entry], scores: &mut Vec<u32>, column: usize, descending: bool, folders_on_top: bool) {
    sort_scored_with(name_key(), entries, scores, column, descending, folders_on_top);
}

fn sort_scored_with(key: Option<NameKey>, entries: &mut [Entry], scores: &mut Vec<u32>, column: usize, descending: bool, folders_on_top: bool) {
    if scores.len() != entries.len() {
        scores.clear();
        sort_entries_with(key, entries, if column == COL_RELEVANCE { COL_NAME } else { column }, descending, folders_on_top);
        return;
    }
    let order = {
        let items: Vec<Item> = entries.iter().zip(scores.iter()).map(|(e, &s)| Item::new(e, s)).collect();
        sorted_order(items.len(), |i, j| compare_scored_items(&items[i], &items[j], column, descending, folders_on_top, key))
    };
    apply_order(entries, &order);
    apply_order(scores, &order);
}

/// 專案頁的排序：資料夾和檔案混在一起。`column` 是 [`COL_RELEVANCE`] 時依 `ranks`（小的在前，同分依名稱、
/// 位置），其他欄位和清單一樣、只是不分資料夾。`ranks` 和 `entries` 一一對齊，一起重排
pub fn sort_mixed(entries: &mut [Entry], ranks: &mut [u32], column: usize, descending: bool) {
    sort_mixed_with(name_key(), entries, ranks, column, descending);
}

fn sort_mixed_with(key: Option<NameKey>, entries: &mut [Entry], ranks: &mut [u32], column: usize, descending: bool) {
    debug_assert_eq!(entries.len(), ranks.len());
    let order = {
        let items: Vec<Item> = entries.iter().zip(ranks.iter()).map(|(e, &s)| Item { mixed: true, ..Item::new(e, s) }).collect();
        sorted_order(items.len(), |i, j| {
            let (a, b) = (&items[i], &items[j]);
            if column == COL_RELEVANCE {
                a.score.cmp(&b.score).then_with(|| a.cmp_name(b, key)).then_with(|| cmp_text(key, &a.e.dir, &a.extra, &b.e.dir, &b.extra))
            } else {
                compare_items(a, b, column, descending, false, key)
            }
        })
    };
    apply_order(entries, &order);
    apply_order(ranks, &order);
}

/// 把一批新的搜尋結果併進已經排好的結果（同一個順序），不必整個重排：先排好這一批，再用二分搜尋找
/// 每一個要插在哪裡（原本的項目只有比到的那幾個需要算排序鍵）。
pub fn merge_scored(entries: &mut Vec<Entry>, scores: &mut Vec<u32>, batch: Vec<Entry>, batch_scores: Vec<u32>, column: usize, descending: bool, folders_on_top: bool) {
    merge_scored_with(name_key(), entries, scores, batch, batch_scores, column, descending, folders_on_top);
}

#[allow(clippy::too_many_arguments)]
fn merge_scored_with(key: Option<NameKey>, entries: &mut Vec<Entry>, scores: &mut Vec<u32>, mut batch: Vec<Entry>, mut batch_scores: Vec<u32>, column: usize, descending: bool, folders_on_top: bool) {
    if batch.is_empty() {
        return;
    }
    if scores.len() != entries.len() || batch_scores.len() != batch.len() {
        entries.extend(batch);
        scores.clear();
        sort_scored_with(key, entries, scores, column, descending, folders_on_top);
        return;
    }
    sort_scored_with(key, &mut batch, &mut batch_scores, column, descending, folders_on_top);
    // 每個新項目插在第幾個原本的項目前面（新的已經排好，位置只會往後）
    let at: Vec<usize> = {
        let old: Vec<Item> = entries.iter().zip(scores.iter()).map(|(e, &s)| Item::new(e, s)).collect();
        let mut from = 0;
        batch
            .iter()
            .zip(&batch_scores)
            .map(|(e, &s)| {
                let new = Item::new(e, s);
                // 同分時原本的在前：已經看到的項目不會被新的擠下去
                from += old[from..].partition_point(|o| compare_scored_items(o, &new, column, descending, folders_on_top, key) != Ordering::Greater);
                from
            })
            .collect()
    };
    let old: Vec<(Entry, u32)> = entries.drain(..).zip(scores.drain(..)).collect();
    entries.reserve(old.len() + batch.len());
    scores.reserve(old.len() + batch.len());
    let mut old = old.into_iter();
    let mut taken = 0;
    for ((e, s), pos) in batch.into_iter().zip(batch_scores).zip(at) {
        for (e, s) in old.by_ref().take(pos - taken) {
            entries.push(e);
            scores.push(s);
        }
        taken = pos;
        entries.push(e);
        scores.push(s);
    }
    for (e, s) in old {
        entries.push(e);
        scores.push(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_page_mixes_folders_and_files() {
        let mut entries = vec![sample("b資料夾", true, 0, 1), sample("a.txt", false, 5, 2), sample("c.txt", false, 1, 3)];
        let mut ranks = vec![2, 3, 1];
        sort_mixed_with(None, &mut entries, &mut ranks, COL_RELEVANCE, false);
        let names = |e: &[Entry]| e.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&entries), ["c.txt", "b資料夾", "a.txt"]);
        assert_eq!(ranks, [1, 2, 3]);
        sort_mixed_with(None, &mut entries, &mut ranks, COL_NAME, false);
        assert_eq!(names(&entries), ["a.txt", "b資料夾", "c.txt"]);
        sort_mixed_with(None, &mut entries, &mut ranks, COL_MODIFIED, true);
        assert_eq!(names(&entries), ["c.txt", "a.txt", "b資料夾"]);
    }

    #[test]
    fn media_columns_put_missing_values_last() {
        use crate::media::Media;
        use std::sync::Arc;
        let with = |name: &str, taken: u64, w: u32, h: u32, dur: u64| {
            let mut e = sample(name, false, 1, 0);
            e.media = Some(Arc::new(Media { taken, duration: dur, width: w, height: h }));
            e
        };
        let mut entries = vec![
            sample("unread.jpg", false, 1, 0),
            with("b.jpg", 300, 100, 100, 0),
            with("a.jpg", 100, 4000, 3000, 50),
            with("none.png", 0, 0, 0, 0),
            sample("dir", true, 0, 0),
            with("c.mp4", 200, 1920, 1080, 90),
        ];
        let names = |v: &[Entry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        sort_entries(&mut entries, COL_TAKEN, true, true);
        assert_eq!(names(&entries), ["dir", "b.jpg", "c.mp4", "a.jpg", "none.png", "unread.jpg"]);
        sort_entries(&mut entries, COL_TAKEN, false, true);
        assert_eq!(names(&entries), ["dir", "a.jpg", "c.mp4", "b.jpg", "none.png", "unread.jpg"]);
        sort_entries(&mut entries, COL_DIMENSIONS, true, true);
        assert_eq!(names(&entries)[..4], ["dir", "a.jpg", "c.mp4", "b.jpg"]);
        sort_entries(&mut entries, COL_DURATION, false, true);
        assert_eq!(names(&entries)[..3], ["dir", "a.jpg", "c.mp4"]);
        assert!(default_desc(COL_TAKEN) && is_media_col(COL_DURATION) && !is_media_col(COL_RELEVANCE));
    }

    #[test]
    fn relevance_then_newer_then_name() {
        let mut entries = vec![sample("c.txt", false, 1, 300), sample("b.txt", false, 1, 100), sample("dir", true, 0, 500), sample("a.txt", false, 1, 100)];
        let mut scores = vec![5, 1, 9, 1];
        sort_scored(&mut entries, &mut scores, COL_RELEVANCE, false, false);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a.txt", "b.txt", "c.txt", "dir"]);
        assert_eq!(scores, [1, 1, 5, 9]);
        // 資料夾一律排在最前面
        sort_scored(&mut entries, &mut scores, COL_RELEVANCE, false, true);
        assert_eq!(entries[0].name, "dir");
        assert_eq!(scores[0], 9);
        // 換成名稱：分數跟著項目走
        sort_scored(&mut entries, &mut scores, COL_NAME, false, false);
        let pairs: Vec<(&str, u32)> = entries.iter().map(|e| e.name.as_str()).zip(scores.iter().copied()).collect();
        assert_eq!(pairs, [("dir", 9), ("a.txt", 1), ("b.txt", 1), ("c.txt", 5)]);
    }

    #[test]
    fn merging_batches_keeps_the_order() {
        let mut entries = Vec::new();
        let mut scores = Vec::new();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for batch in 0..20 {
            let n = (next() % 40) as usize;
            let items: Vec<Entry> = (0..n).map(|i| sample(&format!("f{batch}_{i}.txt"), next() % 5 == 0, next() % 1000, next() % 50)).collect();
            let s: Vec<u32> = (0..n).map(|_| (next() % 4) as u32).collect();
            merge_scored(&mut entries, &mut scores, items, s, COL_RELEVANCE, false, false);
            assert_eq!(entries.len(), scores.len());
            for i in 1..entries.len() {
                assert_ne!(compare_scored((&entries[i - 1], scores[i - 1]), (&entries[i], scores[i]), COL_RELEVANCE, false, false), Ordering::Greater);
            }
        }
        // 依大小合併也一樣
        let mut by_size = entries.clone();
        let mut size_scores = scores.clone();
        sort_scored(&mut by_size, &mut size_scores, COL_SIZE, true, false);
        merge_scored(&mut by_size, &mut size_scores, vec![sample("new.bin", false, 999_999, 0)], vec![0], COL_SIZE, true, false);
        // 遞減時資料夾在後面，最大的檔案在最前面
        assert_eq!(by_size[0].name, "new.bin");
        assert_eq!(size_scores[0], 0);
    }

    #[test]
    fn default_directions() {
        assert!(!default_desc(COL_NAME));
        assert!(default_desc(COL_SIZE));
        assert!(!default_desc(COL_TYPE));
        assert!(default_desc(COL_MODIFIED));
        assert!(!default_desc(COL_LOCATION));
    }
    use crate::entry::sample;

    #[test]
    fn natural() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("File2", "file2"), Ordering::Less); // tie-break ordinal
        assert_eq!(natural_cmp("a", "B"), Ordering::Less);
        assert_ne!(natural_cmp("img007", "img7"), Ordering::Equal); // 數值相同時仍有穩定順序
        assert_eq!(natural_cmp("abc", "abcd"), Ordering::Less);
        assert_eq!(natural_cmp("報告2", "報告10"), Ordering::Less);
        assert_eq!(natural_cmp("x", "x"), Ordering::Equal);
    }

    /// 舊版（會配置記憶體）的實作，用來確認新版的順序完全相同。
    fn reference(a: &str, b: &str) -> Ordering {
        let ac: Vec<char> = a.chars().collect();
        let bc: Vec<char> = b.chars().collect();
        let (mut i, mut j) = (0, 0);
        while i < ac.len() && j < bc.len() {
            let (x, y) = (ac[i], bc[j]);
            if x.is_ascii_digit() && y.is_ascii_digit() {
                let si = i;
                while i < ac.len() && ac[i].is_ascii_digit() {
                    i += 1;
                }
                let sj = j;
                while j < bc.len() && bc[j].is_ascii_digit() {
                    j += 1;
                }
                let na: String = ac[si..i].iter().collect();
                let nb: String = bc[sj..j].iter().collect();
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
                continue;
            }
            let ord = lower(x).cmp(&lower(y));
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
        (ac.len() - i).cmp(&(bc.len() - j)).then_with(|| a.cmp(b))
    }

    #[test]
    fn same_order_as_reference() {
        let alphabet = ['a', 'A', 'z', 'Z', '0', '1', '9', '.', ' ', '_', '-', 'ß', 'İ', 'ı', 'K', 'k', 'É', 'é', '中', '文', '😀', 'Σ', 'ς'];
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let words: Vec<String> = (0..600)
            .map(|_| {
                let n = (next() % 9) as usize;
                (0..n).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect()
            })
            .collect();
        for a in &words {
            for b in &words {
                assert_eq!(natural_cmp(a, b), reference(a, b), "{a:?} vs {b:?}");
            }
        }
    }

    /// 測試用的排序鍵：模擬系統的拼音排序（阿 a、波 b、中 z），英文不分大小寫
    fn pinyin(s: &str) -> Vec<u8> {
        s.chars()
            .flat_map(|c| match c {
                '阿' => "a1".to_string(),
                '波' => "b1".to_string(),
                '中' => "z1".to_string(),
                c => c.to_lowercase().collect(),
            }
            .into_bytes())
            .collect()
    }

    #[test]
    fn names_follow_the_system_key_when_set() {
        let key = Some(pinyin as NameKey);
        // 逐字碼位是「中 < 阿」，系統排序是「阿 < 波 < 中」
        assert_eq!(natural_cmp("中", "阿"), Ordering::Less);
        let mut v = vec![sample("中.txt", false, 1, 1), sample("波.txt", false, 1, 1), sample("阿.txt", false, 1, 1), sample("Cat.txt", false, 1, 1), sample("中", true, 0, 1), sample("阿", true, 0, 1)];
        sort_entries_with(key, &mut v, COL_NAME, false, true);
        assert_eq!(names(&v), ["阿", "中", "阿.txt", "波.txt", "Cat.txt", "中.txt"]);
        sort_entries_with(key, &mut v, COL_NAME, true, true);
        assert_eq!(names(&v), ["中", "阿", "中.txt", "Cat.txt", "波.txt", "阿.txt"]);
        // 其他欄位同值時也用同一套名稱順序
        sort_entries_with(key, &mut v, COL_SIZE, false, true);
        assert_eq!(names(&v), ["阿", "中", "阿.txt", "波.txt", "Cat.txt", "中.txt"]);
        // 備註欄照系統順序，沒有備註的排最後
        v[2].note = Some("中".into());
        v[3].note = Some("阿".into());
        sort_entries_with(key, &mut v, COL_NOTE, false, true);
        assert_eq!(names(&v)[2..4], ["波.txt", "阿.txt"]);
        // 任意清單
        let mut list = vec!["中", "b10", "阿", "B2"];
        sort_by_name_with(key, &mut list, |s| s);
        assert_eq!(list, ["阿", "b10", "B2", "中"]);
        sort_by_name_with(None, &mut list, |s| s);
        assert_eq!(list, ["B2", "b10", "中", "阿"]);
    }

    #[test]
    fn merging_with_the_system_key_matches_a_full_sort() {
        let key = Some(pinyin as NameKey);
        let words = ["阿", "波", "中", "a", "B", "c"];
        let mut state = 0x1234_5678_9ABC_DEF1u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for column in [COL_NAME, COL_SIZE, COL_RELEVANCE, COL_LOCATION] {
            let (mut entries, mut scores) = (Vec::new(), Vec::new());
            let mut all: Vec<(Entry, u32)> = Vec::new();
            for batch in 0..12 {
                let n = (next() % 30) as usize;
                let items: Vec<Entry> = (0..n)
                    .map(|i| {
                        let mut e = sample(&format!("{}{batch}_{i}", words[(next() % 6) as usize]), next() % 4 == 0, next() % 5, next() % 3);
                        e.dir = words[(next() % 6) as usize].into();
                        e
                    })
                    .collect();
                let s: Vec<u32> = (0..n).map(|_| (next() % 3) as u32).collect();
                all.extend(items.iter().cloned().zip(s.iter().copied()));
                merge_scored_with(key, &mut entries, &mut scores, items, s, column, false, false);
            }
            let (mut full, mut full_scores): (Vec<Entry>, Vec<u32>) = all.into_iter().unzip();
            sort_scored_with(key, &mut full, &mut full_scores, column, false, false);
            assert_eq!(names(&entries), names(&full), "column {column}");
            assert_eq!(scores, full_scores, "column {column}");
        }
    }

    #[test]
    fn type_column_ignores_case_without_allocating() {
        let mut v = vec![sample("b.TXT", false, 1, 1), sample("a.png", false, 1, 1), sample("c.txt", false, 1, 1), sample("noext", false, 1, 1)];
        sort_entries(&mut v, COL_TYPE, false, false);
        let names: Vec<_> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["noext", "a.png", "b.TXT", "c.txt"]);
    }

    fn names(v: &[Entry]) -> Vec<&str> {
        v.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn folders_follow_the_sort_direction() {
        let mut v = vec![
            sample("b.txt", false, 5, 1),
            sample("zdir", true, 0, 9),
            sample("a.txt", false, 50, 2),
            sample("adir", true, 0, 3),
        ];
        // 遞增：資料夾在前面（和檔案總管相同）
        sort_entries(&mut v, COL_NAME, false, false);
        assert_eq!(names(&v), ["adir", "zdir", "a.txt", "b.txt"]);
        sort_entries(&mut v, COL_MODIFIED, false, false);
        assert_eq!(names(&v), ["adir", "zdir", "b.txt", "a.txt"]);
        // 遞減：整個反過來，資料夾在後面（最新、最大的檔案在最上面）
        sort_entries(&mut v, COL_NAME, true, false);
        assert_eq!(names(&v), ["b.txt", "a.txt", "zdir", "adir"]);
        sort_entries(&mut v, COL_MODIFIED, true, false);
        assert_eq!(names(&v), ["a.txt", "b.txt", "zdir", "adir"]);
        sort_entries(&mut v, COL_SIZE, true, false);
        assert_eq!(names(&v), ["a.txt", "b.txt", "zdir", "adir"]);
    }

    #[test]
    fn folders_on_top_in_both_directions() {
        let mut v = vec![
            sample("b.txt", false, 5, 1),
            sample("zdir", true, 0, 9),
            sample("a.txt", false, 50, 2),
            sample("adir", true, 0, 3),
        ];
        sort_entries(&mut v, COL_NAME, false, true);
        assert_eq!(names(&v), ["adir", "zdir", "a.txt", "b.txt"]);
        sort_entries(&mut v, COL_NAME, true, true);
        assert_eq!(names(&v), ["zdir", "adir", "b.txt", "a.txt"]);
        sort_entries(&mut v, COL_SIZE, true, true);
        assert_eq!(names(&v), ["zdir", "adir", "a.txt", "b.txt"]);
        sort_entries(&mut v, COL_MODIFIED, true, true);
        assert_eq!(names(&v), ["zdir", "adir", "a.txt", "b.txt"]);
    }
}
