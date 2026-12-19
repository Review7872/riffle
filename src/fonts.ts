import { invoke } from "@tauri-apps/api/core";

// 自定义界面字体：通过 data URL 注册 @font-face，并用 CSS 变量 --font-ui 切换。
// 字体栈末尾始终保留系统中文字体，缺少中文字形时自动回退，不会出现方块。

const CUSTOM_FAMILY = "Riffle Custom Font";
const FALLBACK_STACK = `"Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI", sans-serif`;

let appliedFontId: string | null | undefined = undefined;
let loadToken = 0;

function ensureStyleElement(): HTMLStyleElement {
  let style = document.getElementById("riffle-custom-font") as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement("style");
    style.id = "riffle-custom-font";
    document.head.appendChild(style);
  }
  return style;
}

/** 应用（或清除）自定义界面字体；重复调用相同的 fontId 会被忽略。 */
export async function applyCustomFont(fontId: string | null): Promise<void> {
  if (fontId === appliedFontId) return;
  const token = ++loadToken;
  const style = ensureStyleElement();

  if (!fontId) {
    appliedFontId = null;
    style.textContent = "";
    document.documentElement.style.removeProperty("--font-ui");
    return;
  }

  try {
    const dataUrl = await invoke<string>("get_font_data", { id: fontId });
    if (token !== loadToken) return;
    style.textContent = `@font-face { font-family: "${CUSTOM_FAMILY}"; src: url("${dataUrl}"); font-display: swap; }`;
    try {
      await document.fonts.load(`16px "${CUSTOM_FAMILY}"`, "Riffle 中文");
    } catch {
      // 字体加载事件失败不阻塞界面，CSS 回退栈仍会生效
    }
    if (token !== loadToken) return;
    document.documentElement.style.setProperty(
      "--font-ui",
      `"${CUSTOM_FAMILY}", ${FALLBACK_STACK}`,
    );
    appliedFontId = fontId;
  } catch (error) {
    console.error("[font] 加载自定义字体失败", error);
    // 读取失败（例如文件被手动删除）：回退到默认字体
    appliedFontId = null;
    style.textContent = "";
    document.documentElement.style.removeProperty("--font-ui");
  }
}
