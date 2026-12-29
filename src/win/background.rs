//! 自訂背景圖（Windows 這一邊）：存檔、讀圖。設定值與計算見 feather_core::background。

use super::app;
use super::sys::*;
use super::wic;
use feather_core::background::{self as core, Align, Look};
use feather_core::pastefile::Pixels;
use feather_core::paths;

/// 存下來的背景圖（在設定檔旁邊）
pub fn path() -> Result<String, String> {
    let settings = app::settings_path()?;
    let dir = paths::parent(&settings).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
    Ok(paths::join(&dir, core::FILE_NAME))
}

/// 存著的背景圖檔（沒有、太大或格式不對時是 None）
pub fn saved() -> Option<Vec<u8>> {
    read(&path().ok()?)
}

fn read(path: &str) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > core::MAX_BYTES as u64 {
        return None;
    }
    std::fs::read(path).ok().filter(|b| core::jpeg_size(b).is_some())
}

/// 真的能解碼（匯入時檢查）
pub fn decodable(bytes: &[u8]) -> bool {
    core::jpeg_size(bytes).is_some() && render(bytes, (64, 64), &Look::default()).is_ok()
}

/// 解碼並照設定裁成 `size` 大小、模糊好的像素（0xFFRRGGBB，由上而下）。要在有初始化 COM 的執行緒上呼叫
fn render(bytes: &[u8], size: (u32, u32), look: &Look) -> Result<Vec<u32>, String> {
    cover(bytes, size, look.align)
}

fn cover(bytes: &[u8], size: (u32, u32), align: Align) -> Result<Vec<u32>, String> {
    wic::decode_region(bytes, |w, h| {
        let c = core::cover((w, h), size, align)?;
        Some(wic::Region { scaled: (c.width, c.height), at: (c.x, c.y), size })
    })
}

/// 使用者選的圖片變成要存的 JPEG：在另一個程序解碼（第三方的解碼器出錯也不影響），縮到長邊 `MAX_EDGE` 以內。
/// GIF 只有第 1 幀。要在有初始化 COM 的執行緒上呼叫
pub fn prepare(source: &str) -> Result<Vec<u8>, String> {
    let img = super::preview::decode_image(source, core::MAX_EDGE as i32)?;
    let (mut w, mut h, mut pixels) = (img.width as usize, img.height as usize, img.pixels);
    core::flatten(&mut pixels);
    let failed = || tr!("無法儲存這張圖片。", "Couldn't save this picture.", "この画像を保存できませんでした。").to_string();
    let tmp = std::env::temp_dir().join(format!("Stillfeather-background-{}-{}.jpg", std::process::id(), unsafe { GetTickCount64() }));
    let tmp = tmp.to_string_lossy();
    // 解碼出來比要求的大，或很雜的圖存起來太大：長寬減半再試
    let result = (0..4).find_map(|_| {
        if w.max(h) <= core::MAX_EDGE as usize {
            let bgra = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            if let Err(e) = wic::save_jpeg(&tmp, &Pixels { width: w as u32, height: h as u32, bgra, alpha: false }) {
                return Some(Err(e));
            }
            if let Some(bytes) = read(&tmp) {
                return Some(Ok(bytes));
            }
        }
        (pixels, w, h) = core::halve(&pixels, w, h);
        None
    });
    let _ = std::fs::remove_file(&*tmp);
    result.unwrap_or_else(|| Err(failed()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_round_trip() {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
        }
        // 左半紅、右半藍
        let (w, h) = (64u32, 32u32);
        let bgra = (0..w * h).flat_map(|i| if i % w < w / 2 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect();
        let file = std::env::temp_dir().join(format!("stillfeather-background-test-{}.jpg", std::process::id()));
        let file = file.to_string_lossy();
        wic::save_jpeg(&file, &Pixels { width: w, height: h, bgra, alpha: false }).unwrap();
        let bytes = read(&file).unwrap();
        std::fs::remove_file(&*file).unwrap();
        assert_eq!(core::jpeg_size(&bytes), Some((w, h)));
        assert!(decodable(&bytes));
        assert!(!decodable(&bytes[..bytes.len() / 8]) && !decodable(b"nope"));
        // 正方形的視窗：靠左看到紅的、靠右看到藍的
        let at = |x| cover(&bytes, (8, 8), Align { x, y: 1 }).unwrap()[8 * 4 + 4];
        let (left, right) = (at(0), at(2));
        assert!(left & 0xFF < 60 && (left >> 16) & 0xFF > 200, "{left:x}");
        assert!(right & 0xFF > 200 && (right >> 16) & 0xFF < 60, "{right:x}");
    }
}
