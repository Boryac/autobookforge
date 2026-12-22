# 版式资格证据清册（不是出版批准）

把 40 个目标品类与当前注册的 Python 样式分开。实际样式候选必须提供以同一份作者内容原生导出的当前样式 EPUB 和不同对照版，精确摘要均核验。目录、正文、已核对结构/链接和图像的 source-scope 对比应相符，当前注册 CSS 必须字面存在于候选，而对照不能是同一 CSS 版本或同一 EPUB。拼接样式、换色或只提供截图不能充当来源证据。只有真正不同的源内容摘要才算独立稿件。

    {
      "schema": "autobookforge.layout-catalog-evidence.v1",
      "styles": [{
        "style": "marginal",
        "samples": [{
          "candidate": {"file": "candidate.epub", "sha256": "<exact hash>"},
          "control": {"file": "control.epub", "sha256": "<exact hash>"}
        }]
      }]
    }

可选 browser 使用同一 file/sha256 结构，明确指向实际 browser-proof report JSON，报告必须绑定确切候选 EPUB 和一个实际 spine 序号、320/778 两宽度×样式开关四个独立观测，截图和现有报告均读取摘要。几何数据与实际 viewport/client/scroll 宽度必须一致；有溢出仍保留 HOLD。报告不验证截图关联身份或人工观察者，既有报告所述数据是被核对的证据，不是独立实际渲染。

    python tools/audit_layout_catalog_evidence.py VALIDATION_ROOT INPUT.json NEW_REPORT.json

每一款至少要两个真正不同的源稿、完整静态浏览器几何观测后才能进入后续出版验收。实机阅读器、字体/素材权利、整书视觉、印刷与编辑人员独立确认尚需验证，任何此类结论都不能由代码、CSS 数量或本工具自动代签。publication_qualified_count 始终为 null，表示未评价。未提供的样式分列。

## 实际本地扩展证据

本地 layout-evidence-expanded-96ihs21k/report.json（SHA-256 9aa232dbd8bd2c5711d13c8ef852005a3ba653431cbeef1c9e760ded56c02434）核对了 30 款注册样式中的 21 款一组真实来源/对照，CSS 与正文结构匹配。9 款未提供适配的当前不同原生对照，不充数。4 款已有绑定实际样书、无横向溢出报告的 320/778×CSS 四项局部观测：笺注、侧题、双栏、诗笺。每款目前仅一份独立稿件，没有通过全套出版认证。原 14+5 预览板是静态样张，不代替这份清册或实机验收。

更新：layout-evidence-second-sources-2oo1j615/report.json SHA-256 f1d7b89788c13218f708f0d3948fcc136c42aceda5cfee865593fc67c7fea42f。笺注新增完全不同的合成书页档案，含明确长按语、原始石拱画和未选章节，真实同源对比通过；四个 320/778 和样式开关观测均无横向溢出，10/10 文本节点有可测矩形。笺注现有两份独立源稿与对应几何观测；共读也增加第二份独立三章纸页工坊样书，同源对照通过，尚待浏览器观测。两者仍需实际读器、整书视觉、打印及编辑权利验收，不填任何出版合格数。

2026-12-22 晚间复核：layout-evidence-33-styles-m0ab1f8r/report.json SHA-256 d18507cb082a35d80db5a30b40b67f1c1f4210917f8fe3be8beb14c62ec05559。33 款注册样式，26 款有实际同源原生 EPUB 对照。新增叙语原创夜巷声档、图鉴渡口图录、诗注、版纪，均通过当前 CSS 和 exact source-scope；侧题另加整书《潮汐札记》独立样本。仍有 7 款未提供适配当前 CSS 的真对照；不以样式数量代替出版验收。

晚间继续核对：layout-evidence-35-styles-s2_eltv2/report.json SHA-256 67a028e9edeec1f661c70203408397d8430f798db9a0fdbcd1512c8e935cd986。35 款注册候选（五款基础外观、30 款额外结构），30 款有真实原生同源对照。新增卡册纸页记录、场记戏剧调度、开卷《雾退之前》原画与三章正文、行译笺中阿双向翻译。五款基础外观尚未提供当前对照，不等于单独出版级版式；实机、整书视觉和出版合格数仍未评价。

继续核对：layout-evidence-36-styles-vzuq6cou/report.json SHA-256 6d836b529bc17dce2a2a3709b8088d23e728496f48faf763a00d09799e648876。36 款注册，31 款真实同源对照；排演增加独立《铃响以前》，实验单加入完整与最简实物对照。五款基础外观仍另列，不作为高标准结构通过数。两份明确静态校样板含 31 款的真实归档页面，详见 [校样板](PREPARE-LAYOUT-PREVIEW-BOARD.md)。

后续清册 layout-evidence-37-styles-8rkflzms/report.json（SHA-256 b7ad2aa1a6387d95eb09fd4e24a75a82b142b99290630fa1a8165d71266b71ad）：37 款注册，32 款结构有匹配的实际原生对照；引证匣保留完整条目和双向链接。共读、笺注、侧题、排演、实验单各有两份独立源稿。每款仍有各自实机或印刷等验收门槛，出版合格数保持未评价。

教师版样书清册 layout-evidence-38-styles-61iqgax1/report.json（SHA-256 3bf319022fd291df58216587862b098d669353664d4c86ee0c51ccdd7b05d310）：38 款注册、33 款结构已有原生同源对照，其中六款有两份独立源稿。讲席仅适用作者明示教师册，不列普通 convert/Web 选项；另外两个分册与教师候选独立并保留角色隔离。引证匣增加《南墙温度笔记》三章真实独立书目样本。无出版级合格数。

清册 layout-evidence-40-styles-mm1q7k01/report.json SHA-256 1c1c8d377d79e598824c873bf79404580cbbc231c7e1a34e0a55fb19b54668ad：40 款注册，35 款真实同源结构候选（另五款基础外观），八款有第二独立源稿。函展两种书信、教师专用阅读工坊和含旁注对录均为真实原生 EPUB；书目/教师角色/书信/对录四款新增静态校样 review-3.html（82753 字节，SHA-256 a9ac49681e8ee05c7e86966d1cc8a28100e4b47e64a6a5bedc9f6659ed38b682），不计为视觉或出版验收。

第41款复习页已正式注册，旧留存的完整多选与简短两组真实 EPUB 均重新与当前注册 CSS 对比通过。小型无原文报告 [LAYOUT-CATALOG-REGISTERED-41.json](LAYOUT-CATALOG-REGISTERED-41.json) SHA-256 995c4be66aeacb80e405f0c7e3de95b9095249aea397448bb59ca37c7318fc80（41568 字节）：41 款注册、36 款匹配同源结构（五款为基础外观）、九款有两份独立作者源稿。仅核对已有 D 样本，不增加持久验证包；CSS/字节对照不等于本版全书/当前完整基础样式再渲染、实体读器或出版认证。教师专用仍独立于普通选择器。

第42款异文校勘：实际原生同源候选/对照测试与 Web/Studio 作者清单交接通过，原稿字面两底本及作者明确裁定（或无裁定）保留，宽屏双区和窄屏顺序保持。当前 42 注册（41 通用、1 教师专属）、37 个额外结构；由于验证目录限额，候选/对照只在临时测试运行中生成并释放，未新增持久 EPUB，清册仍仅统计第41版报告中36款可重读归档。图录索引与代码研读仅真实独立 helper/研究候选，不能按编号算作已注册或出版合格。
