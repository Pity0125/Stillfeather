//! 圖片、影片與音樂的屬性欄：拍攝日期、尺寸、長度。
//!
//! 這些資料跟 Windows 要（`SHGetPropertyStoreFromParsingName`：System.Photo.DateTaken、
//! System.Image.HorizontalSize／VerticalSize 或 System.Video.FrameWidth／FrameHeight、System.Media.Duration；
//! 影片沒有拍攝日期時用 System.Media.DateEncoded）。讀取在子程序（本程式以 `--media-worker` 執行）：
//! 第三方的屬性處理程式（影片解碼器、RAW 相機格式…）當掉或卡住時只有子程序結束。
//! 這裡是和 Windows 無關的部分：哪些檔案要讀、顯示格式、排序用的值與工作程序的傳輸格式。

use crate::entry::Entry;
use crate::paths;

/// 讀取屬性的子程序參數
pub const WORKER_ARG: &str = "--media-worker";

/// 音樂（只有長度）
const AUDIO: &[&str] = &["mp3", "wav", "flac", "aac", "m4a", "ogg", "oga", "opus", "wma", "aif", "aiff", "ape", "alac", "mka"];

/// 一個檔案的屬性；讀不到的欄位是 0
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Media {
    /// 拍攝日期（FILETIME，UTC）
    pub taken: u64,
    /// 長度（100 奈秒）
    pub duration: u64,
    pub width: u32,
    pub height: u32,
}

impl Media {
    pub fn taken(&self) -> Option<u64> {
        (self.taken != 0).then_some(self.taken)
    }

    pub fn duration(&self) -> Option<u64> {
        (self.duration != 0).then_some(self.duration)
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        (self.width != 0 && self.height != 0).then_some((self.width, self.height))
    }

    /// 尺寸欄排序用：像素數，相同時比寬度
    pub fn pixels(&self) -> Option<(u64, u32)> {
        self.dimensions().map(|(w, h)| (w as u64 * h as u64, w))
    }
}

pub fn is_audio_ext(ext: &str) -> bool {
    AUDIO.contains(&ext)
}

/// 影片或音樂（有長度的檔案）
pub fn is_av_ext(ext: &str) -> bool {
    crate::thumbs::is_video_ext(ext) || is_audio_ext(ext)
}

/// 這個副檔名值得讀屬性：圖片、影片、音樂
pub fn wants_ext(ext: &str) -> bool {
    crate::thumbs::is_media_ext(ext) || is_audio_ext(ext)
}

pub fn wants(e: &Entry) -> bool {
    !e.is_dir && wants_ext(&paths::extension_lower(&e.name))
}

/// 尺寸欄：「4032 × 3024」
pub fn format_dimensions(m: &Media) -> String {
    match m.dimensions() {
        Some((w, h)) => format!("{w} × {h}"),
        None => String::new(),
    }
}

/// 長度欄：「0:42」「12:05」「1:02:03」（無條件捨去到秒，不到一秒算一秒）
pub fn format_duration(m: &Media) -> String {
    let Some(d) = m.duration() else { return String::new() };
    let secs = (d / 10_000_000).max(1);
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

// ---------------------------------------------------------------- 工作程序的傳輸格式
//
// 要求：一行「編號\t完整路徑」。回答：一行「編號\t拍攝日期\t長度\t寬\t高」（十進位，讀不到是 0）。

/// 路徑裡有換行或 Tab 的不送（檔名不能有這些字元，出現就是格式不對）
pub fn encode_request(id: u64, path: &str) -> Option<String> {
    if path.is_empty() || path.contains(['\n', '\r', '\t']) {
        return None;
    }
    Some(format!("{id}\t{path}\n"))
}

pub fn parse_request(line: &str) -> Option<(u64, &str)> {
    let (id, path) = line.trim_end_matches(['\r', '\n']).split_once('\t')?;
    let id = id.parse().ok()?;
    (!path.is_empty()).then_some((id, path))
}

pub fn encode_reply(id: u64, m: &Media) -> String {
    format!("{id}\t{}\t{}\t{}\t{}\n", m.taken, m.duration, m.width, m.height)
}

pub fn parse_reply(line: &str) -> Option<(u64, Media)> {
    let mut it = line.trim_end_matches(['\r', '\n']).split('\t');
    let id = it.next()?.parse().ok()?;
    let m = Media { taken: it.next()?.parse().ok()?, duration: it.next()?.parse().ok()?, width: it.next()?.parse().ok()?, height: it.next()?.parse().ok()? };
    it.next().is_none().then_some((id, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_files() {
        assert!(wants(&crate::entry::sample("IMG_0001.HEIC", false, 1, 0)));
        assert!(wants(&crate::entry::sample("clip.mp4", false, 1, 0)));
        assert!(wants(&crate::entry::sample("song.flac", false, 1, 0)));
        assert!(!wants(&crate::entry::sample("notes.txt", false, 1, 0)));
        assert!(!wants(&crate::entry::sample("photos.jpg", true, 0, 0)));
        assert!(is_av_ext("mov") && is_av_ext("mp3") && !is_av_ext("jpg"));
    }

    #[test]
    fn formats() {
        let m = Media { taken: 0, duration: 42 * 10_000_000 + 5_000_000, width: 4032, height: 3024 };
        assert_eq!(format_dimensions(&m), "4032 × 3024");
        assert_eq!(format_duration(&m), "0:42");
        assert_eq!(format_duration(&Media { duration: (3600 + 2 * 60 + 3) * 10_000_000, ..m }), "1:02:03");
        assert_eq!(format_duration(&Media { duration: 1, ..m }), "0:01");
        assert_eq!(format_duration(&Media { duration: 0, ..m }), "");
        assert_eq!(format_dimensions(&Media { width: 0, ..m }), "");
        assert_eq!(m.pixels(), Some((4032 * 3024, 4032)));
        assert_eq!(Media::default().taken(), None);
    }

    #[test]
    fn protocol_roundtrip() {
        let line = encode_request(7, r"C:\相片\IMG 1.jpg").unwrap();
        assert_eq!(parse_request(&line), Some((7, r"C:\相片\IMG 1.jpg")));
        assert_eq!(encode_request(1, "a\nb"), None);
        assert_eq!(encode_request(1, ""), None);
        let m = Media { taken: 133_000_000_000_000_000, duration: 5, width: 1920, height: 1080 };
        assert_eq!(parse_reply(&encode_reply(9, &m)), Some((9, m)));
        assert_eq!(parse_reply("9\t1\t2\t3"), None);
        assert_eq!(parse_reply("9\t1\t2\t3\t4\t5"), None);
        assert_eq!(parse_reply("x\t1\t2\t3\t4"), None);
    }
}
