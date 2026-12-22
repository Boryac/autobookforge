# 中文 TXT 清理：编码、规范化、乱码和分词选型

这四件事应分开：**原始字节解码 → 只报告的乱码诊断 → 可核对的编辑清理 → 分词索引**。编码猜测不是恢复证明，分词也不是更改正文的理由。小说可能有繁简混排、异体字、全角章号、制表空格和诗句断行，默认原样保留。

## 上游与适用边界

| 候选 | 开源与维护证据 | 本项目选择 |
| --- | --- | --- |
| [Unicode UAX #15](https://www.unicode.org/reports/tr15/) + [Python unicodedata](https://docs.python.org/3.13/library/unicodedata.html) | 规范随 Unicode 版本更新；[Unicode 数据许可](https://www.unicode.org/license.txt)、[CPython PSF 许可证](https://docs.python.org/3/license.html)。本机 Python 3.13.16 的 UCD 是 15.1.0，不假设与最新规范数据版本一致。 | 仅用于明确需要的比较键或诊断。不可直接对整部手稿跑 NFC/NFKC；保留原始码点、特殊空白与异体字选择符。 |
| [ftfy](https://github.com/rspeer/python-ftfy) | [Apache-2.0](https://github.com/rspeer/python-ftfy/blob/main/LICENSE.txt)；[PyPI 6.3.1](https://pypi.org/project/ftfy/6.3.1/) 发布于 2024-10-26。 | 已经成为 Unicode 的常见可逆乱码可作为可选建议；若将来获批准试用，只考虑窄的编码修复路径，不能把整套文本修改当作字节检测，也无法找回已被 U+FFFD 替代的字。离线未安装、未实测。 |
| [OpenCC](https://github.com/BYVoid/OpenCC) | [Apache-2.0](https://github.com/BYVoid/OpenCC/blob/master/LICENSE)；[1.4.2 发布物](https://pypi.org/project/OpenCC/1.4.2/)可见 2026-08-22 的 Windows CPython 3.13 wheel。 | 仅限作者明确请求的繁简或地区词汇衍生版。先预览逐段差异，保护人名、古籍引文和书名；不应当成 TXT 解码、消乱码或自动修复。离线未安装、未实测。 |
| [jieba](https://github.com/fxsjy/jieba) | 上游 MIT；[PyPI 0.42.1](https://pypi.org/project/jieba/0.42.1/) 的已核实发布日为 2020-01-20，不能把仓库可访问当作活跃发布。 | 仅用于检索、词频或编辑提示，保留原文字段和字符位置，不给小说正文插空格或改写。离线未安装、未实测。 |
| [Rust regex](https://github.com/rust-lang/regex) | 上游 MIT 或 Apache-2.0；当前主库和 Studio 的 Cargo.lock 锁定 1.13.2，主库还锁有 `unicode-normalization` 0.1.26。此次未构建 Rust。 | 若后续采用外部规则，限制模式和输入大小后可用于小型受控规则集；不支持常见 Java 后顾、反向引用，不能借此直接跑 Legado 或 JavaScript 替换。P0 更宜先用可信的明确字面规则。 |

Python 项目已声明 `charset-normalizer>=3.0`，实测解释器安装 3.5.3。未检测到 ftfy、OpenCC、jieba，也未安装依赖或复制词典/上游规则。

## 无依赖合成实测

原解码路径对 UTF-8 BOM、普通中文 UTF-8 和 UTF-16 BOM 三组复现正确。风险出现在短样本与伪装成有效字节的乱码：

| 合成输入 | 旧自动路径实际结果 |
| --- | --- |
| GB18030 编码的「𠮷與長街」 | 猜成 CP1251（0.5），错字；已知 GB18030 严格解码可复原。 |
| Big5 编码的「臺灣繁體」 | 猜成 Johab（0.5），出现韩文；已知 Big5 严格解码可复原。 |
| UTF-8 字节被当 Latin-1 读过，再保存为有效 UTF-8 | 猜成 UTF-16BE（0.5）并二次破坏显示。已知错误链时，标准库的严格逆变换能复原；不能把这一链条猜作通用改法。 |
| 含替换符的「原稿�臺灣」 | UTF-8 解码只是保留 U+FFFD，缺字没有恢复。 |
| 字节 `ff ff 00 81` | 无 BOM 的 UTF-16 回退返回 U+FFFF 与一个韩文字；不是可靠识别。 |

局部对照：NFKC 把 `第１２章　ＡＢＣ` 改成 `第12章 ABC`，把 `⑫ Ⅳ x²` 改成 `12 IV x2`，并用普通空格替代诗行的全角缩进；连 NFC 也会把兼容汉字 `豈` 改成 `豈`。UTF-8 BOM 按字节识别和明确的文本规范化应是两个决定。

**优先顺序**：原始字节不变；可信 BOM 与严格 UTF-8 优先；明确指定 GB18030/Big5 时严格按指定解码；对冲突或短小无 BOM 字节展示候选而非替作者选稿。乱码修复只给出局部预览，既不把正常外语当乱码，也不承诺修复已丢字内容。
