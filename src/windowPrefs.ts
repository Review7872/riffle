import type { Skin, WindowSettings } from "./types";

// 「窗口」设置的默认值与尺寸计算（与 src-tauri/src/window.rs 保持一致）。

export const DEFAULT_WINDOW_SETTINGS: WindowSettings = {
  width: 700,
  height_mode: "auto",
  max_rows: 7,
  fixed_height: 480,
  font_scale: 100,
  row_density: "standard",
  icon_size: 36,
  monitor: "cursor",
  align_x: "center",
  offset_x: 0,
  y_percent: 18,
  offset_y: 0,
  opacity: null,
  blur: true,
  solid_on_focus: false,
  animation: "normal",
  show_hints: true,
  show_subtitle: true,
  remember_position: true,
  saved_positions: {},
};

/** 合并后端返回的窗口设置与默认值（兼容旧版 settings.json）。 */
export function mergeWindowSettings(input?: Partial<WindowSettings> | null): WindowSettings {
  return {
    ...DEFAULT_WINDOW_SETTINGS,
    ...(input ?? {}),
    saved_positions: { ...(input?.saved_positions ?? {}) },
  };
}

/** 各皮肤 × 深浅色的默认背景不透明度（百分比），对应 themes/skins.css 的 --riffle-window-alpha-base。 */
export function skinDefaultOpacity(skin: Skin, dark: boolean): number {
  switch (skin) {
    case "win10":
      return 90;
    case "macos":
      return dark ? 62 : 72;
    default:
      return dark ? 86 : 84;
  }
}

const DENSITY_BASE_ROW: Record<WindowSettings["row_density"], number> = {
  compact: 52,
  standard: 60,
  cozy: 68,
};

/** 浮窗布局空状态占用的高度（逻辑像素），与 launcher.css 的 `.launcher__empty` 匹配。 */
export const EMPTY_BODY_HEIGHT = 224;
export const LIST_PAD_TOP = 8;
export const LIST_PAD_BOTTOM = 12;

export interface LauncherMetrics {
  ws: WindowSettings;
  rowHeight: number;
  headerHeight: number;
  inputSize: number;
  searchIconSize: number;
  titleSize: number;
  subSize: number;
  iconSize: number;
  opacityPercent: number;
  animMs: number;
}

/** 根据「窗口」设置与当前皮肤/深浅色计算浮窗的尺寸与样式数值。 */
export function computeLauncherMetrics(
  windowSettings: Partial<WindowSettings> | null | undefined,
  skin: Skin,
  dark: boolean,
): LauncherMetrics {
  const ws = mergeWindowSettings(windowSettings);
  const scale = Math.min(1.3, Math.max(0.9, ws.font_scale / 100));
  const baseRow = DENSITY_BASE_ROW[ws.row_density] ?? 60;
  const iconSize = Math.min(48, Math.max(24, ws.icon_size));
  const rowHeight = Math.max(Math.round(baseRow * scale), iconSize + 16);
  const inputSize = Math.round(24 * scale);
  const headerHeight = Math.max(Math.round(66 * scale), inputSize + 42);
  const opacityPercent = ws.opacity ?? skinDefaultOpacity(skin, dark);
  const animMs = ws.animation === "off" ? 0 : ws.animation === "fast" ? 110 : 170;

  return {
    ws,
    rowHeight,
    headerHeight,
    inputSize,
    searchIconSize: Math.round(23 * scale),
    titleSize: Math.round(15.5 * scale * 10) / 10,
    subSize: Math.round(12.5 * scale * 10) / 10,
    iconSize,
    opacityPercent,
    animMs,
  };
}

/** 根据结果数量计算自适应模式下的浮窗高度（逻辑像素）。 */
export function computeAutoHeight(metrics: LauncherMetrics, resultCount: number): number {
  const { ws, headerHeight, rowHeight } = metrics;
  const visibleRows = resultCount <= 0 ? 0 : Math.min(resultCount, Math.max(3, ws.max_rows));
  const body =
    visibleRows === 0 ? EMPTY_BODY_HEIGHT : visibleRows * rowHeight + LIST_PAD_TOP + LIST_PAD_BOTTOM;
  return Math.round(headerHeight + body);
}
