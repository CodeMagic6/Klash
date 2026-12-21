import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 期望固定端口的前端服务
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: {
      // 避免监听 Rust 构建产物导致 EBUSY 崩溃
      ignored: ["**/src-tauri/**", "**/runtime/**", "**/profiles/**", "**/Klash.exe"],
    },
  },
  build: {
    target: "chrome105",
    outDir: "dist",
    emptyOutDir: true,
  },
});
