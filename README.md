# AutoBookForge

<img src="assets/app-icon.png" width="96" height="96" alt="AutoBookForge 应用图标" />

面向书稿整理、精细排版和本地交付的电子书生产工具。通过确定性的编码检测、文本清洗、分章、纠错、版式和封面生成，输出可进一步核对的 EPUB；可选转换 MOBI / AZW3。出版级质量需要独立的编辑和实际设备/印刷验收。

**核心指标**：默认零大语言模型 API 调用，纯本地 CPU 运行，API 成本为零；另提供可选的 LLM 增强层（API 地址与密钥由使用者自行填写），用于章节标题、封面候选、受限字面校对等建议；不替代编辑和作者审核。

---

## 先从这里开始

- **只想排一本书**：用 Windows 的 Studio 工作台打开 TXT、Markdown 或 EPUB，先核对章节、再预览版式，最后到「印前预检」检查并导出。试用包需要让 EXE 与 `WebView2Loader.dll` 同目录；构建方式见下方 [Studio](#桌面工作台studio-桌面端)。
- **想把 EPUB 交给别人审阅**：用 [离线审阅指南](OFFLINE-REVIEW.md) 核对意见对应的版本。不需要连账号，也不会改动原稿或发布。
- **想试离线合成样例**：打开 [独立漫画编辑器](web/comics/index.html) 可试分镜、可编辑 JSON 和离线阅读 HTML。命令行用户可按 [互动书与杂志校样示例](RUST.md#互动书与杂志校样) 生成真实输出，不用准备自己的书稿。
- **维护项目**：Rust 桌面及 CLI 见 [RUST.md](RUST.md) 和 [STUDIO.md](STUDIO.md)；实际验收、试用版本与未满足项见 [PRD v2.0 交付清单](PRD-v2-DELIVERY.md)。本地导出不是平台发布或正式认证。下方 Python 安装和 Web UI 是另外一条使用路径。

## 目录

- [特性](#特性)
- [桌面工作台（Studio 桌面端）](#桌面工作台studio-桌面端)
- [安装](#安装)
- [快速开始](#快速开始)
- [Web UI](#web-ui)
- [配置驱动](#配置驱动)
- [纠错引擎](#纠错引擎)
- [LLM 增强层（可选）](#llm-增强层可选)
- [排版风格与封面](#排版风格与封面)
- [项目结构](#项目结构)
- [测试](#测试)
- [设计说明](#设计说明)
- [许可](#许可)

---

## 特性

| 能力 | 实现 | 说明 |
| --- | --- | --- |
| 编码检测 | charset-normalizer | BOM 嗅探 + 最佳猜测 + 多级 fallback（UTF-8/GBK/GB18030/BIG5/UTF-16） |
| 文本清洗 | 自研规则引擎 | 统一换行、去噪、元信息摘除、水印与段内广告清理、标题保护、智能换行合并、首行缩进硬编码 |
| 章节识别 | 自研标记族引擎 | 书内自适应多族探测 + 序号单调过滤 + 族间并集 + 邻近重复合并，卷/章/节三级，无序号文本走场景短标题兜底 |
| 元信息解析 | 自研 | 书名 / 作者 / 题材标签 / 简介自动抽取并从正文移除，写入 EPUB 元信息 |
| 质量自检 | 自研 | 章长分布、正文覆盖率、序号单调率，异常自动告警 |
| 规则层纠错 | 自研规则引擎 | JSON 规则库 + 混淆集，同音错别字/标点误用/搭配不当/重复字词 |
| 统计层纠错 | 自研轻量 NGram | 混淆集候选生成 + 词表打分，CPU 秒级，无需模型权重 |
| 精排排版 | 自研 CSS 注入 | 简约/文艺/商务/古籍/国学 五套基础外观预设及独立侧题、开卷、双栏、诗笺、工序、图鉴、叙语、表册、大字、译读、排演、轻文、笺注、特写、书札、选集、竖笺、词目、习读等结构候选；实际阅读器表现待验 |
| EPUB 生成 | EbookLib | EPUB3，嵌套目录，封面，结构自检 |
| MOBI/AZW3 | Calibre ebook-convert | 可选，未安装时优雅降级 |
| 封面生成 | Pillow 直绘 | 基础配色及显式 folio/plate 构图，1600x2560，无浏览器依赖 |
| CLI | Typer | convert / info / watch / serve 子命令 |
| Web UI | FastAPI + 原生前端 | 拖拽上传、六步导航、左右分栏 diff、进度轮询 |
| 自动化 | watchdog | 目录监听，批量处理 |
| LLM 增强（可选） | OpenAI 兼容客户端 | 章节命名、封面设计参数、语义级校对、去广告语境判定；批量合并 / 摘要输入 / 修改点输出 / 规则前置 / 前缀缓存六项降本机制 |

---

## 桌面工作台（Studio 桌面端）

除 Python 无头管线外，仓库还包含 Rust 核心编译管线（`RUST.md`）与其上的桌面工作台
**AutoBookForge Studio**（Tauri v2，界面完全对齐根目录高保真原型，无边框窗口：页面铺满窗口、顶栏可拖动、右上角自绘最小化 / 最大化 / 关闭；中英双语、默认中文，语言切换在「设置」视图）：
七视图（总览 / 排版 / 封面 / 四层校对 / 印前预检 / 资产 / 设置）、命令面板（Ctrl+K 检索替换）、
同源预览、品类模板包（novel/textbook/poetry/academic/children）、诗行组按行排版、
脚注与版权页、40 套精排模板矩阵、语义块（对白 / 舞台指示 / 习题 / 知识点框 / 旁注）、
发行渠道预设与试读样章、审阅交付包、无障碍报告、导出快照与回滚、书稿体检 BI、内嵌示例离线体验。细节见 `STUDIO.md`。

构建并打包 Windows x64 桌面 exe（cargo 与工具链在 PATH 上）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-studio.ps1
# 产出 dist/AutoBookForge-Studio-<版本>-win-x64/（autobookforge-studio.exe + WebView2Loader.dll + README.txt）与同名 zip
```

注意：exe 必须与 `WebView2Loader.dll` 同目录分发，并依赖系统 WebView2 运行时；若解压到带
「Low Mandatory Level」完整性标签的目录（某些沙箱工具会这样标记），需按包内 README 执行
`icacls … /setintegritylevel M` 后再启动，否则 WebView2 初始化会失败。

---

## 安装

```bash
# 创建虚拟环境（推荐）
python -m venv .venv
# Windows
.venv\Scripts\activate
# macOS / Linux
source .venv/bin/activate

# 安装依赖
pip install -r requirements.txt

# 以可编辑模式安装本包（获得 autobookforge 命令）
pip install -e .
```

可选依赖：

```bash
# MOBI / AZW3 转换需要 Calibre
#   Windows: https://calibre-ebook.com/download
#   macOS:   brew install calibre
#   Ubuntu:  sudo apt install calibre
```

---

## 快速开始

第一次制书可先阅读[本地出版工作流](docs/LOCAL-PUBLISHING-WORKFLOW.md)：从整理原稿、选择版式、核对素材，到纠错、预检、交付和定稿归档。复杂结构和可选功能都有各自指南；样书未经独立验收不能称为正式出版级。

- [真实 EPUB 版式校样](docs/PREPARE-LAYOUT-PREVIEW-BOARD.md)：可在本地检查不同结构、宽度和样式开关；[同一本实际 EPUB 整书静态复看](docs/PREPARE-BOOK-PREVIEW-BOARD.md)。
- [无 LLM 金牌精校检查包](docs/PREPARE-GOLD-REVIEW.md)：一次收集七项确定性检查，Studio 可核对源稿，Web 可本地查看。另可[明确选择规则提案](docs/REVIEW-RULE-CORRECTIONS.md)。
- [40 个 PRD 品类验收矩阵](docs/PRD-TEMPLATE-MATRIX.md)：独立结构及未完成的出版级验收，不按 CSS 数量计完成。
- [整书组合](docs/AUTHORED-COMPOSITION.md)：明确章节可使用不同底纹、插图、书信、诗节、面板等；Web 可核对后明确批准当前清单。
- [受控出版 Skills](docs/PRD-PUBLICATION-SKILL-ROUTES.md)：Python 的证据门、作者确认及实际可运行入口。

```bash
# 第一次先核对 TXT 原文和样式，不自动纠错，不调用模型
autobookforge convert novel.txt -o ./preview --no-llm --correct-level 0

# 核对完成后，可另存双层纠错候选
autobookforge convert novel.txt -o ./output

# 指定风格与纠错档位
autobookforge convert novel.txt -o ./output --style 古籍 --correct-level 1

# 多格式输出
autobookforge convert novel.txt -o ./output --format epub,mobi,azw3

# 生成纠错报告（JSON + Markdown）
autobookforge convert novel.txt -o ./output --report

# 查看环境信息
autobookforge info

# 监听目录，自动处理新文件
autobookforge watch ./novels -o ./output
```

参数说明：

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `input_file` | 必填 | 输入 TXT 文件路径 |
| `--output, -o` | `./output` | 输出目录 |
| `--format, -f` | `epub` | 输出格式，逗号分隔 |
| `--style, -s` | `literary` | Python 基础排版预设：minimal/literary/business/classic/guoxue；另有 [marginal 侧题候选](docs/MARGINAL-LAYOUT-CANDIDATE.md)、[openfolio 开卷候选](docs/OPENFOLIO-LAYOUT-CANDIDATE.md)、[doublecolumn 双栏候选](docs/DOUBLECOLUMN-LAYOUT-CANDIDATE.md)、[versefolio 诗笺候选](docs/VERSEFOLIO-LAYOUT-CANDIDATE.md)、[stepmanual 工序候选](docs/STEPMANUAL-LAYOUT-CANDIDATE.md)、[atlasfolio 图鉴候选](docs/ATLASFOLIO-LAYOUT-CANDIDATE.md)、[taleschat 叙语候选](docs/TALESCHAT-LAYOUT-CANDIDATE.md)、[registryfolio 表册候选](docs/REGISTRYFOLIO-LAYOUT-CANDIDATE.md)、[largeprint 大字](docs/LARGEPRINT-LAYOUT-CANDIDATE.md)、[parallelfolio 译读](docs/PARALLELFOLIO-LAYOUT-CANDIDATE.md)、[rehearsal 排演](docs/REHEARSAL-LAYOUT-CANDIDATE.md)、[lightserial 轻文](docs/LIGHTSERIAL-LAYOUT-CANDIDATE.md)（基础别名：简约/文艺/商务/古籍/国学） |
| `--correct-level, -c` | `2` | 纠错强度：0=关闭，1=仅规则，2=规则+统计 |
| `--cover / --no-cover` | 生成 | 是否生成封面 |
| `--cover-style` | `auto` | 封面样式：auto/minimal/literary/business/classic/tech/design/folio/plate |
| `--title / --author` | 自动推断 | 书名 / 作者 |
| `--report` | 关闭 | 输出纠错报告 |
| `--llm / --no-llm` | 关闭 | 启用 LLM 增强（需先填写 API 地址与密钥） |
| `--llm-budget` | `standard` | Token 预算档位：economy / standard / fine |
| `--llm-thinking` | `auto` | 推理型模型思考开关：auto / off_all / off_vllm / off_openai / off_reasoning |
| `--llm-max-chunks` | `400` | 单次校对最多送检的文本块数 |
| `--llm-task` | 无 | 临时开关任务，逗号分隔，`!` 前缀表示关闭 |

### EPUB 章内插图（Python CLI）

使用 `--inline-figure` 在指定段落后插入一张本地 PNG，不更改封面。先将 `figure.json` 与 `diagram.png` 放在同一目录；只使用有权出版的图片。替代文本和题注不会授予使用权，也不能替代所需署名。

```powershell
(Get-FileHash .\diagram.png -Algorithm SHA256).Hash.ToLowerInvariant()
autobookforge convert novel.txt --format epub --inline-figure figure.json -o ./output
```

清单是 UTF-8 JSON，必须包含以下六个字段。将示例中的 `sha256` 值替换为上面命令输出的 64 位十六进制摘要：

```json
{
  "chapter_index": 0,
  "after_paragraph": "门在雨声中缓缓打开。",
  "png": "diagram.png",
  "sha256": "<替换为实际的 SHA-256>",
  "alt": "雨中的院门半开，门后亮着一盏灯。",
  "caption": "图 1：雨夜的院门"
}
```

`chapter_index` 从 0 开始，并按最终生成的章节编号。`after_paragraph` 必须与清洗、纠错后在该章中唯一出现的可见段落完全一致。清单上限为 16 KiB，静态 PNG 上限为 8 MiB。此选项仅支持 EPUB，不与 MOBI 或 AZW3 同时导出。

导出后如需核对插图文件、图注和来源证据，参见[离线核对 EPUB 插图交付件](docs/PUBLISHER-ASSET-PREFLIGHT.md)。核对通过不代表版权审批或阅读器验收。

没有现成插图时，可参见[离线生成章节纹理](docs/PROCEDURAL-CHAPTER-TEXTURE.md)，先生成纹理，再指定要插入的原文位置和图注。

也可[一次生成纹理和插图清单](docs/PREPARE-CHAPTER-TEXTURE.md)。

也可把图放在章题与正文之间，参见[章节开场图](docs/CHAPTER-OPENER-FIGURE.md)。

[本地素材登记与选用](docs/LOCAL-ASSET-REGISTRY.md)可用于核对图片、来源证据与作者记录的使用范围。

整本书可组合[多章插图清单](docs/CHAPTER-FIGURE-COLLECTION.md)，也可用[合并已选清单](docs/COMBINE-FIGURE-MANIFESTS.md)一次准备。

[公开素材来源](docs/OPEN-ASSET-SOURCES.md)供作者核对，另有[非破坏性图片裁切](docs/PREPARE-ASSET-DERIVATIVES.md)、[从派生回执登记](docs/REGISTRY-FROM-DERIVATIVES.md)及[印刷分辨率核对](docs/ASSET-PRINT-QUALITY.md)。

### EPUB 纪事条目（Python CLI）

要把书稿里连续的日期、记录、按语排成一条纪事，可使用 [纪事条目示例](docs/AUTHORED-ANNALS.md)。程序保留原文顺序，不推断日期或生成内容。

有两段已译好的原文和译文？[双语对照示例](docs/AUTHORED-PARALLEL-TEXT.md)说明如何在宽屏并排、窄屏依次排出，并保留各段的阅读方向。

已有角色名、对白和舞台提示？[剧本选段示例](docs/AUTHORED-DRAMATIC-SCRIPT.md)说明如何单独排出选段，普通引号对白不受影响。

已有分行的诗稿？[诗节与诗行示例](docs/AUTHORED-VERSE.md)说明如何保留原有诗节和行序，并为长诗行设置续行缩进。

需要给原文挂一条注释？[章末注释示例](docs/AUTHORED-SCHOLARLY-NOTE.md)演示如何从正文跳到注释，再返回原处。

需要单独排出章节开头的引文与署名？参见[章首题辞](docs/AUTHORED-EPIGRAPH.md)。

教材可从同一原稿分别生成[学生练习册、答案分册及教师版](docs/EXERCISE-EDITIONS.md)；对稿件进行确定性的局部修订时，可先[预览并批准编辑建议](docs/EDITORIAL-PROPOSAL.md)，将结果保存为新副本。

其他作者交付：[SSML 阅读脚本](docs/SSML-READING-SCRIPT.md)、[封面宣发图](docs/PREPARE-COVER-PROMOS.md)、[封面展开样张](docs/PREPARE-COVER-WRAP.md)及[事实限定的文案候选](docs/DRAFT-BOOK-POSITIONING.md)。

其他结构：[跨章术语表](docs/AUTHORED-GLOSSARY.md) · [参考表格](docs/AUTHORED-REFERENCE-TABLE.md) · [亲子共读图文分区](docs/ILLUSTRATED-READING-LESSON.md)。

还提供[对白气泡](docs/AUTHORED-CHAT-BUBBLES.md)、[连续年表](docs/AUTHORED-TIMELINE.md)、[技术步骤](docs/AUTHORED-TECHNICAL-PROCEDURE.md)、[杂志式图文](docs/AUTHORED-MAGAZINE-FEATURE.md)及[固定版面](docs/FIXED-LAYOUT-EDITION.md)；装饰性章题底纹参见[明确章节底纹](docs/AUTHORED-CHAPTER-WATERMARK.md)。

想知道样书实际通过了什么检查？查看[结构版式验收台账](docs/STRUCTURAL-LAYOUT-ACCEPTANCE.md)。

近期样书的详细验收缺口见[出版就绪复核](docs/PORTFOLIO-READINESS.md)，完整需求对照见[PRD v2 状态审查](docs/PRD-V2-STATUS-AUDIT.md)。

校对可先[核对成对标点](docs/PAIRED-PUNCTUATION-REVIEW.md)与[指定术语变体](docs/REVIEW-GLOSSARY-VARIANTS.md)，再将明确选中的结果[转成需批准的编辑建议](docs/GLOSSARY-TO-EDITORIAL-PROPOSAL.md)。

### EPUB 小节目录（Rust CLI）

长文或学术稿件可以在 EPUB 目录里直接跳到小节。把每章写成 `# 章名`，章内用 `## 小节名`，小节内用 `### 子节名`。同名小节可以保留，目录会分别跳到各自的标题。

```bash
abf convert manuscript.md --heading-policy markdown-atx-hierarchy --section-navigation --formats epub --out output
```

生成 `output/markdown-atx-hierarchy/section-navigation/manuscript.epub`。原稿和普通导出不变。此选项仅支持 `.md` 或 `.markdown`、至少一个二级标题，并要求每个三级标题在同一章内有二级标题作父级。不支持代码围栏、制表符或四个以上空格缩进的标题，以及更深的标题。本目录用于 EPUB 阅读跳转，不提供 PDF 页码或印刷定位。

---

## Web UI

```bash
autobookforge serve --host 127.0.0.1 --port 8000
```

浏览器打开 `http://127.0.0.1:8000`。界面包含：

- 左侧：拖拽上传区、章节预览、纠错左右分栏对比、封面成品、产出文件下载
- 右侧：六步流程导航、快速设置（书名/作者/风格/纠错档位/输出格式/封面）、处理进度、统计磁贴

REST API：

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/health` | 健康检查 |
| GET | `/api/config` | 当前配置、可用风格、Calibre 状态 |
| POST | `/api/upload` | 上传 TXT 并创建任务（multipart） |
| POST | `/api/convert-local` | 处理本机已有文件（JSON） |
| POST | `/api/preview-correct` | 文本纠错预览，返回 diff 分段 |
| GET | `/api/jobs` | 任务列表 |
| GET | `/api/jobs/{id}` | 任务状态与进度 |
| GET | `/api/jobs/{id}/report` | 纠错报告（`?format=md` 返回 Markdown） |
| GET | `/api/jobs/{id}/download` | 下载产物（`?fmt=epub`） |
| GET | `/api/jobs/{id}/cover` | 下载封面 |

---

## 配置驱动

全部处理行为由 `configs/pipeline.yaml` 参数化，改配置无需改代码。

```yaml
steps:
  - name: text_clean
    options:
      smart_linebreak: true
      paragraph_indent: true
      remove_ads: true
      ad_config: ""            # 留空则用 configs/ad_patterns.yaml

  - name: chapter_split
    options:
      min_chapter_length: 100
      max_chapter_length: 50000

  - name: correct
    layers:
      - name: rule
        enabled: true
      - name: ngram
        enabled: true      # 设为 false 则跳过统计层

  - name: typeset
    style: literary
```

章节标记族见 `configs/chapter_patterns.yaml`，站点水印与广告字典见 `configs/ad_patterns.yaml`，
纠错规则见 `configs/correct_rules.yaml`。

---

## 分章策略

真实 TXT 的章节写法高度不统一，穷举正则必然漏判。本项目改用「书内自适应标记族」：

1. **多族候选**：`第X章/回`、`Chapter N`、`《一》`、`【3】`、`1、`、站点前缀式
   （`某某小说--正章7`）、`序/尾声/番外`、`3.1` 节号，以及弱族「裸数字占一行」。
2. **族内单调过滤**：章序号必须非递减，回卷与噪声被丢弃；允许一次「编号重开」
   （目录页之后 / 分卷重编号）。
3. **族间并集 + 邻近合并**：同一章被两族重复标注时合并为一个（保留信息量更大的标题）。
4. **层级组装**：卷 / 章 / 节三级，节归属其前面的章；超长章内部用更强证据族二次切分。
5. **兜底**：全书没有任何序号标记时（评书体 / 随笔集），自适应学习短标题行的共同前缀
   作为场景标题分章。

实测：一本混用「裸数字 1–20 + 站点前缀 正章1–44」的 27 万字符小说，
从旧版「2 章」提升到 63 章；一本 21 万字符的双部小说得到 71 章且标题全部干净。

---

## 纠错引擎

双层架构，均不含神经网络模型、不调用外部 API。

### Layer 1 规则层

JSON 规则库驱动，毫秒级完成常见中文拼写与搭配纠错。覆盖类别：

- `homophone` 同音错别字（做为 -> 作为、按耐不住 -> 按捺不住）
- `punctuation` 标点误用（连续逗号、半角转全角、省略号归一）
- `collocation` 搭配不当（增加水平 -> 提高水平）
- `duplication` 重复字词（的的 -> 的）

自定义规则：在 `configs/correct_rules.yaml` 的 `custom_rule_files` 中追加 JSON 文件路径。

### Layer 2 统计层

以「混淆集候选生成 + 词表打分」作为高精确率前置筛选：

1. 扫描 2-4 字窗口，跳过已在词表中的词；
2. 对含混淆字的窗口生成替换变体；
3. 变体命中词表则评分，超过阈值才输出修正。

接口与 pycorrector 的 `KenlmCorrector` 同构，后续可无损替换为真实 KenLM 模型。

### 可追溯性

每条修正记录包含：字符位置、原文、修正结果、来源层级（`rule` / `ngram`）、错误类别、置信度、说明。可导出 JSON / Markdown 报告，Web UI 中以左右分栏 diff 高亮展示。

### 纠错档位

| 档位 | 组成 | 速度 |
| --- | --- | --- |
| `--correct-level 1` | 仅规则层 | 毫秒级 |
| `--correct-level 2` | 规则层 + 统计层 | 秒级 |

---

## LLM 增强层（可选）

基础链路完全不依赖大模型。若希望辅助查看章节命名、封面设计与语义级校对建议，可启用可选的 LLM 增强层：**API 地址、API Key、模型名称全部由使用者自行填写**（Web UI 的「LLM 增强 → 模型与任务设置」，或直接编辑 `configs/llm.yaml`）。未配置时整层静默跳过，基础链路不受影响。

### 七项任务

| 任务 | 说明 | 默认 |
| --- | --- | --- |
| 生成章节名 | 只报告作者可复核的弱标题建议，不覆盖已有正文/章题 | 开 |
| 空白章节名补全 | 长章空白标题仅报告建议；短章用确定性「第X章」兜底 | 开 |
| 个性化封面参数 | 只记录未批准设计参数；默认导出保留内置封面，外部图像/封面需独立审核 | 开 |
| 精准校对 | 只报告经字面和范围校验的建议；模型结果不自动进入 EPUB，须通过作者明确选择和原文核对 | 开 |
| 去广告兜底 | 模型仅报告可疑行位置，不自动删除；保留版权、署名和已识别的正文链接 | 开 |
| 目录层级修正 | 仅报告可核验目录层级建议，不改变已作者指定结构 | 关 |
| 错别字 / 通顺性单独修正 | 关闭精准校对时单独运行的精简指令 | 关 |

### 统一降本设计

| 机制 | 做法 | 核算方式 |
| --- | --- | --- |
| 规则前置 | 规则能判定的绝不送模型（广告行、已合格的章节标题） | 比较实际送检数量 |
| 摘要输入 | 章节名与封面任务只发 50-100 字摘要与关键词，不发正文 | 比较摘要与原文输入估计 |
| 批量合并 | 多个文本块 / 章节合并为一次请求 | 报告实际批量调用数 |
| 修改点输出 | 只返回修改位置与内容，不重写整段 | 比较修改点与全文输出估计 |
| 结构化输出 | 字段与取值枚举固定，校验失败用最小指令回灌修复 | 报告实际重试 |
| 前缀缓存 | system prompt 恒为 messages 首条且字节稳定 | 报告服务方提供的缓存命中 |

每次运行都会输出降本核算（调用次数、输入 / 输出 token、缓存命中、各机制节省比例）：CLI 在 `--llm` 运行时直接打印，Web UI 在「LLM 增强」标签页以表格展示。

### 思考模式（推理型模型）

部分推理型模型会把思考过程计入 `max_tokens`，导致答案尚未输出预算就已耗尽（表现为模型
返回空内容、`finish_reason=length`）。设置项 `thinking` 提供五种写法：

| 取值 | 说明 |
| --- | --- |
| `auto` | 不干预（默认） |
| `off_all` | 同时发送三种关闭思考的写法，不确定端点类型时先选它 |
| `off_vllm` | `chat_template_kwargs` 的 `enable_thinking=false`，适配 vLLM / Ollama / LM Studio |
| `off_openai` | 顶层 `enable_thinking=false` 与 `thinking.type=disabled`，适配 OpenAI 兼容 / Qwen |
| `off_reasoning` | `reasoning_effort=none` |

端点不认识这些字段返回 400 时，客户端会自动去掉它们重试一次。增强层连续失败会自动熔断并
跳过，基础转换仍会正常产出 EPUB。

### Token 预算档位

| 档位 | 分块字数 | 每次批量 | 重叠 | 适用文本 |
| --- | --- | --- | --- | --- |
| `economy` 经济 | 500 | 10 块 | 10% | 网文、通俗小说 |
| `standard` 标准 | 300 | 5 块 | 15% | 一般文学作品（默认） |
| `fine` 精细 | 200 | 3 块 | 20% | 严肃文学、学术文本 |

### 启用方式

```bash
# 命令行写入配置并测试连通性（密钥只写入本机 configs/llm.local.json）
autobookforge llm --base-url https://api.deepseek.com/v1 --api-key sk-xxx \
                  --model deepseek-chat --budget standard --enable --test

# 转换时启用 LLM 增强
autobookforge convert 小说.txt -o output --llm --llm-budget standard
```

也可启动 Web UI 后在右侧「LLM 增强」磁贴填写。常见端点预设（OpenAI / DeepSeek / 通义 / Kimi / 智谱 / 本地 vLLM / Ollama）见 `configs/llm.yaml`。

### 验收与费用边界

成本、速度和缓存收益取决于稿件、模型、预算和服务方，不能把历史内部测试当成当前版本的承诺。当前分支只使用本地固定模型输出测试，未调用真实供应商 API；查看[精确模型输出与原文保护](docs/LLM-EXACT-OUTPUT.md)、[候选封面独立确认](docs/LLM-COVER-REVIEW.md)。

---

## 排版风格与封面

五套基础 Python 排版预设（`src/autobookforge/styles/`），共享章节结构，不代表五套独立出版版式已通过验收：

| 风格 | 特点 |
| --- | --- |
| 简约 minimal | 无衬线、1.6 倍行距、段间距大、克制留白 |
| 文艺 literary | 衬线字体、章首装饰、花式分隔符、暖色纸张 |
| 商务 business | 紧凑排版、小字号、高信息密度、左对齐标题 |
| 古籍 classic | 仿宋字体栈、宽行距、暖墨色、〇形章题饰；正文不设底色 |
| 国学 guoxue | 居中章题、上饰与下线 |

竖排是五套 Python 预设共用的可选项，默认横排。运行 `autobookforge convert … --vertical` 可开启，实际支持取决于阅读器。

封面：6 套配色（minimal/literary/business/classic/tech/design），1600x2560 竖版，与 Web UI 同源的视觉系统。另提供 HTML 模板（`cover/templates/`）供需要 Playwright 高保真截图时使用。

关于缩进：段首直接写入两个全角空格字符，而非依赖 CSS `text-indent`。Kindle 转码时会接管 CSS 缩进导致缩水，真实字符无法被吞掉。

---

## 项目结构

```
AutoBookForge/
├── assets/                     品牌资源（Logo）
├── configs/                    YAML 配置（流水线 / 章节正则 / 纠错规则）
├── output/                     运行产物
├── src/autobookforge/
│   ├── core/                   编码检测、清洗、分章、EPUB 生成、格式转换
│   ├── corrector/              双层纠错引擎、报告、数据（规则库/混淆集/词表）
│   ├── cover/                  封面生成器与 HTML 模板
│   ├── styles/                 五种基础预设 + 独立结构候选 CSS
│   ├── llm/                    可选 LLM 增强层（客户端 / 七项任务 / 降本核算 / 设置）
│   ├── pipeline/               编排器、配置加载、缓存、目录监听
│   ├── api/                    FastAPI 服务与后台任务
│   └── cli.py                  Typer CLI 入口
├── web/                        原生前端（index.html / app.css / app.js）
├── tests/                      pytest 测试套件与样本
├── pyproject.toml
└── README.md
```

---

## 测试

```bash
python -m pytest -q
```

测试覆盖 Python 确定性导出、原文及素材证据、静态交付核对、本地模型模拟和 Studio/Reader 局部交互。当前持续开发分支未运行完整 Rust/Tauri 构建、全套测试、真实设备或印厂验收；逐项已执行证据与剩余范围见 [PRD 核对](docs/PRD-V2-STATUS-AUDIT.md)。本地模型模拟不需要真实 API。

---

## 设计说明

### 默认路线与可选的 LLM 增强

基础链路以规则库及可选统计层进行离线校对，避免把完整书稿交给云模型。规则未确认的复杂语义问题仍需要人工编辑。严格原文对照建议先关闭纠错，再逐项复核并只输出新候选；规则置信标记不是实测准确率。

可选模型只能在明确具证据和约束的流程中提供建议，实际样书仍走确定性生成、原稿/结构/素材核对、视觉及人工验收。

### 许可

- 本项目代码：MIT
- EbookLib：AGPL v3，以运行时调用方式集成（不静态捆绑）；如需完全闭源分发，`core/epub_builder.py` 为单一封装点，可替换为其他实现
- charset-normalizer：MIT
- 排版引擎为自研 CSS，未引入 Vivliostyle，规避其 AGPL 运行时依赖

---

## 界面视觉

Web UI 的视觉系统（米白纸张底、墨色文字、酸橙绿强调、玻璃拟态、噪点颗粒、平滑渐变、交错入场动效）迁移自项目内的 `heart_circulation_replica-1.html`，保持统一的风格基调。全项目不使用任何 Emoji，图标一律为内联 SVG 描边图标。

主界面（左侧主工作区 + 右侧步骤导航、快速设置、LLM 增强、处理统计）：

![主界面](assets/screenshots/ui-home.png)

LLM 设置弹层（API 地址、密钥、模型名由使用者自行填写，任务开关独立控制）：

![LLM 设置](assets/screenshots/ui-llm-settings.png)



---

## 精排：字体、风格与版式

### 字体系统

字体资源放在项目根的 `ttf/` 目录。程序启动时扫描该目录、读取每款字体的 name 表得到家族名，
并合并 `configs/fonts.yaml` 里的稳定 id 与角色映射。**新增字体只需把文件丢进 `ttf/`，无需改代码。**

当前配置中登记了若干字体 ID，但不能把配置项当作实际字体文件或授权。2026-12-22 隔离开发树实际核对 13 个配置条目、7 个家族名、对应预期文件 0 个；35 个不同的[官方候选字体家族](docs/FONT-ACQUISITION-PLAN.md)待逐项来源、授权与字形核验，不是已安装或获准嵌入的资源。

使用 [本地字体验收](docs/VERIFY-LOCAL-FONT-INTAKE.md) 检查用户提供的文件及来源摘要。字体授权需按实际家族和许可证单独核对，尤其 OFL 与 IPA 等许可不同。字体缺失时走系统回退链，实际呈现取决于阅读器。

CJK 字体可按本书字符集子集化，并按全书嵌入字节预算控制；体积和兼容性依字体、原文和实际读器，不保证任意书稿的压缩比或速度。

### 嵌入档位与格式

| 档位 | 内容 | 增量 |
| --- | --- | --- |
| `none` | 不嵌入，走系统回退链 | 0 |
| `body`（默认） | 只嵌正文字体 | 0.3–0.7 MB |
| `body+title` | 正文 + 章题 | 0.7–1.4 MB |
| `full` | 正文 + 章题 + 引文 + 注文 | 1.7 MB 左右 |

格式：`woff2`（体积最优，默认）/ `ttf`（兼容老 Kindle）/ `both`（CSS 双 src 回退，体积翻倍）。
默认 3 MiB 总预算；超预算字体按可核对的回退路径跳过，详情见报告。

每款字体都走**三层回退链**：内嵌字体 → 系统同风格字体 → generic 族。阅读器拒绝内嵌字体时采用对应系统回退；版式是否保持仍需真实读端复核。嵌入清单记录实际文件、家族与摘要；不自动宣称所有字体均为 OFL 或授予再分发许可。

### 五种排版风格

| 风格 | 正文 | 行高 | 定位 |
| --- | --- | --- | --- |
| `minimal` 简约 | 系统无衬线 | 1.68 | 报告 / 通用 |
| `literary` 文艺 | 霞鹜文楷 | 1.82 | 小说 / 散文 |
| `business` 商务 | 系统无衬线 | 1.56 | 非虚构 |
| `classic` 古籍 | 朱雀仿宋 | 1.92 | 影印感古籍 |
| `guoxue` 国学精排 | 思源宋体 | 1.80 | 纸白墨黑朱红、章节饰条、纸笺扉页 |

风格层只负责字体偏好、行高、字距、标题与颜色倾向；字体栈、颜色、间距、缩进由
`styles/_tokens.css` 的令牌层统一提供。**正文不设底色**——底色交给阅读器主题，
避免读者切到夜间模式后出现浅底黑字。

### 缩进模式

| 模式 | 实现 | 设备支持性 |
| --- | --- | --- |
| `space`（默认） | 正文写两个全角空格，CSS `text-indent: 0` | 所有阅读器一致，包括会接管 CSS 的 Kindle。代价：缩进不随字号缩放 |
| `css` | `text-indent: 2em`，正文不加字符 | 支持规范的阅读器上正确且随字号缩放；老 Kindle 可能丢失缩进 |
| `spacing` | 零缩进 + 段间距 | 西式排版，适合商务与非虚构 |

### 扉页与纹样

扉页（`title_page`）：纸笺卡片式独立页，含书名、作者、朱红细线与标识。默认开启。

纹样（`page_ornament`）三层：

- `@page` 边距框：规范的页眉写法，支持 Paged Media 的引擎会渲染，主流阅读器忽略，零成本保留；
- `chapter`（默认）：每章开头一个朱红菱形与题下细线；
- `segment`：按 650 字切出逻辑页，每段顶部一个纹样。滚动阅读节奏接近书页，
  但**切分点与阅读器真实分页不重合**——reflowable EPUB 里做不到真逐页纹样，那是固定版式的领域。

竖排（`vertical`）：`writing-mode: vertical-rl`，仅 Apple Books 等少数阅读器支持良好，
不支持的会回落到横排。

### 新增 CLI

```bash
# 列出字体库、角色映射与嵌入档位
autobookforge fonts

# 国学精排 + 嵌入正文与章题 + CSS 缩进 + 逻辑页纹样
autobookforge convert 书.txt -s guoxue --font-embed body+title --indent css --ornament segment

# 指定字体、切 ttf 格式（老 Kindle）、竖排
autobookforge convert 书.txt --font-body lxgw-wenkai --font-format ttf --vertical
```

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `--font-embed` | 配置默认 `body` | `none` / `body` / `body+title` / `full` |
| `--font-format` | `woff2` | `woff2` / `ttf` / `both` |
| `--font-body` / `--font-title` | 随风格 | 字体 id |
| `--indent` | `space` | `space` / `css` / `spacing` |
| `--ornament` | `chapter` | `none` / `chapter` / `segment` |
| `--title-page/--no-title-page` | 生成 | 扉页开关 |
| `--vertical/--no-vertical` | 横排 | 竖排开关 |

Web 界面在「快速设置」中提供同样的选项，处理完成后在元信息行展示实际生效的风格、缩进模式、
纹样模式、内嵌字体与体积增量。接口 `GET /api/fonts` 返回字体清单。

### 开发与验收

- [开源优先与工程复用约定](docs/OPEN-SOURCE-FIRST.md)
- [文本清洗与智能重排专项验收](docs/TEXT-CLEANING-P0-ACCEPTANCE.md)
- [56 项 PRD 交付台账](docs/PRD-V2-STATUS-AUDIT.md)
