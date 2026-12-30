//! 自訂的位置圖示：讀、寫設定檔旁邊的圖片資料夾，縮成要的大小畫出來。種類與檔案格式見 [`core`]。
//!
//! 關著的時候不碰任何檔案；開著時，某一種位置第一次畫到才讀它的圖，之後只留縮好的圖示。
//! 設定裡選好、還沒儲存的圖片放在草稿裡（[`set_draft`]），蓋過存著的檔案，主視窗才能先看到效果。

use super::app;
use super::icons;
use super::sys::*;
use feather_core::brand::{self, Logo};
use feather_core::customicons::{self as core, Pictures, KINDS};
use feather_core::paths;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::SystemTime;

/// 設定視窗裡改了、還沒寫進資料夾的：種類 → 新的圖片，或 None（還原）
pub type Changes = BTreeMap<&'static str, Option<Logo>>;

/// 檔案的大小與修改時間（沒有這個檔是 None）
type Stamp = Option<(u64, SystemTime)>;

/// 圖示與它的寬、高（這一種沒有可用的圖時，圖示是 0）
type Sized = (HICON, i32, i32);

/// 快取的圖示最多幾個（拉動圖示大小時每個大小都會做一份）
const MAX_ICONS: usize = 256;

#[derive(Default)]
struct Store {
    draft: Changes,
    /// 讀過的檔案當時的樣子（[`refresh`] 用來看有沒有換過）
    files: HashMap<&'static str, Stamp>,
    icons: HashMap<(&'static str, i32), Sized>,
}

impl Store {
    fn forget(&mut self, kind: &str) {
        self.icons.retain(|(k, _), (icon, ..)| {
            if *k == kind {
                destroy(*icon);
            }
            *k != kind
        });
    }
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

fn destroy(icon: HICON) {
    if icon != 0 {
        unsafe {
            DestroyIcon(icon);
        }
    }
}

fn dir() -> Result<String, String> {
    let settings = app::settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, core::DIR_NAME))
}

fn path(kind: &str) -> Result<String, String> {
    Ok(paths::join(&dir()?, &core::file_name(kind)))
}

fn stamp(kind: &str) -> Stamp {
    let m = std::fs::metadata(path(kind).ok()?).ok()?;
    Some((m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)))
}

fn read(kind: &str) -> Option<Vec<u8>> {
    let path = path(kind).ok()?;
    if std::fs::metadata(&path).ok()?.len() > core::MAX_FILE_BYTES as u64 {
        return None;
    }
    std::fs::read(path).ok().filter(|b| core::decode(b).is_some())
}

/// 存著的圖（壞掉的略過），`changes` 蓋過去
pub fn pictures(changes: &Changes) -> Pictures {
    KINDS
        .iter()
        .filter_map(|kind| {
            let bytes = match changes.get(kind) {
                Some(new) => new.as_ref().map(Logo::encode),
                None => read(kind),
            };
            Some((*kind, bytes?))
        })
        .collect()
}

/// 把一張圖片（任何看得懂的格式）縮成可以存的大小。在另一個程序解碼，第三方的解碼器出錯也不影響
pub fn from_picture(source: &str) -> Result<Logo, String> {
    let img = super::preview::decode_image(source, core::MAX_EDGE as i32)?;
    let logo = Logo::from_decoded(img.width as u32, img.height as u32, img.pixels).filter(|l| l.width <= core::MAX_EDGE && l.height <= core::MAX_EDGE);
    logo.ok_or_else(|| tr!("圖片的大小不對。", "The picture has an invalid size.", "画像のサイズが無効です。").to_string())
}

/// 把設定裡改的寫進資料夾。有一張寫不進去時其他的照樣寫，最後回傳第一個錯誤
pub fn save(changes: &Changes) -> Result<(), String> {
    let results: Vec<_> = changes.iter().map(|(kind, new)| write(kind, new.as_ref().map(Logo::encode).as_deref())).collect();
    results.into_iter().collect()
}

/// 整套換成 `pictures`（匯入設定）：裡面沒有的種類還原
pub fn replace_all(pictures: &Pictures) -> Result<(), String> {
    KINDS.iter().try_for_each(|kind| write(kind, pictures.get(kind).map(Vec::as_slice)))
}

fn write(kind: &str, bytes: Option<&[u8]>) -> Result<(), String> {
    let path = path(kind)?;
    match bytes {
        Some(bytes) => {
            std::fs::create_dir_all(dir()?).map_err(|e| e.to_string())?;
            app::write_atomic_bytes(&path, bytes)
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        },
    }
}

/// 換成這一份草稿（空的就是照存著的檔案）
pub fn set_draft(changes: Changes) {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let touched: Vec<_> = s.draft.keys().chain(changes.keys()).copied().collect();
        touched.iter().for_each(|k| s.forget(k));
        s.draft = changes;
    });
}

/// 設定重新套用時：檔案換過的種類下次畫的時候重讀（可能是另一個視窗改的）。回傳有沒有換過
pub fn refresh() -> bool {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let changed: Vec<_> = s.files.iter().filter(|(k, old)| stamp(k) != **old).map(|(k, _)| *k).collect();
        for kind in &changed {
            s.files.remove(kind);
            s.forget(kind);
        }
        !changed.is_empty()
    })
}

/// 這一種有沒有可以用的圖。`px`：接著要畫的大小
pub fn has(kind: &'static str, px: i32) -> bool {
    STORE.with(|s| sized(&mut s.borrow_mut(), kind, px).0 != 0)
}

/// 在 `area` 中央畫這一種的圖，最長邊 `px`，保持比例。沒有換過（或圖壞了）時回傳 false
pub unsafe fn draw(hdc: HDC, area: &RECT, kind: &'static str, px: i32) -> bool {
    let (icon, w, h) = STORE.with(|s| sized(&mut s.borrow_mut(), kind, px));
    if icon == 0 {
        return false;
    }
    let x = area.left + (area.width() - w) / 2;
    let y = area.top + (area.height() - h) / 2;
    DrawIconEx(hdc, x, y, icon, w, h, 0, 0, DI_NORMAL) != 0
}

fn sized(s: &mut Store, kind: &'static str, px: i32) -> Sized {
    if let Some(found) = s.icons.get(&(kind, px)) {
        return *found;
    }
    let made = match s.draft.get(kind) {
        Some(new) => new.as_ref().map(|l| make(l, px)),
        None => {
            let now = *s.files.entry(kind).or_insert_with(|| stamp(kind));
            now.and_then(|_| read(kind)).and_then(|b| core::decode(&b)).map(|l| make(&l, px))
        }
    }
    .unwrap_or((0, 0, 0));
    if s.icons.len() >= MAX_ICONS {
        s.icons.drain().for_each(|(_, (icon, ..))| destroy(icon));
    }
    s.icons.insert((kind, px), made);
    made
}

fn make(logo: &Logo, px: i32) -> Sized {
    let (w, h) = brand::Logo::fit(logo, px, px);
    (icons::logo_icon(logo, w, h), w, h)
}
