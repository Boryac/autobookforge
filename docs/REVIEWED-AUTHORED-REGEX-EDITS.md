# 自写正则命中后，只修改你确认的位置

先用[自写正则预览](AUTHORED-REGEX-CLEANUP-PREVIEW.md)取得未截断的命中位置。再逐条选定要改的位置和具体文字，不会整书执行查找替换，也不展开 `$1` 或其他替换模板。

```powershell
python tools/review_authored_regex_edits.py propose book.txt request.json locations.json choices.json proposal.json
python tools/review_authored_regex_edits.py apply book.txt request.json locations.json choices.json proposal.json decision.json candidate.txt
```

`choices.json` 使用 `schema: "autobookforge.authored-regex-edit-selection.v1"`，同时写入 `source_sha256`、`request_sha256`、`locator_sha256` 和 `edits`。每个编辑含 `line`、`start`、`end`、`operation`、`replacement`。选择最多 8 条，每条必须与报告的完整位置一致。`operation` 取 `replace` 时填入字面文字；取 `delete` 时显式填空字符串。删去整行命中只清掉该行文字，保留原有行分隔，不把两段合并。保护范围不能通过手工伪造位置绕过。

核对提案中每处具体的原文字段 `before` 和新文字 `replacement`，然后单独记录 `decision.json`：`schema: "autobookforge.authored-regex-edit-decision.v1"`、`decision: "accept"`、`proposal_sha256`、提案的 `output_sha256`。两个阶段都会让原来的限时进程重新核对位置，超时、截断、文件变更或决定不匹配均不产出新书稿。只写新的候选 TXT，原稿及未选文字不改，不启用任何规则。
