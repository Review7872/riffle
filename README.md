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

## 许可证

本项目采用 [MIT 许可证](LICENSE)。拼音短语词典来自 [mozillazg/phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data)（MIT），许可文件位于 `crates/core/data/LICENSE-phrase-pinyin-data.txt`。
