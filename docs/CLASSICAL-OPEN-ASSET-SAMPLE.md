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

## 同一本三章的封面、图注文体与插图目录

可选设定 `ABF_CLASSICAL_SERIF_INTAKE` 为本地已核对的 Source Han Serif 2.003R 素材目录，需同目录的 `SourceHanSerifCN-Regular.otf` 和独立 OFL 文件 `source-han-serif-2.003R-OFL.txt`，并使用能导入 FontTools 和 EbookLib 的 Python。使用临时隔离字体登记与缓存，不需要修改项目字体配置或安装字体。

实测把三幅原比例图、确定性 folio 封面、标题页、图注 Source Han Serif 子集和书末插图目录装进同一 EPUB（1,646,063 B）。此样例使用 full 档仅登记 note 角色，不替换正文的默认字体回退。目录只选第一、第三幅，往返跳转精确；第二幅仍保留在正文，无目录回链。核对原文、图注、图像、封面、OPF 媒体类型、XHTML 样式表、子集摘要和逐字节 OFL 说明。所选子集含样本正文汉字，另覆盖 23 个正文和主元数据未出现的插图图注、替代文本或目录汉字；不能把这当成全版字体角色覆盖、商业授权审核或实际阅读器显示验证。上述两个原始 EPUB 样书组合不变，这一复现版不混入纸纹。

## 本次看过的版面

还用现有 PyMuPDF `editorial` 印前试样，从实际 EPUB 选出一段中文并单独排出一页扇面。缩图为 415 × 582、约 14 KB，只在临时目录验证后丢弃。试样中先读一块紧凑的说明与署名，再看居中的整扇；纸面空白把图与说明清楚分开，但约半页宽的图不够展示细羽和印记，图页下部也偏空。作为阅读版，我会保留扇缘和空白，同时给图宽度更充分的独立图版，而不是裁大作品或加浓底纹。这次没有检查手机真机、实际印刷或整书色彩与审美达标。

### 可选：霞鹜文楷的居中 A5 图版

设置 `ABF_CLASSICAL_PRINT_PROOF=1`、`ABF_CLASSICAL_CENTERED_PLATE=1`，再把 `ABF_CLASSICAL_WENKAI_INTAKE` 指向已核对的 LXGW WenKai Lite Regular v1.530 TTF 和独立 OFL 目录。原 TTF 约 14 MB，大于现有校样入口的 12 MiB 上限；隔离字体登记先按实际选中的章标题、正文、图注、版权署名、校样标识和页码生成 98,976 B 子集，随后用该子集的摘要走正常校样流程，不放宽上限、不安装字体。子集登记保留原 TTF 与原 OFL 摘要；OFL 是单独的字体登记证据，不声明它嵌入 PDF。

本地实测两页 A5，PDF 约 1.67 MB。生成后重新读取，逐行核对文字和页码、成品及出血框，检查文本左右安全边距并确认扇面整图没有裁切，也没与下方图注或署名重叠。这只证明本样张的数字校样流程，不是全书字形覆盖或印厂签样。

## 本地复核

任选一个已取得的素材登记目录，目录下含 `museum-ink-art-intake` 与 `ambientcg-paper-005-006`，需要三张馆藏 JPEG、Paper005 Color JPEG 和随附来源说明，逐件确切摘要由测试校验。未指定目录时，该人工来源测试跳过；它不联网。输出与证明都仅在临时目录内生成。

```powershell
$env:PYTHONPATH = 'src;tests;tools'
$env:ABF_CLASSICAL_VISUAL_INTAKE = '<已核对的本地素材登记目录>'
$env:ABF_CLASSICAL_PRINT_PROOF = '1'  # 可选：已有 PyMuPDF 和本机显式 TTF 时才做 PDF 校样
python -B -m unittest test_classical_open_asset_editions
```

## 独立 EPUBCheck 收敛复核（2026-12-22）

使用本机既存 EPUBCheck 5.4.0（JAR SHA-256 `2146665a124998dc6c908010ffe0d09dc4f4c8014f2c8fd6a1aa11f64c40ac93`），旧封面实际出现 OPF-096：非线性 cover.xhtml 没有可达链接。`aedc6cf` 利用原生 EPUB 3 封面 landmark 修复，不重复主目录、不改变封面源图。随后临时生成的整书及三组同源候选/对照共七个包均退出 0；每个均 0 fatal/error/warning/info。下列摘要为每次实际成品的 SHA-256（未保留临时文件），不是可复现字节承诺。

| 成品 | 字节 | SHA-256 |
|---|---:|---|
| 古典图文整书 | 1646237 | `73163a4599c6713ddcc4cecf37c8cb5a05a60b7d4ee3588e0fcb6f454bf7a7ec` |
| Castfolio | 20259 | `5ac7bc7dc8007a73f86077f23e4676470ae2b6b4bde7d5a9448f5cb54d2cc58d` |
| Castfolio 对照 | 20629 | `1e010d8210b21af24e05af90b4f83781ce9386576b82572814cfc464f6bdd35b` |
| Mapplate | 21105 | `27abbe8111f1140096b5b507ad1bdc55f52e704fff746f6d8ab1360f2ec7f24a` |
| Mapplate 对照 | 20511 | `3d269d7d386827f1c13272f27881b1211e49d6e82b144703001f00ebcd55ac13` |
| Stanzapair | 20802 | `a6c8c15e0a76474b545e57f48bcf8732dbd75e627087246c3f40ce5140c90014` |
| Stanzapair 对照 | 20444 | `51b25120cce9a6a5534151a6913ab2c9e2c66844a7ac0e3de266df76527ba056` |

真实包件合规性通过不等于设备、版权、审美或实体印刷验收。
