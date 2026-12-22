# 同一张图，裁还是不裁？

先用[本地派生工具](PREPARE-ASSET-DERIVATIVES.md)按你选定的像素坐标生成一个副本。复核工具只读取已有裁切和原图，不会重设裁切、覆盖文件或自动选版本。默认用三个相同大小的观察框：原图叠加已选边界、完整原图、当前裁切成品。可同时看到相同画幅占比和丢失的上下文。

从仓库根目录运行：

```powershell
$env:PYTHONPATH = "src"
python tools/proof_author_crop_comparison.py D:/book/variant/receipt.json <该回执SHA-256> selected.png proof --width 320 --height 220
```

只接受已有的显式裁切，不接受仅调整大小的记录。工具核对已指定的回执摘要、原图与派生 PNG 摘要，再用现有本地派生算法重建临时像素并逐像素比对。产生新的 `proof/comparison.png` 和 `proof/comparison.json`。预览不放大，不是实际设备、色彩管理或印刷样张；出版与版权必须独立审核。更换图像或裁切时应新生成记录，而不是修补原回执。
