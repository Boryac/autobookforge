# AutoBookForge Studio（M3.5）

Tauri v2 + React + TypeScript 的桌面工作台，架在 Rust 核心管线之上。前端只负责交互与呈现，全部书稿处理、精校、排版、视觉生成、资产路由与出版前体检由 `abf-studio-core` 完成；浏览器直开时自动回退 `mock.ts`（与引擎同构的演示数据）。

界面完全对齐仓库根目录的高保真原型（`autobookforge — Desktop Publishing Workstation Prototype.html`）：黑曜石导航栏 / 暖石上下文面板 / 白色画布三栏、玻璃卡、错落入场动画、命令面板、镜头导览。**桌面端为无边框窗口**：页面铺满整个窗口（无舞台底色 / 无圆角外框），顶栏即标题栏（可拖动、双击最大化），右上角是最小化 / 最大化·还原 / 关闭三个窗口控件。中英双语（元组词典 + `translate()`），默认中文，语言切换在「设置」视图左侧；图标一律内联 SVG 描边（不使用 emoji）。

## 分层

```
studio/                    React + TS + Vite 前端（可独立浏览器运行，自动回退 mock）
  src/ipc.ts               唯一 IPC 入口：有 __TAURI_INTERNALS__ 走 @tauri-apps/api，否则 mock
  src/types.ts             IPC 契约的 TS 镜像（snake_case）
  src/i18n.ts              中英双语词典（[zh, en] 元组），默认中文，localStorage 持久化
  src/core/{diff,preflight,text,editing}.ts
                           与 Rust 同语义的前端实现（浏览器回退时使用；text.ts 负责
                           UTF-8 字节偏移 ↔ UTF-16 索引互换）
  src/state/store.tsx      书稿状态、构建/校对/体检动作、视图路由、Toast、镜头扫描线
  src/components/          CommandPalette（检索替换）/ icons / fx / cinema（镜头导览）/
  src/components/views/    七个视图：Overview / LayoutStudio / CoverForge / Proofread /
                           Preflight / Assets / Settings
studio/src-tauri/          薄 Tauri v2 包装（独立 [workspace]，根 workspace 已 exclude）
crates/abf-studio-core/    无 UI 服务层：DTO + 命令 + 单测，零 tauri 依赖
tools/package-studio.ps1   构建 + 打包桌面 exe（见下）
tools/capture-window.ps1   驱动真实窗口做端到端截图验证
```

## 七视图（数字键 1–7 / Ctrl+K 指令面板均可到达）

| 视图 | 内容 |
| --- | --- |
| 项目总览 | 快速锻造、书架（内嵌示例一键导入 / 拖拽导入文件）、章节遥测与校对预警、版式模板 |
| 排版工作室 | IR 结构树（悬停操作：上移 / 下移 / 行内重命名 / 与下一章合并 / 拆分章节，支持拖拽重排）+ 设计令牌 + 设备形变书页（Kindle / iPad / iPhone / Typst Print / **同源预览**：iframe 渲染与导出同源的 HTML） |
| 封面与视觉工坊 | 印刷护封全展开（确定的 SVG 引擎）、网格 / 配色 / 题材 / WCAG 对比度 HUD |
| 四层校对 | 差异审阅台：作者层（只读）对照编校叠加层，逐条 / 批量采纳，图章盖章动效 |
| 印前预检 | EPUB 3.3 与 Typst 印刷体检、预检得分、问题项一键自动修复 |
| 资产技能库 | 字体 / 矢量纹样 / CC0 博物馆馆藏 / Editorial Skills 浏览与成本路由 |
| 项目设置 | Bookfile.toml 双向同步：元数据表单（含内容简介）、排版预设、**内容品类**、校对层级与受保护区、导出与输出目录 |

## 与引擎的 IPC 契约

| 命令 | 参数 | 返回 |
| --- | --- | --- |
| `ingest_book` | `path` | `BookAst` |
| `ingest_sample` | `id`（shanhai / fanren / shici） | `BookAst`（内嵌示例，离线可用） |
| `template_catalog` | — | `TemplateInfo[]`（品类模板包目录） |
| `build_from_input` | `input, options` | `BuildReportDto` |
| `build_from_bookfile` | `path, out?` | `BuildReportDto` |
| `build_from_ast` | `ast, options` | `BuildReportDto` |
| `plan_assets` | `tier, chapters, commercial` | `AssetsReportDto` |
| `visual_preview` | `title, genre?, palette` | `VisualPreviewDto` |
| `render_preview_html` | `ast, options` | `String`（与导出同源，含品类样式与扉页） |
| `preflight` | `ast, options` | `PreflightReport` |
| `diff_text` | `original, revised` | `DiffPart[]` |
| `proofread_text` | `ast, options` | `ProofreadDto`（补丁映射到块坐标，UTF-8 字节偏移） |
| `apply_proof_patches` | `ast, patches` | `ApplyPatchesResult` |
| `preflight_auto_fix` | `ast, options` | `AutoFixResult`（FixBus 低风险修复 + 复检） |
| `search_replace` | `ast, request` | `SearchReport`（正则 + 全书/本章范围） |

`BookAst` 的扩展元数据（description / isbn / publisher / 丛书…）是 EPUB OPF 与版权页的单一数据源；诗行组（`verse` 块）在摄取时由短行成组启发式识别，精校自动并入受保护区，导出按行渲染；语义块（`dialogue / stage_direction / exercise / knowledge / sidebar`）由标签前缀与对白组启发式识别，在书页与同源预览中按专用版式渲染。新增 IPC：`template_catalog`（40 套精排模板）、`category_catalog`（5 品类）、`a11y_report`、`export_review_package`、`book_bi`。

## 品类模板包与 40 套精排模板（M3.5 P4 / M3.6 P1）

`[style] category = novel | textbook | poetry | academic | children` 声明内容品类；`abf-layout::templates::Category::bundle()` 叠加令牌覆盖（字号比例 / 行距 / 缩进）与品类专属块样式（诗集诗行居中、教材章标题色条、学术紧凑行距、童书大字号），诗集与童书默认生成扉页（`title_page` 可覆盖）。

在品类之上还有 PRD §4 的 **40 套精排模板矩阵**（`[style] template = "penguin-minimal"` 等，优先于品类）：4 个家族——严肃文学与经典（10）、历史人文与学术（10）、类型小说与轻阅读（12）、实用教材与技术（8）。每套模板声明式覆盖字体（宋 / 楷 / Garamond / 黑 / Inter）、配色（正文 / 弱化 / 底色 / 强调）、行距 / 缩进 / 字号比例，以及专属块样式（章回装饰线、诗行居中、习题框、双栏流式、暗底霓虹等）与竖排默认值。Studio「设置 → 排版与设计令牌」的「精排模板（40 套）」按家族分组选择，CLI 用 `abf templates [--family]` 查看、`abf convert --template/-t` 选用；样式指纹参与增量缓存，切换品类 / 模板不命中旧缓存。

## 交付闭环与书稿体检（M3.6 P3 / P4）

- **发行渠道预设（Channel Profiles）**：`kdp / apple-books / wechat-read / jd-read / dangdang / publisher`，按渠道规则检查必填元数据并向 OPF 注入渠道专属 meta；设置「导出与兼容性」可选渠道，CLI `abf channels` / `abf channel-check` / `convert --channel`。
- **试读样章切片**：仅导出前 N 章并追加「试读结束」尾页（产物名 `-sample`）；设置「试读样章章数」或 `--sample N` / `[export] sample_chapters`。
- **审阅交付包**：校对视图「导出审阅包」生成自包含 HTML（批注总览 + 行内 del/ins 对比）；CLI `abf review`。
- **无障碍报告**：预检视图「导出无障碍报告」按 EAA / WCAG 2.1 规则输出结构化结果与归档 Markdown（语言、标题层级、对比度等）；CLI `abf a11y`。
- **导出历史与快照**：每次构建记录 `.abf-history.json` 与 `.abf-snapshots/<hash>/`，`abf history` 查看、`abf rollback` 回滚。
- **书稿体检 BI**：总览画布「书稿体检 BI」卡片展示全书字数、对白占比、可读性、重复段落与结构建议（`abf-bi` 确定性统计，CLI `abf bi`）。
- **宣发物料与学术引用（M3.7）**：构建时 `promo/` 目录输出五件宣发物料 SVG（电商主图 / 详情长图 / 社媒分享 / 有声书方图 / Banner，`abf promo` 可单独生成）；Bookfile `[assets] bibliography` 指向 BibTeX 文献库时正文 `[@key]` 引用替换为编号并自动生成「参考文献」章（CLI `abf bib` / `convert --bib`）；`abf batch` 批量构建、`abf compat` 输出阅读器兼容性矩阵。

## 构建与运行

前置：Node ≥ 18；Rust（本机 toolchain 见仓库笔记）。

```bash
# 前端（浏览器演示 + 单测 + 生产构建）
cd studio
npm install          # .npmrc 已指向 registry.npmmirror.com
npm run dev          # http://localhost:5183
npm run build        # tsc --noEmit && vite build → dist/
npm test             # vitest：diff / preflight / text / editing

# 服务层单测（不需要 Tauri）
cargo test -p abf-studio-core

# 桌面应用（开发）
cd studio/src-tauri && cargo run
```

### 桌面交付包（Windows x64 exe）

```powershell
# cargo 与工具链在 PATH 上；一条命令完成 前端构建 → 触碰 main.rs → cargo build --release → 收集产物 → 规范化完整性标签 → zip
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-studio.ps1
```

产出 `dist/AutoBookForge-Studio-<版本>-win-x64/`（`autobookforge-studio.exe` + `WebView2Loader.dll` + `README.txt`）与同名 zip。要点：

- 前端资源由 `generate_context!` 在编译期嵌入，cargo 不追踪 `studio/dist`，脚本会先 `touch src/main.rs` 再构建；
- 产物必须与 `WebView2Loader.dll` 同目录分发，且依赖系统 WebView2 运行时（Windows 10/11 自带）；
- 若构建目录带有 `Low Mandatory Level` 完整性标签（某些沙箱工具会这样标记工作区），exe 会以低完整性启动并导致 WebView2 初始化失败（`0x800700AA`，窗口白屏数秒后退出）；脚本会把交付文件重打为 `Medium` 标签，交付包解压到此类目录后按包内 README 重打即可。

## M3.5 边界

严格不越界：FXL / 图片节点、渠道直连、协同与市场、有声书属后续里程碑；LLM 增强层（L3/L4）保持接口就绪、默认离线。
