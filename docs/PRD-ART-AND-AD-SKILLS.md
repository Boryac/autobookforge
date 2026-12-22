# 美术指导与正文广告审阅 Skills

## skill-art-director

使用现有明确作者策略 (VET-WHOLE-BOOK-DESIGN-SELECTION.md)，候选包含实际精排风格、结构、原稿和所有已批准的插图/水印。模型只能返回候选 ID；不认可改善时选已声明的 baseline_id。

```powershell
python tools/vet_art_director_skill.py book.txt policy.json suggestion.json vet-receipt.json
```

输出是标准原生 vet receipt，兼容现有的明确作者决定及实际候选 export/compare 路线；额外命令输出仅含当前声明摘要和标准回执摘要。未自动发布、未核准视觉、未调用图像模型。

## skill-anti-piracy-cleaner

```powershell
python tools/review_ad_skill_choices.py inspect book.txt ad-review.json
python tools/review_ad_skill_choices.py select book.txt ad-review.json choice.json ad-choice.json
```

按实际原规则保护版权、署名、ISBN、正文引用，报告有待核对的确切候选而非删除。规则本身标记的行数与可疑行分开。只准选实际 line-N 或 keep-baseline；复查原稿摘要、完整报告、候选位置及原行摘要。源文和权利状态不修改。规则删减须独立使用原稿清洗审阅和作者确认，不能把模型选择当成允许删除。

两个声明包均仅具备现有 Python 入口，不宣称注册到 Rust 原生引擎或由真实模型运行。
