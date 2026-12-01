# Comparer

> 一个本地优先、对标 Beyond Compare 的文件比较工具。基于 **Tauri 2 + Vue 3 + Rust**，支持文本、表格、文件夹、十六进制、图片、三向合并等六种视图，并可直接连接 FTP / SFTP / HTTP 等远程文件进行比较。

[![Platform](https://img.shields.io/badge/platform-Windows%2010%201803%2B-blue.svg)](https://www.microsoft.com/windows/)
[![Stack](https://img.shields.io/badge/stack-Tauri%202%20%C2%B7%20Vue%203%20%C2%B7%20Rust-orange.svg)](https://tauri.app/)
[![Version](https://img.shields.io/badge/version-0.1.0-green.svg)](package.json)
[![Language](https://img.shields.io/badge/语言-简体中文%20%2F%20English-purple.svg)](README_EN.md)

**English documentation:** [README_EN.md](README_EN.md)

---

## 目录

- [为什么做这个](#为什么做这个)
- [界面一览](#界面一览)
- [核心功能](#核心功能)
- [六种比较视图](#六种比较视图)
- [快速开始](#快速开始)
- [使用说明](#使用说明)
- [远程文件比较](#远程文件比较)
- [命令行工具与 Agent Skill](#命令行工具与-agent-skill)
- [技术架构](#技术架构)
- [项目结构](#项目结构)
- [测试](#测试)
- [已知限制与路线图](#已知限制与路线图)
- [许可证](#许可证)

---

## 为什么做这个

日常排查问题时，经常需要对着两份日志、两份配置、两份 Excel 找差异。在线工具要上传文件、命令行工具看不清中文和行内差异、老牌软件又常常不够顺手。Comparer 的目标很简单：

1. **本地运行，文件不出机器**；
2. **差异看得清**：行内字符级高亮、空白字符可视化、CR/LF 逐行区分；
3. **大文件不卡**：虚拟滚动 + Rust 侧计算，十万行级别日志也能流畅定位；
4. **比较完能直接改**：左右两侧都可以行内编辑，按侧保存并自动备份。

## 界面一览

起始页：选择比较类型，或者把两个文件 / 文件夹直接拖进来。路径框支持手动输入、粘贴、回车比较，也可以点右侧按钮浏览。

![起始页](docs/images/home.png)

六种视图共享同一套交互：上一处 / 下一处、仅显示差异、交换左右、刷新、会话历史，以及中英文界面与明暗主题。

![功能总览](docs/images/features.svg)

差异展示：左右分栏、行内高亮、连续差异按「块」计数，跳转时自动把横向滚动也带到差异位置。

![差异展示](docs/images/diff-demo.svg)

## 核心功能

- **字符级差异**：不只标出「哪一行不同」，还能标出这一行里到底哪几个字符不同；中文按显示宽度计算，不会错位。
- **空白字符可视化**：`·` 空格、`→···` 制表符、`␍` 回车、`␊` 换行、`␍␊` CRLF，零宽字符与控制字符也有对应字形，鼠标悬停可看说明。
- **逐行行尾识别**：后端记录**每一行**真实的行尾类型，混合行尾文件也能看清；孤立 `\r` 仍按行内容处理，不会把两份日志误判成相同。
- **差异块导航**：一段连续差异算「一处」，上一处 / 下一处按块跳转并循环，当前块整段高亮，同时处理横向定位。
- **直接编辑与保存**：双击行即可编辑；两侧各有独立的保存按钮（软盘图标），显示未保存行数；写入前自动备份为 `.comparer.bak`，保留原编码与行尾风格。
- **本地 / 远程任意组合**：每一侧都能独立选本地文件/文件夹或远程文件/文件夹；远端内容取回到临时目录后走完全相同的比较流程。
- **比较规则与过滤器**：集中设置默认忽略空白、忽略大小写、文件夹比较方式、排除规则、隐藏文件、文件名大小写；保存后立即应用到已打开的视图。
- **会话与历史**：最近比较的文件对保存在本地，从历史一键重开；单实例运行，从资源管理器或命令行传入路径会转发到已打开的窗口。
- **细节**：无边框窗口、明暗主题、中英文切换、字体大小调节、语法高亮、Windows 右键菜单集成。

## 六种比较视图

| 视图 | 适用对象 | 主要能力 |
| --- | --- | --- |
| 文本比较 | 任意文本 / 代码 / 日志 | 编码自动识别、行内高亮、忽略空白/大小写、行编辑与按侧保存 |
| 表格比较 | `.xlsx` / `.xls` / `.csv` / `.tsv` | 工作表切换、CSV 分隔符、单元格级差异、交换左右、横向定位 |
| 文件夹比较 | 两个目录（本地或远端 FTP/FTPS/SFTP） | 递归扫描、大小/时间/内容哈希、排除规则、目录树展开 |
| 十六进制比较 | 二进制文件 | 字节偏移、差异高亮、分块读取、同步滚动 |
| 图片比较 | PNG / JPG / BMP / GIF / WebP | 像素差异、差异区域框选、缩放同步 |
| 三向合并 / 多文件 | 三个版本或多个文件 | 左/基/右并列对照、多文件哈希对照、快速交换 |

Word / PDF / 电子书等会抽取为文本后进入只读比较视图（不会写回原文件）。

## 快速开始

### 环境要求

- Node.js 18+ 与 npm
- Rust（Windows GNU 工具链，`rust-toolchain.toml` 已固定）
- Windows 10 1803+ / Windows 11（内置 WebView2 运行时）
- [Git for Windows](https://gitforwindows.org/)（**仅 SFTP / SCP 需要**，它自带支持 SFTP 的 curl）

### 开发调试

```bash
npm install
npm run dev        # 只启动 Vite，可用普通浏览器打开调试 UI
npm run app:dev    # 启动 Tauri 桌面应用
```

### 构建发布版

统一使用跨平台的 Python 脚本（原 `scripts/build.ps1` 已移除）：

```bash
python scripts/build.py                     # Windows: packer 安装包；Linux: deb + AppImage；macOS: 未签名 dmg
python scripts/build.py --no-package        # 只编译二进制
python scripts/build.py --tauri             # Windows 改用 Tauri NSIS
python scripts/build.py --bundles dmg       # macOS 未签名 dmg（需在 macOS 上运行）
python scripts/build.py --target universal-apple-darwin --bundles dmg
```

脚本会依次完成：前端构建 → Rust release 编译（带 `custom-protocol`）→ 编译 `comparer-cli` → 校验前端资源已内嵌 → 按平台打包。本地 Windows 默认产物为 `dist/Comparer_Setup_0.1.0.exe`；CI 产物会按系统重命名：

- `Comparer_<版本>_Windows_x64.msi`
- `Comparer_<版本>_Linux_x64.deb`
- `Comparer_<版本>_macOS_universal.dmg`

每个安装包都包含桌面应用、`comparer-cli` 和 `skills/comparer/SKILL.md`。

推送 `v*` tag 触发 CI 时，workflow 会用 tag 名自动同步 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 与 README 中的版本号，产物名与 tag 保持一致。本地也可手动执行 `python scripts/sync_version.py 1.0.1`。

> **macOS 不能在这台 Windows 上直接编出 `.dmg`**：即使不签名，Tauri 仍需要 macOS 的 SDK 与打包工具。请使用 GitHub Actions 的 `macos-latest` runner（见 `.github/workflows/release.yml`），或在真实 Mac 上运行上面的命令。
>
> 若安全软件锁住了 `target` 下的锁文件，可设置 `RUSTC_STAGE=1` 跳过 `proc-macro2` 的构建探针。

## 使用说明

1. **选文件**：在起始页点「文本比较」等卡片，或在路径框里直接输入 / 粘贴路径，回车即比较。点右侧文件夹图标可浏览选择。
2. **看差异**：工具栏的 `0/2` 表示「2 处差异块」；用上下箭头或「上一处 / 下一处」跳转，到末尾会循环回第一处。
3. **改内容**：双击某一行进入编辑，回车提交、Esc 取消。改完后对应面板头部的软盘按钮会亮起并显示未保存行数；点它或按 `Ctrl+S` 保存。
4. **同步一侧到另一侧**：右键差异行，可复制单行或整块到对侧；工具栏箭头按钮做整块同步。
5. **调规则**：工具 → 比较规则与过滤器，设置默认规则与排除项，保存后立即重算已打开的视图。
6. **会话**：标签页可同时打开多个比较会话，会话菜单支持关闭其他 / 全部、刷新、交换左右。

## 远程文件比较

Comparer 按 Beyond Compare 的方式处理来源：**每一侧都可以独立选择本地文件/文件夹或远程文件/文件夹**，所以本地 ↔ 远程、远程 ↔ 远程、本地 ↔ 本地都走同一套比较视图。

- 每个路径框右侧有云形按钮：点它打开单侧远程选择器，填主机、路径和认证方式，必要时用「浏览目录」逐级进入目录，选好后取回到临时目录。
- 工具菜单里的 **远程文件比较** / **远程文件夹比较** 用于一次配置两侧远程端点。
- 远端内容取回后变成普通本地临时路径，后续比较、编辑、保存、目录递归逻辑完全复用本地流程。**对远端取回收到的文件/目录的修改会自动回写远端**：文本比较里同步差异块、手工编辑后保存（Ctrl+S）、合并写回中心、文件夹比较里复制/删除到远端侧，都会在写回本地临时副本后同步上传到远端对应路径（支持 FTP / FTPS / SFTP / SCP 上传；删除远端支持 FTP / FTPS / SFTP）。保存、同步、复制的成功提示里会带上远端路径。若远端上传失败，本地已保存但会提示「本地已保存，但回写远端失败」。

![远程比较对话框](docs/images/remote-compare.png)

![单侧远程选择器](docs/images/remote-picker.png)

**支持的协议**

`SFTP` · `SCP` · `FTP` · `FTPS`（隐式 990 / 显式 STARTTLS） · `HTTPS` · `HTTP`

**支持的认证方式**

| 协议 | 可选认证 |
| --- | --- |
| SFTP / SCP | 密码、私钥（可带口令短语）、SSH Agent |
| FTP / FTPS | 匿名、密码、客户端证书 |
| HTTP / HTTPS | 匿名、密码（Basic）、Bearer Token、客户端证书 |

远端**文件**支持上面全部协议；远端**文件夹**的浏览与递归取回支持 `FTP` / `FTPS` / `SFTP`（`SCP` 与 HTTP 没有标准目录协议，只能取单个文件）。目录取回会保留相对结构，最多 2000 个文件、16 层深度。

凭据通过 curl 的 stdin 配置传入，**不会出现在命令行或进程列表里**；错误消息中的密码、口令、Token、用户名会被打码。临时文件按时间戳命名，24 小时后自动清理。

> **SFTP / SCP 的前提**：Windows 自带的 `curl.exe` 没有编入 SFTP。程序会按顺序寻找支持 SFTP 的 curl：程序目录 `remote\curl.exe` → Git for Windows 的 `mingw64\bin\curl.exe` → 系统 curl（校验协议列表）。若都找不到，会给出明确提示。FTP / FTPS / HTTP / HTTPS 用系统 curl 即可。

## 命令行工具与 Agent Skill

每个安装包都带有独立的 `comparer-cli`（Windows 为 `comparer-cli.exe`），面向脚本和 AI Agent。默认输出结构化 JSON，差异数量有上限，退出码有明确语义：

```bash
comparer-cli --help
comparer-cli compare a.txt b.txt
comparer-cli compare a.txt b.txt --ignore-whitespace --max-diffs 20 --max-chars 300
comparer-cli detect a.txt b.csv config.yaml
```

退出码：`0` 相同、`1` 有差异、`2` 参数或运行错误。`compare` 的 JSON 包含 `status`、`hasDifferences`、`stats`、`diffs[]`；每条差异带 `kind`、`leftLine`、`rightLine`、`leftText`、`rightText`，并告诉你输出是否被 `truncated`。

CLI 只接受**本地路径**，且**只读**。如果要比较远程内容，先在桌面端用单侧远程选择器取回到临时目录，再把临时路径传给 CLI；CLI 本身不接受 URL 或凭据参数，也不会上传/回写。回写远端（保存、同步、复制、删除）只能在桌面端完成。

配套 Skill 位于安装包的 `skills/comparer/SKILL.md`，其中说明了如何定位可执行文件、如何调用 `compare` / `detect`、JSON 字段含义，以及推荐的 Agent 工作流。

## 技术架构

![架构图](docs/images/architecture.svg)

前端只负责呈现与交互；比较、编码探测、文件读写都在 Rust 侧完成，通过 Tauri IPC 调用。远程端点先取回到临时目录再进入同一套本地引擎；目录递归、Excel 解析、文档抽取、图片像素比较等任务放在 `spawn_blocking` 中执行，避免阻塞 UI；大文件按块读取，前端配合虚拟滚动只渲染可见行。

- **前端**：Vue 3 + TypeScript + Element Plus + Pinia + vue-i18n，Vite 构建
- **桌面壳**：Tauri 2，无边框窗口、单实例、CLI 参数转发、系统右键菜单
- **内核**：Rust，自研逐行/行内 diff，配合 `calamine`、图片与 PDF 处理库
- **传输**：curl（stdin 配置），不引入 ssh2 / openssl 原生依赖

## 项目结构

```text
comparer/
├── src/                     # Vue 前端
│   ├── views/               # 六种比较视图 + 起始页
│   ├── components/          # 标题栏、路径输入、规则/远程对话框等
│   ├── stores/              # 会话、设置、状态、命令总线
│   ├── api/                 # Tauri invoke 封装
│   ├── i18n/                # 中英文文案
│   └── styles/              # 主题与比较视图样式
├── src-tauri/               # Rust 后端
│   └── src/
│       ├── cli.rs           # comparer-cli 命令解析与输出
│       ├── bin/
│       │   └── comparer-cli.rs  # CLI 入口
│       ├── textdiff.rs      # 文本加载与差异算法
│       ├── table_diff.rs    # Excel / CSV / TSV
│       ├── folder.rs        # 目录比较
│       ├── hexdiff.rs / imgdiff.rs
│       ├── doctext.rs       # Word / PDF 文本抽取
│       ├── remote.rs        # FTP/FTPS/SFTP/SCP/HTTP(S) 取回
│       └── merge.rs / detect.rs / fsops.rs / ipc.rs / shellmenu.rs
├── scripts/                 # 构建、版本同步、图标、右键菜单权限脚本
├── skills/comparer/         # Agent Skill（SKILL.md）
├── samples/                 # 演示与单元测试用样本文件
├── tests/                   # Python 构建辅助脚本测试
├── docs/images/             # README 插图
├── README.md                # 中文文档（本文件）
└── README_EN.md             # English documentation
```

## 测试

单元测试覆盖比较内核、编码与行尾、目录过滤、表格、十六进制、图片、类型检测、三向合并、同步回写、CLI 输出与远程认证配置，并使用 `samples/tests/` 下的固定样例文件保证结果可重复。

```bash
# Rust 内核与 CLI（70 个测试）
cd src-tauri && cargo test --lib

# 构建脚本辅助测试（版本同步）
python -m unittest discover -s tests -v
```

GitHub Actions 在每次 release 构建前都会运行这两组测试。

## 已知限制与路线图

当前版本明确不做的事：

- 文档比较（Word / PDF）是抽取文本后的**只读视图**，不支持回写；
- 「编辑 → 撤销 / 重做 / 查找」与「检查更新」「快捷键帮助」菜单项仍是预留项；
- 远程比较目前只取回**单个文件**到临时目录，不支持直接浏览远端目录树或把改动写回远端；
- 三向合并提供并列对照，尚未提供一键采纳某一侧到结果文件；
- FTP 显式 TLS 依赖服务端正确支持 STARTTLS。

后续计划：补齐编辑相关命令、远端目录浏览与回写、合并结果的保存，以及更完善的差异过滤规则。

## 许可证

本项目暂未附带 LICENSE 文件。如需使用、二次开发或参与贡献，请通过仓库 Issue 与作者联系。
