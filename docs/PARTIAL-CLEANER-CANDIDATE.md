# 把逐章接受的清洗稿写成新副本

先运行[长书分章审阅](SELECTED-CHAPTER-CLEANER-REVIEW.md)，逐章核对差异。只把明确接受的章号放进决定清单，未列出的一律不改。工具重算每章的生产清洗结果并核验相同的候选、原文、完整差异报告指纹；待处理、明细截断、原稿变更、区间失配、篡改报告或章名变化都会使整次输出拒绝写入。

```powershell
$env:PYTHONPATH = 'src'
python tools/approve_cleaner_chapters.py manuscript.txt scope.json chapter-review.json decisions.json partial-candidate.txt
```

决定清单格式（尖括号内替换成实际 SHA-256；`source_sha256` 在外层是整本原稿，在章对象内是该完整章的原字节）：

```json
{
  "schema": "autobookforge.partial-cleaner-chapter-decision.v1",
  "source_sha256": "<全书原稿 SHA-256>",
  "scope_sha256": "<scope.json 文件 SHA-256>",
  "report_sha256": "<chapter-review.json 文件 SHA-256>",
  "chapters": [
    {
      "chapter_ordinal": 2,
      "decision": "accept",
      "source_sha256": "<该章原稿 SHA-256>",
      "fidelity_report_sha256": "<该章差异报告 SHA-256>",
      "draft_utf8_sha256": "<该章试算候选 SHA-256>"
    }
  ]
}
```

只替换接受章的正文内部。保留原始章名、其换行、正文前后的空行、章与章之间的分隔，另外保留 BOM、卷首与所有未接受内容的每个字节。接受章正文内部的换行可以随实际清洗候选变化，因此新文件可能混用 LF 和 CRLF。若按原始边界拼接后正文没有改动，也不输出误称已修改的副本。

命令只创建新的 UTF-8 TXT；不会覆盖原稿或已有候选。成功后输出含整本副本指纹、各章实际替换区间和已接受候选指纹的 JSON 回执。该副本仍只是部分清洗候选，不代表全书已清洗、已审定或可发布。

## 先查看实际章节候选

既有选定章节报告只记录候选摘要，不写 TXT，不能因位置报告就声称已经看过结果。使用实际同一原稿、确认范围和原有精确报告，另行明确选择未暂缓、未截断的章：

    python tools/prepare_reviewed_chapter_candidates.py original.txt scope.json report.json NEW_PREVIEWS --chapter 1 --chapter 3

工具复跑真实生产清洗、逐章核对候选和差异报告摘要，只在新目录写对应未批准 chapter-NNNN-unapproved.txt 与最后的 receipt.json。没有完整回执的部分目录不是有效预览。每个候选受现有章节大小和行数约束，最多八章及 8 MiB 总候选；不改变源、旧报告或已存在目录。查看实际候选后才填逐章接受清单，继续上述批准工具。仍不是整书批准。
