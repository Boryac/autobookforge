# 三章古典试样：扇面、雨后山路、墨竹

这是用合成书稿做的内审试样，不是用户作品或出版成品。只使用已经核对的馆方原始图、来源记录及一份纸材色彩图；此仓库不分发图像。原图按整幅等比缩小，不裁边、不拉伸；源图、来源记录和派生 PNG 各有独立摘要。当前用途是检查立项时的章首、图文顺序与可追溯性，不是出版授权审核。

| 章 | 图与放置 | 本地来源记录 |
| --- | --- | --- |
| 扇里留白 | [任薰扇面](https://www.metmuseum.org/art/collection/search/49461)，横向章首整图，先留住两端扇缘，再读花枝、石与鸟 | Met 1986.267.46；馆方标为 Public Domain，原图与馆方赠藏信息单独留存 |
| 雨后山路 | [王翚溪山雨霁图](https://www.metmuseum.org/art/collection/search/49150)，文字交代石径后插入纵向全幅，保留上下题跋和印记 | Met 1989.363.141；馆方标为 Public Domain，保留馆方原始赠藏信息 |
| 墨竹与纸 | [墨竹](https://www.clevelandart.org/art/1982.138)，读过枝骨与叶尖的描述再看窄幅画，不以墨迹作正文底纹 | Cleveland 1982.138；馆方记录 CC0，John L. Severance Fund；采用实际取得的印刷图响应摘要，未拿 API 宣告字节数替代验证 |
| 章题材质试色 | [ambientCG Paper005](https://ambientcg.com/view?id=Paper005)，整幅灰阶缩图，仅用于第三章章题右侧、正文仍保持干净 | ambientCG Paper005 色彩通道，CC0 1.0；不把整个材质包或照片混入正文 |

## 实际做出的两份 EPUB

- `guoxue` 试样含 3 张明确放置的馆藏全幅缩图；检查了每章正文、导航和图文顺序，逐张核对包内 PNG、替代文本、图注和含馆名、编号、授权标记及来源地址的署名。没有额外塞入原 JPEG、素材包、封面夸张装饰或材质图。
- `classic` 对照试样只在第三章章题使用 Paper005。原生构建器明示不接受本试样的段后图与章题材质同版；现有合成模式只允许章首图。本次按原有边界分别生成，未绕过限制或假称两份合成了一本书。

## 本次看过的版面

还用现有 PyMuPDF `editorial` 印前试样，从实际 EPUB 选出一段中文并单独排出一页扇面。缩图为 415 × 582、约 14 KB，只在临时目录验证后丢弃。试样中先读一块紧凑的说明与署名，再看居中的整扇；纸面空白把图与说明清楚分开，但约半页宽的图不够展示细羽和印记，图页下部也偏空。作为阅读版，我会保留扇缘和空白，同时给图宽度更充分的独立图版，而不是裁大作品或加浓底纹。这次没有检查手机真机、实际印刷或整书色彩与审美达标。

## 本地复核

任选一个已取得的素材登记目录，目录下含 `museum-ink-art-intake` 与 `ambientcg-paper-005-006`，需要三张馆藏 JPEG、Paper005 Color JPEG 和随附来源说明，逐件确切摘要由测试校验。未指定目录时，该人工来源测试跳过；它不联网。输出与证明都仅在临时目录内生成。

```powershell
$env:PYTHONPATH = 'src;tests;tools'
$env:ABF_CLASSICAL_VISUAL_INTAKE = '<已核对的本地素材登记目录>'
$env:ABF_CLASSICAL_PRINT_PROOF = '1'  # 可选：已有 PyMuPDF 和本机显式 TTF 时才做 PDF 校样
python -B -m unittest test_classical_open_asset_editions
```
