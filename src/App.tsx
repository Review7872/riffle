import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Settings } from "./types";
import { setLanguage, type Language } from "./i18n";
import { applyCustomFont } from "./fonts";
import { applyTheme } from "./theme";
import LauncherWindow from "./windows/launcher/LauncherWindow";
import SettingsWindow from "./windows/settings/SettingsWindow";

/** 按 Tauri 窗口 label 分发界面：浮窗或设置窗口（在浏览器中调试时默认浮窗）。 */
function currentWindowLabel(): string {
  try {
    return getCurrentWindow().label;
  } catch {
    return "launcher";
  }
}

function resolveLanguage(language: Settings["language"]): Language {
  if (language === "zh-CN" || language === "en-US") return language;
  const system = (typeof navigator !== "undefined" ? navigator.language : "en-US").toLowerCase();
  return system.startsWith("zh") ? "zh-CN" : "en-US";
}

/** 把设置中的语言、字体与皮肤偏好应用到当前窗口。 */
function applySideEffects(settings: Settings): void {
  setLanguage(resolveLanguage(settings.language));
  applyTheme(settings.skin, settings.color_mode, settings.window?.blur ?? true);
  void applyCustomFont(settings.font_id);
}

function App() {
  const [settings, setSettings] = useState<Settings | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    invoke<Settings>("get_settings")
      .then((loaded) => {
        if (disposed) return;
        applySideEffects(loaded);
        setSettings(loaded);
      })
      .catch((error) => console.error("[app] 读取设置失败", error));

    listen<Settings>("settings://changed", (event) => {
      if (disposed) return;
      applySideEffects(event.payload);
      setSettings(event.payload);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const label = currentWindowLabel();
  if (label === "settings") {
    return <SettingsWindow settings={settings} />;
  }
  return <LauncherWindow settings={settings} />;
}

export default App;
