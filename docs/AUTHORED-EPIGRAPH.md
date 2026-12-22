# EPUB 章首题辞

已有章首引文和署名时，可用题辞排版把这两行合成一个引文区。正文顺序不变；关闭样式仍按引文、署名、正文排列。

将以下内容保存为 UTF-8 的 `book.txt`：

```text
风从长堤那头来。

——望河手记

清晨，我推开了北门。江岸上的石阶还没干，路灯在水里照出一道橘红色的长影。我提着纸袋沿墙往东走，街角的铺子正在卸货。远处有人把窗户打开，收音机的声音顺着路飘过来。
```

再将清单保存为 UTF-8 的 `epigraph.json`：

```json
{"chapter_index":0,"quote":"风从长堤那头来。","attribution":"——望河手记"}
```

```powershell
autobookforge convert book.txt --title 谷雨札记 --format epub --authored-epigraph epigraph.json --correct-level 0 --no-cover --font-embed none -o ./out
```

- 章序从 0 开始。处理后的该章须以这两行开头，之后有正文。引文和署名都必须来自原稿；若重复出现这一对或内容不再相符，导出中止。
- 启用后整稿不自动合并短行、不猜测场景标题，多章稿请使用明确章节标记。仅支持单独导出横排 EPUB，不与其他结构选段或分段纹样组合。
- 程序不核验引文出处或版权。示例为虚构。
