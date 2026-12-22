# 生成单独的公开试读 EPUB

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
