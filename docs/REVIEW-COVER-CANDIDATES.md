# 封面候选人工审阅

把 2–4 张不同的静态 PNG 放在同一个本地文件夹。工具只检查实际文件与尺寸，不调用模型，不挑图，不复制文件，也不会发布。

1. 写 `brief.json`：`schema` 填 `autobookforge.cover-candidates.v1`；`intended_use` 写明本次用途；填写 `width_mm`、`height_mm`（十进制字符串）和 `target_ppi`（整数）。`candidates` 数组中的每项填写唯一的 `id`、`png` 文件名、`sha256` 及 `source_label`（实际作者、来源或模型的人工记录，不是授权声明）。
2. 运行 `python tools/review_cover_candidates.py .\work\brief.json` 查看技术报告，并打开原 PNG 人工比较标题辨识度、构图、裁切和图源。此步骤不会写文件。
3. 在同目录写 `decision.json`：`schema` 填 `autobookforge.cover-decision.v1`；复制报告的 `brief_sha256`，填写选定一项的 `candidate_id`、`candidate_sha256`、`decision`（`accept` 或 `veto`）、`reviewer` 和 `reason`。
4. 运行 `python tools/review_cover_candidates.py .\work\brief.json --decision decision.json --output receipt.json`，生成一份新回执，不覆盖已有文件。

所有候选必须完整解码并与摘要一致。被选封面若低于申报 PPI、与申报宽高比偏差超过 1%，或不以正常朝向存储，只能记录否决，不接受。透明像素和色彩配置会提示复核。人工接受只适用于这次所写用途与确切文件；任何候选或简报改动都要重做审阅。回执不会核实审阅人身份、视觉审美、权利、印厂标准或出版资格。

## 将接受的候选真正用于新 EPUB

技术核对和人工决定本身不意味着实际导出使用了那张图。出版流程需要把实际图片、原稿和回执固定在一起。确认 `decision.json` 是接受并已经生成 `receipt.json` 后，使用：

```powershell
$env:PYTHONPATH = 'src'
$source = '.\work\manuscript.txt'
$pin = (Get-FileHash -Algorithm SHA256 -LiteralPath $source).Hash.ToLowerInvariant()
python tools/export_reviewed_cover.py $source --source-sha256 $pin --brief .\work\brief.json --decision decision.json --receipt receipt.json --intended-use "Private proof" --out .\work\reviewed.epub --title "作品名称" --author "作者姓名" --language zh-Hans
```

- `--intended-use` 必须与作者审阅时声明的用途完全一致。原稿、候选图、简报、决定或回执变化时不得继续使用旧批准。
- 这条路径只支持有界本地 TXT→EPUB，不启动大模型，不重新生成封面、不使用默认图来掩盖失败；要求显式给出公开书名、作者和语言。新 EPUB 内实际图片字节、封面标记及元数据再独立核对。
- 输出是新文件副本，已有文件不会被覆盖。中间构建在同一文件夹的私有暂存目录完成。回执只记录实际摘要，不认证审阅者、版权或真实出版资格。需要真实阅读器、印前打样、编辑及权利审批。

新生成的本地封面候选简报会附带 `book`（确切 `title` 和 `author`）。回执保留这两项；用它导出 EPUB 时，两项参数必须逐字吻合。旧版手工简报没有 `book` 仍可审阅，但不具备这道文字绑定。工具不会读取图片中的字来替代人工校对。
