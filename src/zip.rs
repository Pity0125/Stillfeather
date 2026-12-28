//! 唯讀的 ZIP 讀取（Office Open XML 與 OpenDocument 文件都是 ZIP）。只用標準函式庫。
//!
//! 讀中央目錄找檔案，支援不壓縮與 DEFLATE；加密或 ZIP64 的檔案回傳錯誤。
//! 內容可以在記憶體裡，也可以直接從檔案讀（[`Zip::open_file`]：只讀用到的部分，文件多大都可以）。
//! 每個檔案解壓後的大小有上限（防止壓縮炸彈），任何不合法的輸入都回傳錯誤，不會 panic。

use crate::inflate;
use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

/// 從檔案讀時，中央目錄和單一項目壓縮後最多讀這麼多
const MAX_CHUNK: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    method: u16,
    flags: u16,
    compressed: usize,
    pub size: usize,
    offset: usize,
}

pub struct Zip<'a> {
    source: Source<'a>,
    entries: Vec<Entry>,
}

/// ZIP 的內容在哪裡
enum Source<'a> {
    Bytes(&'a [u8]),
    File(Mutex<File>, u64),
}

impl<'a> Source<'a> {
    fn len(&self) -> u64 {
        match self {
            Source::Bytes(b) => b.len() as u64,
            Source::File(_, len) => *len,
        }
    }

    /// 從 `offset` 起剛好 `len` 位元組；超出範圍（或讀不到）是 None
    fn read_at(&self, offset: u64, len: usize) -> Option<Cow<'a, [u8]>> {
        if offset.checked_add(len as u64)? > self.len() {
            return None;
        }
        match self {
            Source::Bytes(b) => {
                let start = usize::try_from(offset).ok()?;
                b.get(start..start + len).map(Cow::Borrowed)
            }
            Source::File(file, _) => {
                if len as u64 > MAX_CHUNK {
                    return None;
                }
                let mut file = file.lock().unwrap_or_else(|e| e.into_inner());
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buf = vec![0; len];
                file.read_exact(&mut buf).ok()?;
                Some(Cow::Owned(buf))
            }
        }
    }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(i)?, *b.get(i + 1)?, *b.get(i + 2)?, *b.get(i + 3)?]))
}

const EOCD: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
/// 舊版 Office（.doc／.xls／.ppt）與加密的 Office 文件都是 OLE 複合文件
pub const OLE_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

impl<'a> Zip<'a> {
    pub fn open(data: &'a [u8]) -> Result<Zip<'a>, String> {
        Zip::from_source(Source::Bytes(data))
    }

    /// 直接讀檔案：只讀中央目錄和之後用到的項目
    pub fn open_file(file: File) -> Result<Zip<'static>, String> {
        let len = file.metadata().map_err(|e| trf!("無法讀取：{e}", "Couldn't read: {e}", "読み取れませんでした：{e}"))?.len();
        Zip::from_source(Source::File(Mutex::new(file), len))
    }

    fn from_source(source: Source<'a>) -> Result<Zip<'a>, String> {
        let len = source.len();
        if source.read_at(0, OLE_SIGNATURE.len()).is_some_and(|h| h[..] == OLE_SIGNATURE) {
            return Err("ole".into());
        }
        // 中央目錄結尾記錄在檔案最後（後面可能有最多 65535 位元組的註解）
        let tail_len = len.min(22 + 65535);
        let tail = source.read_at(len - tail_len, tail_len as usize).ok_or(tr!("不是 ZIP 格式（找不到中央目錄）。", "Not a ZIP file (no central directory found).", "ZIPファイルではありません（セントラルディレクトリが見つかりません）。"))?;
        let e = (0..=tail.len().saturating_sub(22))
            .rev()
            .find(|&i| u32_at(&tail, i) == Some(EOCD))
            .ok_or(tr!("不是 ZIP 格式（找不到中央目錄）。", "Not a ZIP file (no central directory found).", "ZIPファイルではありません（セントラルディレクトリが見つかりません）。"))?;
        let count = u16_at(&tail, e + 10).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
        let cd_offset = u32_at(&tail, e + 16).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))?;
        if count == 0xFFFF || cd_offset == 0xFFFF_FFFF {
            return Err(tr!("不支援 ZIP64 格式的大型檔案。", "Large ZIP64 files aren't supported.", "大きなZIP64ファイルには対応していません。").into());
        }
        // 中央目錄在結尾記錄之前；從它的開頭讀到檔尾
        let cd_offset = u64::from(cd_offset);
        let directory = if count == 0 {
            Cow::Borrowed(&[][..])
        } else {
            len.checked_sub(cd_offset).and_then(|n| source.read_at(cd_offset, n as usize)).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))?
        };
        let data: &[u8] = &directory;
        let mut entries = Vec::with_capacity(count.min(10_000));
        let mut p = 0usize;
        for _ in 0..count.min(100_000) {
            if u32_at(data, p) != Some(CENTRAL) {
                return Err(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。").into());
            }
            let flags = u16_at(data, p + 8).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))?;
            let method = u16_at(data, p + 10).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))?;
            let compressed = u32_at(data, p + 20).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let size = u32_at(data, p + 24).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let name_len = u16_at(data, p + 28).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let extra_len = u16_at(data, p + 30).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let comment_len = u16_at(data, p + 32).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let offset = u32_at(data, p + 42).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))? as usize;
            let name = data.get(p + 46..p + 46 + name_len).ok_or(tr!("ZIP 中央目錄損壞。", "The ZIP central directory is damaged.", "ZIPのセントラルディレクトリが破損しています。"))?;
            entries.push(Entry { name: String::from_utf8_lossy(name).replace('\\', "/"), method, flags, compressed, size, offset });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(Zip { source, entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// 依名稱找檔案（先完全相同，再不分大小寫；開頭的 / 不算）
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let name = name.trim_start_matches('/');
        self.entries.iter().find(|e| e.name == name).or_else(|| self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// 讀出檔案內容；解壓後超過 `limit` 位元組回傳錯誤。
    pub fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> {
        let e = self.entry(name)?;
        if e.size > limit {
            return Err(tr!("文件內容過大。", "The document is too large.", "ドキュメントが大きすぎます。").into());
        }
        let raw = self.raw(e, e.compressed)?;
        match e.method {
            0 => Ok(raw.into_owned()),
            8 => inflate::inflate_with_hint(&raw, limit, e.size),
            m => Err(trf!("不支援的壓縮方式（{m}）。", "Unsupported compression method ({m}).", "サポートされていない圧縮方式です（{m}）。")),
        }
    }

    /// 讀成文字（UTF-8，去掉開頭的 BOM）
    pub fn read_string(&self, name: &str, limit: usize) -> Result<String, String> {
        let bytes = self.read(name, limit)?;
        Ok(to_text(bytes))
    }

    /// 只讀出前面 `max` 位元組（大型的 XML 只需要開頭）。回傳文字與是否完整；
    /// 從中間切斷時，最後一個不完整的字元會變成替代字元。
    pub fn read_string_prefix(&self, name: &str, max: usize) -> Result<(String, bool), String> {
        let e = self.entry(name)?;
        let (bytes, complete) = match e.method {
            // 沒壓縮的只讀要的那一段
            0 => (self.raw(e, e.compressed.min(max))?.into_owned(), e.compressed <= max),
            8 => inflate::inflate_prefix(&self.raw(e, e.compressed)?, max, e.size)?,
            m => return Err(trf!("不支援的壓縮方式（{m}）。", "Unsupported compression method ({m}).", "サポートされていない圧縮方式です（{m}）。")),
        };
        Ok((to_text(bytes), complete))
    }

    /// 依名稱找可以讀的項目
    fn entry(&self, name: &str) -> Result<&Entry, String> {
        let e = self.find(name).ok_or_else(|| trf!("文件裡缺少 {name}。", "{name} is missing from the document.", "{name} がドキュメントにありません。"))?;
        if e.flags & 1 != 0 {
            return Err(tr!("文件已加密。", "The document is encrypted.", "ドキュメントは暗号化されています。").into());
        }
        Ok(e)
    }

    /// 項目原始（壓縮過的）資料的前 `len` 位元組
    fn raw(&self, e: &Entry, len: usize) -> Result<Cow<'a, [u8]>, String> {
        let damaged = || -> String { tr!("ZIP 檔案資料損壞。", "The ZIP file data is damaged.", "ZIPファイルのデータが破損しています。").into() };
        let header = self.source.read_at(e.offset as u64, 30).ok_or_else(damaged)?;
        if u32_at(&header, 0) != Some(LOCAL) {
            return Err(damaged());
        }
        let name_len = u16_at(&header, 26).ok_or_else(damaged)? as u64;
        let extra_len = u16_at(&header, 28).ok_or_else(damaged)? as u64;
        let start = e.offset as u64 + 30 + name_len + extra_len;
        // 整段壓縮資料都要在檔案裡（只讀前面一段時也一樣）
        if start.checked_add(e.compressed as u64).is_none_or(|end| end > self.source.len()) {
            return Err(damaged());
        }
        self.source.read_at(start, len).ok_or_else(damaged)
    }
}

/// UTF-8 轉文字（不合法的位元組換成替代字元），去掉開頭的 BOM；已經是合法 UTF-8 時不複製
fn to_text(bytes: Vec<u8>) -> String {
    let s = String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    match s.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_string(),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stored_and_deflated_entries() {
        let data = include_bytes!("../testdata/sample.zip");
        let z = Zip::open(data).unwrap();
        assert_eq!(z.read_string("hello.txt", 1 << 20).unwrap(), "hello stored");
        let (head, complete) = z.read_string_prefix("dir/big.txt", 100).unwrap();
        assert!(!complete && head.starts_with("line 0 預覽\n") && head.len() <= 100);
        let (head, complete) = z.read_string_prefix("hello.txt", 5).unwrap();
        assert_eq!((head.as_str(), complete), ("hello", false));
        assert!(z.read_string_prefix("hello.txt", 100).unwrap().1);
        let big = z.read_string("dir/big.txt", 1 << 20).unwrap();
        assert!(big.starts_with("line 0 預覽\n") && big.lines().count() == 2000);
        assert_eq!(z.read_string("/DIR/BIG.TXT", 1 << 20).unwrap(), big);
        assert_eq!(z.read_string("中文名稱.xml", 1 << 20).unwrap(), "<a>甲乙丙</a>");
        assert!(z.read("missing.txt", 100).is_err());
        assert!(z.read("dir/big.txt", 100).is_err(), "超過上限");
        assert!(z.contains("dir/") || z.entries().iter().any(|e| e.name.starts_with("dir")));
    }

    #[test]
    fn reads_the_same_from_a_file() {
        let data = include_bytes!("../testdata/sample.zip");
        let path = std::env::temp_dir().join(format!("stillfeather-zip-test-{}.zip", std::process::id()));
        std::fs::write(&path, data).unwrap();
        let from_file = Zip::open_file(std::fs::File::open(&path).unwrap()).unwrap();
        let from_memory = Zip::open(data).unwrap();
        for e in from_memory.entries().to_vec() {
            assert_eq!(from_file.read(&e.name, 1 << 20), from_memory.read(&e.name, 1 << 20), "{}", e.name);
        }
        assert_eq!(from_file.read_string_prefix("hello.txt", 5).unwrap().0, "hello");
        std::fs::write(&path, b"not a zip").unwrap();
        assert!(Zip::open_file(std::fs::File::open(&path).unwrap()).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_non_zip_and_ole() {
        assert!(Zip::open(b"").is_err());
        assert!(Zip::open(b"hello world, not a zip").is_err());
        let mut ole = OLE_SIGNATURE.to_vec();
        ole.extend_from_slice(&[0; 600]);
        assert_eq!(Zip::open(&ole).err().as_deref(), Some("ole"));
    }

    #[test]
    fn corrupted_zip_never_panics() {
        let data = include_bytes!("../testdata/sample.zip").to_vec();
        let mut x: u32 = 99;
        for round in 0..400 {
            let mut d = data.clone();
            for _ in 0..(1 + round % 8) {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let i = (x as usize) % d.len();
                d[i] = (x >> 24) as u8;
            }
            if let Ok(z) = Zip::open(&d) {
                for e in z.entries().to_vec() {
                    let _ = z.read(&e.name, 1 << 20);
                }
            }
            let cut = (x as usize) % data.len();
            let _ = Zip::open(&data[..cut]);
        }
    }
}
