# 预览并修补 EPUB 中缺失的主语言

这个本地工具只处理**未声明主语言**的 EPUB。作者先明确指定支持的标签，例如 `zh-Hant`、`en-GB` 或 `ja`。工具不根据正文猜语言，也不会覆盖已存在的语言声明（包括空值或冲突）。

## 先预览，再生成新文件

从 Web 的文件指纹，或本地 SHA-256 工具，抄取原 EPUB 的小写摘要：

    python tools/repair_epub_primary_language.py preview .\book.epub --sha256 原文件摘要 --language zh-Hant

预览只检查并返回一个绑定原文件和指定标签的 `accept` 值。确认无误后，用它显式生成此前不存在的副本：

    python tools/repair_epub_primary_language.py apply .\book.epub .\book-lang.epub --sha256 原文件摘要 --language zh-Hant --accept 预览的accept值

新文件会重查包结构与静态线索。程序逐个核对 ZIP 条目顺序，逐字节比较除 OPF 之外的条目内容，并确认 OPF 仅插入一条主语言声明。ZIP 容器会重新打包，不保证压缩流或 ZIP 元数据逐字节不变。

支持常用且明确列出的 BCP 47 标签子集，不查询登记。只有简单且不带签名、加密或权利包装的 EPUB 可以修补。原文件永远不改，不上传或发布，不替代 EPUBCheck、实际阅读器检查或出版审核。
