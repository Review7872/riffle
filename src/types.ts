// 与 riffle-core / src-tauri 序列化结构对应的前端类型。

export type MatchType =
  | "empty"
  | "exact"
  | "prefix"
  | "initials"
  | "pinyin_full_prefix"
  | "substring"
  | "pinyin_full_substring"
  | "initials_substring"
  | "word_initials_substring"
  | "fuzzy";

/** 命中字段：Rust 侧枚举 NameField 的外部标签序列化（别名是 {"alias": 下标}）。 */
export type NameField = "zh" | "en" | "original" | { alias: number };

export interface ItemNames {
  original: string;
  zh: string | null;
  en: string | null;
  aliases: string[];
}

export type ItemKind = "shortcut" | "uwp" | "executable" | "file";

export interface Item {
  id: string;
  kind: ItemKind;
  source_id: string;
  target: string;
  location: string;
  args: string | null;
  working_dir: string | null;
  icon_key: string;
  names: ItemNames;
  enabled_default: boolean;
  file_size: number | null;
  modified: number | null;
}

export interface MatchRange {
  start: number;
  end: number;
}

export interface SearchHit {
  item: Item;
  base_score: number;
  frecency_bonus: number;
  score: number;
  match_type: MatchType;
  matched_field: NameField;
  ranges: MatchRange[];
}

export interface SearchResponse {
  seq: number;
  results: SearchHit[];
}

/** 取命中名称字段对应的显示文本（与 Rust 的 Item::name_text 保持一致）。 */
export function nameText(item: Item, field: NameField): string {
  if (typeof field === "object" && field !== null && "alias" in field) {
    return item.names.aliases[field.alias] ?? item.names.original;
  }
  if (field === "zh") {
    const zh = item.names.zh?.trim();
    return zh ? zh : item.names.original;
  }
  if (field === "en") {
    const en = item.names.en?.trim();
    return en ? en : item.names.original;
  }
  return item.names.original;
}

/** 行内副标题：显示另一种语言的名称；没有时返回 null，由调用方决定兜底文案。 */
export function secondaryText(item: Item, field: NameField): string | null {
  const primary = nameText(item, field);
  if (field !== "zh") {
    const zh = item.names.zh?.trim();
    if (zh && zh !== primary) return zh;
  }
  if (field !== "en") {
    const en = item.names.en?.trim();
    if (en && en !== primary) return en;
  }
  return null;
}

// ---------------------------------------------------------------------------
// 设置、来源、应用列表、字体等（与 src-tauri/state.rs、fonts.rs 对应）
// ---------------------------------------------------------------------------

export type Language = "system" | "zh-CN" | "en-US";
export type Skin = "win11" | "win10" | "macos";
export type ColorMode = "system" | "light" | "dark";

export interface BuiltinSources {
  start_menu_user: boolean;
  start_menu_system: boolean;
  uwp: boolean;
  desktop: boolean;
}

export type ManualSourceKind = "file" | "folder";

export interface ManualSource {
  id: string;
  kind: ManualSourceKind;
  path: string;
  label: string;
  enabled: boolean;
  recursive: boolean;
  include_ext: string[];
  exclude_ext: string[];
}

export interface WindowSettings {
  /** 浮窗宽度（逻辑像素，480–1200） */
  width: number;
  /** 高度模式：auto（按结果自适应）或 fixed */
  height_mode: "auto" | "fixed";
  /** 自适应模式最大可见行数（3–12） */
  max_rows: number;
  /** 固定模式高度（逻辑像素，320–900） */
  fixed_height: number;
  /** 界面缩放百分比（90–130） */
  font_scale: number;
  /** 行密度 */
  row_density: "compact" | "standard" | "cozy";
  /** 图标尺寸（24–48） */
  icon_size: number;
  /** 显示器：cursor / primary / 设备 ID */
  monitor: string;
  /** 水平对齐 */
  align_x: "center" | "left" | "right";
  offset_x: number;
  /** 垂直位置：工作区高度百分比（0–100） */
  y_percent: number;
  offset_y: number;
  /** 背景不透明度百分比（40–100）；null 表示跟随皮肤默认 */
  opacity: number | null;
  /** 系统窗口模糊（亚克力 / Mica） */
  blur: boolean;
  /** 输入时背景变实 */
  solid_on_focus: boolean;
  animation: "off" | "fast" | "normal";
  show_hints: boolean;
  show_subtitle: boolean;
  /** 是否按显示器分别记住拖动后的位置 */
  remember_position: boolean;
  /** 每块显示器上保存的位置（键为显示器设备 ID，相对工作区左上角的逻辑像素） */
  saved_positions: Record<string, { x: number; y: number }>;
}

export interface Settings {
  version: number;
  hotkey: string;
  language: Language;
  skin: Skin;
  color_mode: ColorMode;
  font_id: string | null;
  autostart: boolean;
  clear_query_on_show: boolean;
  max_results: number;
  sources: BuiltinSources;
  manual_sources: ManualSource[];
  window: WindowSettings;
  /** 是否隐藏右下角任务栏通知区的托盘图标 */
  hide_tray_icon: boolean;
}

export interface MonitorInfo {
  id: string;
  width: number;
  height: number;
  work_width: number;
  work_height: number;
  x: number;
  y: number;
  primary: boolean;
}

export interface SourceInfo {
  id: string;
  builtin: boolean;
  source_type:
    | "start_menu_user"
    | "start_menu_system"
    | "desktop"
    | "uwp"
    | "file"
    | "folder";
  label: string;
  path: string | null;
  enabled: boolean;
  recursive: boolean | null;
  include_ext: string[];
  exclude_ext: string[];
  item_count: number;
}

export interface PreviewResult {
  count: number;
  overflow: boolean;
}

export interface RescanReport {
  scanned_sources: string[];
  total_items: number;
}

export interface SourcePatch {
  enabled?: boolean;
  recursive?: boolean;
  include_ext?: string[];
  exclude_ext?: string[];
  label?: string;
}

/** list_items 返回的行：Item 字段扁平展开 + enabled + extension。 */
export interface ItemView extends Item {
  enabled: boolean;
  /** 小写、不带点的扩展名（html / mp3 / exe / lnk…）；UWP 应用为空字符串。 */
  extension: string;
}

export interface ItemList {
  total: number;
  items: ItemView[];
}

/** get_item_detail / update_item_names / set_item_enabled 的返回值。 */
export interface ItemDetail extends ItemView {
  pinyin_full: string | null;
  pinyin_initials: string | null;
}

export interface AppInfo {
  version: string;
  data_dir: string;
  log_dir: string;
}

export interface FontInfo {
  id: string;
  family: string;
  display_name: string;
  stored_file: string;
  format: string;
  size: number;
}
