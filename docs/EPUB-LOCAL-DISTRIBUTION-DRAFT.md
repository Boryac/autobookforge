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

## 交付前检查目录跳转（可选）

    python -B tools/check_epub_toc_delivery.py .\book.epub --sha256 源EPUB摘要

这项离线检查读取实际 EPUB 3 的目录，确认普通本地链接指向书脊中的 XHTML 文件；带片段的链接须在目标文档内命中唯一 ID。同名章节无须匹配文字，检查只看准确的链接。目录为空、链接不在书脊、片段缺失或重复、外链与超出检查范围的 URL 均不能通过。支持不超过 32 MiB 的本地快照，退出码 0 表示此项检查通过，1 表示需检查；诊断不回显链接或书稿正文。它不跟随链接、提交发行或判断平台规则，也不替代 EPUBCheck、设备实测或出版验收。

## 再次使用前核对已保存的草案

准备使用一份之前保存的草案时，使用独立保留的 EPUB 摘要、输入声明和原先确认的 accept 值，不要从待核对草案反抄这些值：

    python -B tools/prepare_epub_distribution_draft.py verify .\book.epub .\draft-fields.json .\draft.json --sha256 原来确认的EPUB摘要 --accept 原来确认的accept值

命令重新验证 EPUB 当前快照与包内 ISBN，再核对草案的全部字段，包括发行渠道标签、币种与金额文本。忽略 JSON 空白与字段顺序，但不接受重复字段、额外字段或值变化。匹配时返回 verified_local_draft，且草案状态仍是 draft_not_submitted；不重写原文件、不提交发行、不鉴定 ISBN 的授予或权属。原先确认的值只是本地一致性依据，不是数字签名或平台审批。若主动更新了价格声明，请重新预览和确认，并另写一份草案。

Web 工作台转出 EPUB 后，先核对当前文件指纹，再主动点「检查 EPUB 目录链接」。此操作使用与离线脚本相同的目录目标检查，服务器重新核对快照，不回显包内路径、目录文字或原稿。结果不验证真实阅读器，也不构成发布批准。
