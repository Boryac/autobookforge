# 已保存网页 → 待审 TXT

只转换明确指定、已保存到本机的 UTF-8 HTML（最多 2 MiB）。不会访问网址、运行脚本或就地修改原文件；只创建尚不存在的 TXT。

```powershell
python tools/extract_saved_html.py captured.htm candidate.txt
```

技术文档可同时写一份新 JSON，记录实际输出里的代码行，不改 TXT 字节：

```powershell
python tools/extract_saved_html.py captured.htm candidate.txt --protected-rows candidate-rows.json
```

副文件包含精确 HTML / TXT 的 SHA-256、总行数及 `<pre>` 和 `<code>` 输出涉及的行区间，不含 HTML、书稿文字或代码内容。行号从 1 起算，首尾都包含；CRLF、LF、CR 都算一个分隔符，结尾分隔符产生的空行计入总行数。块中原有空行也受保护；行内代码会保守地保护所在整行，`<pre><code>` 不重复记录。副文件最多 4096 个实际字面边界；未闭合或错配的字面标记在此模式下拒绝生成两个文件。再次清洗或审阅前应先核对副文件与确切 TXT 的摘要和行数。

Sphinx 文档标题末尾有时自带用于复制深链接的 `¶`。只有位于标题内、明确标为 `headerlink`、使用已知定位提示和本地片段地址、可见文字仅为 `¶` 的完整链接才会略去。普通 `¶`、正文交叉引用、脚注及有其他可见内容的链接保留。旧版本生成的含定位图标 TXT/副文件与新版不同，须重新配套生成。

输出保留正文顺序、标题级别（`#`）、段落及显式换行；预格式文本与行内代码保留空白，字符实体按 HTML 解码。普通网页链接保留显示文字及括号内原目标，不访问或改写；不受支持的链接仍保留显示文字。页眉、页脚、注释、引文和普通侧栏不按外观猜测删除。只忽略页面元数据、脚本、样式、模板、内嵌框架、语义导航及明确标为广告的容器；如果排除区域没有闭合，拒绝输出，避免误吞正文。网站布局、动态网页、CSS 隐藏、广告样式名都不会被推断；这不是浏览器渲染、广告分类器，也不是对 EPUB 的导入操作。

建议比对 TXT 与原网页后再选它作为排版或进一步清洗的输入。普通 TXT 默认流程不经过本工具。

此路径使用 [Python HTMLParser](https://docs.python.org/3/library/html.parser.html)。[Mozilla Readability](https://github.com/mozilla/readability#readme) 和 [Trafilatura](https://trafilatura.readthedocs.io/en/latest/extraction-overview.html) 针对文章抽取使用额外的 DOM 或内容分区策略；这里选择依赖更少、删除范围更窄的候选导出。
