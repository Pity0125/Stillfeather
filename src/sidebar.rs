//! 側欄的大標籤：「常用位置」、使用者自己新增的標籤、「磁碟」，以及它們由上到下的順序（可以拖曳調整）。
//!
//! 自訂標籤就是設定檔的 `BookmarkGroups`（標籤名稱與裡面的資料夾，資料夾本身也列在 `Favorites`）；
//! 順序存在 `SidebarOrder`：標籤名稱，常用位置、磁碟用 [`FAVORITES`]、[`DRIVES`]。
//! 順序裡沒列到的照預設的位置補上，列了但已經不存在的略過，所以順序永遠是完整、不重複的。

use crate::paths;

/// 順序裡代表「常用位置」的名稱
pub const FAVORITES: &str = "::favorites";
/// 順序裡代表「磁碟」的名稱
pub const DRIVES: &str = "::drives";
/// 標籤名稱最多幾個字
pub const MAX_NAME: usize = 40;
/// 自訂標籤最多幾個
pub const MAX_GROUPS: usize = 50;

/// 側欄的一個大標籤
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Favorites,
    /// 第幾個自訂標籤（`BookmarkGroups` 的索引）
    Group(usize),
    Drives,
}

fn find_group(groups: &[&str], name: &str) -> Option<usize> {
    groups.iter().position(|g| *g == name).or_else(|| groups.iter().position(|g| g.to_lowercase() == name.to_lowercase()))
}

/// 新標籤預設的名稱：`base`，已經有了就在後面加 2、3…
pub fn free_name(base: &str, groups: &[&str]) -> String {
    (1..)
        .map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") })
        .find(|name| find_group(groups, name).is_none())
        .unwrap_or_else(|| base.to_string())
}

/// 側欄由上到下的大標籤：照 `order`，沒列到的補上——常用位置放最前面，自訂標籤放在磁碟前面，磁碟放最後。
pub fn sections(order: &[String], groups: &[&str]) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for name in order {
        let s = match name.as_str() {
            FAVORITES => Some(Section::Favorites),
            DRIVES => Some(Section::Drives),
            other => find_group(groups, other).map(Section::Group),
        };
        if let Some(s) = s.filter(|s| !out.contains(s)) {
            out.push(s);
        }
    }
    if !out.contains(&Section::Favorites) {
        out.insert(0, Section::Favorites);
    }
    for i in 0..groups.len() {
        if !out.contains(&Section::Group(i)) {
            match out.iter().position(|s| *s == Section::Drives) {
                Some(d) => out.insert(d, Section::Group(i)),
                None => out.push(Section::Group(i)),
            }
        }
    }
    if !out.contains(&Section::Drives) {
        out.push(Section::Drives);
    }
    out
}

/// 寫回設定檔的順序
pub fn order_names(sections: &[Section], groups: &[&str]) -> Vec<String> {
    sections
        .iter()
        .filter_map(|s| match s {
            Section::Favorites => Some(FAVORITES.to_string()),
            Section::Drives => Some(DRIVES.to_string()),
            Section::Group(i) => groups.get(*i).map(|g| g.to_string()),
        })
        .collect()
}

/// 拖曳排序：第 `from` 個移到第 `slot` 個縫（0 是最前面，`len` 是最後面）。位置沒變時回傳 None。
pub fn move_to_slot(sections: &[Section], from: usize, slot: usize) -> Option<Vec<Section>> {
    if from >= sections.len() || slot > sections.len() || slot == from || slot == from + 1 {
        return None;
    }
    let mut v = sections.to_vec();
    let s = v.remove(from);
    let at = if slot > from { slot - 1 } else { slot };
    v.insert(at, s);
    Some(v)
}

/// 標籤名稱有問題時回傳原因：空白、太長、和別的標籤（不分大小寫）或「常用位置」「磁碟」同名。
/// `except`：改名時自己原本的索引。
pub fn name_error(name: &str, groups: &[&str], except: Option<usize>) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some(tr!("請輸入標籤名稱。", "Enter a name for the section.", "セクションの名前を入力してください。").into());
    }
    if name.chars().count() > MAX_NAME {
        return Some(trf!("標籤名稱最多 {MAX_NAME} 個字。", "Section names can be up to {MAX_NAME} characters.", "セクション名は最大 {MAX_NAME} 文字です。"));
    }
    if name.starts_with("::") {
        return Some(tr!("標籤名稱不能以 :: 開頭。", "Section names can't start with ::.", "セクション名を :: で始めることはできません。").into());
    }
    let lower = name.to_lowercase();
    let reserved = [tr!("常用位置", "Favorites", "お気に入り"), tr!("磁碟", "Drives", "ドライブ"), "常用位置", "磁碟", "Favorites", "Drives"];
    if reserved.iter().any(|r| r.to_lowercase() == lower) || groups.iter().enumerate().any(|(i, g)| Some(i) != except && g.to_lowercase() == lower) {
        return Some(trf!("已經有叫「{name}」的標籤了，請換一個名稱。", "There's already a section called “{name}”. Choose another name.", "「{name}」というセクションは既に存在します。別の名前を選択してください。"));
    }
    None
}

/// 預設釘選的資料夾（使用者、桌面、文件、下載…）放到常用位置最前面：還沒釘選的才加，已經釘選的留在原處
/// （可能在別的標籤裡）。總數不超過 `max`。第一次開啟（或從還沒有預設釘選的版本更新上來）時用一次，
/// 之後就和自己釘選的一樣，可以拖曳排序、移到其他標籤、取消釘選。
pub fn seed_pins(favorites: &[String], defaults: &[String], max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in defaults {
        let taken = |p: &String| paths::eq_ignore_case(p, d);
        if !favorites.iter().any(taken) && !out.iter().any(taken) && favorites.len() + out.len() < max {
            out.push(d.clone());
        }
    }
    out.extend(favorites.iter().cloned());
    out
}

/// `dir` 是不是在某個雲端同步資料夾裡（包含資料夾本身）：裡面的項目才標同步狀態
pub fn in_cloud(dir: &str, roots: &[String]) -> bool {
    roots.iter().any(|root| paths::is_same_or_descendant(root, dir))
}

/// 導覽窗格裡登記的這個雲端資料夾是不是 iCloud 雲碟（不含 iCloud 照片）。`name` 是登記的名稱，`target` 是資料夾
pub fn is_icloud_drive(name: &str, target: &str) -> bool {
    let squeezed = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    squeezed(name).starts_with("iclouddrive") || squeezed(paths::file_name(paths::trim_end_sep(target))) == "iclouddrive"
}

/// 之後才裝的雲端資料夾加進常用位置：接在 `after`（OneDrive）後面，沒有就放最後。已經釘選或滿了就不動
pub fn add_pin(favorites: &[String], path: &str, after: Option<&str>, max: usize) -> Vec<String> {
    let mut out = favorites.to_vec();
    if favorites.len() < max && !favorites.iter().any(|f| paths::eq_ignore_case(f, path)) {
        let at = after.and_then(|a| out.iter().position(|f| paths::eq_ignore_case(f, a))).map_or(out.len(), |i| i + 1);
        out.insert(at, path.to_string());
    }
    out
}

fn group_of(groups: &[(String, Vec<String>)], path: &str) -> Option<usize> {
    groups.iter().position(|(_, members)| members.iter().any(|m| paths::eq_ignore_case(m, path)))
}

/// 某個大標籤（`group` 是自訂標籤的索引，None 是常用位置）裡顯示的釘選，依側欄上的順序
pub fn pins_in(favorites: &[String], groups: &[(String, Vec<String>)], group: Option<usize>) -> Vec<String> {
    favorites.iter().filter(|f| group_of(groups, f) == group).cloned().collect()
}

/// 在側欄拖曳釘選：把 `path` 放到 `group`（None 是常用位置）的第 `slot` 個縫——照目前側欄上的順序，
/// 包含它自己（0 是最上面，超過就是最後面）。還沒釘選的會釘選；已經釘選的搬過去（可以換到別的標籤）。
/// 位置沒變、標籤不存在時回傳 false，什麼都不改。
pub fn place_pin(favorites: &mut Vec<String>, groups: &mut [(String, Vec<String>)], path: &str, group: Option<usize>, slot: usize) -> bool {
    if group.is_some_and(|g| g >= groups.len()) {
        return false;
    }
    let shown = pins_in(favorites, groups, group);
    let here = shown.iter().position(|f| paths::eq_ignore_case(f, path));
    let mut index = slot.min(shown.len());
    if let Some(p) = here {
        if index == p || index == p + 1 {
            return false;
        }
        if index > p {
            index -= 1;
        }
    }
    let path = match favorites.iter().position(|f| paths::eq_ignore_case(f, path)) {
        Some(i) => favorites.remove(i),
        None => path.to_string(),
    };
    for (_, members) in groups.iter_mut() {
        members.retain(|m| !paths::eq_ignore_case(m, &path));
    }
    // 依同一個標籤裡其他釘選的位置決定插在 favorites 的哪裡
    let members: Vec<usize> = favorites.iter().enumerate().filter(|(_, f)| group_of(groups, f) == group).map(|(i, _)| i).collect();
    let at = match (members.get(index), members.last()) {
        (Some(&i), _) => i,
        (None, Some(&last)) => last + 1,
        (None, None) => favorites.len(),
    };
    favorites.insert(at, path.clone());
    if let Some((_, members)) = group.and_then(|g| groups.get_mut(g)) {
        members.push(path);
    }
    true
}

/// 側欄磁碟列第一行右邊寫什麼：名稱優先，整個名稱放得下時才寫剩餘空間
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeLabel {
    /// 「剩 438.7 GB」
    Long,
    /// 「438.7 GB」
    Short,
    /// 不寫（只剩名稱和用量條）
    Hidden,
}

/// `room`：這一行的寬度；`name`、`long`、`short`：名稱與剩餘空間兩種寫法的寬度；`gap`：兩者之間至少留多寬
pub fn free_label(room: i32, name: i32, long: i32, short: i32, gap: i32) -> FreeLabel {
    if name + gap + long <= room {
        FreeLabel::Long
    } else if name + gap + short <= room {
        FreeLabel::Short
    } else {
        FreeLabel::Hidden
    }
}

/// 磁碟名稱太長要截短時代號「 (C:)」要留著：分成（可以截的前段、代號）。沒有代號時代號是空的
pub fn split_drive_letter(name: &str) -> (&str, &str) {
    let b = name.as_bytes();
    let n = b.len();
    if n > 5 && b[n - 1] == b')' && b[n - 2] == b':' && b[n - 3].is_ascii_alphabetic() && b[n - 4] == b'(' && b[n - 5] == b' ' {
        name.split_at(n - 5)
    } else {
        (name, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Section::*;

    #[test]
    fn default_section_names_do_not_repeat() {
        assert_eq!(free_name("新標籤", &[]), "新標籤");
        assert_eq!(free_name("New section", &["new section"]), "New section 2");
        assert_eq!(free_name("新標籤", &["新標籤", "新標籤 2"]), "新標籤 3");
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_order_puts_groups_between_favorites_and_drives() {
        assert_eq!(sections(&[], &[]), vec![Favorites, Drives]);
        assert_eq!(sections(&[], &["工作", "照片"]), vec![Favorites, Group(0), Group(1), Drives]);
    }

    #[test]
    fn saved_order_is_followed_and_completed() {
        let groups = ["工作", "照片"];
        assert_eq!(sections(&names(&["照片", DRIVES, FAVORITES, "工作"]), &groups), vec![Group(1), Drives, Favorites, Group(0)]);
        // 新增的標籤（順序裡還沒有）放在磁碟前面；刪掉的、重複的略過；名稱不分大小寫
        assert_eq!(sections(&names(&[DRIVES, "照片", "舊的", "照片"]), &groups), vec![Favorites, Group(0), Drives, Group(1)]);
        // 常用位置沒列到：放最前面
        assert_eq!(sections(&names(&["work", DRIVES]), &["Work"]), vec![Favorites, Group(0), Drives]);
        // 磁碟沒列到：放最後
        assert_eq!(sections(&names(&["照片", FAVORITES]), &groups), vec![Group(1), Favorites, Group(0), Drives]);
    }

    #[test]
    fn order_names_round_trip() {
        let groups = ["工作", "照片"];
        let s = vec![Group(1), Favorites, Drives, Group(0)];
        let n = order_names(&s, &groups);
        assert_eq!(n, names(&["照片", FAVORITES, DRIVES, "工作"]));
        assert_eq!(sections(&n, &groups), s);
    }

    #[test]
    fn moving_by_slot() {
        let s = vec![Favorites, Group(0), Group(1), Drives];
        // 放回原處（自己前面或後面的縫）：沒有移動
        assert_eq!(move_to_slot(&s, 1, 1), None);
        assert_eq!(move_to_slot(&s, 1, 2), None);
        assert_eq!(move_to_slot(&s, 0, 4), Some(vec![Group(0), Group(1), Drives, Favorites]));
        assert_eq!(move_to_slot(&s, 3, 0), Some(vec![Drives, Favorites, Group(0), Group(1)]));
        assert_eq!(move_to_slot(&s, 2, 1), Some(vec![Favorites, Group(1), Group(0), Drives]));
        assert_eq!(move_to_slot(&s, 1, 3), Some(vec![Favorites, Group(1), Group(0), Drives]));
        assert_eq!(move_to_slot(&s, 4, 0), None);
        assert_eq!(move_to_slot(&s, 0, 5), None);
    }

    #[test]
    fn names_are_checked() {
        let groups = ["工作", "Photos"];
        assert!(name_error("  ", &groups, None).is_some());
        assert!(name_error("工作", &groups, None).is_some());
        assert!(name_error("photos", &groups, None).is_some());
        assert!(name_error("常用位置", &groups, None).is_some());
        assert!(name_error("Drives", &groups, None).is_some());
        assert!(name_error("::x", &groups, None).is_some());
        assert!(name_error(&"字".repeat(MAX_NAME + 1), &groups, None).is_some());
        assert!(name_error(&"字".repeat(MAX_NAME), &groups, None).is_none());
        // 改名時可以維持原名（只改大小寫）
        assert!(name_error("photos", &groups, Some(1)).is_none());
        assert!(name_error("專案", &groups, None).is_none());
    }

    #[test]
    fn default_pins_are_added_once() {
        let defaults = names(&[r"C:\Users\a", r"C:\Users\a\Desktop", r"C:\Users\a\Music"]);
        // 已經釘選的（大小寫不同也算）留在原處，其他的放最前面
        let seeded = seed_pins(&names(&[r"D:\工作", r"c:\users\a\desktop"]), &defaults, 100);
        assert_eq!(seeded, names(&[r"C:\Users\a", r"C:\Users\a\Music", r"D:\工作", r"c:\users\a\desktop"]));
        assert_eq!(seed_pins(&seeded, &defaults, 100), seeded);
        // 不超過上限
        assert_eq!(seed_pins(&names(&[r"D:\x"]), &defaults, 2), names(&[r"C:\Users\a", r"D:\x"]));
    }

    #[test]
    fn drive_name_comes_before_free_space() {
        // 名稱 100、「剩 438.7 GB」80、「438.7 GB」60、間隔 6
        assert_eq!(free_label(186, 100, 80, 60, 6), FreeLabel::Long);
        assert_eq!(free_label(185, 100, 80, 60, 6), FreeLabel::Short);
        assert_eq!(free_label(166, 100, 80, 60, 6), FreeLabel::Short);
        assert_eq!(free_label(165, 100, 80, 60, 6), FreeLabel::Hidden);
        assert_eq!(free_label(40, 100, 80, 60, 6), FreeLabel::Hidden);
    }

    #[test]
    fn drive_letter_is_kept() {
        assert_eq!(split_drive_letter("Windows (C:)"), ("Windows", " (C:)"));
        assert_eq!(split_drive_letter("本機磁碟 (d:)"), ("本機磁碟", " (d:)"));
        assert_eq!(split_drive_letter(r"share (\\nas) (Z:)"), (r"share (\\nas)", " (Z:)"));
        // 手機、沒有代號、只有代號
        for name in ["vivo X100", "(C:)", " (C:)", "備份 (2024)", "a (1:)"] {
            assert_eq!(split_drive_letter(name), (name, ""), "{name}");
        }
    }

    #[test]
    fn pins_are_placed_by_slot() {
        let mut favs = names(&[r"C:\a", r"C:\b", r"C:\c", r"C:\g"]);
        let mut groups = vec![("工作".to_string(), names(&[r"C:\g"]))];
        // 常用位置裡往下拖：a 放到 c 後面
        assert!(place_pin(&mut favs, &mut groups, r"C:\a", None, 3));
        assert_eq!(pins_in(&favs, &groups, None), names(&[r"C:\b", r"C:\c", r"C:\a"]));
        // 原來的位置（自己的前後）不算移動
        assert!(!place_pin(&mut favs, &mut groups, r"C:\c", None, 1));
        assert!(!place_pin(&mut favs, &mut groups, r"C:\c", None, 2));
        // 移到自訂標籤的最前面
        assert!(place_pin(&mut favs, &mut groups, r"C:\b", Some(0), 0));
        assert_eq!(pins_in(&favs, &groups, Some(0)), names(&[r"C:\b", r"C:\g"]));
        assert_eq!(pins_in(&favs, &groups, None), names(&[r"C:\c", r"C:\a"]));
        assert_eq!(groups[0].1.len(), 2);
        // 還沒釘選的：釘選到標籤的最後面
        assert!(place_pin(&mut favs, &mut groups, r"D:\新", Some(0), usize::MAX));
        assert_eq!(pins_in(&favs, &groups, Some(0)), names(&[r"C:\b", r"C:\g", r"D:\新"]));
        // 移回常用位置的最前面
        assert!(place_pin(&mut favs, &mut groups, r"c:\g", None, 0));
        assert_eq!(pins_in(&favs, &groups, None), names(&[r"C:\g", r"C:\c", r"C:\a"]));
        assert_eq!(favs.len(), 5);
        // 空的標籤
        groups.push(("空".into(), Vec::new()));
        assert!(place_pin(&mut favs, &mut groups, r"C:\a", Some(1), 0));
        assert_eq!(pins_in(&favs, &groups, Some(1)), names(&[r"C:\a"]));
        // 不存在的標籤
        assert!(!place_pin(&mut favs, &mut groups, r"C:\a", Some(9), 0));
    }

    #[test]
    fn icloud_drive_is_recognised_but_not_icloud_photos() {
        assert!(is_icloud_drive("iCloud Drive", r"D:\Sync"));
        assert!(is_icloud_drive("iCloudDrive", ""));
        assert!(is_icloud_drive("", r"C:\Users\a\iCloudDrive\"));
        assert!(is_icloud_drive("雲端", r"C:\Users\a\iCloud Drive"));
        assert!(!is_icloud_drive("iCloud Photos", r"C:\Users\a\Pictures\iCloud Photos"));
        assert!(!is_icloud_drive("OneDrive", r"C:\Users\a\OneDrive"));
    }

    #[test]
    fn a_cloud_folder_added_later_sits_after_onedrive() {
        let pins: Vec<String> = [r"C:\a", r"C:\OneDrive", r"C:\b"].map(String::from).to_vec();
        assert_eq!(add_pin(&pins, r"C:\iCloudDrive", Some(r"c:\onedrive"), 9), [r"C:\a", r"C:\OneDrive", r"C:\iCloudDrive", r"C:\b"]);
        assert_eq!(add_pin(&pins, r"C:\iCloudDrive", None, 9).last().unwrap(), r"C:\iCloudDrive");
        assert_eq!(add_pin(&pins, r"c:\B", None, 9), pins);
        assert_eq!(add_pin(&pins, r"C:\iCloudDrive", None, 3), pins);
    }

    #[test]
    fn in_cloud_means_the_folder_or_below() {
        let roots = vec!["C:\\Users\\a\\OneDrive".to_string()];
        assert!(in_cloud("C:\\Users\\a\\OneDrive", &roots));
        assert!(in_cloud("c:\\users\\a\\onedrive\\Desktop", &roots));
        assert!(!in_cloud("C:\\Users\\a", &roots));
        assert!(!in_cloud("C:\\Users\\a\\OneDrive2", &roots));
    }
}
