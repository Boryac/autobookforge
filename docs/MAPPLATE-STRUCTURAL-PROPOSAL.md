# Mapplate: authored map and ordered legend

**Status: registered native horizontal EPUB candidate.** A matched two-chapter
native pair has been checked. No publication, reader, geography, or licensing claim.

Atlasfolio puts one caption beside a figure. The illustration index links a
figure to a posterior list, and a registry table presents reference cells.
Mapplate instead sets the original map and caption beside an independently
authored, ordered legend that belongs to that exact image and exact source
position. With narrow or disabled CSS, reading order is always map, caption,
legend heading, legend entries. Legend numbering is a native HTML ordered
list, not automatically generated geography, pins, coordinates or color keys.

## Author and developer workflow

Provide an existing inline figure (not a chapter opener) and one UTF-8 JSON
selection no larger than 16 KiB:

~~~json
{
  "schema": "autobookforge.author-map-plate.v1",
  "chapter_index": 4,
  "png_sha256": "<exact 64 lowercase hex characters>",
  "alt": "Exact author map description",
  "caption": "Exact map caption and credit",
  "after_paragraph": "Read this map after the next line.",
  "legend_title": "Author's route key",
  "legend_rows": ["Old bridge and sluice.", "Unverified reach."]
}
~~~

Use the exact same figure fields and one unambiguous chapter index. The anchor,
heading and two to eight distinct rows must be consecutive physical lines in
the manuscript in that order, outside complete or ambiguous code fences. No
trimming, inferred marker, OCR, placeholder art, map labels, or network use.
Picture bytes and standard safe width remain owned by the validated native
inline figure, not by this helper.


For native export:

~~~sh
autobookforge convert manuscript.txt --format epub --style mapplate --inline-figure map-image.json --authored-map-plate map-legend.json --correct-level 0 --no-llm -o map-edition
~~~

The pipeline locates the exact raw span before cleanup, protects those literal
rows, and revalidates the selected chapter and native anchor before output.
Only the legend rows are consumed into structured XHTML; the anchor remains
ordinary prose. Horizontal EPUB only. Other authored layout overlays,
multiformat output, segment ornaments, correction and LLM are refused.
The intentional control is the same selection and source using
`--style literary`.
CLI option and loader wiring is tested statically; no CLI runtime proof is
claimed for an environment without Typer.

## Verified matched package, not publication sign-off

Both actual native archives had 11 members. The candidate was 20,291 B
and its control 20,511 B in the measured run. The exact archive PNG was
946 B, SHA-256
`09deaaecb0bfb8520c850dceb96ed218e567940ba0ee7f4a875d537c45d10d4b`;
both chapters and native TOC were byte-identical between candidate and
control. The selected chapter was 1,428 B, SHA-256
`b10c1393ddc833507c1162d8fa6d69edaed4175ced24f4d6a966ac1be23ac6ce`:
ordinary anchor, unmodified native image and caption, authored map legend
heading and three ordered rows, then ordinary prose. Second chapter was
unselected. Candidate CSS contains the map/legend grid, whereas literary
control CSS does not. No artifacts were retained.

Browser/reader layout (including CSS-off and 320px at 200% text), independent
EPUBCheck, print layout, and human publication approval remain separate gates.

## 在 Web 工作台使用

选择「地图图例」版式，上传 1 MiB 以内的 TXT，再选择图例 JSON、单图 JSON 和对应 PNG。两个 JSON 各不超过 16 KiB，PNG 不超过 2 MiB 和 400 万像素。只选横排 EPUB，关闭纠错、LLM 和分节页饰。

可先点「检查选段（不导出）」，只显示核对结果，不生成文件、不回显图注或图例全文。开始处理会重新核对这一份原稿、两个清单和图片；任何不一致都不会创建转换任务。版式也可用相同材料选「文艺」作对照。

## Follow-up Chromium geometry

The initial narrow specimen had no side gutter and inherited justified prose.
The refinement adds an inset and start-aligned prose while keeping exact
image/legend content unchanged. In the sanitized offline projection of an
actual EPUB with Chromium 158.0.8127.108, nominal 320px had 12.8px per side at
normal text and 24px at 200% text; nominal 778px had 25.6px per side at normal
text. The browser's actual content widths were 305px and 763px after scrollbar.
At 778px the map and legend remain side by side at normal text and stack at
200%, where legend height fell from 914px to 335px. The uncut PNG displayed
at 279×198px and 257×182px at nominal 320px normal/200% text, respectively;
CSS-off kept the original 216×153px fallback.

All eight candidate cases (320/778 × CSS on/off × normal/200% text) and both
normal-text CSS-on literary controls had zero horizontal overflow and 8/8
sampled text nodes produced visible rectangles. Scrolled screenshots showed
the actual inset, reflow and uncropped synthetic area; the original literary
control stayed unchanged. CSS source SHA-256:
be52c97722b6073d5f4006694e4794fccd01692d3e232b5c9e423ea2d9eb6665.
This is a browser projection and a synthetic shape, not real map artwork,
reader/device, accessibility certification, EPUBCheck or publication proof.
