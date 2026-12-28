//! 檔案作業（複製、移動、刪除）開始前的純路徑檢查，移植自 C# FileOperationService。
//! 需要讀檔案系統的檢查（是否存在、重新解析點、同名不同類型）由 Windows 層補做。

use crate::paths;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
    /// 移到資源回收筒（可以復原）
    Delete,
    /// 永久刪除（Shift+Delete；不經過資源回收筒，無法復原）
    DeletePermanently,
}

impl OpKind {
    pub fn verb(self) -> &'static str {
        match self {
            OpKind::Copy => tr!("複製", "copy", "コピー"),
            OpKind::Move => tr!("移動", "move", "移動"),
            OpKind::Delete => tr!("刪除", "delete", "削除"),
            OpKind::DeletePermanently => tr!("永久刪除", "permanently delete", "完全に削除"),
        }
    }

    /// 刪除類（移到資源回收筒或永久刪除）：沒有目的地
    pub fn is_delete(self) -> bool {
        matches!(self, OpKind::Delete | OpKind::DeletePermanently)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub source: String,
    /// 複製／移動的目的完整路徑；刪除為 None。
    pub target: Option<String>,
    /// 複製到來源所在的同一資料夾：交由 Windows 自動改名（例如「- 複製」）。
    pub rename_on_collision: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected {
    pub label: String,
    pub reason: String,
}

pub type PlanItem = Result<Planned, Rejected>;

/// 正規化：必須是完整路徑、不可是延伸／裝置格式、元件名稱必須合法；去掉結尾分隔符號。
pub fn normalize(path: &str) -> Result<String, String> {
    let p = paths::normalize_separators(path.trim());
    if p.is_empty() {
        return Err(tr!("路徑為空白。", "The path is blank.", "パスが空です。").into());
    }
    if paths::is_extended(&p) {
        return Err(tr!("目前的 Windows Shell 操作不支援裝置或延伸路徑格式。", "Windows Shell operations don't support device or extended path formats.", "Windows Shellの操作では、デバイスパスや拡張パス形式はサポートされていません。").into());
    }
    if !paths::is_fully_qualified(&p) {
        return Err(tr!("請使用完整磁碟或 UNC 路徑。", "Use a full drive or UNC path.", "ドライブ全体のパスまたはUNCパスを指定してください。").into());
    }
    if !paths::components_valid(&p) {
        return Err(tr!("路徑含有 Windows Shell 不支援或會自動正規化的名稱。", "The path contains a name that Windows Shell doesn't support or would normalize.", "パスに、Windows Shellがサポートしていない名前、または正規化される名前が含まれています。").into());
    }
    Ok(paths::trim_end_sep(&p).to_string())
}

/// 路徑自己和每一層上層（在比對用的字串上切；和 [`paths::is_same_or_descendant`] 的判斷一致），不會重複
fn self_and_ancestors(p: &str) -> impl Iterator<Item = &str> {
    std::iter::once(p).chain(p.match_indices('\\').flat_map(move |(i, _)| {
        let bare = (i > 0).then(|| &p[..i]);
        let rest = &p[i + 1..];
        let with_sep = (!rest.is_empty() && !rest.starts_with('\\')).then(|| &p[..=i]);
        bare.into_iter().chain(with_sep)
    }))
}

/// 檢查每個來源；保留原本順序，被拒絕的項目附上原因。
/// `protected` 為不可直接操作的系統或使用者設定檔根目錄。
pub fn plan(kind: OpKind, sources: &[String], destination: Option<&str>, protected: &[String]) -> Result<Vec<PlanItem>, String> {
    let dest = match kind {
        OpKind::Delete | OpKind::DeletePermanently => None,
        _ => {
            let d = destination.ok_or(tr!("缺少目的地資料夾。", "No destination folder.", "移動先フォルダーがありません。"))?;
            Some(normalize(d).map_err(|e| trf!("目的地無法使用：{e}", "The destination can't be used: {e}", "宛先は使用できません: {e}"))?)
        }
    };
    // 全選上萬個項目時兩兩比對要好幾十秒：先把「有哪些來源」「每個位置底下有幾個來源」整理成查詢表
    //（不分大小寫，同 paths::same_path）
    let keys: Vec<Option<String>> = sources.iter().map(|s| normalize(s).ok().map(|n| paths::fold_case(&n))).collect();
    let all: HashSet<&str> = keys.iter().flatten().map(String::as_str).collect();
    let mut inside: HashMap<&str, usize> = HashMap::new();
    for a in keys.iter().flatten().flat_map(|k| self_and_ancestors(k)) {
        *inside.entry(a).or_default() += 1;
    }
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::with_capacity(sources.len());
    for (index, raw) in sources.iter().enumerate() {
        let label = if raw.trim().is_empty() { tr!("（空白路徑）", "(blank path)", "（空のパス）").to_string() } else { raw.clone() };
        let reject = |reason: &str| Err(Rejected { label: label.clone(), reason: reason.to_string() });
        let source = match normalize(raw) {
            Ok(s) => s,
            Err(e) => {
                out.push(reject(&e));
                continue;
            }
        };
        let key = keys[index].as_deref().unwrap_or_default();
        if !seen.insert(key) {
            out.push(reject(tr!("同一個來源重複出現，已略過重複項目。", "The same source appears more than once; the duplicates were skipped.", "同じソースが複数回現れたため、重複はスキップされました。")));
            continue;
        }
        if paths::is_root(&source) {
            out.push(reject(tr!("不能把整個磁碟或網路共用根目錄當作操作來源。", "A whole drive or network share root can't be used as a source.", "ドライブ全体やネットワーク共有のルートは、操作元として使用できません。")));
            continue;
        }
        if protected.iter().any(|p| !p.is_empty() && paths::same_path(p, &source)) {
            out.push(reject(tr!("目前版本不允許直接操作整個系統或使用者設定檔根目錄。", "This version doesn't work directly on the system or user profile root folders.", "このバージョンでは、システムやユーザープロファイルのルートフォルダーを直接操作できません。")));
            continue;
        }
        if self_and_ancestors(key).skip(1).any(|a| all.contains(a)) {
            out.push(reject(tr!("來源也位於另一個已選來源內，為避免重複處理已略過。", "This source is inside another selected source, so it was skipped to avoid handling it twice.", "この項目は選択した別の項目の中にあるため、二重に処理しないようスキップしました。")));
            continue;
        }
        let Some(dest) = dest.as_deref() else {
            out.push(Ok(Planned { source, target: None, rename_on_collision: false }));
            continue;
        };
        let target = paths::join(dest, paths::file_name(&source));
        let same = paths::same_path(&source, &target);
        if same && kind == OpKind::Copy {
            // 在同一資料夾貼上：建立副本並由 Windows 自動命名。
            out.push(Ok(Planned { source, target: Some(target), rename_on_collision: true }));
            continue;
        }
        if same {
            out.push(reject(tr!("來源與目的地相同，不需要移動。", "The source and destination are the same, so there's nothing to move.", "ソースと宛先が同じため、移動するものがありません。")));
            continue;
        }
        if paths::is_same_or_descendant(&source, &target) {
            out.push(reject(tr!("不能將來源複製或移動至自身或其子目錄。", "Can't copy or move a folder into itself or one of its subfolders.", "フォルダーをそれ自体やそのサブフォルダーの中にコピーまたは移動することはできません。")));
            continue;
        }
        // 目的項目底下有別的來源（自己就在裡面時不算自己）
        let target_key = paths::fold_case(&target);
        let own = usize::from(self_and_ancestors(key).any(|a| a == target_key));
        if inside.get(target_key.as_str()).copied().unwrap_or(0) > own {
            out.push(reject(tr!("目的項目會覆蓋或包含另一個已選來源，已拒絕此操作。", "The destination item would overwrite or contain another selected source, so this operation was refused.", "宛先の項目が、選択した別のソースを上書きするか含むことになるため、この操作は拒否されました。")));
            continue;
        }
        out.push(Ok(Planned { source, target: Some(target), rename_on_collision: false }));
    }
    Ok(out)
}

/// 目的地裡一個項目的大小與修改時間（貼上前後比對用；資料夾的大小是 0）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub modified: u64,
}

/// 貼上的一個來源項目
#[derive(Clone, Debug)]
pub struct PastedSource {
    pub name: String,
    pub is_dir: bool,
    /// 操作前的大小與修改時間
    pub stamp: Stamp,
    /// 來源本來就在目的地資料夾（同一個資料夾內複製）
    pub same_dir: bool,
    /// 操作後來源已經不在原處（移動成功）
    pub gone: bool,
}

/// 來源名稱拆成主檔名與副檔名（小寫）：Windows 自動改名時在兩者之間插字（「a - 複製.txt」「a (2).txt」）
fn stem_ext(s: &PastedSource) -> (String, String) {
    let name = s.name.to_lowercase();
    match name.rfind('.') {
        Some(i) if i > 0 && !s.is_dir => (name[..i].to_string(), name[i..].to_string()),
        _ => (name, String::new()),
    }
}

/// 複製或移動之後，目的地裡哪些名稱是這次貼上的（完成後選取它們）。
/// `before`：操作前目的地的項目（名稱轉小寫）；`after`：操作後目的地的項目。
/// - 新出現的名稱：和某個來源同名，或像 Windows 替它自動改的名稱
/// - 原本就有的名稱：和某個來源同名，而且大小或修改時間變了（覆蓋、合併），或大小和時間與來源相同
///   （覆蓋成一樣的內容；移動的話來源要已經不在）。衝突時選了「略過」的、「兩個都保留」時原本那個不算
pub fn pasted_names(before: &HashMap<String, Stamp>, after: &[(String, Stamp)], sources: &[PastedSource], moving: bool) -> Vec<String> {
    let mut by_name: HashMap<String, Vec<&PastedSource>> = HashMap::new();
    for s in sources {
        by_name.entry(s.name.to_lowercase()).or_default().push(s);
    }
    let patterns: Vec<(String, String)> = sources.iter().map(stem_ext).collect();
    let new = after.iter().filter(|(n, _)| !before.contains_key(&n.to_lowercase())).count();
    // 一次貼上非常多項目時不逐一比對改名的樣子（來源數乘新項目數太大），新出現的都算
    let compare = new.saturating_mul(sources.len()) <= 4_000_000;
    after
        .iter()
        .filter(|(name, stamp)| {
            let key = name.to_lowercase();
            match before.get(&key) {
                None => !compare || by_name.contains_key(&key) || patterns.iter().any(|(stem, ext)| key.contains(stem.as_str()) && key.ends_with(ext.as_str())),
                Some(old) => by_name
                    .get(&key)
                    .is_some_and(|list| list.iter().any(|s| !s.same_dir && (old != stamp || if moving { s.gone && (s.is_dir || s.stamp == *stamp) } else { s.stamp == *stamp }))),
            }
        })
        .map(|(name, _)| name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn st(size: u64, modified: u64) -> Stamp {
        Stamp { size, modified }
    }

    fn src(name: &str, stamp: Stamp) -> PastedSource {
        PastedSource { name: name.into(), is_dir: false, stamp, same_dir: false, gone: false }
    }

    fn map(v: &[(&str, Stamp)]) -> HashMap<String, Stamp> {
        v.iter().map(|(n, s)| (n.to_lowercase(), *s)).collect()
    }

    fn list(v: &[(&str, Stamp)]) -> Vec<(String, Stamp)> {
        v.iter().map(|(n, s)| (n.to_string(), *s)).collect()
    }

    #[test]
    fn many_sources_are_checked_quickly() {
        // 全選上萬個項目刪除：兩兩比對的話這個測試要跑好幾分鐘
        let mut sources: Vec<String> = (0..20_000).map(|i| format!("C:\\p\\f{i}.jpg")).collect();
        sources.push("c:\\P\\F0.JPG".into());
        sources.push("C:\\p\\f1.jpg\\inside".into());
        let r = plan(OpKind::Delete, &sources, None, &[]).unwrap();
        assert!(r[..20_000].iter().all(Result::is_ok));
        // 大小寫不同的重複、在另一個來源裡面的：略過
        assert!(r[20_000].is_err() && r[20_001].is_err());
    }

    #[test]
    fn pasted_names_new_and_renamed() {
        let before = map(&[("old.txt", st(1, 1))]);
        // other.log 是複製期間別的程式建立的：不算
        let after = list(&[("old.txt", st(1, 1)), ("New.txt", st(5, 5)), ("New (2).txt", st(5, 5)), ("other.log", st(1, 9))]);
        let got = pasted_names(&before, &after, &[src("new.txt", st(5, 5))], false);
        assert_eq!(got, ["New.txt", "New (2).txt"]);
        let folder = PastedSource { name: "v1.2".into(), is_dir: true, stamp: st(0, 3), same_dir: false, gone: false };
        let got = pasted_names(&HashMap::new(), &list(&[("v1.2 - 複製", st(0, 4))]), &[folder], false);
        assert_eq!(got, ["v1.2 - 複製"]);
    }

    #[test]
    fn pasted_names_same_folder_copy() {
        let before = map(&[("a.txt", st(2, 2))]);
        let after = list(&[("a.txt", st(2, 2)), ("a - Copy.txt", st(2, 2))]);
        let mut source = src("a.txt", st(2, 2));
        source.same_dir = true;
        assert_eq!(pasted_names(&before, &after, &[source], false), ["a - Copy.txt"]);
    }

    #[test]
    fn pasted_names_overwrite_and_skip() {
        let before = map(&[("a.txt", st(1, 1))]);
        let same = list(&[("a.txt", st(1, 1))]);
        let changed = list(&[("a.txt", st(9, 9))]);
        let source = src("a.txt", st(9, 9));
        // 覆蓋：大小或時間變了
        assert_eq!(pasted_names(&before, &changed, &[source.clone()], false), ["a.txt"]);
        // 略過：沒變
        assert!(pasted_names(&before, &same, &[source.clone()], false).is_empty());
        assert!(pasted_names(&before, &same, &[source.clone()], true).is_empty());
        // 內容本來就一樣：複製算貼上了；移動要看來源是不是搬走了
        let identical = src("a.txt", st(1, 1));
        assert_eq!(pasted_names(&before, &same, &[identical.clone()], false), ["a.txt"]);
        assert!(pasted_names(&before, &same, &[identical.clone()], true).is_empty());
        let moved = PastedSource { gone: true, ..identical };
        assert_eq!(pasted_names(&before, &same, &[moved], true), ["a.txt"]);
        // 移動時選「兩個都保留」：搬過去的叫「a (2).txt」，原本的 a.txt 沒有動，不選它
        let kept_both = list(&[("a.txt", st(1, 1)), ("a (2).txt", st(9, 9))]);
        let moved = PastedSource { gone: true, ..source };
        assert_eq!(pasted_names(&before, &kept_both, &[moved], true), ["a (2).txt"]);
    }

    #[test]
    fn copy_basic_and_same_folder() {
        let r = plan(OpKind::Copy, &s(&["C:\\a\\x.txt", "C:\\b\\y"]), Some("C:\\a\\"), &[]).unwrap();
        assert_eq!(
            r[0],
            Ok(Planned { source: "C:\\a\\x.txt".into(), target: Some("C:\\a\\x.txt".into()), rename_on_collision: true })
        );
        assert_eq!(
            r[1],
            Ok(Planned { source: "C:\\b\\y".into(), target: Some("C:\\a\\y".into()), rename_on_collision: false })
        );
    }

    #[test]
    fn move_rejections() {
        let r = plan(OpKind::Move, &s(&["C:\\a\\x.txt"]), Some("C:\\a"), &[]).unwrap();
        assert!(r[0].is_err());
        let r = plan(OpKind::Move, &s(&["C:\\a"]), Some("C:\\a\\sub"), &[]).unwrap();
        assert_eq!(r[0].as_ref().unwrap_err().reason, "不能將來源複製或移動至自身或其子目錄。");
        let r = plan(OpKind::Copy, &s(&["C:\\"]), Some("D:\\x"), &[]).unwrap();
        assert!(r[0].as_ref().unwrap_err().reason.contains("根目錄"));
    }

    /// 永久刪除（Shift+Delete）和移到資源回收筒一樣不需要目的地，檢查也相同
    #[test]
    fn permanent_delete_plans_like_delete() {
        assert!(OpKind::Delete.is_delete() && OpKind::DeletePermanently.is_delete());
        assert!(!OpKind::Move.is_delete() && !OpKind::Copy.is_delete());
        let sources = s(&["C:\\a", "C:\\a\\b", "C:\\Windows"]);
        let protected = s(&["C:\\Windows"]);
        let a = plan(OpKind::Delete, &sources, None, &protected).unwrap();
        let b = plan(OpKind::DeletePermanently, &sources, None, &protected).unwrap();
        assert_eq!(a, b);
        assert!(b[0].as_ref().is_ok_and(|p| p.target.is_none()));
        assert!(b[2].is_err());
    }

    #[test]
    fn duplicates_nested_and_protected() {
        let r = plan(
            OpKind::Delete,
            &s(&["C:\\a", "c:\\A\\", "C:\\a\\b", "C:\\Windows", "relative", "C:\\ok."]),
            None,
            &s(&["C:\\Windows"]),
        )
        .unwrap();
        assert!(r[0].is_ok());
        assert!(r[1].as_ref().unwrap_err().reason.contains("重複"));
        assert!(r[2].as_ref().unwrap_err().reason.contains("另一個已選來源內"));
        assert!(r[3].as_ref().unwrap_err().reason.contains("系統"));
        assert!(r[4].as_ref().unwrap_err().reason.contains("完整"));
        assert!(r[5].as_ref().unwrap_err().reason.contains("不支援"));
    }

    #[test]
    fn target_covers_other_source() {
        // 把 C:\x\a 移到 C:\ 會產生 C:\a，而 C:\a\f 是另一個來源。
        let r = plan(OpKind::Move, &s(&["C:\\x\\a", "C:\\a\\f"]), Some("C:\\"), &[]).unwrap();
        assert!(r[0].as_ref().unwrap_err().reason.contains("覆蓋"));
    }

    #[test]
    fn bad_destination() {
        assert!(plan(OpKind::Copy, &s(&["C:\\a"]), Some("rel"), &[]).is_err());
        assert!(plan(OpKind::Copy, &s(&["C:\\a"]), None, &[]).is_err());
        assert!(plan(OpKind::Copy, &s(&["C:\\a"]), Some("\\\\?\\C:\\x"), &[]).is_err());
    }
}
