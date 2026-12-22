# 作者限定的核心出版结构 Skills

当前六个 PRD 命名的本地声明包（skills/examples）配有可运行的 Python 验证入口：semantic-chapter、dialogue-classifier、system-panel、poetry-detector、historical-annotator、glossary-extractor。它们**不等同于 Rust 已注册内置技能**，也没有调用真实 LLM。原文、原生清单和可选版式均先由作者确定；即使模型想选择更复杂方案，也只能返回严格候选 ID 或 keep-baseline。章名、位置、说话人、诗行、注释及术语都由真实生产管线复核；失败时不输出 EPUB、不改稿。

策略示例（实际摘要使用小写 SHA-256）：

```json
{"schema":"autobookforge.author-structure-policy.v1","source_sha256":"<source sha>","skill":"skill-poetry-detector","candidates":[{"id":"a","style":"versefolio","manifest":{"file":"verse.json","sha256":"<manifest sha>"}}]}
```

模型或评审给出的建议：
```json
{"candidate_id":"a"}
```

本地运行：
```powershell
python tools/vet_author_structure_skill.py book.txt policy.json choice.json receipt.json
```

也可选择 {"candidate_id":"keep-baseline"}，不执行 dry-run。允许 1–8 个明确候选，单个原稿不超过 512 KiB，单清单依类型为 12/16/32 KiB。回执绑定当前技能声明、原稿、策略、建议、清单与样式。成功仅供编辑复核，仍需要实物、权利、真实人审和出版手续。剩余 PRD 命名技能尚未因此成为 Rust 内置或实际 AI 运行能力；不能用六个声明包加其他示例凑够十个。

语义分章技能另行限制为精确原稿的 2–32 个现有章题及物理行号，从第一行起逐章核对原始确定性 splitter 实际章节的索引、标题及完整非空正文行序；不生成新标题，也不证明预处理后整书分章。回执的 verification_scope 明确为 raw_native_split。
