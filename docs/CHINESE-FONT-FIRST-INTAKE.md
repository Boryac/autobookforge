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
