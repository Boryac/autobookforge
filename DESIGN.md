# autobookforge 架构与产品设计文档（DESIGN.md）

> 定位：面向出版/编辑领域的**大厂级重型桌面出版工作台**，Rust 确定性编译管线为底座，Tauri 工作台为前端，目标 **10 万 Star + 高 Fork 生态**。本文为可直接指导研发落地的完整架构与产品设计文档。

---

## 〇、产品形态与技术栈锁定

| 维度 | 决策 |
|---|---|
| GUI | **Tauri + TypeScript/React**（依赖现代 WebView 做多阅读器 CSS 仿真预览） |
| 语言 | **Rust Workspace**（确定性管线全 Rust，高性能） |
| 输出 | **EPUB 3.3（Reflowable + FXL）+ 印刷级 PDF（Typst 后端）+ Web 静态电子书**；MOBI/AZW3 改**可选外部插件桥接** |
| 交付 | **轻量化核心安装包 + 本地资产包管理器（Asset Registry，按需下载/离线导入）** |
| 扩展 | **双轨**：开发者用 WASM/Rhai 写插件；非开发者用 Markdown 写 Editorial Skills |
| 入口 | Quick Mode / Studio Mode / Headless CLI / MCP Server |

---

## 一、架构分层图

```
┌─────────────────────────────────────────────────────────────┐
│  交互层  Tauri Studio（React）                              │
│  Quick Mode · Studio Mode · Preflight 体检 · Diff 审校台     │
│  多端仿真预览（Kindle灰度/iPad双栏/手机窄屏/暗黑/超大字号）   │
├─────────────────────────────────────────────────────────────┤
│  编排层  Bookfile.toml · Command Pattern Undo/Redo           │
│          章节级增量编译缓存(Blake3) · Diagnostic & Fix Bus   │
├─────────────────────────────────────────────────────────────┤
│  编译管线（Rust，永远在线、毫秒级、零幻觉、离线可交付）       │
│  Ingestion → Book IR(AST) → Transform Passes → Layout/Render → Package │
├─────────────────────────────────────────────────────────────┤
│  引擎层  abf-ingest · abf-ir · abf-proofread · abf-layout   │
│          abf-visual · abf-assets · abf-export · abf-plugin  │
├─────────────────────────────────────────────────────────────┤
│  智能层（可选，接入 LLM 时激活，双轨解耦）                    │
│  abf-skills · LLM 适配 · 幻觉防火墙 · 美指 Skill             │
│  仅产出结构化指令，经 Schema 校验后交底层引擎执行             │
└─────────────────────────────────────────────────────────────┘
```

**双层解耦铁律**：
- **底层（Rust 确定性编译管线）**：永远在线、毫秒级、零幻觉、离线独立交付出版级成品。**禁止**把确定性操作（分章、目录、标点、字体配置）包装成 Skills。
- **上层（Declarative Editorial Skills）**：仅在接入 LLM 时激活。Skill **绝不允许直接改写原文或生成最终 HTML**，只能输出结构化指令（`Bookfile.toml` 配置建议、Book IR 语义标注、LSP 风格校对 Patch、Visual Style Sheet），经 Schema 校验 + 幻觉防火墙后交底层引擎执行。

---

## 二、Rust Workspace Crate 职责表

| Crate | 职责 |
|---|---|
| `abf-project` | `Bookfile.toml` 声明式工程管理；Command Pattern Undo/Redo；基于 Blake3 内容哈希的章节级增量编译缓存 |
| `abf-ingest` | 脏数据摄取层：TXT/DOCX/Markdown/HTML/EPUB/PDF 文本层解析、编码探测、启发式结构重建；**私有方言归一化（Dialect Adapters）、Mojibake 反向修复、存量书二次重排（Re-typeset）** |
| `abf-ir` | **双层隔离 Book IR**：Author Source Layer（只读锚点+Span）+ Editorial Overlay Layer（AI 建议，带 status，可审校/回滚/剥离） |
| `abf-proofread` | **四层漏斗精校引擎**：L1 确定性清洗 / L2 离线词典统计 / L3 端侧轻量模型 / L4 云端 LLM 增强（**分级路由**）+ 幻觉防火墙 |
| `abf-layout` | 基于 Design Tokens 的样式编译引擎：CJK 排印、竖排/纵中横、注音、双语对照、特种文体块；**Safe CSS Subset 白名单** |
| `abf-visual` | **全书视觉装帧引擎**（原 abf-cover 升级）：封面、卷首过渡页插画、章节头图、场景分隔纹样、章末尾花；美术指导、矢量化、自适应融合、全规格派生 |
| `abf-assets` | 字体与媒体资产管线：子集化、摇树优化、隐私剥离、墨水屏对比度检测；**Rust 图像精加工管线（vtracer 矢量化等）** |
| `abf-export` | EPUB 3.3 + Typst PDF + Web 导出器 |
| `abf-plugin` | WASM/Rhai 插件扩展体系（开发者轨） |
| `abf-skills` | Editorial Skills 引擎（Markdown 声明式，非开发者轨）+ Schema 校验 + 幻觉防火墙 |

---

## 三、核心数据结构

### 3.1 Book IR（双层隔离）

```
BookIR
├── Author Source Layer（作者原文层，只读锚点）
│   └── Node { kind, text, span(start,end,doc_id), children }
│       # span 精确指向源文件偏移；禁止 AI 静默篡改原文
├── Editorial Overlay Layer（编校叠加层）
│   └── OverlayItem {
│         id, type: chapter_break|title|semantic_tag|editor_note|visual_suggestion,
│         span_ref, content, status: proposed|accepted|rejected,
│         source: skill_id|llm|manual, confidence
│       }
│       # 可审校、可回滚、可一键剥离
└── Document Feature Profile（文档特征画像）
    └── { has_footnotes, has_quotes, has_illustrations, has_glossary, ... }
        # 驱动 Transform Pass 的 Zero-Cost No-Op
```

### 3.2 Bookfile.toml（声明式工程规范，可 Git 版本控制）

```toml
[book]
title = "..."
language = "zh-CN"
series = { id, volume, belongs_to_collection }

[ingest]
source = "chapters/*.txt"
encoding = "auto"          # encoding_rs 探测
structure = "auto"
dialect = "auto"           # 私有方言归一化（duokan/kindle/calibre）

[proofread]
levels = ["L1","L2","L3","L4"]
terms = ["专有名词表"]
protect_regions = ["poetry","code","ascii_table"]

[layout]
style = "modern"
cjk = { line_break: "strict", vertical_rl: false }
css_safe_subset = true     # 仅用阅读器安全 CSS 白名单

[visual]
art_direction = "auto"     # 美指 Skill 生成 Visual Style Sheet
cost_route = "L0"          # L0/L1/L2 三级视觉成本路由
cover = { grid:"3x3", typography:"serif", motif:"ink", palette:"ink_gold" }

[export]
targets = ["epub3", "typst_pdf", "web"]
epub = { reflowable: true, fixed_layout: false }

[preflight]
gates = ["epubcheck", "accessibility", "contrast", "ink_screen", "license"]
```

### 3.3 SKILL.md（Editorial Skills 声明式规范）

```markdown
---
name: art-direction
domain: 出版/编辑/美指
requires: llm
output_schema: visual_style_sheet
---
# 领域规范
- 仅输出 Visual Style Sheet（媒介风格/主色板/留白比例/负面提示词），不得生成最终图片或 HTML。
# Few-shot
[示例输入 → 期望输出结构]
# 输出 Schema（严格）
{ "style_sheet": { "medium":"ink", "palette":[...], "whitespace":0.3, "negative_prompt":"..." } }
```

**约束**：Skill 输出必须过 Schema 校验；幻觉防火墙在 Rust 端做 Levenshtein + 语义漂移校验，超阈值自动降级为人工待审。

### 3.4 Diagnostic 协议（统一诊断与修复总线）

```
Diagnostic {
  severity: error | warning | info,
  code: "MissingChapter" | "MissingAlt" | "ContrastFail" | "LicenseNC" | "SafeCssViolation" | ...,
  location: { doc, span, node },
  auto_fixable: bool,
  suggested_fixes: [ { action, params, risk } ]
}
```
汇总至 Studio **Preflight Center**，**绿灯全亮即签发**。

### 3.5 Visual Style Sheet（全书美术指导，LLM 美指 Skill 产出）

```
VisualStyleSheet {
  medium: "ink" | "vintage" | "minimal" | ...,
  palette: [ { hex, role, contrast_ok } ],
  whitespace: 0.0-1.0,
  negative_prompt: "...",
  motif_hint: "..."
}
# 保证封面、头图、分隔纹样画风一致
```

---

## 四、编译管线（确定性，永远在线）

```
Ingestion → Book IR(AST) → Transform Passes → Layout/Render → Package
```
- **Ingestion**：多格式解析 + 编码探测 + 启发式结构重建 + **私有方言归一化**（`abf-ingest`）。
- **Book IR**：双层隔离，Source 只读 + Overlay 可审校（`abf-ir`）。
- **Transform Passes**：按 Feature Profile 做零成本跳过；分章/目录/标点/字体角色等确定性变换。
- **Layout/Render**：Design Tokens 样式编译；CJK/竖排/注音/双语/特种块；**Safe CSS Subset**（`abf-layout`）。
- **Package**：EPUB 3.3 / Typst PDF / Web 导出（`abf-export`）。

**流式分页纠偏**：Reflowable EPUB **不由生成器硬控分页**，改为注入精准 CSS 排印约束（`break-inside`、`orphans/widows`、`line-break: strict`）+ 多阅读器兼容降级矩阵。

---

## 五、四层漏斗精校引擎（abf-proofread）+ L4 分级路由

| 层 | 机制 | 费用 |
|---|---|---|
| L1 确定性清洗 | Unicode NFC、标点嵌套校验、隐形垃圾/零宽字符清理、**Mojibake 反向修复** | 零 |
| L2 离线词典与统计 | `aho-corasick` + `fst`、专有名词/人名一致性、高频冗余检测 | 零 |
| L3 端侧轻量模型 | `ort`/`candle` 可选加载本地开源中文纠错模型，零 API 费用高精度离线精校 | 零 |
| L4 云端 LLM 增强 | **分级路由** + 滑动窗口上下文切片 + 动态术语表注入 + 强制 JSON Patch 输出 + **幻觉防火墙**（Levenshtein + 语义漂移校验，超阈值降级人工待审） | 可选 |

**L4 分级路由（防翻车）**：
- **百万字长篇禁止默认全文直喂旗舰模型**。L1–L3 本地免费解决 90% 机械清洗与常规纠错；L4 **默认按需触发**（疑似异常段 / 章节首尾 / 用户划选区）。
- **双模型路由**：高性价比轻量模型做语义打标与初筛，**旗舰模型仅做深度精校与美术指导**。
- **铁律**：L1–L3 离线永远可用、零幻觉；L4 为增强，产出必须过 Schema + 幻觉防火墙，**不得直写原文**。

---

## 六、全书视觉装帧引擎（abf-visual，原 abf-cover 升级）

### 6.1 图片使用红线
- **禁止使用图片（功能性组件）**：注号角标、正文生僻字、页码必须保持**语义化文本**，确保放大不糊与无障碍可读。
- **支持图片与矢量装帧（氛围性组件）**：统一接管**封面、卷首过渡页插画、章节头图（Chapter Banner）、场景分隔纹样（Scene Divider）、章末尾花（Endpiece）**。

### 6.2 全书美术指导（Art Direction）
- 接入 LLM 时，先由**美指 Skill** 生成全书统一的 **Visual Style Sheet**（媒介风格、主色板、留白比例、负面提示词），保证封面、头图与分隔符画风一致。
- 导出封面 SVG 包装层时，**强制锁定等比缩放**（`preserveAspectRatio="xMidYMid meet"`），**禁止拉伸变形**。

### 6.3 Rust 图像精加工管线（abf-assets / abf-visual）
- **线稿/分隔符自动矢量化**：集成 Rust 原生 **`vtracer`**，将 AI 生成或本地导入的单色装饰图/墨线头图转为轻量 SVG，并将填充色替换为 CSS `currentColor`，实现**无限缩放**与**日间/夜间/护眼模式自动融入背景**。
- **彩色头图自适应融合**：自动执行**亮度转透明（Luminance-to-Alpha）**或**边缘羽化**，配合暗黑模式亮度压暗策略，**消灭电子书插图的"白底贴片感"**。

### 6.4 参数化矢量封面
- **正交组合**：`Grid × Typography × Motif × Palette`。
- **智能排印**：书名/副标题语义断点自动折行 + 字距拟合，杜绝溢出与孤字。
- **视觉自适应**：底图显著性检测（避主体寻留白）；主色提取 + **WCAG AA/AAA 对比度校验**（不达标自动叠加局部渐变遮罩 Scrim）。
- **全规格派生**：电子书（2:3）、有声书（1:1）、宣发图（16:9）、**纸质书全展开封面**（输入页数/纸张克重/装帧方式，自动算书脊厚度与出血线，输出带条形码占位符的印刷级 PDF）。

---

## 七、三级视觉成本路由 + 开源/公版离线资产体系（Asset Registry）

在 **Asset Registry** 中预置多套可离线调用的开源素材与算法引擎，既保证**无 AI 时的极高丰富度**，又在**有 AI 时把生图成本打到趋近于零**。

### 7.1 三级视觉成本路由（显式配置项 `cost_route`）

| 档位 | 策略 | 生图费用 |
|---|---|---|
| **L0 零生图费·智能策展档（推荐默认）** | 无 AI 时按体裁/配置从本地资产库与程序化引擎生成；有 AI 时仅消耗少量文本 Token 让 LLM 输出**意象关键词与色板**，自动检索**公版博物馆名画 / 开源纹样**或驱动算法生成全书头图 | **0** |
| **L1 混合省钱档** | 仅调 1 次图片 API 生成专属封面，其余头图/分隔纹样/尾花调用本地开源包，Rust 按封面主色板**自动统一重着色（Recolor）** | 1 次 |
| **L2 全量 AI 典藏档** | 支持轻装帧（4–6 张全书复用）或按卷/章定制生图；Studio 支持**单张局部 Regenerate** 或本地素材替换 | 按量 |

### 7.2 三类开源资产源接入与协议合规门禁

**（1）程序化矢量生成引擎（编译进 Rust/WASM，零磁盘膨胀、无限不重样）**
- 移植 **`shan-shui-inf`**（MIT）：按书名/章名种子**离线生成无限水墨山水横幅头图与封面底纹**。
- 集成 **`roughr`**（Rust 原生）：生成**手绘素描/排线风格**的边框、章头底框与分隔线。
- 实现 **`geo_pattern`** 算法（MIT 思想）：为技术/社科/科幻书籍**确定性生成无缝几何 SVG 纹理**。

**（2）预置开源矢量/装饰字体包（分体裁按需拉取）**
- **东方古风**：`enhaopang-dot/chinese-patterns`（MIT，78 个中国传统纹样 SVG）。
- **西洋经典**：`WelshPixie/vintageart` + Wikimedia Aldus Leaf / FreeSVG 花饰（CC0）；`IM Fell Flowers` / `Typographer Woodcut Initials` 装饰字体（复古花边与首字下沉）。
- **奇幻/科幻/网文**：`game-icons/icons`（CC BY 3.0，**引擎须在书籍版权页自动追加开源署名致谢以保证商用合规**）。
- **现代极简**：`Hero Patterns` / `Open Peeps`。
- **协议隔离红线**：如 `dososo/chinese-traditional-patterns` 等含 **CC BY-NC（非商用）** 条款的资源，必须在 Registry 元数据中强制标注 `license_scope = "non-commercial"`，**禁止打入默认商用发行包**，导出商用配置时由 **Preflight 拦截告警**。

**（3）免 Key 公版博物馆 CC0 艺术品接口**
- 对接 **Cleveland Museum of Art、Art Institute of Chicago**（支持 IIIF 按比例裁切）、**The Met**（v1 接口）及可选 **Smithsonian**。
- 仓库内置轻量级**精选公版索引 JSON**（含风格/主色调/纵横比标签），联网**免 Key 秒拉高清原图**并**沉淀至本地缓存**，二次使用完全离线。

---

## 八、abf-ingest 强化：私有方言归一化 + 存量书二次重排

### 8.1 私有方言解析器（Dialect Adapters）
兼容并归一化存量电子书中的非标写法，**解析阶段统一还原为纯净的 `Book IR` 语义节点**（如标准 `Footnote`、`SceneBreak`），**绝不原样透传旧 HTML/CSS 垃圾**：
- 多看注释：`duokan-footnote` / `duokan-footnote-content`
- KindleGen/KF8 遗留标签：`mbp:pagebreak`、`kindle:embed`、`kindle:pos:fid`、`filepos`、`<font face="_GBK">`
- 内联图片注号角标、独立末尾注释页（如 `zhujie.xhtml`）
- Calibre 生成的无语义类名（`.calibre1`~`N`）与占位图（`calibre-placeholder-gif`）

### 8.2 Mojibake 乱码反向修复
在 `abf-ingest` / L1 清洗中增加 **UTF-8 误按 Latin-1/Windows-1252 解码**的特征探测与**一键还原**。

### 8.3 存量书二次重排（Re-typeset）工作流
支持直接导入**已有精排 EPUB/AZW3/MOBI**，**无损保留目录、注释、插图与版权结构**，洗掉旧样式，**一键换装现代 Design Tokens 与 `abf-visual` 装帧套件**。

---

## 九、边界容错矩阵（全链路）

| 场景 | 策略 |
|---|---|
| **完全无分章** | 优先探测隐性分隔符降级为场景切换；无分隔符时按字数阈值（6000–8000 字）在自然段尾做**无感物理分片（Spine Chunking，单 XHTML < 250KB 防卡死）**，**绝不伪造假目录**；接入 LLM 时启用语义分章 Skill 推荐断点供人工确认 |
| **有分章无标题** | 离线自动切换**极简排印章头**（大号编号+留白+装饰线）；LLM 拟题 Skill 仅作可选增强，在 Overlay 层提供候选标题供点选 |
| **缺章/重章/乱序/防盗章** | 序号连续性校验抛 `MissingChapter` 告警（**严禁 AI 编造剧情**）；**多源补齐（Multi-source Patch）**缝合外部版本；按字数方差识别请假条/防盗乱码章，一键剔除或归档后记 |
| **要素空缺（无小注/引文/插图）** | 生成 Document Feature Profile，缺失要素对应 Pass **微秒级跳过（Zero-Cost No-Op）**；执行**资产与字体摇树优化**，全书无引文/注释时剔除对应字体子集与弹窗样式；纯白描长文做克制版面视觉呼吸补偿；默认关闭的 `editorial-annotator` Skill 可选生成带来源标记的 `[编者注]` |
| **段落重排与脏数据** | 启发式修复 PDF/OCR 硬换行与对话粘连；设**绝对保护区（`preserve_line_breaks`）**，严禁重排诗歌/歌词/剧本/代码块/ASCII 表格；清洗周期性页眉页脚页码、书源水印、未解码 HTML 实体；支持 OCR 形近误识与网文和谐词/拆字还原；**Mojibake 反向修复** |
| **存量书方言** | Dialect Adapters 归一化多看/Kindle/Calibre 私有标签与类名，还原纯净 Book IR 语义节点 |
| **完整出版结构** | 原生支持 Front Matter（封面/扉页/**结构化版权页 Colophon**/献词/序言/目录）、Body Matter（多级卷章）、Back Matter（后记/**可联动正文的术语/人物表 Glossary**/参考文献/封底）；正确写入 EPUB `landmarks` 的 `bodymatter` 锚点，首次打开直达正文 |
| **字体与缺字** | 打包前 `.notdef` 缺字预检 + Fallback 字体链；集成 Rust 字体子集化（`allsorts`/`harfbuzz`）；内置商用/开源字体指纹库，嵌入商用字体触发版权合规警示 |
| **特种内容** | 竖排（`vertical-rl` + 纵中横 `text-combine-upright`）、`<ruby>` 注音、双语对照、超宽表格转置/转 SVG、LaTeX 公式 MathML+SVG 双轨、聊天记录/游戏面板语义组件 |
| **图片与墨水屏** | 透明底深色线稿 PNG 在暗黑模式自动加衬底或反色；CMYK 强制转 sRGB；EXIF 物理旋转并剥离隐私；大图防 OOM 重采样；外链图片一键本地化；**16 级灰度墨水屏对比度检测** |
| **视觉装帧红线** | 功能性组件（注号/生僻字/页码）禁图保文本；氛围性组件（封面/头图/分隔纹样/尾花）统一接管 |
| **无障碍合规** | 内置 EPUB Accessibility 1.1 / 欧盟 EAA 检查（标题层级连续性、`alt` 缺失检测与多模态补全、`lang`/ARIA/无障碍元数据） |
| **书库元数据** | 完整系列丛书元数据（`belongs-to-collection`）+ 中英文排序键（`file-as`） |
| **千万字合集（Omnibus）** | 章节级增量构建；超体积/字数阈值自动分卷导出（维护系列编号与分卷封面） |

---

## 十、防翻车硬约束

### 10.1 L4 云端 LLM 分级路由
- 百万字长篇**禁止默认全文直喂旗舰模型**；L1–L3 本地免费解决 90% 机械清洗与常规纠错。
- L4 **默认按需触发**（疑似异常段/章节首尾/用户划选区），**双模型路由**（轻量模型初筛 + 旗舰模型深度精校与美术指导）。

### 10.2 真实阅读器 CSS 安全白名单（Safe CSS Subset）
- 排版输出**不得依赖仅在现代浏览器生效的实验性 CSS**。
- 建立针对 **Kindle KFX、Apple Books、微信读书、Kobo、多看**验证过的**安全样式子集**，并纳入**自动化兼容性矩阵扫描**。

---

## 十一、测试与质量门禁体系

1. **统一 Diagnostic & Fix Bus**：所有层级错误/告警汇总至 Preflight Center，`{ severity, code, location, auto_fixable, suggested_fixes }`，**绿灯全亮即签发**。
2. **硬核自动化门禁**：
   - EPUB 3.3 静态检查 + `epubcheck` 门禁。
   - **阅读器兼容性矩阵扫描**（含 Safe CSS Subset 验证）。
   - CI 无头浏览器视觉回归（SSIM/Pixelmatch）。
   - 摄取层模糊测试（`cargo-fuzz`，含方言归一化与 Mojibake 还原）。
   - **协议合规门禁**：CC BY-NC 资源商用拦截告警、开源署名自动追加校验。
   - 公开性能基线（`criterion.rs`，**目标百万字 TXT → EPUB < 1.5s**）。
3. **双层测试**：确定性管线单测 + 集成门禁；Skills 层 Schema 校验 + 幻觉防火墙回归。

---

## 十二、分阶段里程碑（按开源传播节奏）

| 阶段 | 内容 | 目标受众 |
|---|---|---|
| **M1** | `abf-ingest`（TXT/MD + **存量 EPUB 方言归一化**）→ 双层 `Book IR` → 确定性 `abf-layout`（含 **Safe CSS Subset**）→ **基础 `abf-visual`**（参数化排版 + **开源程序化/矢量资产**）→ `abf-export`（EPUB 3.3 + Typst PDF）+ `Bookfile.toml` + Headless CLI + Benchmark | 打透 Rust 与开发者社区 |
| **M2** | Tauri Studio 双模式工作台 + 多端仿真预览 + **完整 `abf-visual`** + **Asset Registry 三级路由** + 资产处理管线 | 打透创作者与数字阅读圈 |
| **M3** | 四层精校引擎（含 **L4 分级路由**）+ Git 风格 Diff 审校台 + Editorial Skills 引擎（含**美指 Skill**）+ Preflight 体检中心 + MCP Server | 打透 AI 出版工作流 |
| **M4** | WASM/Rhai 插件市场 + 社区 Editorial Skills 仓库 + GitHub Action + 无障碍合规认证套件 | 引爆高 Fork 生态 |

### M1 落地边界（防范围发散）—— MVP 验收锁定范围
- **M1 只做**：`abf-ingest`（含 TXT/MD + 存量 EPUB 方言归一化）→ 双层 `Book IR` → 确定性 `abf-layout`（含 Safe CSS Subset）→ **基础 `abf-visual`**（参数化排版 + 开源程序化/矢量资产）→ `abf-export`（EPUB 3.3 + Typst PDF）+ `Bookfile.toml` + Headless CLI + Benchmark。
- **M1 验收基准**：直接用**真实存量精排书**与**百万字脏 TXT**作为回归测试集，确保**无 AI 模式**下生成的 EPUB 3.3 与 PDF 在真实阅读器上的**视觉洁净度、注释交互与性能均全面超越传统精排样本**。
- **M1 明确不做（留待 M2–M4）**：GUI、ONNX 端侧模型、LLM Skills、WASM 插件。

---

## 十三、治理红线

- **确定性管线是底座**，永远在线、离线可交付；Skills/LLM 是增强，绝不替代确定性能力。
- **AI 不得直写原文/直出 HTML**：一切 AI 产出经 Overlay + Schema + 幻觉防火墙，人工审校后执行。
- **零伪造**：无分章不造假目录、缺章不编剧情、防盗章不臆造。
- **视觉红线**：功能性组件（注号/生僻字/页码）禁图保文本；氛围性组件统一接管；SVG 等比缩放禁拉伸。
- **协议红线**：CC BY-NC 资源不入商用包，Preflight 拦截；开源素材自动署名。
- **出版级门禁**：Preflight 绿灯全亮才签发；无障碍/对比度/墨水屏/兼容性/协议全过。

---

## 变更摘要（本次增量修改）

1. **`abf-cover` → `abf-visual`（全书视觉装帧引擎）**：明确图片使用红线（功能性组件禁图保文本、氛围性组件统一接管）；新增全书美术指导（美指 Skill → Visual Style Sheet、SVG `preserveAspectRatio` 锁定等比）；新增 Rust 图像精加工管线（`vtracer` 矢量化 + `currentColor`、Luminance-to-Alpha/边缘羽化自适应融合）。
2. **新增三级视觉成本路由 + 开源/公版离线资产体系**：L0/L1/L2 显式配置；三类资产源（程序化矢量引擎 shan-shui-inf/roughr/geo_pattern、分体裁开源矢量/装饰字体包含 CC BY-NC 协议隔离红线、免 Key 公版博物馆 CC0 接口 + 精选索引 + 本地缓存）。
3. **补强 `abf-ingest`**：私有方言解析器（多看/Kindle/Calibre 归一化为纯净 Book IR）、Mojibake 反向修复、存量书二次重排（Re-typeset）工作流。
4. **防翻车硬约束**：L4 云端 LLM 分级路由（禁百万字直喂旗舰、按需触发、双模型路由）；真实阅读器 CSS 安全白名单（Safe CSS Subset，Kindle KFX/Apple Books/微信读书/Kobo/多看，纳入兼容矩阵）。
5. **严控 M1 落地边界**：明确 M1 MVP 验收锁定范围与基准（真实存量精排书 + 百万字脏 TXT，无 AI 模式视觉/注释/性能全面超越传统精排样本）；GUI、ONNX、LLM Skills、WASM 插件明确留待 M2–M4。

---
**一句话**：autobookforge 按**大厂级重型桌面出版工作台**重构——**Rust 确定性编译管线为永远在线的底座**，**`abf-visual` 全书视觉装帧引擎 + 三级视觉成本路由 + 开源/公版离线资产体系**保证无 AI 高丰富度、有 AI 趋零生图费，**私有方言归一化 + 存量书二次重排**打通存量精排书，**L4 分级路由 + Safe CSS Subset** 防翻车，**M1 锁死 MVP 边界**，目标 10 万 Star 与高 Fork 生态。

方案已可直接指导研发按 M1 落地。
