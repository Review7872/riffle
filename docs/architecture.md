# Riffle 架构书

> 版本：v1.0（对应 [需求规格 v1.0](requirements.md)）· 状态：M0 已确立，随实现推进补充细节

## 1. 架构总览

Riffle 采用 **Tauri 2**：Rust 负责全部核心逻辑与 Windows 平台集成，WebView2 只负责渲染界面。核心逻辑中与平台无关的部分独立为 `riffle-core` crate，可单独单元测试；Windows 相关的扫描、图标、启动留在 `src-tauri`。

```
┌──────────────────────────────────────────────────────────────────────┐
│                        WebView2 前端（React + TS）                    │
│  浮窗 UI (launcher) │ 设置/应用列表 (settings) │ 皮肤 CSS 变量 │ i18n   │
└───────────────▲──────────────────────────────┬───────────────────────┘
                │ Tauri IPC (invoke / event)   │
┌───────────────┴──────────────────────────────▼───────────────────────┐
│                      src-tauri（Rust 应用壳）                         │
│  commands ── state ── window/hotkey/tray/autostart/single-instance    │
│  scan（开始菜单 / UWP / 桌面 / 手动源）  icons  launch  fonts  storage │
└───────────────▲──────────────────────────────────────────────────────┘
                │ 纯函数调用（无平台依赖）
┌───────────────┴──────────────────────────────────────────────────────┐
│                        crates/core（riffle-core）                        │
│  model │ normalize │ pinyin │ matcher │ ranker │ frecency             │
└──────────────────────────────────────────────────────────────────────┘
                │
        Windows 系统：COM(IShellLink / AppsFolder / IApplicationActivationManager)、
        Shell(AssocQueryString / ShellExecuteEx)、Shell 图标、DWM/亚克力、注册表
```

**设计原则**

1. **核心与平台分离**：匹配、排序、拼音、frecency 是纯 Rust 纯函数/数据结构，不依赖 Windows 与 Tauri，便于测试与调参。
2. **扫描结果可重建，用户数据不丢失**：扫描产物是缓存（`items.cache.json`），用户对名称/别名的修改、启用状态、使用统计独立存放（`overrides.json`、`usage.json`），按稳定 ID 合并。
3. **UI 只做展示与输入**：搜索不经过前端过滤，所有匹配在后端完成；前端每次输入只发一次查询。
4. **皮肤即变量**：三套皮肤共用组件与 DOM 结构，只切换根元素的 `data-skin` / `data-color-mode` 与 CSS 变量。
5. **不阻塞用户**：扫描、图标提取、字体解析等耗时操作一律后台执行，结果通过事件增量推送。

## 2. 技术选型

| 领域 | 选型 | 说明 |
| --- | --- | --- |
| 桌面框架 | Tauri 2（2.13.x） | Rust 内核 + 系统 WebView2；相比 egui 更适合多皮肤、自定义字体与完整设置界面，内存仍远低于 WPF/.NET |
| 核心语言 | Rust（stable，edition 2021） | 性能与安全；编译产物小 |
| 前端 | React 19 + TypeScript + Vite | 组件化写浮窗与设置页；不引入重型 UI 库 |
| 样式 | 原生 CSS + CSS 变量 | 完全掌控三套皮肤与动画，无运行时开销 |
| 拼音 | `pinyin` crate + 自备词组词典 | 多音字处理见 §6 |
| Win32 | `windows` crate | 快捷方式解析、UWP 枚举与启动、文件关联查询、Shell 启动、图标提取 |
| 毛玻璃 | `window-vibrancy` crate / DWM API | Win11 优先 Mica/Acrylic；Win10 上 `Win11` 皮肤用 Mica（不可用回退模糊），其余用经典模糊 `ACCENT_ENABLE_BLURBEHIND`（不用有残影 bug 的 Win10 亚克力），失败时回退 CSS 半透明 |
| 全局热键 | `tauri-plugin-global-shortcut` | 支持运行时重注册 |
| 自启 | `tauri-plugin-autostart`（或 HKCU Run 注册表） | 当前用户范围，无需管理员 |
| 单实例 | `tauri-plugin-single-instance` | 二次启动唤出已有实例 |
| 字体解析 | `ttf-parser` | 读取字体族名等信息用于字体管理 |
| 序列化 | `serde` + `serde_json` | 配置与缓存文件 |
| 异步运行时 | Tauri 内置 Tokio | 扫描、图标提取、字体导入后台化 |

**为什么不用 egui**：egui 更轻，但三套皮肤、字体导入与复杂设置页/应用列表需要大量自绘工作；Tauri 的 CSS 能力让视觉打磨和迭代成本大幅降低，且 WebView2 已是 Windows 10/11 的常驻组件。

## 3. 仓库与模块划分

```
riffle/
├── Cargo.toml                     Cargo workspace（crates/core、src-tauri）
├── package.json / vite.config.ts / tsconfig.json / index.html
├── crates/
│   └── core/                      riffle-core：平台无关核心
│       ├── data/
│       │   ├── phrases.txt        短语词典（phrase-pinyin-data 0.20.1 生成，MIT）
│       │   └── LICENSE-phrase-pinyin-data.txt
│       └── src/
│           ├── lib.rs
│           ├── model.rs           条目、来源、设置、命中结果等数据结构
│           ├── normalize.rs       查询与名称规范化（小写、去空白、全角处理等）
│           ├── pinyin.rs          词组词典 + 多音字多读音索引生成
│           ├── matcher.rs         各类匹配与打分、命中区间
│           ├── ranker.rs          命中分 + frecency 合成排序
│           ├── frecency.rs        使用统计模型与衰减公式
│           └── index.rs           SearchIndex：预计算索引、空查询与完整搜索入口
├── src-tauri/                     Tauri 应用壳 + Windows 集成
│   ├── Cargo.toml / build.rs / tauri.conf.json
│   ├── capabilities/              Tauri 权限（最小化）
│   ├── icons/                     应用图标资源
│   └── src/
│       ├── main.rs / lib.rs       入口与 Builder 装配
│       ├── state.rs               AppState 与并发访问、扫描调度、业务编排
│       ├── storage.rs             数据目录、原子读写
│       ├── settings.rs            设置加载、校验、保存
│       ├── overrides.rs           用户改名 / 别名 / 启用覆盖与合并
│       ├── util.rs                宽字符串、稳定 ID、路径键、COM 守卫等工具
│       ├── commands/              暴露给前端的 IPC 命令
│       │   ├── mod.rs
│       │   ├── settings.rs
│       │   ├── sources.rs
│       │   ├── items.rs
│       │   ├── search.rs
│       │   ├── launch.rs
│       │   ├── window.rs          hide_launcher / open_settings / set_window_theme
│       │   └── fonts.rs
│       ├── scan/
│       │   ├── mod.rs             扫描调度、去重、增量重建
│       │   ├── start_menu.rs      开始菜单 / 桌面快捷方式
│       │   ├── shortcut.rs        IShellLinkW 解析 .lnk
│       │   ├── uwp.rs             AppsFolder 枚举与 AUMID
│       │   ├── files.rs           手动单个文件 / 文件夹遍历
│       │   └── associations.rs    可打开文件判定（AssocQueryString）
│       ├── icons.rs               Shell 图标提取与 PNG 缓存
│       ├── launch.rs              ShellExecute / UWP 启动 / 打开所在位置
│       ├── window.rs              浮窗定位、显示隐藏、前景聚焦、亚克力/Mica、设置窗口
│       ├── hotkey.rs              全局热键注册与变更
│       ├── tray.rs                托盘图标与菜单（中英文文案）
│       ├── autostart.rs           开机自启（tauri-plugin-autostart）
│       └── fonts.rs               字体导入、复制、解析、列表
└── src/                           前端
    ├── main.tsx / App.tsx         入口与窗口分发；读取设置并应用语言 / 字体副作用
    ├── types.ts                   与 Rust 序列化结构对应的 TypeScript 类型
    ├── icons.ts / fonts.ts / errors.ts  图标内存缓存、自定义字体 @font-face 注册、错误码双语映射
    ├── theme.ts                   解析深浅色、设置 data-skin / data-color-mode，并通知后端窗口背景
    ├── windows/
    │   ├── launcher/              浮窗：LauncherWindow.tsx + launcher.css
    │   └── settings/              SettingsWindow.tsx + GeneralTab / SourcesTab / ItemsTab / AboutTab + settings.css
    ├── themes/skins.css           三套皮肤 × 浅色/深色全部 CSS 变量与动效
    ├── i18n/index.ts              中英文双语文案、setLanguage() 与 t()
    └── styles/base.css            全局基础样式（透明窗口）
```

## 4. 运行模型与状态

- **两个窗口**：
  - `launcher`：启动时创建但**隐藏**（预热 WebView，避免冷启动延迟）；设置 `decorations=false, transparent=true, always_on_top=true, skip_taskbar=true, resizable=false`。
  - `settings`：带正常标题栏的独立窗口；与浮窗一样在 `tauri.conf.json` 中预创建并保持隐藏（实测运行时用 `WebviewWindowBuilder` 二次创建 WebView 会停留在 `about:blank`，预创建后打开即显示，同时可立即响应设置变化与语言切换）。
- **单进程**：所有逻辑在 Tauri 主进程内。`AppState` 通过 `Arc` 注入 Tauri `State`：

```rust
pub struct AppState {
    settings: RwLock<Settings>,
    index: RwLock<SearchIndex>,      // 当前生效条目 + 预计算拼音索引
    overrides: RwLock<Overrides>,    // 用户改名 / 别名 / 启用状态
    usage: RwLock<UsageStats>,       // frecency 原始统计
    sources: RwLock<SourceRuntime>,  // 各手动源条目数、扫描状态
    scan_generation: AtomicU64,      // 防止旧扫描结果覆盖新结果
}
```

- **读写粒度**：搜索路径只拿 `index` 的读锁；扫描完成后构造新索引后整体替换写锁，避免长时间持锁。
- **后台任务**：扫描、重扫、字体导入使用 `tauri::async_runtime::spawn_blocking`；进度通过事件 `sources://progress` 推给设置页。
- **搜索调用**：前端每次输入 `invoke("search", { query, seq })`，后端同步返回（核心耗时为微秒到毫秒级）；前端丢弃过期 `seq` 的响应。IME 组字期间（`compositionstart`–`compositionend`）不发起查询。

## 5. 数据模型

### 5.1 条目（Item）

```rust
pub enum ItemKind { Shortcut, Uwp, Executable, File }

pub struct Item {
    pub id: String,              // 稳定 ID，见 §5.4
    pub kind: ItemKind,
    pub source_id: String,       // "start-menu-user" | "uwp" | ... | "manual:<uuid>"
    pub target: String,          // 启动目标：exe 路径 / 文件路径 / .lnk 路径 / AUMID
    pub location: String,        // 展示位置：快捷方式路径或文件路径
    pub args: Option<String>,    // 快捷方式参数
    pub working_dir: Option<String>,
    pub icon_key: String,        // 图标缓存键
    pub names: ItemNames,        // 自动推导的名称
    pub enabled_default: bool,   // 扫描阶段判断的默认启用（过滤卸载程序等）
    pub file_size: Option<u64>,  // 手动源文件条目，用于变化检测
    pub modified: Option<i64>,   // 文件 mtime（秒）
}

pub struct ItemNames {
    pub original: String,        // 系统显示名 / 文件名（去扩展名）
    pub zh: Option<String>,
    pub en: Option<String>,
    pub aliases: Vec<String>,
}
```

### 5.2 用户覆盖（Overrides）

```json
{
  "items": {
    "<item-id>": {
      "zh": "微信",
      "en": "WeChat",
      "aliases": ["weixin"],
      "enabled": true,
      "source_disabled": false
    }
  },
  "enabled_sources": { "<source-id>": true }
}
```

- 只保存用户**实际修改过**的字段；未修改的字段跟随扫描结果。
- 校验规则：合并后的 `zh` 与 `en` 至少一个非空，否则拒绝保存并返回错误。
- 若条目从扫描结果中消失（卸载/删除文件），其覆盖记录保留但标记为孤立；重新出现时恢复生效。

### 5.3 手动源

```json
{
  "id": "manual:6f1c…",
  "kind": "file",            // "file" | "folder"
  "path": "D:\\Music\\青花瓷.mp3",
  "label": "青花瓷.mp3",      // 展示用
  "enabled": true,
  "recursive": true,          // 仅 folder
  "include_ext": [],          // 空 = 全部可打开类型
  "exclude_ext": []
}
```

### 5.4 稳定 ID

`id = "itm_" + hex(sha256(规范化键)[..16])`，规范化键：

- 快捷方式：`lnk:` + 规范化 `.lnk` 完整路径（小写、统一分隔符、去除尾随分隔符）
- UWP：`uwp:` + AUMID
- 手动文件/文件夹条目：`file:` + 规范化完整路径

同一路径在不同来源重复出现时以先出现者为准（优先级：开始菜单用户 > 开始菜单系统 > 桌面 > UWP > 手动源），并在去重时合并。

### 5.5 设置（Settings）

```json
{
  "version": 1,
  "hotkey": "Alt+Space",
  "language": "system",
  "skin": "win11",
  "color_mode": "system",
  "font_id": null,
  "autostart": false,
  "clear_query_on_show": true,
  "max_results": 50,
  "sources": {
    "start_menu_user": true,
    "start_menu_system": true,
    "uwp": true,
    "desktop": false
  },
  "manual_sources": []
}
```

- `language`: `system | zh-CN | en-US`；`skin`: `win11 | win10 | macos`；`color_mode`: `system | light | dark`。
- 设置文件带 `version`，为未来迁移预留。

### 5.6 使用统计（Usage）

```json
{
  "items": {
    "<item-id>": { "count": 12, "last_used": 1797000000, "score": 7.42 }
  }
}
```

`count` 为累计启动次数，`last_used` 为 Unix 秒，`score` 为最近一次更新的衰减分（见 §8）。

## 6. 拼音引擎（`riffle-core::pinyin`）

对每个名称生成若干**读音变体**（`PronunciationVariant`），每个变体包含：

- `full`: 全拼串（无空格，小写）——如 `chongqing`
- `initials`: 首字母串——如 `cq`

### 6.1 处理流程

1. **分段**：将名称切成汉字段与非汉字段（英文/数字/符号）。
2. **词组优先**：对汉字段用**最长匹配**查内置词组词典，词典命中的片段采用词典注音；未命中的单字采用 `pinyin` crate 的默认读音及其全部异读（heteronym）。
3. **多读音变体**：以"词典优先的默认读音"为主变体；对含多个候选读音的位置生成替代变体，去重并限制数量（默认每名称最多 8 个变体，优先保留词组读音与高频异读），避免组合爆炸。
4. **拼接**：
   - 全拼：非汉字段原样保留（小写）+ 各汉字音节直接拼接。`QQ音乐` → `qqyinyue`。
   - 首字母：英文/数字连续段整体保留 + 各汉字首字母。`QQ音乐` → `qqyy`。
5. **索引**：将每个条目的所有名称（推导出的中文名、英文名、别名、原始名）分别处理，合并去重后存入 `SearchIndex` 的条目侧结构。

### 6.2 词组词典

- 格式：`词语<TAB>无声调小写拼音（空格分隔，ü 写作 v）`，通过 `include_str!` 编入二进制，首次使用时惰性解析为 `HashMap`，按最长匹配（上限 10 字）查找。
- 来源：`mozillazg/phrase-pinyin-data` v0.20.1 的 `pinyin.txt`（MIT，47,152 条），由 `scripts/import-phrases.mjs` 转换生成 `crates/core/data/phrases.txt`，许可证见 `crates/core/data/LICENSE-phrase-pinyin-data.txt`。同一词语多条读音时取第一条作为首选读音，其余读音由多音字变体补全。
- 如需人工校正或补充常用词，直接在词典生成流程或运行期覆盖表中追加，并附测试用例。

### 6.3 规范化

`normalize_query` / `normalize_name`：转小写（Unicode case folding 的常见子集），全角字母数字转半角，合并连续空白，去除首尾空白。中文不做繁简转换（v1.0 不支持繁体输入）。

## 7. 匹配与排序（`riffle-core::matcher`、`ranker`）

### 7.1 单名称匹配

对条目每个名称（中文名、英文名、别名、原始名）分别尝试，取最高分：

| 命中类型 | 判定 | 初始基础分（可调） |
| --- | --- | --- |
| 名称完全匹配 | 名称 == 查询 | 1000 |
| 名称前缀 | 名称以查询开头 | 850 |
| 首字母精确/前缀 | 拼音首字母或英文单词首字母 == 查询 / 以其开头 | 780 |
| 全拼前缀 | 全拼串以查询开头 | 740 |
| 名称子串 | 名称包含查询 | 620 |
| 全拼子串 | 全拼串包含查询 | 560 |
| 首字母子串 | 首字母串包含查询 | 520 |
| 英文单词首字母子串 | 单词首字母串包含查询 | 500 |
| 模糊子序列 | 查询是名称 / 全拼 / 首字母的顺序子序列（非前述精确命中） | 200–400，按匹配紧凑度（跨度、连续命中比例）给分 |

说明：

- 英文"单词"按非字母数字分隔（空格、`-`、`_`、`.` 等）切分；`Visual Studio Code` 的单词首字母为 `vsc`。
- 英文子串/首字母匹配同时覆盖英文名、别名与纯英文原始名；中文匹配覆盖中文名、别名与含中文的原始名。
- 拼音类匹配对 §6 生成的每个读音变体分别尝试。
- **命中区间**（`ranges`）随结果返回，前端据此高亮。

### 7.2 综合分

```
final_score = base_score + frecency_bonus
```

- `frecency_bonus` 范围 `[0, 300]`，见 §8。
- 精确匹配与高等级命中保持主导地位；frecency 负责把常用应用推到同等或相邻等级候选的前面。
- 同分排序：`base_score` 高者优先 → 名称更短者优先 → 不区分大小写的字典序。
- 返回数量上限为 `settings.max_results`（默认 50）。
- 所有常量集中定义在 `ranker.rs` / `matcher.rs` 顶部，M1 用基准样例调优，不硬编码散落各处。

### 7.3 性能

- 每个条目在索引构建时预计算好规范化名称、全拼、首字母、英文单词首字母，搜索时只做字符串比较与线性扫描。
- 条目规模在数千以内时单次搜索为微秒到毫秒级；模糊匹配使用带剪枝的子序列扫描，必要时（M6）为前缀类查询加首字符分桶。

## 8. Frecency（`riffle-core::frecency`）

目标：常用且近期用过的应用自动靠前；长时间不用逐渐回落。

- 每次成功启动：`count += 1`，`last_used = now`。
- 衰减分（读取时按当前时间实时计算，不依赖定时任务）：

```
age_days = (now - last_used) / 86400
decayed  = count * 0.5 ^ (age_days / HALF_LIFE_DAYS)     // HALF_LIFE_DAYS 初始建议 30
bonus    = MAX_BONUS * decayed / (decayed + K)            // MAX_BONUS = 300, K 初始建议 3
```

- 效果：启动 1 次 ≈ 75 分；3 次 ≈ 150；10 次 ≈ 231；上限 300，随时间半衰期 30 天回落。
- `score` 字段保存最近一次写入时的 `decayed`，便于调试与排序缓存。
- 排序时若某条目无统计则 bonus 为 0。

## 9. 扫描子系统（`src-tauri::scan`）

### 9.1 流程

```
触发（启动 / 手动重扫 / 添加或删除源）
  → 为本次扫描分配 generation
  → 并行扫描各启用来源（每个来源返回 Vec<Item>）
  → 过滤（存在性校验、无效快捷方式、默认过滤规则）
  → 去重（按 §5.4 优先级）并生成稳定 ID
  → 合并 overrides 生成生效条目
  → 构建 SearchIndex（含 §6 拼音索引）
  → 原子替换 AppState.index，写 items.cache.json
  → 事件通知前端 items://updated
```

### 9.2 各来源实现要点

| 来源 | 实现 |
| --- | --- |
| 开始菜单 / 桌面 | 遍历目录递归收集 `.lnk`（含 `.url`、`.appref-ms`，按可解析情况处理）；`IShellLinkW` 读取目标路径、参数、工作目录、图标位置、描述；目标不存在且无可用 AUMID 的失效快捷方式丢弃。名称取快捷方式文件名（去 `.lnk`）。默认过滤明显的卸载程序（名称含 `uninstall` / `卸载`）与帮助文档类项，规则集中可调。 |
| UWP | 以 `FOLDERID_AppsFolder` 获取 `IShellFolder` 并枚举；显示名经 `IShellItem2::GetDisplayName` 取得（本地化名称），解析名中 `!` 之前部分为 AUMID；过滤系统设置页等非应用项。图标使用 Shell 取回的图标（见 §10）。 |
| 手动文件 / 文件夹 | 见 §9.3。 |

快捷方式解析、UWP 枚举均使用 `windows` crate 的 COM 接口，在扫描线程中 `CoInitializeEx(MTA)`；结束时释放。

### 9.3 手动源扫描（`files.rs`、`associations.rs`）

- **单文件**：验证存在且"可打开"（见下）后直接生成条目 `ItemKind::File`（`.exe` 为 Executable）；不触发数量守卫。
- **文件夹**：
  - 预扫描 `preview_folder(path, recursive)`：按与正式扫描相同的过滤规则**只计数**，计到第 256 个即返回 `{ count: 256, overflow: true }`；否则返回精确数量。
  - 前端在 `overflow == true`（即 > 255）时弹确认框，用户确认后带 `force: true` 调 `add_source_folder`。
  - 正式扫描：遍历目录（默认递归），跳过隐藏/系统文件；对每个文件调用"可打开"判定。
- **可打开判定**：
  1. 扩展名属于始终可启动集合（`.exe .lnk .url .bat .cmd .appref-ms .msc .ps1`）→ 是；
  2. 否则调用 `AssocQueryStringW(ASSOCSTR_EXECUTABLE)`（必要时带 `ASSOCF_INIT_DEFAULTTOSTAR`）查询是否存在关联程序 → 有则为可打开。
  - 结果按扩展名缓存于本次扫描的 `HashMap<String, bool>`，避免重复系统调用。
- **名称**：文件名去扩展名作为 `original`；包含汉字→同时填 `zh`；纯 ASCII→可作为 `en`；中英混合→`zh` 保留完整名，英文部分仍参与英文匹配。用户可改。
- **include_ext / exclude_ext**：在可打开判定之前应用；`.mp3` 这类带点、小写化的形式比较。

### 9.4 变化检测

- 每次扫描记录每个源的快照指纹（`items.cache.json` 的 `fingerprints`）：
  - 开始菜单 / 桌面：根目录修改时间 `dir:<mtime>[,<mtime>]`
  - UWP：固定指纹 `uwp:v1`
  - 手动单文件：`file:<mtime>:<size>`
  - 手动文件夹：`tree:<哈希>` —— 对当前递归/扩展名过滤下的候选文件按（路径, mtime, size）排序后做 SHA-256。Windows 的目录 mtime 更新可能延迟，因此文件夹不能只看目录时间戳；轻量遍历元数据比完整扫描（构造条目 + 拼音索引）便宜得多，且能感知子目录变化。
- 启动或 `rescan(None, false)` 时逐个来源比对指纹：未变化的来源直接复用 `items.cache.json` 中的条目，不重扫；仅指纹变化的来源被重新扫描并替换缓存，随后重建有效条目与索引（缓存按 `source_id` 分组，支持单源增量更新）。
- 手动触发 `rescan` 命令时忽略指纹强制重扫（全部或单个来源）。
- 运行中通过文件监听（`notify`，M6）对开启的目录源做防抖重扫（建议 2s 防抖）。

## 10. 图标子系统（`src-tauri::icons`）

- **提取**：
  - 快捷方式 / exe / UWP：优先 `IShellItemImageFactory::GetImage`（较大尺寸，如 64×64，保持清晰）或 `SHGetFileInfoW(SHGFI_SYSICONINDEX)` + 系统图像列表；取图标句柄。
  - 普通文件（mp3/mp4/pdf…）：`SHGetFileInfoW` + `SHGFI_USEFILEATTRIBUTES | SHGFI_SYSICONINDEX` 获取**文件类型图标**（不需要真实文件存在，速度快）。
- **转换与缓存**：HICON → RGBA → PNG，写入 `icons/<icon_key>.png`；`icon_key` 由"图标来源路径 + mtime/索引"哈希得到；同一图标被多个条目共享时只存一份。
- **懒加载**：前端只为当前可见行请求图标（`get_icon(item_id)`），后端命中缓存则直接返回，否则即时提取并写缓存。扫描阶段不批量提取图标。
- **失效**：条目目标/快捷方式 mtime 变化产生新 `icon_key`，旧缓存由清理任务（M6）回收。

## 11. 启动子系统（`src-tauri::launch`）

| 类型 | 启动方式 |
| --- | --- |
| Shortcut（`.lnk`/`.url`） | `ShellExecuteExW("open", 快捷方式路径)`，`SEE_MASK_NOASYNC` 以便获取结果 |
| File（含带关联的任意文件） | `ShellExecuteExW("open", 文件路径)` |
| Executable（`.exe`） | `ShellExecuteExW("open", 路径, 参数, 工作目录)` |
| UWP | `IApplicationActivationManager::ActivateApplication(aumid, args, AO_NONE)` |

- 成功（ShellExecuteEx 返回且进程句柄有效，或 UWP HRESULT 成功）→ 更新 usage 并异步落盘，返回 `Ok`；失败返回错误信息（含 Win32 错误码），前端以轻提示展示，不记录使用。
- `open_containing_folder(item_id)`：`explorer.exe /select,"<路径>"`；UWP 条目不支持时返回明确错误。
- 所有启动调用放到阻塞线程池，避免阻塞 IPC 线程。

## 12. 窗口、热键、托盘与系统集成

### 12.1 浮窗（`window.rs`）

- 启动时创建隐藏的 `launcher` 窗口并加载前端（预热）。`show_launcher` 流程：
  1. 读取鼠标所在显示器（`MonitorFromPoint`），将窗口居中于该显示器水平方向、垂直方向距顶部约 18% 屏幕高度处；
  2. 视当前 `skin`/系统版本应用 Mica、亚克力或经典模糊效果（`window-vibrancy`），失败则跳过保持 CSS 背景；
  3. `show()` + `set_focus()`，发出 `launcher://shown` 事件，前端清空输入并聚焦搜索框；
  4. 可选淡入/缩放动画由 CSS 完成。
- 失焦（`WindowEvent::Focused(false)`）→ 隐藏。`Esc` → 隐藏。`Enter` 启动后隐藏。
- 点击任务栏/切换应用等不激活浮窗；隐藏时不在任务栏显示。

### 12.2 热键（`hotkey.rs`）

- 启动时按 `settings.hotkey` 注册 `tauri-plugin-global-shortcut`；触发时调用 `show_launcher`。
- 设置中修改热键：先尝试注册新热键，成功后注销旧热键并持久化；失败返回原因，保持原热键。
- 热键字符串采用插件格式（如 `Alt+Space`、`Ctrl+Space`、`Alt+Shift+F`）。`Alt+Space` 会全局占用系统窗口菜单热键，这是预期行为。

### 12.3 托盘（`tray.rs`）

- 托盘图标使用应用图标；菜单项：显示 Riffle / 设置 / 退出，文案根据当前界面语言在启动与语言切换时重建。
- 左键单击托盘图标 → 显示浮窗。

### 12.4 自启与单实例

- 自启：`tauri-plugin-autostart`（当前用户，注册表 Run 项），跟随设置开关。
- 单实例：`tauri-plugin-single-instance`，二次启动回调聚焦并显示浮窗或设置窗口。

## 13. 前端架构

### 13.1 入口与窗口

- `src/main.tsx` 根据 `getCurrentWindow().label` 渲染 `<LauncherWindow/>` 或 `<SettingsWindow/>`（窗口 label 写入手动创建的 Tauri 窗口）。
- 全局状态：轻量 Context/Hooks（设置、语言、主题）；不引入 Redux 类库。

### 13.2 浮窗组件（`windows/launcher/`）

- `SearchInput`：受控输入框，处理 IME 组字、自动聚焦、`↑/↓/Enter/Esc/Ctrl+Enter` 键盘事件。
- `ResultList`：竖向列表，行 = 图标 + 主名称 + 次要信息（英文名/位置），命中区间高亮，选中行滚动可见，鼠标悬停/点击同步选中。
- 状态：`query` → `invoke("search")` → `results`；`selectedIndex`；`launching` 防重入。
- 空查询时后端返回 frecency 排序的常用条目（最多 `max_results`）作为初始列表，保证"回车即用"。

### 13.3 设置页（`windows/settings/`）

- 四个标签页组件：`GeneralTab`、`SourcesTab`、`ItemsTab`、`AboutTab`。
- `ItemsTab`：一次拉取全部条目（`ItemView` 额外携带 `extension`：快捷方式为 `lnk`/`url` 等实际扩展名，可执行程序为 `exe`，文件为自身扩展名，UWP 为空），前端完成文本/类型/来源/扩展名组合筛选与虚拟滚动渲染（固定行高 + 可视窗口计算）。工具栏含搜索框、类型下拉（始终列出快捷方式/UWP/可执行程序/文件及数量）、来源下拉（开始菜单用户/系统、桌面、UWP、各手动来源及数量）、扩展名下拉（动态列出 LNK/URL/HTML/MP3 等及数量，可滚动）与计数（如 `3 / 184 条`）；下方操作条支持对当前筛选结果「全部启用 / 全部禁用」（调用 `set_items_enabled` 批量写入覆盖并只重建一次索引），行内开关仍可单独开关。列：启用开关、图标、名称、位置、来源、类型；编辑弹窗校验"中英文名至少一个非空"并显示拼音与首字母。
- `SourcesTab`：内置来源开关；手动源卡片（路径、类型、条目数、启用、递归/扩展名设置、重扫、删除）；"添加单个文件"/"添加文件夹"按钮（Tauri dialog 选择路径）；文件夹 >255 提示对话框（取消 / 仍然添加）。
- 扫描进度事件驱动进度条与条目数更新。

### 13.4 皮肤（`src/theme.ts` + `src/themes/skins.css` + `window.rs`）

- `App.tsx` 在读取设置与收到 `settings://changed` 时调用 `theme.ts` 的 `applyTheme(skin, color_mode)`：把 `color_mode`（`system` 时用 `matchMedia('(prefers-color-scheme: dark)')` 解析并监听系统变化）转换为 `data-color-mode="light|dark"`，设置 `<html data-skin="win11|win10|macos" data-color-mode="light|dark">`，同时调用后端 `set_window_theme(skin, dark)`。
- `skins.css` 在 `:root[data-skin][data-color-mode]` 下定义统一的 `--riffle-*` 变量，浮窗（`launcher.css`）与设置中心（`settings.css`）只消费变量：
  - 窗口：`--riffle-window-bg / window-border / shadow-window / radius-window`
  - 文字与强调：`--riffle-text / text-dim / accent / highlight / row-selected-*`
  - 行与列表：`--riffle-row-hover-bg / row-selected-bg / row-selected-shadow / radius-row / row-min-h / search-height / list-pad / icon-size`
  - 设置中心：`--riffle-app-bg / sidebar-bg / card-bg / input-bg / button-bg / primary-bg / notice-* / modal-*`
- 三套皮肤差异：
  - `win11`：Fluent 风格，8px 窗口圆角、4px 行圆角、选中行左侧强调条，强调色深色 `#60cdff` / 浅色 `#005fb8`
  - `win10`：Flow Launcher 经典亚克力观感，6px 圆角、更紧凑的间距，强调色 `#5ab0ff` / `#0067c0`
  - `macos`：18px 大圆角、50px 行高与更宽松的搜索栏、蓝色胶囊选中态（深色 `#0a84ff` / 浅色 `#007aff`，白字）、更大的图标与留白；通过 `[data-skin="macos"]` 覆盖 `order` 将结果图标放到右侧并隐藏回车提示符
- 动效：浮窗每次唤起播放 `riffle-launcher-in`（淡入 + 轻微缩放/位移，`.launcher.is-entering`），设置页标签切换播放 `riffle-tab-in`，弹窗播放 `riffle-modal-in`，选中行/按钮/主题色都有 110–160ms 过渡；`prefers-reduced-motion` 下关闭。
- 后端窗口效果（`window.rs::apply_theme`）：
  - 浮窗：`win11` 在 Windows 11（注册表 `CurrentBuildNumber >= 22000`）上使用 Mica，失败回退系统模糊；Windows 11 上 `win10` / `macos` 使用各自色调的亚克力（深浅色不同 tint）；Windows 10 上全部使用经典模糊 `ACCENT_ENABLE_BLURBEHIND`（`window-vibrancy::apply_blur`），色调由 CSS 半透明背景负责；系统效果失败时静默回退 CSS 半透明背景
  - **Windows 10 不用亚克力**：`ACCENT_ENABLE_ACRYLICBLURBEHIND` 与透明窗口 + `SetWindowRgn` 圆角组合会产生 DWM 残影——浮窗背后一直显示一帧带原生标题栏（应用图标 + “Riffle”）或旧布局内容的“幽灵窗口”。改用 `ACCENT_ENABLE_BLURBEHIND` 后有同样的系统级背景模糊且无残影。`tauri.conf.json` 中 `launcher` 窗口设置 `"shadow": false`，避免 tao 的无边框阴影在 Win10 上为窗口保留非客户区阴影边距（从而额外扩大窗口矩形）。
  - **彻底消除原生标题栏残影**：`tauri.conf.json` 中 `launcher` 窗口设置 `"noRedirectionBitmap": true`（`WS_EX_NOREDIRECTIONBITMAP`，并让 tao 跳过创建时的 `DwmEnableBlurBehindWindow` 空区域透明 hack）。关闭重定向位图后窗口没有 GDI 表面，也就不会残留窗口创建时被画进去的原生标题栏快照（表现为左上角出现裁掉一半的“FL/Riffle”或灰色小方块，且 `SetWindowLong`/改标题都无法消除，因为它只是被透明 WebView 透出来的旧位图）；WebView2 走 DirectComposition 不受影响，半透明与系统模糊仍正常。
  - 浮窗显示/隐藏绕过 tao（`window.rs::raw_show` / `raw_hide`，直接 `ShowWindow`）：tao 的 `show()` 会按内部缓存把带 `WS_CAPTION` 的完整样式重写回窗口；改为创建后与每次显示前用 `strip_native_frame_hwnd` 把 `WS_CAPTION / WS_THICKFRAME / WS_SYSMENU / WS_MINIMIZEBOX / WS_MAXIMIZEBOX` 清掉并改成纯 `WS_POPUP`，再直接 `ShowWindow(SW_SHOW)`，样式从创建到隐藏始终不含标题栏。浮窗的显示、隐藏、失焦隐藏（`hide_launcher_window`）均不依赖 tao 的可见性标志；键盘焦点由 `force_foreground` 保证，输入法输入正常。
  - 用 `SetWindowRgn(CreateRoundRectRgn)` 将浮窗区域裁成与 CSS 圆角一致的圆角（12 / 8 / 22px × DPI），使系统模糊背景也呈现真正圆角
  - 设置窗口：通过 `DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE)` 切换深色/浅色标题栏，并以 `set_title` 随语言切换标题（`Riffle 设置` / `Riffle Settings`）；Windows 10 运行中切换深浅色时标题栏不重绘，故仅在深浅色真正变化且设置窗口可见时隐藏/显示一次强制刷新（`theme.ts` 只在主题实际变化时调用 `set_window_theme`）。设置窗口是预创建复用的，`lib.rs::on_window_event` 拦截其 `CloseRequested`（`prevent_close` + `hide`），用户点 X 只隐藏不销毁，之后仍可再次打开设置；真正退出由 `quit_app` / 托盘「退出」调用 `app.exit(0)` 完成。

### 13.4.1 视觉 v2（参考 Flow Launcher 实际主题重做）

- 参考来源：Flow Launcher `Win11Light.xaml` / `Win10System.xaml` / `Dark.xaml` / `Light.xaml` / `MainWindow.xaml` / `ResultListBox.xaml` 中的实际颜色、尺寸与布局数值（窗口半透明底色 `#D6202020` / `#CEFAFAFA`、行高 58、图标 32、带 accent 竖条的选中行等）。
- 浮窗（默认 700×480，可在「窗口」页自由调整）：大号搜索栏（64px，23px 字号），Flow 皮肤搜索图标在右、macOS 在左；行布局为「强调竖条 + 图标 34–36px + 主名称 + 副标题 + 回车提示」；移除底部提示栏，改为空状态插画与浮动胶囊错误提示；副标题优先显示中英文对照名，应用类没有第二名称时显示类型标签、文件显示末尾两级路径，避免长路径刷屏。
- 三套皮肤差异（同时体现在浮窗与设置中心）：
  - `Flow · Windows 11`：Fluent 深色 `#202020` / 浅色 `#f3f3f3`，8px 圆角，强调色 `#60cdff` / `#005fb8`，选中行左侧 3px 强调竖条，主按钮深色为青底深字
  - `Flow · Windows 10`：经典 Flow 观感，5px 圆角、更紧凑；侧栏选中项为**实心蓝块**（`#0078d4`），强调色 `#4cc2ff` / `#0078d4`，选中行灰底无竖条，Segment 选中项为实心蓝
  - `macOS`：内置 `@fontsource-variable/inter` 的 Inter Variable 字体（中文回退雅黑）；20px 大圆角、蓝色胶囊选中态（`#0a84ff` / `#007aff` 白字带投影）、图标右置；设置中心为 System Settings 风格：灰色圆角侧栏项、大圆角卡片、蓝色开关
- 设置中心（1040×680）：侧栏带线性 SVG 图标 + 选中指示条；设置行统一为「图标磁贴 + 标题/说明 + 右侧控件」；自研 Fluent 风格控件（`src/components/ui.tsx`）：`ToggleSwitch`、自定义 `Select`（弹层可键盘操作）、`Segmented`、`SkinPreview` 皮肤缩略预览卡；皮肤与深浅色点击后**立即保存并实时预览**，其余项保存生效。
- 图标集：`src/components/ui.tsx` 内置 29 个 24 视口线性 SVG 图标，无外部图标库依赖；macOS 皮肤的 Inter 字体随应用打包。

### 13.4.2 「窗口」设置页与动态布局

- `riffle_core::WindowSettings`（位于 `Settings.window`，缺省字段由 serde default 补齐）保存：宽度、高度模式（auto/fixed）、最大行数、固定高度、界面缩放、行密度、图标大小、显示器、水平对齐与偏移、垂直百分比与偏移、背景不透明度（`Option<u8>`，null = 跟随皮肤默认）、模糊开关、输入时变实、唤起动画速度、显示 Alt+N 提示、显示副标题；`settings.rs::sanitize_window` 负责范围收敛与非法枚举回退。
- 后端（`window.rs`）：`EnumDisplayMonitors` 枚举显示器；`show_launcher` 先按 `monitor`（cursor/primary/设备 ID）取工作区，再按 `align_x + offset_x`、`y_percent + offset_y` 计算物理坐标并夹紧到工作区内，同时若设置窗口可见则先隐藏它（解决浮窗四周露出设置窗口的问题）；`update_settings` 后调用 `apply_launcher_layout` 应用宽度/固定高度；前端通过 `resize_launcher` 实时调整自适应高度；`on_window_event(Resized)` 重新用 `SetWindowRgn` 裁剪圆角区域；`set_window_theme(skin, dark, blur)` 中 `blur=false` 时清空系统模糊效果。
- 前端（`windowPrefs.ts` / `LauncherWindow.tsx`）：按皮肤与深浅色计算指标（行高 = max(密度基准 × 缩放, 图标 + 16)，标题/副标题/输入字号按缩放，header 高度随输入字号增长；空状态固定占用 224px）；自适应高度 = header + 上下内边距 + min(结果数, max_rows) × 行高；通过浮窗根元素的内联 CSS 变量（`--riffle-header-height`、`--riffle-row-height`、`--riffle-row-icon-size`、`--riffle-row-title-size`、`--riffle-row-sub-size`、`--riffle-input-size`、`--riffle-window-alpha`、`--riffle-anim-duration`）即时生效。透明度基于 `--riffle-window-rgb` + `--riffle-window-alpha`（默认取皮肤的 `--riffle-window-alpha-base`）；`solid_on_focus` 在输入非空时添加 `.is-typing` 将背景不透明度提到 100%；`show_hints` / `show_subtitle` 控制行尾 Alt+N 与副标题渲染；`animation` 控制是否加 `.is-entering` 与动画时长。
- 「窗口」页（`WindowTab.tsx`）：滑块 140ms 防抖保存、其余控件立即保存；显示器下拉来自 `list_monitors`；包含「恢复默认」与「预览浮窗」（保存后调用 `show_launcher`，设置窗口自动隐藏，按 Ctrl+I 返回）。
- 拖拽定位与每显示器记忆：浮窗搜索栏带拖动手柄（Win 皮肤在最左、macOS 在最右），`mousedown` 调用 `start_launcher_drag`，后端进入系统原生移动循环；拖动结束后将窗口夹紧到所在显示器工作区，并换算为相对该显示器工作区的逻辑坐标写入 `settings.window.saved_positions[设备ID]`；`position_launcher` 在 `remember_position == true` 且当前显示器有保存位置时优先使用保存位置（物理坐标 = 工作区原点 + 逻辑坐标 × DPI 缩放），否则回退到对齐/百分比/偏移计算。`WindowTab` 中任何对齐、偏移、显示器变更都会清空 `saved_positions` 以保证滑块即时生效；界面提供「已记住 N 块显示器」提示与「清除已保存位置」按钮。
- 配置预设：`commands/settings.rs` 的 `apply_settings` 统一承担更新设置的副作用（热键切换与失败回滚、自启、托盘语言、窗口标题、浮窗布局、事件广播），`update_settings` 与 `import_settings_preset` 共用；`export_settings_preset` 写出完整 `Settings` JSON。常规页「配置预设」卡片通过 dialog 插件的保存/打开对话框选择文件，导入后设置变化经 `settings://changed` 即时反映到所有界面与浮窗。
- 托盘隐藏：`Settings.hide_tray_icon`（默认 false）。启动时若为 true 则跳过 `tray::setup`；运行中变化由 `tray::apply_visibility` 处理——隐藏时 `remove_tray_by_id("main")` 移除图标，重新显示时按当前设置重建托盘与菜单。关闭托盘后可通过浮窗右键菜单「打开设置 / 退出 Riffle」或 `Ctrl+I` 操作。
- 右键菜单：`main.tsx` 注册全局 `contextmenu` 监听并 `preventDefault`，彻底禁用 WebView2 原生菜单（"检查 / 书写方向 / 表情符号"等，开发与发布构建均不出现）；浮窗 `LauncherWindow` 在根元素 `onContextMenu` 中按鼠标位置弹出应用自绘的 `.ctx-menu`（样式复用 `--riffle-popover-*` 变量与线性图标），包含「打开设置 Ctrl+I」「隐藏浮窗 Esc」「退出 Riffle」，支持 Esc / 点击外部关闭，菜单打开时阻止行点击误触发启动；设置窗口内输入框的 Ctrl+C / Ctrl+V / Ctrl+A 保持可用。

### 13.5 字体（`src-tauri::fonts` + 前端）

- 导入：用户选 `.ttf/.otf/.ttc` → 校验可解析（`ttf-parser`）→ 复制到数据目录 `fonts/<id>.<ext>` → 读取族名用于展示 → 写设置。
- 前端加载：`App.tsx` 在读取 / 更新设置后调用 `fonts.ts` 的 `applyCustomFont(font_id)`，通过 `get_font_data` 取得 `data:font/...;base64,...` URL，写入 `<style id="riffle-custom-font">` 的 `@font-face`（族名 `Riffle Custom Font`），并设置 `--font-ui` CSS 变量；回退栈为 `"Riffle Custom Font", "Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI", sans-serif`（中文字形缺失时自动回退到系统中文字体，不出现方块）。浮窗与设置窗口的样式均使用 `font-family: var(--font-ui, ...)`。
- 移除字体时若正被使用，状态层清除 `font_id` 并广播 `settings://changed`，前端立即回退到内置默认字体。

### 13.6 国际化（`src/i18n/`）

- `zh-CN.ts`、`en-US.ts` 为纯对象字典，`t(key, params?)` 取值；`language=system` 时根据 `navigator.language` 选择（`zh*` → zh-CN，否则 en-US）。
- Rust 侧仅托盘与系统对话框需要少量文案，使用 `sys-locale` + 内置 zh/en 映射。
- 禁止在组件中硬编码可见文案。

## 14. IPC 接口（Tauri commands 与事件）

| 命令 | 入参 → 返回 | 说明 |
| --- | --- | --- |
| `get_settings` | `() → Settings` | 读取全部设置 |
| `update_settings` | `settings: Settings → Settings` | 校验、持久化并应用设置（传入完整设置对象，手动源请使用来源命令管理） |
| `search` | `{ query, seq } → { seq, results }` | 核心搜索 |
| `launch_item` | `id → LaunchResult` | 启动并记录使用 |
| `open_containing_folder` | `id → ()` | 打开所在位置 |
| `hide_launcher` | `() → ()` | 隐藏浮窗 |
| `show_launcher` | `() → ()` | 显示并聚焦浮窗（同时自动隐藏设置窗口；供「预览浮窗」使用） |
| `open_settings` | `() → ()` | 显示并聚焦设置窗口（同时隐藏置顶浮窗） |
| `set_window_theme` | `{ skin, dark, blur } → ()` | 前端解析出实际深浅色后更新浮窗 Mica/亚克力/关闭模糊、圆角区域与设置窗口标题栏 |
| `resize_launcher` | `{ width, height } → ()` | 按「窗口」设置调整浮窗逻辑尺寸（自适应高度 / 固定高度） |
| `list_monitors` | `() → MonitorInfo[]` | 列出显示器（设备 ID、分辨率、工作区、是否主显示器） |
| `start_launcher_drag` | `() → ()` | 以 `WM_NCLBUTTONDOWN` + `HTCAPTION` 进入原生拖动循环移动浮窗；结束后夹紧工作区并把相对位置记到当前显示器（`saved_positions[设备ID]`） |
| `quit_app` | `() → ()` | 退出应用（浮窗右键菜单"退出 Riffle"，托盘隐藏时也可用） |
| `export_settings_preset` | `{ path } → ()` | 将当前全部 `Settings` 写入 JSON 预设文件 |
| `import_settings_preset` | `{ path } → Settings` | 读取并反序列化 JSON 预设，经与 `update_settings` 相同的副作用链路校验/应用（热键、自启、语言、窗口布局、事件广播） |
| `list_sources` | `() → SourceInfo[]` | 内置 + 手动源状态、条目数 |
| `preview_folder` | `{ path, recursive } → { count, overflow }` | 255 守卫预扫描 |
| `add_source_file` | `{ path } → SourceInfo` | 添加单文件源 |
| `add_source_folder` | `{ path, recursive, force } → SourceInfo` | 添加文件夹源（未 force 且 overflow 时返回需确认错误） |
| `update_source` | `{ id, patch } → SourceInfo` | 递归/扩展名/启用修改 |
| `remove_source` | `{ id } → ()` | 删除手动源 |
| `rescan` | `{ source_id? } → ()` | 全部或单源重扫（异步，进度走事件） |
| `list_items` | `{ filter?, offset, limit } → { total, items }` | 应用列表分页/过滤 |
| `get_item_detail` | `id → ItemDetail` | 名称、别名、拼音、首字母、路径等 |
| `update_item_names` | `{ id, zh, en, aliases } → ()` | 改名，校验至少一个非空 |
| `set_item_enabled` | `{ id, enabled } → ()` | 启用/禁用 |
| `set_items_enabled` | `{ ids, enabled } → changed` | 批量启用/禁用（应用列表按筛选结果一键开关，覆盖文件只写一次） |
| `get_icon` | `id → { data_url } | null` | 懒加载图标 |
| `list_fonts` | `() → FontInfo[]` | 内置 + 已导入字体 |
| `import_font` | `{ path } → FontInfo` | 导入字体 |
| `remove_font` | `{ id } → ()` | 删除导入字体 |
| `get_app_info` | `() → { version, data_dir, log_dir }` | 关于页 |
| `open_data_dir` / `open_log_dir` | `() → ()` | 用资源管理器打开数据 / 日志目录 |
| `get_font_data` | `id → String` | 读取已导入字体的 `data:font/...;base64,...` URL |

**事件**：`launcher://shown`、`items://updated`、`sources://progress`、`settings://changed`、`theme://changed`。

**错误约定**：命令返回 `Result<T, String>`，错误码前缀如 `ERR_NAME_EMPTY: 中文名和英文名至少填写一个`，前端按前缀翻译展示。

## 15. 持久化与文件布局

数据目录：Tauri `app_data_dir()`（`%APPDATA%\com.riffle.launcher\`）。项目早期工作名为 RFL（`com.rfl.launcher`），升级后首次启动时 `storage::migrate_legacy_data_dir` 会在新目录尚无 `settings.json` 时把旧目录内容整体复制过来，保留设置、缓存与字体。

```
%APPDATA%\com.riffle.launcher\
├── settings.json        设置（手动源定义也在此）
├── items.cache.json     扫描缓存（Item 列表 + 源指纹 + 生成时间）
├── overrides.json       用户改名 / 别名 / 启用状态
├── usage.json           frecency 统计
├── fonts.json           已导入字体元数据（ID、族名、存放文件名、格式、大小）
├── icons\               图标 PNG 缓存
└── fonts\               用户导入的字体文件（按内容哈希命名，如 font_e6fd0d7e9155.ttf）
```

- **原子写入**：写同目录临时文件 → `fsync` → `ReplaceFileW`/`rename` 覆盖；启动读取失败时备份损坏文件为 `.bak` 并回退默认值。
- **防抖落盘**：`usage.json` 的写入合并 1–2 秒防抖，并监听退出事件强制落盘。
- 不使用数据库（数据量小，JSON 可读、易调试、零依赖）。

## 16. 性能与优化策略

| 场景 | 策略 |
| --- | --- |
| 唤起速度 | 窗口启动即创建并预热；显示仅 `show + focus`；定位与亚克力效果预缓存；目标 < 50ms |
| 搜索延迟 | 预计算索引 + 线性扫描；前端不做去抖等待（输入即查）；IME 组字期间跳过；目标 < 16ms |
| 列表渲染 | 结果最多 50 行，设置页应用列表虚拟滚动；图标按需加载带内存缓存 |
| 扫描 | 指纹未变直接读缓存；并行扫描来源；文件夹预扫描 256 即停；异步流式更新 |
| 内存 | 不引入重型依赖；图标缓存 LRU 限制（M6）；二进制体积通过 release profile（LTO、strip）优化 |
| 启动 | 启动阶段先加载缓存索引让热键立即可用，再后台增量扫描 |

## 17. 安全与权限

- 能力（`capabilities/`）最小化：仅授予窗口基础权限、dialog（选文件/文件夹）、global-shortcut、autostart；不使用 shell 插件执行任意命令，所有启动动作由 Rust 端校验后通过 Win32 API 完成。
- CSP：仅允许本地资源与 `data:`/asset 协议图片与字体，禁止远程脚本与网络请求。
- 不采集、不上传任何数据；无网络访问。
- 手动源路径、字体文件均来自用户本机选择。

## 18. 测试策略

| 层 | 方式 |
| --- | --- |
| `riffle-core` | 单元测试：规范化、拼音（含多音字样例表）、各类匹配与得分、排序稳定性、frecency 衰减；可用 `insta` 或纯断言做快照 |
| 扫描 | 针对临时目录的集成测试（可打开判定、递归、过滤、255 预扫描）；Windows COM 部分手动/实机验证 |
| 启动 | 手动测试清单（快捷方式、UWP、exe、mp3、pdf、失效路径） |
| 前端 | `tsc --noEmit` 类型检查 + 关键逻辑（查询调度、i18n）单测；界面走查 |
| 人工验收 | 每个里程碑按 [roadmap.md](roadmap.md) 的验收标准走查；Win10 与 Win11 实机检查皮肤与亚克力效果 |

## 19. 构建与发布

- 开发：`npm run tauri dev`；前端检查：`npm run build`（`tsc --noEmit && vite build`）；核心测试：`cargo test -p riffle-core`。
- 发布：`npm run tauri build` 生成 NSIS 安装包与便携可执行文件；release profile 开启 `lto = true`、`codegen-units = 1`、`strip = true`、`opt-level = "s"`（实测后定）。
- 版本号：`package.json`、`src-tauri/tauri.conf.json`、`Cargo.toml` 保持同步（M6 可加脚本校验）。

## 20. 关键风险与对策

| 风险 | 影响 | 对策 |
| --- | --- | --- |
| `Alt+Space` 被 PowerToys Run 等占用 | 热键注册失败 | 注册失败明确提示并可切换；文档说明 |
| Win10 亚克力与透明圆角窗口组合出现残影/拖影 | 视觉瑕疵 | Win10 改用 `ACCENT_ENABLE_BLURBEHIND` 经典模糊并关闭窗口阴影边距；失败/异常时回退 CSS 半透明背景；可配置关闭窗口模糊 |
| 多音字词典覆盖不足 | 个别应用首字母打不开 | 开源短语词典 + 人工校正 + 允许手动别名兜底；所有异读都建索引 |
| UWP 枚举/启动 COM 细节复杂 | 开发耗时 | 用 `windows` crate 接口直接实现并实机验证；失败项不影响其他来源 |
| 超大文件夹导致卡顿 | 体验下降 | 255 守卫提示 + 异步扫描 + 虚拟滚动 + 图标懒加载 + 缓存 |
| WebView2 缺失（极旧 Win10） | 无法启动 | 安装程序检测并引导安装 WebView2 Runtime |
| IME 组字事件与快捷键冲突 | 误触发搜索/启动 | 监听 `compositionstart/end`，组字期间忽略 Enter 与搜索 |
| macOS 皮肤在 Windows 上效果打折 | 观感不符预期 | 先出可调版本；Windows 两套为基准，macOS 做纯视觉变量覆盖 |

## 21. 架构决策记录（摘要）

| 编号 | 决策 | 理由 |
| --- | --- | --- |
| ADR-001 | UI 采用 Tauri 2（WebView2）而非 egui | 三套皮肤、自定义字体、复杂设置页与列表的视觉打磨成本更低；内存仍低于 WPF 版 Flow |
| ADR-002 | 前端 React + TS + 原生 CSS 变量 | 组件化 + 零重型 UI 库，皮肤完全可控 |
| ADR-003 | 核心逻辑独立 `riffle-core` | 平台无关、可单测、便于调参与未来复用 |
| ADR-004 | 扫描缓存与用户覆盖分离 | 重扫不丢用户改名/启用状态 |
| ADR-005 | 手动源单文件优先，文件夹 255 守卫可强制添加 | 符合"文件才是首要目的"；滥用可被警示但不禁止 |
| ADR-006 | 存储用 JSON 文件而非数据库 | 数据量小、可读、无原生依赖 |
| ADR-007 | 多音字采用开源短语词典 + 全异读建索引 | 兼顾准确率与召回率 |
| ADR-008 | 皮肤只做 CSS 变量与少量开关，macOS 风格让步 | 避免多套 UI 结构分叉导致维护成本爆炸 |
| ADR-009 | 字体设置只做全局界面字体 | 满足需求且界面简单 |
