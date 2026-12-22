# 在 Studio 核对已有的多章底纹记录

仅用于原放置与用途未变的既有记录。先使用[本地登记底纹准备工具](PREPARE-REGISTERED-WATERMARKS.md)获得成功准备后的原清单，并将工具输出的 JSON 回执另存，独立记录这个回执文件的 SHA-256。未通过登记准备的素材、章号或用途改变的素材，应先重新走本地准备流程；不能用这个界面重新指定获批章节。

1. 桌面导入尚未编辑的多章 TXT，打开「核对多章底纹清单」。
2. 选择本地 JSON 回执与其对应的原清单，填写独立记录的回执 SHA-256。Studio 核对精确字节，并显示原登记用途与原回执记录的审批摘要。它不认证审核者身份、法律权利或出版批准。
3. 在章号、章名均与原记录相同的条目中选择 2–4 条。分别明确选择各自登记的 PNG 和原来源证据，Studio 会独立计算两者的摘要。它只检查 PNG 基本结构和尺寸，最终解码由 CLI 负责。
4. 确认使用范围未变，预览并下载 studio-watermarks.json。只下载本地 JSON，不复制、更改或上传图片、原稿及证据。将新 JSON 放到同一批 PNG 的同一目录，保持 PNG 文件名不变。

    autobookforge convert book.txt --format epub --chapter-watermark studio-watermarks.json --correct-level 0 --no-cover --font-embed none -o ./watermark-preview

Python CLI 仍会对最终分章、确切标题、文件类型、摘要和解码再次校验。Studio 不运行命令，不对画面、阅读器或印刷做验收。
