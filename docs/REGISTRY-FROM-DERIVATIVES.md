# 从派生图回执建立可复用素材登记表

先用[原图裁切与缩放](PREPARE-ASSET-DERIVATIVES.md)生成派生 PNG 和 `receipt.json`。保持原图在输出目录的上一层，派生图和回执留在输出目录。由人工确认出处、署名和允许的具体用途，把证据原件另存，例如 `review.txt`。**编辑操作回执不能代替人工许可记录。**

为明确想入库的 1–4 张图，在派生图目录内放置以下示例结构的 `selected.json`（字段用已核对的真实资料替换）：

```json
{
  "schema": "autobookforge.derivative-registry-selection.v1",
  "assets": [
    {
      "id": "paper-opening",
      "derivative": "paper-detail.png",
      "evidence": "review.txt",
      "evidence_sha256": "替换为人工证据文件的64位小写摘要",
      "source_label": "把作品名、作者和原始出处写在这里",
      "credit": "把应该显示在图注的署名写在这里",
      "human_use_scope": "把人工核对的具体使用范围写在这里"
    }
  ]
}
```

从项目目录使用与生成回执时相同的 Pillow 环境运行（这里假设派生图目录名为 derived）：

```powershell
python tools/prepare_registry_from_receipt.py derived/receipt.json selected.json registry.json --receipt-sha256 <回执本身的64位小写SHA256>
```

工具核对所选回执、证据、原始图和派生 PNG 的确切字节，并重放回执里的裁切和缩放：重放图必须与现有派生图逐字节一致。如果找不到原图、某张图不能重现、证据变了或任一条目不符，不会写出登记表。只创建新 `registry.json`，原图、回执和证据一律不改。

新表可直接用于[已登记插图](LOCAL-ASSET-REGISTRY.md)，多个章节可再[合并单图清单](COMBINE-FIGURE-MANIFESTS.md)。反查成功只说明当前文件和记录互相匹配；不验证是谁签发了回执，也不自动判定素材授权或出版资格。
