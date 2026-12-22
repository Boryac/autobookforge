# 为同一本书准备多章底纹

将 2–4 张已登记的 PNG 按章摆放：可以混合来自[现有开放素材目录](LOCAL-OPEN-ASSET-SHORTLIST.md)的纸纹，和[原创程序素材包](PREPARE-PROCEDURAL-ASSET-PACK.md)的底纹。卷首图、馆藏参考图和普通插图不能在此流程中直接改作底纹。

把 `selection.json` 放在登记表同目录：

```json
{
  "schema": "autobookforge.registered-watermarks.v1",
  "scope": "与登记表和人工记录完全一致的本次用途",
  "placements": [
    {"asset_id": "paper", "open_asset_id": "ambient-paper-001", "chapter_index": 0, "chapter_title": "第一章 潮线"},
    {"asset_id": "dusk", "chapter_index": 1, "chapter_title": "第二章 归岸"}
  ]
}
```

- **外部纸纹：**先核对现有小 PNG 衍生版与旧目录的来源摘要，把该来源记录作为本地登记证据；另有独立的人工作出明确选用决定。该决定必须绑定原清单、确切衍生图摘要、来源记录摘要、章首底纹角色和本次用途。原大图和原始颜色图不用复制到工作目录。
- **程序底纹：**使用原创素材包生成的来源文件。工具只接受标为 `decorative-chapter-watermark` 的既有预设，并重新生成比对 PNG；不能靠改标签把普通插图或外部图伪装成程序底纹。作者仍须指定确切章号及章名。
- 输出仅是一个新的原生底纹清单，不复制素材、不覆盖文件。任何一项失败都不写出清单。纯程序底纹可以省略外部素材目录及决定参数。

```powershell
$env:PYTHONPATH = "src"
$permit = (Get-FileHash -Algorithm SHA256 .\work\use-decisions.json).Hash.ToLowerInvariant()
python tools/prepare_registered_watermarks.py .\work\registry.json selection.json --output watermarks.json --source-project "C:\Users\22334\Desktop\autobookforge" --approval .\work\use-decisions.json --approval-sha256 $permit
autobookforge convert book.txt --format epub --chapter-watermark .\work\watermarks.json --correct-level 0 --no-cover --font-embed none -o ./watermark-output
```

原生导出会核对确切章名、章号和 PNG 字节；它不重新读取人工决定。交付前如果来源、用途或决定改变，应重新运行准备命令并使用新清单，不能沿用以前的结果。报告不认证操作者身份、版权或印刷效果，也不自动批准出版。
