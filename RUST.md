# AutoBookForge · M1 Rust 核心编译管线

> Item #19 / Phase 1：Workspace 骨架 + Book IR。本阶段只落地基础设施与 IR，
> 实际引擎（ingest / layout / visual / export）由后续 worker 在此接口上实现。

## Workspace 布局

```
Cargo.toml                # workspace 根（resolver = "2"）
crates/
├── abf-project/          # Bookfile.toml schema、解析与校验            ✅ 已落地
├── abf-ir/               # Book IR（双层隔离）+ Span + Overlay + Undo/Redo  ✅ 已落地
├── abf-ingest/           # TXT 载入 / 编码探测                        🧩 骨架
├── abf-layout/           # 精排布局（消费 Book IR）                    🧩 骨架
├── abf-visual/           # 封面与视觉                                 🧩 骨架
├── abf-export/           # EPUB / MOBI / AZW3 导出                    🧩 骨架
└── abf-assets/           # 字体 / 图片资源管理                        🧩 骨架
```

## abf-ir：双层隔离 Book IR

- **Author Source Layer（`AuthorSource`）** —— 只读原稿文本；所有定位经由
  `Span { start, end }`（UTF-8 字节区间，须落在字符边界）。永不回写。
- **Editorial Overlay Layer（`Overlay`）** —— 以 `OverlayOp` 叠加编辑：
  - `Review { span, replacement }` 审校：替换区间原文
  - `Strip  { span }` 剥离：删除区间（广告 / 水印 / 元信息残留）
  - `Insert { at, text }` 插入：零宽点插入
  - `Overlay::apply(&AuthorSource) -> Result<String, OverlayError>`
    要求各操作区间互不重叠，返回“生效文本”。
  - 回滚 = `Overlay::remove(i)` / `pop()`；剥离 = 丢弃 `Overlay` 还原原稿。
- **Command Pattern（`CommandStack` + `Command` / `AddOverlayOp`）** ——
  `execute` / `undo` / `redo` / `can_undo` / `can_redo`，标准编辑栈语义（新命令清空 redo）。
- **Book 数据模型（`Book → Chapter → Block`）** —— `BlockKind` 含
  `Heading{level}` / `Paragraph` / `Quote` / `Separator`；章与块可选携带原始 `Span`。
- **`fingerprint`** —— `text_fingerprint` / `content_fingerprint`（blake3），
  供后续章节级增量缓存判断内容是否变化。

## abf-project：Bookfile.toml

```toml
[book]
title = "示例书"           # 必填、非空
author = "某作者"          # 可选
language = "zh-CN"         # 可选
description = "简介"       # 可选

[style]
preset = "simple"          # simple | literary | business | classic
base_font_size = 16        # > 0

[assets]
cover = "assets/cover.png"
fonts = ["assets/fonts/A.ttf"]

[[chapters]]
source = "txt/ch01.txt"    # 必填、非空、不可重复
title = "第一章"           # 可选
```

API：`Bookfile::parse` / `load`（仅结构解析）、`validate`（语义校验，返回全部错误）、
`parse_validated` / `load_validated`（解析 + 校验）、`resolve_chapter_path`。

## 依赖

| 依赖 | 用途 | 归属 |
| --- | --- | --- |
| `serde` / `toml` / `thiserror` | 序列化 / 配置 / 错误 | 全局 |
| `encoding_rs` | 编码探测（后续实现） | abf-ingest |
| `blake3` | 章节级增量缓存指纹 | abf-ir |
| `criterion`（dev） | 性能基线占位 | abf-ir |

## 构建与验证

```bash
cargo build --workspace
cargo test  --workspace
cargo bench --workspace --no-run   # criterion 基线占位可编译
```
