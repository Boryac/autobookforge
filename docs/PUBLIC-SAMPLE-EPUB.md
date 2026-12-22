# 生成单独的公开试读 EPUB

## 在 Web 从已核对选段生成

在 EPUB 结果中核对文件指纹，进入「查看文字结构」，把允许公开审阅的精确段落加入本地选段。
打开「从已选段落制作试读 EPUB」，另填**公开**书名、署名、语言和试读说明。
链接和试读标记可选。先点「核对试读范围」，检查章节和段落数，再明确确认公开范围，点「生成并下载试读 EPUB」。

Web 发送所选条目、标题及段落的 SHA-256 和你填写的公开字段，不发送复制的正文。
预览只返回范围和指纹，不生成文件；下载重新核验 EPUB、选段和字段，再生成并核对独立 EPUB。
换书、换选段或修改公开字段后须重新核对。试读只下载，不会分享或发行。

## 用本地命令制作

本地生成新 EPUB，不触碰原书，也不会上传或发行。先用公开选段审阅工具的 JSON 格式列出**明确获准公开**的 EPUB 阅读顺序编号、标题和纯正文段落。目标章、段落文字和顺序必须与最终源 EPUB 完全匹配。

另存公开说明 JSON，例如：

    {
      "schema": "autobookforge.epub-public-sample.v1",
      "title": "公开试读书名",
      "author": "公开署名",
      "language": "zh-Hans",
      "notice": "这是明确选定的公开试读段落。",
      "cta": {"label": "查看正式发布信息", "url": "https://example.org/book"}
    }

标题、署名、语言和试读说明必须填写。可删去 cta；如填写，只接受作者明确指定的一条短的公开 HTTPS 链接，不接受账号密码、查询参数或片段。工具不会访问链接。

    python tools/prepare_public_sample_epub.py preview .\book.epub .\public-selection.json .\sample-info.json --sha256 源EPUB摘要
    python tools/prepare_public_sample_epub.py create .\book.epub .\public-selection.json .\sample-info.json .\sample.epub --sha256 源EPUB摘要 --accept 预览返回的accept值

预览把源文件、确切选段和每个公开字段绑定在一起；改动后须重新预览和确认。生成后程序重新打开实际 EPUB，核对公开元数据、包内阅读顺序和实际公开段落。试读不继承原书封面、图片、未选正文、私有书名、署名或源文件标识。新文件必须此前不存在。

试读是最小正文结构，不复制原书样式，不等同于完整章节或出版审批。作者须确认公开权限并自行决定是否分享。

## 可选试读标记与编辑版式

作者可在公开说明 JSON 增加 presentation: {"style":"editorial","sample_label":"试读 · 原稿选段"}。标签为明确提供的单行 1–64 字符，作为可读原文字段加在试读说明和每个选段文档开头；禁用样式仍存在，不是图片水印、遮挡层或 DRM。不填写则保持原来最小结构。新增固定本地 CSS 提供正文版心、行距、章节间距和可见链接焦点，不加载外部字体或资源，也不继承私人原书的 CSS。预览摘要绑定标签和方案，变化后必须重新明确批准。

实际合成《潮汐札记》源 EPUB 的六个已明确选定纯正文段生成五个 spine 文档的独立试读，实际 EPUB SHA-256 42e7ed0d10c1b77fdc34f472f39e1b8ac40af8c2e245f84ed1add4d142a50709，7,930 字节。未继承原图、版本历史或源摘要，逐个核对实际标签、原文和固定 CSS。静态整书预览本地 public-sample-editorial-3tlfsyik/review.html，SHA-256 0d83aafff67a7d77b4ecd05116747c3cd698fb3e3ecd6f7cfd84f76b5b7f6154。没有共享或发行，没有出版、版权或真实读器认证。
