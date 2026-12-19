<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="Riffle icon" />
</p>

<h1 align="center">Riffle</h1>

<p align="center">
  <strong>一款专注应用启动的轻量 Windows 启动器</strong><br />
  敲下中文、英文、拼音首字母或模糊字符，应用立刻出现在手边。<br />
  Rust + Tauri 2 + React，原生、快速、可换肤。
</p>

---

**Riffle**（发音近似 “RIFF-ul”，原意是快速翻动书页/卡片）是一款键盘优先的 Windows 应用启动器：只做“启动应用”这一件事，并把速度、中文/拼音匹配、可管理性和视觉质感做到更好。

项目灵感来自 **macOS Spotlight** 的“按下热键、输入、回车”体验和 **Flow Launcher** 的沉浸式浮窗与可定制外观，但 Riffle 是独立实现，只保留真正高频的能力，不追求复刻 Flow Launcher 的全部功能。

## 特性

- **一键即达**：全局热键（默认 `Alt+Space`，可自定义）唤起浮窗，输入后回车启动；`Alt+1~5` 可直接打开前五个结果。
- **只做启动**：v1.0 不包含插件、文件内容搜索、计算器、网页搜索等额外功能。
- **懂中文**：拼音首字母、全拼、中文子串、英文子串、英文单词首字母、模糊子序列、多音字（重庆 `cq/zq`、银行 `yh/yx`）全部支持。
- **越用越顺手**：frecency（使用频率 + 最近使用时间）学习，常用应用自动置顶。
- **完全可控**：支持开始菜单（用户 + 系统）、UWP / Microsoft Store 应用、桌面快捷方式，以及手动添加的单个文件或文件夹（递归扫描，超过 255 个可打开文件时提示，可强制添加）；应用列表完整展示图标、中英文名、位置与来源，可筛选、批量启用/禁用、改名与编辑拼音。
- **好看且可换肤**：内置 `Flow · Windows 11`、`Flow · Windows 10`、`macOS` 三套皮肤，各有浅色/深色并支持跟随系统；支持导入自定义字体（如 JetBrains Mono）。
- **窗口随心调**：宽度、高度模式、最大行数、界面缩放、行密度、图标大小、显示器、对齐与偏移、垂直位置、背景不透明度、模糊开关、输入时变实、动画与提示开关；支持拖动手柄移动浮窗并按显示器记住位置；配置可导出/导入 JSON 预设。
- **双语与系统集成**：完整中英文界面、托盘图标（可隐藏）、开机自启、单实例、自定义右键菜单。
- **轻巧**：Rust 实现，内存占用低、唤起快，单个安装包即可分发。

## 界面与外观

- **浮窗**：无边框圆角毛玻璃浮窗，大号搜索栏 + 结果列表（图标、中英文名、类型/路径、命中高亮、Alt+N 提示），支持键盘导航与 `Ctrl+Enter` 打开所在位置。
- **三套皮肤**：`Flow · Windows 11`（Fluent 风格、强调竖条）、`Flow · Windows 10`（经典 Flow 观感、实心蓝侧栏）、`macOS`（蓝色胶囊选中态、图标右置、内置 Inter 字体），每套均有浅色/深色。
- **设置中心**：常规 / 窗口 / 来源 / 应用列表 / 关于五个分页；皮肤与深浅色点击即时生效；自研 Fluent 风格开关、下拉、分段控件与皮肤预览卡。

## 技术栈

| 层 | 选型 |
| --- | --- |
| 桌面壳 | Tauri 2（Windows WebView2） |
| 核心逻辑 | Rust（`riffle-core` 平台无关 crate + `src-tauri` 平台集成） |
| 前端 | React 19 + TypeScript + Vite，原生 CSS 变量驱动多皮肤 |
| 拼音 | `pinyin` crate + 自备开源短语词典（多音字处理） |
| 平台能力 | `windows` crate（快捷方式解析、UWP 枚举、图标提取、Shell 启动、DWM/系统模糊）、`window-vibrancy` |
| 持久化 | 本地 JSON 文件（设置、扫描缓存、用户覆盖、使用统计） |

## 目录结构

```
riffle/
├── README.md                 项目介绍（本文件）
├── LICENSE                   MIT 许可证
├── docs/
│   ├── requirements.md       需求规格 v1.0
│   ├── architecture.md       架构书
│   ├── roadmap.md            项目路线图（里程碑与验收标准）
│   └── development.md        开发指南（环境、命令、约定）
├── assets/                   设计源文件（icon-source.webp）
├── crates/
│   └── core/                 riffle-core：平台无关核心（模型、拼音、匹配、排序、frecency）
├── src-tauri/                Tauri 应用壳与 Windows 平台集成（Rust）
├── src/                      React 前端（浮窗 UI、设置、皮肤、i18n）
├── scripts/                  图标生成、词典导入脚本
├── package.json
└── ...
```

## 文档

- [需求规格 v1.0](docs/requirements.md) — 做什么、不做什么、边界条件
- [架构书](docs/architecture.md) — 技术选型、模块划分、数据模型、算法与数据流
- [项目路线图](docs/roadmap.md) — 里程碑 M0–M6 与验收标准
- [开发指南](docs/development.md) — 环境搭建、常用命令、代码约定

## 开发

环境要求：

- Windows 10 1809+ / Windows 11
- [Rust](https://rustup.rs/)（stable，MSVC 工具链）
- Visual Studio 2022 生成工具（“使用 C++ 的桌面开发”工作负载）
- Node.js 20+（当前使用 24）
- WebView2 Runtime（Windows 11 自带，Windows 10 通常已随 Edge 安装）
- 可选：Python + Pillow（仅重新生成图标时需要）

```powershell
npm install
npm run tauri dev      # 开发运行
npm run tauri build    # 生成发布版与 Windows 安装包
```

发布产物默认位于 `target/release/bundle/`（NSIS 安装程序与 MSI）。数据目录为 `%APPDATA%\com.riffle.launcher\`；从早期工作名 RFL（`com.rfl.launcher`）升级时会自动迁移旧数据。

## 测试

```powershell
cargo test --workspace                       # Rust 单元测试与集成测试
cargo clippy --workspace --all-targets -- -D warnings
npm run build                                # 前端 TypeScript 检查与构建
python scripts/gen-icons.py                  # 从 assets/icon-source.webp 重新生成全套图标
```

## 性能对比：Riffle vs Flow Launcher

以下为同一台机器上的本地实测数据（2026-12-19），仅代表该环境，内存会随 WebView2 版本与使用状态有 ±10% 左右波动。

**测试环境**

- 系统：Windows 10 Pro for Workstations（10.0.19045，x64）
- CPU：AMD Ryzen 5 9600X（6 核 12 线程）
- 内存：16 GB（系统可用 15.2 GB）
- 对比版本：Flow Launcher **2.0.3**（`%LOCALAPPDATA%\FlowLauncher\app-2.0.3`） vs Riffle **0.1.0** Release（安装版）
- WebView2 Runtime：159.0.4402.55

| 指标 | Flow Launcher 2.0.3 | Riffle 0.1.0 |
| --- | --- | --- |
| 安装占用 | 约 237 MB | 约 **9.7 MB**（单 exe，WebView2 使用系统运行时） |
| 后台进程数 | **1** | 8（主进程 + 7 个 WebView2 子进程） |
| 任务管理器中主进程行（专用工作集） | 261.7 MB | **10.3 MB**（仅 `riffle.exe`；WebView2 子进程在任务管理器中单独列出） |
| 应用合计 · 专用工作集（任务管理器“内存”口径，含子进程） | 261.7 MB（占内存 1.69%） | **176.9 MB（占内存 1.14%）** |
| 应用合计 · 私有字节 Private Bytes（提交内存） | 311.6 MB（占内存 2.01%） | **263.4 MB（占内存 1.70%）** |
| 应用合计 · 工作集 Working Set（共享页按进程重复计数） | 429.0 MB（2.76%） | 523.1 MB（3.37%） |
| 空闲 CPU（20 秒采样） | 0.16% 单核（整机 0.013%，20 秒内 31 ms） | **< 0.08% 单核**（20 秒内采样为 0，低于 15.6 ms 计时精度） |
| 启动到主窗口创建 | 2.3–4.4 秒（3 次中位数 3.0 秒） | **31–32 毫秒**（中位数 32 ms） |
| 启动到首次热键唤出窗口 | 2.8–4.9 秒（3 次中位数 3.6 秒） | **0.34 秒**（中位数 0.34 s，含测试固定 0.25 s 等待） |
| 热键按下 → 窗口可见 | 中位数 18.9 ms（18.2–20.7 ms，n=6） | 中位数 21.3 ms（19.3–23.6 ms，n=6） |
| 核心搜索延迟（1008 条目） | 未按同口径测试 | 1.23 ms/次（2000 次搜索均值，release 构建） |

**测试方法**

- 内存 / CPU / 进程数：两者均为新启动进程、按热键唤出一次后隐藏并静置，CPU 以 20 秒 `TotalProcessorTime` 增量计算；内存使用 `Win32_PerfFormattedData_PerfProc_Process` 的 `WorkingSetPrivate`（任务管理器“内存”列口径）、`PrivateBytes` 与 `WorkingSet`，按进程树汇总（Flow 为单进程；Riffle 包含全部 `msedgewebview2.exe` 子进程），内存占比按系统可用总内存 15.2 GB 计算。
- 关于口径：任务管理器里 Riffle 一行只显示 `riffle.exe` 主进程（约 10 MB），WebView2 的子进程（渲染器、GPU、Utility 等）会作为独立的 `msedgewebview2.exe` 进程出现，比较应用整体占用时需把它们一起计入；而 `Working Set` 会把多个 WebView2 子进程共享的 DLL 页面重复统计，因此横向对比采用任务管理器同款的专用工作集（`WorkingSetPrivate`）。
- 启动时间：结束进程后重新启动，记录从 `CreateProcess` 到主窗口句柄创建的时间，以及随后按热键唤出窗口可见的总耗时，各跑 3 次；系统文件缓存已热。
- 热键延迟：通过系统级合成按键（Flow：`Alt+Space`；Riffle：`Alt+Shift+Space`）触发，从按键按下到 `IsWindowVisible` 为真计时，各测 6 次。
- 核心搜索：`cargo test -p riffle-core --release performance_1000_items -- --nocapture`。

**结论**

- **Riffle 领先**：启动速度（主窗口创建约快两个数量级，首次可唤出约 0.34 秒 vs 3.6 秒）、安装体积（约 9.7 MB vs 237 MB，约为其 1/24）、整体内存占用（按任务管理器专用工作集口径 176.9 MB vs 261.7 MB，低约 32%；私有字节 263.4 MB vs 311.6 MB）、空闲 CPU 与热键唤起延迟基本持平（差距约 2 ms）。
- **Flow Launcher 更简单**：单进程架构（Riffle 需要 1 个主进程 + 7 个 WebView2 子进程），进程数更少；Riffle 共享页工作集合计更高属于 WebView2 多进程共享 DLL 的统计效应，不代表实际额外占用。

## 许可证

本项目采用 [MIT 许可证](LICENSE)。拼音短语词典来自 [mozillazg/phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data)（MIT），许可文件位于 `crates/core/data/LICENSE-phrase-pinyin-data.txt`。
