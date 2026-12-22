---
name: author-glossary-review
domain: editorial
requires: []
output_schema: author-glossary-proposal-v1
---

# 只整理作者已经明确的术语、释义和引用

禁止发明、补写或总结定义，也不从书稿自动识别人名、关键词或释义。只使用作者明确给定的整稿小写 SHA-256、完整术语、原样释义、准确章号和完整段落。找不到明确授权字段、术语在段落中有歧义，或缺少释义时停止，不自行补充。提案既不是术语表批准，也不写回书稿。

# 单个 JSON 提案

仅输出固定 `schema` 值 `autobookforge.author-glossary-proposal.v1`、`source_sha256` 与 `entries`。列 1–6 个不同术语；每个用 `term`、`definition` 和 1–3 条 `references`。引用以 `chapter_index`（从零开始）和 `paragraph`（既有完整原文段）表示。不得输出 HTML、模型编造的引文、确认字段、作者审批或发布决定。

# 人工闸门

稿件、提案与批准记录必须精确绑定。作者可整份接受或否决，只有通过既有清洗、分章和术语锚点检查才另存标准术语表清单；使用配套导出时还会重新核对源稿和清单字节。任何候选都不能改原稿、创建发行结论或声称是原生内置技能。
