# 按作者词表核对术语

例如，要统一书里的称呼，把以下清单存为 UTF-8 的 `terminology.json`：

```json
{
  "terms": [
    {"preferred": "观星台", "variants": ["瞭星台", "望星阁"]},
    {"preferred": "凌岚", "variants": ["凌兰"]}
  ]
}
```

```powershell
python tools/review_glossary_variants.py manuscript.txt terminology.json terminology-review.json
```

报告只列出作者明确声明的异写，不自动猜词或改稿。逐字、区分大小写，不做分词、简繁或语义推断；字面词串即使是其他词的一部分也会列出，应人工核对。若异写本身是任一首选词的一部分，工具拒绝该词表以免把正确写法当作问题。重叠命中会分别记录。

报告记录稿件和词表原字节的 SHA-256。位置是去掉可选 UTF-8 BOM 后的原文 Unicode 码点，从 0 开始、终点不含；换行与标点不归一。每种异写最多展示 12 处，另有命中会明确标注省略。最多 24 个首选词、每个 4 个异写且总计不超过 64 个；稿件最多 4 MiB、清单最多 16 KiB。只写入全新的本地报告，不覆写稿件、词表或旧报告。
