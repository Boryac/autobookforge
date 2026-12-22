# 准备公开选段审阅包

只交给审阅者你明确标为公开的文字，不必分享整份 EPUB。这个本地命令既不上传文件，也不发送邀请或批准出版。

1. 从 EPUB 阅读顺序找到确切条目编号（从 1 开始，包含导航等包内条目），并核对最终 EPUB 的指纹。
2. 另存 UTF-8 JSON，指定条目的准确标题、按原顺序列出的公开纯正文段落。以下为结构示意，不是书中内容：

    {
      "schema": "autobookforge.epub-public-excerpt-selection.v1",
      "chapters": [{"ordinal": 3, "title": "公开章节", "paragraphs": ["明确获准公开的一段文字。"]}]
    }

3. 先预览，确认选段、成员摘要与源文件无误：

    python tools/prepare_epub_review_excerpt.py preview .\book.epub .\public-selection.json --sha256 原文件摘要

4. 使用预览的 accept 值另存新包：

    python tools/prepare_epub_review_excerpt.py pack .\book.epub .\public-selection.json .\review.zip --sha256 原文件摘要 --accept 预览的accept值

ZIP 只含 review.html 与 manifest.json。HTML 只呈现所选标题和正文，以及审阅提示；不带链接、图片、其他章节或样式。清单保留源 EPUB、选定 XHTML 成员和选段的摘要，不带源文件路径。审阅人可以离线打开 HTML，按内容、排版、无障碍、链接、权利材料或其他类别反馈；**这是选段审阅，不是整书审阅或身份认证**。

最多可指定 3 个章节、每章 8 段。每段必须在实际章节正文内唯一出现，且是无需富文本或隐藏属性的直属纯正文段落。文字不匹配、重复、选中导航条目、超限或源 EPUB 变化都会拒绝。只会创建新 ZIP，不覆盖源书或其他文件。
