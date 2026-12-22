# 作者指定的原文保护行

不依靠诗歌、剧本、公式和代码的自动推断。对于不带 HTML 语义的普通 TXT，作者可对原稿指定必须原样保留的物理行，适用于诗行、对白、代码、数学、引用及版权。输入仅接受小于等于 512 KiB 的 UTF‑8 和明确保护范围；大书须采用分章或按需范围，不能声称未选区已通过。

声明为 JSON：schema 为 autobookforge.author-protected-txt.v1，source_sha256 是原始 TXT 全部字节摘要，ranges 是有序互不重叠的 start_row/end_row（1 基、含两端）和 kind。允许 poetry、dialogue、script、code、formula、verbatim、citation、copyright。作者本人审阅选择；不会从题材猜测。

    python tools/review_author_protected_txt.py preview SOURCE.txt scope.json NEW-review.json NEW-preview.txt --profile with-ad-rules --smart-linebreak --normalize-spaces

真实生产 cleaner 在广告识别、元数据、空白统一、标题及重排前保护所选行，报告源行到候选实际行映射并逐字核对。连续保护行序列必须连续匹配，包括空白。源文件不变，候选正常 EOL 为 LF；UTF8 输入只消费一枚传输 BOM，作者有意保留的额外 U+FEFF 不删除，候选若以其开头再加单独传输签名，以便重导入不误吞。

原稿、范围、候选、报告逐项核对并由作者实际接受后，另建决定 JSON，schema=autobookforge.author-protected-cleaner-decision.v1，decision=accept，source_sha256、scope_sha256、report_sha256、candidate_sha256 全部为实际确切数值：

    python tools/review_author_protected_txt.py accept SOURCE.txt scope.json NEW-review.json NEW-preview.txt decision.json FRESH-accepted.txt

输出只为独立新 TXT；截断、范围不匹配、摘要过期、已有目标、行内容/顺序变化均拒绝。报告无正文摘录，不是出版标记。真实公版《牡丹亭》第十齣独立复核：普通清洗只逐行保留 3/46 个指定非空行，明确保护后 46/46，还保留指定 10 个空行；当时是在内存调用生产清洗 API，未声称已用此 CLI 导出该公开作品。实际 CLI 的独立合成诗剧/公式测试证明从新文件预览到独立批准的相同保护机制。
