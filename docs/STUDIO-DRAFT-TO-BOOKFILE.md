# 将 Studio 草稿准备成原生 Bookfile 工程

在 Studio 选择「保存草稿副本」，再把该 JSON 和一个**尚不存在**的目标目录交给本地工具：

```powershell
python tools/studio_draft_to_bookfile.py .\autobookforge.studio-draft.json .\new-book
```

工具只生成 `new-book/Bookfile.toml` 和 `new-book/manuscript.txt`，不会构建电子书、上传稿件或覆盖已有目录和文件。原 Studio JSON 保留不变，可继续用于 Studio 里的版本对比。

检查这两份文件后，可用你已安装的原生 CLI 单独构建：

```powershell
abf build --bookfile .\new-book\Bookfile.toml
```

## 支持范围与限制

- **单章普通正文**：逐段保留，章名写入原生 Bookfile；正文每个块必须是单行普通段落。
- **一个或多个已有 H1 的章节**：各章首块必须已经是与章名逐字一致的 H1，后续各块都是单行普通段落。工具不会补写 H1，也不会扁平化引文、分隔符、其他标题或多行块。
- 句子开头若会被原生 TXT 载入误当章标记，或源稿字段、语言标签及计数不受支持，工具会报错，不创建工程。空章也不能交给本命令。
- 保留书名、署名、语言、版式预设、字号、横竖排、双语与标音开关和输出格式偏好。新工程使用固定的本地 L0 素材档位，不生成额外艺术素材；不复制本机输出路径、版权审批、原始文件编码证明或历史。原生重读时会重新分配章 ID，**不是 Studio 草稿的双向保真往返**。
- 创建过程中如果本机写盘失败，可能留下新的不完整目录，工具不会自动清理。检查后用另一个新目录重试。

程序是无第三方依赖的本地 Python 工具。验证输入上限 2 MiB、1,000 章、10,000 块、500,000 个正文字符；以目标环境实际安装的原生版本构建和验收为准。

## 把受支持的原生脚手架重新打开为 Studio 草稿

```powershell
python tools/bookfile_to_studio_draft.py .\new-book\Bookfile.toml .\recovered.studio-draft.json
```

在 Studio 选「打开草稿文件」，挑选新生成的 JSON，确认后载入。工具只读该 Bookfile 和它明确声明的同目录 `manuscript.txt`、`manuscript.md` 或 `manuscript.markdown` 中的一个，不搜索其他文件。仍要求一章普通段落或由已有 H1 开始的平直结构；Markdown 的列表、引用、粗体等标记不转换。工具会先核对内容可按正向工具重新生成；不支持的结构、额外来源、路径跳转、素材/校对段落或版权设置会报错，不写输出。已有 JSON 不会被覆盖。

它保留受支持的书名、作者、语言、章节内容和布局（包括横竖排），但重新分配章 ID，不恢复 Studio 的旧章节标识、差异历史或本机输出路径。反向工具需要 Python 3.11 或更新版本来读取 TOML。它不会构建、安装依赖、联网或修改原工程。
