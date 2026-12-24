<p align="center"><img src="docs/banner-cn.png" width="100%" alt="Stillfeather：静静地，把文件整理好。免费、开源的 Windows 11 文件管理器"></p>

<p align="center">
  <a href="https://github.com/Pity0125/Stillfeather/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20x64-b5553a?style=for-the-badge" alt="下载 Windows 版"></a>
</p>
<p align="center">Windows 11 · GPL-3.0 · <a href="README.md">English</a> · <a href="README.zh-TW.md">繁體中文</a> · <b>简体中文</b></p>

<p align="center">文件资源管理器做不到的那些小事，放进一个安静、好看、又很轻的窗口。<br>装好就接管 <b>Win＋E</b> 和双击文件夹；想换回来，取消一个勾选就好。</p>

![Stillfeather 主界面，左半浅色、右半深色：左栏是品牌提案的文档，右栏是摄影文件夹的缩略图](docs/main-window-cn.png)

<table align="center">
  <tr>
    <td align="center"><b>0.13 秒</b><br><sub>打开窗口</sub></td>
    <td align="center"><b>0.06 秒</b><br><sub>打开 3.2 万个项目</sub></td>
    <td align="center"><b>0 %</b><br><sub>空闲时的 CPU</sub></td>
    <td align="center"><b>26 MB</b><br><sub>刚打开的内存</sub></td>
    <td align="center"><b>3.1 MB</b><br><sub>主程序大小</sub></td>
  </tr>
</table>
<p align="center"><sub>都是在实机上实测的，条件与完整数字见<a href="#performance">性能</a></sub></p>

<a name="toc"></a>

## 目次

<table>
  <tr><td align="center">一</td><td><a href="#takeover"><b>接管文件资源管理器</b></a></td><td>Win＋E、双击文件夹、上传窗口都换成它</td></tr>
  <tr><td align="center">二</td><td><a href="#in-use"><b>文件被占用，直接点名</b></a></td><td>哪个程序占着，一眼看到，勾一勾就关掉</td></tr>
  <tr><td align="center">三</td><td><a href="#dual-pane"><b>左右双栏</b></a></td><td>两个文件夹，一个窗口</td></tr>
  <tr><td align="center">四</td><td><a href="#preview"><b>停一下就看到内容</b></a></td><td>不用打开，没装 Office 也能看</td></tr>
  <tr><td align="center">五</td><td><a href="#rename"><b>批量重命名</b></a></td><td>查找替换、加编号，先看结果再改</td></tr>
  <tr><td align="center">六</td><td><a href="#jump"><b>打字就到</b></a></td><td>边打边筛选，Ctrl＋P 快速前往</td></tr>
  <tr><td align="center">七</td><td><a href="#paste"><b>剪贴板直接变文件</b></a></td><td>图片、文字、网址，Ctrl＋V 就存好</td></tr>
  <tr><td align="center">八</td><td><a href="#more"><b>其他省事的小地方</b></a></td><td>文件夹大小、完整右键菜单、筛选标签…</td></tr>
  <tr><td align="center">九</td><td><a href="#personalize"><b>个性化</b></a></td><td>自己的图标、主题颜色、大小与快捷键</td></tr>
  <tr><td align="center">十</td><td><a href="#performance"><b>性能</b></a></td><td>多快、多省</td></tr>
</table>

<p align="center"><a href="#install">安装</a> · <a href="#shortcuts">快捷键</a> · <a href="#update">更新与卸载</a> · <a href="#privacy">隐私与反馈</a> · <a href="#build">构建与授权</a></p>

<a name="takeover"></a>

## 一　接管文件资源管理器

安装时“**设为默认文件管理器**”默认就是勾好的。勾着的时候：

- 按 **Win＋E**，打开的是 Stillfeather
- 在桌面或其他程序里双击文件夹、磁盘，也用它开
- 浏览器的“在文件夹中显示”、程序的“打开所在文件夹”，打开它并选好那个文件
- 它已经打开时，就在新标签页打开；同一个文件夹已经开过就直接切过去，不会叠出一堆窗口

![按 Win+E 打开 Stillfeather；双击桌面上的文件夹，在同一个窗口开成标签页](docs/win-e-cn.gif)

想换回 Windows 文件资源管理器，到设置取消勾选就马上生效；卸载也会自动还原。之后你改用别的文件管理器，它也不会抢回去。

再多勾一项“**其他程序打开或保存文件时也用 Stillfeather**”（默认不勾），网页上传文件、“打开”“另存为”也换成它的精简窗口，一样能预览、拖放、点右键。

<p align="center"><img src="docs/takeover-cn.png" width="80%" alt="设置的“Windows 整合”页：设为默认文件管理器、拦截 Win+E、其他程序打开或保存文件时也用 Stillfeather"></p>

<details>
<summary><b>整合的细节与保险</b></summary>

- 这些设置只改当前用户，随时可以在 Stillfeather 的设置（F12）关掉。
- 2026 年 10 月起陆续推出的 Windows 11 更新，让 Win＋E 直接打开文件资源管理器（双击文件夹不受影响）。所以另有“**拦截 Win+E 按键**”（默认开）：后台运行一个没有窗口的小程序接住 Win＋E。它只看 E 键是不是和 Win 键一起按，不记录、也不发送任何按键。以管理员身份运行的窗口在最前面时仍会打开文件资源管理器；有些杀毒软件可能把它当成可疑行为，不想要就取消勾选。
- 打开／保存窗口：以管理员身份运行的程序、32 位程序，以及自己加了选项（例如“编码”下拉菜单）的窗口，照常用 Windows 原本的；右上角的“使用 Windows 窗口”随时可以换回。这个功能会在其他程序里加载 Stillfeather 的组件，某个程序打开文件时出现异常就取消勾选。
- 保险：一分钟内连续三次没能正常打开时，Stillfeather 自动改回文件资源管理器，照样打开你要去的位置；开着却没响应时，也改用文件资源管理器打开。
- 完全打不开、或安装文件夹被直接删掉时：从 [Releases](https://github.com/Pity0125/Stillfeather/releases/latest) 下载 `RestoreExplorer.cmd` 双击运行。它只把当前用户的设置改回来，不会动到你的文件。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="in-use"></a>

## 二　文件被占用，直接点名

删除、移动、改名时弹出“文件正在使用”，文件资源管理器常常只说“在另一个程序中打开”，剩下的自己猜。Stillfeather 直接告诉你**是哪个程序**，整个文件夹里的文件也一起查：

- 只有一个程序：按“切换到”直接跳过去关文件，回来按“重试”
- 好几个程序：勾选要结束的；或按“跳过”，被占用的先不动、其他照常处理
- 设为默认文件管理器时，桌面上删除弹出的“文件正在使用”，也会在上面列出是哪个程序

![删除正在 Excel 里开着的报价单：对话框指出是 Microsoft Excel，切过去关掉文件、按重试就删掉了，再按 Ctrl+Z 拿回来](docs/inuse-cn.gif)

<p align="center"><img src="docs/inuse-cn.png" width="80%" alt="两个文件分别被 Word 和 Excel 开启时的对话框，可以勾选要结束的程序"></p>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="dual-pane"></a>

## 三　左右双栏

按 **Ctrl+\\** 分成左右两栏，各有自己的标签页和后退记录。文件直接拖到另一栏，或按工具栏的“复制到另一栏”；搬错了按 **Ctrl+Z** 就回去。

![两栏各开各的文件夹，把右栏的照片拖到左栏，再按 Ctrl+Z 搬回原处](docs/dual-cn.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="preview"></a>

## 四　停一下就看到内容

鼠标指针停在文件上，旁边就出现预览；**按住空格键**放大到中央，松开就收起来（按住时用方向键换下一个）。轻点一下空格键，放大的预览就留着。

![鼠标指针停在 Word、演示文稿、PDF 和照片上预览内容，按住空格键放大照片](docs/preview-cn.gif)

| 类型 | 看得到什么 |
|---|---|
| Word、Excel、PowerPoint、OpenDocument | 段落、表格、幻灯片，**不需要安装 Office** |
| PDF | 第一页与总页数 |
| 文字与代码 | 行号、二十多种语言的语法高亮（UTF-8、UTF-16、Big5） |
| 图片、视频 | 大图；视频附分辨率与长度 |

Office 文档只读文字和表格，不运行宏；云端还没下载的文件，不会因为预览而下载。不想自动弹出的话，可以在设置改成只按空格键，或整个关掉。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="rename"></a>

## 五　批量重命名

选好多个文件按 **F2**：查找替换、加编号（加在前面或后面，起始数字、位数、分隔符号都能调），下面即时对照改名前后，重复的名称会标出来。按一次 **Ctrl+Z**，全部改回原名。

![选择十张照片按 F2，换上新名称并加编号，看过对照表后一次改好，再按 Ctrl+Z 全部撤销](docs/rename-cn.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="jump"></a>

## 六　打字就到

- **边打边筛选**：在搜索框打字，当前的列表马上只剩符合的；按 Enter 才照搜索范围（这个文件夹、含子文件夹、整台电脑）去找，结果边找边出现。
- **快速前往 Ctrl+P**：打几个字，跳到最近去过或固定的文件夹（Ctrl+Enter 在新标签页打开）。

![在搜索框打字即时筛选列表，再按 Ctrl+P 打几个字跳到另一个文件夹](docs/quick-cn.gif)

<details>
<summary><b>高级搜索语法</b>（冒号用全角“：”也可以）</summary>

| 写法 | 意思 |
|---|---|
| `报告 2025` | 文件名同时有这些词，顺序不限 |
| `"年度 报告"` | 完整的词组（也可以用“”） |
| `-草稿` | 排除文件名有“草稿”的 |
| `*.pdf` | 通配符比对整个文件名：`*` 是任意个字，`?` 是一个字 |
| `ext:pdf;docx` | 按扩展名 |
| `size:>100mb`、`size:1mb..10mb` | 按大小（也可以 `<`、`>=`、`<=`；`size:empty` 是空文件） |
| `dm:today`、`dm:7d`、`dm:2026-11-01..2026-11-20` | 按修改日期（`yesterday`、`thisweek`、`thismonth`、`thisyear`、`2w`） |
| `taken:2024-07`、`taken:thisyear` | 按照片、视频的拍摄日期 |
| `folder:`、`file:` | 只要文件夹／只要文件 |

范围用搜索框里的按钮切换。结果按相关性排序，在搜索框按 ↓ 列出最近 10 次搜索。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="paste"></a>

## 七　剪贴板直接变文件

刚截的图、网页上复制的图片、一段文字或一个网址，在文件夹里按 **Ctrl+V** 就存成文件、接着改名，不用先开小画家或记事本另存。

| 剪贴板里是 | 存成 |
|---|---|
| 图片 | `屏幕截图 2026-12-06 160212.png` |
| 一个网址 | 互联网快捷方式（例如 `youtube.com.url`），双击就打开 |
| 其他文字 | `.txt` 文本文件 |

![把剪贴板里的截图按 Ctrl+V 存成图片文件，顺手改名](docs/paste-cn.gif)

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="more"></a>

## 八　其他省事的小地方

- **文件夹大小**：选择文件夹，状态栏直接算出大小和文件数；打开“视图 › 显示 › 文件夹大小”，列表的“大小”列直接列出每个文件夹多大
- **完整的右键菜单**：7-Zip、Git、发送到……直接列出来，不用再按“显示其他选项”
- **移到新文件夹**：选几个文件点右键，建文件夹、搬进去、接着改名，一次完成
- **筛选标签**：一键只看文件夹、图片、文档、影音或压缩文件，每一类都标出数量
- **关掉再开，原样回来**：双栏、各栏的标签页和停在哪一页，都和上次一样

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="personalize"></a>

## 九　个性化

调成你看着顺眼的样子：左上角放自己的图标，挑一组喜欢的颜色，字和按钮大小按自己的习惯来。

### 左上角换成自己的图标

默认是一只猫头鹰加上“Stillfeather”字样，可以换成公司 logo、印章或任何喜欢的图片（设置 › 侧边栏图标）。

![在设置 › 侧边栏图标换上自己的图片，去掉“Stillfeather”字样，再调整大小和位置](docs/logo-cn.gif)

- PNG、JPG、BMP、GIF、ICO 等常见图片都可以，透明背景的 PNG 最好看
- 字样可以去掉，让图片占满整个宽度；大小和位置用按钮微调，主窗口马上看得到
- 图片会缩小后另存一份，原来的文件移走也没关系；随时能换回猫头鹰
- 不想要左上角这一块，也可以整个关掉，让文件夹往上移

### 八组主题，也能自己配色

米白打底、陶土橘点缀，另有鼠尾草、海港、薰衣草、玫瑰、琥珀、湖水绿、石墨。每一组都有浅色与深色，也能跟着 Windows 切换。想自己配色，打开“自定义颜色”用色盘挑，旁边会提示文字清不清楚。侧边栏、标签页和磁盘的图标是配合主题画的简约版，想要 Windows 的图标也能换回去。

![八组主题，每一张左半浅色、右半深色：陶土、鼠尾草、海港、薰衣草、玫瑰、琥珀、湖水绿、石墨](docs/themes-cn.png)

### 大小、按法与语言

- 文字、工具栏图标、右键菜单的大小各自调整
- 每个快捷键都能换成自己顺手的按法
- 侧边栏可以添加“进行中”“已完成”之类的标签，把文件夹拖进去固定
- 界面有繁体中文、简体中文（大陆用语）与英文

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="performance"></a>

## 十　性能

用 Rust 直接调用 Windows API 写成，没有任何第三方依赖，也不需要 .NET 或其他运行环境。没事做的时候，它就真的什么都不做。

**打开与浏览**

| 项目 | 实测 |
|---|---|
| 启动到看见窗口 | 0.13 秒 |
| 启动到列出起始文件夹 | 0.2 秒 |
| 打开 System32（4,725 个项目） | 0.03 秒 |
| 打开 WinSxS（32,087 个项目） | 0.06 秒 |
| 读取 10 万个文件的文件夹 | 0.16 秒 |
| 10 万个项目按名称排序 | 0.06 秒 |

**搜索文件名（含子文件夹）**

| 范围 | 第一次 | 之后 |
|---|---|---|
| 用户文件夹（约 16 万项） | 1.2 秒 | 0.2 秒 |
| Windows 文件夹（约 28 万项） | 3.7 秒 | 0.7 秒 |

第一批结果 0.1～0.16 秒就出现，边找边列，随时可以取消。

**快速预览**

| 文件 | 第一次 | 再看一次 |
|---|---|---|
| 1 MB 的代码 | 0.07 秒 | 0.001 秒 |
| 1920×1080 的图片 | 0.16 秒 | 0.001 秒 |
| PDF 第一页 | 0.8 秒 | 0.001 秒 |

**占用的资源**

| 项目 | 实测 |
|---|---|
| 空闲 30 秒的 CPU | 0～0.05 % |
| 内存（刚打开） | 26 MB，其中私有内存 6 MB |
| 内存（打开过大文件夹后） | 40 MB，其中私有内存 14 MB |
| 关闭窗口到程序结束 | 0.07 秒 |
| 主程序大小 | 3.1 MB |

<sub>测试环境：Intel Core Ultra 5 245KF、32 GB 内存、NVMe SSD、Windows 11 家用版（组建 26200），2026-12-23。电脑、磁盘缓存、杀毒软件和文件内容不同，数字会有差异。大部分项目可以用项目里的 `perf.ps1` 在你的电脑上重测一次。</sub>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="install"></a>

## 安装

**系统需求**：Windows 11，64 位（x64）。不需要 .NET、Office 或其他运行环境。

1. 到 [Releases](https://github.com/Pity0125/Stillfeather/releases/latest) 下载 `StillfeatherSetup.exe`。只有这一个文件，安装时不需要网络。
2. 运行后选安装位置。默认是 `%LOCALAPPDATA%\Programs\Stillfeather`，只装给当前用户，不需要管理员权限。
3. 勾选想要的项目（设为默认文件管理器、接管打开／保存窗口、桌面快捷方式、开始菜单），按“安装”。想先试用又不换掉文件资源管理器，就取消勾选“设为默认文件管理器”。

已经装过时直接覆盖升级，设置与常用位置都会保留。

> [!NOTE]
> 如果 Windows 显示“Windows 已保护你的电脑”，这是 SmartScreen 对下载量还少或没有数字签名的程序的提醒。请先确认文件是从这个项目的 [Releases](https://github.com/Pity0125/Stillfeather/releases) 页面下载的，再按“更多信息”→“仍要运行”。
>
> 少数杀毒软件也可能把还没有数字签名的新程序误判为可疑。每个版本发布前都会用 [VirusTotal](https://www.virustotal.com) 检查；遇到误判欢迎[反馈](https://github.com/Pity0125/Stillfeather/issues)。

<details>
<summary><b>命令行安装（批量部署用）</b></summary>

| 参数 | 说明 |
|---|---|
| `/S` | 静默安装，不显示界面（和界面上的默认一样会设为默认文件管理器） |
| `/D=路径`（放在最后）或 `--dir 路径` | 安装位置 |
| `--no-default-explorer` | 不设为默认文件管理器 |
| `--file-picker` | 其他程序打开或保存文件时也用 Stillfeather（默认不使用） |
| `--desktop` | 创建桌面快捷方式（静默安装默认不创建） |
| `--no-start-menu` | 不加入开始菜单 |
| `--launch` | 安装完成后打开 Stillfeather |

静默卸载：`"…\Stillfeather\Uninstall.exe" /S`。完整参数见 [DEVELOPMENT.md](DEVELOPMENT.md)。

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="shortcuts"></a>

## 快捷键

按 `F1` 或点右上角的 `?` 查看当前的按键（搜索中按 `F1` 直接打开语法表）。下面是默认值，都可以在设置改。

<details>
<summary><b>展开快捷键一览</b></summary>

| 按键 | 功能 |
|---|---|
| Ctrl+T、Ctrl+N | 新建标签页 |
| Ctrl+W、用中键点标签页 | 关闭标签页 |
| Ctrl+Tab、Ctrl+Shift+Tab、Ctrl+PgUp／PgDn | 切换标签页 |
| Ctrl+1～8、Ctrl+9 | 跳到第 1～8 个标签页、最后一个标签页 |
| Ctrl+Shift+T | 重新打开刚关掉的标签页 |
| Ctrl+Shift+PgUp／PgDn、拖动标签页 | 调整标签页顺序 |
| Ctrl+\\ | 切换单栏／双栏 |
| Ctrl+E、Alt+D | 编辑路径 |
| Ctrl+P | 快速前往最近去过或固定的文件夹 |
| Ctrl+F | 搜索 |
| 搜索框打字／Enter | 筛选当前的列表／搜索 |
| 搜索框按 ↓ | 最近搜索 |
| 用中键点文件夹 | 在新标签页打开 |
| Alt+←／→／↑、Backspace | 后退／前进／上一级 |
| F5 | 刷新 |
| F2 | 重命名（选多个时是批量重命名） |
| 改名时按 Tab／Shift+Tab | 接着改下一个／上一个 |
| Delete、Ctrl+D | 删除到回收站 |
| Shift+Delete | 永久删除（会先确认） |
| Ctrl+C／X／V | 复制／剪切／粘贴 |
| Ctrl+Z | 撤销 |
| Ctrl+Shift+C | 复制路径 |
| Ctrl+Shift+N | 新建文件夹 |
| Alt+Enter | 属性 |
| 按住空格键 | 放大预览，松开就关闭（按住时方向键换项目） |
| 轻点空格键 | 放大预览并留着，再按一次或 Esc 关闭 |
| Ctrl+Shift+1～8 | 切换视图（记在当前的文件夹） |
| F12、Ctrl+, | 设置 |
| F1 | 帮助页 |
| 后退／前进按钮点右键 | 列出去过的文件夹 |
| 在列表或侧边栏直接打字 | 跳到名称开头相符的项目 |

</details>

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="update"></a>

## 更新与卸载

Stillfeather 在后台检查新版（最多每 20 小时一次），有新版时告诉你改了什么，选“更新”“跳过这个版本”或“稍后”。不想收到提醒，可以在 设置 › 关于与更新 关掉。

- 发布信息必须有 Stillfeather 的签名才会被接受，签名用的私钥离线保存、不在 GitHub 上；下载的安装程序还要和发布信息里的大小与 SHA-256 完全相符才会运行。
- 卸载：Windows“设置 › 应用 › 安装的应用”找到 Stillfeather。它会把文件资源管理器的设置改回去，移除程序、快捷方式与自己的设置和记录，**你的文件完全不受影响**。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="privacy"></a>

## 隐私与反馈

- 不收集、也不上传任何使用数据。平常唯一的连接是向 GitHub 检查更新，可以关闭。
- 只有在 设置 › 意见反馈 按“发送”时，才会把你写的内容连同 Stillfeather 版本、Windows 版本与界面语言，通过 FormSubmit 服务发送给开发者；不需要、也不会附上你的 email、账号、电脑名称、文件或文件夹名称。
- 设置与记录都在你的电脑上：`%LOCALAPPDATA%\Stillfeather`。

遇到问题或想要新功能，最简单的方式是 设置 › 意见反馈，写好按“发送”就好（Ctrl+Enter 也可以）。担心没送达的话，同一页的“到 GitHub 反馈”会打开 [Issues](https://github.com/Pity0125/Stillfeather/issues) 并先帮你复制内容。

程序意外关闭时，`%LOCALAPPDATA%\Stillfeather\logs` 里的 `trace.log` 与 `crash.log` 能帮忙找原因（连续崩溃而自动改回文件资源管理器时是 `trace-before-rescue.log` 与 `crash-before-rescue.log`）。日志文件可能包含文件夹路径，附上前可以先看过。

<p align="right"><a href="#toc">↑ 回到目次</a></p>

<a name="build"></a>

## 构建与授权

在 Windows 上双击 `Launch.cmd` 就能构建并启动（没有 Rust 时会询问是否自动安装）；`BuildSetup.cmd` 生成安装程序；PowerShell 运行 `.\test.ps1` 运行全部测试。细节见 [DEVELOPMENT.md](DEVELOPMENT.md)，各版本更改见 [CHANGELOG.md](CHANGELOG.md)。

Stillfeather 以 [GNU General Public License v3.0](LICENSE)（或之后的版本）授权：可以自由使用、修改与分发；分发修改过的版本时，也必须以同样的授权公开源代码。

<p align="right"><a href="#toc">↑ 回到目次</a></p>
