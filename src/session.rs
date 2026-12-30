//! 上次關閉時的分頁（`session.json`，和設定檔放在同一個資料夾）。設定「還原上次的分頁」開著時，
//! 主視窗正常關閉或 Windows 登出、關機時寫入，下次啟動照原樣開回來：左右欄的分頁、各欄選取的分頁、雙欄與作用中的欄。
//!
//! 鎖定的分頁不管「起始畫面」怎麼設都記下來；不是「繼續上次的分頁」時只記它們（見 [`Session::locked_tabs`]）。
//! 只記資料夾路徑（不記上一頁、下一頁與搜尋）。啟動時讀完就刪掉、正常關閉時再寫：
//! 某個分頁的資料夾讓 Stillfeather 當掉時，下次不會再開回那個分頁而一直當掉。
//!
//! 獨立視窗（拖出去的分頁）各自寫一份 `session-window-<程序編號>.json`（格式相同）：Windows 登出、關機時，
//! 或它是最後一個關掉的 Stillfeather 視窗時。下次啟動時主視窗把它們的分頁併進來，當成額外的分頁。

use crate::json::{self, Value};
use crate::paths;

/// 每一欄最多還原幾個分頁
pub const MAX_TABS: usize = 50;
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
pub const FILE_NAME: &str = "session.json";
/// 獨立視窗的分頁記錄：`session-window-<程序編號>.json`
pub const WINDOW_PREFIX: &str = "session-window-";

/// 獨立視窗的分頁記錄的檔名
pub fn window_file_name(pid: u32) -> String {
    format!("{WINDOW_PREFIX}{pid}.json")
}

/// 這個檔名是不是獨立視窗的分頁記錄（不分大小寫）
pub fn is_window_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.strip_prefix(WINDOW_PREFIX).and_then(|r| r.strip_suffix(".json")).is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideTabs {
    pub tabs: Vec<String>,
    /// 選取的分頁（`tabs` 的索引）
    pub selected: usize,
    /// 鎖定的分頁（`tabs` 的索引）
    pub locked: Vec<usize>,
}

impl SideTabs {
    /// 只留下 `keep`（路徑、是不是鎖定的）的分頁；選取與鎖定跟著原本的分頁走，選取的不在了就選第一個
    pub fn retain(&mut self, mut keep: impl FnMut(&str, bool) -> bool) {
        let kept: Vec<usize> = (0..self.tabs.len()).filter(|&i| keep(&self.tabs[i], self.locked.contains(&i))).collect();
        self.selected = kept.iter().position(|&i| i == self.selected).unwrap_or(0);
        self.locked = (0..kept.len()).filter(|&n| self.locked.contains(&kept[n])).collect();
        self.tabs = kept.iter().map(|&i| std::mem::take(&mut self.tabs[i])).collect();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub dual: bool,
    /// 作用中的欄：0 左、1 右
    pub active: usize,
    pub left: SideTabs,
    pub right: SideTabs,
}

impl Session {
    /// 沒有可以還原的分頁
    pub fn is_empty(&self) -> bool {
        self.left.tabs.is_empty() && self.right.tabs.is_empty()
    }

    /// 整理成可以直接還原的樣子：去掉不是完整路徑的、超過上限的；左欄空了就把右欄移過去；選取與作用中的欄落在範圍內。
    pub fn sanitize(mut self) -> Session {
        for side in [&mut self.left, &mut self.right] {
            side.retain(|p, _| !p.trim().is_empty() && (paths::is_fully_qualified(p) || paths::unc_server(p).is_some() || p == paths::DRIVES_PAGE || p == paths::NETWORK_PAGE));
            // 太多時先拿掉後面沒鎖定的
            if side.tabs.len() > MAX_TABS {
                let selected = side.selected;
                let mut free = MAX_TABS.saturating_sub(side.locked.len());
                side.retain(|_, locked| {
                    let keep = locked || free > 0;
                    free -= (!locked && free > 0) as usize;
                    keep
                });
                if selected >= MAX_TABS {
                    side.selected = MAX_TABS - 1;
                }
                side.tabs.truncate(MAX_TABS);
                side.locked.retain(|&i| i < MAX_TABS);
            }
            side.selected = side.selected.min(side.tabs.len().saturating_sub(1));
        }
        if self.left.tabs.is_empty() {
            self.left = std::mem::take(&mut self.right);
        }
        if self.right.tabs.is_empty() {
            self.dual = false;
        }
        if !self.dual || self.active > 1 {
            self.active = 0;
        }
        self
    }

    /// 鎖定的分頁（左欄的在前）
    pub fn locked_tabs(&self) -> Vec<String> {
        [&self.left, &self.right].into_iter().flat_map(|s| s.locked.iter().filter_map(|&i| s.tabs.get(i).cloned())).collect()
    }

    pub fn to_json(&self) -> String {
        let side = |s: &SideTabs| {
            let tabs: Vec<String> = s.tabs.iter().map(|t| format!("      {}", json::quote(t))).collect();
            let list = if tabs.is_empty() { "[]".to_string() } else { format!("[\n{}\n    ]", tabs.join(",\n")) };
            let locked = if s.locked.is_empty() { String::new() } else { format!(",\n    \"Locked\": [{}]", s.locked.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")) };
            format!("{{\n    \"Tabs\": {list},\n    \"Selected\": {}{locked}\n  }}", s.selected)
        };
        format!(
            "{{\n  \"Version\": 1,\n  \"Dual\": {},\n  \"Active\": {},\n  \"Left\": {},\n  \"Right\": {}\n}}",
            self.dual,
            self.active,
            side(&self.left),
            side(&self.right)
        )
    }

    pub fn from_json(text: &str) -> Result<Session, String> {
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(tr!("分頁記錄超過大小限制。", "The tab record is larger than the size limit.", "タブのレコードがサイズ制限を超えています。").into());
        }
        let root = json::parse(text)?;
        if !matches!(root, Value::Obj(_)) {
            return Err(tr!("分頁記錄必須是 JSON 物件。", "The tab record must be a JSON object.", "タブのレコードはJSONオブジェクトである必要があります。").into());
        }
        let mut s = Session::default();
        match root.get("Dual") {
            None | Some(Value::Null) => {}
            Some(Value::Bool(b)) => s.dual = *b,
            Some(_) => return Err(tr!("Dual 必須是 true 或 false。", "Dual must be true or false.", "Dualはtrueまたはfalseである必要があります。").into()),
        }
        s.active = index(&root, "Active")?;
        for (key, slot) in [("Left", &mut s.left), ("Right", &mut s.right)] {
            match root.get(key) {
                None | Some(Value::Null) => {}
                Some(v @ Value::Obj(_)) => {
                    match v.get("Tabs") {
                        None | Some(Value::Null) => {}
                        Some(Value::Arr(items)) => {
                            for item in items {
                                match item {
                                    Value::Str(p) => slot.tabs.push(p.clone()),
                                    _ => return Err(tr!("分頁必須是字串陣列。", "Tabs must be an array of strings.", "Tabsは文字列の配列である必要があります。").into()),
                                }
                            }
                        }
                        Some(_) => return Err(tr!("分頁必須是字串陣列。", "Tabs must be an array of strings.", "Tabsは文字列の配列である必要があります。").into()),
                    }
                    slot.selected = index(v, "Selected")?;
                    // 看不懂的略過，不要因此連分頁都不還原
                    if let Some(Value::Arr(items)) = v.get("Locked") {
                        slot.locked = items.iter().filter_map(|n| if let Value::Num(n) = n { Some(*n as usize) } else { None }).filter(|&i| i < slot.tabs.len()).collect();
                        slot.locked.sort_unstable();
                        slot.locked.dedup();
                    }
                }
                Some(_) => return Err(trf!("{key} 必須是物件。", "{key} must be an object.", "{key} はオブジェクトである必要があります。")),
            }
        }
        Ok(s.sanitize())
    }
}

fn index(v: &Value, key: &str) -> Result<usize, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Num(n)) if n.fract() == 0.0 && *n >= 0.0 && *n < 1e6 => Ok(*n as usize),
        Some(_) => Err(trf!("{key} 必須是非負整數。", "{key} must be a non-negative integer.", "{key} は負でない整数である必要があります。")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(tabs: &[&str], selected: usize) -> SideTabs {
        SideTabs { tabs: tabs.iter().map(|s| s.to_string()).collect(), selected, locked: Vec::new() }
    }

    #[test]
    fn window_files() {
        assert_eq!(window_file_name(4120), "session-window-4120.json");
        assert!(is_window_file("session-window-4120.json"));
        assert!(is_window_file("Session-Window-7.JSON"));
        for n in ["session.json", "session-window-.json", "session-window-12a.json", "session-window-12.json.tmp", "settings.json"] {
            assert!(!is_window_file(n), "{n}");
        }
    }

    #[test]
    fn roundtrip_with_unicode_and_unc() {
        let s = Session {
            dual: true,
            active: 1,
            left: side(&[r"C:\Users\王小明\Pictures", r"D:\"], 1),
            right: side(&[r"\\nas\共用\相片"], 0),
        };
        let text = s.to_json();
        assert!(text.contains("王小明"));
        assert_eq!(Session::from_json(&text).unwrap(), s);
        let empty = Session::default();
        assert_eq!(Session::from_json(&empty.to_json()).unwrap(), empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn sanitize_rules() {
        // 不是完整路徑的去掉，選取跟著落在範圍內
        let s = Session { dual: false, active: 0, left: side(&["relative", r"C:\a", "  "], 5), right: SideTabs::default() }.sanitize();
        assert_eq!(s.left, side(&[r"C:\a"], 0));
        // 「本機」頁的分頁留著
        let s = Session { dual: false, active: 0, left: side(&[paths::DRIVES_PAGE], 0), right: SideTabs::default() }.sanitize();
        assert_eq!(s.left, side(&[paths::DRIVES_PAGE], 0));
        // 「網路」頁和一台電腦的共用資料夾清單也還原
        let s = Session { dual: false, active: 0, left: side(&[paths::NETWORK_PAGE, r"\\nas"], 1), right: SideTabs::default() }.sanitize();
        assert_eq!(s.left, side(&[paths::NETWORK_PAGE, r"\\nas"], 1));
        // 左欄空了：右欄移到左欄、回到單欄
        let s = Session { dual: true, active: 1, left: side(&[], 0), right: side(&[r"C:\r1", r"C:\r2"], 1) }.sanitize();
        assert_eq!(s.left, side(&[r"C:\r1", r"C:\r2"], 1));
        assert!(s.right.tabs.is_empty() && !s.dual && s.active == 0);
        // 右欄沒有分頁就不是雙欄
        let s = Session { dual: true, active: 1, left: side(&[r"C:\a"], 0), right: SideTabs::default() }.sanitize();
        assert!(!s.dual && s.active == 0);
        // 單欄時保留右欄分頁（再開雙欄時繼續用），作用中的一定是左欄
        let s = Session { dual: false, active: 1, left: side(&[r"C:\a"], 0), right: side(&[r"C:\b"], 0) }.sanitize();
        assert_eq!(s.right.tabs.len(), 1);
        assert_eq!(s.active, 0);
        // 分頁數上限
        let many: Vec<String> = (0..80).map(|i| format!(r"C:\f{i}")).collect();
        let s = Session { left: SideTabs { tabs: many, selected: 70, locked: vec![2, 75] }, ..Default::default() }.sanitize();
        assert_eq!(s.left.tabs.len(), MAX_TABS);
        // 鎖定的一定留著，拿掉的是後面沒鎖定的
        assert_eq!(s.left.locked, [2, MAX_TABS - 1]);
        assert_eq!(s.left.tabs[MAX_TABS - 1], r"C:\f75");
    }

    #[test]
    fn locked_tabs_survive() {
        let mut s = Session { dual: true, active: 0, left: side(&[r"C:\a", "壞掉的", r"C:\b", r"C:\c"], 3), right: side(&[r"D:\"], 0) };
        s.left.locked = vec![1, 2];
        s.right.locked = vec![0];
        let s = s.sanitize();
        // 去掉的分頁不影響別的分頁的鎖定與選取
        assert_eq!((s.left.selected, s.left.locked.as_slice()), (2, &[1][..]));
        assert_eq!(s.locked_tabs(), [r"C:\b", r"D:\"]);
        assert_eq!(Session::from_json(&s.to_json()).unwrap(), s);
        // 看不懂的鎖定略過，分頁照樣還原
        let s = Session::from_json(r#"{"Left":{"Tabs":["C:\\a","C:\\b"],"Locked":["x",1,1,9]}}"#).unwrap();
        assert_eq!((s.left.tabs.len(), s.left.locked.as_slice()), (2, &[1][..]));
    }

    #[test]
    fn rejects_bad_files() {
        for bad in ["[1]", "{\"Dual\":1}", "{\"Active\":-1}", "{\"Left\":[]}", "{\"Left\":{\"Tabs\":[1]}}", "{\"Left\":{\"Selected\":\"x\"}}", "not json"] {
            assert!(Session::from_json(bad).is_err(), "{bad}");
        }
        // 缺少的欄位用預設值
        assert!(Session::from_json("{}").unwrap().is_empty());
        let big = format!("{{\"Left\":{{\"Tabs\":[\"{}\"]}}}}", "x".repeat(MAX_FILE_BYTES as usize));
        assert!(Session::from_json(&big).is_err());
    }
}
