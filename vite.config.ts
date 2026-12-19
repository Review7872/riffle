import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 约定前端开发服务器固定在 1420 端口（与 src-tauri/tauri.conf.json 的 devUrl 对应）。
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
