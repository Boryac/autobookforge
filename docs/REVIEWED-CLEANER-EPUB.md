# 从完整批准的清洗候选直接生成独立 EPUB

不再次运行清洗、重排猜测、模型或自动修订。先用 REVIEW-CLEANER-FIDELITY / APPROVE-CLEANER-DRAFT 审阅整体候选，保留原稿、实际报告、确切作者决定和候选 TXT。再对该候选明确确认章节序列，利用既有 confirmed_chapter_scope JSON；其源摘要必须绑定该候选而非旧稿。不得省略未选正文、卷首或卷标题；本路线发现章外非空文字、空章或另标已保护内容时拒绝，另行采用显式结构/前后置内容出口。作者明确提供书名、署名及语言。

    python tools/export_reviewed_cleaner_epub.py original.txt review.json decision.json candidate.txt confirmed-candidate-scope.json NEW.epub --title 书名 --author 作者 --style literary

重新计算原先认可的清洗结果，核对实际候选字节；只使用确认的每章内容构造 BookSplit，不再调用生产 cleaner 或启发式 split。保留常规 EPUB 回流渲染和完整显式围栏代码，原始 TXT 的行结束符/正文显示并非纸书分页保证。实际临时 EPUB 必须通过既有结构自检后才向新文件写入，不覆盖任何原始文件。输出含原稿、报告、决定、候选、确认范围和真实 EPUB SHA；明确 second_cleaning_performed=false 与 publication_approved=false。

已实际 CLI 复核两章合成 UTF‑8/CRLF 书稿，清掉明确导航及广告而保留合法网址和围栏内同形文字、代码空白和 XML 特殊字符。确认候选生成真实 EPUB，自检通过、两章正文及源文件约束均通过。无在线发布、阅读器或印刷认证。
