# 把一份实际电子书从封面到最后一章一起复看

使用原生 EPUB 的准确 SHA-256 和本地专用验证目录，生成完整声明 spine 的一个离线 HTML。它包括可提取的封面、目录、扉页和所有章文档，而非只抽取最精彩的一章。每次只显示一个沙箱静态文档，可切换 320/778px 预览宽度和样式开关。最多 16 个声明文档、32 MiB EPUB、8 MiB 最终 HTML；失败时不写入不完整的样张，不覆盖已有文件，不访问网络或运行 EPUB 脚本。保留真实文本和已存在图片；不保证导航跳转、读器分页、字体、印刷、视觉或出版批准。

    python tools/prepare_book_preview_board.py VALIDATION_ROOT BOOK.epub EXACT_SHA256 NEW_REVIEW.html

原样保留同一本书的准确归档摘要，限定本地输入。静态板含原文及图片，不能未经批准分享给第三方。

## 实际合成文学短书：潮汐札记

实际 EPUB SHA-256 41841acfb3910b82a237f591af85fb022a59b1c8eeac22e1b542183f5f0431e7，源稿 SHA-256 18e5c523fd1fec32ef6e5a9a5b04064e33e41473a89dcdc70f912ee76f4af740。三个章节，六个完整 spine 文档，内置暖白 folio 封面、目录、实时文字扉页及三章节。四种精确原著结构：第一章章前引语和两组诗节，第二章真实书信，第三章日期与事件记录；两张原创章首图与两个装饰底纹均在实际归档中核对字节摘要。无虚构出版社字段，不调用 LLM；结构自检通过。

本地验证目录 littoral-book-proof-f0am5j02，book-review.html 1,074,304 字节（SHA-256 dcdee2de056d175a1d2b68295e7ca5428f35a39411500384af74df6be59a2951）。本轮已目视内置封面与另行生成的两款原创海岸插画封面候选；完整保留图版款构图更连贯，通栏深色款更醒目但裁去边框。两款在 cover-art-pack/candidate-pair 中，技术尺寸预检无 HOLD，未记录人工通过、不替换 EPUB 内默认封面：contained-plate 摘要 898bd4262567ba264993e82c7a3daca5ebc65660188a0f86fd2863d7b2e7190e；full-width-panel 摘要 c65ddac31f68c693c2a06c322d7d18846c9fd81ae9746eed65f17815c3c58338。完整静态板尚未逐章实际目视；不得当作出版级认证。

另外用本地 jsdom 实际逐一切换完整静态板的六个文档、320px 宽度和 CSS 关闭状态，确认同一 iframe 与摘要显示匹配；此行为验证不是视觉渲染证明。
