# AutoBookForge · M1 Rust 核心编译管线

> Item #19。M1 MVP：确定性、零 AI 的 TXT/MD/EPUB → Book IR → EPUB 3.3 / PDF 编译管线。
> GUI / ONNX / LLM Skills / WASM 留 M2-M4，本仓库不含。

## Workspace（9 crate）

```
crates/
├── abf-ir       # Book IR：双层隔离 + Span + Overlay + Undo/Redo + blake3 指纹
├── abf-project  # Bookfile.toml schema/解析/校验 + EditSession + 增量缓存
├── abf-ingest   # TXT/MD 摄取、编码探测、结构重建、EPUB 方言归一化
├── abf-layout   # Design Tokens + Safe CSS Subset + CJK/竖排/注音/双语
├── abf-visual   # 参数化封面 SVG + 程序化几何纹样
├── abf-export   # EPUB 3.3（Reflowable）+ Typst/浏览器 PDF
├── abf-assets   # 字体/样式/矢量/图片资产登记与校验
├── abf-pipeline # 编排 ingest→layout→visual→export + Blake3 增量缓存
└── abf-cli      # Headless CLI：build / convert / info / clean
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
cargo test  --workspace          # 86 passed
cargo clippy --workspace --all-targets
cargo bench -p abf-pipeline      # 百万字 TXT→EPUB：~74ms
```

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
