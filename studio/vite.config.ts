import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// Tauri 期望固定端口；前端在浏览器（无 Tauri 环境）时自动回退到内置 mock 服务。
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5183,
    strictPort: true,
  },
  build: {
    target: 'es2021',
    outDir: 'dist',
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
