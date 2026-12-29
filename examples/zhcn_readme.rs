//! 由 README.zh-TW.md（繁體）產生 README.zh-CN.md（简体中文、大陆用語）：`cargo run --example zhcn_readme`
//!
//! 用和介面相同的轉換（feather_core::i18n::zhcn）。連到其他檔案的網址照原樣（那些文件是繁體的，錨點也是），
//! 頁內錨點（`#…`）跟著標題一起轉，[`LOCALIZED`] 裡的圖片換成简体版（`docs/x.png` → `docs/x-cn.png`）；
//! 語言切換那一行換成简体版的寫法。只有 README 才有、對照表處理不了的句子
//! 寫在 [`FIXES`]（改 README.zh-TW.md 時對不到就會停下來說明）。產生後單元測試會檢查沒有臺灣用語
//! （zhcn 的 `simplified_readme_reads_as_mainland_chinese`）。

use feather_core::i18n::zhcn::convert;

/// 轉換後再改的句子（轉換後的樣子, 要改成）
const FIXES: &[(&str, &str)] = &[
    (
        "<p align=\"center\">Windows 10 / 11 · GPL-3.0 · <a href=\"README.md\">English</a> · <b>繁体中文</b> · <a href=\"README.zh-CN.md\">简体中文</a> · <a href=\"README.ja.md\">日本语</a></p>",
        "<p align=\"center\">Windows 10 / 11 · GPL-3.0 · <a href=\"README.md\">English</a> · <a href=\"README.zh-TW.md\">繁體中文</a> · <b>简体中文</b> · <a href=\"README.ja.md\">日本語</a></p>",
    ),
    // 快捷鍵表的 Alt+Enter 是「內容」（屬性）
    ("| Alt+Enter | 内容 |", "| Alt+Enter | 属性 |"),
    // 安裝程式畫面上的預設值
    ("和屏幕上的默认一样", "和界面上的默认一样"),
    ("静默安装，不显示画面", "静默安装，不显示界面"),
    ("大量部署用", "批量部署用"),
    // 軟體開發與效能的用詞
    ("直接呼叫 Windows API", "直接调用 Windows API"),
    ("没有任何第三方套件", "没有任何第三方依赖"),
    ("产生安装程序", "生成安装程序"),
    ("<sub>闲置时的 CPU</sub>", "<sub>空闲时的 CPU</sub>"),
    ("| 闲置 30 秒的 CPU |", "| 空闲 30 秒的 CPU |"),
    // Windows 简体中文版畫面上實際的字樣
    ("跳出“文件使用中”，", "弹出“文件正在使用”，"),
    ("跳出的“文件使用中”", "弹出的“文件正在使用”"),
    ("“Windows 已保护您的电脑”", "“Windows 已保护你的电脑”"),
    ("“其他信息”→“仍要运行”", "“更多信息”→“仍要运行”"),
    // 口語
    ("不想自动跳出来的话", "不想自动弹出的话"),
    ("一样能预览、拖放、按右键", "一样能预览、拖放、点右键"),
    ("选几个文件按右键，", "选几个文件点右键，"),
    ("后退／前进按钮按右键", "后退／前进按钮点右键"),
    // 個人化那一章的說法
    (
        "  <tr><td align=\"center\">九</td><td><a href=\"#personalize\"><b>个人化</b></a></td><td>自己的图标、主题颜色、大小与快捷键</td></tr>",
        "  <tr><td align=\"center\">九</td><td><a href=\"#personalize\"><b>个性化</b></a></td><td>自己的图标、主题颜色、大小与快捷键</td></tr>",
    ),
    (
        "## 九　个人化",
        "## 九　个性化",
    ),
    (
        "调成你看得顺眼的样子：左上角放自己的图标，挑一组喜欢的颜色，字和按钮大小照自己的眼睛来。",
        "调成你看着顺眼的样子：左上角放自己的图标，挑一组喜欢的颜色，字和按钮大小按自己的习惯来。",
    ),
    (
        "默认是一只猫头鹰和“Stillfeather”字样，可以换成公司 logo、印章或任何喜欢的图片（设置 › 侧边栏图标）。",
        "默认是一只猫头鹰加上“Stillfeather”字样，可以换成公司 logo、印章或任何喜欢的图片（设置 › 侧边栏图标）。",
    ),
    (
        "![在设置 › 侧边栏图标换上自己的图片，拿掉“Stillfeather”字样，再调整大小和位置](docs/logo-cn.gif)",
        "![在设置 › 侧边栏图标换上自己的图片，去掉“Stillfeather”字样，再调整大小和位置](docs/logo-cn.gif)",
    ),
    (
        "- PNG、JPG、BMP、GIF、ICO 等常见图片都行，透明背景的 PNG 最好看",
        "- PNG、JPG、BMP、GIF、ICO 等常见图片都可以，透明背景的 PNG 最好看",
    ),
    (
        "- 字样可以拿掉，让图片用整个宽度；大小和位置用按钮微调，主窗口马上看得到",
        "- 字样可以去掉，让图片占满整个宽度；大小和位置用按钮微调，主窗口马上看得到",
    ),
    (
        "- 图片会缩小后另外存一份，原本的文件搬走也没关系；随时能换回猫头鹰",
        "- 图片会缩小后另存一份，原来的文件移走也没关系；随时能换回猫头鹰",
    ),
    (
        "- 不想要左上角这一块，也能整个关掉，让文件夹往上移",
        "- 不想要左上角这一块，也可以整个关掉，让文件夹往上移",
    ),
];

/// docs/ 裡另有简体版的圖片（檔名後面加 -cn）
const LOCALIZED: &[&str] = &[
    "banner",
    "main-window",
    "takeover",
    "win-e",
    "inuse",
    "dual",
    "preview",
    "rename",
    "quick",
    "paste",
    "themes",
    "logo",
];

/// 一段網址：頁內錨點跟著標題轉、圖片換成简体版，其他照原樣
fn url(u: &str) -> String {
    if let Some(anchor) = u.strip_prefix('#') {
        return format!("#{}", convert(anchor));
    }
    match u
        .strip_prefix("docs/")
        .and_then(|file| file.rsplit_once('.'))
    {
        Some((stem, ext @ ("png" | "gif"))) if LOCALIZED.contains(&stem) => {
            format!("docs/{stem}-cn.{ext}")
        }
        _ => u.to_string(),
    }
}

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let src =
        std::fs::read_to_string(root.join("README.zh-TW.md")).expect("讀不到 README.zh-TW.md");
    let mut out = String::new();
    let mut rest = src.as_str();
    loop {
        // 下一個網址：markdown 的 ](…) 或 HTML 的 href="…"、src="…"
        let next = [("](", ')'), ("href=\"", '"'), ("src=\"", '"')]
            .iter()
            .filter_map(|(open, close)| rest.find(open).map(|i| (i, *open, *close)))
            .min_by_key(|x| x.0);
        let Some((i, open, close)) = next else { break };
        out.push_str(&convert(&rest[..i]));
        let after = &rest[i + open.len()..];
        let end = after.find(close).unwrap_or(after.len());
        out.push_str(open);
        out.push_str(&url(&after[..end]));
        rest = &after[end..];
        // 結尾的 ) 或 " 照原樣
        if let Some(c) = rest.chars().next() {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push_str(&convert(rest));
    for (from, to) in FIXES {
        match out.matches(from).count() {
            1 => out = out.replacen(from, to, 1),
            n => panic!("README 改過了：「{from}」出現 {n} 次（要剛好一次），請更新 examples/zhcn_readme.rs 的 FIXES"),
        }
    }
    std::fs::write(root.join("README.zh-CN.md"), out).expect("寫不進 README.zh-CN.md");
    println!("已產生 README.zh-CN.md");
}
