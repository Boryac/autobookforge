# Compare cleaner changes before accepting a draft

Inspect what the deterministic cleaner would change without writing a cleaned draft
or editing the original. Use a UTF-8 TXT and a new local report path:

```text
python tools/review_cleaner_fidelity.py book.txt no-ad-review.json --profile no-ad-rules
python tools/review_cleaner_fidelity.py book.txt ad-review.json --profile with-ad-rules
```

Both profiles run the real cleaner, with its built-in default rules and normal
metadata/blank-line handling. Only `with-ad-rules` enables watermark/ad detection
and inline stripping. Space normalization, line joining and paragraph indentation
are off unless you add `--normalize-spaces`, `--smart-linebreak` or
`--paragraph-indent` respectively. The report is for those explicit options,
not a promise that the settings in an external conversion config match them.
Embedded U+FEFF is kept in protected code and math (including recognized inline
literals) and in explicitly protected rows. The cleaner's existing U+FEFF
handling outside those rows is unchanged.
Use the same input basename when comparing runs because the cleaner can use it.

Reports contain raw-source and cleaned UTF-8 digests, options, production counts,
and aligned before/after spans, without including manuscript text. Open the
original and inspect any span that matters before choosing your cleaning options.
A deletion in the line alignment is not a determination that the original prose
was a false positive, nor proof of which cleaner rule changed it. In particular,
identical or repeated lines do not have unique identity, and a replacement region
can represent several adjacent effects. No changes are approved or applied.

Line ranges are 1-based with an exclusive ending line. Text offsets are Unicode
code points after the optional BOM (raw line terminators still occupy positions),
and spans exclude the last row's terminator. An empty side denotes an insertion
or deletion boundary. Line alignment compares content without terminators; a
separate newline summary records CRLF, lone CR and the final line-break condition.
Limits: 512 KiB source, 2,400 physical lines per side, and the first 64 span groups
with explicit truncation and full group/line counts.

可选独立未批准草稿：先核对原稿 SHA-256，再用 --source-sha256 EXACT_SHA --draft-preview NEW.txt。报告和候选均必须为新文件，报告仍记录实际候选摘要；未批准、不会改原稿。若第二文件写入失败，已生成的报告仍仅是审阅材料，不能假定候选存在。批准流程仍须原始报告、确切候选和作者决定；不使用报告覆盖底稿。
