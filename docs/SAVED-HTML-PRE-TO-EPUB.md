# 已保存网页的 `<pre>` 转为显式 EPUB 代码块

先生成[普通 TXT 和保护行副文件](SAVED-HTML-IMPORT.md)并核对。若希望导出的 EPUB 用代码块而不是正文样式显示网页的 `<pre>`，可另行准备一个全新 TXT。此操作不改普通候选、不自动识别普通文字或行内 `<code>`，也不改原 HTML。

```powershell
python tools/prepare_html_pre_fence_candidate.py saved.htm candidate.txt candidate-rows.json author.json fenced.txt
```

`author.json` 应含 `schema: "autobookforge.saved-html-pre-fence-decision.v1"`、`decision: "prepare-fenced-copy"`、`html_sha256`、`txt_sha256` 及保护行文件原始字节的 `protected_rows_sha256`。工具重新提取并核对确切 TXT、原样 JSON 和实际 HTML `<pre>` 输出区间。其他行里若已有像围栏的标记则拒绝，不替作者猜测。每块使用不会与代码混淆的独立围栏（最多 64 个同类字符）。

生成的只是一份可复核的新 TXT，普通正文不变，代码原有缩进、制表符、空行和尾随空格保留。为让 Markdown 闭合围栏另起一行，若块原本最后一行没有分隔符，会加一个结构性 LF，输出回执 `framing_lf` 会逐块标明；不声称 EPUB 保留了原先“没有最后换行”的状态。EPUB 路线只规范化行分隔符，不重写行内文字。再按[显式代码块](EXPLICIT-CODE-FENCES-EPUB.md)导出，`<pre><code>` 的表现仍需真实阅读器验收。工具不执行代码、不发布成品。
