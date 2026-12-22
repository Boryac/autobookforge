# 先守住确定性样书，再评估模型的样式建议

[守门美术指导包](../skills/examples/guarded-editorial-design/SKILL.md) 只输出项目已有的 `art-direction` 参数。它不改原稿，不找新素材，不直接输出 HTML/CSS，不自行判定“变得更好”。模型不可代替作者填写授权或人工复核字段。技能包遵循现有本地注册清单/schema 形状；本轮只验了本地兼容字段与示例，没有编译原生程序、实际加载模型、发布到技能仓库或把该工具接成所有生成流程的强制拦截。

## 人工提供一份审阅单

1. 用确定性流程先导出 `baseline.epub`，把候选另存为 `candidate.epub`；不要覆盖原样书。
2. 如果确实采用模型建议，只把它当参数候选。两份实际 EPUB 均需独立人工对照。已有的[静态浏览器样张](PROVE-EPUB-CHAPTER-BROWSER.md)可产生对照截图，但需人工检查可读性、层级、图片、字号、横溢和浅深色效果。任何视觉退步都选 `veto`，继续保留基线。
3. 建立 `review.json`（示意），审核人把两个 EPUB 的 SHA-256 精确填入。使用 `not_reviewed`、`veto` 或 `operator_reviewed_no_veto` 三种填写值，不允许把模型的自评分作为证据：

```json
{
  "baseline_sha256": "<确切摘要>",
  "candidate_sha256": "<确切摘要>",
  "visual_verdict": "not_reviewed",
  "inline_assets": [
    {"declaration": "plate-declaration.json", "evidence": "plate-evidence.txt"}
  ]
}
```

每个受支持的内嵌 PNG/JPEG 位置都要配一份相邻的[出版资产声明和证据](PUBLISHER-ASSET-PREFLIGHT.md)，包含原图/加工字节摘要、来源证据、确切章节/段落位置、替代文字和署名。声明必须真实完整，证据权利仍由人核验。没有内嵌图片时填空数组；此关口最多核验八个位置。艺术图新生成/换图应先由作者明确审批，不能把新图悄悄混入样式候选。普通章首图适用已验证的声明模式；CSS 底图、外部 CSS、字体加载及复杂样式目前不在本关口，遇到会暂缓，不沉默跳过。

```powershell
python tools/check_editorial_design_candidate.py baseline.epub candidate.epub review.json
```

程序重新用同一输入字节核对 [确定性基线](COMPARE-EPUB-BASELINE.md) 的阅读顺序、可检查语义和内嵌图像字节，再检查候选的每个素材声明及源证据。摘要不符、文字或图像变化、素材不齐、范围外风险、人工未审或否决都会输出 `hold`。只有这些已核验及操作者明确声明没有视觉否决，才输出 `eligible_for_editor_review`；是继续编辑审阅，不是视觉更优、版权合规或出版许可。结果永远 `publication_approved: false`；工具不修改、上传或发布。没有原生实际读器、印样和权利审批的证据不能发书。

### 有实际封面的候选

若 EPUB 有唯一声明的独立封面页，审阅单还必须包含编辑明确填写的 `cover_review` 字段，来自[封面候选人工审阅](REVIEW-COVER-CANDIDATES.md)的三个相邻 JSON 文件：

```json
"cover_review": {
  "brief": "brief.json",
  "decision": "decision.json",
  "receipt": "receipt.json",
  "intended_use": "Private proof"
}
```

工具会重新核验所有候选和原始接受决定，核对实际包内唯一封面图片摘要。封面不再错误地计为正文插图，不能借封面审批绕过正文、CSS 或未绑定图片的检查。缺回执、否决、用途不符、封面同时被复用到其他位置、无法核对的资源均暂缓。样式建议不能顺手更换图像；独立封面改版需先走作者批准、确定性新基线流程，再比较。
