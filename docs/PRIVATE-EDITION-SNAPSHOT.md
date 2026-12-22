# 私有版本快照：保存原稿、配置与 EPUB

快照用来保留某一版的三个明确文件：一份 TXT/Markdown 原稿、一份 Bookfile 或导出配置、一份已经导出的 EPUB。工具不会扫描项目目录或收集字体、私人笔记、环境变量、密钥及其他依赖。它不联网、不发布。不要把含密钥或未清理私密信息的配置加入快照。

先核对三个文件的 SHA-256。例如在 PowerShell 运行 `Get-FileHash -Algorithm SHA256`，传入下方时将摘要改为小写。创建会拒绝被替换的输入：

```powershell
python tools/archive_private_edition.py create 原稿.txt Bookfile.toml 交付.epub 私有版本.zip --source-sha256 <原稿摘要> --configuration-sha256 <配置摘要> --epub-sha256 <EPUB摘要>
```

工具只输出各文件的名称、字节数和摘要，不回显正文或配置内容。保存创建回执中的 `archive_sha256`，用于之后从同一个 ZIP 恢复。

```powershell
python tools/archive_private_edition.py inspect 私有版本.zip
python tools/archive_private_edition.py restore 私有版本.zip 恢复目录 --archive-sha256 <创建回执中的摘要>
```

恢复只接受不存在的新目录，保持三份文件的名称和内容，不覆盖现有项目。原稿、配置、EPUB 分别最多 4 MiB、256 KiB、32 MiB。Windows 使用同一目录所在磁盘上暂存后改名，目标存在时失败。其他平台分步写入新目录；磁盘故障等中断可能留下新的不完整目录，原文件不受影响。

这是三个本地文件的字节级快照，不是加密备份，不证明 EPUB 由这份原稿或配置生成，也不证明可以重新构建。Bookfile 引用的素材、子目录和构建环境不在其中。无需恢复原稿或配置时，用已有的 `tools/archive_epub_delivery.py` 保存 EPUB 即可。

## 只用 Web 工作台准备命令

展开「私有版本快照：准备归档与恢复」。归档时选择那三个本地文件，可粘贴下载区已经核验的 EPUB SHA-256 作额外核对。恢复时选择本地 ZIP，并粘贴创建回执另存的 archive_sha256；不会把当前读到的 ZIP 指纹当作可信的原始回执。

文件仍在本机：页面不会上传、解包、创建 ZIP 或写入恢复目录。把显示的命令复制到项目根目录的 PowerShell 运行，再按提示填写实际文件路径。本地工具会重新核对所选路径下的字节，不一致就拒绝操作。浏览器本地指纹需要 HTTPS 或本机服务地址。

恢复时也可粘贴创建命令输出的完整 JSON 回执，免去手动找摘要。只有当前 ZIP 与回执的摘要相符，页面才显示回执记录的三份文件及各自字节数；记录本身不是身份、内容或出版授权证明。实际恢复仍由本地命令核对 ZIP 中各文件，再写入不存在的新目录。
