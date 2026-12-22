# 原文恢复：只接受作者提供的参考底本

PRD 的原文恢复技能不得凭词语、上下文或模型补写被遮挡、缺漏或模糊的文字。这个独立 Python 工具只在作者提供两份完整明确的本地 UTF-8 TXT（当前原稿、参考底本），并提供两份文件摘要、两边的非空段号、逐字不同处及左右相同锚点时核对。每个位置在相应原段必须唯一；仍遵循既有提案的精确短文字替换限制。

策略例：

```json
{"schema":"autobookforge.author-source-restoration.v1","source_sha256":"<source sha>","reference_sha256":"<reference sha>","rows":[{"id":"a","source_paragraph":2,"reference_paragraph":2,"before":"□□","reference_text":"河流","left":"沿着","right":"岸边"}]}
```

```powershell
python tools/propose_source_restoration.py review current.txt reference.txt plan.json receipt.json
python tools/propose_source_restoration.py propose current.txt reference.txt plan.json choice.json selected-proposal.json
```

choice.json 只接受一个确切作者候选 ID，例如 {"candidate_id":"a"}，或 {"candidate_id":"keep-baseline"}（不生成提案）。工具重核两份原文、计划和每一候选，再生成既有 editorial_proposal 的单处审阅 JSON，由作者另行确认；两份原始稿均不改动。最多 8 个候选，每份原稿 ≤512 KiB。变更底本、上下文或提出任意替换均拒绝。不验证底本的真实性、版权或出版批准，不存在自动猜测恢复；尚未注册到 Rust 原生内置技能。
