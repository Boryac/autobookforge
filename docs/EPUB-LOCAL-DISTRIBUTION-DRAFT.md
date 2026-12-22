# 本地 EPUB 定价与发行草案

这个命令只创建一份本地 JSON 草案，不提交发行、下单、收款、推荐价格或查询市场。先核对当前 EPUB 的 SHA-256，并准备作者确认的公开内容：

    {
      "schema": "autobookforge.epub-distribution-declaration.v1",
      "public_title": "公开书名",
      "publisher_label": "作者指定的发行方名称",
      "channel_label": "作者指定的试行渠道",
      "expected_isbn13": "978-0-306-40615-7",
      "price": {"currency": "CNY", "amount": "19.90"}
    }

使用你已确认的 ISBN；示例不是号段分配。当前 EPUB 必须明确声明同一个有效 ISBN-13；缺失、不同或歧义都拒绝。发行方和渠道只是标签，不代表认证、联网或已被接收。

金额是作者输入的十进制**文本**，不换汇、不推断价格。CNY、USD、EUR、GBP、HKD、TWD、CAD、AUD 需要两位小数；JPY、KRW 使用整数。支持非负金额，整数部分最多六位。

    python tools/prepare_epub_distribution_draft.py preview .\book.epub .\draft-fields.json --sha256 源EPUB摘要
    python tools/prepare_epub_distribution_draft.py create .\book.epub .\draft-fields.json .\draft.json --sha256 源EPUB摘要 --accept 预览的accept值

预览绑定同一份 EPUB 与全部公开字段；改价或改其他字段后须重新确认。输出状态固定为未提交草案，文件必须此前不存在。不会复制源书正文、私有标题、原路径或其他标识，也不会改变原 EPUB。
