# Exact local layout preview board

The board reads explicitly selected and SHA-256-pinned local EPUBs. It verifies the current registered CSS is literally present in each archive, extracts a single specified spine document with the existing static proof sanitizer, and produces one self-contained HTML file. It loads a single inert preview at a time. Select 320 or 778 pixels, style on or off, and one of the explicitly declared styles. No external requests or live browser automation, no font embedding in this preview mode, and no manuscript changes.

Use an ordinary dedicated local validation root and a manifest inside that root:

```json
{"schema":"autobookforge.layout-preview-board.v1","entries":[
  {"style":"marginal","file":"proof/marginal.epub","sha256":"<exact lowercase SHA-256>","spine_ordinal":2},
  {"style":"largeprint","file":"proof/largeprint.epub","sha256":"<exact lowercase SHA-256>","spine_ordinal":2}
]}
```

`python tools/prepare_layout_preview_board.py VALIDATION_ROOT MANIFEST OUTPUT_HTML`

The manifest needs 2–16 different style IDs; each file is relative to the explicit root and exists, and each exact current CSS must be present. The output is fresh and at most 8 MiB. The board includes the selected chapter text and included image bytes, so use only manuscript material authorized for the intended local review audience. This is NOT a browser screenshot, EPUBCheck, device emulation, accessibility or print certification, or human approval. The receipt sets both verified visual and publication status false.

## Local synthetic ten-style example

On 2026-12-22, the actual local proof folder `D:/AutoBookForge-Dot-Validation/layout-portfolio-review-vb8co5_4` contains an exact input manifest, three additional synthetic EPUB archive samples (atlas, conversation, registry), and `review.html` (1,157,350 bytes, SHA-256 `bb6805816ac8aa320cef695931386eb58f87661e4073be80c4cd887f4ae21d08`). It binds ten registered candidate styles and their actual current CSS; seven prior proof EPUBs remain in their individual folders. The board has not been manually viewed in a browser during this run because RAM is limited. Do not count ten candidates as publishing-qualified templates.

## 更新：十四种精确候选校样

本地 `D:/AutoBookForge-Dot-Validation/layout-portfolio-expanded-rd2qi5os/review.html` 绑定 14 款当前注册几何候选和确切样书，1,253,527 字节；SHA-256 `074513b6ee4fad8b0e4ed6e096c718c7d0e39dec50421`。旧校样仍保留。新增排演、轻文、笺注、特写，译读改为新增长译文与逻辑对齐回退样书；其中笺注的 46em 断点已另行实际浏览器复核，见对应候选文档。整个十四款板仍只是静态预览，未逐款完成浏览器或出版验收。

## 补充五种当前样式

另一个本地静态校样 D:/AutoBookForge-Dot-Validation/layout-portfolio-supplement-y2m3p9jk/review.html，95,326 字节，SHA-256 ee3b45646f4c378a24b8c89159e9b2c300f8cd724a3cfb9aa7dfd496d5a392b3，使用确切的书札、选集卷首、竖笺竖排、词目书末表和习读自测五种样书实际 spine。与前面十四种并列复看，不一次加载全部 19 个页面。习读仅保留原生 details/summary 展开状态，不执行原稿脚本，也不能保密答案。两个板不是视觉验收或出版批准。

## 31 款原生候选静态校样

本机 D:/AutoBookForge-Dot-Validation/layout-evidence-36-styles-vzuq6cou 中，review-1.html 包含 16 款（812952 字节，SHA-256 201b5a7e25cb5893f075d4f2a82097a40c15d413d6a7f75df934490b0ab34f64），review-2.html 包含 15 款（1065268 字节，SHA-256 ba8f12f3d8117e008c9c89870652a11afc02165ac16b95739d8842e8c7bc7cbb）。两板均从已通过当前 CSS/原文范围验证的实际 EPUB 抽取，不重新编造样章。本地 jsdom 核对 31 款×两个宽度×两个样式状态共 124 个控件状态，单个 iframe、所选文档与摘要一致。未执行图形浏览器、视觉认定、分页及纸书验收；可供接下来逐页人工审查。
