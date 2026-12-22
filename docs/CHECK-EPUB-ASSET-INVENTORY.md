# 核对实际 EPUB 中的素材

这一步针对已经导出的 EPUB，把文件里真正打包的素材与[本地登记表](LOCAL-ASSET-REGISTRY.md)核对。请在 PowerShell 中先算出待交付 EPUB 的 SHA-256，随后填入命令：

```powershell
$epub = ".\out\book.epub"
$pin = (Get-FileHash -Algorithm SHA256 $epub).Hash.ToLowerInvariant()
python tools/check_epub_asset_inventory.py $epub .\work\registry.json --epub-sha256 $pin --use "仅用于此电子书样张"
```

报告列出 EPUB 内实际图片摘要、声明或引用类型、唯一匹配的素材编号、署名和证据摘要。登记素材的本地 PNG 和证据文件也会重新核对。图片未知、登记重复、用途不符、证据变更或发现无法确定的图像引用时为 `HOLD`；`CHECKED` 只表示这次限定范围内的核对通过。命令只输出 JSON，不解包、不下载，也不读取图片旁注或正文作为报告内容。

默认也核对封面。仅当人工另有封面审阅流程时，可加 `--cover-sha256 <确切图片摘要>`，将 OPF 唯一声明且只用于首个封面页的图单独标记为 `SEPARATE-COVER-PIN`。这不是封面来源或授权证明，也不会放行章节复用同一封面图。

检查范围为 EPUB spine XHTML 静态图像、显式链接的本地 CSS 资源（含章首底纹）及 OPF 图像声明；复杂 CSS、远程或其他无法审计的引用不会自动放行。此检查不是阅读器渲染、印刷或权利审批；确认用途和合法性仍由人工负责。


## 查看素材实际摆放和复用

`uses` 会列出可确认的本地引用：`spine_ordinal` 从 1 开始，按 EPUB 实际顺序编号（封面、扉页等也占位置）；`chapter_index` 从 0 开始，仅对工具可识别的正文顺序章节填写。位置类型是封面、开章图、正文插图或章首底纹；`count` 是同一位置、同类引用次数。不读取正文或章名作为报告字段。

只有当前章首底纹的固定 CSS 声明与该章的合法标记、实际链接样式表匹配时，才报告底纹位置。其他 CSS 引用仍核查文件，但不推断属于哪一章；这不是对实际浏览器绘制结果的认定。

同一图片字节出现在两个或更多可识别的正文顺序章节时，会给出 `reused-image-across-chapters` 提示。它不会改变通过结果：刻意统一图案可以保留，不认识的图片或失效的登记仍是 `HOLD`。
同一章同时有背景水印和独立章首图时，只有核对原生顺序「闭合水印章首标题及署名 → 独立图与图注 → 正文」和规范生成的背景规则后，才分别记录 `chapter-background` 和 `chapter-opener` 两条用途，同一 `chapter_index` 并不意味着两个资源是同一张图。遇到无法确认的结构时仍保留原始资源摘要及通用 `linked-css` / `inline` 引用，不把它猜作已确认的章首用途。用途标签不代表读端显示效果、版权或发布许可。
