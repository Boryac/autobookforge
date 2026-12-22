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
