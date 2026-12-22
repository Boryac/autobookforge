# 先看校对建议，再另存一份已审核稿

这个离线工具默认只修剪指定段落首尾的空格、Tab 和全角空格。也可以明确给出一处原文和替换文字。不调用模型，不覆写原稿。

1. 在 AutoBookForge 工程目录中生成一份意见单：
   `python tools/editorial_proposal.py preview manuscript.txt proposal.json --start 2 --end 4`
2. 打开新生成的 `proposal.json`，核对 `selection` 里的 `before` 和 `after`。不认可就不要执行下一步。若想调整范围，请重新生成另一份意见单；不要手改。
3. 明确确认后另存新稿：
   `python tools/editorial_proposal.py approve manuscript.txt proposal.json reviewed.txt`

非空物理行从 1 编号，空行不计数；这不是 Word 段落识别。保留未选择的内容、原始 LF/CRLF 和可选 UTF-8 BOM。单稿最多 4 MiB，每次最多 16 段，每段最多 1 KiB。原稿任何字节变化（包含范围之外）都要求重新预览；已有意见单或输出不会被覆盖。请在支持硬链接的本地文件系统（如常规 NTFS）使用，不支持时工具拒绝发布而不写入目标。没有自动应用或覆盖式回滚：需要撤销时回到保持原样的原稿即可。意见单含选段前后文字，请和原稿一样妥善保存。
## 明确替换一处原文

例如，只替换第 3 段里的「旧桥」：

```powershell
python tools/editorial_proposal.py preview manuscript.txt one-edit.json --start 3 --end 3 --original "旧桥" --replacement "石桥"
python tools/editorial_proposal.py approve manuscript.txt one-edit.json reviewed.txt
```

两项字面文本各最多 256 个 UTF-8 字节，不接受纯空白、换行或相同文字。原文必须在所选段落恰好出现一次，重叠重复也算歧义；其他段落里的同样文字不会被改动。先检查意见单，再运行第二条命令。旧版纯空白修剪意见单仍可原样核准。

## 一次审阅多处替换

把最多八条替换写入 UTF-8 的 `edits.json`（最多 16 KiB），每条选择不同的段落：

```json
{
  "edits": [
    {"paragraph": 2, "original": "旧桥", "replacement": "石桥"},
    {"paragraph": 5, "original": "风铃", "replacement": "铜铃"}
  ]
}
```

```powershell
python tools/editorial_proposal.py preview-batch manuscript.txt edits.json batch-review.json
python tools/editorial_proposal.py approve manuscript.txt batch-review.json reviewed.txt
```

检查意见单中逐段的前后对照，再运行第二条命令。意见单按原稿段号排序。任何一条不唯一、不存在或超限，整批拒绝，不生成部分意见或部分新稿。审核时核对整个原稿，不再读取最初的批量清单。
