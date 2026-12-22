# 截取一章 EPUB 的浏览器样张

在有 Chromium 或 Chrome 的电脑上，指定 EPUB 和阅读顺序里的第几项，从 1 编号（若目录在第一项，第一章可能是第 2 项）：

```powershell
python tools/prove_epub_chapter_browser.py baseline.epub 2 baseline-chapter-proof
python tools/prove_epub_chapter_browser.py candidate.epub 2 candidate-chapter-proof
```

默认使用 Windows Chrome 的标准安装位置；可通过 `--chrome` 显式指定已安装的 Chromium 程序。两个输出目录都必须是新的本地目录。每个目录含四张样张和一个 `report.json`，分别是 320/778 像素，启用/关闭样式。报告绑定 EPUB 的 SHA-256；列出真实视口、滚动宽度及横向溢出。对非空文本结点最多抽检前 200 个：有正面积的版面矩形且未因若干显式 CSS 状态隐藏，才计入「有可见矩形」。这不能证明没有遮挡、文字能辨认或对比度足够。

本工具只将明确选择的本地 XHTML 送入静态沙盒：去掉导航地址、事件和外部资源，只允许普通 HTML、直接包内样式及已校验类型的 PNG/JPEG；作者脚本永远不执行，只有外层自带计数脚本。使用全新的临时浏览器配置、禁止资源外联的页面策略及失败代理。不访问在线 EPUB，不修改原 EPUB。不复制可点击导航链接；拒绝外部资源、字体加载、公式或 SVG 等未支持资源；不输出假验收。

留意：浏览器样张 **只供人工视觉比对**。截图显示视口开头，不是整章。既不是 EPUBCheck，也不复现特定实体阅读器、印刷、字体和动态效果。加密、超限及超出静态范围的文件会拒绝处理。符合截图和测量要求不等于审美合格，也不等于可以发布。


## 本地章首水印与资料表

资料表原生的 `<wbr>` 和表头 `scope`（行或列表头关联）都按安全子集保留，关闭样式也一样。章首水印只允许一个 `background-image: url(相对路径)` 声明引用包内唯一登记的 PNG/JPEG。工具用原文件的字节内嵌，不请求外链；支持 CSS 文件相对路径，也支持章内安全的直接样式。外部路径、CSS 导入、转义的 URL 语法和复杂图片组合会拒绝，不默默忽略。内嵌素材总量最多 2 MiB，单个文件最多 1 MiB。

报告 `embedded_css_images` 列出内嵌水印素材的媒体类型和 SHA-256；`computed_data_backgrounds` 是前 200 个正文元素及伪元素中出现的计算背景数，仅证明静态样张里匹配了背景样式，并不说明透明度、印刷或审美是否合格。关闭 CSS 的样张不会装入水印 CSS。

### Bounded local proof storage

Use the optional `--proof-root PATH` to explicitly scope validation storage before Chromium is launched. The read-only preflight counts ordinary files and directories up to 100,000 entries without following links/reparse points. It holds when observed retained logical bytes plus a 128 MiB estimate would exceed 2 GiB, free space after the estimate would be below 8 GiB, or the scan is incomplete. These are default admission thresholds, not OS reservations, actual allocation measurement, a RAM check, or a runtime output cap. No cleanup runs, and the user must separately authorize removal of old retained proofs. Existing invocations without this flag remain unchanged.

Run `python tools/validation_storage_budget.py PATH` alone to report the current snapshot without creating any proof.
