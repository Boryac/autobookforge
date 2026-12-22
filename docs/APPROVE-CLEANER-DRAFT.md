# Write an explicitly accepted cleaned draft

First generate the [cleaner fidelity report](REVIEW-CLEANER-FIDELITY.md), then
inspect its options and every changed source region. Nothing is written merely
because a report exists. If you accept that exact result, create a separate
decision file:

```json
{
  "schema": "autobookforge.cleaner-draft-decision.v1",
  "decision": "accept",
  "source_sha256": "copy source_sha256 from the report",
  "report_sha256": "hash the exact report file bytes",
  "draft_utf8_sha256": "copy draft_utf8_sha256 from the report"
}
```

```text
python tools/approve_cleaner_draft.py original.txt fidelity.json decision.json reviewed-draft.txt
```

Keep the same source basename and all input/report bytes, including report
formatting. The tool reruns the exact recorded deterministic cleaner options
and checks that both the report bytes and accepted draft digest reproduce.
A truncated report, stale input or settings, `veto`, unchanged/empty draft, or
existing output path stops the operation. New output is equivalent to the
cleaner's actual UTF-8 bytes: no BOM, LF line endings, and no extra newline added
by the approval tool. It does not claim to preserve the source's formatting
or encoding when the accepted cleaner result changes them.

The original is never modified. The CLI prints a digest receipt for the new
draft only after the write succeeds; it is not proof of the decision-maker's
identity or publication approval. No model, network operation, EPUB export or
further cleanup is triggered.

## 在 Web 工作台生成 EPUB 候选稿

1. 选择原稿 TXT，检查清洗预览。逐项核对原稿变化，并下载另存的未审核 TXT 草稿。预览截断或草稿未变化时不能在此导出。
2. 依据**下载的草稿**填写章节确认 JSON。其 `source_sha256` 是草稿指纹（页面的「预览草稿 SHA-256」），不是原稿指纹。章名用草稿中的原句，行号从 1 开始计，包括空行。不知道章节边界时先不要导出。
3. 在「审核后导出这份草稿（EPUB）」选择清单，填写书名、作者及版式，勾选明确确认后再点击下载。更换原稿、清洗选项、清单或导出设置后需要重新确认。

```json
{
  "schema": "autobookforge.cross-chapter-repetition-scope.v1",
  "source_sha256": "<替换为草稿 SHA-256>",
  "chapters": [
    {"line": 1, "heading": "第一章 夜雨"},
    {"line": 14, "heading": "第二章 手札"}
  ],
  "protected_ranges": []
}
```

该入口只接受最多 32 KiB 的清单及 2–128 个确切的章节起点。原稿仍受预览的 512 KiB / 2400 行限制。多卷、未确认的编号章节、显式保护区及未被确认章节覆盖的前后正文不适合这个入口。代码围栏仍按原样排版。工作台重新核对同一份原稿、选项、预览回执和草稿指纹，实际使用核对后的草稿生成 EPUB，不会第二次清洗，也不调用模型。下载前会验证 EPUB 字节指纹，要求本机服务或 HTTPS。结果仅为候选稿，不是出版批准，也不会改写原稿、生成后台任务或自动归档。
