# 实际 HTML 代码保护清洗

仅处理显式保存到本机的 HTML 和其精确 TXT 投影，不联网、不执行脚本，不在任意 TXT 中猜测代码。首先用已有工具产生 TXT 和保护区清单：

    python tools/extract_saved_html.py saved.html extracted.txt --protected-rows protected.json

清单记录源 HTML 与投影文本摘要、物理行数及明确 pre/code 的整行范围。有行内代码时保护整行，不试图猜测或改写其中一段。保留 HTML 源文本的换行投影，不声称完全等同浏览器 DOM；普通引用、正文链接与脚注保持。

## 逐字核对清洗候选

    python tools/review_saved_html_cleaner.py preview saved.html extracted.txt protected.json NEW-review.json NEW-preview.txt --html-sha256 EXACT_HTML_SHA --profile with-ad-rules --smart-linebreak --normalize-spaces

工具重新运行精确提取并确认实际 TXT 及保护清单，两者不一致就拒绝。上限为 512 KiB、2400 物理行与 64 变更组（超出组数只做截断审阅，不能被批准）。生产清洗器收到经确认的独立原始行集合，在进入广告识别、元数据移除、空格统一、标题判定和段落合并之前保留这些行。报告返回原始→候选实际行号，逐行字符完全一致、连续区段不分离；一般换行规范为 LF，源文件字节始终保持不变。报告只含摘要、范围及计数，不回显原文代码。未批准的 TXT 单独写出，报告仍不是出版审批。

完整对照确认后，单独建立 UTF-8 决定 JSON，包含 schema=autobookforge.html-cleaner-decision.v1、decision=accept、html_sha256、txt_sha256、review_sha256、candidate_sha256，均为实际确切摘要：

    python tools/review_saved_html_cleaner.py accept saved.html extracted.txt protected.json NEW-review.json NEW-preview.txt decision.json FRESH-accepted.txt

重新计算当前精确报告和候选；有任何哈希、内容、选项、更改区间或保护清单不一致即拒绝，截断报告不能批准。只写新 TXT，不覆盖源、提取稿、报告或现有候选，不自动发布。若同次写出报告成功而候选路径后续发生冲突，仍只有未批准报告；没有多文件原子性或多人同步保证。

真实官方 Python 中文文档授权范围在内存复核：选段 18 个非空 pre 块，在普通 TXT 清洗仅 2 个逐字保留，明确保护后 18/18；187 源行全部精确映射，56 变更组未截断。对整页 28/28（226 行）也全部保留，但 76 组变化使报告截断，不能批准。原版 Python、源证据和真实 Tauri 设备验收边界见 P0 验收及真实语料台账。
