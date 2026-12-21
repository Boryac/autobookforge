# AutoBookForge · Rust 核心编译管线（M1 + M2 + M3 + M3.5）

> Item #19（M1）/ #21（M2）/ M3 / M3.5。M1：确定性、零 AI 的 TXT/MD/EPUB → Book IR →
> EPUB 3.3 / PDF 编译管线。M2 Phase A：在管线之上叠加完整视觉能力（美术指导 + 全套
> 外壳组件 + 位图精加工）与 Asset Registry 三级视觉成本路由。M3：四层漏斗精校引擎
> （abf-proofread）+ 出版前体检中心（abf-preflight）+ Editorial Skills 引擎（abf-skills）
> + MCP Server（abf-mcp），始终坚持「AI 不得直写原文 / 直出 HTML」的铁律：
> Skill 只输出经 Schema 校验与幻觉防火墙放行的结构化指令，交由底层确定性管线执行。
> M3.5 产品化接线：消灭死配置 + Studio 对齐高保真原型 + 注释/元数据/版权页落地 +
> 品类模板包与诗行组（详见文末「M3.5」与 `STUDIO.md`）。
> WASM/Rhai 插件市场与 ONNX 端侧模型留 M4，本仓库不含。

## Workspace（15 crate）

```
crates/
├── abf-ir        # Book IR：双层隔离 + Span + Overlay + Undo/Redo + blake3 指纹
├── abf-project   # Bookfile.toml schema/解析/校验 + EditSession + 增量缓存
├── abf-ingest    # TXT/MD 摄取、编码探测、结构重建、EPUB 方言归一化
├── abf-layout    # Design Tokens + Safe CSS Subset + CJK/竖排/注音/双语
├── abf-visual    # 美术指导(Visual Style Sheet) + 封面/卷首/章头/分隔/尾花 SVG + 位图精加工
├── abf-export    # EPUB 3.3（Reflowable）+ Typst/浏览器 PDF
├── abf-assets    # 资产登记 + 三级视觉成本路由(L0/L1/L2) + 资产源/许可红线 + 博物馆 CC0
├── abf-pipeline  # 编排 ingest→layout→visual→export + Blake3 增量缓存（含视觉资产输出）
├── abf-proofread # M3 四层漏斗精校（L1 清洗 / L2 词典统计 / L3 端侧模型 / L4 LLM 分级路由）+ 幻觉防火墙 + Git 风格 Diff 审校台
├── abf-preflight # M3 出版前体检中心：Diagnostic & Fix Bus，error 归零才签发
├── abf-skills    # M3 Editorial Skills 引擎：SKILL.md 声明式技能 + Schema 校验 + 幻觉防火墙
├── abf-mcp       # M3 MCP Server（stdio JSON-RPC 2.0），供外部 AI Agent 调用
├── abf-bi       # 书稿 BI、人物与结构诊断
├── abf-studio-core # Studio IPC 对接、草稿和本地编校会话
└── abf-cli       # Headless CLI：build/convert/info/visual/assets/proofread/preflight/skills/run-skill/diff/clean
```

依赖：serde/toml/thiserror、encoding_rs（编码）、regex（章节）、zip+quick-xml（EPUB）、
blake3（指纹）、clap（CLI）、criterion（基线）；M3 新增 unicode-normalization（NFC 归一化）。

## 各引擎要点

- **abf-ingest**
  - 编码探测：BOM → 合法 UTF-8 → GB18030/Big5 打分（CJK 占比 − 替换字符惩罚）。
  - 结构重建：中文 `第X章/回/节/卷/篇/部/集`、特殊章名、Markdown `#` 标题；
    **折行合并**：非句末标点结尾的行并入同段，句末标点/空行/标题/全角缩进断段。
  - EPUB 归一化：ZIP→container/OPF（manifest/spine/dc:title/creator）→ 仅抽取
    `p/h1-h6` 语义块，剥离多看/Kindle/Calibre 私有标签与呈现包装。
- **abf-layout**：`DesignTokens`（simple/literary/business/classic 预设）→
  `StyleCompiler` 编译为白名单校验的 CSS，注入 `orphans/widows/break-inside/
  line-break/text-justify` 等 Reflowable 排印约束；块分类 标题/正文/引文/分隔符/
  注音(ruby)/特殊块；文档级 CJK/竖排/双语 class。
- **abf-visual**：`render_cover` 以 blake3 播种 xorshift 生成确定性几何纹样，
  标题 CJK 自动换行、作者、装饰线，默认 1600×2560 SVG；6 套配色。
- **abf-export**：
  - EPUB 3.3：mimetype 首条 Stored + container.xml + OPF3.0(manifest/spine/nav/
    cover-image) + Navigation Document + 章节 XHTML + style.css，确定性 urn:uuid。
  - PDF：生成 Typst 源；有 `typst` 则编译，否则回退 Chrome/Edge headless
    `--print-to-pdf` 渲染同一份 Reflowable HTML（CJK 与排印约束一致）。
- **abf-assets**：`AssetRegistry`（resolve/by_kind/validate：存在性/扩展名/id 唯一）。
- **abf-project**：`Bookfile.toml`（`[book][style][assets][layout][visual][export]
  [[chapters]]`）解析+校验；`EditSession` 接入 IR 的 Command Undo/Redo；
  `IncrementalCache`（abf-cache.json + blake3 指纹）。
- **abf-pipeline**：`build_book`/`build_from_bookfile`/`build_from_input`；
  章节级指纹聚合判定缓存命中，命中则跳过重编。
- **abf-cli**：
  ```bash
  abf build --bookfile Bookfile.toml
  abf convert input.txt --out output --preset literary --formats epub,pdf
  abf info input.txt
  abf clean --out output
  ```

## 互动书与杂志校样

这两个示例使用项目附带的合成中文内容。在仓库根目录执行，输出文件名须尚未存在。

```powershell
# 互动书：先查自己书稿的章节 ID；示例清单已配好 ID
cargo run --locked -p abf-cli -- interactive-book map crates/abf-cli/examples/interactive-book/book.md
cargo run --locked -p abf-cli -- interactive-book build crates/abf-cli/examples/interactive-book/book.md --interactions crates/abf-cli/examples/interactive-book/interactions.json --out interactive-example.html

# 杂志校样：两页各 100×100 mm，加外侧出血后 206×106 mm
cargo run --locked -p abf-cli -- magazine-print-proof crates/abf-cli/examples/magazine-print-proof/spread.json --out magazine-example.svg
```

- 互动书的 HTML 可在浏览器离线查看自测、词条解释和书内章节跳转；不是互动 EPUB，也不执行脚本。自定义清单使用 `map` 返回的章节 ID；选择题的答案序号从 0 起。
- 杂志的 SVG 是可量测的版式校样。示例使用占位图；需要实际插图时，在 `artwork` 中指定相对于清单的 `png`。当前支持有边界限制的本地静态 RGB/RGBA PNG，并保留折缝；这不是印厂的最终校样。

单折拉页可用独立入口：`cargo run --locked -p abf-cli -- foldout-proof crates/abf-cli/examples/magazine-print-proof/foldout.json --out foldout-example.svg`。该示例输出 261×106 mm 的展开几何校样，标出折线、出血、折回占位及尺标；不作为印厂刀模。

## 翻译交接与回收

交接只选需要翻译的段落，按稳定段落 ID 和目标语种匹配。出件方保留一份原封不动的本地交接文件，仅分享副本。下面的 `BOOK` 指已有翻译记忆的项目目录。

```powershell
abf translation BOOK handoff selection.json --handoff-id book-2026-01 --out original.json
abf translation BOOK preview-return --handoff original.json --returned returned.json --out checked.json
# 打开 BOOK/checked.json，看清修改前后的译文，不编辑这份预览
abf translation BOOK apply-return --handoff original.json --returned returned.json --checked-preview checked.json
```

- 选段清单示例：`[{"key":{"id":"p1","target":"ja"},"source_text":null}]`。将示例 ID 替换为实际段落 ID。默认不携带原文；明确填写原文才会验证并包含。
- 译者返回形如 `{"version":1,"handoff_id":"book-2026-01","edits":[{"key":{"id":"p1","target":"ja"},"text":"見本"}]}` 的 JSON。创建或预览输出均不覆盖文件。
- 确认后如果原文、当前译文或返回文件已改变，整批拒绝，不写部分译文。采纳的变化只作为草稿，仍须显式审阅才能导出。这是本地 JSON 工作流，不是 XLIFF 或线上多人协同。

## EPUB 导入时核对插图与分卷

- **在 Studio 保留分卷目录**：打开带卷章的 `.abfstudio` 草稿，确认导入后，到「印前预检」选中 EPUB，再启用「在 EPUB 目录中显示卷标题」。默认关闭。同一卷的多个不连续片段会在原地显示续卷，正文和阅读顺序不会重排。
- **在 Windows 另存插图核对包**：从仓库根目录执行 `cargo run --locked -p abf-cli -- epub-art-bundle source.epub --out review-bundle`，目标必须是新目录。包内的 `book.json` 是归一化稿件，`epub-art.json` 记录识别到的封面、插图来源位置与省略项，`assets/epub/` 保存符合条件的原始 PNG/JPEG。它不是固定版式副本，默认导入不会复制附件，包内可能含原稿正文与未授权转发的插图。

## 精品 EPUB 样章

`crates/abf-cli/examples/editorial-edition/` 自带原创《潮线手记》及该版本源文件的样式配置。它演示三种章首纹样、明确对白和系统提示、脚注跳转；没有嵌入馆藏图片，也不调用 LLM。

```powershell
cargo run --locked -p abf-cli -- editorial-edition plan "crates/abf-cli/examples/editorial-edition/潮线手记.md" --recipe crates/abf-cli/examples/editorial-edition/edition.json
cargo run --locked -p abf-cli -- editorial-edition build "crates/abf-cli/examples/editorial-edition/潮线手记.md" --recipe crates/abf-cli/examples/editorial-edition/edition.json --out tideline.epub
```

只想查看章节 ID 与书稿摘要时，省去 `--recipe`。章节样式配置绑定正文版本；编辑、插入或重排章节后，先重新生成计划、更新配置再导出，目标 EPUB 不能已存在。馆藏素材及默认精排验收原则见 [精品排版设计](PREMIUM-EDITION-DESIGN.md)。

## Bookfile.toml

### 从模板新建项目并预检（Windows）

在仓库根目录使用已构建的 `abf.exe`。例如新建小说项目：`my-first-book` 必须是尚不存在的目录，重复运行不会覆盖已有项目。

```powershell
$abf = '.\target\debug\abf.exe'
& $abf init my-first-book --category novel --title '海边笔记' --author '作者示例' --language zh-CN
& $abf preflight --bookfile 'my-first-book\Bookfile.toml'
```

初始化会生成 `Bookfile.toml`、空的 `assets/`，以及 `manuscript/` 中两份带写作提示的 Markdown。提示不是成稿：把内容写进这两个文件并保存，再运行预检。除小说 `novel` 外，还可选教材 `textbook`、学术 `academic`、童书 `children`、诗集 `poetry` 或剧本 `script`，都会选用对应的模板。

预检只读已保存的项目。先看 `ready_for_export_review`，再按 `action_items` 查看问题；章、段编号从解析后的书稿起算（从 1 开始），不是原文件的行号或字节位置。预检通过不代表已渲染或可以发布。需要按已复核的输入构建本地 EPUB，可继续看 [Windows 本地复核与构建流程](tools/ci/README.md)。


```toml
[book]
title = "示例书"           # 必填非空
author = "某作者"
language = "zh-CN"

[style]
preset = "simple"          # simple|literary|business|classic
base_font_size = 16

[assets]
cover = "assets/cover.png"
fonts = ["assets/fonts/A.ttf"]

[layout]
vertical = false
enable_ruby = true
enable_bilingual = false

[visual]
width = 1600
height = 2560
palette = 0
pattern = "geo"            # geo|shanshui|rough
art_direction = "仙侠"      # 题材提示，驱动 Visual Style Sheet（M2）
cost_tier = "L0"           # L0 零生图费 / L1 混合省钱 / L2 全量 AI 典藏（M2）
commercial = false         # 商用则强制排除 CC BY-NC 资产（M2）
allow_noncommercial = false
emit_artwork = true        # 随构建输出卷首/章头/分隔/尾花（M2）

[export]
formats = ["epub", "pdf"]
inject_typography = true

[proofread]
levels = ["L1", "L2"]      # ∈ L1|L2|L3|L4（M3，默认 L1+L2）
terms = ["山海经", "烛龙"]   # 专有名词表（L2 一致性校验）
protect_regions = ["poetry", "code", "ascii_table"]
l4 = false                 # L4 云端分级路由，默认关闭按需触发（M3）

[[chapters]]
source = "txt/ch01.txt"
title = "第一章"
```

## 构建 / 测试 / 基线

```bash
cargo build --workspace
cargo test  --workspace          # 累计 166 passed（含 M3 三新 crate 41 项）
cargo test  -p abf-studio-core   # Phase B 服务层 6 passed（独立于 Tauri）
cargo clippy --workspace --all-targets
cargo bench -p abf-pipeline      # 百万字 TXT→EPUB：~39ms
cargo bench -p abf-proofread     # 600KB 文本 L1+L2 精校：~70ms
```

## M2 视觉与资产能力（Phase A）

- **abf-visual（完整视觉）**
  - `VisualStyleSheet`（配色 / 字体气质 / 母题 / 线宽 / 密度）由 `style_sheet(&ArtBrief)`
    确定性推导；`StyleSheetProvider` 为 M3 的 LLM 美指 Skill 预留同一输出契约接口。
  - 外壳组件：`render_volume_opening`（卷首过渡页）、`render_chapter_banner`（章节头图）、
    `render_scene_divider`（场景分隔纹样）、`render_endpiece`（章末尾花）；
    `render_book_artwork` 一次性产出全套。
  - 所有 SVG 锁定 `preserveAspectRatio="xMidYMid meet"` 等比缩放，禁止变形。
  - 位图精加工：`luminance_to_alpha`（Luminance-to-Alpha 抠图）、`feather_alpha`
    （自适应边缘羽化）、`fuse_adaptive`（按亮度自适应融合）、`Vectorizer`/
    `BuiltinVectorizer`（零依赖边界描摹，输出 `currentColor` 描边 SVG；M3 可替换为 vtracer）。
- **abf-assets（Asset Registry 三级成本路由）**
  - `routing`：`CostTier` L0 零生图费智能策展 / L1 混合省钱 / L2 全量 AI 典藏，按
    封面·卷首·章头·分隔·尾花槽位规划 `GenerationMode` 并估算成本；L2 生图仅规划不执行。
  - `sources`：程序化矢量引擎（shan-shui-inf / roughr / geo_pattern）+ 分体裁开源矢量 /
    装饰字体目录；`LicensePolicy` 强制 CC BY-NC 红线隔离，商用永不静默混入。
  - `museum`：免 Key 公版博物馆 `MuseumProvider` 接口 + `CuratedIndex` 精选索引 +
    `MuseumCache` 本地缓存（CC0）。

### 前端 / CLI 接口面（供 Tauri Studio 接入）

```bash
abf build --bookfile Bookfile.toml        # 构建，附带输出 output/visual/ 全套视觉资产
abf visual --title "山海异闻" --genre 仙侠 --tier L1 --chapters 12 --out output/visual
abf assets --tier L2 --chapters 12 --commercial   # 检视成本路由 / 资产源 / 许可红线
```

Rust 侧对应接口：`abf_visual::{style_sheet, render_book_artwork, render_cover}`、
`abf_assets::routing::plan`、`abf_assets::sources::{GenreCatalog, LicensePolicy}`、
`abf_assets::museum::{MuseumProvider, CuratedIndex, MuseumCache}`。


## 验收实测（Windows, release）

- 存量样本 `凡人小传.txt`(UTF-8) / `凡人小传_GBK.txt`(GB18030) / `山海经异闻.txt`：
  编码正确、章节/段落重建合理，EPUB+PDF 产出，视觉折行合并正确。
- 百万字脏 TXT（1,073,265 字符，153 章）：`abf convert --formats epub`
  pipeline 耗时 ~62ms、进程 wall ~223ms；criterion 74ms/次（目标 < 1.5s）。
- EPUB 结构：mimetype 首条 Stored、OPF version=3.0、nav/cover-image、153 spine 项；
  CSS 含 orphans/widows/break-inside/line-break。二次构建缓存命中（跳过重编）。

## 已知边界（M1）
- 不实现广告/水印清洗与元信息摘除（属后续文本清洗阶段）；脏文本按原样保留。
- PDF 当前用 Chrome/Edge headless 渲染（环境无 typst CLI）；Typst 源已生成，装 typst 即用。
- 竖排/双语为文档级 CSS 开关；复杂注音/双栏为启发式。

## M2 Phase B：Tauri Studio（`crates/abf-studio-core` + `studio/`）

- **abf-studio-core**（无 UI 服务层，零 tauri 依赖，6 项单测）
  - DTO：`BookAst` / `ChapterDto` / `BlockDto`（由 `abf-ir::Book` 序列化）、`BuildOptions`、
    `BuildReportDto`、`AssetsReportDto`、`VisualPreviewDto`、`PreflightReport`、`DiffPart`。
  - 9 个命令：`ingest_book`、`build_from_input`、`build_from_bookfile`、`build_from_ast`、
    `plan_assets`、`visual_preview`、`render_preview_html`、`preflight`、`diff_text`。
  - `preflight` 十项体检（空书/元信息/U+FFFD/空章/超长段/标题层级/CJK 半角标点/许可红线和
    tier）；`diff_text` 为字符级 LCS，输出 `equal|insert|delete` 供 Git 风格审校台消费。
  - 该 crate 由根 workspace 统一管理；`studio/src-tauri` 用独立 `[workspace]` 并已被根
    `exclude`，故 `cargo test --workspace` 不会拉入 Tauri 重依赖。
- **studio/（React + TS + Vite）**：Quick 3 步向导、Studio 三栏（大纲树 / 多端预览 / Diff +
  Preflight）；`src/ipc.ts` 在 Tauri 环境走 `@tauri-apps/api`，浏览器环境回退内置 mock；
  `npm run build`（tsc + vite）与 `npm test`（vitest 13 例）均通过。详见 `STUDIO.md`。
- **M2 边界**：ONNX 端侧模型、LLM Skills、WASM 插件延后至 M3–M4，本阶段不引入。

## M3：精校 · 审校 · 编辑部技能 · 体检 · MCP

设计铁律贯穿 M3：**底层 Rust 确定性管线永远在线、零幻觉；上层 LLM/Skill 只产出结构化
指令（JSON Patch / 结构化 Schema），绝不直写原文、绝不直出 HTML**。所有 LLM 输出先经
`abf-proofread::firewall` 的幻觉防火墙（HTML 特征探测 + Levenshtein 编辑比 + bigram 语义
相似度 + 增长比），超阈值即降级待人工审校或被拒绝。

- **abf-proofread（四层漏斗精校引擎）**
  - 数据模型：`ProofPatch`（`Review` 替换 / `Strip` 剥离，带 `span`、`original`、
    `replacement`、`level`、`reason`、`confidence`、`status`），`ProofreadReport` 汇总
    `ProofreadStats.{by_level,total,scanned_bytes,protected_bytes}`；`apply(&AuthorSource)`
    仅合成 **已采纳** 补丁 → 新文本（原文不变，经 `abf-ir::Overlay`）。
  - L1 `cleaning`：整行 NFC 归一化（分解序列合并）+ 隐形/零宽/控制符剥离 + Mojibake 反解。
  - L2 `dictionary`：离线词典统计匹配——成语错字、叠字、叠标点、ABAB 叠词、
    专有名词一致性（Levenshtein=1 且首字同）。
  - L3 `model`：`LocalModel` trait + `NoopLocalModel`（端侧轻量纠错模型挂载点）。
  - L4 `llm`：`LlmProvider`/`LlmRouter` 双模型分级路由（`Light` 初筛 + `Flagship` 深度，
    `escalate_below` 阈值升级），`sliding_windows` 滑动窗口切片 + `build_glossary` 动态
    术语表 + `parse_patch_json` 强制 JSON Patch；默认 **按需触发**（`enable_l4=false`）。
  - `ProofreadEngine::run(&AuthorSource, &cfg, Option<&dyn LocalModel>, Option<&LlmRouter>)`；
    `ProofreadConfig::parse_levels("L1,L2,…")` 由 `[proofread]` 段组装。
  - `ReviewConsole` + `diff_lines`/`unified_diff`：Git 风格统一 diff 审校台，支持
    accept/reject/revert/accept_all/reject_all/strip_all 逐条或多条回滚/剥离。
- **abf-skills（Editorial Skills 引擎）**
  - `SKILL.md` = YAML frontmatter（`name`/`domain`/`requires`/`output_schema`）+ Markdown
    规范正文；`parse_skill_md` 解析，`Skill::prompt_for` 渲染注入。
  - `Schema` 递归校验器（Object/Array/String/Number/Bool/Any，含必填与 `forbid` 禁字段）；
    内置 schema：`art-direction`（产出 `VisualStyleSheet`）、`semantic-chapter`、
    `format-normalizer`；`firewall_check` 复用精校同一 HTML 判据，拦截直写原文/直出 HTML。
  - `SkillEngine::apply(name, llm_json) -> SkillOutput`：Schema 校验 + 防火墙双层把关后，
    只回结构化 `Value`；`style_sheet_from_output` 把美指 Skill 输出转回 `VisualStyleSheet`，
    与 M2 确定性 `StyleSheetProvider` 共用同一输出契约。
- **abf-preflight（出版前体检中心 · Diagnostic & Fix Bus）**
  - `Diagnostic{severity,code,message,location{doc,span,node},auto_fixable,suggested_fixes}`，
    code 覆盖 `EmptyBook/MissingTitle/EmptyChapter/HeadingSkip/EncodingReplacement/
    HalfwidthPunct/LongParagraph/LicenseTier/ProofreadResidual`。
  - `PreflightCenter::run(&Book,&opts) -> GateReport`（`GateSummary` + `ready = errors==0`）；
    `FixBus::plan/auto_applicable`（risk=low 可自动修）。**绿灯全亮（error 归零）才签发**。
- **abf-mcp（MCP Server）**
  - stdio 换行分隔的 JSON-RPC 2.0：`initialize`（protocolVersion `2024-11-05`）/`ping`/
    `tools/list`/`tools/call`，notification 无 id 不回包。工具：`proofread`/`preflight`/
    `run_skill`/`list_skills`/`diff_review`/`info`/`build`，供外部 AI Agent 直接调用底层
    确定性能力。
- **CLI 扩展**：`abf proofread <input> [--levels L1,L2] [--terms …] [--l4] [--out diff]`、
  `abf preflight <input> [--commercial]`（红门返回非零）、`abf skills`、
  `abf run-skill <name> --json <file>`、`abf diff <original> <revised>`。
- **Bookfile `[proofread]` 段**：`levels = ["L1","L2"]`（∈L1..L4 校验）、`terms`（专名表）、
  `protect_regions`（poetry/code/ascii_table）、`l4`（默认关闭）。

### M3 自测
- `cargo test --workspace`：累计 166 passed（abf-proofread 23 / abf-skills 9 /
  abf-preflight 9 等），0 failed。
- `cargo bench -p abf-proofread`：600KB 文本 L1+L2 精校 ~70ms；`-p abf-pipeline` 百万字
  TXT→EPUB ~39ms（均远优于目标）。
- 端到端冒烟：`abf proofread` 检出 BOM U+FEFF / 零宽 U+200B 并给出统一 diff；
  `abf preflight` 对半角标点给自动修复建议且绿灯签发；`abf run-skill art-direction`
  回结构化 StyleSheet，注入 `html` 字段被幻觉防火墙拦截；`abf-mcp` 完成
  initialize/tools/list/tools/call（proofread）往返。

## M3.5 产品化接线（P1–P4）

把「引擎有、产品无」的死配置逐项接通，四个阶段各自全量验证后原子提交：

- **P1 引擎层接线**：`abf-preflight::FixBus::apply`（`normalize_punct` 低风险修复 +
  `preflight_auto_fix`）、`inject_typography` 开关生效、`protect_regions` 类别
  （code/ascii_table/poetry）自动探测并入受保护区、双语内容模型 `Block.translation`
  （`abf-ingest::pair_bilingual` 段对 + 导出 `.abf-translation`）。
- **P2 Studio 产品化**：`proofread_text` / `apply_proof_patches` / `preflight_auto_fix` /
  `search_replace` 四个编辑命令与前端接线；浏览器 mock 与引擎同构。
- **P3 注释与元数据**：「注：」块 → EPUB `epub:type="footnote"` + noteref 双向跳转
  （章末聚合注释区）；`Bookfile [book]` 扩展元数据（description/subtitle/isbn/publisher/
  publish_date/rights/subject/series_*）→ OPF（dc:description/subject/belongs-to-collection）
  与 `render_colophon` 标准版权页（`[export] colophon` 开关）；Studio 设置表单为单一数据源；
  内嵌示例书稿（`ingest_sample` + `samples/*.txt`）；输出目录解析到用户「文档」目录。
- **P4 品类模板包与诗行组**：`abf-layout::templates::Category`（novel/textbook/poetry/
  academic/children）声明式 `TemplateBundle`——令牌覆盖（字号比例/行距/缩进）与品类专属
  块样式叠加在预设之上（诗集诗行居中、教材章标题色条、学术紧凑、童书大字号）；
  `BlockKind::Verse` 诗行组（TXT 短行成组启发式 + EPUB `<br/>` 多行段落），摄取即识别、
  精校自动保护、导出按行渲染；扉页（`[style] title_page`，诗集/童书默认开，spine 首项
  不列目录）；`[style] category` + `abf convert --category` + `abf templates` +
  Studio 品类选择器；编译后样式指纹纳入增量缓存，切换品类不命中旧缓存。

### M3.5 自测
- `cargo test --workspace`：206 passed / 0 failed；`cargo clippy --workspace --all-targets` 0 警告。
- 前端：`npx tsc --noEmit` 0 错误；`npx vitest run` 19 passed；`npm run build` 通过。
- 端到端（真机 exe，`tools/capture-window.ps1` 驱动）：示例自动载入 → 四层校对补丁 →
  印前预检 100% 签发 → 命令面板检索替换 → 同源预览（品类样式 + 扉页）→ 一键锻造
  输出 `文档/AutoBookForge`（EPUB 解包核验 OPF 元数据 / 版权页 / 诗行按行 / 品类 CSS）。
- 桌面交付：`tools/package-studio.ps1` → `dist/AutoBookForge-Studio-*-win-x64.zip`
  （exe + WebView2Loader.dll，已规范化完整性标签，包内 README 含低完整性目录的自救说明）。

## M3.6 PRD v2.0 续作：模板矩阵 · 语义块 · 交付闭环 · 书稿体检 BI

按 `autobookforge Product Requirements Document (PRD v2.0).md` 继续推进，四个阶段各自验证后原子提交：

- **P1 40+ 精排模板矩阵（#01 / §4）**：`abf-layout::templates` 内置 40 套 `TemplateDef`
  （4 大家族：严肃文学与经典 10 / 历史人文与学术 10 / 类型小说与轻阅读 12 / 实用教材与技术 8），
  声明式令牌覆盖扩展字体与配色；`[style] template` 优先于 `category`；`abf templates [--family]`、
  `abf convert --template/-t`；Studio 设置「精排模板（40 套）」按家族分组选择器。
- **P2 语义块组件（#03 / #05）**：`BlockKind` 新增 `Dialogue / StageDirection / Exercise /
  KnowledgeBox / Sidebar`；TXT 摄取识别 `【舞台】/【习题】/【例题】/【知识点】/【旁注】…` 标签与
  连续 ≥3 行「角色：台词」对白组（诗行启发式同步收紧，含冒号不入诗、自由体需 ≥4 行）；
  HTML / Typst / Studio 书页各自渲染；内嵌示例《山行讲义》（kewen）。
- **P3 交付闭环（#27 / #29 / #30 / #32 / #33 / #36）**：`abf-export` 新增 `channel`（6 个发行渠道
  预设 + 元数据合规检查 + OPF 元数据注入）、`a11y`（EAA / WCAG 2.1 规则引擎 + 对比度计算 +
  Markdown 报告）、`review`（自包含审阅交付包 HTML）；`abf-project::history` 导出历史 +
  `.abf-snapshots/<hash>/` 不可变快照与回滚；pipeline 试读样章切片（前 N 章 + 试读尾页）；
  CLI `abf channels / channel-check / a11y / review / history / rollback`；Studio 设置新增
  渠道与试读样章，预检「导出无障碍报告」、校对「导出审阅包」。
- **P4 书稿体检 BI（#40 / #42）**：新增 crate `abf-bi`（确定性统计：章节字数/段数/对白占比/
  平均句长/可读性、重复段落检测、非侵入式结构建议与节奏评语、Markdown 报告）；CLI `abf bi`；
  Studio 总览「书稿体检 BI」卡片。

### M3.6 自测
- `cargo test --workspace`：236 passed / 0 failed；`cargo clippy --workspace --all-targets` 0 警告。
- 前端：`npx tsc --noEmit` 0 错误；`npx vitest run` 19 passed；`npm run build` 通过。
- CLI 冒烟：`abf templates --family genre`（12 套）；`abf convert -t iwanami-vertical`；
  `abf convert samples/shanxing-jiangyi.txt -t textbook-exercises`（EPUB 含 5×dialogue / 3×exercise /
  2×knowledge / 1×stage-direction / 1×sidebar）；`abf channels` / `abf a11y` / `abf review`（含批注）/
  Bookfile 构建含 channel+sample 写入 `.abf-history.json` 与 `.abf-snapshots/`；`abf bi`。

## M3.7 PRD v2.0 续作（二）：结构编辑 · 学术引用 · 宣发物料 · 批量与兼容矩阵

- **可视化结构编辑（#08）**：`abf-studio-core::structure_edit(ast, op)` 支持 `Move / Merge /
  Split / Rename`（返回新 AST、重算字数与块数、拆分标题加「（续）」、id 唯一）；Tauri 命令
  `structure_edit`；Studio 排版工作室大纲树悬停操作条（上移 / 下移 / 行内重命名 / 与下一章合并 /
  拆分）+ 拖拽重排。
- **学术引用（#04 子集）**：`abf-layout::cite` —— `parse_bibtex`（article / book /
  inproceedings / thesis / techreport / misc，嵌套花括号与引号值）、`format_reference`
  （GB/T 7714 风格）、`apply_citations`（`[@key]` / `[@key1; @key2]` 按首次出现编号为
  `[1]` / `[1,2]`，缺失键 `[?key]`，书末追加「参考文献」章）；`[assets] bibliography`；
  CLI `abf bib <file>` 与 `convert --bib`。
- **宣发物料五件套（#21）**：`abf-visual::promo` —— 复用封面视觉变量确定性生成电商主图
  800×800、详情长图 800×2000、社媒分享 1200×630、有声书方图 1200×1200、Banner 1200×400；
  pipeline `emit_artwork` 时输出 `promo/*.svg`；CLI `abf promo`。
- **批量构建（#38）与阅读器兼容矩阵（#25）**：CLI `abf batch <Bookfile 或目录…>`
  （发现 Bookfile、逐本构建、汇总成功/失败，失败退出码 2）；`abf-preflight::compat`
  版式特性 × 5 个阅读器（Kindle / Apple Books / 微信读书 / 京东读书 / 掌阅）矩阵，
  CLI `abf compat <input> [--vertical] [-t 模板]`；`tools/ci/books.yml.example` 提供
  GitHub Actions 批量出包模板。

### M3.7 自测
- `cargo test --workspace`：247 passed / 0 failed；`cargo clippy --workspace --all-targets` 0 警告。
- 前端：`tsc --noEmit` 0 错误；`vitest run` 19 passed；`npm run build` 通过。
- CLI 冒烟：`abf bib` / `convert --bib`（正文 `方法见 [1]，另见 [2,1]。` + 参考文献章）、
  `abf promo`（5 个 SVG）、`abf batch`（1 成功 / 0 失败）、`abf compat`（3 特性 × 5 阅读器，
  14 通过 / 1 警告）。

## 整本 EPUB 的离线审阅轮次

要对某一版 EPUB 给出整轮审阅意见，见 [离线审阅指南](OFFLINE-REVIEW.md)（`abf review-round`）。下面的 `abf review` 则用于审阅 HTML 的逐条批注，两条流程不混用。

## 离线审阅反馈：核对版次，不改原稿

1. 生成新的审阅 HTML，保留终端 JSON 返回的 `blake3`。HTML 可以离线打开；点击批注总览中的编号可跳到正文并原路返回。
   `abf review chapter.md --levels L1,L2 --out review.html --json`
2. 审阅人将批注编号与意见写入 `returned.json`（下例的摘要须替换为实际回执值）：

   ```json
   [1, "<原回执 blake3>", [[1, "request_change"], [2, "needs_discussion"]]]
   ```

   第一项是格式版本；每条意见由可见的批注编号和固定用语组成：`request_change`（建议修改）、`needs_discussion`（需要讨论）、`no_objection`（无异议）。可只反馈部分批注。
3. 用原稿、原 HTML、原样的 `--levels` 和原回执核对：

   ```powershell
   abf review chapter.md --levels L1,L2 --feedback returned.json --package review.html --package-blake3 '<原回执 blake3>'
   ```

   成功后只在终端显示逐条意见与数量。若原稿字节、选项、HTML、工具渲染结果或意见绑定的摘要不一致，或编号重复/不存在，命令会拒绝。旧版未绑定输入的 HTML 请重新导出。本命令不修改原稿、不应用建议、不验证审阅人身份，也不表示同意出版。

## 恢复旧版导出到新目录（Windows 本地 NTFS）

在导出历史中选中旧版的完整快照 ID，然后先只读检查，保留返回的 `snapshot_blake3`。旧版文件与当前文件可能不同；这一步不会替换当前文件。

```powershell
abf history output --inspect-snapshot '<完整快照 ID>'
abf history output --inspect-snapshot '<完整快照 ID>' --snapshot-blake3 '<刚才的 snapshot_blake3>' --recover-to '.\recovered-old'
```

恢复目标须位于当前导出目录之外，父目录已存在，而目标目录尚不存在。请选用自己信任的本地目录，恢复时不要让其他程序同时编辑该目录和归档。检查通过后会在新目录放入已登记的旧版产物；不会改动当前导出、旧归档或历史，也不会发布。摘要只验证这次读到的归档与此前核对的字节一致，不证明历史来源或出版批准。不要用会覆盖文件的旧 `rollback` 命令来做对照。
