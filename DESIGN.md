# AutoBookForge Design —— M4 扩展契约

> 本文件沉淀 M1–M4 的架构边界与 M4 各模块的接口 / 验收契约，作为实现与验收的共同锚点。
> M1–M3 的既有约束见 `RUST.md`；本文件只新增与细化 **M4**，不改变既有公共语义。

## 0. 贯穿铁律（沿用 M1–M3）

1. **底层 Rust 确定性管线永远在线、零幻觉**；上层 LLM / Skill / 插件只产出结构化指令。
2. **Editorial Skills 不得直写原文、不得直出 HTML**：一切技能输出必须先经 `abf-skills`
   的 **Schema 校验** 与 **幻觉防火墙**（`firewall_check`）双闸门放行。
3. 依赖方向单向：新 crate 只可依赖更底层引擎，**禁止反向依赖 `abf-pipeline` / `abf-cli`**。

## 1. WASM/Rhai 插件市场 —— `abf-plugins`

**职责**：声明式的插件分发与治理（包格式 / 沙箱权限 / 市场索引 / 许可自动嵌入）。
执行期字节码沙箱（真正加载 `.wasm` / 执行 `.rhai`）留待 M5；本阶段只做「可校验、可分发、可审计」。

**当前状态**：本 crate 当前是**权限策略层**——`SandboxPolicy` 裁定 + `Sandbox::authorize(Operation)` 逐操作鉴权，插件只做静态校验/分发/审计，**无 `wasmtime` / `rhai` 运行时依赖**；WASM/Rhai 执行引擎为后续阶段，**当前尚不可执行插件**。

**包格式**（ZIP，固定自描述）：
- `plugin.toml` —— 清单，权限与许可的唯一真源；
- `<entry>` —— `.wasm` 或 `.rhai`；
- `LICENSE` —— 许可全文（**强制自动嵌入**，缺失即非法包）。

**清单 `plugin.toml`**：`schema_version=1`、`api_version="1.0"`、`id`（反向域名）、
`name`、`version`（semver）、`kind∈{wasm,rhai}`、`entry`、`license{spdx,name,url,text}`、
`permissions{filesystem_read, filesystem_write, network, run_process, read_env, max_memory_mb, max_cpu_ms}`。

**沙箱/权限**：`SandboxPolicy::marketplace()` 默认**拒绝网络 / 子进程 / 环境变量**，
内存 64MB、CPU 1s、路径限定在 `output|assets|tmp`。`Sandbox::authorize(Operation)` 逐操作鉴权。

**许可**：SPDX 映射复用 `abf-assets::sources::License`（同一红线判据）；`PluginLicensePolicy`
执行 NC / 专有黑名单；`ThirdPartyNotices` 自动汇总可归档 `NOTICE`。

**分发**：`PluginIndex`（`index.json`）登记 `checksum(blake3)` + 下载地址；`install` 三重闸门：
校验和一致 → 包结构合法 → 许可 + 沙箱合规。

**验收**：`cargo test -p abf-plugins` 覆盖清单解析/校验、版本比较、沙箱拒绝、打包/读取往返、
校验和确定性、安装三重闸门（含篡改与越权拒绝）。

## 2. 社区 Editorial Skills 仓库 —— `abf-skillreg`

**职责**：在 `abf-skills` 引擎之上，提供社区技能包的**标准 / 校验 / 提交审核流程**。
不引入任何新的「直写原文」能力，所有技能仍走 `skillreg → abf-skills` 双闸门。

**技能包标准**：目录/包内含 `SKILL.md`（frontmatter `name/domain/requires/output_schema`）、
可选 `fixtures/`（样例 JSON）、`LICENSE`；包元数据 `SkillPackManifest`
（`name/version/domain/output_schema/author/license/tags/min_engine`）。

**校验**：`validate_pack` 复用 `abf_skills::parse_skill_md` + `schema_for`；对每个 fixture 依次跑
`firewall_check` + Schema 校验；任何含 `html/final_text/body_html…` 直出字段即判失败。

**提交/审核流程**：`SubmissionState` 状态机
`Draft → Submitted → InReview → ChangesRequested/Approved → Published`（可 `Rejected`）；
`ReviewChecklist`（schema 通过 / 防火墙通过 / 许可合规 / 文档完整 / 无直出 HTML）；
审核事件留痕（`ReviewEvent`）。

**验收**：`cargo test -p abf-skillreg` 覆盖技能包解析、fixture 双闸门、状态机合法/非法迁移、审核清单。

## 3. 无障碍合规认证套件 —— `abf-a11y`

**职责**：EPUB Accessibility 1.1 / EAA（EN 301 549） / WCAG 2.1 AA 规则引擎，
输出可归档、可复现的合规报告（JSON + Markdown）。

**输入**：`Book`（必选）+ 可选 `EpubProbe`（解析生成的 `.epub`）+ `style_preset`（对比度取样）。

**规则**（真实计算，非占位）：
- WCAG 1.1.1 非文本内容：EPUB 内 `<img>` 必须带非空 `alt`；封面 `cover-image` 视为装饰需标注；
- WCAG 1.3.1 信息与关系：标题层级不跳跃；EPUB spine 阅读顺序完整；
- WCAG 1.4.3 对比度：由 `DesignTokens.color_text` / `color_bg` **实算 WCAG 对比度 ≥ 4.5:1**；
- WCAG 2.4.2 页面标题：每个 XHTML 含 `<title>`；
- WCAG 3.1.1 页面语言：OPF `dc:language` 与 `xml:lang` 存在；
- EPUB A11y 1.1 发现元数据：`schema:accessMode` / `accessibilityFeature` / `accessibilitySummary` + `dc:conformsTo`。

**报告**：`A11yReport{ fingerprint, findings[], standards[].verdict, score }`；`to_markdown()` 生成可归档报告。
为让产出 EPUB 真正合规，`abf-export` 增加 `AccessibilityMetadata` 并在 OPF 注入 schema.org 元数据。

**验收**：`cargo test -p abf-a11y` 覆盖对比度计算（如 `#222222` vs `#ffffff`）、元数据缺失判定、
标题层级、EPUB probe、报告序列化。

## 4. GitHub Action + 上架包

**职责**：`push` / `pull_request` 触发 CI：`build → test → clippy(-D warnings) → cargo deny` →
`abf ci`（Preflight 红门 + build + a11y 报告 + 出上架包 artifact）。

**产物（`dist/` 上架包 ZIP）**：`*.epub`、封面、`a11y-report.md/.json`、
`NOTICE`（第三方许可）、`manifest.json`（书元信息 + 指纹 + 合规结论）。

**CLI 扩展**：`abf plugin list|inspect|verify|market`、`abf skills-repo validate|index`、
`abf a11y <epub|bookfile|input> --out`、`abf ci --bookfile --out`。

**验收**：本机 `cargo build/test/clippy` 全绿；`abf ci` 端到端产出 `dist/`；
GitHub Action 运行需在远端 CI 验证（本机无法执行云端 runner）。
