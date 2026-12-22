# 应用 Logo / Icon

`logo.png` 是项目维护者提供的正式 2048×2048 RGBA 应用图标原图（SHA-256 `6f1c030d092a1d20818dd6d0c76bf0f5d3fb6fc488379a95afbe065e7c769a36`）。它保持原始透明度和设计，不是书籍封面默认素材。

- 桌面 Studio 的 Tauri 图标清单仍指向 `studio/src-tauri/icons/`，各 PNG 缩放至 32/128/256/512px；ICO 包含 16/24/32/48/64/128/256px 七个透明帧。
- Publishing 与 Preparation 工作区使用同一 128px 图标；Vite favicon 使用 32px 图标。
- Web 及 README 使用 `assets/app-icon.png` 的 256px 透明版本；旧 `assets/logo.jpg` 和 `web/logo.jpg` 保留供既有封面流程和兼容入口。

派生文件均从原图等比例 Lanczos 缩放，不重新绘制或裁切。原始 PNG 字节不变。实际安装/Windows 图标缓存需新的桌面构建后单独验证。

本次已通过真实 React 外壳图标与点击回总览的定向测试，Web/Tauri 配置及 PNG/ICO 各尺寸、透明通道也已核验。尝试完整 Vite 临时构建时，现有 esbuild 在删除临时文件阶段遭遇 Windows Access is denied；未把失败当成已构建，更未生成或替换桌面 EXE。
