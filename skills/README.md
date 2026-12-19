# 社区 Editorial Skills 仓库

本目录是**社区技能包**的提交与分发根目录。技能包遵循 `abf-skillreg` 规范，由
`abf-skills` 引擎解析并在底层确定性管线之上产出**结构化指令**（永不直写原文 / 直出 HTML）。

## 技能包目录规范

```
skills/<name>/
├── pack.toml        # 元数据：name/version/domain/output_schema/author/license/tags
├── SKILL.md         # 声明式技能：YAML frontmatter(name/domain/requires/output_schema) + 正文规范
├── schema.json      # 可选：自定义输出 Schema（output_schema 非内置时必填）
├── fixtures/*.json  # 样例输出（审核时逐个过 Schema + 幻觉防火墙）
└── LICENSE          # 许可全文（必需）
```

示例见 `skills/examples/art-direction-plus/`。

## 提交 / 审核流程

状态机由 `abf-skillreg::submission` 强制守卫：

```
Draft → Submitted → InReview → ChangesRequested → Submitted …
                             └→ Approved → Published
                             └→ Rejected
```

审核清单（`ReviewChecklist`，全部通过方可发布）：

1. **Schema 通过**：每个 fixture 满足 `output_schema`（内置或自定义）。
2. **幻觉防火墙通过**：任何含 `html` / `final_text` / `body_html` 等直出字段即拒绝。
3. **许可合规**：`pack.toml.license` 与 `LICENSE` 非空。
4. **文档完整**：`SKILL.md` 正文非空。
5. **无直出 HTML**：与防火墙同判据。

## 本地校验 / 索引 / 审核

```bash
abf skills-repo validate skills/examples/art-direction-plus   # 双闸门校验
abf skills-repo index    skills/examples/art-direction-plus   # 生成社区索引条目
abf skills-repo review   skills/examples/art-direction-plus   # 走完提交→审核→发布
```
