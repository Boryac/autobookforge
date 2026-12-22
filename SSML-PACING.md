# 本地 SSML：给某一段设置语速和停顿

`abf ssml` 把书稿转换成分章的 SSML 脚本，不生成或上传音频。不需要调整朗读节奏时，原命令不用改。

1. 准备一个本地 Markdown 或 TXT 文件。想试一个最简单的例子，可在 `sample.txt` 里只写一段：`The bell rings.`
2. 运行 `abf whole-book plan sample.txt`，复制输出的 `manuscript_blake3`。
3. 新建 `pacing.json`，把下面的占位值替换成该校验值：

```json
{
  "schema_version": 1,
  "manuscript_blake3": "替换为此书稿的 BLAKE3 校验值",
  "hints": [
    {
      "chapter_id": "ch000",
      "block": 0,
      "expected": "The bell rings.",
      "rate_percent": 85,
      "pause_after_ms": 350
    }
  ]
}
```

```powershell
abf ssml sample.txt --out narration-scripts --language en-GB --pacing-plan pacing.json
```

输出目录必须尚不存在。每章生成独立脚本，`manifest.json` 仍按章节顺序列出脚本。语速可设为 70–130%，段后停顿可设为 50–2000 毫秒，至少填写一项。实际效果取决于后续读取 SSML 的工具。

**校验不通过时不会开始生成。** 章内块从 0 开始计数，标题等结构也可能占序号；`expected` 要与导入后的目标段落逐字匹配。书稿改了就重新取校验值并确认目标，不要把朗读计划套在不同版本。只支持正文段、引文和对话；此选项不能混入发音或角色计划。
