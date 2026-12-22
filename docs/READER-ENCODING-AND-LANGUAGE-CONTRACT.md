# Reader：编码与语言约定

本文区分 Reader 的 JSON 文件和 EPUB 出版资源，避免把字节编码、内容语言与文字方向混为一谈。

## Reader JSON：先核对字节，再替换书库

| 路径 | 当前行为 | 后续验收 |
| --- | --- | --- |
| 随站点打包的书库 | 限量读取，严格按 UTF-8 解码；需要精确版本绑定时，以原始文件字节计算摘要。 | 继续保留原始字节摘要，不用解码后的文本替代。 |
| 手动导入本地书库 | 已严格按 UTF-8 读取本地 JSON；文件与读取结果均受 8 MiB 上限约束。解码成功后才进行 JSON 和结构校验，失败时保留当前书库、原文、路由和阅读位置。 | `9569639`：定向 JSDOM 测试 1/1。损坏文件不替换现有书稿，合法 BOM 文件可打开，正文中正确编码的 U+FFFD 保留。 |
| 手动选择完整修订清单或增量 | 先限制文件大小，再从 ArrayBuffer 核对实际字节数并严格解码 UTF-8；随后验证完整清单，或校验增量基线和重建结果的摘要。切换仍须单独确认。 | `fd522f7`：本机 JSDOM 定向 3/3。无效字节的完整清单和摘要绑定增量均未产生修订选项，当前路由和正文 DOM 保持不变；有效 BOM 增量保留正文 U+FFFD，先暂存，再按确认切换。 |

- 使用 FileReader.readAsArrayBuffer 保留现有异步读取和中止机制，再用 TextDecoder 的 UTF-8 严格模式。坏字节应给出稳定的编码提示，不展示原稿片段，也不能让已被取代的读取覆盖新选择的状态。见 [W3C File API](https://w3c.github.io/FileAPI/#readAsArrayBuffer) 和 [WHATWG Encoding](https://encoding.spec.whatwg.org/#dom-textdecoder-decode)。
- 可以兼容一个前置 UTF-8 BOM；它不属于 JSON 内容，也不应从正文中删除合法编码的 U+FEFF 或 U+FFFD。需要精确绑定时，原始摘要仍包含文件中实际存在的 BOM。网络交换的 JSON 不应生成 BOM。见 [WHATWG TextDecoder](https://encoding.spec.whatwg.org/#interface-mixin-textdecodercommon) 和 [RFC 8259 §8.1](https://datatracker.ietf.org/doc/html/rfc8259#section-8.1)。
- 8 MiB 是文件读取上限，不是运行内存上限。原始字节、解码字符串、解析后的结构和当前界面可能短暂共存。

## EPUB XML 与内容语言

- 本文的严格 UTF-8 约束仅针对 Reader JSON。EPUB 3.3 允许 XML 出版资源使用 UTF-8 或 UTF-16，并推荐 UTF-8。不能据此拒绝符合规范的 UTF-16 EPUB XML。见 [EPUB 3.3 §3.9](https://www.w3.org/TR/epub-33/#sec-xml-conformance)。
- EPUB 的 dc:language 是使用 BCP 47 标记的出版物语言，不会自动成为每个资源的语言。正文与局部文本应按其实际语言标记；中文界面操作文字应单独标注，不能为了按钮的朗读而重标作者正文。语言标记与从左到右、从右到左的方向也应分开处理。见 [EPUB 3.3 的 dc:language](https://www.w3.org/TR/epub-33/#sec-opf-dclanguage) 和 [W3C HTML 文内语言指南](https://www.w3.org/TR/i18n-html-tech-lang/#indoc)。
- `ac917b7`：本机 JSDOM 注释导航测试 3/3。阿拉伯语章节和原作者注释保持原有 RTL 及文字；三个中文导航按钮明确标注 zh-CN / LTR。字号重排后仍能返回原段落与位置。未运行已安装阅读器或辅助技术测试。

修订回归没有刻意让两次未完成的读取竞速；原有选择代次、当前目录和路由保护仍在读取后与校验后执行。以上均为本机 JSDOM 证据，不是 EPUB 合规、已安装阅读器或辅助技术认证。
