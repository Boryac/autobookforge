# 按题材挑选已登记的本地章图

这个工具只读。先登记作品，再给候选图标注你自己选定的品类、语言、主题和用途。筛选是逐字匹配，不自动理解题材、不自动选图、不写清单、不授权。

在现有 `registry.json` 旁新建 `curation.json`：

```json
{
  "schema": "autobookforge.author-asset-curation.v1",
  "items": [
    {
      "asset_id": "dusk",
      "categories": ["悬疑"],
      "role": "chapter-watermark",
      "languages": ["zh-Hans"],
      "themes": ["夜色", "留白"]
    }
  ]
}
```

从仓库根目录运行（按你的本地路径和精确登记用途修改）：

```powershell
$env:PYTHONPATH = "src"
python tools/shortlist_registered_assets.py D:/book/registry.json curation.json --scope "本书电子版内页" --category "悬疑" --role chapter-watermark --language zh-Hans --theme "夜色"
```

- 最多 24 个明确登记的候选；每张一个用途。可用用途为 `chapter-watermark`（章首底纹）和 `chapter-opener`（章首插图）。多次 `--theme` 必须全部匹配。结果按资产 ID 排序，不按模型评分。
- 已知本地程序纹样必须从原有生成器复现相同的 PNG 摘要，图与文档都要匹配，且确实属于声明的对应用途。它仍是 **HOLD**，不是已批准用图。
- 对已列入[来源短名单](LOCAL-OPEN-ASSET-SHORTLIST.md)的图，在条目加 `open_asset_id`，命令附 `--source-project` 指向保留来源证据的项目。只有独立的 `--approval` 与 `--approval-sha256` 完整匹配来源、用途、署名和范围时，才显示 **RECORDED-ACCEPT**。来源记录不等于许可核定。
- 没有匹配的已记录决定时返回 **HOLD**（退出码 1）；摘要或来源不匹配的条目单列为未核验。可用输出里的资产 ID 回到手写[底纹放置清单](PREPARE-REGISTERED-WATERMARKS.md)，按实际章节标题选择并重新核验。短名单本身不生成放置、不授权出版；用户需独立复核正文可读性、制作规范与权利。
