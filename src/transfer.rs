//! 設定的匯出與匯入（換電腦用，見設定視窗的「匯入與匯出」）。
//!
//! 一個 JSON 檔：設定、每個資料夾的檢視、備註、狀態、自訂的側欄圖片、背景圖與位置圖示。
//!
//! - 桌面、文件、下載等資料夾和使用者資料夾底下的路徑寫成代號（`%DESKTOP%\…`、`%USERPROFILE%\…`），
//!   匯入時換成那台電腦的位置：換了帳號名稱、桌面改由 OneDrive 保管都對得上
//! - 不包含：Windows 整合（寫在登錄，每台電腦自己決定）、最近的搜尋、分頁與視窗位置

use crate::background;
use crate::base64;
use crate::brand::Logo;
use crate::customicons::{self, Pictures};
use crate::folderviews::FolderViews;
use crate::json::{self, Value};
use crate::notes::Notes;
use crate::paths;
use crate::settings::Settings;
use crate::status::Statuses;

/// 匯入的檔案最大多少（備註檔本身最多 32 MB）
pub const MAX_FILE_BYTES: u64 = 80 * 1024 * 1024;

const KIND: &str = "Stillfeather-Settings";
const VERSION: i64 = 1;

/// 代號。和這台電腦的實際位置一起傳進來（[`export`]、[`import`] 的 `roots`）
pub const DESKTOP: &str = "%DESKTOP%";
pub const DOCUMENTS: &str = "%DOCUMENTS%";
pub const DOWNLOADS: &str = "%DOWNLOADS%";
pub const PICTURES: &str = "%PICTURES%";
pub const MUSIC: &str = "%MUSIC%";
pub const VIDEOS: &str = "%VIDEOS%";
pub const ONEDRIVE: &str = "%ONEDRIVE%";
pub const PROFILE: &str = "%USERPROFILE%";

/// 不匯出的設定：這台電腦自己的狀態
const LOCAL_KEYS: [&str; 3] = ["RecentSearches", "LastVersion", "WelcomeTips"];
/// 值是使用者打的字，裡面像路徑的部分不換
const TEXT_KEYS: [&str; 2] = ["Text", "Query"];

/// 匯出檔的內容
#[derive(Debug)]
pub struct Package {
    pub settings: Settings,
    pub views: FolderViews,
    pub notes: Notes,
    /// 舊版匯出的檔案沒有這一段：是空的
    pub statuses: Statuses,
    pub logo: Option<Vec<u8>>,
    /// 背景圖（JPEG）：這裡只看檔頭，能不能解碼由 win/backup.rs 檢查
    pub background: Option<Vec<u8>>,
    /// 自訂的位置圖示（舊版匯出的檔案沒有這一段：是空的）
    pub icons: Pictures,
}

/// 路徑開頭是某個 `roots` 的資料夾時換成它的代號。好幾個都符合時取最深的那一個
fn to_portable(value: &str, roots: &[(&str, String)]) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for (token, root) in roots {
        let root = root.trim_end_matches('\\');
        // 磁碟根目錄不換（代號指到整顆磁碟時，其他路徑全會被換掉）
        if root.len() < 3 {
            continue;
        }
        let Some(head) = value.get(..root.len()) else { continue };
        let rest = &value[root.len()..];
        if !(rest.is_empty() || rest.starts_with('\\')) || !paths::eq_ignore_case(head, root) {
            continue;
        }
        if best.as_ref().is_none_or(|(len, _)| root.len() > *len) {
            best = Some((root.len(), format!("{token}{rest}")));
        }
    }
    best.map(|(_, v)| v)
}

/// 代號換成這台電腦的位置
fn to_local(value: &str, roots: &[(&str, String)]) -> Option<String> {
    roots.iter().find_map(|(token, root)| {
        let rest = value.strip_prefix(token)?;
        (rest.is_empty() || rest.starts_with('\\')).then(|| {
            let joined = format!("{}{rest}", root.trim_end_matches('\\'));
            // 「D:」要寫成「D:\」
            if joined.len() == 2 && joined.ends_with(':') {
                format!("{joined}\\")
            } else {
                joined
            }
        })
    })
}

/// 走過每一個字串值
fn rewrite(value: &mut Value, change: &dyn Fn(&str) -> Option<String>) {
    match value {
        Value::Str(s) => {
            if let Some(new) = change(s) {
                *s = new;
            }
        }
        Value::Arr(items) => items.iter_mut().for_each(|v| rewrite(v, change)),
        Value::Obj(items) => items.iter_mut().filter(|(k, _)| !TEXT_KEYS.contains(&k.as_str())).for_each(|(_, v)| rewrite(v, change)),
        _ => {}
    }
}

fn parsed(text: &str, change: &dyn Fn(&str) -> Option<String>) -> Result<Value, String> {
    let mut value = json::parse(text)?;
    rewrite(&mut value, change);
    Ok(value)
}

/// 匯出檔的文字。`roots`：（代號, 這台電腦上的資料夾）
#[allow(clippy::too_many_arguments)]
pub fn export(settings: &Settings, views: &FolderViews, notes: &Notes, statuses: &Statuses, logo: Option<&[u8]>, background: Option<&[u8]>, icons: &Pictures, app_version: &str, roots: &[(&str, String)]) -> Result<String, String> {
    let portable = |v: &str| to_portable(v, roots);
    let mut main = parsed(&settings.to_json(), &portable)?;
    if let Value::Obj(items) = &mut main {
        items.retain(|(k, _)| !LOCAL_KEYS.contains(&k.as_str()));
    }
    let views = parsed(&views.to_json(), &portable)?;
    let notes = parsed(&notes.live_only().to_json(), &portable)?;
    // 收起來的（在資源回收筒裡的）和這台電腦才有用的檔案識別碼不匯出
    let statuses = parsed(&statuses.portable().to_json(), &portable)?;
    let logo = logo.map_or("null".to_string(), |b| json::quote(&base64::encode(b)));
    // 沒有背景圖時不寫這一段，檔案和以前一樣
    let background = background.map_or(String::new(), |b| format!(",\n\"Background\": {}", json::quote(&base64::encode(b))));
    let icons = if icons.is_empty() { String::new() } else { format!(",\n\"Icons\": {}", customicons::to_json(icons)) };
    Ok(format!(
        "{{\n\"Kind\": {},\n\"Version\": {VERSION},\n\"App\": {},\n\"Settings\": {},\n\"FolderViews\": {},\n\"Notes\": {},\n\"Statuses\": {},\n\"Logo\": {logo}{background}{icons}\n}}\n",
        json::quote(KIND),
        json::quote(app_version),
        json::write(&main),
        json::write(&views),
        json::write(&notes),
        json::write(&statuses),
    ))
}

/// 讀匯出檔。整份都看得懂才回傳（任何一部分壞掉就什麼都不改）
pub fn import(text: &str, roots: &[(&str, String)]) -> Result<Package, String> {
    let not_ours = || tr!("這不是 Stillfeather 匯出的設定檔。", "This isn't a settings file exported by Stillfeather.", "これはStillfeatherからエクスポートされた設定ファイルではありません。").to_string();
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(not_ours());
    }
    let mut root = json::parse(text).map_err(|_| not_ours())?;
    if !matches!(root.get("Kind"), Some(Value::Str(k)) if k == KIND) {
        return Err(not_ours());
    }
    if !matches!(root.get("Version"), Some(Value::Num(v)) if *v <= VERSION as f64) {
        return Err(tr!("這個設定檔是較新版本的 Stillfeather 匯出的，請先更新。", "This settings file comes from a newer version of Stillfeather. Update Stillfeather first.", "この設定ファイルは新しいバージョンのStillfeatherで作成されています。先にStillfeatherを更新してください。").to_string());
    }
    rewrite(&mut root, &|v| to_local(v, roots));
    let part = |name: &str| root.get(name).filter(|v| matches!(v, Value::Obj(_))).map(json::write);
    let mut settings = Settings::from_json(&part("Settings").ok_or_else(not_ours)?)?;
    let views = match part("FolderViews") {
        Some(t) => FolderViews::from_json(&t)?,
        None => FolderViews::default(),
    };
    let notes = match part("Notes") {
        Some(t) => Notes::from_json(&t)?,
        None => Notes::default(),
    };
    let statuses = match part("Statuses") {
        Some(t) => Statuses::from_json(&t)?,
        None => Statuses::default(),
    };
    let logo = match root.get("Logo") {
        Some(Value::Str(s)) => base64::decode(s).filter(|b| Logo::decode(b).is_some()),
        _ => None,
    };
    let picture = match root.get("Background") {
        Some(Value::Str(s)) => base64::decode(s).filter(|b| background::jpeg_size(b).is_some()),
        _ => None,
    };
    let icons = customicons::from_json(root.get("Icons"));
    settings.custom_logo &= logo.is_some();
    settings.custom_icons &= !icons.is_empty();
    settings.background.enabled &= picture.is_some();
    settings.validate()?;
    Ok(Package { settings, views, notes, statuses, logo, background: picture, icons })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::searchquery::Ymd;
    use crate::status::{FileKey, Mark, Record, State};

    fn roots(home: &str, desktop: &str) -> Vec<(&'static str, String)> {
        vec![(DESKTOP, desktop.to_string()), (DOCUMENTS, format!(r"{home}\Documents")), (PROFILE, home.to_string())]
    }

    #[test]
    fn paths_move_to_the_other_computer() {
        let old = roots(r"C:\Users\amy", r"C:\Users\amy\OneDrive\桌面");
        let new = roots(r"C:\Users\Bob Chen", r"C:\Users\Bob Chen\Desktop");
        let mut s = Settings::default();
        s.favorites = vec![
            r"C:\Users\amy\OneDrive\桌面".into(),
            r"c:\users\AMY\OneDrive\桌面\專案".into(),
            r"C:\Users\amy\Documents".into(),
            r"C:\Users\amy\code".into(),
            r"C:\Users\amyx\other".into(),
            r"D:\照片".into(),
        ];
        s.bookmark_groups = vec![("工作".into(), vec![r"C:\Users\amy\code".into()])];
        s.start_folder = Some(r"C:\Users\amy".into());
        let mut notes = Notes::default();
        notes.set(r"C:\Users\amy\code\a.txt", r"C:\Users\amy 裡的說明");
        let mut statuses = Statuses::default();
        let waiting = Mark::new(State::Waiting, Ymd::new(2027, 1, 5));
        statuses.set(r"C:\Users\amy\code\a.txt", Some(waiting));
        statuses.set_file(r"C:\Users\amy\code\a.txt", Some(FileKey { volume: 1, id: 2 }));
        let text = export(&s, &FolderViews::default(), &notes, &statuses, None, None, &Pictures::new(), "0.2.5", &old).unwrap();
        assert!(!text.to_lowercase().contains(r"c:\\users\\amy\\"), "{text}");
        assert!(text.contains(r"%DESKTOP%\\專案"), "{text}");
        let got = import(&text, &new).unwrap();
        assert_eq!(
            got.settings.favorites,
            [
                r"C:\Users\Bob Chen\Desktop",
                r"C:\Users\Bob Chen\Desktop\專案",
                r"C:\Users\Bob Chen\Documents",
                r"C:\Users\Bob Chen\code",
                r"C:\Users\amyx\other",
                r"D:\照片",
            ]
        );
        assert_eq!(got.settings.bookmark_groups, [("工作".to_string(), vec![r"C:\Users\Bob Chen\code".to_string()])]);
        assert_eq!(got.settings.start_folder.as_deref(), Some(r"C:\Users\Bob Chen"));
        // 備註的路徑換了，使用者打的字不動
        assert_eq!(got.notes.get(r"C:\Users\Bob Chen\code\a.txt"), Some(r"C:\Users\amy 裡的說明"));
        // 狀態和到期日跟著換路徑；這台電腦的檔案識別碼不帶過去
        assert_eq!(got.statuses.record(r"C:\Users\Bob Chen\code\a.txt"), Some(Record { mark: waiting, file: None }));
    }

    #[test]
    fn a_folder_on_a_whole_drive() {
        let new: Vec<(&str, String)> = vec![(DOCUMENTS, r"D:\".to_string())];
        assert_eq!(to_local("%DOCUMENTS%", &new).as_deref(), Some(r"D:\"));
        assert_eq!(to_local(r"%DOCUMENTS%\a", &new).as_deref(), Some(r"D:\a"));
        assert_eq!(to_local("%DOCUMENTS%x", &new), None);
        // 代號指到整顆磁碟時匯出不換
        assert_eq!(to_portable(r"D:\a", &new), None);
    }

    #[test]
    fn keeps_every_setting_except_the_local_state() {
        let roots = roots(r"C:\Users\amy", r"C:\Users\amy\Desktop");
        let mut s = Settings { sidebar_width: 301, show_hidden: true, last_version: Some("0.2.4".into()), welcome_tips: true, custom_logo: true, ..Settings::default() };
        s.recent_searches.push(crate::recent::RecentSearch { text: "私人的搜尋".into(), global: true, recursive: true, category: crate::category::Category::All, date: None, size: None });
        s.add_group("照片", None).unwrap();
        let logo = Logo::from_decoded(2, 2, vec![0xFF00_00FF; 4]).unwrap().encode();
        let text = export(&s, &FolderViews::default(), &Notes::default(), &Statuses::default(), Some(&logo), None, &Pictures::new(), "0.2.5", &roots).unwrap();
        let got = import(&text, &roots).unwrap();
        assert_eq!(got.logo.as_deref(), Some(logo.as_slice()));
        assert!(got.settings.custom_logo);
        assert!(!text.contains("私人的搜尋"));
        assert!(got.settings.recent_searches.is_empty());
        assert_eq!(got.settings.last_version, None);
        let expected = Settings { recent_searches: Vec::new(), last_version: None, welcome_tips: got.settings.welcome_tips, ..s };
        assert_eq!(got.settings, expected);
    }

    #[test]
    fn refuses_other_files() {
        let roots = roots(r"C:\Users\amy", r"C:\Users\amy\Desktop");
        for bad in ["", "hello", "[1]", "{}", r#"{"Kind":"Stillfeather-Settings","Version":1}"#, r#"{"Kind":"Stillfeather-Settings","Version":9,"Settings":{}}"#, r#"{"ThemeMode":"Dark"}"#] {
            assert!(import(bad, &roots).is_err(), "{bad}");
        }
        // 設定裡有壞掉的值：整份不匯入
        assert!(import(r#"{"Kind":"Stillfeather-Settings","Version":1,"Settings":{"SidebarWidth":"寬"}}"#, &roots).is_err());
    }

    #[test]
    fn the_background_travels_along() {
        let roots = roots(r"C:\Users\amy", r"C:\Users\amy\Desktop");
        let look = background::Look { enabled: true, opacity: 75, blur: 20, align: background::Align { x: 0, y: 2 }, title_bar: false, title_blur: Some(40) };
        let s = Settings { background: look, ..Settings::default() };
        let picture = background::tests::jpeg_header(1920, 1080);
        let write = |s: &Settings, picture: Option<&[u8]>| export(s, &FolderViews::default(), &Notes::default(), &Statuses::default(), None, picture, &Pictures::new(), "0.2.9", &roots).unwrap();
        let got = import(&write(&s, Some(&picture)), &roots).unwrap();
        assert_eq!((got.settings.background, got.background), (look, Some(picture)));
        // 圖片壞掉：略過並關掉，其他值留著
        for broken in [None, Some(&b"not a picture"[..])] {
            let got = import(&write(&s, broken), &roots).unwrap();
            assert!(got.background.is_none());
            assert_eq!(got.settings.background, background::Look { enabled: false, ..look });
        }
        // 沒設背景圖的匯出檔不多寫東西
        assert!(!write(&Settings::default(), None).contains("\"Background\""));
    }

    #[test]
    fn a_broken_picture_is_left_out() {
        let roots = roots(r"C:\Users\amy", r"C:\Users\amy\Desktop");
        let got = import(r#"{"Kind":"Stillfeather-Settings","Version":1,"Settings":{"CustomLogo":true},"Logo":"AAAA"}"#, &roots).unwrap();
        assert!(got.logo.is_none() && !got.settings.custom_logo);
        // 沒有「Statuses」的舊匯出檔照樣讀得進來
        assert!(got.statuses.is_empty());
    }

    #[test]
    fn custom_icons_come_along() {
        let on = Settings { custom_icons: true, ..Settings::default() };
        let export = |icons: &Pictures| export(&on, &FolderViews::default(), &Notes::default(), &Statuses::default(), None, None, icons, "0.3.0", &[]).unwrap();
        let icons: Pictures = [("desktop", Logo { width: 1, height: 1, pixels: vec![0xFF12_3456] }.encode())].into();
        let got = import(&export(&icons), &[]).unwrap();
        assert!(got.settings.custom_icons);
        assert_eq!(got.icons, icons);
        // 沒有圖（或舊版的檔案）：不寫這一段，匯入後是關的
        let text = export(&Pictures::new());
        assert!(!text.contains("\"Icons\""));
        let got = import(&text, &[]).unwrap();
        assert!(got.icons.is_empty() && !got.settings.custom_icons);
    }
}
