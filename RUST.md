# AutoBookForge · Rust 核心编译管线（M1 + M2 + M3 + M4）

> Item #19（M1）/ #21（M2）/ M3 / #25（M4）。M1：确定性、零 AI 的 TXT/MD/EPUB → Book IR →
> EPUB 3.3 / PDF 编译管线。M2 Phase A：在管线之上叠加完整视觉能力（美术指导 + 全套
> 外壳组件 + 位图精加工）与 Asset Registry 三级视觉成本路由。M3：四层漏斗精校引擎
> （abf-proofread）+ 出版前体检中心（abf-preflight）+ Editorial Skills 引擎（abf-skills）
> + MCP Server（abf-mcp）。M4：WASM/Rhai 插件市场（abf-plugins）+ 社区 Editorial Skills
> 仓库（abf-skillreg）+ 无障碍合规认证套件（abf-a11y）+ GitHub Action 上架流水线；
> ONNX 端侧模型仍留后续。始终坚持「AI 不得直写原文 / 直出 HTML」的铁律：
> Skill 只输出经 Schema 校验与幻觉防火墙放行的结构化指令，交由底层确定性管线执行。

## Workspace（16 crate）

```
crates/
├── abf-ir        # Book IR：双层隔离 + Span + Overlay + Undo/Redo + blake3 指纹
├── abf-project   # Bookfile.toml schema/解析/校验 + EditSession + 增量缓存
├── abf-ingest    # TXT/MD 摄取、编码探测、结构重建、EPUB 方言归一化
├── abf-layout    # Design Tokens + Safe CSS Subset + CJK/竖排/注音/双语
├── abf-visual    # 美术指导(Visual Style Sheet) + 封面/卷首/章头/分隔/尾花 SVG + 位图精加工
├── abf-export    # EPUB 3.3（Reflowable）+ Typst/浏览器 PDF + 可达性发现元数据
├── abf-assets    # 资产登记 + 三级视觉成本路由(L0/L1/L2) + 资产源/许可红线 + 博物馆 CC0
├── abf-pipeline  # 编排 ingest→layout→visual→export + Blake3 增量缓存（含视觉资产输出）
├── abf-proofread # M3 四层漏斗精校（L1 清洗 / L2 词典统计 / L3 端侧模型 / L4 LLM 分级路由）+ 幻觉防火墙 + Git 风格 Diff 审校台
├── abf-preflight # M3 出版前体检中心：Diagnostic & Fix Bus，error 归零才签发
├── abf-skills    # M3 Editorial Skills 引擎：SKILL.md 声明式技能 + Schema 校验 + 幻觉防火墙
├── abf-mcp       # M3 MCP Server（stdio JSON-RPC 2.0），供外部 AI Agent 调用
├── abf-plugins   # M4 插件市场：WASM/Rhai 插件包格式 + 沙箱权限 + 市场索引 + 许可自动嵌入
├── abf-skillreg  # M4 社区技能仓库：技能包标准 + 双闸门校验 + 提交/审核状态机 + 索引
├── abf-a11y      # M4 无障碍合规：EPUB A11y 1.1 / EAA / WCAG 2.1 规则引擎 + 可归档报告
└── abf-cli       # Headless CLI：build/convert/info/visual/assets/proofread/preflight/skills/run-skill/diff/clean + M4 plugin/skills-repo/a11y/ci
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

## M4：插件市场 · 社区技能 · 无障碍 · CI 上架

M4 契约见 `DESIGN.md`。铁律不变：底层确定性管线永远在线；Editorial Skills 经
「Schema + 幻觉防火墙」双闸门，绝不直写原文 / 直出 HTML。依赖方向单向，无环。

- **abf-plugins（WASM/Rhai 插件市场 · 声明式治理）**
  - 包格式：ZIP（`plugin.toml` + `<entry>.wasm|.rhai` + `LICENSE`），`LICENSE` 强制自动嵌入。
  - `PluginManifest`（id/version/kind/entry/license/permissions）解析 + 语义校验（semver、反向域名、扩展名匹配）。
  - `SandboxPolicy::marketplace()` 默认拒绝网络/子进程/env，内存 64MB / CPU 1s、路径限定；`Sandbox::authorize(Operation)` 逐操作鉴权。
  - 许可：SPDX 映射复用 `abf-assets::sources::License`；`PluginLicensePolicy` 执行 NC/专有黑名单；`ThirdPartyNotices` 自动汇总 `NOTICE`。
  - `PluginIndex`（`index.json`）+ 版本解析 + `install` 三重闸门（校验和→结构→许可/沙箱）。
  - **当前为权限策略层**（`SandboxPolicy` 裁定 + 操作鉴权，插件只做静态校验/分发/审计，**无 wasmtime/rhai 运行时依赖**）；WASM/Rhai 执行引擎为后续阶段，**当前尚不可执行插件**；执行期字节码沙箱留后续 milestone。
- **abf-skillreg（社区 Editorial Skills 仓库）**
  - 技能包：`pack.toml` + `SKILL.md` + 可选 `schema.json` + `fixtures/*.json` + `LICENSE`。
  - `validate_pack`：复用 `abf-skills` 的 `parse_skill_md`/`schema_for`/`firewall_check` 双闸门；支持 JSON 化自定义 Schema（object/array/string/number/bool/any）。
  - `SubmissionState` 状态机（Draft→Submitted→InReview→ChangesRequested/Approved→Published/Rejected，带守卫与留痕）+ `ReviewChecklist`；`CommunityIndex` 检索 + 校验和校验。
  - 示例：`skills/examples/art-direction-plus/`。
- **abf-a11y（无障碍合规认证套件）**
  - 规则：WCAG 1.4.3 对比度**实算**、1.3.1 标题层级、1.1.1 图片 alt、2.4.2 页面标题、3.1.1 语言、EPUB 阅读顺序/导航、EPUB A11y 1.1 发现元数据、3.1.2 局部语言（人工）。
  - `EpubProbe` 解包 `.epub` 抽取事实；`A11yReport` 逐标准（EPUB A11y 1.1 / EAA / WCAG 2.1）判定，输出 JSON + 可归档 Markdown（内容指纹替代时间戳）。
  - `abf-export` 新增 `AccessibilityMetadata` 并在 OPF 注入 `schema:accessMode`/`accessibilityFeature`/`accessibilitySummary`/`dcterms:conformsTo`；pipeline 自动携带。
- **GitHub Action + 上架包**
  - `.github/workflows/abf-ci.yml`：push / pull_request 触发 → build → test → clippy(-D warnings) → cargo deny（`deny.toml`）→ `abf ci`（Preflight 红门 + build + a11y + 上架包）→ 上传 artifact。
  - `abf ci --bookfile … --out dist`：产出 `dist/{*.epub, cover.svg, a11y-report.md/.json, NOTICE, manifest.json}` 并打包 ZIP。示例 `examples/m4-demo/`。
- **CLI 扩展**：`abf plugin market|list|inspect|verify|install`、`abf skills-repo validate|index|review`、
  `abf a11y <epub|txt|md> [--preset] [--level A|AA|AAA] [--out]`、`abf ci --bookfile --out`。

### M4 自测
- `cargo test --workspace` 全绿（新增 abf-plugins 17 / abf-skillreg 11 / abf-a11y 14 等），0 failed。
- `cargo clippy --workspace --all-targets` 零警告。
- 端到端：`abf plugin install com.autobookforge.artpack` 过三重闸门；
  `abf skills-repo review skills/examples/art-direction-plus` 完成双闸门并发布；
  `abf ci --bookfile examples/m4-demo/Bookfile.toml --out dist` Preflight 绿灯、a11y 100%、产出上架包。
- GitHub Action 运行需在远端 CI 验证（本机无法执行云端 runner）；`cargo deny` 依赖工具安装。

