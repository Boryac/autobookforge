# 长书清洗：只审指定章节

适合原稿超过单次差异审阅上限，但只想先检查几个完整章节的情况。原稿限 UTF-8 TXT、LF/CRLF、8 MiB 和 80,000 行。沿用[跨章审阅清单](CROSS-CHAPTER-REPETITION-REVIEW.md)：先确认完整原稿 SHA-256 和全部章节起点。用 `--chapter` 逐个指定清单中的章序号，每次最多 8 章。在原文顺序审阅，不调用 LLM。

```powershell
$env:PYTHONPATH = 'src'
python tools/review_cleaner_chapters.py manuscript.txt scope.json chapter-review.json --chapter 2 --chapter 6 --profile no-ad-rules --smart-linebreak
```

所选章的原文范围包含章名，从原始字节中截取，到下一确认章名、已识别卷名或文件末尾。报告含原稿与清单指纹、章节原字节和字符区间、该章试算稿和完整差异报告指纹；差异行号是章内相对位置。重复行仍可能有不同的差异对齐，不能把这些记录当作唯一编辑轨迹。报告 SHA-256 对应差异对象按 ASCII 转义、两空格缩进、末尾 LF 的 JSON 序列化。

章超出单次 512 KiB 或 2,400 行、没有正文、含作者专门声明的保护范围时，单列待处理，不截取一部分伪装成已审；发现原稿失配、章名歧义、总源越界则不写报告。原差异工具自身的明细上限触发时，章标为不完整。这里只独立试算所选章，不代表整本书同样清洗的结果。不创建候选稿、不自动重组、不改原稿，亦不授予任何发布批准。
