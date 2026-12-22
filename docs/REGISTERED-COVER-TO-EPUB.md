# 从登记插图到带已审封面的 EPUB

这条离线流程会保留选定候选的**原始 PNG 字节**。审阅记录只适用于所填用途，不能作为出版或权利批准。

1. 按[已登记插图生成封面](PREPARE-REGISTERED-COVER-PAIR.md)准备两款候选。打开两张图，人工核对书名、作者、裁切、署名要求和使用范围。
2. 按[封面候选人工审阅](REVIEW-COVER-CANDIDATES.md)填写 `decision.json`。只有对指定候选写下明确的 `accept` 才能走以下导出；记录仍需绑定同一个 `brief.json` 和选中 PNG 的确切摘要。审阅通过后将回执命名为 `review.json`，避免混淆候选生成时的 `receipt.json`。

```powershell
$env:PYTHONPATH = "src"
python tools/review_cover_candidates.py .\work\cover-proof\brief.json --decision decision.json --output review.json
$bookPin = (Get-FileHash -Algorithm SHA256 .\work\book.txt).Hash.ToLowerInvariant()
python tools/export_reviewed_cover.py .\work\book.txt --source-sha256 $bookPin --brief .\work\cover-proof\brief.json --decision decision.json --receipt review.json --intended-use "本地封面校样" --title "山河手记" --author "林青" --language zh-Hans --out .\work\reviewed.epub
```

新生成的封面候选会在简报和人工审阅回执中绑定确切书名、作者，导出参数必须逐字一致，否则不会生成 EPUB。旧手工简报若没有 `book` 字段仍可使用，但不核对这两项。工具不识别 PNG 中的文字，校对实际封面仍由人工负责。

3. 复制导出回执中的 `epub_sha256` 和 `cover_sha256`，按[成品素材清点](CHECK-EPUB-ASSET-INVENTORY.md)核对，用 `--cover-sha256` 将这张封面作为独立已核对用途的文件审计。封面不会默认跳过登记要求；这条核对只证明同一张封面用于封面页，不能作为出版批准。

如果封面候选或简报发生变化，重新生成候选、审阅并使用新的输出文件名。不要用旧回执批准替换后的 PNG。
