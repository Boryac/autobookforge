# 固定版式单页离线校样

本工具读取明确选择的原生固定版式 EPUB 和一个从 1 开始的 spine 序号。验证 rendition:layout=pre-paginated、本页显式 viewport、原生页面结构和本地 CSS/PNG。复用受限静态 HTML 提取器，不执行 EPUB 内容脚本，不访问外部资源。校样可以显示原始画面、图注、儿童区、亲子区与作者注音；不做重新排版或生成注音。

在已配置的独立验证目录使用新输出路径：

    python tools/prove_fixed_layout_page.py book.epub 1 D:/AutoBookForge-Dot-Validation/new-review --root D:/AutoBookForge-Dot-Validation --prepare-only

--prepare-only 写入 CSS 开启与关闭两个离线 HTML 和报告，不启动浏览器、不宣称尺寸已验收。去掉该选项会先检查验证目录预算，逐个运行本地 Chromium 的静态截图和几何观测（原生 viewport 最大 1200 × 1600）。查看报告中的文档/页面边界、图注和阅读区的尺寸/滚动以及注音；必须人工检查内容是否裁切、遮挡或过小。CSS 关闭不是固定画布认证，仅用于检查线性内容可读性。

校样有明确的 EPUB SHA-256；静态 Chromium 不是 EPUBCheck、真实阅读器、印刷、版权或出版批准。资源不足时只准备预览页。

实际小样：640 × 800，900 × 420 原创河岸图（SHA-256 cb6e941e0f81200d474296ea216b3708d3905a9eedff315942bf2d7a0cd8f59b），双区和两个明确注音，实际 EPUB SHA-256 95571b466279fa93262ef06966f38d81c4a562ca491cf0033280c1cd0ce4f6dc。原始校样后以单独进程完成两次静态 Chromium 校样。复看发现儿童正文仅 16px、相邻注音挤压、家长区区分不清。改为 20px 正文、相邻注音留间距及清晰家长浅底区；保留原坐标和两段精确文字。修订 EPUB SHA-256 6358468242d94607ac174e7afa9ca76cbc667e35bdb43193ee09da7efb15218c。CSS 开启 640×800，四区滚动尺寸均不超过自身尺寸；CSS 关闭顺序可读，两版 CSS-off 截图逐字节一致。所有 XHTML/PNG 归档成员保持一致，渲染核对保留两个作者注音。实际读器、整书视觉、印刷与出版验收仍 HOLD。
