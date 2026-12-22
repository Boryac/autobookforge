# Local facing-page PDF proof

Use a local PDF, its exact SHA-256 receipt, and two explicit adjacent page numbers. This example puts page 2 on the left and page 3 on the right; the two positions can also be reversed explicitly. It does not guess imposition, page parity, or reading direction.

    python tools/render_pdf_facing_proof.py book.pdf spread.png --sha256 RECEIPT --left 2 --right 3 --dpi 90 --binding-gutter-mm 8

An existing PyMuPDF runtime is required. The PNG has solid blue trim guides, dashed red bleed guides, and a dashed green binding axis in the chosen gap between both full page rasters. That gap is a proof visualization and does not change book geometry. The JSON receipt records original PDF boxes in points, PNG guide coordinates in pixels, exact PDF/PNG SHA-256, dimensions and page order. Annotations are not rendered. The source does not change and the destination must be new.

The tool accepts only bounded local PDFs with unrotated selected pages, plain direct Media/Crop/Trim/Bleed boxes and matching MediaBox/CropBox. It renders a moderate-resolution review spread (70–110 dpi) and refuses unsupported or oversized inputs. Use trusted local PDFs; this is not an untrusted document sandbox, full print simulation, sheet imposition, binding compensation, or a press approval.

## 从本地 Web 准备和查看对页校样

在本地 Web 打开 `/web/pdf-facing-proof.html`，选实际 PDF 并填写物理左右页、装订边和
PDF 第 1 页所在纸面。页序号从文件第一页数起，不等于印在页上的编号。可选填写应为正面的已知章首。
网页只生成绑定原 PDF 摘要和设置的本地命令；请在项目目录手动执行，并把返回 JSON 保存成 UTF-8。

再把实际 PNG 和该回执选回网页。它会核对两份文件的字节、PNG 像素尺寸、回执中的裁切/出血线几何
及已填的页序假设。匹配后还要求完整的静态 PNG 能正常解码，才显示所选本地图像。网页不重新栅格化 PDF，也不能仅凭匹配的摘要和回执证明图像来源。回执不是签名或印刷认证；
屏幕样张不做拼版、书脊补偿或实体校验。

## Optional: confirm a real opening and chapter starts

Use the original manual form above if you want any adjacent-raster comparison.
To also verify logical book sides, explicitly choose the physical binding edge
and the side occupied by PDF page index 1. For example, a right-bound sequence
whose first PDF page is recto uses PDF index 3 on the left and index 2 on the
right for its first paired opening:

    python tools/render_pdf_facing_proof.py book.pdf spread.png --sha256 RECEIPT --left 3 --right 2 --dpi 72 --binding-gutter-mm 6 --binding-edge right --first-pdf-page recto --chapter-opening 3

On a left-bound sequence with first PDF page recto, use left 2 / right 3.
If a trimmed excerpt begins on a verso, declare it explicitly: left-bound
index 1/2, right-bound index 2/1. A real logical opening starts with the
earlier PDF index on verso and continues with the later index on recto.
Physical placement mirrors with the binding edge; language is not used.
[Typst's page setup guide](https://typst.app/docs/guides/page-setup/#page-margins)
describes why inner sides depend on binding and excerpt context.

Repeat --chapter-opening for up to 64 known chapter-opening **PDF sequence
indices, one-based from the first file page**, not printed folios, labels,
TOC titles, or booklet sheet numbers. Unlisted chapters are not inspected.
This checks only author-declared parity. The tool rejects a mismatched
opening, swapped physical positions, verso chapter opener, duplicate or
out-of-range index before writing. It does not determine whether a page
actually contains a chapter or rearrange/impose any PDF.

Actual CLI fixture used four distinctly colored, exact pinned PDF pages
with labels starting from Excerpt-21. The right-bound PNG visibly put
index 3 (green recto) on the physical left and index 2 (blue verso) on the
right. Source SHA-256:
01831e2b4be464e957ed430c57d0a88df73c8ce2665e8d9d67ec8c5cbb319c66.
Generated 577 × 360 PNG, 2,793 B, observed SHA-256:
7f5c358bb9771824de08b13d6797205950a505decc53066b8609ad748fc0cf4b.
Declaring index 2 as the chapter opener failed before any output. Both
binding directions and a verso-start excerpt were verified in real native
PDF raster tests. No physical binding or print certification.
