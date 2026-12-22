# 把选中的术语建议转成待审修订

先按[词表核对术语](REVIEW-GLOSSARY-VARIANTS.md)生成 `review.json`。打开报告，从明确列出的 `occurrences` 手动选择起点和终点；不要全选后自动替换。

在 PowerShell 中读取该份报告的 SHA-256：

```powershell
(Get-FileHash -Algorithm SHA256 -LiteralPath .\review.json).Hash.ToLowerInvariant()
```

把摘要和选中的位置写入新的 `selection.json`。下面的位置仅为示意，必须用你的报告里的数值：

```json
{
  "review_sha256": "此处填写报告摘要",
  "positions": [{"start": 37, "end": 40}, {"start": 114, "end": 117}]
}
```

```powershell
python tools/propose_glossary_edits.py manuscript.txt terminology.json review.json selection.json proposal.json
```

工具先核对原稿、词表和报告，再把所选位置变成一个新的[批量待审意见单](EDITORIAL-PROPOSAL.md)。最多选八处，每段只能选一处；任何未显示、重叠、重复或已过时的位置都会拒绝整批。如果同一异写在选中段里重复出现，请先手工核对，当前工具不会自行决定替换哪一处。已经被报告省略的命中不能选择。

再次检查 `proposal.json` 的前后文字，再决定是否执行：

```powershell
python tools/editorial_proposal.py approve manuscript.txt proposal.json reviewed.txt
```

审批阶段核对原稿字节和待审意见单，不重新读取词表。没有审批就没有修订稿；原稿、词表、报告和已有文件一律不会被覆盖。
