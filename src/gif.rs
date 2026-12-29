//! GIF 動畫解碼：快速預覽與預覽窗格播放用。
//!
//! 一次只解一格，記憶體裡只有壓縮的原始資料和目前的畫面，格數多的動畫也不會變大。
//! 只處理動畫（兩格以上）；單張的 GIF 照一般圖片由 Windows 解碼。

/// 畫面最多幾個像素（2048 × 2048）。更大的不播動畫，每一格解起來太久
pub const MAX_PIXELS: usize = 1 << 22;

/// 格的延遲不到 20 毫秒時用的值（和瀏覽器一樣）
const DEFAULT_DELAY_MS: u32 = 100;

/// 畫完這一格之後要怎麼收拾
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dispose {
    Keep,
    Background,
    Previous,
}

#[derive(Clone, Copy)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

#[derive(Clone)]
pub struct Player {
    data: Vec<u8>,
    /// 第一個區塊的位置（全域色盤之後）
    start: usize,
    pos: usize,
    width: usize,
    height: usize,
    global: Vec<u32>,
    /// BGRA（0xAARRGGBB），由上而下；透明的地方是 0
    canvas: Vec<u32>,
    /// 上一格畫完還沒做的收拾
    pending: Option<(Dispose, Area)>,
    saved: Vec<u32>,
}

fn u16_at(data: &[u8], pos: usize) -> Option<usize> {
    Some(u16::from_le_bytes([*data.get(pos)?, *data.get(pos + 1)?]) as usize)
}

/// 色盤（`flags` 的最高位元表示有色盤，低三位元是大小）。回傳色盤與讀了幾個位元組
fn palette(data: &[u8], pos: usize, flags: u8) -> Option<(Vec<u32>, usize)> {
    if flags & 0x80 == 0 {
        return Some((Vec::new(), 0));
    }
    let len = 3 * (2usize << (flags & 7));
    let colors = data.get(pos..pos + len)?.chunks_exact(3).map(|c| 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect();
    Some((colors, len))
}

/// 跳過一串子區塊，回傳結尾（長度 0 的那一個）之後的位置
fn skip_blocks(data: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let len = *data.get(pos)? as usize;
        pos += 1 + len;
        if len == 0 {
            return Some(pos);
        }
    }
}

/// 有幾格（數到 `limit` 就停）。只跳過區塊，不解壓縮
fn count_frames(data: &[u8], mut pos: usize, limit: usize) -> usize {
    let mut frames = 0;
    while frames < limit {
        match data.get(pos) {
            Some(0x21) => match skip_blocks(data, pos + 2) {
                Some(p) => pos = p,
                None => break,
            },
            Some(0x2C) => {
                let Some(&flags) = data.get(pos + 9) else { break };
                let table = if flags & 0x80 != 0 { 3 * (2usize << (flags & 7)) } else { 0 };
                // 描述（10）＋色盤＋最小碼長（1）之後是影像資料；資料不完整的最後一格也算一格
                if data.len() <= pos + 10 + table + 1 {
                    break;
                }
                frames += 1;
                match skip_blocks(data, pos + 10 + table + 1) {
                    Some(p) => pos = p,
                    None => break,
                }
            }
            _ => break,
        }
    }
    frames
}

/// 解 GIF 的 LZW，最多 `count` 個色盤索引；資料壞掉或提早結束時回傳已經解出來的部分
fn lzw(min_bits: u8, data: &[u8], count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(count);
    if !(1..=11).contains(&min_bits) {
        return out;
    }
    let clear = 1usize << min_bits;
    let end = clear + 1;
    let mut prefix = [0u16; 4096];
    let mut suffix = [0u8; 4096];
    let mut stack = [0u8; 4096];
    let (mut size, mut next) = (min_bits as u32 + 1, end + 1);
    let (mut bits, mut have) = (0u32, 0u32);
    let mut previous: Option<(usize, u8)> = None; // （上一個碼, 它的第一個字元）
    let mut bytes = data.iter();
    while out.len() < count {
        while have < size {
            let Some(&b) = bytes.next() else { return out };
            bits |= (b as u32) << have;
            have += 8;
        }
        let code = (bits & ((1 << size) - 1)) as usize;
        bits >>= size;
        have -= size;
        if code == clear {
            (size, next) = (min_bits as u32 + 1, end + 1);
            previous = None;
            continue;
        }
        if code == end || code > next || (code == next && previous.is_none()) {
            break;
        }
        // 展開成字串（倒著放進堆疊）
        let mut depth = 0;
        let mut c = code;
        if code == next {
            stack[0] = previous.map_or(0, |p| p.1);
            depth = 1;
            c = previous.map_or(0, |p| p.0);
        }
        while c > end && depth < stack.len() - 1 {
            stack[depth] = suffix[c];
            depth += 1;
            c = prefix[c] as usize;
        }
        let first = c as u8;
        stack[depth] = first;
        depth += 1;
        if let Some((p, _)) = previous {
            if next < 4096 {
                prefix[next] = p as u16;
                suffix[next] = first;
                next += 1;
                if next == 1 << size && size < 12 {
                    size += 1;
                }
            }
        }
        previous = Some((code, first));
        let take = depth.min(count - out.len());
        out.extend(stack[..depth].iter().rev().take(take));
    }
    out
}

impl Player {
    /// 是動畫 GIF（兩格以上、大小在上限內）才回傳
    pub fn open(data: Vec<u8>) -> Option<Player> {
        if data.get(..6).is_none_or(|h| h != b"GIF87a" && h != b"GIF89a") {
            return None;
        }
        let (width, height) = (u16_at(&data, 6)?, u16_at(&data, 8)?);
        if width == 0 || height == 0 || width * height > MAX_PIXELS {
            return None;
        }
        let (global, len) = palette(&data, 13, *data.get(10)?)?;
        let start = 13 + len;
        if count_frames(&data, start, 2) < 2 {
            return None;
        }
        Some(Player { data, start, pos: start, width, height, global, canvas: vec![0; width * height], pending: None, saved: Vec::new() })
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width as i32, self.height as i32)
    }

    /// 目前的畫面
    pub fn pixels(&self) -> &[u32] {
        &self.canvas
    }

    /// 畫上下一格（最後一格之後從頭開始），回傳這一格要停多少毫秒。整個檔案一格都畫不出來是 `None`
    pub fn advance(&mut self) -> Option<u32> {
        if let Some(delay) = self.frame() {
            return Some(delay);
        }
        self.pos = self.start;
        self.pending = None;
        self.canvas.fill(0);
        self.frame()
    }

    /// 從目前位置讀到下一格並畫上去；沒有下一格是 `None`
    fn frame(&mut self) -> Option<u32> {
        let (mut delay, mut dispose, mut transparent) = (0, Dispose::Keep, None);
        loop {
            match *self.data.get(self.pos)? {
                0x21 => {
                    // 圖形控制區塊：下一格的延遲、透明色和收拾方式
                    if self.data.get(self.pos + 1) == Some(&0xF9) && self.data.get(self.pos + 2) == Some(&4) {
                        let flags = *self.data.get(self.pos + 3)?;
                        delay = u16_at(&self.data, self.pos + 4)? as u32 * 10;
                        transparent = (flags & 1 != 0).then_some(*self.data.get(self.pos + 6)?);
                        dispose = match (flags >> 2) & 7 {
                            2 => Dispose::Background,
                            3 => Dispose::Previous,
                            _ => Dispose::Keep,
                        };
                    }
                    self.pos = skip_blocks(&self.data, self.pos + 2)?;
                }
                0x2C => break,
                _ => return None,
            }
        }
        let p = self.pos;
        let area = Area { x: u16_at(&self.data, p + 1)?, y: u16_at(&self.data, p + 3)?, w: u16_at(&self.data, p + 5)?, h: u16_at(&self.data, p + 7)? };
        let flags = *self.data.get(p + 9)?;
        let (local, len) = palette(&self.data, p + 10, flags)?;
        let min_bits = *self.data.get(p + 10 + len)?;
        let mut pos = p + 10 + len + 1;
        let mut packed = Vec::new();
        while let Some(&n) = self.data.get(pos) {
            pos += 1;
            if n == 0 {
                break;
            }
            let end = (pos + n as usize).min(self.data.len());
            packed.extend_from_slice(&self.data[pos..end]);
            pos = end;
        }
        self.pos = pos;
        if area.w * area.h > MAX_PIXELS {
            return None;
        }
        self.tidy();
        if dispose == Dispose::Previous {
            self.saved.clone_from(&self.canvas);
        }
        self.pending = Some((dispose, area));
        let indices = lzw(min_bits, &packed, area.w * area.h);
        let colors = if local.is_empty() { &self.global } else { &local };
        // 交錯的影像依序給第 0、8、16…、4、12…、2、6…、1、3… 列
        let rows: Vec<usize> = if flags & 0x40 != 0 {
            [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(from, step)| (from..area.h).step_by(step)).collect()
        } else {
            (0..area.h).collect()
        };
        for (line, &row) in indices.chunks(area.w.max(1)).zip(&rows) {
            let y = area.y + row;
            if y >= self.height {
                continue;
            }
            for (x, &index) in (area.x..self.width).zip(line) {
                if transparent != Some(index) {
                    if let Some(&c) = colors.get(index as usize) {
                        self.canvas[y * self.width + x] = c;
                    }
                }
            }
        }
        Some(if delay < 20 { DEFAULT_DELAY_MS } else { delay })
    }

    /// 上一格要求的收拾：清掉它的範圍，或回到畫它之前的畫面
    fn tidy(&mut self) {
        let Some((dispose, area)) = self.pending.take() else { return };
        match dispose {
            Dispose::Keep => {}
            Dispose::Background => {
                for y in area.y..(area.y + area.h).min(self.height) {
                    let row = y * self.width;
                    self.canvas[row + area.x.min(self.width)..row + (area.x + area.w).min(self.width)].fill(0);
                }
            }
            Dispose::Previous => {
                if self.saved.len() == self.canvas.len() {
                    self.canvas.copy_from_slice(&self.saved);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u32 = 0xFFFF_0000;
    const GREEN: u32 = 0xFF00_FF00;
    const BLUE: u32 = 0xFF00_00FF;

    struct Frame {
        area: (u16, u16, u16, u16),
        pixels: Vec<u8>,
        delay_cs: u16,
        dispose: u8,
        transparent: Option<u8>,
        interlaced: bool,
    }

    fn frame(area: (u16, u16, u16, u16), pixels: &[u8]) -> Frame {
        Frame { area, pixels: pixels.to_vec(), delay_cs: 5, dispose: 1, transparent: None, interlaced: false }
    }

    /// 不做壓縮的 LZW：每個像素前放一個清除碼，碼長固定是 3
    fn encode(pixels: &[u8]) -> Vec<u8> {
        let codes: Vec<u32> = pixels.iter().flat_map(|&p| [4, p as u32]).chain([5]).collect();
        let (mut out, mut bits, mut have) = (Vec::new(), 0u32, 0);
        for c in codes {
            bits |= c << have;
            have += 3;
            while have >= 8 {
                out.push(bits as u8);
                bits >>= 8;
                have -= 8;
            }
        }
        if have > 0 {
            out.push(bits as u8);
        }
        out
    }

    /// 色盤：0 紅、1 綠、2 藍、3 黑
    fn gif(width: u16, height: u16, frames: &[Frame]) -> Vec<u8> {
        let mut v = b"GIF89a".to_vec();
        v.extend(width.to_le_bytes());
        v.extend(height.to_le_bytes());
        v.extend([0x81, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
        v.extend([0x21, 0xFF, 11]);
        v.extend(b"NETSCAPE2.0");
        v.extend([3, 1, 0, 0, 0]);
        for f in frames {
            v.extend([0x21, 0xF9, 4, f.dispose << 2 | u8::from(f.transparent.is_some())]);
            v.extend(f.delay_cs.to_le_bytes());
            v.extend([f.transparent.unwrap_or(0), 0, 0x2C]);
            for n in [f.area.0, f.area.1, f.area.2, f.area.3] {
                v.extend(n.to_le_bytes());
            }
            v.extend([if f.interlaced { 0x40 } else { 0 }, 2]);
            let data = encode(&f.pixels);
            for chunk in data.chunks(255) {
                v.push(chunk.len() as u8);
                v.extend(chunk);
            }
            v.push(0);
        }
        v.push(0x3B);
        v
    }

    #[test]
    fn plays_frames_in_order_and_loops() {
        let mut second = frame((1, 0, 1, 1), &[1]);
        second.delay_cs = 1;
        let mut p = Player::open(gif(2, 1, &[frame((0, 0, 2, 1), &[0, 0]), second])).unwrap();
        assert_eq!(p.size(), (2, 1));
        assert_eq!((p.advance(), p.pixels().to_vec()), (Some(50), vec![RED, RED]));
        // 太短的延遲用預設值；只畫自己的範圍
        assert_eq!((p.advance(), p.pixels().to_vec()), (Some(DEFAULT_DELAY_MS), vec![RED, GREEN]));
        assert_eq!((p.advance(), p.pixels().to_vec()), (Some(50), vec![RED, RED]));
    }

    #[test]
    fn transparency_and_disposal() {
        let base = frame((0, 0, 3, 1), &[0, 0, 0]);
        let mut to_background = frame((0, 0, 2, 1), &[1, 3]);
        (to_background.dispose, to_background.transparent) = (2, Some(3));
        let mut to_previous = frame((2, 0, 1, 1), &[2]);
        to_previous.dispose = 3;
        let mut p = Player::open(gif(3, 1, &[base, to_background, to_previous, frame((1, 0, 1, 1), &[2])])).unwrap();
        p.advance();
        p.advance();
        assert_eq!(p.pixels(), [GREEN, RED, RED]);
        p.advance();
        assert_eq!(p.pixels(), [0, 0, BLUE]);
        p.advance();
        assert_eq!(p.pixels(), [0, BLUE, RED]);
    }

    #[test]
    fn interlaced_rows_go_to_their_places() {
        let rows: Vec<u8> = vec![0, 1, 2, 0, 1, 2, 0, 1, 2, 0];
        // 交錯儲存的順序：0 8 4 2 6 1 3 5 7 9
        let stored: Vec<u8> = [0, 8, 4, 2, 6, 1, 3, 5, 7, 9].iter().map(|&y: &usize| rows[y]).collect();
        let mut first = frame((0, 0, 1, 10), &stored);
        first.interlaced = true;
        let mut p = Player::open(gif(1, 10, &[first, frame((0, 0, 1, 1), &[0])])).unwrap();
        p.advance();
        let colors = [RED, GREEN, BLUE];
        assert_eq!(p.pixels(), rows.iter().map(|&r| colors[r as usize]).collect::<Vec<_>>());
    }

    #[test]
    fn single_images_broken_files_and_huge_canvases_are_not_animations() {
        let one = gif(1, 1, &[frame((0, 0, 1, 1), &[0])]);
        assert!(Player::open(one).is_none());
        assert!(Player::open(b"GIF89a".to_vec()).is_none());
        assert!(Player::open(b"\x89PNG\r\n\x1a\n0000000000".to_vec()).is_none());
        let two = [frame((0, 0, 1, 1), &[0]), frame((0, 0, 1, 1), &[1])];
        assert!(Player::open(gif(4096, 4096, &two)).is_none());
        // 任何地方截斷、任何位元組被改掉都不能 panic
        let whole = gif(4, 4, &[frame((0, 0, 4, 4), &[1; 16]), frame((1, 1, 2, 2), &[2; 4])]);
        for cut in 0..whole.len() {
            if let Some(mut p) = Player::open(whole[..cut].to_vec()) {
                for _ in 0..4 {
                    p.advance();
                }
            }
        }
        for at in 6..whole.len() {
            for value in [0u8, 1, 0x2C, 0x80, 0xFF] {
                let mut bad = whole.clone();
                bad[at] = value;
                if let Some(mut p) = Player::open(bad) {
                    for _ in 0..4 {
                        p.advance();
                    }
                }
            }
        }
    }
}
