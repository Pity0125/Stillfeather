//! 設定的匯出與匯入（Windows 這一邊：這台電腦的資料夾位置、讀寫檔案）。檔案格式見 feather_core::transfer，
//! 按鈕在設定視窗的「匯入與匯出」。

use super::app::{self, App};
use super::fs;
use super::customicons;
use feather_core::customicons::Pictures;
use feather_core::folderviews::FolderViews;
use feather_core::notes::Notes;
use feather_core::settings::Settings;
use feather_core::status::Statuses;
use feather_core::transfer::{self, Package};

/// 匯入前自動存的那一份（和設定檔放在同一個資料夾）
pub const BEFORE_IMPORT: &str = "before-import.json";

/// 匯出檔裡的代號在這台電腦上是哪個資料夾
pub fn roots() -> Vec<(&'static str, String)> {
    [
        (transfer::DESKTOP, &fs::FOLDERID_DESKTOP),
        (transfer::DOCUMENTS, &fs::FOLDERID_DOCUMENTS),
        (transfer::DOWNLOADS, &fs::FOLDERID_DOWNLOADS),
        (transfer::PICTURES, &fs::FOLDERID_PICTURES),
        (transfer::MUSIC, &fs::FOLDERID_MUSIC),
        (transfer::VIDEOS, &fs::FOLDERID_VIDEOS),
        (transfer::ONEDRIVE, &fs::FOLDERID_SKYDRIVE),
        (transfer::PROFILE, &fs::FOLDERID_PROFILE),
    ]
    .into_iter()
    .filter_map(|(token, id)| fs::known_folder(id).map(|path| (token, path)))
    .collect()
}

/// 匯出檔的文字：`settings`、側欄圖片、背景圖與位置圖示由呼叫的人給（設定視窗裡看到的樣子），資料夾檢視、備註與狀態用目前的
pub fn text(settings: &Settings, logo: Option<Vec<u8>>, background: Option<Vec<u8>>, icons: &Pictures) -> Result<String, String> {
    let (views, notes, statuses) = match app::app_opt() {
        Some(a) => {
            a.notes_reload();
            (a.views.clone(), a.note_store.notes.clone(), a.note_store.statuses.clone())
        }
        None => (FolderViews::default(), Notes::default(), Statuses::default()),
    };
    let background = background.as_deref().filter(|b| feather_core::background::jpeg_size(b).is_some());
    transfer::export(settings, &views, &notes, &statuses, logo.as_deref().filter(|_| settings.custom_logo), background, icons, super::update::VERSION, &roots())
}

/// 讀一個匯出檔（整份看得懂才回傳）
pub fn read(path: &str) -> Result<Package, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > transfer::MAX_FILE_BYTES {
        return Err(tr!("這不是 Stillfeather 匯出的設定檔。", "This isn't a settings file exported by Stillfeather.", "これはStillfeatherからエクスポートされた設定ファイルではありません。").into());
    }
    let text = std::fs::read_to_string(path).map_err(|_| tr!("讀不到這個檔案。", "Can't read this file.", "このファイルを読み取れません。").to_string())?;
    let mut p = transfer::import(&text, &roots())?;
    // 背景圖真的能解碼才帶進來
    if p.background.as_deref().is_some_and(|b| !super::background::decodable(b)) {
        p.background = None;
        p.settings.background.enabled = false;
    }
    Ok(p)
}

/// 匯入前給使用者看的內容摘要
pub fn summary(p: &Package) -> String {
    let pins = p.settings.favorites.len();
    let groups = p.settings.bookmark_groups.len();
    let views = p.views.len();
    let notes = p.notes.len();
    let mut lines = vec![
        trf!("・{pins} 個釘選的資料夾、{groups} 個側欄標籤", "• {pins} pinned folders, {groups} sidebar sections", "• ピン留めしたフォルダー {pins} 個、サイドバーのセクション {groups} 個"),
        trf!("・{views} 個資料夾的檢視方式", "• View settings for {views} folders", "• {views} 個のフォルダーの表示設定"),
        trf!("・{notes} 則備註", "• {notes} notes", "• {notes} 件のメモ"),
    ];
    // 沒用過狀態的人不必看到「0 個狀態」
    let statuses = p.statuses.len();
    if statuses > 0 {
        lines.push(trf!("・{statuses} 個狀態", "• {statuses} statuses", "• {statuses} 件の状態"));
    }
    if p.logo.is_some() {
        lines.push(tr!("・側欄圖片", "• Sidebar picture", "• サイドバーの画像").to_string());
    }
    if p.background.is_some() {
        lines.push(tr!("・背景圖", "• Background picture", "• 背景画像").to_string());
    }
    let icons = p.icons.len();
    if icons > 0 {
        lines.push(trf!("・{icons} 個自訂圖示", "• {icons} custom icons", "• カスタムアイコン {icons} 個"));
    }
    lines.join("\n")
}

/// 釘選的資料夾裡，這台電腦上沒有的幾個（網路位置不查：斷線時要等很久）
fn missing_pins(s: &Settings) -> usize {
    s.favorites.iter().filter(|p| feather_core::paths::unc_server(p).is_none() && !std::path::Path::new(p).is_dir()).count()
}

impl App {
    /// 套用匯入的內容。先把目前的設定存一份（存不了就不匯入），設定整個換掉，資料夾檢視與備註併進去
    pub(super) fn import_settings(&mut self, p: Package) {
        match self.apply_package(p) {
            Ok((language_changed, missing)) => {
                let mut footer = tr!("已匯入設定", "Settings imported", "設定をインポートしました").to_string();
                if missing > 0 {
                    footer.push_str(&trf!("；有 {missing} 個釘選的資料夾這台電腦上沒有", "; {missing} pinned folders don't exist on this PC", "；ピン留めされたフォルダーのうち{missing}件がこのPCに存在しません"));
                }
                self.set_footer(footer);
                if let Some(lang) = language_changed {
                    self.offer_language_restart(lang);
                }
            }
            Err(e) => self.show_error(&trf!("匯入失敗，設定沒有改變：{e}", "Import failed and nothing was changed: {e}", "インポートに失敗し、何も変更されませんでした: {e}")),
        }
    }

    fn apply_package(&mut self, p: Package) -> Result<(Option<feather_core::i18n::Lang>, usize), String> {
        let dir = feather_core::paths::parent(&app::settings_path()?).ok_or(tr!("設定檔位置無效。", "Invalid settings file location.", "設定ファイルの場所が無効です。"))?;
        let current = self.settings.clone();
        let logo = app::logo_path().ok().and_then(|path| std::fs::read(path).ok());
        // 位置圖示關著也備份：匯入的內容有圖示時，現在這一套會被換掉
        let old_icons = customicons::pictures(&customicons::Changes::new());
        app::write_atomic(&feather_core::paths::join(&dir, BEFORE_IMPORT), &text(&current, logo, super::background::saved(), &old_icons)?)?;

        // 這台電腦自己的狀態留著
        let mut new = p.settings;
        new.recent_searches = current.recent_searches.clone();
        new.last_version = current.last_version.clone();
        new.welcome_tips = current.welcome_tips;
        if let Some(bytes) = &p.logo {
            app::write_atomic_bytes(&app::logo_path()?, bytes)?;
        }
        let picture = super::background::path()?;
        let old = std::fs::read(&picture).ok();
        if let Some(bytes) = &p.background {
            app::write_atomic_bytes(&picture, bytes)?;
        }
        let icons = if p.icons.is_empty() { Ok(()) } else { customicons::replace_all(&p.icons) };
        if let Err(e) = icons.and_then(|_| app::write_settings(&new)) {
            // 位置圖示也放回去
            if !p.icons.is_empty() {
                let _ = customicons::replace_all(&old_icons);
            }
            // 設定沒寫成：原本的背景圖放回去
            if p.background.is_some() {
                let _ = match &old {
                    Some(bytes) => app::write_atomic_bytes(&picture, bytes),
                    None => std::fs::remove_file(&picture).map_err(|e| e.to_string()),
                };
            }
            return Err(e);
        }

        let mut views = self.views.clone();
        views.apply_changes(&FolderViews::default(), &p.views);
        app::write_folder_views(&views)?;
        self.views = views;
        self.notes_change(|notes| notes.merge(&p.notes))?;
        if !p.statuses.live_is_empty() {
            self.status_change(|statuses| statuses.merge(&p.statuses))?;
            self.track_all_statuses();
        }

        let language = new.language.resolve(super::sys::system_ui_langid());
        let missing = missing_pins(&new);
        self.show_hidden = new.show_hidden;
        self.apply_settings(new);
        self.apply_view();
        for side in self.ws.visible_sides() {
            if let Some(id) = self.ws.current(*side) {
                if self.tabs.get(&id).is_some_and(|t| !t.search_mode && !t.path.is_empty()) {
                    self.refresh_tab(id);
                }
            }
        }
        Ok(((language != feather_core::i18n::lang()).then_some(language), missing))
    }
}
