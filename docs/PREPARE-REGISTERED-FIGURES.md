# 一次准备多章插图

在同一目录放好素材登记表、已登记的 PNG、权限记录和本次的摆放清单。不需要先为每张图生成单独的 JSON，也不会复制或改写素材。

摆放清单 placements.json 示例（章节从 0 开始；章名要与最终渲染标题逐字一致）：

```json
{
  "schema": "autobookforge.registered-figure-placements.v1",
  "placements": [
    {"asset_id": "gate", "scope": "仅用于此电子书样张", "chapter": 0, "chapter_title": "第一章 入园", "alt": "圆形门洞", "caption": "园门"},
    {"asset_id": "leaf", "scope": "仅用于此电子书样张", "chapter": 1, "anchor": "书桌上放着一片叶子。", "alt": "叶片的轮廓", "caption": "叶片"}
  ]
}
```

```powershell
$env:PYTHONPATH = "src"
python tools/prepare_registered_figures.py .\work\registry.json .\work\placements.json --output figures.json
autobookforge convert .\work\book.txt --format epub --no-llm --inline-figure .\work\figures.json -o .\work\epub-output
```

- 只接受 2–4 项，每章、每个 PNG 只能选一次。章首填 `chapter_title`；正文段后填 `anchor`，段落原文必须唯一。文稿中的实际落点在 EPUB 导出时确认。
- 每项用途必须与登记表中人工记录的范围完全一致；工具会核对 PNG 和权限记录的 SHA-256，把原署名附在图注后。任一项不通过就不创建结果；目标必须是尚不存在的文件。
- 输出是现有 EPUB 批量插图清单，沿用横排和兼容组合限制。命令行回执会列出本次各项用途与摘要。图表内的权限记录不随 EPUB 发布；摘要核对不等于法律审查或出版批准。改动登记表或证据后，重新准备并使用新输出名。

先去[浏览登记表](BROWSE-LOCAL-ASSET-REGISTRY.md)核对素材编号和人工登记用途。
