# 离线复用已核对的插图

把 PNG、说明许可或使用范围的证据文件、素材登记表放在同一个本地普通文件夹。以下示例仅用于合成样书，不代表已获真实授权。先以 `Get-FileHash -Algorithm SHA256` 分别计算图片和证据的摘要，填入登记表（小写），由人工核对来源、署名和本次使用范围。

```json
{
  "schema": "autobookforge.local-assets.v1",
  "assets": {
    "sample": {
      "png": "art.png",
      "png_sha256": "替换为 PNG 的 64 位小写十六进制摘要",
      "evidence": "proof.txt",
      "evidence_sha256": "替换为证据文件的 64 位小写十六进制摘要",
      "source_label": "作者自制的示例纹样",
      "credit": "作者自制纹样",
      "human_use_scope": "仅用于本地样书"
    }
  }
}
```

另存为 `registry.json`。以下命令使用[开场图示例书稿](CHAPTER-OPENER-FIGURE.md)：

```powershell
python tools/prepare_registered_figure.py registry.json sample --use "仅用于本地样书" --chapter 0 --chapter-title "第一章 潮线" --alt "细密弯曲的浅砂色潮线" --caption "湾口潮线纹样" --output selected.json
autobookforge convert opening.txt --format epub --inline-figure selected.json --correct-level 0 --no-cover --font-embed none -o ./opening-output
```

`--use` 必须与人工登记的范围完全一致；若要改在某段之后插图，用 `--anchor` 替代 `--chapter-title`。工具只读取选择的本地素材和证据，核对摘要，在原目录生成新清单，并把登记署名加入图注；它不改写或复制原文件，不访问来源网站。证据摘要不会写入 EPUB 清单，请保留证据原件和登记表供[交付核对](PUBLISHER-ASSET-PREFLIGHT.md)。这只是核对登记内容和文件字节，不是法律审查、真实授权验证或出版批准。
