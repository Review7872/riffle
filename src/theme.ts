import { invoke } from "@tauri-apps/api/core";
import type { ColorMode, Skin } from "./types";

// 主题系统：把设置中的皮肤（win11 / win10 / macos）与深浅色解析为
// <html data-skin="..." data-color-mode="light|dark">，CSS 变量见 themes/skins.css。
// 同时通知后端更新浮窗的 Mica / 亚克力背景（或关闭模糊）与设置窗口的深色标题栏。

const darkQuery =
  typeof window !== "undefined" && typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;

let currentSkin: Skin = "win11";
let currentMode: ColorMode = "system";
let currentBlur = true;
let mediaBound = false;
let lastSentTheme = "";

/** 把颜色模式解析为当前是否深色；`system` 时跟随 Windows / 浏览器的配色偏好。 */
export function resolveDark(colorMode: ColorMode): boolean {
  if (colorMode === "dark") return true;
  if (colorMode === "light") return false;
  return darkQuery?.matches ?? true;
}

export function applyTheme(skin: Skin, colorMode: ColorMode, blur = true): void {
  currentSkin = skin;
  currentMode = colorMode;
  currentBlur = blur;
  const dark = resolveDark(colorMode);
  const root = document.documentElement;
  root.dataset.skin = skin;
  root.dataset.colorMode = dark ? "dark" : "light";
  root.style.colorScheme = dark ? "dark" : "light";

  if (!mediaBound && darkQuery) {
    mediaBound = true;
    darkQuery.addEventListener("change", () => {
      if (currentMode === "system") {
        applyTheme(currentSkin, currentMode, currentBlur);
      }
    });
  }

  // 仅在主题 / 模糊实际变化时通知后端，避免每次保存设置都重设窗口背景
  const key = `${skin}|${dark}|${blur ? 1 : 0}`;
  if (key !== lastSentTheme) {
    lastSentTheme = key;
    // 非 Tauri 环境（如纯浏览器调试）忽略 IPC 失败
    void invoke("set_window_theme", { skin, dark, blur }).catch(() => undefined);
  }
}
