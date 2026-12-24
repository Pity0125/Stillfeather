//! 清單裡指向資料夾的捷徑可以拖東西上去：滑鼠在一列上時放到哪裡。解析捷徑和確認網路位置在 win/dragdrop.rs。

use crate::paths;

/// 一列上的捷徑指向哪裡
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// 本機的資料夾，或網路上確認連得到的資料夾
    Folder(String),
    /// 網路上的資料夾，還在背景確認
    Checking,
    /// 網路上的資料夾，現在連不到
    Offline,
    /// 不是捷徑、壞掉，或指向檔案、程式：照一般檔案
    Other,
}

/// 滑鼠在清單的一列上時放到哪裡
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowDrop {
    /// 放進這個資料夾
    Into(String),
    /// 不能放
    Nowhere,
    /// 和空白處一樣：放進清單目前的資料夾
    Pane,
}

/// `path`、`is_dir`：滑鼠下的那一列；`link`：它是捷徑時指向哪裡；`dragged`：拖著的項目
pub fn row_drop(path: &str, is_dir: bool, link: &Link, dragged: &[String]) -> RowDrop {
    if is_dir {
        return RowDrop::Into(path.to_string());
    }
    match link {
        Link::Other => RowDrop::Pane,
        // 拖的就是這個捷徑：在自己那一列放開不能有反應（稍微拖一下不能把它搬進目標資料夾）
        _ if dragged.iter().any(|d| paths::same_path(d, path)) => RowDrop::Nowhere,
        Link::Folder(target) => RowDrop::Into(target.clone()),
        // 還不知道連不連得到、或連不到：不能放（放到目前的資料夾不是使用者要的地方）
        Link::Checking | Link::Offline => RowDrop::Nowhere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_shortcuts() {
        let dragged = vec![r"C:\a\x.txt".to_string()];
        let to = Link::Folder(r"D:\target".into());
        assert_eq!(row_drop(r"C:\b\sub", true, &Link::Other, &dragged), RowDrop::Into(r"C:\b\sub".into()));
        assert_eq!(row_drop(r"C:\b\t.lnk", false, &to, &dragged), RowDrop::Into(r"D:\target".into()));
        // 壞掉、指向檔案或程式的捷徑，和一般檔案一樣
        assert_eq!(row_drop(r"C:\b\f.lnk", false, &Link::Other, &dragged), RowDrop::Pane);
        assert_eq!(row_drop(r"C:\b\y.txt", false, &Link::Other, &dragged), RowDrop::Pane);
        // 網路目標確認好之前、連不到時都不能放
        assert_eq!(row_drop(r"C:\b\t.lnk", false, &Link::Checking, &dragged), RowDrop::Nowhere);
        assert_eq!(row_drop(r"C:\b\t.lnk", false, &Link::Offline, &dragged), RowDrop::Nowhere);
    }

    #[test]
    fn dragging_the_shortcut_onto_itself_does_nothing() {
        let dragged = vec![r"C:\a\x.txt".to_string(), r"c:\b\T.lnk".to_string()];
        let to = Link::Folder(r"D:\target".into());
        assert_eq!(row_drop(r"C:\b\t.lnk", false, &to, &dragged), RowDrop::Nowhere);
        // 其他捷徑照常
        assert_eq!(row_drop(r"C:\b\u.lnk", false, &to, &dragged), RowDrop::Into(r"D:\target".into()));
    }
}
