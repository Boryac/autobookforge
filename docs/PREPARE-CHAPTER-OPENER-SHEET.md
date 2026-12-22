# 一次核对多章的章首图

这张样张不是读屏、印刷或版权审核。它把已输出 EPUB 中 **2–4 个作者明确指定的章首插图** 与本地登记逐个对照。图片不裁切，编号对应 JSON 中每章的准确标题、替代文本、实际图注、来源记录文件名及摘要；不会把证据正文复制到样张。

在 `registry.json` 旁创建 `sheet-selection.json`。根对象包括：

- `schema`：`autobookforge.chapter-opener-sheet.v1`
- `epub_sha256`：当前 EPUB 的 SHA-256。换版重做，不复用旧摘要。
- `scope`：和登记完全一致的明确用途。
- `openers`：2–4 个互不重复的对象。每个给出 `asset_id`、EPUB 内实际 `chapter`（如 `EPUB/chap_0000.xhtml`）、准确的 `chapter_title`、`member`（如 `EPUB/images/figure-001.png`），以及原始提交的 `alt` 和 `caption`（不重复加登记署名，工具按现有规则核对）。

```powershell
$env:PYTHONPATH = "src"
python tools/prepare_chapter_opener_sheet.py D:/book/out/book.epub D:/book/registry.json sheet-selection.json review
```

结果为新建 `review/contact-sheet.png` 与 `review/receipt.json`。必须先通过 EPUB 字节、章首位置、替代文本和可见图注校验，且和本地 PNG、来源证据相同，才生成样张。未验证其它章节、设备显示、真实权利或出版批准。最终以实际阅读器和人工审查为准。

## 可选：先量一量原幅在目标框里的大小

某章需要核对横图放在竖框是否太扁，或位图能否支撑宽版时，在该条目的 JSON 加 `"fit":{"slot_px":[216,360],"minimum_visible_px":[180,180]}`。分别是作者指定的容器和可见图幅下限；不是系统的统一门槛。输出 `display_fit` 和 `fit_holds`，区分「相同比例即使源更大也不够」与「比例适合但源分辨率不足」。这是**不拉伸、不放大、不裁切**的像素推演，样张仍保留原幅。HOLD 不阻止产生审核样张，但提醒人工换位置、调整容器或选择另经批准的源图，不代表自动修改图像。它不检查文字识读或任何真实设备。
