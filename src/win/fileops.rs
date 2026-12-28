//! 複製、移動、刪除：在專用 STA 執行緒呼叫 Windows Shell（SHFileOperation），
//! 進度、衝突與取消對話方塊都由 Windows 處理。刪除一律先送資源回收筒；
//! 無法回收時 Windows 會先警告將永久刪除（FOF_WANTNUKEWARNING）。
//! 復原（Ctrl+Z）也在背景執行：把移動過的項目搬回原位、從資源回收筒找回刪除的項目。

use super::app::{self, WorkerMsg};
use super::fs;
use super::sys::*;
use super::util::*;
use feather_core::paths;
use feather_core::plan::{self, OpKind, Planned};
use feather_core::recyclebin::BinItem;
use feather_core::undo::{self, Action, RecycleInfo};
use std::collections::HashMap;

#[derive(Debug)]
pub struct OpReport {
    pub kind: OpKind,
    pub completed: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
    /// 這是復原操作（不再記入復原紀錄）
    pub undo: bool,
    /// 這次複製、移動在目的地新出現或覆蓋掉的項目（完整路徑；完成後選取它們）
    pub created: Vec<String>,
}

impl OpReport {
    fn rejected(kind: OpKind, count: usize, error: String) -> OpReport {
        OpReport { kind, completed: 0, skipped: count, errors: vec![error], cancelled: false, undo: false, created: vec![] }
    }
}

/// 在背景執行，完成後送 WorkerMsg::FileOp 給主視窗。
pub fn start(kind: OpKind, sources: Vec<String>, destination: Option<String>, owner: HWND) {
    std::thread::spawn(move || {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        // 貼上、搬移：記下目的地原本有什麼，完成後才知道哪些是這次貼上的
        let into = destination.as_deref().filter(|_| matches!(kind, OpKind::Copy | OpKind::Move));
        let before = into.map(|d| (stamps(d), pasted_sources(&sources, d)));
        let mut report = execute(kind, &sources, destination.as_deref(), owner);
        if let (Some(dest), Some((before, mut from))) = (into, before) {
            report.created = pasted_in(dest, before, &mut from, &sources, kind == OpKind::Move);
        }
        unsafe {
            CoUninitialize();
        }
        app::post(WorkerMsg::FileOp(report));
    });
}

fn stamp_of(m: &std::fs::Metadata) -> plan::Stamp {
    plan::Stamp { size: if m.is_dir() { 0 } else { m.len() }, modified: m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64) }
}

/// （是不是資料夾, 大小與修改時間）；不存在或讀不到時是 None
pub(super) fn stat(path: &str) -> Option<(bool, plan::Stamp)> {
    let m = std::fs::symlink_metadata(paths::to_long_path(path)).ok()?;
    Some((m.is_dir(), stamp_of(&m)))
}

/// 資料夾裡每個項目的名稱、大小與修改時間（讀不到時是空的）
fn stamps(dir: &str) -> Vec<(String, plan::Stamp)> {
    let Ok(read) = std::fs::read_dir(paths::to_long_path(dir)) else { return Vec::new() };
    read.flatten().filter_map(|e| Some((e.file_name().to_string_lossy().into_owned(), stamp_of(&e.metadata().ok()?)))).collect()
}

fn pasted_sources(sources: &[String], dest: &str) -> Vec<plan::PastedSource> {
    sources
        .iter()
        .map(|src| {
            let m = std::fs::symlink_metadata(paths::to_long_path(src)).ok();
            plan::PastedSource {
                name: paths::file_name(src).to_string(),
                is_dir: m.as_ref().is_some_and(|m| m.is_dir()),
                stamp: m.as_ref().map(stamp_of).unwrap_or_default(),
                same_dir: paths::parent(src).is_some_and(|p| paths::same_path(&p, dest)),
                gone: false,
            }
        })
        .collect()
}

/// 操作後目的地裡這次貼上的項目（完整路徑）
fn pasted_in(dest: &str, before: Vec<(String, plan::Stamp)>, from: &mut [plan::PastedSource], sources: &[String], moving: bool) -> Vec<String> {
    let before: HashMap<String, plan::Stamp> = before.into_iter().map(|(n, s)| (n.to_lowercase(), s)).collect();
    if moving {
        for (s, path) in from.iter_mut().zip(sources) {
            s.gone = fs::attributes(path).is_none();
        }
    }
    plan::pasted_names(&before, &stamps(dest), from, moving).into_iter().map(|n| paths::join(dest, &n)).collect()
}

fn shell_error(code: i32) -> String {
    let text = match code {
        0x71 => tr!("來源與目的地是同一個檔案。", "The source and destination are the same file.", "ソースと宛先が同じファイルです。"),
        0x72 | 0x7A => tr!("來源與目的地數量不相符。", "The number of sources and destinations doesn't match.", "ソースと宛先の数が一致しません。"),
        0x73 => tr!("來源與目的地不在同一個資料夾。", "The source and destination aren't in the same folder.", "ソースと宛先が同じフォルダー内にありません。"),
        0x74 => tr!("不能對根目錄執行這個操作。", "This operation can't be done on a root folder.", "ルートフォルダーではこの操作はできません。"),
        0x75 => tr!("操作已取消。", "The operation was cancelled.", "操作がキャンセルされました。"),
        0x76 | 0x7D => tr!("目的地位於來源資料夾之內。", "The destination is inside the source folder.", "宛先はソースフォルダーの中にあります。"),
        0x78 => tr!("無法存取來源，可能沒有權限。", "Can't access the source; you may not have permission.", "操作元にアクセスできません。権限がない可能性があります。"),
        0x79 => tr!("路徑過深。", "The path is too deep.", "パスが深すぎます。"),
        0x7C => tr!("來源或目的地路徑無效。", "The source or destination path is invalid.", "ソースまたは宛先のパスが無効です。"),
        0x7E => tr!("目的地是檔案而不是資料夾。", "The destination is a file, not a folder.", "宛先はフォルダーではなくファイルです。"),
        0x80 => tr!("目的地已有同名資料夾。", "A folder with the same name already exists at the destination.", "コピー先に同じ名前のフォルダーがすでに存在します。"),
        0x81 => tr!("檔名或路徑過長。", "The file name or path is too long.", "ファイル名またはパスが長すぎます。"),
        0x82..=0x84 => tr!("目的地是唯讀的光碟媒體。", "The destination is read-only disc media.", "宛先は読み取り専用のディスクメディアです。"),
        0x85 => tr!("檔案大小超過目的地檔案系統的上限。", "The file is larger than the destination file system allows.", "ファイルが宛先のファイルシステムで許可されるサイズを超えています。"),
        0x86..=0x88 => tr!("來源是唯讀的光碟媒體。", "The source is read-only disc media.", "ソースは読み取り専用のディスクメディアです。"),
        0x10000 => tr!("目的地發生錯誤。", "An error occurred at the destination.", "コピー先でエラーが発生しました。"),
        _ => "",
    };
    if !text.is_empty() {
        return text.to_string();
    }
    if (1..0x70).contains(&code) {
        return error_text(code as u32);
    }
    trf!("Windows Shell 錯誤 0x{code:X}", "Windows Shell error 0x{code:X}", "Windows Shellエラー0x{code:X}")
}

fn multi_sz(items: &[&str]) -> Vec<u16> {
    let mut v = Vec::new();
    for s in items {
        v.extend(s.encode_utf16());
        v.push(0);
    }
    v.push(0);
    v
}

/// 呼叫一次 SHFileOperation。回傳 (是否被使用者取消/中止, 錯誤碼)。
fn shell_operation(kind: OpKind, sources: &[&str], dest: Option<&str>, rename_on_collision: bool, owner: HWND) -> (bool, i32) {
    let from = multi_sz(sources);
    let to = dest.map(|d| multi_sz(&[d]));
    let mut flags: u16 = FOF_ALLOWUNDO;
    let func = match kind {
        OpKind::Copy => FO_COPY,
        OpKind::Move => FO_MOVE,
        OpKind::Delete | OpKind::DeletePermanently => FO_DELETE,
    };
    match kind {
        // 移到資源回收筒：要不要確認由 Stillfeather 依 Windows 的設定決定（見 app/fileactions.rs 的 delete_paths）；
        // 不能放進資源回收筒（網路磁碟、檔案太大）時 Windows 仍會自己警告「將永久刪除」
        OpKind::Delete => flags |= FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING,
        // 永久刪除：沒有 FOF_ALLOWUNDO 就不經過資源回收筒；確認由 Stillfeather 自己問過了
        OpKind::DeletePermanently => flags = FOF_NOCONFIRMATION,
        _ => flags |= FOF_NOCONFIRMMKDIR,
    }
    if rename_on_collision {
        flags |= FOF_RENAMEONCOLLISION;
    }
    let mut op = SHFILEOPSTRUCTW {
        hwnd: owner,
        wFunc: func,
        pFrom: from.as_ptr(),
        pTo: to.as_ref().map(|t| t.as_ptr()).unwrap_or(std::ptr::null()),
        fFlags: flags,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    (op.fAnyOperationsAborted != 0 || rc == 0x75 || rc == 1223, rc)
}

fn execute(kind: OpKind, sources: &[String], destination: Option<&str>, owner: HWND) -> OpReport {
    if sources.is_empty() {
        return OpReport { kind, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: false, created: vec![] };
    }
    let protected = fs::protected_folders();
    let items = match plan::plan(kind, sources, destination, &protected) {
        Ok(items) => items,
        Err(e) => return OpReport::rejected(kind, sources.len(), e),
    };
    if let Some(dest) = destination {
        if !fs::is_dir(dest) {
            return OpReport::rejected(kind, sources.len(), tr!("目的地無法使用：目的地必須是已存在的資料夾。", "The destination can't be used: it must be an existing folder.", "宛先は使用できません。既存のフォルダーである必要があります。").into());
        }
        match fs::reparse_in_ancestors(dest, false) {
            Ok(Some(p)) => {
                return OpReport::rejected(kind, sources.len(), trf!("目的地無法使用：此版本不處理連結（junction、符號連結）或透過連結的路徑：{p}", "The destination can't be used: this version doesn't handle links (junctions, symbolic links) or paths through them: {p}", "宛先は使用できません。このバージョンではリンク（ジャンクション、シンボリックリンク）や、リンクを経由するパスは処理できません: {p}"))
            }
            Err(e) => return OpReport::rejected(kind, sources.len(), trf!("目的地無法使用：{e}", "The destination can't be used: {e}", "宛先は使用できません: {e}")),
            Ok(None) => {}
        }
    }

    let mut errors = Vec::new();
    let mut skipped = 0usize;
    let mut accepted: Vec<Planned> = Vec::new();
    for item in items {
        match item {
            Err(r) => {
                skipped += 1;
                errors.push(trf!("{}：{}", "{}: {}", "{}：{}", r.label, r.reason));
            }
            Ok(p) => match check(kind, &p) {
                Ok(()) => accepted.push(p),
                Err(e) => {
                    skipped += 1;
                    errors.push(trf!("{}：{}", "{}: {}", "{}：{}", p.source, e));
                }
            },
        }
    }

    // 同一資料夾內複製（自動改名）與一般操作分兩批，讓 Windows 對一般衝突仍會詢問。
    let mut completed = 0usize;
    for rename in [true, false] {
        let batch: Vec<&Planned> = accepted.iter().filter(|p| p.rename_on_collision == rename).collect();
        if batch.is_empty() {
            continue;
        }
        let srcs: Vec<&str> = batch.iter().map(|p| p.source.as_str()).collect();
        let (aborted, rc) = shell_operation(kind, &srcs, destination, rename, owner);
        if aborted {
            errors.push(trf!(
                "Windows 已取消或中止{}；可能已有部分內容完成，未自動復原。後續項目未執行。", "Windows cancelled or stopped the {}; some of it may already be done and wasn't undone automatically. The remaining items weren't processed.", "Windowsが {} をキャンセルまたは停止しました。一部がすでに完了している場合があり、自動では元に戻されませんでした。残りの項目は処理されていません。",
                kind.verb()
            ));
            let remaining = accepted.len() - completed;
            return OpReport { kind, completed, skipped: skipped + remaining, errors, cancelled: true, undo: false, created: vec![] };
        }
        if rc != 0 {
            skipped += batch.len();
            errors.push(trn!(batch.len(); "{} 個項目：{} 可能已有部分內容完成，未自動復原。", "{} item: {} Some of it may already be done and wasn't undone automatically.", "{} items: {} Some of it may already be done and wasn't undone automatically.", "{} 件：{} 一部は既に完了している可能性があり、自動的には元に戻されませんでした。", batch.len(), shell_error(rc)));
        } else {
            completed += batch.len();
        }
    }
    OpReport { kind, completed, skipped, errors, cancelled: false, undo: false, created: vec![] }
}

// ---------------------------------------------------------------- 復原

/// 在背景復原移動或刪除（重新命名在主執行緒直接處理）。完成後一樣送 WorkerMsg::FileOp。
pub fn start_undo(action: Action, owner: HWND) {
    std::thread::spawn(move || {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let report = match action {
            Action::Move { items, .. } => undo_moves(&items, owner),
            Action::Recycle { items, since, until } => undo_recycle(&items, since, until),
            Action::Rename { .. } | Action::Renames { .. } | Action::NewFolder { .. } | Action::Created { .. } => OpReport { kind: OpKind::Move, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: true, created: vec![] },
        };
        unsafe {
            CoUninitialize();
        }
        app::post(WorkerMsg::FileOp(report));
    });
}

fn exists(path: &str) -> bool {
    fs::attributes(path).is_some()
}

fn ensure_parent(path: &str) -> Result<(), String> {
    match paths::parent(path) {
        Some(dir) if !fs::is_dir(&dir) => std::fs::create_dir_all(paths::to_long_path(&dir)).map_err(|e| trf!("無法建立原本的資料夾：{e}", "Couldn't create the original folder: {e}", "元のフォルダーを作成できませんでした：{e}")),
        _ => Ok(()),
    }
}

/// 同一磁碟直接改路徑；不同磁碟（MoveFileEx 回報 ERROR_NOT_SAME_DEVICE）時交給 Windows 搬移，會顯示進度。
fn move_back(from: &str, to: &str, owner: HWND) -> Result<(), String> {
    let a = wide(&paths::to_long_path(from));
    let b = wide(&paths::to_long_path(to));
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } != 0 {
        return Ok(());
    }
    let code = unsafe { GetLastError() };
    if code != ERROR_NOT_SAME_DEVICE {
        return Err(error_text(code));
    }
    let Some(dir) = paths::parent(to) else { return Err(tr!("找不到原本的資料夾。", "Can't find the original folder.", "元のフォルダーが見つかりません。").into()) };
    let (aborted, rc) = shell_operation(OpKind::Move, &[from], Some(&dir), false, owner);
    if aborted {
        Err(tr!("已取消。", "Cancelled.", "キャンセルしました。").into())
    } else if rc != 0 {
        Err(shell_error(rc))
    } else {
        Ok(())
    }
}

fn undo_moves(items: &[(String, String)], owner: HWND) -> OpReport {
    let mut report = OpReport { kind: OpKind::Move, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: true, created: vec![] };
    for (original, moved) in items {
        let name = paths::file_name(original);
        let result = if !exists(moved) {
            Err(tr!("找不到移動後的項目，可能已被移動、重新命名或刪除。", "Can't find the moved item; it may have been moved, renamed or deleted.", "移動した項目が見つかりません。移動、名前の変更、または削除された可能性があります。").to_string())
        } else if exists(original) {
            Err(tr!("原位置已有同名項目，沒有覆蓋。", "An item with the same name is already at the original location; it wasn't overwritten.", "元の場所に同じ名前の項目がすでに存在するため、上書きされませんでした。").to_string())
        } else {
            ensure_parent(original).and_then(|()| move_back(moved, original, owner))
        };
        match result {
            Ok(()) => report.completed += 1,
            Err(e) => {
                report.skipped += 1;
                report.errors.push(trf!("{name}：{e}", "{name}: {e}", "{name}：{e}"));
            }
        }
    }
    report
}

/// 一個磁碟的資源回收筒紀錄，依原本的路徑（不分大小寫）分組：（所在資料夾, $I 檔名, 內容）。
/// 分組後一次復原上萬個項目也不必每個都翻遍全部紀錄
type BinRecords = HashMap<String, Vec<(std::path::PathBuf, String, RecycleInfo)>>;

/// [`BinRecords`] 的鍵
fn bin_key(original: &str) -> String {
    paths::fold_case(paths::trim_end_sep(original))
}

/// 讀出某個磁碟資源回收筒中的所有 `$I` 紀錄（只讀得到目前使用者自己的那一份）。
fn scan_bin(root: &str) -> BinRecords {
    let mut out = BinRecords::new();
    let bin = paths::join(root, "$Recycle.Bin");
    let Ok(users) = std::fs::read_dir(&bin) else { return out };
    for user in users.flatten() {
        if !user.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(user.path()) else { continue };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if !name.starts_with("$I") || f.metadata().is_ok_and(|m| m.len() > 65_536) {
                continue;
            }
            if let Some(info) = std::fs::read(f.path()).ok().and_then(|b| undo::parse_recycle_info(&b)) {
                out.entry(bin_key(&info.original)).or_default().push((user.path(), name, info));
            }
        }
    }
    out
}

fn undo_recycle(items: &[String], since: u64, until: u64) -> OpReport {
    let mut report = OpReport { kind: OpKind::Delete, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: true, created: vec![] };
    let mut bins: HashMap<String, BinRecords> = HashMap::new();
    let mut touched: Vec<String> = Vec::new();
    for original in items {
        let name = paths::file_name(original).to_string();
        let result = (|| -> Result<(), String> {
            let root_len = paths::root_len(original);
            let root = original.get(..root_len).unwrap_or("");
            if root.is_empty() {
                return Err(tr!("路徑無效。", "Invalid path.", "パスが無効です。").into());
            }
            if root.starts_with(r"\") && !root.starts_with(r"\?") {
                return Err(tr!("網路位置刪除的項目不會進資源回收筒，無法復原。", "Items deleted from network locations don't go to the Recycle Bin, so this can't be undone.", "ネットワーク上の場所から削除した項目はごみ箱に入らないため、元に戻すことはできません。").into());
            }
            if exists(original) {
                return Err(tr!("原位置已有同名項目，沒有覆蓋。", "An item with the same name is already at the original location; it wasn't overwritten.", "元の場所に同じ名前の項目がすでに存在するため、上書きされませんでした。").into());
            }
            let records = bins.entry(root.to_lowercase()).or_insert_with(|| scan_bin(root));
            let same = records.entry(bin_key(original)).or_default();
            let infos: Vec<RecycleInfo> = same.iter().map(|r| r.2.clone()).collect();
            let Some(i) = undo::pick_restore(&infos, original, since, until) else {
                return Err(tr!("在資源回收筒找不到，可能已永久刪除或資源回收筒已清空。", "It's not in the Recycle Bin; it may have been permanently deleted or the Recycle Bin was emptied.", "ごみ箱にありません。完全に削除されたか、ごみ箱が空にされた可能性があります。").into());
            };
            let (dir, info_name, _) = same.remove(i);
            let data_name = undo::data_name_for(&info_name).ok_or(tr!("資源回收筒的紀錄格式不符。", "The Recycle Bin record has an unexpected format.", "ごみ箱のレコードが予期しない形式です。"))?;
            let data = dir.join(&data_name).to_string_lossy().into_owned();
            put_back(&data, &dir.join(&info_name).to_string_lossy(), original)?;
            touched.push(dir.to_string_lossy().into_owned());
            if let Some(p) = paths::parent(original) {
                touched.push(p);
            }
            Ok(())
        })();
        match result {
            Ok(()) => report.completed += 1,
            Err(e) => {
                report.skipped += 1;
                report.errors.push(trf!("{name}：{e}", "{name}: {e}", "{name}：{e}"));
            }
        }
    }
    notify_dirs(touched);
    report
}

/// 把資源回收筒裡的一個項目放回原位置（不覆蓋同名項目），並刪掉它的紀錄
fn put_back(data: &str, info: &str, original: &str) -> Result<(), String> {
    if exists(original) {
        return Err(tr!("原位置已有同名項目，沒有覆蓋。", "An item with the same name is already at the original location; it wasn't overwritten.", "元の場所に同じ名前の項目がすでに存在するため、上書きされませんでした。").into());
    }
    ensure_parent(original)?;
    rename(data, original)?;
    let _ = std::fs::remove_file(info);
    Ok(())
}

/// 讓檔案總管與資源回收筒視窗知道內容變了
fn notify_dirs(mut dirs: Vec<String>) {
    dirs.sort();
    dirs.dedup();
    for dir in dirs {
        let w = wide(&dir);
        unsafe {
            SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW, w.as_ptr() as *const std::ffi::c_void, std::ptr::null());
        }
    }
}

/// 資源回收筒畫面的「還原」：在背景搬回原位置，完成後送 WorkerMsg::Restored（`created` 是還原回去的項目）
pub fn start_restore(items: Vec<BinItem>) {
    std::thread::spawn(move || {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let mut report = OpReport { kind: OpKind::Delete, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: false, created: vec![] };
        let mut touched = Vec::new();
        for item in &items {
            match put_back(&item.data, &item.info, &item.original) {
                Ok(()) => {
                    report.completed += 1;
                    touched.extend(paths::parent(&item.data));
                    touched.extend(paths::parent(&item.original));
                    report.created.push(item.original.clone());
                }
                Err(e) => {
                    report.skipped += 1;
                    report.errors.push(trf!("{}：{e}", "{}: {e}", "{}：{e}", paths::file_name(&item.original).to_string()));
                }
            }
        }
        notify_dirs(touched);
        unsafe {
            CoUninitialize();
        }
        app::post(WorkerMsg::Restored(report));
    });
}

/// 資源回收筒畫面的「永久刪除」：在背景刪掉選取項目的資料（`$R`），刪掉的再刪紀錄（`$I`），完成後送
/// WorkerMsg::Purged。確認由 Stillfeather 自己問過了；進度與取消由 Windows 處理。
pub fn start_purge(items: Vec<BinItem>, owner: HWND) {
    std::thread::spawn(move || {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let report = purge(&items, owner);
        unsafe {
            CoUninitialize();
        }
        app::post(WorkerMsg::Purged(report));
    });
}

fn purge(items: &[BinItem], owner: HWND) -> OpReport {
    let mut report = OpReport { kind: OpKind::DeletePermanently, completed: 0, skipped: 0, errors: vec![], cancelled: false, undo: false, created: vec![] };
    let name = |item: &BinItem| paths::file_name(&item.original).to_string();
    let mut accepted = Vec::new();
    for item in items {
        // 只刪回收筒裡成對的紀錄與資料（見 BinItem::is_record）
        if item.is_record() && std::fs::symlink_metadata(&item.data).is_ok() {
            accepted.push(item);
        } else {
            report.skipped += 1;
            report.errors.push(trf!("{}：{}", "{}: {}", "{}：{}", name(item), tr!("資源回收筒裡找不到這個項目", "This item is no longer in the Recycle Bin", "この項目はごみ箱にありません")));
        }
    }
    if accepted.is_empty() {
        return report;
    }
    let datas: Vec<&str> = accepted.iter().map(|i| i.data.as_str()).collect();
    let (aborted, rc) = shell_operation(OpKind::DeletePermanently, &datas, None, false, owner);
    report.cancelled = aborted;
    let mut touched = Vec::new();
    for item in accepted {
        // 確定資料不在了才刪紀錄：刪到一半取消或失敗的項目留在回收筒裡
        if std::fs::symlink_metadata(&item.data).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            let _ = std::fs::remove_file(&item.info);
            report.completed += 1;
            touched.extend(paths::parent(&item.data));
        } else {
            report.skipped += 1;
            if !aborted {
                let why = if rc != 0 { shell_error(rc) } else { tr!("沒有刪除", "Not deleted", "削除されませんでした").to_string() };
                report.errors.push(trf!("{}：{}", "{}: {}", "{}：{}", name(item), why));
            }
        }
    }
    notify_dirs(touched);
    report
}

/// 「清空資源回收筒」：和 Windows 的清空相同（所有磁碟、目前使用者），完成後送 WorkerMsg::Emptied。
/// 確認由 Stillfeather 自己問過了，不播音效；項目多時 Windows 顯示進度，可以取消。
pub fn start_empty(owner: HWND) {
    #[cfg_attr(windows, link(name = "shell32", kind = "raw-dylib"))]
    extern "system" {
        fn SHEmptyRecycleBinW(owner: HWND, root: *const u16, flags: u32) -> i32;
    }
    const SHERB_NOCONFIRMATION: u32 = 0x1;
    const SHERB_NOSOUND: u32 = 0x4;
    std::thread::spawn(move || {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let hr = unsafe { SHEmptyRecycleBinW(owner, std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOSOUND) };
        unsafe {
            CoUninitialize();
        }
        app::post(WorkerMsg::Emptied(hr));
    });
}

/// 需要讀檔案系統的檢查（移植自 C#）。
fn check(kind: OpKind, p: &Planned) -> Result<(), String> {
    let Some(attrs) = fs::attributes(&p.source) else {
        return Err(trf!("找不到或無法讀取來源（{}）", "Can't find or read the source ({})", "操作元が見つからないか、読み取れません（{}）", last_error_text()));
    };
    if kind.is_delete() {
        return Ok(());
    }
    if let Some(link) = fs::reparse_in_ancestors(&p.source, false)? {
        return Err(trf!("此版本不處理連結（junction、符號連結）或透過連結的路徑：{link}", "This version doesn't handle links (junctions, symbolic links) or paths through them: {link}", "このバージョンではリンク（ジャンクション、シンボリックリンク）や、リンクを経由するパスは処理できません：{link}"));
    }
    let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
    if is_dir {
        if let Some(link) = fs::reparse_in_tree(&p.source)? {
            return Err(trf!("資料夾內含連結（junction、符號連結），未開始操作：{link}", "The folder contains links (junctions, symbolic links), so the operation wasn't started: {link}", "フォルダーにリンク（ジャンクション、シンボリックリンク）が含まれているため、操作は開始されませんでした: {link}"));
        }
    }
    if let Some(target) = &p.target {
        if p.rename_on_collision {
            return Ok(());
        }
        if let Some(link) = fs::reparse_in_ancestors(target, true)? {
            return Err(trf!("此版本不處理連結（junction、符號連結）或透過連結的路徑：{link}", "This version doesn't handle links (junctions, symbolic links) or paths through them: {link}", "このバージョンではリンク（ジャンクション、シンボリックリンク）や、リンクを経由するパスは処理できません：{link}"));
        }
        if let Some(ta) = fs::attributes(target) {
            let target_dir = ta & FILE_ATTRIBUTE_DIRECTORY != 0;
            if target_dir != is_dir {
                return Err(tr!("目的地已有不同類型的同名項目，已略過。", "An item of a different type with the same name is already at the destination; skipped.", "コピー先に同じ名前の異なる種類の項目がすでにあるため、スキップしました。").into());
            }
            if target_dir {
                if let Some(link) = fs::reparse_in_tree(target)? {
                    return Err(trf!("目的資料夾內含連結（junction、符號連結），未開始操作：{link}", "The destination folder contains links (junctions, symbolic links), so the operation wasn't started: {link}", "宛先フォルダーにリンク（ジャンクション、シンボリックリンク）が含まれているため、操作は開始されませんでした: {link}"));
                }
            }
        }
    }
    Ok(())
}

/// 在指定資料夾建立「新增資料夾」，名稱重複時加上 (2)、(3)…
pub fn create_new_folder(dir: &str) -> Result<String, String> {
    create_folder_named(dir, tr!("新增資料夾", "New folder", "新しいフォルダー"))
}

/// 在指定資料夾建立名為 `base` 的資料夾，名稱重複時加上 (2)、(3)…
pub fn create_folder_named(dir: &str, base: &str) -> Result<String, String> {
    for i in 1..1000 {
        let name = if i == 1 { base.to_string() } else { format!("{base} ({i})") };
        let path = feather_core::paths::join(dir, &name);
        if fs::attributes(&path).is_some() {
            continue;
        }
        let w = wide(&feather_core::paths::to_long_path(&path));
        if unsafe { CreateDirectoryW(w.as_ptr(), std::ptr::null()) } != 0 {
            return Ok(path);
        }
        let code = unsafe { GetLastError() };
        if code != ERROR_ALREADY_EXISTS {
            return Err(error_text(code));
        }
    }
    Err(tr!("無法決定新資料夾名稱。", "Couldn't pick a name for the new folder.", "新しいフォルダーの名前を決定できませんでした。").into())
}

/// 資料夾裡什麼都沒有（讀不到時當成有東西）
pub fn dir_is_empty(path: &str) -> bool {
    std::fs::read_dir(paths::to_long_path(path)).is_ok_and(|mut d| d.next().is_none())
}

/// 直接刪掉剛新增的項目（不進資源回收筒）。資料夾只刪空的。
pub fn delete_new(path: &str, is_dir: bool) -> Result<(), String> {
    let p = paths::to_long_path(path);
    let done = if is_dir { std::fs::remove_dir(p) } else { std::fs::remove_file(p) };
    done.map_err(|e| e.raw_os_error().map_or_else(|| e.to_string(), |c| error_text(c as u32)))
}

/// 刪掉空的資料夾（裡面還有東西就留著，回傳 false）
pub fn remove_empty_dir(path: &str) -> bool {
    std::fs::remove_dir(paths::to_long_path(path)).is_ok()
}

pub fn rename(from: &str, to: &str) -> Result<(), String> {
    let a = wide(&feather_core::paths::to_long_path(from));
    let b = wide(&feather_core::paths::to_long_path(to));
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        let code = unsafe { GetLastError() };
        Err(if code == ERROR_ALREADY_EXISTS || code == ERROR_ALREADY_EXISTS_FILE {
            tr!("相同名稱已存在。", "An item with that name already exists.", "その名前の項目はすでに存在します。").to_string()
        } else {
            error_text(code)
        })
    }
}

/// 批次重新命名（完整路徑的（來源, 目的地））：目標剛好是這批另一個項目原本的名稱時先改成暫時的名稱
/// （見 feather_core::batchrename::steps）。回傳每一項改好了沒有（失敗的附上原因）。
/// 改成暫時名稱之後失敗的，試著改回原本的名稱。
pub fn rename_all(pairs: &[(String, String)]) -> Vec<Result<(), String>> {
    let pid = std::process::id();
    let temp = |i: usize| {
        let dir = feather_core::paths::parent(&pairs[i].0).unwrap_or_default();
        feather_core::paths::join(&dir, &format!(".stillfeather-rename-{pid}-{i}"))
    };
    // 暫時的名稱屬於哪一項：先做成對照表（一次改幾千個又要經過暫時名稱時，逐一比對會讓畫面停很久）
    let temps: std::collections::HashMap<String, usize> = (0..pairs.len()).map(|i| (temp(i), i)).collect();
    let mut results: Vec<Result<(), String>> = vec![Err(String::new()); pairs.len()];
    // 改成暫時名稱失敗的，後面那一步就不做
    let mut failed = vec![false; pairs.len()];
    for (from, to, done) in feather_core::batchrename::steps(pairs, temp) {
        let index = done.or_else(|| temps.get(&to).copied());
        if index.is_some_and(|i| failed[i]) {
            continue;
        }
        match rename(&from, &to) {
            Ok(()) => {
                if let Some(i) = done {
                    results[i] = Ok(());
                }
            }
            Err(e) => {
                if let Some(i) = index {
                    failed[i] = true;
                    results[i] = Err(e);
                    // 卡在暫時的名稱：改回原本的
                    if done.is_some() && from == temp(i) {
                        let _ = rename(&from, &pairs[i].0);
                    }
                }
            }
        }
    }
    results
}

/// 路徑列執行程式、指令或網址（同 Win+R）：`file` 是完整路徑、不含路徑的指令（Windows 自己去 PATH、App Paths 找）
/// 或網址，`args` 是參數，`dir` 是工作資料夾。在 UAC 視窗按「否」不算錯誤。`pidl` 不是空的時開啟那個位置
/// （`shell:` 解析出來、不在檔案系統裡的位置，例如控制台），`file` 只用在錯誤訊息。
pub fn run(owner: HWND, file: &str, args: &str, dir: Option<&str>, pidl: *mut std::ffi::c_void) -> Result<(), String> {
    let f = wide(file);
    let a = wide(args);
    let d = dir.filter(|d| !d.is_empty()).map(wide);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_FLAG_NO_UI;
    info.hwnd = owner;
    if pidl.is_null() {
        info.lpFile = f.as_ptr();
        if !args.is_empty() {
            info.lpParameters = a.as_ptr();
        }
    } else {
        info.fMask |= SEE_MASK_IDLIST;
        info.lpIDList = pidl;
    }
    if let Some(d) = &d {
        info.lpDirectory = d.as_ptr();
    }
    info.nShow = SW_SHOWNORMAL;
    if unsafe { ShellExecuteExW(&mut info) } != 0 {
        return Ok(());
    }
    let code = unsafe { GetLastError() };
    Err(match code {
        // ERROR_CANCELLED：UAC 視窗按了「否」
        1223 => return Ok(()),
        2 | 3 => trf!(
            "找不到「{file}」。請確認名稱是否正確，再試一次。路徑列可以輸入資料夾、檔案、程式或指令（例如 cmd、notepad）。",
            "Couldn't find “{file}”. Make sure the name is right and try again. The path bar accepts folders, files, programs and commands (such as cmd or notepad).",
            "「{file}」が見つかりませんでした。名前が正しいか確認して、もう一度お試しください。パスバーには、フォルダー、ファイル、プログラム、コマンド（cmdやnotepadなど）を入力できます。"
        ),
        5 => trf!("無法執行「{file}」：拒絕存取。", "Couldn't run “{file}”: access denied.", "「{file}」を実行できませんでした：アクセスが拒否されました。"),
        // ERROR_NO_ASSOCIATION
        1155 => trf!("沒有可以開啟「{file}」的應用程式。", "No app is set up to open “{file}”.", "「{file}」を開くアプリが設定されていません。"),
        _ => trf!("無法執行「{file}」：{}", "Couldn't run “{file}”: {}", "「{file}」を実行できませんでした：{}", error_text(code)),
    })
}

/// 以系統關聯程式開啟檔案。
pub fn shell_open(owner: HWND, path: &str) -> Result<(), String> {
    let file = wide(path);
    let dir = feather_core::paths::parent(path).map(|d| wide(&d));
    let rc = unsafe {
        ShellExecuteW(
            owner,
            std::ptr::null(),
            file.as_ptr(),
            std::ptr::null(),
            dir.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null()),
            SW_SHOWNORMAL,
        )
    };
    if rc > 32 {
        Ok(())
    } else {
        Err(match rc {
            2 | 3 => tr!("找不到檔案。", "File not found.", "ファイルが見つかりません。").to_string(),
            5 => tr!("拒絕存取。", "Access denied.", "アクセスが拒否されました。").to_string(),
            31 => tr!("沒有可開啟這種檔案的應用程式。", "No app is associated with this type of file.", "この種類のファイルに関連付けられたアプリがありません。").to_string(),
            _ => last_error_text(),
        })
    }
}

/// 右鍵選單的「在這裡開啟 PowerShell 視窗」：在 `folder` 開一個 PowerShell（選哪一個與參數見 feather_core::terminal）。
/// 位置同時以工作目錄與參數指定；工作目錄不能用（路徑太長等）或啟動失敗時，只用參數再試一次。
pub fn open_powershell(owner: HWND, folder: &str) -> Result<(), String> {
    use feather_core::terminal;
    let env = |k: &str| std::env::var(k).ok();
    // Microsoft Store 版的 pwsh.exe 是應用程式執行別名：用不跟隨重新剖析點的方式檢查它在不在
    let exe = terminal::pick_powershell(env("ProgramFiles").as_deref(), env("LOCALAPPDATA").as_deref(), env("SystemRoot").as_deref(), |p| std::fs::symlink_metadata(p).is_ok());
    let file = wide(&exe);
    let params = wide(&terminal::powershell_args(folder));
    let dir = wide(folder);
    let launch = |with_dir: bool| -> bool {
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_FLAG_NO_UI;
        info.hwnd = owner;
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        if with_dir {
            info.lpDirectory = dir.as_ptr();
        }
        info.nShow = SW_SHOWNORMAL;
        unsafe { ShellExecuteExW(&mut info) != 0 }
    };
    if terminal::usable_as_working_dir(folder) && launch(true) {
        return Ok(());
    }
    if launch(false) {
        return Ok(());
    }
    let e = last_error_text();
    Err(trf!("無法開啟 PowerShell：{e}", "Couldn't open PowerShell: {e}", "PowerShellを開けませんでした：{e}"))
}

/// 好幾個項目合在一起的「內容」對話方塊（檔案總管多選時的那一個）：屬性勾選套用到全部。
/// 開不起來（例如手機上的項目）時回傳 false。
pub fn show_multi_properties(owner: HWND, paths: &[String]) -> bool {
    let Some(data) = super::dragdrop::data_object(owner, paths) else { return false };
    unsafe {
        let hr = SHMultiFileProperties(data, 0);
        super::shellmenu::release(data);
        hr >= 0
    }
}

/// 顯示 Windows 的「內容」對話方塊。
pub fn show_properties(owner: HWND, path: &str) {
    let verb = wide("properties");
    let file = wide(path);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_INVOKEIDLIST;
    info.hwnd = owner;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.nShow = SW_SHOW;
    // 手機和網路上的項目沒有路徑，用 PIDL
    let pidl = feather_core::paths::is_device_path(path).then(|| unsafe { super::device::pidl(path) }).flatten().or_else(|| unsafe { super::network::pidl(path) });
    if let Some(p) = pidl {
        info.fMask = SEE_MASK_INVOKEIDLIST | SEE_MASK_IDLIST;
        info.lpIDList = p;
        info.lpFile = std::ptr::null();
    }
    unsafe {
        ShellExecuteExW(&mut info);
        if let Some(p) = pidl {
            CoTaskMemFree(p);
        }
    }
}
