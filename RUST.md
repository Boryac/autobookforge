# AutoBookForge · Rust 核心编译管线（M1 + M2）

> Item #19（M1）/ Item #21（M2）。M1：确定性、零 AI 的 TXT/MD/EPUB → Book IR →
> EPUB 3.3 / PDF 编译管线。M2 Phase A：在管线之上叠加完整视觉能力（美术指导 + 全套
> 外壳组件 + 位图精加工）与 Asset Registry 三级视觉成本路由。
> ONNX 端侧模型 / LLM Skills / WASM 插件 / Tauri Studio 留 M3-M4，本仓库不含。

## Workspace（9 crate）

```
crates/
├── abf-ir       # Book IR：双层隔离 + Span + Overlay + Undo/Redo + blake3 指纹
├── abf-project  # Bookfile.toml schema/解析/校验 + EditSession + 增量缓存
├── abf-ingest   # TXT/MD 摄取、编码探测、结构重建、EPUB 方言归一化
├── abf-layout   # Design Tokens + Safe CSS Subset + CJK/竖排/注音/双语
├── abf-visual   # 美术指导(Visual Style Sheet) + 封面/卷首/章头/分隔/尾花 SVG + 位图精加工
├── abf-export   # EPUB 3.3（Reflowable）+ Typst/浏览器 PDF
├── abf-assets   # 资产登记 + 三级视觉成本路由(L0/L1/L2) + 资产源/许可红线 + 博物馆 CC0
├── abf-pipeline # 编排 ingest→layout→visual→export + Blake3 增量缓存（含视觉资产输出）
└── abf-cli      # Headless CLI：build / convert / info / visual / assets / clean
```

依赖：serde/toml/thiserror、encoding_rs（编码）、regex（章节）、zip+quick-xml（EPUB）、
blake3（指纹）、clap（CLI）、criterion（基线）。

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

## Bookfile.toml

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

[[chapters]]
source = "txt/ch01.txt"
title = "第一章"
```

## 构建 / 测试 / 基线

```bash
cargo build --workspace
cargo test  --workspace          # 累计 119 passed（M1 86 + M2 Phase A 33）
cargo test  -p abf-studio-core   # Phase B 服务层 6 passed（独立于 Tauri）
cargo clippy --workspace --all-targets
cargo bench -p abf-pipeline      # 百万字 TXT→EPUB：~74ms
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
