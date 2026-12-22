# 核对一个版次的封面、章首强调色和宣传图

封面文件正确，不意味着宣传图就来自同一份封面。此工具把一套确切 EPUB、外部封面 PNG、章内样式和宣传图收据放在同一份人工设计记录里核对。只是检查所声明的联系，不强制三处使用同色，不改图、不重排、也不启动模型。

```powershell
python tools/check_visual_edition_coherence.py book.epub cover.png promo/receipt.json design.json coherent-review.json
```

`design.json` 含 `schema: "autobookforge.visual-edition-witness.v1"`、自定短 `design_id`、一个确切 `chapter`（如 `chap_0000.xhtml`）、`epub_sha256`、`cover_sha256`、`main_css_sha256`、`promo_receipt_sha256`，以及这些人工确认的色点：

- `chapter_accent`：`h1.chapter-title::before` 使用的 `--abf-vermilion` 六位 RGB 十六进制色。工具核对实际章节引用的 CSS、根变量及其后备色，不代表在某设备上计算或渲染验证。
- `cover_swatches`：`paper` 和 `rule` 各含 `xy`（图像内 3 × 3 平色块左上像素）及六位 `hex`。两个色不同，坐标和值均由作者明确选定，不猜测整张封面色系。
- `promo_matte`：所有[原生宣传格式](PREPARE-COVER-PROMOS.md)左上纸衬的六位色。逐张还会核对实际拟合矩形内的原封面像素，不以收据声称或几个采样点代替整张封面核对。

内审示例选用 `folio` 暖纸封面和细金褐线、`guoxue` 章首的朱红小菱形、近似暖纸宣传面。配色连贯并不要求用红色贯穿整张封面；这类柔和、低干扰的衬底与小面积章节标记应分工。报告不会评判视觉效果是否成熟、实际灰阶或阅读器对比是否足够，也不是授权或出版认证。
