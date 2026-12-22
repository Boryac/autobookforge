# 检查 EPUB 的静态无障碍线索

Web 导出完成后，打开「产出文件」，先核对 EPUB 指纹，再手动选择「检查包内无障碍线索」。检查使用与指纹对应的当前文件；文件变化后须先重新核对。

- **主语言声明**：检查包元数据中的首个主语言是否缺失或明显不合语法。不查语言代码登记。
- **替代文字**：检查未声明为装饰或隐藏的 XHTML 图片是否缺少替代文字或只有空白。不会判断替代文字内容是否恰当。
- **标题层级**：检查单个 XHTML 条目内较深的标题是否跳级，不猜测版式或整本书的编辑意图。
- **片段链接**：检查已读取的本地 XHTML 阅读顺序内，简单的片段链接是否有唯一目标。外链不会访问，无法确认的本地链接单独计入「未检查」。
- **链接的静态标签**：只核对可操作链接是否已经有简单可见文字、显式标签或非装饰图片替代文字。标题提示、复杂引用标签或外来图形等记为未检查；不计算实际辅助技术名称。
- **明确数据表**：对具备明确数据表意图的原生表格查找显式表头和可读表题。不推断单元格关系；目的不明的表格记为未检查，声明为展示用途的表格不计。

回执只显示检查项和数量，不输出原文、图注、链接地址或文件路径。「已查范围内未见问题」不等于 WCAG、EPUBCheck、阅读器实机或出版验收，也不会上传或发布文件。


## Locate known findings

The report lists up to eight concrete locations per rule, independently of the complete count. A package language item points to package metadata. Other locations are the one-based EPUB spine order and one-based occurrence of the stated native tag in that entry's original XHTML body, including hidden siblings in tag numbering. A broken local fragment points to the source link, not the absent or ambiguous destination. Unchecked cases do not receive a guessed location. The Web action opens the verified text-structure preview of that same reading entry; it does not highlight the original element and the inert preview can omit images and links. Locations contain no prose, alt text, href values, file paths, IDs, or chapter titles.


## Export a local advisory handoff

After a verified result appears, choose **Download static advisory JSON**. The Web page checks the current EPUB fingerprint again before exporting the already completed static advisory; it does not rescan the book. A missing, changed, or no-longer-current result is not downloaded. The JSON records exact artifact SHA-256 and byte count, the fixed static rule IDs, complete counts, and only the bounded locator fields listed above. It omits job IDs, titles, prose, file paths and private metadata. The file may list no findings within this scope; unchecked items remain explicit. Download is manual and local, with no upload, accessibility certification or publication approval.

## 补查各阅读条目的文档语言（本地命令）

    python -B tools/check_epub_spine_language.py .\book.epub --sha256 源 EPUB 摘要

此项独立检查读取与摘要一致的实际 EPUB，报告每个 XHTML 根元素的 `lang` 或 `xml:lang` 是否存在并符合所支持的语言标签形状。如果两者同时声明，忽略大小写后必须相同。各阅读条目可以分别声明不同语言，RTL 也不会因不同于包的主语言而被拦截；不从正文、文字方向或字体猜测语言。报告只给出一基书脊位置，不回显原始标签、路径或书稿。不检查段内语言切换、语言标签注册有效性或阅读器朗读，不代表无障碍认证。退出码 0 为此项通过，1 为需核对或当前文件无法验证。

Web 的「检查阅读顺序文档语言」使用同一个静态判定器，但不改变原六项无障碍线索报告。先核对当前 EPUB 的文件指纹，再主动点检查；服务器重新验证同一份快照、限制读取大小及文档数量，并只回报待核对的阅读顺序位置（最多八项）。替换任务或重新核对指纹会清除旧结果。检查不识别正文实际语言，不是无障碍认证。

## Locate a reported issue offline

Keep the exported JSON and the exact EPUB it describes. To resolve the spine
ordinal to its internal XHTML member (or to the OPF member for package metadata),
run from the AutoBookForge checkout in PowerShell:

```powershell
$env:PYTHONPATH = 'src'
python tools/locate_epub_accessibility_handoff.py 'book.epub' 'epub-accessibility.json'
```

The command compares the selected EPUB bytes against the saved digest and
recreates every rule count and bounded locator before reporting anything.
A stale or edited handoff returns `unavailable` without locations; regenerate
the Web advisory for the actual edition. A locator combines `member` (an
internal ZIP member, never a local destination) with the original
`tag` and one-based `tag_ordinal` within that XHTML body. Hidden elements
still count towards the ordinal. This is not a source manuscript pointer
or a byte/line offset. The command prints JSON only; it does not extract,
open a link, share, or modify either file. The output records package member
names but no chapter titles, markup contents, URLs or attribute values.
`resolved` only means the handoff was matched; `advisory_state`, unchecked
items, and incomplete locator lists remain explicit. It is not certification
or approval to publish.
