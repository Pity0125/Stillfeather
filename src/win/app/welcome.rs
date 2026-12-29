//! 第一次啟動的歡迎畫面，以及更新之後跳出的「這版有什麼新的」。

use super::*;

impl App {
    /// 「三個小技巧」卡片的底（文字見 [`App::paint_welcome`]）
    pub(super) unsafe fn paint_welcome_card(&self, dc: HDC, r: RECT) {
        let p = &self.theme.pal;
        theme::card(dc, &r, self.theme.s(16), p.surface, Some(p.line), p, self.theme.dpi);
    }

    /// 「三個小技巧」卡片：第一次開啟（全新安裝）時在狀態列上方，只寫三個最有特色的操作——按住預覽鍵（空白鍵）預覽、
    /// 編輯路徑（Ctrl+E，照自訂的快速鍵）輸入路徑或指令、中鍵在新分頁開啟。一張卡片、一次看完，按 × 關掉就
    /// 不再顯示（不做好幾步的導覽，那種很容易被直接跳過）。回傳 × 的位置。
    pub(super) unsafe fn paint_welcome(&self, dc: HDC, r: RECT) -> RECT {
        let p = &self.theme.pal;
        let f = &self.theme.fonts;
        let s = |v: i32| self.theme.s(v);
        let pad = s(18);
        let close = RECT::new(r.right - s(10) - s(28), r.top + s(6), s(28), s(28));
        theme::draw_text(dc, &glyph::CLOSE.to_string(), &close, f.icon_small, p.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let title = RECT { left: r.left + pad, top: r.top + s(12), right: close.left - s(8), bottom: r.top + s(12) + f.body_height };
        theme::draw_text(dc, tr!("三個小技巧", "Three quick tips", "3 つのヒント"), &title, f.body_bold, p.ink, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        // 編輯路徑照目前的快速鍵（可以自訂；沒有快速鍵時寫「路徑列」）
        let edit_key = self.keymap.combos(feather_core::keymap::Cmd::EditPath).first().map(|c| c.display_label()).unwrap_or_else(|| tr!("路徑列", "Path bar", "パスバー").to_string());
        let preview_tip = match self.preview_combo() {
            Some(c) => (c.display_label(), tr!("按住預覽檔案，輕點留著", "Hold to preview; tap to keep it open", "押したままプレビュー、タップして開いたままにする")),
            None => (tr!("懸停", "Hover", "ホバー").to_string(), tr!("滑鼠停在檔案上就預覽", "Rest the pointer on a file to preview it", "ファイルにポインターを合わせるとプレビューできます")),
        };
        let tips = [
            preview_tip,
            (edit_key, tr!("輸入路徑或指令", "Type a path or a command", "パスまたはコマンドを入力してください")),
            (tr!("中鍵", "Middle-click", "中クリック").to_string(), tr!("在新分頁開啟資料夾", "Open a folder in a new tab", "フォルダーを新しいタブで開く")),
        ];
        let gap = s(20);
        let col_w = ((r.width() - pad * 2 - gap * 2) / 3).max(1);
        let chip_h = f.body_height + s(6);
        let top = title.bottom + s(8);
        for (i, (key, text)) in tips.iter().enumerate() {
            let x = r.left + pad + i as i32 * (col_w + gap);
            let chip_w = (theme::text_width(dc, key, f.body_small) + s(18)).min(col_w);
            let chip = RECT::new(x, top, chip_w, chip_h);
            theme::round_rect(dc, &chip, s(8), Some(p.background), Some(p.line));
            theme::draw_text(dc, key, &chip, f.body_small, p.ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            let tr_ = RECT { left: chip.right + s(10), top, right: x + col_w, bottom: top + chip_h };
            if tr_.right > tr_.left {
                theme::draw_text(dc, text, &tr_, f.body, p.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        close
    }

    /// 小技巧卡片的 ×：不再顯示（記進設定檔；記不進去時這次先收起，下次開啟還會出現）
    pub(in crate::win) fn dismiss_welcome(&mut self) {
        self.welcome = false;
        self.welcome_close = None;
        if self.settings.welcome_tips {
            let mut s = self.settings.clone();
            s.welcome_tips = false;
            if write_settings(&s).is_ok() {
                self.settings = s;
            }
        }
        self.relayout();
    }

    /// 更新後第一次開啟（主視窗，不是選擇器或拖出去的視窗）：記下這一版，比上次開的版本新就跳出「已更新到 …」視窗，
    /// 介紹這次加了什麼（依介面語言，見 feather_core::whatsnew）；這一版沒寫新功能時改在狀態列提示「看看新功能」。
    /// 記不進設定檔時不提示，免得每次開啟都提示一次。
    pub(super) fn check_whats_new(&mut self, had_settings: bool) {
        let current = crate::win::update::VERSION;
        let last = self.settings.last_version.clone();
        if last.as_deref() == Some(current) {
            return;
        }
        // 要跳出視窗：等真的跳出來了才記下這一版（還沒跳就關掉、或一直開著設定，下次開啟會再跳一次）
        if feather_core::whatsnew::should_show(last.as_deref(), current, had_settings)
            && !feather_core::whatsnew::since(last.as_deref(), current, WHATS_NEW_RELEASES).is_empty()
        {
            self.whats_new_popup = Some(last);
            unsafe {
                // 主視窗畫好就跳（WM_TIMER 排在重畫之後）
                SetTimer(self.hwnd, TIMER_WHATS_NEW, 30, std::ptr::null());
            }
            return;
        }
        let mut s = self.settings.clone();
        s.last_version = Some(current.to_string());
        if write_settings(&s).is_err() {
            return;
        }
        self.settings = s;
        if feather_core::whatsnew::should_show(last.as_deref(), current, had_settings) {
            self.whats_new = Some(current.to_string());
            unsafe {
                InvalidateRect(self.hwnd, &self.layout.footer, 0);
            }
        }
    }

    /// 跳出「已更新到 …」的時機：主視窗沒有縮小、沒有在改名、拖曳或跳出其他視窗；還不行就晚一點再試。
    /// 不等主視窗拿到前景、也不等滑鼠鍵盤停下來（和更新提醒不同）：剛按完「更新」的人就在等這個視窗
    pub(in crate::win) fn on_whats_new_timer(&mut self) {
        if self.whats_new_popup.is_none() {
            unsafe {
                KillTimer(self.hwnd, TIMER_WHATS_NEW);
            }
            return;
        }
        if unsafe { IsIconic(self.hwnd) != 0 } || !self.idle_for_prompt() {
            unsafe {
                SetTimer(self.hwnd, TIMER_WHATS_NEW, 300, std::ptr::null());
            }
            return;
        }
        unsafe {
            KillTimer(self.hwnd, TIMER_WHATS_NEW);
        }
        let Some(last) = self.whats_new_popup.take() else { return };
        let current = crate::win::update::VERSION;
        let releases = feather_core::whatsnew::since(last.as_deref(), current, WHATS_NEW_RELEASES);
        // 跳出來的這一刻才記下這一版；記不進設定檔就不跳（免得每次開啟都跳一次）
        let mut s = self.settings.clone();
        s.last_version = Some(current.to_string());
        if releases.is_empty() || write_settings(&s).is_err() {
            return;
        }
        self.settings = s;
        let (body, hidden) = feather_core::whatsnew::popup_text(&releases, feather_core::i18n::lang(), WHATS_NEW_ITEMS);
        let foot = if hidden > 0 {
            trn!(hidden; "還有 {hidden} 項，按「看所有新功能」查看。", "{hidden} more item: see All new features.", "{hidden} more items: see All new features.", "あと {hidden} 件：すべての新機能をご覧ください。")
        } else {
            tr!("之後也可以在說明（F1）的「新功能」再看一次。", "You can see this again under What's new in Help (F1).", "ヘルプ（F1）の「新機能」で、後からもう一度確認できます。").to_string()
        };
        self.hide_preview();
        crate::win::crashlog::crumb("更新後：介紹新功能");
        // Windows 允許時（安裝程式交出前景）拉到最前面；不允許只會在工作列閃一下
        unsafe {
            SetForegroundWindow(self.hwnd);
        }
        let choice = dialog::Spec::new(Icon::Info, &trf!("已更新到 {current}", "Updated to {current}", "{current} に更新しました"))
            .body(&body)
            .footnote(&foot)
            .buttons(vec![dialog::Button::primary(1, tr!("好", "OK", "OK")), dialog::Button::normal(2, tr!("看所有新功能", "All new features", "すべての新機能"))], 1)
            .width(520)
            .show(self.hwnd);
        if choice == 2 {
            self.open_whats_new();
        }
    }

    /// 狀態列的「看看新功能」：開說明的「新功能」，提示收起
    pub(in crate::win) fn open_whats_new(&mut self) {
        self.hide_preview();
        self.whats_new = None;
        self.whats_new_link = None;
        unsafe {
            InvalidateRect(self.hwnd, &self.layout.footer, 0);
        }
        crate::win::help::open(self.hwnd, crate::win::help::pages(&self.settings, &self.keymap), crate::win::help::Topic::WhatsNew);
    }
}
