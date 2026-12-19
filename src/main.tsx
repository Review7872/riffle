import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "@fontsource-variable/inter";
import "./styles/base.css";
import "./themes/skins.css";

const container = document.getElementById("root");
if (!container) {
  throw new Error("Root element #root not found");
}

// 禁用 WebView 默认右键菜单（"检查 / 书写方向 / 表情符号"等浏览器菜单），
// 由浮窗提供自定义菜单；设置窗口内输入框仍可使用 Ctrl+C / Ctrl+V / Ctrl+A。
window.addEventListener("contextmenu", (event) => {
  event.preventDefault();
});

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
