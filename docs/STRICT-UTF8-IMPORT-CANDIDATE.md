# 生成供 Studio 手动导入的 UTF-8 候选

原稿编码不清楚，或者要明确用 Big5、GB18030 等编码时，可先生成一个新的本地候选，不覆盖原稿。工具只做严格解码转写，不清洗、不中译，不改组合字符或换行，不会自动打开、修改或导入 Studio 项目。

在能运行项目 Python 命令的目录，先用 PowerShell 的 Get-FileHash 等工具取得原文件 SHA-256（转为小写），再指定原稿和**尚不存在**的新目录：

    python -B tools/prepare_utf8_import_candidate.py .\manuscript.txt .\import-candidate --sha256 原稿摘要
    python -B tools/prepare_utf8_import_candidate.py .\manuscript.md .\import-big5 --sha256 原稿摘要 --encoding big5

省略编码只接受明确的 Unicode BOM 或有效 UTF-8。需要时可显式选 utf-8、utf-16-le、utf-16-be、utf-32-le、utf-32-be、gbk、gb18030 或 big5。与 BOM 冲突、无法严格解码、包含 NUL、空文件或摘要不符则拒绝。输入最多 4 MiB，UTF-8 候选最多 8 MiB。若解码后正文确实以 U+FEFF 开头，候选会附加一个 UTF-8 传输签名，避免只剥一层 BOM 的读入器把作者字符当成签名删掉。

命令成功后，目录中会有 candidate.txt 或 candidate.md，以及最后写入的 receipt.json。回执给出源文件和候选的 SHA-256、字节数、所选编码及签名状态，不包含正文或路径。没有完整有效回执，或候选摘要不匹配时，不要导入。核对候选摘要后，在 Studio 的“导入文件”中手动选择候选。该命令不是 Tauri 原生严格导入，也不替代导入后的版式和章节核对。
