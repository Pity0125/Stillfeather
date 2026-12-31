//! 系統圖示快取。清單只依副檔名取圖示（SHGFI_USEFILEATTRIBUTES），不讀取檔案內容；
//! 每種副檔名只取一次。清單列高由影像清單高度決定，所以把圖示置中放進較高的影像。
//! 壓縮檔在 Windows 只給得出「拉鍊資料夾」或空白檔案時，改用自己畫的圖示（`feather_core::archiveicon`）。
//!
//! 圖示類的檢視（超大／大／中圖示、並排、內容）另有一份大圖示影像清單，索引與小圖示清單一致
//! （同一個項目在兩份清單用同一個索引），切換大小時依原本的順序重新載入。

use super::sys::*;
use super::util::*;
use feather_core::entry::Entry;
use feather_core::fileicons::Badges;
use feather_core::view;
use feather_core::winres;
use feather_core::{archiveicon, category};
use std::collections::{HashMap, HashSet};

/// 透明的那一格（有縮圖的項目用它，縮圖由清單自繪畫在同一個位置）
const BLANK_KEY: &str = "\\blank";
/// 系統影像清單裡指定的圖示：「\\sys:索引」
const SYS_PREFIX: &str = "\\sys:";
/// 要不到圖示時第一次隔多久再試（毫秒，之後加倍）、主動重畫最多試幾次
const RETRY_MS: u64 = 250;
const RETRY_MAX: u32 = 10;

/// 側欄圖示一格的邊長（邏輯像素，圖示大小 100% 時）
pub const TREE_SLOT: i32 = 22;

pub struct Icons {
    pub list: HIMAGELIST,
    pub tree: HIMAGELIST,
    map: HashMap<String, i32>,
    /// 向系統要不到圖示的鍵：（失敗幾次, 什麼時候可以再試）。不能當成「沒有圖示」一直記著，
    /// 不然偶爾失敗一次，所有資料夾到程式關閉前都沒有圖示
    retry: HashMap<String, (u32, u64)>,
    pub icon_px: i32,
    pub row_px: i32,
    /// 側欄的圖示由 Stillfeather 自己畫（見 tree.rs）；影像清單只放一張透明圖，替圖示保留位置。
    pub tree_blank: i32,
    pub tree_slot: i32,
    /// 大圖示影像清單（尚未用到圖示類檢視時為 0）與其邊長
    /// 兩欄各自的大圖示清單（兩欄的檢視可以不同）
    pub big: [HIMAGELIST; 2],
    pub big_px: [i32; 2],
    /// 依加入影像清單的順序記下每個鍵（副檔名，或資料夾），重建大圖示清單時照同樣順序載入
    order: Vec<(String, bool)>,
    /// 改用自己畫的壓縮檔圖示的副檔名
    own: HashSet<String>,
    /// 每個檔案各自的圖示（捷徑、程式…，見 fileicons.rs）：檔案的鍵 → 索引
    files: HashMap<String, i32>,
    /// 標記用的圖：（覆蓋圖示編號, 來源大小）與鎖頭（邊長）
    overlays: HashMap<(u8, i32), HICON>,
    locks: HashMap<i32, HICON>,
}

impl Icons {
    /// `tree_pct`：側欄圖示的大小（百分比）。`text_px`：清單文字（`Fonts::body`）的單行高度；文字調大時列高跟著加高，字才不會被切掉
    pub fn new(dpi: u32, compact: bool, text_px: i32, tree_pct: u32) -> Icons {
        let tree_slot = scale(TREE_SLOT * tree_pct as i32 / 100, dpi);
        let icon_px = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let row_px = if compact { icon_px + scale(4, dpi) } else { (icon_px + scale(8, dpi)).max(scale(28, dpi)) };
        let row_px = row_px.max(text_px + scale(if compact { 6 } else { 12 }, dpi));
        let cc = comctl();
        let (list, tree) = unsafe {
            (
                (cc.image_list_create)(icon_px, row_px, ILC_COLOR32 | ILC_MASK, 32, 32),
                (cc.image_list_create)(tree_slot, tree_slot, ILC_COLOR32 | ILC_MASK, 1, 1),
            )
        };
        let mut icons = Icons {
            list,
            tree,
            map: HashMap::new(),
            retry: HashMap::new(),
            icon_px,
            row_px,
            tree_blank: I_IMAGENONE,
            tree_slot,
            big: [0; 2],
            big_px: [0; 2],
            order: Vec::new(),
            own: HashSet::new(),
            files: HashMap::new(),
            overlays: HashMap::new(),
            locks: HashMap::new(),
        };
        icons.tree_blank = icons.add_blank();
        icons
    }

    /// 完全透明的圖示（遮罩全為 1、顏色全為 0）。失敗時改用「不顯示圖示」。
    fn add_blank(&mut self) -> i32 {
        let size = self.tree_slot;
        unsafe {
            let row = ((size + 15) / 16 * 2) as usize; // 單色點陣圖每列以 WORD 對齊
            let mask_bits = vec![0xFFu8; row * size as usize];
            let color_bits = vec![0u8; (size * size * 4) as usize];
            let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const std::ffi::c_void);
            let color = CreateBitmap(size, size, 1, 32, color_bits.as_ptr() as *const std::ffi::c_void);
            let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&info);
            DeleteObject(mask);
            DeleteObject(color);
            if icon == 0 {
                return I_IMAGENONE;
            }
            let index = (comctl().image_list_replace_icon)(self.tree, -1, icon);
            DestroyIcon(icon);
            if index < 0 {
                I_IMAGENONE
            } else {
                index
            }
        }
    }

    /// 完全透明的一格（小圖示與大圖示清單用同一個索引）：有縮圖的項目用它，縮圖另外畫上去
    pub fn blank_index(&mut self) -> i32 {
        if let Some(i) = self.map.get(BLANK_KEY) {
            return *i;
        }
        let index = unsafe {
            let icon = make_icon(&vec![0u32; (self.icon_px * self.row_px) as usize], self.icon_px, self.row_px);
            if icon == 0 {
                return I_IMAGENONE;
            }
            let i = (comctl().image_list_replace_icon)(self.list, -1, icon);
            DestroyIcon(icon);
            if i >= 0 {
                self.order.push((BLANK_KEY.to_string(), false));
                for slot in 0..2 {
                    if self.big[slot] != 0 {
                        add_big(self.big[slot], self.big_px[slot], BLANK_KEY, false, false);
                    }
                }
            }
            i
        };
        let index = if index >= 0 { index } else { I_IMAGENONE };
        self.map.insert(BLANK_KEY.to_string(), index);
        index
    }

    /// 清單列的圖示索引（依副檔名快取）。
    pub fn index_for(&mut self, entry: &Entry) -> i32 {
        let key = if entry.is_dir { "\\dir".to_string() } else { entry.extension() };
        self.cached(key, entry.is_dir)
    }

    /// 取過的直接回傳；取不到時回傳 -1，過一會兒再問系統（越來越久，最多隔 8 秒）
    fn cached(&mut self, key: String, is_dir: bool) -> i32 {
        if let Some(i) = self.map.get(&key) {
            return *i;
        }
        let now = unsafe { GetTickCount64() };
        let tries = match self.retry.get(&key) {
            Some((_, at)) if now < *at => return -1,
            Some((tries, _)) => *tries,
            None => 0,
        };
        let index = unsafe { self.load(&key, is_dir) };
        if index >= 0 {
            self.retry.remove(&key);
            self.map.insert(key, index);
        } else {
            if tries == 0 {
                super::crashlog::note("取不到圖示，稍後再試", &key);
            }
            self.retry.insert(key, (tries + 1, now + (RETRY_MS << tries.min(5))));
        }
        index
    }

    /// 有圖示還沒取到時，多久之後該重畫再試一次（毫秒）；一直取不到的不再主動重畫
    pub fn retry_in(&self) -> Option<u32> {
        let now = unsafe { GetTickCount64() };
        self.retry.values().filter(|(tries, _)| *tries <= RETRY_MAX).map(|(_, at)| at.saturating_sub(now) as u32 + 10).min()
    }

    /// 這個檔案自己的圖示已經取到的話，回傳它的索引（鍵見 `feather_core::fileicons::key`）
    pub fn file_icon(&self, key: &str) -> Option<i32> {
        self.files.get(key).copied()
    }

    /// 已經記住幾個檔案自己的圖示
    pub fn file_icon_count(&self) -> usize {
        self.files.len()
    }

    /// 加入一個檔案自己的小圖示（背景取到的，呼叫端負責 DestroyIcon `icon`），回傳索引。
    /// 大圖示清單的同一格放系統影像清單裡的 `system`（這個檔案自己的大圖示，見 [`sized_system_icon`]），
    /// 沒有的話（-1）放這種副檔名的圖示；索引和小圖示清單保持一致。
    pub fn add_file_icon(&mut self, key: &str, ext: &str, icon: HICON, system: i32) -> Option<i32> {
        if let Some(i) = self.files.get(key) {
            return Some(*i);
        }
        let index = unsafe {
            let padded = padded_icon(icon, self.icon_px, self.row_px);
            if padded != 0 {
                let i = (comctl().image_list_replace_icon)(self.list, -1, padded);
                DestroyIcon(padded);
                i
            } else {
                (comctl().image_list_replace_icon)(self.list, -1, icon)
            }
        };
        if index < 0 {
            return None;
        }
        // order 記的是大圖示的來源：換大小重建清單時照它重新取
        let big_key = if system >= 0 { format!("{SYS_PREFIX}{system}") } else { ext.to_lowercase() };
        for slot in 0..2 {
            if self.big[slot] != 0 {
                unsafe {
                    add_big(self.big[slot], self.big_px[slot], &big_key, false, self.own.contains(&big_key));
                }
            }
        }
        self.order.push((big_key, false));
        self.files.insert(key.to_string(), index);
        Some(index)
    }

    /// 某種副檔名（不含點，例如 "docx"）的檔案圖示索引（設定視窗預覽文字大小的範例檔名用）
    pub fn file_index(&mut self, ext: &str) -> i32 {
        self.cached(ext.to_lowercase(), false)
    }

    /// 系統影像清單裡第 `sys` 個圖示（「網路」上的電腦和裝置各有各的）在清單裡的索引
    pub fn system_index(&mut self, sys: i32) -> i32 {
        let key = format!("{SYS_PREFIX}{sys}");
        if let Some(i) = self.map.get(&key) {
            return *i;
        }
        let icon = unsafe { sized_system_icon(sys, self.icon_px) };
        let index = if icon == 0 { self.folder_index() } else { unsafe { self.add(&key, false, false, icon) } };
        if index >= 0 {
            self.map.insert(key, index);
        }
        index
    }

    /// 資料夾的圖示索引（麵包屑的子資料夾選單用，與清單裡的資料夾相同）
    pub fn folder_index(&mut self) -> i32 {
        self.cached("\\dir".to_string(), true)
    }

    unsafe fn load(&mut self, ext: &str, is_dir: bool) -> i32 {
        let own = !is_dir && own_archive_icon(ext);
        let icon = if own { archive_icon(self.icon_px) } else { small_icon(ext, is_dir) };
        if icon == 0 {
            return -1;
        }
        self.add(ext, is_dir, own, icon)
    }

    /// 把小圖示 `icon`（加進清單後就銷毀）放進清單，大圖示清單同一格放對應的大圖示
    unsafe fn add(&mut self, ext: &str, is_dir: bool, own: bool, icon: HICON) -> i32 {
        let padded = padded_icon(icon, self.icon_px, self.row_px);
        let index = if padded != 0 {
            let i = (comctl().image_list_replace_icon)(self.list, -1, padded);
            DestroyIcon(padded);
            i
        } else {
            (comctl().image_list_replace_icon)(self.list, -1, icon)
        };
        DestroyIcon(icon);
        if index >= 0 {
            if own {
                self.own.insert(ext.to_string());
            }
            self.order.push((ext.to_string(), is_dir));
            for slot in 0..2 {
                if self.big[slot] != 0 {
                    add_big(self.big[slot], self.big_px[slot], ext, is_dir, own);
                }
            }
        }
        index
    }

    /// 為某一欄（`slot` 0 左、1 右）準備指定邊長的大圖示清單。換了大小時回傳舊的清單：等清單控制項改用新的之後再銷毀。
    pub fn ensure_big(&mut self, slot: usize, px: i32) -> Option<HIMAGELIST> {
        if self.big[slot] != 0 && self.big_px[slot] == px {
            return None;
        }
        let list = unsafe { (comctl().image_list_create)(px, px, ILC_COLOR32 | ILC_MASK, self.order.len() as i32 + 8, 16) };
        if list == 0 {
            return None;
        }
        for (ext, is_dir) in &self.order {
            unsafe {
                add_big(list, px, ext, *is_dir, self.own.contains(ext));
            }
        }
        let old = std::mem::replace(&mut self.big[slot], list);
        self.big_px[slot] = px;
        (old != 0).then_some(old)
    }

    /// 在邊長和 `r` 相同的圖示上畫標記：覆蓋圖示在左下、加密的鎖頭在右上（位置和檔案總管相同）
    pub fn draw_marks(&mut self, hdc: HDC, r: RECT, marks: Badges) {
        let edge = r.width();
        if marks.overlay != 0 {
            // 覆蓋圖示是和圖示一樣大的透明圖，記號在左下角；大圖示只畫到中等大小，記號不會跟著放得很大
            let size = edge.min(self.icon_px * 3);
            let icon = self.overlay_image(marks.overlay, size);
            if icon != 0 {
                unsafe {
                    DrawIconEx(hdc, r.left, r.bottom - size, icon, size, size, 0, 0, DI_NORMAL);
                }
            }
        }
        if marks.encrypted {
            let size = view::lock_px(edge).min(self.icon_px * 2);
            let icon = self.lock_icon(size);
            if icon != 0 {
                unsafe {
                    DrawIconEx(hdc, r.right - size, r.top, icon, size, size, 0, 0, DI_NORMAL);
                }
            }
        }
    }

    /// 系統影像清單裡第 `overlay` 個覆蓋圖示本身，畫成邊長 `size` 時用的那一張
    fn overlay_image(&mut self, overlay: u8, size: i32) -> HICON {
        let kind = unsafe {
            if size <= GetSystemMetrics(SM_CXSMICON) {
                SHIL_SMALL
            } else if size <= GetSystemMetrics(SM_CXICON) {
                SHIL_LARGE
            } else {
                SHIL_EXTRALARGE
            }
        };
        *self.overlays.entry((overlay, kind)).or_insert_with(|| unsafe { load_overlay(overlay, kind) })
    }

    fn lock_icon(&mut self, size: i32) -> HICON {
        *self.locks.entry(size).or_insert_with(|| unsafe {
            let mut info: SHSTOCKICONINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHSTOCKICONINFO>() as u32;
            if SHGetStockIconInfo(SIID_LOCK, SHGSI_SYSICONINDEX, &mut info) < 0 || info.iSysImageIndex < 0 {
                return 0;
            }
            sized_system_icon(info.iSysImageIndex, size)
        })
    }

    pub fn destroy(&mut self) {
        for icon in self.overlays.drain().map(|(_, i)| i).chain(self.locks.drain().map(|(_, i)| i)) {
            if icon != 0 {
                unsafe {
                    DestroyIcon(icon);
                }
            }
        }
        unsafe {
            if self.list != 0 {
                (comctl().image_list_destroy)(self.list);
            }
            if self.tree != 0 {
                (comctl().image_list_destroy)(self.tree);
            }
            for big in self.big {
                if big != 0 {
                    (comctl().image_list_destroy)(big);
                }
            }
        }
        self.list = 0;
        self.tree = 0;
        self.big = [0; 2];
        self.order.clear();
        self.own.clear();
        self.map.clear();
        self.files.clear();
    }
}

/// 把一個大圖示加進大圖示清單；取不到時（以及透明的那一格）放透明圖，讓索引仍與小圖示清單一致。
/// `own`：用自己畫的壓縮檔圖示。
unsafe fn add_big(list: HIMAGELIST, px: i32, ext: &str, is_dir: bool, own: bool) {
    let mut icon = match ext {
        BLANK_KEY => 0,
        _ if ext.starts_with(SYS_PREFIX) => ext[SYS_PREFIX.len()..].parse().map_or(0, |i| sized_system_icon(i, px)),
        _ if own => archive_icon(px),
        _ => big_icon(ext, is_dir, px),
    };
    if icon == 0 {
        icon = make_icon(&vec![0u32; (px * px) as usize], px, px);
    }
    if icon != 0 {
        (comctl().image_list_replace_icon)(list, -1, icon);
        DestroyIcon(icon);
    }
}

/// 系統影像清單中的圖示（依邊長選 16／32／48／256）。
unsafe fn system_icon(index: i32, source: i32, overlay: u32) -> Option<(Vec<u32>, i32, i32)> {
    let kind = match source {
        16 => SHIL_SMALL,
        32 => SHIL_LARGE,
        48 => SHIL_EXTRALARGE,
        _ => SHIL_JUMBO,
    };
    let mut list: *mut std::ffi::c_void = std::ptr::null_mut();
    if SHGetImageList(kind, &IID_IIMAGELIST, &mut list) < 0 || list.is_null() {
        return None;
    }
    // IImageList 與 HIMAGELIST 可以互換使用；這份清單由系統持有，不需釋放
    // 覆蓋圖示的編號放在繪製旗標的第 8 位元起（INDEXTOOVERLAYMASK）
    let icon = (comctl().image_list_get_icon)(list as HIMAGELIST, index, ILD_TRANSPARENT | (overlay << 8));
    if icon == 0 {
        return None;
    }
    let pixels = icon_pixels(icon);
    DestroyIcon(icon);
    pixels
}

/// 第 `overlay` 個覆蓋圖示的圖（`kind` 是 SHIL_*），取不到是 0；呼叫端負責 DestroyIcon
unsafe fn load_overlay(overlay: u8, kind: i32) -> HICON {
    let mut list: *mut std::ffi::c_void = std::ptr::null_mut();
    if SHGetImageList(kind, &IID_IIMAGELIST, &mut list) < 0 || list.is_null() {
        return 0;
    }
    // IImageList::GetOverlayImage 在虛擬函式表的第 31 個位置（IUnknown 的三個從 0 算起）
    type GetOverlayImage = unsafe extern "system" fn(*mut std::ffi::c_void, i32, *mut i32) -> i32;
    let slot = *(*(list as *const *const usize)).add(31);
    let get_overlay_image: GetOverlayImage = std::mem::transmute::<usize, GetOverlayImage>(slot);
    let mut index = -1;
    if get_overlay_image(list, overlay as i32, &mut index) < 0 || index < 0 {
        return 0;
    }
    (comctl().image_list_get_icon)(list as HIMAGELIST, index, ILD_TRANSPARENT)
}

/// 用來向 Windows 要圖示的假檔名（只看副檔名，不必真的有這個檔案）
fn sample_name(ext: &str, is_dir: bool) -> Vec<u16> {
    if is_dir {
        wide("folder")
    } else if ext.is_empty() {
        wide("file")
    } else {
        wide(&format!("file.{ext}"))
    }
}

/// 依副檔名（或資料夾）問系統：`flags` 決定要圖示本身還是系統影像清單的索引
unsafe fn shell_info(ext: &str, is_dir: bool, flags: u32) -> Option<SHFILEINFOW> {
    let name = sample_name(ext, is_dir);
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let attrs = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let ok = SHGetFileInfoW(name.as_ptr(), attrs, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, flags | SHGFI_USEFILEATTRIBUTES);
    (ok != 0).then_some(info)
}

/// 系統的小圖示，取不到是 0；呼叫端負責 DestroyIcon
unsafe fn small_icon(ext: &str, is_dir: bool) -> HICON {
    shell_info(ext, is_dir, SHGFI_ICON | SHGFI_SMALLICON).map_or(0, |i| i.hIcon)
}

/// 依副檔名取得邊長 `px` 的圖示（大小的處理見 [`sized_system_icon`]）
unsafe fn big_icon(ext: &str, is_dir: bool, px: i32) -> HICON {
    shell_info(ext, is_dir, SHGFI_SYSICONINDEX).map_or(0, |i| sized_system_icon(i.iIcon, px))
}

/// 這種副檔名（小寫）的檔案要不要改用自己畫的壓縮檔圖示：是壓縮檔，而 Windows 給的是空白檔案，
/// 或內建的「拉鍊資料夾」（壓縮軟體、光碟映像自己的圖示照用）。見 `feather_core::archiveicon::replaces`。
pub(super) fn own_archive_icon(ext: &str) -> bool {
    if !category::is_archive_ext(ext) {
        return false;
    }
    // 空白檔案：和一個沒有人登錄的副檔名拿到同一個圖示
    let index = |ext: &str| unsafe { shell_info(ext, false, SHGFI_SYSICONINDEX) }.map(|i| i.iIcon);
    let blank = index(ext) == index("stillfeather-unknown");
    archiveicon::replaces(ext, blank, default_icon_source(ext).as_deref())
}

/// 這種副檔名登錄的圖示來源（`"…dll",索引`）；沒有登錄是 None
fn default_icon_source(ext: &str) -> Option<String> {
    let assoc = wide(&format!(".{ext}"));
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let hr = unsafe { AssocQueryStringW(0, ASSOCSTR_DEFAULTICON, assoc.as_ptr(), std::ptr::null(), buf.as_mut_ptr(), &mut len) };
    (hr == 0).then(|| from_wide(&buf))
}

/// 自己畫的壓縮檔圖示，邊長 `px`；呼叫端負責 DestroyIcon
pub(super) unsafe fn archive_icon(px: i32) -> HICON {
    make_icon(&archiveicon::pixels(px.max(1) as usize), px.max(1), px.max(1))
}

/// 系統影像清單裡第 `index` 個圖示做成邊長 `px` 的圖示，做不出來是 0；呼叫端負責 DestroyIcon。
/// 256 像素版本若只是角落的小圖（舊式圖示），改把 48 像素版本置中，和檔案總管一樣，不把小圖放大到模糊。
/// `index` 的高 8 位元是覆蓋圖示的編號（捷徑箭頭）；判斷是不是角落的小圖時不含它。
pub(super) unsafe fn sized_system_icon(index: i32, px: i32) -> HICON {
    // 剛好是小圖示的大小就用系統的小圖示（本來就照這個大小畫的，不必縮放）
    let source = if px == GetSystemMetrics(SM_CXSMICON) { 16 } else { view::source_px(px) };
    let (index, overlay) = (index & 0x00FF_FFFF, (index >> 24) as u32 & 0xF);
    let Some((pixels, sw, sh)) = system_icon(index, source, 0) else { return 0 };
    let size = sw.min(sh) as usize;
    let square: Vec<u32> = if sw == sh { pixels } else { (0..size * size).map(|i| pixels[(i / size) * sw as usize + i % size]).collect() };
    let pm = premultiply(&square);
    let small_in_big = size >= 128 && view::is_small_in_big(&pm, size);
    // 有覆蓋圖示的再取一次含覆蓋圖示的
    let pm = match (overlay, small_in_big) {
        (0, _) | (_, true) => pm,
        _ => match system_icon(index, source, overlay) {
            Some((p, w, h)) if w == sw && h == sh && w == h => premultiply(&p),
            _ => pm,
        },
    };
    let out = if small_in_big {
        match system_icon(index, 48, overlay) {
            Some((small, w48, h48)) if w48 == h48 => view::center_into(&premultiply(&small), w48 as usize, px as usize),
            _ => view::center_into(&pm, size, px as usize),
        }
    } else {
        view::resample(&pm, size, px as usize)
    };
    make_icon(&unpremultiply(&out), px, px)
}

fn premultiply(px: &[u32]) -> Vec<u32> {
    px.iter()
        .map(|p| {
            let a = p >> 24;
            let ch = |shift: u32| (((p >> shift) & 0xFF) * a + 127) / 255;
            (a << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
        })
        .collect()
}

fn unpremultiply(px: &[u32]) -> Vec<u32> {
    px.iter()
        .map(|p| {
            let a = p >> 24;
            if a == 0 {
                return 0;
            }
            let ch = |shift: u32| ((((p >> shift) & 0xFF) * 255 + a / 2) / a).min(255);
            (a << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
        })
        .collect()
}

/// 讀出圖示的像素（0xAARRGGBB，未預乘），回傳（像素, 寬, 高）。
unsafe fn icon_pixels(src: HICON) -> Option<(Vec<u32>, i32, i32)> {
    let mut ii: ICONINFO = std::mem::zeroed();
    if GetIconInfo(src, &mut ii) == 0 {
        return None;
    }
    let cleanup = |ii: &ICONINFO| {
        if ii.hbmColor != 0 {
            DeleteObject(ii.hbmColor);
        }
        if ii.hbmMask != 0 {
            DeleteObject(ii.hbmMask);
        }
    };
    if ii.hbmColor == 0 {
        cleanup(&ii);
        return None;
    }
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(ii.hbmColor, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut std::ffi::c_void) == 0
        || bm.bmWidth <= 0
        || bm.bmHeight <= 0
        || bm.bmWidth > 256
        || bm.bmHeight > 256
    {
        cleanup(&ii);
        return None;
    }
    let (sw, sh) = (bm.bmWidth, bm.bmHeight);
    let hdc = GetDC(0);
    let mut color = vec![0u32; (sw * sh) as usize];
    let mut bi = BITMAPINFO::top_down_32(sw, sh);
    let lines = GetDIBits(hdc, ii.hbmColor, 0, sh as u32, color.as_mut_ptr() as *mut std::ffi::c_void, &mut bi, DIB_RGB_COLORS);
    if lines == 0 {
        ReleaseDC(0, hdc);
        cleanup(&ii);
        return None;
    }
    if !color.iter().any(|p| p >> 24 != 0) {
        // 舊式圖示沒有 alpha：用遮罩決定透明度（遮罩白色＝透明）。
        let mut mask = vec![0u32; (sw * sh) as usize];
        let mut bim = BITMAPINFO::top_down_32(sw, sh);
        GetDIBits(hdc, ii.hbmMask, 0, sh as u32, mask.as_mut_ptr() as *mut std::ffi::c_void, &mut bim, DIB_RGB_COLORS);
        for (c, m) in color.iter_mut().zip(mask.iter()) {
            let alpha = if m & 0x00FF_FFFF == 0 { 0xFF00_0000 } else { 0 };
            *c = (*c & 0x00FF_FFFF) | alpha;
        }
    }
    ReleaseDC(0, hdc);
    cleanup(&ii);
    Some((color, sw, sh))
}

/// 由 w×h 的 0xAARRGGBB 像素（未預乘）建立圖示。
unsafe fn make_icon(out: &[u32], w: i32, h: i32) -> HICON {
    let hdc = GetDC(0);
    let bi_out = BITMAPINFO::top_down_32(w, h);
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let hbm = CreateDIBSection(hdc, &bi_out, DIB_RGB_COLORS, &mut bits, 0, 0);
    ReleaseDC(0, hdc);
    if hbm == 0 || bits.is_null() {
        if hbm != 0 {
            DeleteObject(hbm);
        }
        return 0;
    }
    std::ptr::copy_nonoverlapping(out.as_ptr(), bits as *mut u32, out.len().min((w * h) as usize));
    // 單色遮罩：每列以 16 位元對齊，透明像素設為 1。
    let stride = (((w + 15) / 16) * 2) as usize;
    let mut mask_bits = vec![0u8; stride * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            if out.get(y * w as usize + x).is_none_or(|p| p >> 24 < 128) {
                mask_bits[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    let hmask = CreateBitmap(w, h, 1, 1, mask_bits.as_ptr() as *const std::ffi::c_void);
    let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: hmask, hbmColor: hbm };
    let icon = CreateIconIndirect(&info);
    DeleteObject(hbm);
    if hmask != 0 {
        DeleteObject(hmask);
    }
    icon
}

/// 讀出圖示像素（含 alpha），放進 w×h 透明畫布的置中位置，建立新的圖示。
unsafe fn padded_icon(src: HICON, w: i32, h: i32) -> HICON {
    let Some((color, sw, sh)) = icon_pixels(src) else { return 0 };
    let size = w.min(h);
    let ox = (w - size) / 2;
    let oy = (h - size) / 2;
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..size {
        for x in 0..size {
            let sx = (x * sw / size).min(sw - 1);
            let sy = (y * sh / size).min(sh - 1);
            out[((oy + y) * w + ox + x) as usize] = color[(sy * sw + sx) as usize];
        }
    }
    make_icon(&out, w, h)
}

static APP_ICO: &[u8] = include_bytes!("../../assets/FeatherFiles.ico");

/// Stillfeather 的程式圖示（標題列、工作列、Alt+Tab）。優先用 exe 內嵌的資源；
/// 沒有資源時（GNU 工具鏈找不到 windres）改用編進程式裡的同一份 .ico 資料。
pub fn app_icon(size: i32) -> HICON {
    let size = size.max(16);
    unsafe {
        let from_resource = LoadImageW(GetModuleHandleW(std::ptr::null()), winres::ICON_ID as usize as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
        if from_resource != 0 {
            return from_resource;
        }
        let Some(images) = winres::parse_ico(APP_ICO) else { return 0 };
        let Some(i) = winres::pick_size(&images, size as u32) else { return 0 };
        let data = images[i].data;
        CreateIconFromResourceEx(data.as_ptr(), data.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
    }
}

/// 側欄標頭的 Stillfeather 草書字樣：等比縮放到不超過 max_w × max_h，以 `ink` 上色。
/// 回傳（圖示, 寬, 高），呼叫端負責 DestroyIcon；失敗時圖示為 0。
pub fn wordmark_icon(max_w: i32, max_h: i32, ink: COLORREF, dpi: u32) -> (HICON, i32, i32) {
    if max_w < 8 || max_h < 8 {
        return (0, 0, 0);
    }
    // 髮絲線至少約 0.9 個像素（高 DPI 時跟著放大），小尺寸才看得到筆畫
    let min_line = 0.9 * (dpi.max(96) as f32 / 96.0).min(2.0);
    let m = feather_core::wordmark::render(max_w as f32, max_h as f32, min_line);
    let (r, g, b) = (ink & 0xFF, (ink >> 8) & 0xFF, (ink >> 16) & 0xFF);
    let rgb = (r << 16) | (g << 8) | b;
    let px: Vec<u32> = m.alpha.iter().map(|&a| ((a as u32) << 24) | rgb).collect();
    let icon = unsafe { make_icon(&px, m.width as i32, m.height as i32) };
    (icon, m.width as i32, m.height as i32)
}

/// 側欄標頭換成的自訂圖片（見 feather_core::brand），縮放成 w×h 的圖示；呼叫端負責 DestroyIcon
pub fn logo_icon(logo: &feather_core::brand::Logo, w: i32, h: i32) -> HICON {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let px = winres::downscale_argb(&logo.pixels, logo.width as usize, logo.height as usize, w as usize, h as usize);
    unsafe { make_icon(&px, w, h) }
}

/// 側欄標頭的品牌圖示（貓頭鷹），呼叫端負責 DestroyIcon。
/// .ico 裡剛好有這個尺寸就直接用；沒有時（例如 125%、150% 縮放）從大一號的那張以面積平均縮小，
/// 邊緣比系統縮放圖示來得平滑。
pub fn brand_icon(size: i32) -> HICON {
    let size = size.clamp(16, 256);
    let Some(images) = winres::parse_ico(APP_ICO) else { return app_icon(size) };
    if winres::has_size(&images, size as u32) {
        return app_icon(size);
    }
    let source = winres::pick_size(&images, size as u32).map(|i| if images[i].width == 0 { 256 } else { images[i].width as i32 }).unwrap_or(256);
    unsafe {
        let big = app_icon(source);
        if big == 0 {
            return app_icon(size);
        }
        let pixels = icon_pixels(big);
        DestroyIcon(big);
        let Some((px, w, h)) = pixels else { return app_icon(size) };
        let out = winres::downscale_argb(&px, w as usize, h as usize, size as usize, size as usize);
        let icon = make_icon(&out, size, size);
        if icon != 0 {
            icon
        } else {
            app_icon(size)
        }
    }
}
