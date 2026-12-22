# 本地插图批处理

直接在支持 Canvas 与 `createImageBitmap` 的桌面浏览器打开 `index.html`。选择 PNG、JPEG 或 WebP，设置共同裁剪区域、最长边和色调，处理后按需逐张下载 PNG。不会上传或覆盖原图。

- 原图宽高从浏览器解码结果读取；最长边只缩小不放大。裁剪比例以整张原图为基准。
- 透明度保留；重新编码不复制 EXIF。动画 WebP/PNG 只输出浏览器解码到的静态画面。
- 单图 20 MiB、解码后 2400 万像素，每批 12 张，输入和输出各 96 MiB 上限。解码失败只影响单张。
- 不包含 Studio 接入、ZIP 批量下载、SVG 矢量化或跨项目素材管理。

验证：`node web/illustrations/test.mjs`。也可浏览器打开 `smoke.html` 运行内存 PNG 像素自检。
