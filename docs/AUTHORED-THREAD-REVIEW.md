# 已标定伏笔与回收：原生结构审阅

作者先标定原稿里的铺垫。如果已经写明回收段，也标定确切原段；还未决定，就显式选 `open`。原生 `abf_proofread::review_authored_threads` 只对照输入的 `Book` 和 `AuthorSource` 做核验，不读文件、不调用模型，不自动把重复意象或日期视为伏笔。

旁车 JSON 的 `schema` 是 `autobookforge.authored-story-threads.v1`，`source_blake3` 是同一份 UTF-8 `AuthorSource` 字节的摘要。按实际原生章节 ID 填写，每个原段须是一个唯一完整的物理行，同时与该章原生正文段和字节区间一致。下面的摘要占位符与章 ID 须替换为实际值。

```json
{
  "schema": "autobookforge.authored-story-threads.v1",
  "source_blake3": "<exact source BLAKE3>",
  "threads": [
    {
      "id": "map",
      "setup": {"chapter_id": "ch001", "paragraph": "他收起半张旧地图。"},
      "resolution": {
        "state": "payoff",
        "anchor": {"chapter_id": "ch003", "paragraph": "信使拿来了地图的另一半。"}
      }
    },
    {
      "id": "paint",
      "setup": {"chapter_id": "ch002", "paragraph": "锁孔有未干的蓝漆。"},
      "resolution": {"state": "open"}
    }
  ]
}
```

最多审阅 16 条，位置按书稿开头算起的 UTF-8 字节计，不扣除已包含的 BOM 或 CRLF。报告只返回章节 ID、位置、间隔章节数与作者已标定走向：后章回收、同章配对、呈现顺序相反，或者人工检查作者自报的未完事项。呈现顺序不是故事时间顺序；标记为 `open` 也不证明整稿没有回收。围栏、表格、作者明示保护区域、重复或失配定位及过时摘要都暂停审阅，不返回部分通过报告。输出不含原文，不改变故事顺序、不生成续写、不自动补写。

## Native MCP 调用

`abf-mcp` 的 `review_authored_story_threads` 接收四个字段：原稿 `path`、`source_blake3`、旁车 `sidecar_path`、`sidecar_blake3`。两个路径都必须是普通本地绝对路径，分别指向 UTF-8 TXT（最多 4 MiB）与 JSON（最多 32 KiB）。两份摘要均对保存的原始字节计算；旁车内部还须绑定同一本原稿。不要用转码、统一换行或去 BOM 后的文本计算摘要。

工具通过实际原生分章生成 Book IR，再核对声明中的章 ID 和完整段落。UTF-8 文件如有 BOM，返回的 `original_utf8_bytes` 位置仍从原始文件第一个字节计起。不调用模型、不返回段落、不改写或生成文件，也不证明剧情是否完整。此入口不替代操作系统级文件访问隔离。
