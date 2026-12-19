# Riffle 开发指南

## 1. 环境要求

| 依赖 | 版本 | 说明 |
| --- | --- | --- |
| Windows | 10 1809+ / 11 | 目标平台 |
| Rust | stable（MSVC 工具链） | 通过 [rustup](https://rustup.rs/) 安装，`rustup default stable-msvc` |
| Visual Studio 生成工具 | 2022 | 安装"使用 C++ 的桌面开发"工作负载（MSVC v143 + Windows SDK） |
| Node.js | 20+（当前 24） | 前端构建 |
| WebView2 Runtime | 最新 | Win11 自带；Win10 通常已随 Edge 安装 |
| Git | 任意 | 版本管理 |

> 当前机器（2026-12-19）环境已就绪：Rust / cargo 1.100.1（stable-x86_64-pc-windows-msvc）、VS 2022 生成工具 17.14.47（MSVC 14.44 + Windows SDK 10.0.26100）、Node 24 / npm 11、git、WebView2 159。注意新开终端后 Rust 的 PATH 才会自动包含 `%USERPROFILE%\.cargo\bin`。

## 2. 常用命令

```powershell
# 安装前端依赖
npm install

# 前端类型检查 + 生产构建（不依赖 Rust）
npm run build

# 前端开发服务器（仅 UI，浏览器中调试）
npm run dev

# Rust 检查与测试
cargo check --workspace
cargo test -p riffle-core
cargo test -p riffle                        # 单元测试 + M2 集成测试（含真实机器扫描）
cargo test -p riffle-core --release -- --nocapture performance_1000_items

# 重新生成短语词典（源文件：phrase-pinyin-data 的 pinyin.txt）
node scripts/import-phrases.mjs <pinyin.txt> crates/core/data/phrases.txt

# 重新生成应用图标（源文件 assets/icon-source.webp，需要 Pillow）
python -m pip install pillow
python scripts/gen-icons.py

# Tauri 开发运行（需要 Rust + MSVC）
npm run tauri dev

# 发布打包
npm run tauri build
```

## 3. 代码约定

- **Rust**：`cargo fmt` 格式化；公开项写文档注释；模块职责见架构书 §3。核心逻辑（匹配/拼音/排序/统计）只写在 `riffle-core`，平台相关代码不进入该 crate。
- **可调常量**：匹配基础分、frecency 参数等集中放在对应模块顶部并注明含义，不散落魔法数字。
- **TypeScript/React**：函数组件 + Hooks；所有可见文案通过 `t()` 获取；样式只用 `themes/` 中的 CSS 变量，不在组件内写死颜色与圆角。
- **命名**：文件名 `snake_case`（Rust）/ `PascalCase`（React 组件文件）/ `kebab-case`（CSS）。
- **错误信息**：IPC 错误统一 `ERR_<CODE>: <message>` 格式，前端按代码翻译。
- **提交**：一个提交只做一件事；提交信息用祈使句简述改动（如 `feat(core): add pinyin initial matching`）。

## 4. 目录速查

- `crates/core/` — 平台无关核心（模型、规范化、拼音、匹配、排序、frecency）
- `src-tauri/` — Tauri 壳与 Windows 集成（扫描、图标、启动、窗口、热键、托盘、字体、命令）
- `src/` — 前端（浮窗、设置、主题、i18n）
- `docs/` — 需求、架构、路线图、本指南
- `assets/` — 设计源文件（图标源图 `icon-source.webp`）
- `scripts/` — 图标生成（`gen-icons.py`）与拼音词典导入脚本

## 5. 开发流程

1. 按 [roadmap.md](roadmap.md) 的里程碑推进，每个里程碑先补齐核心逻辑的测试再对接 UI。
2. 修改匹配/排序/拼音规则时，同步更新 `riffle-core` 测试用例与架构书 §6–§8 的描述。
3. 涉及交互或视觉的改动，在 Win10 与 Win11 上各检查一次。
4. 里程碑完成后对照验收标准逐条走查，更新路线图状态。
