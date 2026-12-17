# AutoBookForge Studio（M2 Phase B）

Tauri v2 + React + TypeScript 的桌面工作台与多端仿真预览器，架在 Phase A 的 Rust 核心管线（`convert` / `visual` / `assets`）之上。前端只负责交互与呈现，全部书稿处理、排版、视觉生成、资产路由与出版前体检由 `abf-studio-core` 完成。

## 分层

```
studio/                    React + TS + Vite 前端（可独立浏览器运行，自动回退 mock）
  src/ipc.ts               唯一 IPC 入口：有 __TAURI_INTERNALS__ 走 @tauri-apps/api，否则 mock
  src/types.ts             IPC 契约的 TS 镜像（snake_case）
  src/core/{diff,preflight}.ts  与 Rust 同语义的前端实现（浏览器回退时使用）
  src/devices.ts           Kindle / iPad / 手机 设备预设 + 暗黑 / 超大字号开关
  src/state/store.tsx      书稿状态、脏标记、原文快照、块级编辑
  src/components/…         QuickMode / StudioMode / OutlineTree / PreviewPane / DiffViewer / Preflight
studio/src-tauri/          薄 Tauri v2 包装（独立 [workspace]，根 workspace 已 exclude）
crates/abf-studio-core/    无 UI 服务层：DTO + 9 个命令 + 6 项单测，零 tauri 依赖
```

`abf-studio-core` 不依赖 tauri，因此 IPC 桥接逻辑用 `cargo test -p abf-studio-core` 即可验证，无需构建完整的 Tauri 桌面应用。

## 双模式

- **Quick Mode（3 步向导）**：① 选书/导入（示例样本或本地路径 → `ingest_book` 得到 AST）→ ② 风格选择（预设 simple/literary/business/classic、6 套配色、题材、成本档 L0/L1/L2）→ ③ 生成输出（`build_from_ast` + `plan_assets` 并行，展示构建报告与成本估算）。
- **Studio Mode**：三栏布局。
  - 左：**AST 大纲树**，章可折叠、双击重命名、块内联编辑（改标题/正文后全局脏标记）。
  - 中：**多端仿真预览**（见下）。
  - 右：**Diff 审校台**（Git 风格的 `del`/`ins` 字符级差异）与 **Preflight 体检中心**（按 error/warn/info 分级 + 修复建议）。

## 多端仿真预览

基于现代 WebView 的 CSS 仿真，不依赖 iframe：

| 预设 | 宽度 | 版式 | 特殊 |
| --- | --- | --- | --- |
| Kindle 墨水屏 | 600px | 单栏 | `filter: grayscale(1) contrast(1.08)` + 衬线 + 两端对齐 |
| iPad | 1024px | 双栏 `column-count: 2` | — |
| 手机窄屏 | 375px | 单栏 | — |

叠加开关（可组合）：**暗黑模式**（深底浅字）、**超大字号**（正文 16px → 26px，×1.6，随字号回流）。正文首行缩进 `text-indent: 2em`、两端对齐，与 `精排方案.md` 的相对单位约束一致（读者可覆盖）。

## 与 Phase A 的 IPC 契约

前端 `invoke` 的命令名与 `abf-studio-core` 导出函数一一对应：

| 命令 | 参数 | 返回 |
| --- | --- | --- |
| `ingest_book` | `path` | `BookAst` |
| `build_from_input` | `input, options` | `BuildReportDto` |
| `build_from_bookfile` | `path, out?` | `BuildReportDto` |
| `build_from_ast` | `ast, options` | `BuildReportDto` |
| `plan_assets` | `tier, chapters, commercial` | `AssetsReportDto` |
| `visual_preview` | `title, genre?, palette` | `VisualPreviewDto` |
| `render_preview_html` | `ast, options` | `String`（打印用 HTML） |
| `preflight` | `ast, options` | `PreflightReport` |
| `diff_text` | `original, revised` | `DiffPart[]` |

`BookAst` 直接由 `abf-ir` 的 `Book`/`Chapter`/`Block` 序列化而来（`Block` 已 `Serialize`），前端无需重复建模。`BuildOptions` 映射 `abf-pipeline::BuildRequest` 的可调字段（preset、格式、字号、竖排、注音、双色、配色、成本档、商用/非商用隔离、输出目录）。资产成本路由沿用 `abf-assets` 的三级模型（L0 程序化 / L1 CC0 典藏 / L2 AI），商用场景自动隔离 CC BY-NC 素材并在报告中列明 `isolated`。

## Preflight 体检项

`book.empty`、`meta.title`、`meta.author`、`encoding.replacement`（U+FFFD）、`structure.empty_chapters`、`typography.long_paragraph`（>800 字）、`typography.heading_level`（1–6）、`typography.halfwidth_punct`（CJK 后接半角标点）、`license.tier`、`license.redline`（商用隔离 CC BY-NC）。

## 构建与运行

前置：Node ≥ 18；Rust（本机 toolchain 见仓库笔记）。

```bash
# 前端（浏览器演示 + 单测 + 生产构建）
cd studio
npm install          # .npmrc 已指向 registry.npmmirror.com
npm run dev          # http://localhost:5183
npm run build        # tsc --noEmit && vite build → dist/
npm test             # vitest：diff / preflight / devices 共 13 例

# 服务层单测（不需要 Tauri）
cargo test -p abf-studio-core

# 桌面应用（Tauri v2）
cd studio/src-tauri
cargo run            # 需要系统 WebView2（Windows 自带）与 cargo 镜像
```

## M2 边界

严格不越界：ONNX 端侧模型、LLM Skills、WASM 插件均属 M3–M4，本阶段不引入。Studio 只做「输入 → 管线 → 预览/体检/导出」的编排与呈现。
