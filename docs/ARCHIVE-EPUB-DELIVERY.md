# 归档、核对和另存 EPUB 快照

这个本地命令把一份已核对的 EPUB 和最小回执装进新 ZIP。原 EPUB、已有 ZIP、网页任务和书稿都不会改变。它不上传文件，也不是项目回滚。

## 归档一个现有 EPUB

使用 Web 的「核对 EPUB 指纹」结果，或先在 Windows 用 PowerShell 获取同一份本地文件的 SHA-256：

    $sha = (Get-FileHash -Algorithm SHA256 .\book.epub).Hash.ToLowerInvariant()
    python tools/archive_epub_delivery.py create .\book.epub .\delivery-01.zip --sha256 $sha

ZIP 只含固定的 `book.epub` 和 `receipt.json`；不会写入原路径、用户身份或项目配置。

## 核对与恢复单独副本

    python tools/archive_epub_delivery.py inspect .\delivery-01.zip
    python tools/archive_epub_delivery.py restore .\delivery-01.zip .\recovered-01.epub --sha256 $sha

检查会重新核对包内字节、大小和回执；恢复保存到明确命名、此前不存在的 EPUB。需判断当前文件是不是同一快照时，可在检查命令附加：

    --current .\current.epub --current-sha256 当前文件的小写SHA256

`current_matches` 只表示两份文件的准确字节是否完全一样，不能说明语义或排版是否相同。

命令支持最多 32 MiB、能通过受限容器与 XHTML 阅读顺序检查的 EPUB。目标文件所在目录须已存在，且文件系统须支持同目录的独占硬链接创建；不支持时安全拒绝，不覆盖或退回原地写入。不替代 EPUBCheck、审阅或出版审批。
