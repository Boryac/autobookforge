# 中文排版首批字体核对（开源优先）

最初一轮只查官方版本、许可证和本机字库状态；后续确切取得记录见本文末。项目的 [35 个家族候选](FONT-ACQUISITION-PLAN.md) 不是已备字库。初次重新运行 [项目字体清点](AUDIT-CONFIGURED-FONTS.md)：**13 个配置项、7 个配置家族、0 个项目字体文件、0 个实测项目家族**，`ttf/` 未在该工作副本中出现。配置 SHA-256 `366164f98e8f9555d081a388a0d0926683af40e8a664a4b96cbf3eefe4ce2231`，字形覆盖和许可状态均未通过项目入库核对。不按字重、地区文件或同源重命名堆数。

## 四款首批候选，一款特殊用途待审

| 官方候选与已核实发布标签（UTC 日期） | 排版优先角色 | 入库与嵌入边界 |
| --- | --- | --- |
| 思源宋体 CN [2.003R](https://github.com/adobe-fonts/source-han-serif/releases/tag/2.003R)（2024-07-30）、[同标签许可](https://github.com/adobe-fonts/source-han-serif/blob/2.003R/LICENSE.txt) | **古籍、文艺正文首选**。用常规字重做长文，先验竖排中文标点、繁体字形、异体字及民国/现代标点。台湾字形需要另核对应地区版。 | OFL 1.1。优先固定一个大陆 CN 静态 OTF，而不是整套、整族或可变字体包；上游发行说明有旧版 Windows CFF2 兼容提醒，不以桌面预览作读器结论。 |
| 思源黑体 CN [2.005R](https://github.com/adobe-fonts/source-han-sans/releases/tag/2.005R)（2025-06-18）、[同标签许可](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/LICENSE.txt) | **技术书、说明书、大字阅读与图注**。优先 Regular；检查数字、表头、标点和低分辨率小字号。代码保留等宽回退，不拿比例中黑代替。 | OFL 1.1。首轮只需一个正文轴或静态字重；检查直排括号及拉丁/中文对齐，不以同源 Noto 变体扩充套数。 |
| 霞鹜文楷 [v1.530](https://github.com/lxgw/LxgwWenKai/releases/tag/v1.530)（2026-10-17 UTC）、[同标签许可](https://github.com/lxgw/LxgwWenKai/blob/v1.530/OFL.txt) | **书信、诗笺、散文短章**。笔画有人味，适合点题和少量楷体正文；不在所有长文或表格用。 | OFL 1.1。项目仍指向 v1.522；新标签另立确认文件，不把 v1.530、Mono、Screen 或 Lite 冒充 v1.522 原文件。 |
| 悠哉字体 Yozai [v0.868](https://github.com/lxgw/yozai-font/releases/tag/v0.868)（2025-09-12）、[同标签许可](https://github.com/lxgw/yozai-font/blob/v0.868/OFL.txt) | **童书对白、绘本短标与章题试用**。先看低龄常用字和小字号可辨性；长正文用宋/黑体回退。 | OFL 1.1。只有这一发布记录的维护证据；不保证生僻字、变体字、注音或印刷笔形。 |
| 霞鹜新致宋 [v1.071](https://github.com/lxgw/LxgwNeoZhiSong/releases/tag/v1.071)（2026-11-10 UTC）、[上游许可说明](https://github.com/lxgw/LxgwNeoZhiSong/blob/main/LICENSE_CHS.md) | 可作**古籍扉页、长文宋体备选**，没有通过本批分发审查。 | IPA Font License 1.0，不用 OFL 的同一模板批准。上游明确区分仅显示该文档字符的嵌入与可在文档外重用的字体；结合 [作者嵌入须知](https://github.com/lxgw/lxgw/blob/main/documents/xizhi_embedding_instructions.md)，等实际版本和交付方式核对后再决定。 |

## 本机可预览与实际 EPUB 分发不同

Windows 系统的 `C:\Windows\Fonts` 中核对了两个确切文件：`NotoSansSC-VF.ttf`（17,773,244 B；内部版本 2.04，标记 `non-release`）、`NotoSerifSC-VF.ttf`（25,129,160 B；内部版本 2.02，标记 `non-release`）。两文件名字表均写 OFL 1.1，OS/2 `fsType=0`。这只能证明**机器上有文件、文件自身这样标注**；尚未将这些二进制与官方发行摘要或成套版权档案绑定，不作为交付字体。[Google Fonts 的 Noto Sans SC](https://github.com/google/fonts/blob/main/ofl/notosanssc/OFL.txt) 与 [Noto Serif SC](https://github.com/google/fonts/blob/main/ofl/notoserifsc/OFL.txt) 上游许可可查，但该文件的实际来源仍未核实。雅黑、宋体、黑体、楷体等系统文件在场也不等于获再分发许可，未列入开放字库。

[EPUB 3.3 核心媒体类型表](https://www.w3.org/TR/epub-33/#sec-core-media-types)列有 `font/ttf`、`font/otf`、`font/woff` 和 `font/woff2`，但格式合规不能证明读器支持某款字体的所有字形或排版特性。

[SIL OFL FAQ §1.11–1.16](https://openfontlicense.org/ofl-faq/) 区分引用、文档嵌入与可取出的压缩包内字体分发；确切做法取决于交付，不因用了 `@font-face` 就自动免带许可。项目采用较保守的交付规则：随 EPUB 保留准确版权、字体许可与版本对应的来源，审查可取出的子集或转码是否为改版及保留字体名限制；许可不改变书稿本身许可，`fsType`、EPUB 检查或技术包装也不代替来源证据。首轮无需收集 35 款：先以**宋体与黑体各一款静态常规字体**完成本地入库证据，用真实古籍、技术和童书章样核对标点、缺字、换行、大小与字号可调；失败则保留不嵌字出版路径，文楷和悠哉按实际模板按需选择。

## 后续实际取得：两款静态 CN Regular

已从上面两个 Adobe 发布标签的官方仓库，分别直接取得 `SubsetOTF/CN` 的单一原始 OTF 与同标签的 OFL 原文；未使用全集、不经第三方镜像，不替换系统字库。只保存到单独的**源资产目录** `D:\AutoBookForge-SourceAssets\source-han-cn-regular`，不是验证输出、程序字体目录或仓库。上限 32 MiB，实际 20,066,842 B（含两份许可与回执）；**35 个采购候选／2 个已取得并逐字节核验的正式源字体／0 个已入库到项目、安装或嵌入 EPUB 的字体**。

| 源资产相对文件 | 字节与发布版本 | SHA-256 |
| --- | --- | --- |
| `SourceHanSerifCN-Regular.otf` | 11,626,108 B，2.003R | `3754ea669c530e2473354f8f6d9f79680a44d7e26ec7d00eeabee4a7e0753c5d` |
| `source-han-serif-2.003R-OFL.txt` | 4,463 B | `9ff5bb567e1b92c801fc1069e5fbf992ff8efccacb9db94e5959a5b3ba9bb903` |
| `SourceHanSansCN-Regular.otf` | 8,429,224 B，2.005R | `e2bc8a2e7f37474b774fff8db758681ece40bb6947a90d571bce9dd60671a8e4` |
| `source-han-sans-2.005R-OFL.txt` | 4,463 B | `fcac737e761ec63dbfbdce11030a1780161920d80315edba9c8beff1c2bac5a2` |

下载前核对响应字节上限，落盘后逐项重读校验。两文件均由 FreeType 识别为指定 CN Regular 静态 CFF 字体，内部版本分别 2.003、2.005，OS/2 `fsType` 均为 0；内部字段是技术证据，不是许可或实际字形覆盖的证明，依据仍是同标签独立 OFL 文件与确切来源。回执 `font-source-intake.json` SHA-256 为 `f582e377616f19fffb37254b90165889e1308ed79403738e708ff75a92d231b4`。尚未采用这两份字体制作正式书稿、发布或验收任何阅读器。

## Book-specific EPUB notice election

The optional registry configuration `notice_evidence` (or the explicit
`FontRegistry.plan(notice_evidence=...)` argument) maps selected font roles to
`font_id`, `source_sha256`, `notice_path` (local absolute UTF-8 file), and
`notice_sha256`. The role must actually be selected at the current embedding
level. The argument replaces the configuration mapping for that run; omitting
both preserves existing behavior. The provider URL and rights are still checked
outside the registry. SHA-256 binds the supplied bytes; it does not authenticate
publisher provenance. Use independently acquired evidence, such as the paired
official files above, rather than a self-authored label.

The opt-in route bounds reads to 16 MiB per source and 64 KiB per notice,
rejects missing/swapped/malformed evidence, and subsets from a private snapshot
of the verified source. The normal output limits are unchanged. For successful
roles the EPUB includes the exact notice as
`fonts/OFL-<notice-sha256>.txt` once per unique notice and records source and
output member digests in `fonts/FONT-LICENSES.txt`. The registry still reports
`author_evidence_required`: it does not certify copyright, name retention under
the OFL, publication readiness, or PDF/reader behavior.

An isolated real EPUB smoke using already-installed FontTools 4.58.5 checked
each of the two approved Source Han source assets independently. The same
synthetic excerpt used 27 distinct characters; both embedded CFF subsets had
every required code point. Serif yielded a 98,524-byte font and 121,430-byte
EPUB; Sans yielded a 71,492-byte font and 94,389-byte EPUB. Each package's CSS
resolved to the exact font with `format("opentype")`, the OPF declared
`font/otf`, and its `text/plain` notice matched the official file byte for byte.
The source files and notices remained unchanged. All generated material was
temporary or in memory; no fonts were installed and no proof files retained.

### Real whole-book coverage

Using the exact [Project Gutenberg source and body span verified in the corpus
baseline](CHINESE-TXT-REAL-CORPUS-BASELINE.md), two independent native EPUBs were
generated in memory from all 100 chapters of the original `西遊記`. The
784,523-code-point source slice contains 4,572 distinct code points,
4,568 after removing whitespace and Unicode control/format categories. The
exported source chapter/title inventory has that same set of 4,568. Both
original Unicode cmaps and both reopened subset cmaps cover all 4,568; no
previously covered code point was lost. Each subset cmap has 4,710 total
entries after the registry's ordinary extra-character collection.

| Candidate | Embedded OTF | EPUB bytes | Subset SHA-256 |
|---|---:|---:|---|
| Serif CN Regular 2.003R | 2,017,972 B | 4,496,259 B | `da4a4d4dbb917765a7ebb27be39a42c7b65bea0687cc0fdc97566f274c8a9fe7` |
| Sans CN Regular 2.005R | 1,402,704 B | 3,880,982 B | `1977059f42130680a6a516a81a87e5a84c1f196348275c82f0dad6abcff7cfd3` |

Both OPFs contained the real `font/otf` font and an exact-source `text/plain`
OFL notice, with CSS resolving to the archived font bytes. Registry subset
wall times were 8.225 s and 5.536 s respectively on the test computer, with
no persistent cache. Maximum temporary disk upper bounds (snapshot plus one
subset, disposed before book serialization) were 13,644,080 B and 9,831,928 B
and the EPUBs were retained only in memory while being inspected. This validates
this exact corpus's cmap coverage, not shaping, EPUB reader rendering, arbitrary
Chinese coverage, independent EPUBCheck, print compatibility, or publication
rights. No source asset was modified and no book, font subset or proof retained.

## Third exact source candidate: WenKai Lite Regular for PDF evaluation

Full LXGW WenKai Regular v1.530 exceeded the separate 24 MiB candidate limit.
The official [v1.530 Lite release](https://github.com/lxgw/LxgwWenKai-Lite/releases/expanded_assets/v1.530)
provides one static Regular TTF separately. The original release download
followed exactly one approved HTTPS redirect to GitHub's release assets host,
with the expected length and release-published SHA-256. The accompanying
[OFL text](https://raw.githubusercontent.com/lxgw/LxgwWenKai-Lite/v1.530/OFL.txt)
came directly from the same tag and includes reserved names and the
upstream rebuild/web-font clarification; no broader naming permission is assumed.

The isolated source-assets intake subdirectory is
`lxgw-wenkai-lite-regular` (separate from both validation output and the existing
two-face Source Han intake), with exactly these reverified files:

| File | Bytes | SHA-256 |
|---|---:|---|
| `LXGWWenKaiLite-Regular.ttf` | 13,949,472 | `f799a538a3355877e597a0ae04050e897932c9ae7689eb9227c2953c5dd549ea` |
| `lxgw-wenkai-lite-v1.530-OFL.txt` | 5,176 | `0333a85fe077b6849f8e417acc44e8bd879442ceb681e271acf93e2d57fd4e2e` |
| `font-source-intake.json` | 1,039 | `4b4a35aa9fe6a46ac599db51bb2160efbc05c35ead8fe1344cc718510753fd76` |

Total 13,955,687 B, within the separately authorized 16 MiB. Internal font
metadata identifies LXGW WenKai Lite Regular 1.530, static TrueType glyf, 26,115
glyph records and fsType 0. This makes three acquired offline source faces in
these two intakes, not 35 loaded fonts. None was installed or bundled.

Existing PyMuPDF 2.2 embedded this exact TTF from memory, laid out a short
synthetic Chinese passage and footer (31 distinct non-space code points),
reopened the 76,959-byte PDF, recovered exact lines and rasterized the page.
The reopened PDF contains one Type0 TTF subset, 222,615 B, SHA-256
`17b93b0b6e0e68e58867545a322c13ac496fb768bbe4c2d73ebe60b255b9130b`.
The maxp count is not used as subset coverage; it retains CIDs. **Production
proof remained on hold in this trial:** the existing 12 MiB
`prepare_epub_print_proof` input cap refused the source before PyMuPDF ran.
That is distinct from the earlier CFF OTF backend failure. No size cap was
raised, no PDF was retained, and neither the smoke nor the intake constitutes
physical-print, naming, or publication approval.
