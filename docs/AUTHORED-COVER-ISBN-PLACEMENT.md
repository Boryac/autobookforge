# Preview an ISBN barcode on a back cover

Use a publisher-assigned ISBN-13 that you have verified for this edition.
The tool does not request, validate ownership of, or write ISBN metadata.
It produces a separate local SVG proof, not a production barcode plate.

## 从 Web 准备本地校样

从工作台的「封面成品」打开「封底 ISBN 位置校样」。选同一张封底 PNG，填写已分配的 ISBN、成品尺寸、白框位置和安全内缩；
网页只核对本地文件指纹并准备命令。在项目目录手动运行预览，把返回 JSON 另存为 UTF-8 文件；不要改动回执。
核对纸面位置后，把回执选回网页。通过精确核对后再运行另存命令。本地工具重新校验 PNG 的实际白框与整份预览，
只写此前不存在的新 SVG。网页不会上传封底、验证发行权、判断扫描质量或替代印厂验收。

## Choose a blank position

Supply a local PNG sized to the back-cover trim ratio. Reserve an entirely
opaque white rectangle for the 37.29 × 25.93 mm symbol. Set a safe inset
appropriate to your design and explicitly measure the symbol position
from the top-left trim corner. The tool checks those supplied distances;
it does not solicit or verify your printer's safety requirements.

From a source checkout in PowerShell (otherwise use the installed package):

~~~powershell
$env:PYTHONPATH = 'src'
$sha = (Get-FileHash .\back.png -Algorithm SHA256).Hash.ToLowerInvariant()
python tools/prepare_cover_isbn_placement.py .\back.png --sha256 $sha --isbn <YOUR_ASSIGNED_ISBN13> --width-mm 100 --height-mm 150 --x-mm 45 --y-mm 100 --safe-mm 5
~~~

Check the returned ISBN, pixel rectangle, and clear space before supplying
the acceptance pin and a new output path:

~~~powershell
python tools/prepare_cover_isbn_placement.py .\back.png --sha256 $sha --isbn <YOUR_ASSIGNED_ISBN13> --width-mm 100 --height-mm 150 --x-mm 45 --y-mm 100 --safe-mm 5 --output .\isbn-check.svg --accept <EXACT_PREVIEW_PIN>
~~~

Preview does not create files. Export embeds the original PNG bytes
unchanged and adds only the separate EAN-13 vector overlay in the verified
blank area. No source changes, no overwriting an existing SVG, no drawing
over existing ink, no inferred edition, and no retail-price supplement.
ISBN-10, invalid check digits, and the 979-0 ISMN group are held.

## Exact digital evidence and limits

The [International ISBN Agency](https://www.isbn-international.org/content/what-isbn/10)
describes the ISBN-13 check-digit rule. [International ISMN Agency guidance](https://ismn-international.org/wp-content/uploads/2025/12/Web_ISMN_Users_Manual_2016.pdf#page=7)
identifies 979-0 as ISMN. [GS1 General Specifications](https://ref.gs1.org/standards/genspecs/)
define EAN-13 data sets, guard bars and nominal dimensions; see also
[GS1 UK dimensions](https://www.gs1uk.org/knowledge-hub/barcodes/how-big-should-a-point-of-sale-barcode-be).
The tool uses the nominal 0.33 mm module, 95 symbol modules and 11/7
minimum quiet modules. Its proof human-readable digits are drawn in a
regular monospace fallback, not a guaranteed printer or OCR-B font.
The [python-barcode upstream](https://github.com/WhyNotHugo/python-barcode)
(MIT) was reviewed as a possible dependency, but was not available locally
and was not installed or copied.

The actual standalone CLI used a disposable synthetic 800 × 1,200 RGB
back cover, 100 × 150 mm trim, position (45,100) mm, and 5 mm inset.
The accepted blank pixel box was (360,800)-(659,1008). Original PNG SHA-256:
0db83029b8b9d42ae8e1bdb6a74d2a5c6b18c5469d7fa1c0fa9b496a546198f1.
Output SVG 12,831 B, observed SHA-256:
7e0f30419ff8bcd8156e9197af3590675a986ea43cdba8ae9890d1dd711828ba.

A separate disposable SVG smoke projected the actual 113 modules using
PyMuPDF and checked every rasterized module center, including the 11/7
quiet zones. The installed OpenCV 5.1.0 detected and decoded exactly
9780110002224 as EAN_13 after resizing to 35% (the unscaled detector
abstained). The number was a test fixture, not assigned by the tool.
This is not GS1 scanner or print-quality grading, retail approval, physical
color proof, artwork licensing review, barcode quality under press
conditions, or confirmation of any ISBN assignment. No proof files retained.
