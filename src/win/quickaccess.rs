//! 檔案總管「快速存取」裡釘選的資料夾（設定的「匯入與匯出」可以把它們複製到側欄）。
//!
//! 讀 Windows 的「常用資料夾」殼層資料夾，只挑釘選的（`System.Home.IsPinned`），常用但沒釘的不算。
//! 一個都沒讀到這個屬性時，改看右鍵選單有沒有「從快速存取取消釘選」。只讀，不改檔案總管的任何東西。
//!
//! 在背景執行緒讀：釘選的網路資料夾離線時 Windows 可能要等很久，設定視窗照常重畫，太久就放棄。

use super::device::{boolean, children, context_menu, display_name, is_folder, item_from_name, ComInit};
use super::sys::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

// 要寫「shell:::」：只寫「::」開不起來
const FREQUENT_FOLDERS: &str = "shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}";
const QUICK_ACCESS: &str = "shell:::{679F85CB-0220-4080-B29B-5540CC05AAB6}";
const PKEY_IS_PINNED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x30C8EEF4_A832_41E2_AB32_E3C3CA28FD29), pid: 4 };
/// 檔案系統的完整路徑（虛擬資料夾沒有）
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
const GIVE_UP: Duration = Duration::from_secs(30);

fn unreadable() -> String {
    tr!("讀不到檔案總管的「快速存取」。", "Couldn't read File Explorer's Quick Access.", "エクスプローラーのクイックアクセスを読み取れませんでした。").to_string()
}

/// 釘選的資料夾，依檔案總管的順序
fn pinned_folders() -> Result<Vec<String>, String> {
    let _com = ComInit::new();
    unsafe {
        let folder = item_from_name(FREQUENT_FOLDERS).or_else(|| item_from_name(QUICK_ACCESS)).ok_or_else(unreadable)?;
        let items = children(&folder, false, None).map_err(|_| unreadable())?;
        let mut pinned: Vec<_> = items.iter().filter(|(_, i)| boolean(i, &PKEY_IS_PINNED) == Some(true)).collect();
        if pinned.is_empty() {
            pinned = items.iter().filter(|(_, i)| context_menu(i).is_some_and(|cm| super::shellmenu::has_verb(cm, "unpinfromhome"))).collect();
        }
        Ok(pinned.into_iter().filter(|(_, i)| is_folder(i)).filter_map(|(_, i)| display_name(i, SIGDN_FILESYSPATH)).collect())
    }
}

/// 讀檔案總管釘選的資料夾。等待時 `owner` 照常重畫但不能操作
pub fn read_pins(owner: HWND) -> Result<Vec<String>, String> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(pinned_folders());
    });
    let start = Instant::now();
    let mut quit = None;
    unsafe {
        EnableWindow(owner, 0);
        let old = SetCursor(LoadCursorW(0, super::settings_dialog::IDC_WAIT as *const u16));
        let result = loop {
            match receive.recv_timeout(Duration::from_millis(15)) {
                Ok(r) => break r,
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(unreadable()),
                Err(mpsc::RecvTimeoutError::Timeout) if start.elapsed() > GIVE_UP => break Err(unreadable()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let mut msg: MSG = std::mem::zeroed();
            while quit.is_none() && PeekMessageW(&mut msg, 0, 0, 0, 1 /* PM_REMOVE */) != 0 {
                if msg.message == 0x0012 /* WM_QUIT */ {
                    quit = Some(msg.wParam as i32);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        };
        EnableWindow(owner, 1);
        SetCursor(old);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
        result
    }
}
