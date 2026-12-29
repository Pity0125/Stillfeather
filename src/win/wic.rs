//! 用 Windows 內建的 WIC（Windows Imaging Component）讀寫圖片。存成 PNG 檔：剪貼簿裡的點陣圖（按 PrtScn 的截圖、
//! 沒有附 PNG 的程式複製的圖片）貼成檔案時用（見 app/fileactions.rs 的 `paste_content`）。
//! 不透明的圖存成 24 位元，有透明度的存成 32 位元（含 Alpha）。要在有初始化 COM 的執行緒上呼叫（主執行緒有）。
//! 自訂背景圖（見 background.rs）存成 JPEG，顯示時用這裡解碼、縮放並裁成視窗的大小。

use super::sys::*;
use super::util::*;
use feather_core::pastefile::Pixels;
use std::ffi::c_void;

const CLSID_WIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xCACAF262_9370_4615_A13B_9F5539DA4C0A);
const IID_IWIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xEC5EC8A9_C395_4314_9C77_54D7A935FF70);
const GUID_CONTAINER_FORMAT_PNG: GUID = GUID::from_u128(0x1B7CFAF4_713F_473C_BBCD_6137425FAEAF);
const GUID_CONTAINER_FORMAT_JPEG: GUID = GUID::from_u128(0x19E4A5AA_5662_4FC5_A0C0_1758028E1057);
const GUID_WIC_PIXEL_FORMAT_32BPP_BGR: GUID = GUID::from_u128(0x6FDDC324_4E03_4BFE_B185_3D77768DC90E);
const GUID_WIC_PIXEL_FORMAT_32BPP_BGRA: GUID = GUID::from_u128(0x6FDDC324_4E03_4BFE_B185_3D77768DC90F);
const GUID_WIC_PIXEL_FORMAT_24BPP_BGR: GUID = GUID::from_u128(0x6FDDC324_4E03_4BFE_B185_3D77768DC90C);
const WIC_BITMAP_ENCODER_NO_CACHE: u32 = 2;
const GENERIC_WRITE: u32 = 0x4000_0000;
/// WICBitmapInterpolationModeFant：縮小時的品質最好
const WIC_INTERPOLATION_FANT: u32 = 3;

type Release = unsafe extern "system" fn(*mut c_void) -> u32;

/// IWICImagingFactory：CreateDecoderFromStream 是第 4 格、CreateEncoder 第 8 格、CreateFormatConverter 第 10 格、
/// CreateBitmapScaler 第 11 格、CreateStream 第 14 格
#[repr(C)]
struct FactoryVtbl {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    _create_decoder_from_filename: usize,
    create_decoder_from_stream: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, u32, *mut *mut c_void) -> HRESULT,
    _create_decoders: [usize; 3],
    create_encoder: unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID, *mut *mut c_void) -> HRESULT,
    _create_palette: usize,
    create_format_converter: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    create_bitmap_scaler: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    _create_others: [usize; 2],
    create_stream: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

/// IWICStream：IStream 的 11 格之後，InitializeFromFilename 是第 15 格、InitializeFromMemory 第 16 格
#[repr(C)]
struct StreamVtbl {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    _istream: [usize; 11],
    _initialize_from_istream: usize,
    initialize_from_filename: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT,
    initialize_from_memory: unsafe extern "system" fn(*mut c_void, *const u8, u32) -> HRESULT,
}

/// IWICBitmapEncoder：Initialize 第 3 格、CreateNewFrame 第 10 格、Commit 第 11 格
#[repr(C)]
struct EncoderVtbl {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    initialize: unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> HRESULT,
    _others: [usize; 6],
    create_new_frame: unsafe extern "system" fn(*mut c_void, *mut *mut c_void, *mut *mut c_void) -> HRESULT,
    commit: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

/// IWICBitmapFrameEncode：Initialize 3、SetSize 4、SetPixelFormat 6、WritePixels 10、Commit 12
#[repr(C)]
struct FrameVtbl {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    initialize: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    set_size: unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT,
    _set_resolution: usize,
    set_pixel_format: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT,
    _others: [usize; 3],
    write_pixels: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *const u8) -> HRESULT,
    _write_source: usize,
    commit: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

/// IWICBitmapDecoder：GetFrame 第 13 格
#[repr(C)]
struct DecoderVtbl {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    _others: [usize; 10],
    get_frame: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

/// IWICBitmapSource 的 8 格（GetSize 3、CopyPixels 7），第 8 格是 IWICBitmapScaler 或 IWICFormatConverter 的 Initialize
#[repr(C)]
struct SourceVtbl<I> {
    query_interface: usize,
    add_ref: usize,
    release: Release,
    get_size: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> HRESULT,
    _others: [usize; 3],
    copy_pixels: unsafe extern "system" fn(*mut c_void, *const WicRect, u32, u32, *mut u8) -> HRESULT,
    initialize: I,
}
type ScalerInit = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, u32, u32) -> HRESULT;
type ConverterInit = unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, u32, *mut c_void, f64, u32) -> HRESULT;

#[repr(C)]
struct WicRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

unsafe fn vtbl<T>(obj: *mut c_void) -> &'static T {
    &**(obj as *mut *const T)
}

/// 用完自動 Release 的 COM 物件
struct Com(*mut c_void);

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                (vtbl::<FactoryVtbl>(self.0).release)(self.0);
            }
        }
    }
}

fn check(hr: HRESULT, step: &str) -> Result<(), String> {
    if hr < 0 {
        Err(format!("{step} (0x{:08X})", hr as u32))
    } else {
        Ok(())
    }
}

/// 不透明的圖：每列 3 位元組一個像素（B、G、R），每列補齊到 4 的倍數
fn to_bgr(pixels: &Pixels) -> (Vec<u8>, u32) {
    let w = pixels.width as usize;
    let stride = (w * 3).div_ceil(4) * 4;
    let mut out = vec![0u8; stride * pixels.height as usize];
    for (y, row) in pixels.bgra.chunks_exact(w * 4).enumerate() {
        let dst = &mut out[y * stride..y * stride + w * 3];
        for (d, s) in dst.chunks_exact_mut(3).zip(row.chunks_exact(4)) {
            d.copy_from_slice(&s[..3]);
        }
    }
    (out, stride as u32)
}

/// 把像素存成 PNG 檔（`path` 已經存在時覆寫）。失敗時回傳錯誤說明，可能留下不完整的檔案（呼叫端刪掉）。
pub fn save_png(path: &str, pixels: &Pixels) -> Result<(), String> {
    save(path, pixels, &GUID_CONTAINER_FORMAT_PNG)
}

/// 同 [`save_png`]，存成 JPEG（不透明的圖，WIC 預設的品質 90%）
pub fn save_jpeg(path: &str, pixels: &Pixels) -> Result<(), String> {
    save(path, pixels, &GUID_CONTAINER_FORMAT_JPEG)
}

unsafe fn factory() -> Result<Com, String> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    check(CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IWIC_IMAGING_FACTORY, &mut obj), "WIC")?;
    Ok(Com(obj))
}

/// 解碼 `bytes` 的第一格，縮放後取寬 `width`、高 `height` 的一塊放進 `out`（不透明的 0xFFRRGGBB）。
/// `place` 看圖片的寬高決定縮放成多大、從哪裡取。
/// 要在有初始化 COM 的執行緒上呼叫
pub fn decode_region(bytes: &[u8], (width, height): (u32, u32), out: &mut [u32], place: impl FnOnce(u32, u32) -> Option<Region>) -> Result<(), String> {
    if out.len() != width as usize * height as usize {
        return Err("CopyPixels".into());
    }
    unsafe {
        let factory = factory()?;
        let f = vtbl::<FactoryVtbl>(factory.0);
        let new = |create: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT, step: &str| {
            let mut obj: *mut c_void = std::ptr::null_mut();
            check(create(factory.0, &mut obj), step).map(|_| Com(obj))
        };
        let stream = new(f.create_stream, "CreateStream")?;
        check((vtbl::<StreamVtbl>(stream.0).initialize_from_memory)(stream.0, bytes.as_ptr(), bytes.len() as u32), "InitializeFromMemory")?;
        let mut obj: *mut c_void = std::ptr::null_mut();
        check((f.create_decoder_from_stream)(factory.0, stream.0, std::ptr::null(), 0, &mut obj), "CreateDecoder")?;
        let decoder = Com(obj);
        let mut obj: *mut c_void = std::ptr::null_mut();
        check((vtbl::<DecoderVtbl>(decoder.0).get_frame)(decoder.0, 0, &mut obj), "GetFrame")?;
        let frame = Com(obj);
        let (mut w, mut h) = (0, 0);
        check((vtbl::<SourceVtbl<usize>>(frame.0).get_size)(frame.0, &mut w, &mut h), "GetSize")?;
        let region = place(w, h).ok_or("GetSize")?;
        let scaler = new(f.create_bitmap_scaler, "CreateBitmapScaler")?;
        check((vtbl::<SourceVtbl<ScalerInit>>(scaler.0).initialize)(scaler.0, frame.0, region.scaled.0, region.scaled.1, WIC_INTERPOLATION_FANT), "Scaler.Initialize")?;
        let converter = new(f.create_format_converter, "CreateFormatConverter")?;
        let vt = vtbl::<SourceVtbl<ConverterInit>>(converter.0);
        check((vt.initialize)(converter.0, scaler.0, &GUID_WIC_PIXEL_FORMAT_32BPP_BGR, 0, std::ptr::null_mut(), 0.0, 0), "Converter.Initialize")?;
        let rect = WicRect { x: region.at.0 as i32, y: region.at.1 as i32, width: width as i32, height: height as i32 };
        check((vt.copy_pixels)(converter.0, &rect, width * 4, (out.len() * 4) as u32, out.as_mut_ptr() as *mut u8), "CopyPixels")?;
        out.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        Ok(())
    }
}

/// [`decode_region`] 要的範圍：整張圖縮放成 `scaled`，從 `at` 開始取
pub struct Region {
    pub scaled: (u32, u32),
    pub at: (u32, u32),
}

fn save(path: &str, pixels: &Pixels, container: &GUID) -> Result<(), String> {
    let (data, stride, mut format) = if pixels.alpha {
        (pixels.bgra.clone(), pixels.width * 4, GUID_WIC_PIXEL_FORMAT_32BPP_BGRA)
    } else {
        let (d, s) = to_bgr(pixels);
        (d, s, GUID_WIC_PIXEL_FORMAT_24BPP_BGR)
    };
    let wanted = format;
    let name = wide(&feather_core::paths::to_long_path(path));
    unsafe {
        let factory = factory()?;
        let mut obj: *mut c_void = std::ptr::null_mut();
        check((vtbl::<FactoryVtbl>(factory.0).create_stream)(factory.0, &mut obj), "CreateStream")?;
        let stream = Com(obj);
        check((vtbl::<StreamVtbl>(stream.0).initialize_from_filename)(stream.0, name.as_ptr(), GENERIC_WRITE), "InitializeFromFilename")?;
        let mut obj: *mut c_void = std::ptr::null_mut();
        check((vtbl::<FactoryVtbl>(factory.0).create_encoder)(factory.0, container, std::ptr::null(), &mut obj), "CreateEncoder")?;
        let encoder = Com(obj);
        check((vtbl::<EncoderVtbl>(encoder.0).initialize)(encoder.0, stream.0, WIC_BITMAP_ENCODER_NO_CACHE), "Initialize")?;
        let mut obj: *mut c_void = std::ptr::null_mut();
        let mut options: *mut c_void = std::ptr::null_mut();
        check((vtbl::<EncoderVtbl>(encoder.0).create_new_frame)(encoder.0, &mut obj, &mut options), "CreateNewFrame")?;
        let frame = Com(obj);
        let _options = Com(options);
        check((vtbl::<FrameVtbl>(frame.0).initialize)(frame.0, options), "Frame.Initialize")?;
        check((vtbl::<FrameVtbl>(frame.0).set_size)(frame.0, pixels.width, pixels.height), "SetSize")?;
        check((vtbl::<FrameVtbl>(frame.0).set_pixel_format)(frame.0, &mut format), "SetPixelFormat")?;
        if format != wanted {
            return Err("SetPixelFormat".into());
        }
        check((vtbl::<FrameVtbl>(frame.0).write_pixels)(frame.0, pixels.height, stride, data.len() as u32, data.as_ptr()), "WritePixels")?;
        check((vtbl::<FrameVtbl>(frame.0).commit)(frame.0), "Frame.Commit")?;
        check((vtbl::<EncoderVtbl>(encoder.0).commit)(encoder.0), "Commit")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgr_rows_are_padded() {
        let p = Pixels { width: 3, height: 2, bgra: (0..24).collect(), alpha: false };
        let (data, stride) = to_bgr(&p);
        assert_eq!(stride, 12);
        assert_eq!(&data[..9], &[0, 1, 2, 4, 5, 6, 8, 9, 10]);
        assert_eq!(&data[12..21], &[12, 13, 14, 16, 17, 18, 20, 21, 22]);
    }

    #[test]
    fn vtable_slots() {
        use std::mem::{offset_of, size_of};
        let slot = size_of::<usize>();
        assert_eq!(offset_of!(FactoryVtbl, create_encoder), 8 * slot);
        assert_eq!(offset_of!(FactoryVtbl, create_stream), 14 * slot);
        assert_eq!(offset_of!(FactoryVtbl, create_decoder_from_stream), 4 * slot);
        assert_eq!(offset_of!(FactoryVtbl, create_format_converter), 10 * slot);
        assert_eq!(offset_of!(FactoryVtbl, create_bitmap_scaler), 11 * slot);
        assert_eq!(offset_of!(StreamVtbl, initialize_from_memory), 16 * slot);
        assert_eq!(offset_of!(DecoderVtbl, get_frame), 13 * slot);
        assert_eq!(offset_of!(SourceVtbl<usize>, copy_pixels), 7 * slot);
        assert_eq!(offset_of!(SourceVtbl<usize>, initialize), 8 * slot);
        assert_eq!(offset_of!(StreamVtbl, initialize_from_filename), 15 * slot);
        assert_eq!(offset_of!(EncoderVtbl, create_new_frame), 10 * slot);
        assert_eq!(offset_of!(EncoderVtbl, commit), 11 * slot);
        assert_eq!(offset_of!(FrameVtbl, set_pixel_format), 6 * slot);
        assert_eq!(offset_of!(FrameVtbl, write_pixels), 10 * slot);
        assert_eq!(offset_of!(FrameVtbl, commit), 12 * slot);
    }
}
