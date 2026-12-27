//! 剪貼簿：檔案清單（CF_HDROP + Preferred DropEffect，與檔案總管互通）與純文字；
//! 沒有檔案時可以貼成檔案的圖片與文字（見 [`content`]）。

use super::sys::*;
use super::util::*;
use std::ffi::c_void;

struct Clipboard;

impl Clipboard {
    /// 其他程式可能暫時占用剪貼簿，短暫重試。
    fn open(owner: HWND) -> Result<Clipboard, String> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Clipboard);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(tr!("剪貼簿正被其他程式使用，請稍後再試。", "The clipboard is being used by another program. Try again later.", "クリップボードは別のプログラムで使用されています。後でもう一度お試しください。").into())
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

unsafe fn global_from_bytes(bytes: &[u8]) -> Result<HGLOBAL, String> {
    let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1));
    if h == 0 {
        return Err(tr!("記憶體不足。", "Out of memory.", "メモリが不足しています。").into());
    }
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() {
        GlobalFree(h);
        return Err(tr!("記憶體不足。", "Out of memory.", "メモリが不足しています。").into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    GlobalUnlock(h);
    Ok(h)
}

unsafe fn put(format: u32, bytes: &[u8]) -> Result<(), String> {
    let h = global_from_bytes(bytes)?;
    if SetClipboardData(format, h) == 0 {
        GlobalFree(h);
        return Err(last_error_text());
    }
    Ok(())
}

fn drop_effect_format() -> u32 {
    let name = wide("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

pub fn set_text(owner: HWND, text: &str) -> Result<(), String> {
    let _cb = Clipboard::open(owner)?;
    let bytes: Vec<u8> = wide(text).iter().flat_map(|u| u.to_le_bytes()).collect();
    unsafe {
        EmptyClipboard();
        put(CF_UNICODETEXT, &bytes)
    }
}

pub fn set_files(owner: HWND, paths: &[String], cut: bool) -> Result<(), String> {
    let _cb = Clipboard::open(owner)?;
    let header = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, pt: POINT::default(), fNC: 0, fWide: 1 };
    let mut bytes: Vec<u8> = Vec::new();
    let hp = &header as *const DROPFILES as *const u8;
    bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(hp, std::mem::size_of::<DROPFILES>()) });
    for p in paths {
        for u in p.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
    }
    bytes.extend_from_slice(&[0, 0]);
    let effect: u32 = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
    unsafe {
        EmptyClipboard();
        put(CF_HDROP, &bytes)?;
        put(drop_effect_format(), &effect.to_le_bytes())?;
    }
    Ok(())
}

/// 「剪下」的檔案貼上（移動）之後：剪貼簿若還是同一批剪下的檔案就清空，與檔案總管相同。
/// 否則再按一次貼上會對已經搬走的來源再移動一次，每一項都失敗。
pub fn clear_cut_files(owner: HWND, moved: &[String]) {
    let Ok(Some((files, true))) = get_files(owner) else { return };
    if !feather_core::paths::same_path_set(&files, moved) {
        return;
    }
    if let Ok(_cb) = Clipboard::open(owner) {
        unsafe {
            EmptyClipboard();
        }
    }
}

/// 剪貼簿裡「剪下」的檔案（清單上淡一點）；複製的、沒有檔案的是空的
pub fn cut_files(owner: HWND) -> Vec<String> {
    if !has_files() || unsafe { IsClipboardFormatAvailable(drop_effect_format()) } == 0 {
        return Vec::new();
    }
    match get_files(owner) {
        Ok(Some((files, true))) => files,
        _ => Vec::new(),
    }
}

/// 手機上的項目沒有檔案路徑：放殼層的資料物件（檔案總管也貼得上）
pub fn set_shell_items(owner: HWND, paths: &[String], cut: bool) -> Result<(), String> {
    let failed = || tr!("無法把手機上的項目放到剪貼簿。", "Couldn't put the items from the device on the clipboard.", "デバイスの項目をクリップボードに配置できませんでした。").to_string();
    let data = super::dragdrop::data_object(owner, paths).ok_or_else(failed)?;
    unsafe {
        super::dragdrop::set_dword(data, drop_effect_format(), if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY });
        let hr = OleSetClipboard(data);
        super::shellmenu::release(data);
        if hr < 0 {
            return Err(failed());
        }
    }
    Ok(())
}

fn shell_items_format() -> u32 {
    let name = wide("Shell IDList Array");
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

/// 剪貼簿裡沒有檔案路徑、但有殼層項目（在手機等虛擬資料夾裡複製的）
pub fn has_shell_items() -> bool {
    !has_files() && unsafe { IsClipboardFormatAvailable(shell_items_format()) } != 0
}

/// 剪貼簿裡的殼層項目（PIDL）和是不是「剪下」
pub fn shell_items() -> Option<(Vec<Vec<u8>>, bool)> {
    if !has_shell_items() {
        return None;
    }
    unsafe {
        let mut data: *mut c_void = std::ptr::null_mut();
        if OleGetClipboard(&mut data) < 0 || data.is_null() {
            return None;
        }
        let items = super::device::items_from_data(data);
        let moving = super::dragdrop::get_dword(data, drop_effect_format()).is_some_and(|e| e & DROPEFFECT_MOVE != 0);
        super::shellmenu::release(data);
        (!items.is_empty()).then_some((items, moving))
    }
}

pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP) != 0 }
}

/// 讀取剪貼簿中的檔案清單；第二個值表示是否為「剪下」（移動）。
pub fn get_files(owner: HWND) -> Result<Option<(Vec<String>, bool)>, String> {
    if !has_files() {
        return Ok(None);
    }
    let _cb = Clipboard::open(owner)?;
    unsafe {
        let h = GetClipboardData(CF_HDROP);
        if h == 0 {
            return Ok(None);
        }
        // 注意：剪貼簿擁有這個 HDROP，不可呼叫 DragFinish。
        let count = DragQueryFileW(h, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
        let mut files = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0);
            let mut buf = vec![0u16; len as usize + 1];
            DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32);
            files.push(from_wide(&buf));
        }
        let mut moving = false;
        let he = GetClipboardData(drop_effect_format());
        if he != 0 && GlobalSize(he) >= 4 {
            let p = GlobalLock(he) as *const c_void as *const u32;
            if !p.is_null() {
                moving = std::ptr::read_unaligned(p) & DROPEFFECT_MOVE != 0;
                GlobalUnlock(he);
            }
        }
        Ok(Some((files, moving)))
    }
}

const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
/// 單一張圖最多讀多大（32768×32768 的上限之內也可能很大；超過就不貼）
const MAX_IMAGE_BYTES: usize = 512 * 1024 * 1024;
/// 文字最多讀多少（UTF-16 字元）
const MAX_TEXT_CHARS: usize = 64 * 1024 * 1024;

/// 「PNG」格式（截圖工具、瀏覽器、小畫家複製圖片時放的；有透明度，直接存就是 PNG 檔）
fn png_format() -> u32 {
    let name = wide("PNG");
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}

/// 剪貼簿裡可以貼成檔案的內容
pub enum Content {
    /// PNG 檔的內容（直接寫入）
    Png(Vec<u8>),
    /// 裝置無關點陣圖（CF_DIB／CF_DIBV5：資訊標頭加像素；要用 WIC 編碼成 PNG）
    Dib(Vec<u8>),
    Text(String),
}

/// 剪貼簿有沒有可以貼成檔案的圖片或文字（「貼上」按鈕能不能按；不開啟剪貼簿，很快）
pub fn has_content() -> bool {
    available(png_format()) || available(CF_DIBV5) || available(CF_DIB) || available(CF_UNICODETEXT)
}

/// 剪貼簿裡會貼成哪一種：有 PNG 就是圖片；只有點陣圖時，同時有文字就當文字（Word、Excel 複製文字或儲存格時
/// 也會附上一張點陣圖，那時要的是文字），沒有文字才是圖片（按 PrtScn 的截圖）。
fn prefers_image() -> bool {
    available(png_format()) || ((available(CF_DIBV5) || available(CF_DIB)) && !available(CF_UNICODETEXT))
}

unsafe fn global_bytes(h: HANDLE, limit: usize) -> Option<Vec<u8>> {
    if h == 0 {
        return None;
    }
    let size = GlobalSize(h);
    if size == 0 || size > limit {
        return None;
    }
    let p = GlobalLock(h) as *const u8;
    if p.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(p, size).to_vec();
    GlobalUnlock(h);
    Some(v)
}

/// 讀出剪貼簿裡可以貼成檔案的內容（沒有時是 None）
pub fn content(owner: HWND) -> Result<Option<Content>, String> {
    if !has_content() {
        return Ok(None);
    }
    let image = prefers_image();
    let _cb = Clipboard::open(owner)?;
    unsafe {
        if image {
            let png = png_format();
            if available(png) {
                if let Some(bytes) = global_bytes(GetClipboardData(png), MAX_IMAGE_BYTES).filter(|b| b.starts_with(b"\x89PNG\r\n\x1a\n")) {
                    return Ok(Some(Content::Png(bytes)));
                }
            }
            for format in [CF_DIBV5, CF_DIB] {
                if available(format) {
                    if let Some(bytes) = global_bytes(GetClipboardData(format), MAX_IMAGE_BYTES) {
                        return Ok(Some(Content::Dib(bytes)));
                    }
                }
            }
        }
        if available(CF_UNICODETEXT) {
            if let Some(bytes) = global_bytes(GetClipboardData(CF_UNICODETEXT), MAX_TEXT_CHARS * 2) {
                let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
                let text = String::from_utf16_lossy(&units);
                if !text.trim().is_empty() {
                    return Ok(Some(Content::Text(text)));
                }
            }
        }
    }
    Ok(None)
}
