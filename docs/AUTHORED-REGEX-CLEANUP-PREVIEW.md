# 自写正则：只预览命中位置

这个工具只接受你亲自写的本地表达式和明确选中的原稿行。不运行 Legado 或其他外部包中的正则，也不把表达式写入清洗配置。报告不含匹配文字、原稿摘录或替换文本。

```powershell
python tools/preview_authored_cleanup_regex.py book.txt regex-request.json locations.json
```

请求 JSON 字段：`schema: "autobookforge.authored-regex-preview-request.v1"`、`origin: "user-authored-local"`、原稿 `source_sha256`、自写 `pattern`、`allowed_lines`（最多 32 个、从 1 起算的物理行号）和 `protected_lines`（额外禁止处理的行号，可填 `[]`）。原稿最多 128 KiB，表达式最多 200 字符，传给匹配进程的每行最多 512 字符。首个正文行、明确的标题/引文、代码围栏、链接和版权内容保持隔离，未选行不传给进程。

匹配在独立的 Python 标准库进程中进行，使用 `re` 语法，不承诺 Java 正则兼容。超时（1 秒）时终止匹配，不写半份报告；不接受零宽命中。最多回传 64 条位置，其中行号从 1 起算，行内 Unicode 码点偏移从 0 起算，末端不含。达到上限时会标注是否截断。报告只给定位线索，不是自动替换、删行或出版批准；原稿不改动。
