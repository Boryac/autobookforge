# AutoBookForge PRD v2.0 交付与验收台账

范围：以仓库根目录的《autobookforge Product Requirements Document (PRD v2.0).md》为编号来源；不修改原始 PRD。本文件记录本轮可复查的交付和尚未闭环的验收项，不代表全功能投产或商业可用。

- **用户初核**：来自任务中提供的初步核查，未重新测试的不能当作验收结论。
- **已核验增量**：本轮有源码、自动化测试或实际运行证据的范围；库接口、CLI、Studio 与浏览器验证分别描述。
- **未核验**：本轮交付证据未覆盖；不等于没有实现。所有“待验收”均不能据此计入整项完成。
- **PRD 延期**：仅 #07 明确独立、排除在 M1–M3 之外；这不等于 #48 已实现。

## 01–56 验收矩阵

| 编号 / PRD 功能 | 已知基线 | 本轮已核验增量 | 尚未闭环的验收 |
|---|---|---|---|
| 01 品类模板库与一键切换 | 用户初核：定义 40 套模板 | 27 套候选可实际导出 | 舞台剧本版实际区分角色轨和台词轨，关闭样式时和窄屏保持原顺序；8 组浏览器与 EPUBCheck 对照通过，40+、真机和印样未验收。 |
| 02 童书与绘本专项版式 | 用户初核：部分版式 | CLI `picture-book` 生成固定版式 EPUB，验证页面坐标、亲子双区结构、导航、嵌入插图与拒绝覆盖。 | 用真实阅读器逐页验证双区与跨端呈现；Studio 尚未集成。 |
| 03 教材与教辅专项组件 | 用户初核：教材组件部分覆盖 | 管线和 CLI 支持学生版、教师版、答案分册；实际 EPUB 回归验证学生版无标记答案、输出独立。 | 自动识别未标记答案不在当前保证范围内；待 Studio、复杂样本与真实出版验收。 |
| 04 学术专著出版体系 | 用户初核：部分实现 | 可选学术 HTML 与 EPUB 均支持已验证的跨章/译文引用及可回跳术语索引；真实 EPUB 的全部夹具链接均能解析，缺失/重复目标拒绝生成。 | 完整 CSL、实际 PDF 页码回填、Studio/CLI入口和真机阅读器验收。 |
| 05 诗集、剧本与对话体组件 | 用户初核：已有部分版式 | 原有诗／剧／对白语义保留。可选精品编译支持已明确识别的对白气泡及显式系统消息面板，朗读内容和顺序不变。 | 不会自动猜说话者或改动对白；浏览器已验证，仍待多端实体阅读器和印刷。 |
| 06 杂志与画册复杂版式 | 用户初核：部分实现 | `abf magazine-print-proof` 生成实际尺寸跨页 SVG；另有 `abf foldout-proof` 输出带折线、出血、折回范围和尺标的右侧单折校样。不覆盖。真实 Chromium PDF 校样已核实尺寸。 | 仅常规双页与右侧单折；未做反侧、蛇腹折、刀模、自动文字排版或印厂验收。 |
| 07 漫画专向排版 | PRD 明确 M1–M3 不包含，独立专项 | 独立 `web/comics/` 支持多页 v2 分镜编辑，另导出静态离线阅读 HTML（SVG 分镜、气泡、台词与换页）；已在实际浏览器验证从编辑器导出并打开。 | 仍独立于出版引擎；未接入漫画 EPUB/PDF 成品或素材系统，不计入 M1–M3。 |
| 08 可视化书稿结构编辑 | 用户初核：部分结构编辑 | 已有批量位置预览与撤销 | 预览变动前后及卷连续性，再确认一次操作；编辑或更换选择会使旧预览失效。不自动重写或挪卷。 |
| 09 可视化存量书导入向导 | 用户初核：已有导入基础 | Studio 导入审阅可预览章节片段 | 可按章核对抽取前几段；无效或重复章节 ID 会阻断确认，不猜测，不提前替换现有稿件。长稿人工纠偏仍需验收。 |
| 10 多形态注释系统 | 用户初核：部分注释形态 | Studio 可预览明确章内编号注释 | 真实重复引用可回到确切位置、未匹配不猜测、不改原文或正式导出；未代表阅读器特定气泡支持。 |
| 11 术语表与人物表双向联动 | 用户初核：部分实现 | Studio 模拟图书内可发回实体位置 | 仅用当前原文精确锚点，以交互标记定位实体并返回索引；不猜测重复位置、不改书稿或正式导出。 |
| 12 修订模式级交互校对 | 用户初核：已有编辑聚合 | 精校严格绑定扫描时的原稿 | 旧建议不再迁移到文中另一个相同字符串；整批只在当前稿件且每条真正应用时标记已审。实际本地窗口逻辑和原生测试完成。 |
| 13 书稿与工程版本对比 | 用户初核：部分实现 | Studio 已接入语义分类筛选 | 同一份对比报告可按正文、结构、顺序、元数据、待匹配查看；不重新执行也不修改两个版本。 |
| 14 增强型全文检索与替换 | 用户初核：部分实现 | 部分实现 | Studio 原生与浏览器预览统一拒绝超过 500 处或零宽匹配的替换，说明原因并保留草稿；未提供替换确认。仍需项目级大型书稿检索与索引验收。 |
| 15 元数据面板与版权页生成 | 用户初核：已有部分字段与版权页 | Studio 元数据编辑和本会话差异 | 设置页保留本次导入最近 20 次显式应用的字段前后值；取消、不变值不入记录；重新导入或重置时清空，不写磁盘。仍缺持久历史。 |
| 16 参数化封面模板库 | 用户初核：已有封面模块 | 现有封面渲染器新增可选验证主题，复用配色、字体、纹样和密度；原默认封面输出路径保留。 | Studio 参数入口、蒙版与局部重绘、正式字体验证。 |
| 17 封面全要素智能排版 | 用户初核：部分实现 | 封面封底书脊已有受控矢量 PDF 校样 | 精确字体与元素边界、样本条码软件扫描线已验证；不赋予 ISBN、不是硬件可扫或印刷认证，当前校样工具仅实色面板。 |
| 18 全书视觉一致性控制面板 | 用户初核：部分实现 | 部分实现 | 可选整书主题与按章细纤维、折痕、无纸纹，纸纹只在章首，源稿和打印样式不变。通过实际 EPUB/样页检查。 |
| 19 个人与团队素材库 | 源码已查：已有 AssetRegistry 与许可策略 | 本地可选素材包含三张经来源核验的 The Met CC0 图及两张 ambientCG CC0 纸纹，附来源与字节摘要。实际 EPUB 嵌入选定的 Met JPG 和一款生效的纸纹，插图有 alt、图注和馆藏出处，默认不乱配图。 | 现有 CLI 只接首款纸纹和批准插图，另一本纸纹未声明已出现在 EPUB；完整团队库、自动素材审批及按卷整套尚未验收。 |
| 20 插图智能批处理流水线 | 用户初核：部分实现 | 独立离线浏览器页批量裁剪、缩放、调色，逐件下载保留透明度的 PNG；实测本地读取、失败隔离与安全格式校验。 | Studio 接入、批量 ZIP、复杂图像格式和 SVG 矢量化。 |
| 21 宣发物料细分派生 | 用户初核：部分实现 | `abf cover-wrap` 实际产生带封底、书脊、封面、出血及安全区的 RGB SVG 校样；拒绝覆盖或越界资源。 | 印刷 CMYK / PDF、渠道宣发全规格、条码合并和印厂验收。 |
| 22 多端并排对比预览 | 用户初核：未确认锚点联动 | Studio 并排预览与同步定位/滚动增量 | 端到端验证真实分页、隐藏锚点、设备差异 |
| 23 可交互阅读器仿真引擎 | 用户初核：部分仿真 | 离线 Web 阅读器及 Studio 注释链接检查已实现 | Studio 只读核对唯一注释锚点与返链，保留原预览沙箱；尚无真实硬件 EPUB 验收。 |
| 24 纸质书内页打印仿真预览 | 用户初核：部分实现 | 真实授权图版与对页校样已联排 | 原 JPEG 字节、95mm 图高及约 909 DPI 在 [2/3] 对页保留；[4/5] 含原尾注和完整馆藏出处。不是印刷认证。 |
| 25 阅读器兼容性矩阵看板 | 用户初核：部分实现 | 按实际视口做真实 Chromium 回归 | 610px 视口双倍字体原近空白页已消失；850px 可见视口置于 610px 分页模型依旧出现。仍需要外部设备。 |
| 26 优化前后效果对比视图 | 用户初核：部分实现 | 同源原始稿、捕获基准与当前版可对比。Studio 复用单任务预览队列：变化时仅处理新请求，对比两侧串行，隐藏时释放旧 HTML；有真实 React 入口测试。 | 已发出的 IPC 不可中断；未测 Windows 工作集峰值。未变化为实体纸张或兼容性验收。 |
| 27 发行渠道预设与平台直连 | 用户初核：预设与部分能力 | 离线渠道交付包制作与验收 | 核对预期渠道、保留的清单摘要和产物；实际验证 EPUB 解析，PDF 仅基本封装检查，未上传或获平台验收。 |
| 28 检查-修复-导出一体化流水线 | 用户初核：底层部分可用 | Studio 导出使用最新预检结果 | 针对确切当前草稿/选项预检，旧报告或不完整修复不覆盖，不重复构建；这不是后端发行权限或原生导出后撤销。 |
| 29 导出历史追踪与版本回滚 | 源码已查：已有历史、快照与恢复函数 | 导出历史界面和离线回滚前对照 | Studio 隔离不同目录的旧选择/回执；CLI 仅检查登记快照与当前产物，不执行回滚或保证旧快照真实性。 |
| 30 审阅交付包导出 | 用户初核：已有自包含 HTML | 可新建不覆盖的本地审阅包 | 真实带批注 HTML 可输出精确文件摘要并与本地交接命令核对；已有文件、稿件或链接目标不被覆盖。未发送。 |
| 31 书内交互外链与导流配置 | 用户初核：部分实现 | 出版链接校验 HTTPS；试读末尾现在有真实可点击的购买按钮，也保留可打印网址。线上未访问目标，默认导出不变。 | 纸书二维码、Studio 优先入口和各阅读器跨端验收。 |
| 32 试读版与样章自动生成 | 用户初核：部分实现 | 试读版可附明确选定的作者简介 | 按精确本地文本生成试读尾页；全书原本、版权、目录范围和购买入口不改，未发布。 |
| 33 无障碍出版合规报告产品化 | 用户初核：有部分规则 | EPUB 包级规则含注释链接语义 | 核对同文档与跨章节的显式注释引用是否指向真实标记注释；尚未做完整无障碍合规验收。 |
| 34 品类项目初始化模板 | 用户初核：部分初始化 | CLI `abf init` 为小说、教材、学术、童书、诗集、剧本建立新项目；拒绝覆盖已有文件，实际剧本样例构建并读取 EPUB。 | Studio 新建向导与其余生产模板的完整预设。 |
| 35 书架与书系/丛书管理 | 源码已查：原 Bookfile 含书系元数据 | 整套书系可以离线预检和构建 | Windows 本地按选定书系构建到新运行目录，预先逐本通过质检，并验证默认继承和单书覆盖。未接 Studio 或团队同步。 |
| 36 版本谱系与修订归档 | 源码已查：已有构建历史、快照与恢复 | 版本谱系可比较已绑定的 Bookfile | 显式登记时仅保留确切摘要；父/子比较拒绝互换、改动和未绑定文件，不读取稿件和归档内容，不证明历史构建来源。 |
| 37 全局命令面板与快捷键 | 用户初核：部分实现 | Studio 命令面板已接入按类别与别名筛选、当前状态判定；本地快捷键校验，禁止冲突/保留组合，不拦输入框或输入法；导出命令进入预检。 | 目前只自定义面板及导航；未覆盖全指令/系统全局热键。 |
| 38 批量处理与自动化发布流水线 | 用户初核：部分实现 | 本地 CI 可执行真实正文预检 | Windows 本地显式开关，输出脱敏原因及重试 ID，不构建、不发布、不监视文件。真实通过与阻断样例已核实。 |
| 39 出版社级多角色协同工作台 | 用户初核：部分实现 | 本地只读角色操作清单与准确交接 | 角色查询与执行共享规则，列出阶段、审批版本、理由与交接要求；没有身份认证、远程协作或 Studio 融合。 |
| 40 书稿体检 BI 看板 | 用户初核：部分诊断指标 | 部分实现 | BI 提供只统计原稿明确标注的对白与精确回跳，区分无对白和无标注；不推断人物、不自动修改。 |
| 41 小说结构化深度分析 | 用户初核：部分实现 | 现有 BI JSON/Markdown 增加作者标记时间线和伏笔检查：按正文与显式日期分列、定位源段、标记未配对及可能倒叙。 | 未推断无标记情节，人物知识图谱、情绪曲线和真实长篇验收仍待完善。 |
| 42 非侵入式结构优化建议 | 用户初核：部分实现 | 非侵入式结构建议可生成离线审阅报告 | 沿用 BI 规则，以原稿指纹和精确行列/字节位置定位；不复制正文、不自动改稿，不推断叙事质量。 |
| 43 营销文案与读者定位辅助 | 用户初核：部分实现 | 本地营销/定位建议并接入 Studio | 实际渠道要求、编辑审阅和代表性样本效果 |
| 44 受控对话式编辑代理 | 用户初核：部分实现 | 已注册可选布局建议的纯本地模型接口，四项模拟测试验证精确批准范围、过期、成本/次数、候选类型和离线回退。配套项目 Skill 与证据门要求实际 A/B 和审批后件复核。 | 未接真实供应商、图片生成调用、Studio 审批动作或发布；有限版式建议和各候选都不是出版资格。 |
| 45 项目级受控 Agent | 用户初核：部分实现 | 部分实现 | 编辑会话为显式单次授权；新的显示用前后对照绑定确切文件与角色，失败保留基准，不授权模型、保存或发布。 |
| 46 有声书制作与脚本预处理包 | 用户初核：未确认落地范围 | 本地有声文本与时间轨 | 支持 SSML 及严格本地 Media Overlay；可从明确选择的已校验音轨导出 WebVTT，时码经 FFprobe 复核；未生成音频、转写或验收外部读书器。 |
| 47 互动书与富媒体出版 | 用户初核：未确认落地范围 | CLI `abf interactive-book map/build` 从真实书稿和显式清单输出单个离线 HTML，支持自测、词条、本书章节分支与打印回退，拒绝无效锚点和覆盖。 | 无脚本或远程素材；不代表音视频、互动 EPUB 或设备兼容已实现。 |
| 48 漫画与绘本动态化交付 | 用户初核：未确认落地范围 | 绘本有作者时间点控制的本地播放器，默认暂停，支持播放、拖动、逐点跳转和退出停止，保留静态文字及减少动态效果。 | 未实现自动运镜、自动翻页和跨平台媒体分发。 |
| 49 多语言版本与翻译协同管理 | 用户初核：未确认落地范围 | TMX 返稿预检可创建新待审文件 | 只校验可信交接与当前正文及目标版本并生成待审，不执行应用、自动审批或第三方 CAT 认证。 |
| 50 数字资产与能力生态市场 | 用户初核：未确认落地范围 | 本地包可做验证；`abf package-credits` 可在新输出中生成实际 EPUB 与完整版权署名页，只对显式选用的素材落地并拒绝不满足商用许可的项目。 | 不安装或嵌入素材本身；不含在线市场、发放授权及计费。 |
| 51 专业出版服务撮合市场 | 用户初核：未确认落地范围 | 本地项目级服务流程支持按能力匹配、限时产物访问意向、指派、退修和验收；测试越权/期限及版本冲突。 | 不是实际权限、在线撮合、托管、交易或通知，未接入 UI。 |
| 52 官方质量认证体系 | 用户初核：未确认落地范围 | 通过现有本地送审证据，再用可核对的证据门和官方 EPUBCheck 实测生成书。七个旧生成物各检测出一项 RSC-005（隐藏地标导航属性）；留作拒绝基线，不伪造通过。 | 需实际修复重导与复验，以及人工、真实设备／纸样、第三方渠道等证据。没有签发官方认证。 |
| 53 ISBN、定价与发行管理 | 用户初核：未确认落地范围 | 部分实现 | 本地目录可核对 SKU、版次及 ISBN-10/13 和其他 SKU 冲突，配合显式本地谱系；已有受控报价记录。 |
| 54 独立 Web 阅读器与作者/书系主页 | 用户初核：未确认落地范围 | 离线阅读、可打印本章及键盘焦点修复 | 由批注定位后可继续翻页，保持正文焦点；作者主页、实际阅读器与印刷仍待验收。 |
| 55 读者端数据回流与批注闭环 | 用户初核：未确认落地范围 | 已绑定同版本私有批注可返回精确原文 | 离线阅读中仅按当前书稿/章及精确段落跳转，也支持恢复的同版本备份；不打开网络或改变导出/统计。 |
| 56 已购读者修订版更新推送 | 用户初核：未确认落地范围 | 离线修订页可明确打开已载入上一版 | 仅明确当地谱系及书范围，匹配章 ID；无法匹配先提示；批注不跨版本转移。没有线上更新推送。 |

## PRD 专项配套

- **Skills（§6）**：增加本地技能实现并接入 Studio Playground；验证范围是离线技能及相关工作台交互，不包含第三方下载、许可证登记或自动执行外部包。
- **模板与字体（§4–5）**：40 套均有实际 EPUB 和 Chromium 样张，不能替代人工或设备验收。已建立 35 字族登记和本地许可证/SHA-256 验证；原版得意黑 Oblique 与 JetBrains Mono Regular 已暂存并通过，33 个尚未入库；待默认嵌入、字形覆盖和许可审核。
- **工程验证（非最终全量回归）**：本轮信息检查点记录 Rust 工作区 **276 通过、0 失败、1 跳过**，早于后续增量；Studio **31 通过、0 失败**；Tauri check **退出码 0**，早于后续回滚增量；Web Reader **6 通过、0 失败**，为前置检查点。各次执行可能覆盖不同代码版本，不能相加或作最新整仓保证。单库直接核验：`abf-project` 36 通过，`abf-assets` 22 通过。

## 如何试验

以下命令从仓库根目录运行；用自己选择的、尚不存在的输出路径替换占位符。CLI 示例假定 `abf` 已可执行。

- **固定版式绘本**：`abf picture-book crates/abf-cli/examples/picture-book/book.json --out <new.epub>`。用相应阅读器打开生成的 EPUB；已核验的是 CLI 生成，不代表所有阅读器兼容。
- **按章 SSML**：`abf ssml samples/fanren-xiaozhuan.txt --language zh-CN --out <new-dir>`。核对输出目录中的逐章 SSML 和清单，不会生成音频。
- **Web 阅读器**：入口 `web/reader/index.html`，通过本机回环 HTTP 地址访问。已有隔离 Chrome 验证记录。基础测试文件为 `web/reader/catalog.test.mjs` 与 `web/reader/notes.test.mjs`。从根目录运行 `node --test web/reader/catalog.test.mjs web/reader/notes.test.mjs` 可复查该批逻辑；本表不推断后续测试计数。
- **项目与素材模块**：`cargo test --offline -p abf-project`、`cargo test --offline -p abf-assets`。从单元测试复查继承、谱系、审批、翻译记忆、发行目录及素材许可，不需真实书稿或平台凭证。

## 首批集成验收（2026-12-20）

- Rust：`cargo test --workspace --locked --offline` **306 通过、0 失败、1 项外部 PDF 测试跳过**。
- Tauri：`cargo check --manifest-path studio/src-tauri/Cargo.toml --offline` 退出 0，含新的恢复命令；未安装桌面构建，也未实机操作原始归档。
- Studio：**31 项测试通过**，`npm run build`（TypeScript 和 Vite）通过。
- 独立阅读器：Node **10 项测试通过**；隔离 Chrome 验证导览、试读边界、笔记、手动修订切换和绘本文字时间点。
- Git 差异格式检查通过（按现有 Windows 换行格式）；未提交、推送或部署。

本次实现由六个 GPT‑6.2 Sol（默认推理）的 Dot 原生子代理分工，主线程独立执行整库回归。上述为阶段验收，不是全量 PRD 完成，也不是印刷、阅读器兼容或平台合规认证。

### 本轮新增的本地复查入口

- 教材正文：`abf build --bookfile Bookfile.toml --textbook-edition student`。`teacher` 与 `answer-booklet` 各自隔离。
- 样章：`abf convert manuscript.txt --out preview --sample-percent 70 --purchase-url https://book.example/buy`。用公开或合成书稿，确认样章标识、水印及截去内容未出现在导出文件内。
- 导出历史：Studio「出版前体检」的历史入口。恢复选中归档到新目录，不覆盖现有产物。

### 下一批验收顺序

先收尾 Studio 结构与可撤回编辑、版权元数据及真实导入边角；并行补齐模板矩阵（含学术、诗剧、杂志）与真实标尺。随后验收印刷／阅读器矩阵、渠道最小集和进阶交付；跨角色云协同、权限、审批、市场及真实发行是独立生命周期，未联调不作生产结论。漫画专项 #07 与动态绘本 #48 分别跟踪。

## 第二批集成验收（2026-12-20）

- Rust 工作区 **331 通过、0 失败、1 项外部 PDF 测试跳过**，Tauri 离线检查通过。
- Studio **37 通过**，TypeScript 与 Vite 生产构建通过。Web 阅读器 **10 通过**，独立漫画原型 **3 通过**。
- 40 套模板的合成书稿 EPUB 均通过结构检查，并有由其实际 XHTML/CSS 打印的 Chromium 样张。40/40 基础色对比回归通过；不同主题和实际阅读器/印刷仍待检查。
- 仍未全量验收。后续优先实体版权页、书架与系列的可用入口、纸书封面印前与跨端比较；保留真实平台、云端、市场及读者数据的生产验收差距。

## 第三批集成验收（2026-12-20）

- Rust 工作区 **349 通过、0 失败、1 项外部 PDF 测试跳过**；Tauri 离线检查通过。
- Studio **48 通过**，TypeScript 与 Vite 生产构建通过；独立阅读器和漫画原型合计 **13 通过**。插图处理 Node 与隔离浏览器合成图片演练通过。
- `abf cover-wrap crates/abf-cli/examples/cover-wrap/cover.json --out <new.svg>` 已实际生成展开封面校样。`web/illustrations/index.html` 可直接打开；只处理显式选择的本地图片。
- 未完成项的下一优先级：把语义差异/实体索引对接审阅、书系/谱系对接真实 Studio、完备真实设备印前验收，再扩展多语言协同、发行和完整平台服务。代码与验收台账均保留在本地，未提交或部署。

## 第四批集成验收与 Windows 试用构建（2026-12-20）

- Rust **351 通过、0 失败、1 项外部 PDF 测试跳过**；Tauri 离线检查通过。Studio **48 通过**，Web 阅读器与漫画原型合计 **16 通过**；插图和字体登记的 Node 核验通过。暂存字族 **2 / 35**（计划内置 **2 / 8**）。
- 当前阶段 EXE：`target/abf-v2-windows-checkpoint/release/autobookforge-studio.exe`，同目录保留 `WebView2Loader.dll`。文件 8,378,368 字节，SHA-256 `8161E8056C38A5A55E97BC874240FB77DB682C6DE973C21B4D314AA390B1F171`。在新目录离线 release 构建通过，原版本及其权限未改；未安装、分发或实际启动桌面程序。
- 书系查询、发行打包和 Web 预览已是实际本地入口，但书系继承构建、渠道直连、云端角色和市场仍未完成。CI 仅是未启用的示例，远端未运行。

## 第五批集成验收（2026-12-20）

- Rust **358 通过、0 失败、1 个需外部运行时的 PDF 测试跳过**；Tauri 检查通过。Studio **54 通过**，TypeScript/Vite 生产构建通过；本轮修正大纲测试固定等待后，按真实界面状态等待，连续两次前端全量通过。
- Web 阅读器、静态试读发布工具及漫画原型合计 **20 通过**；插图与字体登记工具通过，离线 CI 源码测试 **2 通过、1 个受 Windows 符号链接权限限制跳过**。
- 真实 PDF 外部测试已另尝试，受管环境中 Chrome 异常退出、Edge 超时，暂不计为通过；继续用隔离的 Typst 路径验证。现有 Windows 试用版是上一批的快照，未被覆盖。
- 后续必须补完：导入转持久工程、书系继承直接构建、工作台兼容证据入口、外部出版平台与真实测试矩阵。只有本地接口或已通过单测的条目仍不是全项验收。

### 第五批追加：真实 Typst PDF 验证

- 官方校验通过的 Typst 0.15.1 在项目忽略目录中运行，仅该进程设置 PATH，未安装到系统。实际 CLI 生成 2 页 A5 合成 PDF（13,407 字节）。已独立核对页对象、PDF 头尾及 SHA-256 `1973A96E369B83AFEF063DBA52C3BA5A803302882BEB828C4C101DC5A8098D6A`。这不等同于 Chromium 回退、真实书稿字体覆盖或印厂验收。

## 第六批集成验收（2026-12-20）

- Rust **363 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 检查通过。实际 Typst 样稿结果保留于第五批追加记录，不与忽略用例混算。
- Studio **60 通过**、TypeScript 与 Vite 构建通过；Web 阅读器、发布打包/增量、独立漫画合计 **23 通过**。离线 CI 测试 **2 通过、1 个受 Windows 符号链接权限限制跳过**；插图与字体登记工具核验通过。
- 第六批打通了可另存的 Studio 审阅稿、实际书系 EPUB、学术 EPUB、命令面板与本地发行修订增量。前一个 Windows 阶段试用版保持不变。仍未通过全量 PRD，继续第七批。

## 第七批集成验收（2026-12-20）

- Rust **371 通过、0 失败、1 项浏览器 PDF 用例跳过**；另有真实 Typst PDF 样稿的阶段证据。Tauri 检查通过。
- Studio **65 通过**，TypeScript 与 Vite 生产构建通过；Web **27 通过**，字体暂存 **2 / 35**，离线 CI **2 通过、1 个权限限制跳过**；Git 差异格式检查通过。
- 本轮接通素材许可署名、Preflight 阅读器/送审证据、MP3 音文同步 EPUB、本地角色审批与发行目录，以及自愿读者报告的阈值汇总。仍未通过全量验收；线上直连、云部署、真实读者身份、第三方认证、设备及印刷须独立验证。阶段试用 EXE 没有替换。

## 第八批集成验收（2026-12-20）

- Rust **380 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 检查通过。Studio **66 通过**，TypeScript 与 Vite 生产构建通过。Web **30 通过**；插图与本地 CI 验证保持通过（CI 的符号链接用例因 Windows 权限跳过）。
- 独立字体核验已确认 **3 / 35** 个暂存字族，其中 **3 / 8** 个是计划内置；新增原版 Noto Sans CJK SC Regular 2.004 及完整许可证。尚未集成到默认 EPUB 建构/实际字形和嵌入验证。
- 书架和素材、媒体、试读购买链接已接到明确本地入口；没有上传、发布、交易或抓取真实读者。已启动下一批编辑和版式闭环，继续保留既有试用 EXE。

## 第九批集成验收（2026-12-20）

- 恢复后补跑冻结版本：Rust **386 通过、0 失败、1 个需外部浏览器的 PDF 用例跳过**；Tauri 离线检查通过。Studio **70 通过**，TypeScript/Vite 生产构建通过。Web **33 通过**。插图、字体验证及 Git 差异检查通过；CI **2 通过、1 项 Windows 符号链接限制跳过**。核验仍为 **3 / 35** 字族。
- 可用入口：Studio 具名卷章与草稿另存；独立漫画编辑器多页 v2；封面 CLI 矢量条码；CLI 内部质量材料；跨页 SVG 校样。受控提案组件属于已测试但尚未接通 Studio 的部件。原始 PRD、现有 Windows 试用 EXE 和 DLL 未改动。
- 下一批六个 GPT-6.2 Sol（默认推理）Dot 原生子代理已分线推进；下一批变更不计入本次冻结快照验收。

## 第十批集成验收（2026-12-20）

- Rust **395 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 离线检查通过。Studio **71 通过**、TypeScript/Vite 生产构建通过；Web **36 通过**；插图、字体登记及 Git 差异检查通过，CI **2 通过、1 项 Windows 符号链接用例跳过**。
- 独立固定版本字体核验新增 [Noto Serif CJK SC 2.003](https://github.com/notofonts/noto-cjk/releases/tag/Serif2.003) 原版字体及 OFL 许可证：**4 / 35** 已暂存核验、计划内置 **4 / 8**。Typst 禁用系统字体，使用这一字体生成 7,737 字节合成 PDF；未默认嵌入、安装或用于全书矩阵。
- 第十批可操作功能：互动书与杂志校样 CLI、漫画离线阅读 HTML、Studio 段落编校内存预览、BI 书稿时间线与伏笔。跨页真实 Chromium PDF 样本 22,246 字节，SHA-256 `EAA70AB2B0F4533D76C61DC06CBDA810417F2012E2C6444A7E2F4A8B758F7F9A`；实测了左右裁切、折缝和文字，不等于最终印刷。当前试用 EXE SHA-256 与第四批相同，未重新安装、分发或替换。
- 仍未通过整套 PRD 验收；真机阅读器、印厂、正式认证、渠道直连、多租户身份、线上读者授权/更新及市场不是本地验证能替代的。第十一批继续导入、卷章、排版预览和翻译的本地闭环。

## 第十一批集成验收（2026-12-20）

- Rust **405 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 离线检查通过。Studio **75 通过**、TypeScript/Vite 生产构建通过；Web **36 通过**；插图、字体登记（当前 **4 / 35**）和 Git 差异检查通过，CI **2 通过、1 项 Windows 符号链接用例跳过**。
- EPUB 真进程测试已覆盖限额、预检报告、版权、跨章脚注与往返链接。全书 HTML 预览经真实前端入口验证抑制重复请求及清除隐藏 HTML；未做 Windows 内存峰值测量。卷重命名/移除的存草稿和重新打开已验证。
- 右侧拉页 PDF 实测 261×106 mm，19,031 字节，SHA-256 `BC4152A3AB489C9E88BAE16EF085631ABFCC125F6EFE8328089F6084CCD1E9D6`（非印前标准验收）；本地翻译交接目前为库 API，不代表 CLI/Studio 已接入。现有试用 EXE 未被覆盖。
- 跑通中文互动书与杂志示例并收录到 README/RUST 文档。第十二批正把拉页和翻译交接接到 CLI；EPUB 插图、设备/印厂及外部服务的真实验收仍未完成。

## 第十二批集成验收（2026-12-20）

- Rust **407 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 离线检查、Studio **75 通过**及 TypeScript 通过。沿用第十一批相同 Studio 源码的生产资源，不重写正在用于试用版打包的 `studio/dist`。Web **36 通过**，插图检查、Git 差异检查通过；CI **2 通过、1 项 Windows 符号链接用例跳过**。
- `abf foldout-proof` 已从 CLI 生成实际尺寸右侧单折 SVG，内附中文示例。翻译 CLI 的交接、预览、确认和草稿回写真实进程测试通过，抵抗重复、过期和并发覆盖。无网络、无需凭证，未将变化自动标记已审。
- 原版 OFL 许可证及原始资源新增 LXGW WenKai Regular、EB Garamond Regular、Inter Regular，登记 **7 / 35**，其中计划内置 **7 / 8**。Inter 为原版 WOFF2，仅证明本地资产；未装系统或实测 EPUB/桌面嵌入。IM Fell Flowers 许可另有条款，未纳入；其余字族仍未验证。
- 未完成全部 PRD。下一阶段补齐 EPUB 插图保留与 Studio 分卷目录，设备矩阵、印厂、线上渠道身份与市场仍需专门验收。

## 第十一批 Windows 试用包（2026-12-20 补记）

- 新独立 Windows x64 release 离线构建成功，ZIP：`dist/AutoBookForge-Studio-0.1.0-win-x64-prd-v2-p11.zip`，4,120,707 字节，SHA-256 `AC1B6071D90FF15B935359800F0A7506F1BDE5A28EA3D7DB2C13DD77AFD4B20B`。
- ZIP 中的 `autobookforge-studio.exe`（9,339,392 字节，SHA-256 `E363D70135DEDDCE2385043C60E1604279A368B87D9F21BCAE0D231ACEE1B0A4`）和 `WebView2Loader.dll` 均复核了字节。需系统 WebView2 Runtime，解压后让两文件同目录。旧第四批 EXE 的散列不变。未实际启动桌面、安装、上传或发布。
- 这是第十一批 Studio 界面和核心的冻结版本；第十二批新 CLI/字体、以及后续 EPUB 分卷目录和图片未打入这个试用包。

## 第十三批集成验收（2026-12-20）

- Rust **413 通过、0 失败、1 个浏览器 PDF 用例跳过**；Tauri 离线检查、Studio **76 通过**和 TypeScript/Vite 生产构建通过。Web **36 通过**，插图、字体登记（**7 / 35**）和 Git 差异检查通过；CI **2 通过、1 项 Windows 符号链接用例跳过**。
- 实际 EPUB ZIP 检验了分卷、续卷、顺序相同的 OPF spine、样章投影、缓存和拒绝无效卷引用。该路径从已保存的 Studio 草稿出发，在印前预检中按需打开；默认扁平目录不变。
- 实际 Windows CLI 检验了可选插图包（本地封面/PNG/JPEG 字节、BLAKE3、源位置、重复引用和省略原因），以及目标在检查后被创建时的原子拒绝。没有自动抽取、源文件改写或原版式还原；非 Windows 客户端未接通发布目录。
- 两份 Cargo 锁文件只补用既有 workspace serde 的依赖边，外部依赖版本和校验值未变。旧版及第十一批试用 ZIP 未改；本批新入口未重新打包。

## 第十四批集成验收（2026-12-20）

- 重跑结合诊断后：Rust **418 通过、0 失败、2 个外部运行时用例默认跳过**；其中真实 Typst 尾注 CLI 用例**单独执行通过**，浏览器 PDF 用例仍跳过。Tauri 离线检查、Studio **78 通过**及 TypeScript/Vite 生产构建通过；Web **36 通过**，插图、字体（**7 / 35**）及 Git 差异通过；CI **2 通过、1 项 Windows 符号链接用例跳过**。
- 初次整库中 Windows 插图包成功路径出现一次 OS 拒绝访问，原稿、已有目录和目标均未损坏，未留阶段输出。相同环境 12 次定向复测、以及加分阶段诊断后的完整回归均通过；尚无证据确认根因，未放宽安全检查、未新增重试或宣称永久修复。
- 已接入 Studio 大纲批量预览/确认/撤销、导入图稿清单（同次读取、有限的只读元数据）及 Typst PDF 全书尾注 CLI。另独立核验实际合成 PDF 4 页、两章正文到尾注页的内部跳转数量 **2 / 1**，多章同编号没有串章。
- 未覆盖第十一批试用包或旧版；上述新增源码未重新打包。全套 PRD 仍待设备、印厂、线上渠道、协同权限和市场等真实验收。

## 第十五批集成验收（2026-12-20）

- Rust **420 通过、0 失败、2 个外部运行时用例默认跳过**；Tauri 离线检查、Studio **80 通过**和 TypeScript/Vite 构建通过；Web **36 通过**，插图、字体（**7 / 35**）、Git 差异正常；CI **2 通过、1 项 Windows 符号链接跳过**。
- 再用已核验 Typst 0.15.1（项目本地，进程 PATH）额外通过 1 个真实尾注 CLI 及 2 个 Studio/管线真实 PDF 用例，未与默认 Rust 数重复统计。验证导出开关、默认无回退、缓存及同次导出 EPUB 分卷不变。
- Studio 引入只读导入快照搜索，不替原稿或建议，旧片段无准确现行锚点时不跳转；现有试用 ZIP 未重打包。
- 用户新增重点：参照本地精品书和成熟工具，优先打通正文不受装饰影响的章首纹样、明确对白样式、独立插图与开源素材的批量策略。样书素材不进入项目。

## 第十六批精品排版集成验收（2026-12-20）

- Rust **424 通过、0 失败、2 个外部运行时用例默认跳过**；Tauri、Studio **80 通过**、TypeScript/Vite、Web **36 通过**、插图、Git 差异及字体（**7 / 35**）核验通过。CI **2 通过、1 项 Windows 符号链接用例跳过**。真实 Typst 的 CLI 1 项与共用管线和 Studio 2 项另通过，不与默认 Rust 数重复统计。
- 实际 `abf editorial-edition plan/build` 从本地话本生成三套原创章首风格 EPUB；计划覆盖整本，按章可覆盖且绑定稿件摘要，不把旧章节配置套到新版稿件，不写原稿或覆盖已有输出。
- 合成 EPUB 与 Chromium 校样验证不同章头、明确对白/系统样式、无对话误匹配、阅读顺序与注释、白底打印轮廓。不是引用作品样书的视觉复刻或 Typst 的印刷认证。
- 本地五本 EPUB 只读查看了结构，AZW3/MOBI 未渲染。可选 `assets/premium-open-art/` 三张 The Met CC0 原件附出处，默认未嵌入或发布。原始 PRD 和现有试用 ZIP 均未改动。
- 新最低标准详见 `PREMIUM-EDITION-DESIGN.md`：零 LLM 自动出版副本与可审计精校，默认贯通 Studio；本批 EPUB 设计仍是独立入口，下一批接主流程。

## 第十七批默认离线工作流验收（2026-12-20）

- Root 实跑 Rust **431 通过、0 失败、2 个外部测试默认跳过**；Tauri 离线检查通过。并行 Windows 测试临时目录撞名已修复只改夹具，连续五次 16 线程 pipeline **27 通过**。Studio 独立重跑 **82 通过**，无桌面监听相关遗漏，TypeScript/Vite 生产构建通过；Web 上批 **36 通过**，本批未改 Web。未重复计入上批真实 Typst 专项。
- 实际 Studio 主流程默认「本地精排」。原稿和标准输出保持不动，新的 `output/local-quality/<新建运行>` 实际生成 EPUB、副本审计，保留分卷目录、出版权益链接和脚注；未证明完成时保留 `INCOMPLETE`。自动规则只限确定性 NFC，未接完整默认 L1/L2 待审清单。现有试用包仍未更新。
- 原创《潮线手记》已生成真实 EPUB（三章三种章首、明确对白与脚注，6,358 字节），已交付单独样章；用户反馈仍不够精排。之后以同宽隔离浏览器实看五页参考与样章，确认短板为章首层次、正文行宽和真实插图/底纹，而非换颜色。下一批以实际馆藏插图和合法纸纹入 EPUB 的可见版式为准，不用私有参考素材。

## 第十八批真实图纹与质量门（2026-12-20）

- Root 整库 **433 项 Rust 通过、0 失败、3 项外部测试默认跳过**；Tauri、Studio **82**、TypeScript/Vite、Web **36**、插图/字体登记（7 / 35）与 Git 差异通过；CI 2 通过、1 Windows 符号链接用例跳过。三项真实 Typst 和一项真实 EPUB 图片＋纸纹用例另行通过，不与整库数字重复统计。
- 原创《潮路》从真实 CLI 生成，ZIP 内确实同时有 Met 70033 的原始 JPG 及 ambientCG Paper 001 的 CC0 纸纹 PNG，且实际画面章首纹理生效、白底正文不受影响、插图在明确段落之后。第一次关作者样式会溢出，已留作被拒绝的内部样品；新档经实际 Chromium 在 320/360/778 px 启用与关闭样式检查，均无横向裁切。现为可比较样张，不等于覆盖整书或不同出版风格。
- 本地新增 `assets/premium-textures/` 两款实际纸纹（附两个官方原始 Color 图与派生瓦片摘要），当前样章只使用细纤维 Paper 001。用户的参考图及参考书不进入输出素材。
- 新增 `skills/autobookforge-editorial-qa/SKILL.md`、验收细则和可执行 `tools/editorial-quality-gate/`。根独立 **5 项通过**，可保持 HOLD/仅预览/可送审，而不是自动发布；同稿基准、图像审批摘要、候选不退步、真实设备或印样证据均有明确边界。无模型/图像外部调用。
- 42 套结构化候选已注册；布局库锁定离线 **57 项通过**。这是目录及兼容性，不计出版验收。下一步先做古典与插画叙事整书的真实角色，目录中的其他候选逐个产出、对比、核查，再进入实际验收。

## 第二十批：实际版式候选、审核和合规拦截（2026-12-20）

- 根整库 Rust **445 通过、0 失败、4 个外部测试默认跳过**；Tauri、Studio **82 通过**与 tsc/Vite、Web **36 通过**；插图、字体（7 / 35）、Git 差异通过。CI 2 通过，Windows 符号链接用例 1 跳过。真实 Typst 3 项、实图/纸纹 EPUB、6 候选真实 ZIP 与质量门 5 项分别重验，不混入默认计数。
- 实现 6 个章级候选可真实导出，比较同一份 CJK 稿的结构差异。其余 36 个仍为候选目录，全部都没有经历整书、真实阅读器与印刷的出版验收。应用作者界面未重做。P18《潮路》 CSS-off 窄屏独立核验 320/360/778 px 后不再横向溢出，原图和真实纸纹保持；保留为样张，不将其套成所有风格。
- 离线精排 v2 报告实际列出待审规则、锚点和覆盖限制，L2 不自动改文。可选布局建议 4 模拟测试只验证接入边界，没有真实模型、图像调用、稿件外传或自动发布。
- [W3C EPUBCheck 5.4.0](https://www.w3.org/publishing/epubcheck/) 官方便携件经已发布摘要复核后本地执行。上述窄屏样章及 6 个内部候选共 7 份，均有一项相同的 `RSC-005`，为隐藏地标导航的 `aria-label` 不合规范；各 0 警告。旧文件保留作拒绝基线，未上报「通过合规」。下一批做整书角色并修复后实际重导。

## 第二十一批：整书产出与合规拦截复验（2026-12-20）

- Root 整库 Rust **449 通过、0 失败、5 个外部用例默认跳过**；Tauri、Studio **82**、TypeScript/Vite、Web **36**、字体（**7 / 35**）、插图和 Git 差异通过；CI **2 通过、1 项 Windows 符号链接跳过**。三个真实 Typst 项、原创整书结构检查及 5 项审批证据门分别通过。
- 实际 CLI 原创《薄霜簿》`target/abf-whole-p21-frost/薄霜簿-整书预览.epub`，780,335 字节，SHA-256 `D016CA0D1CF3F3AD0C6ED4C1436A982F459199EF1F052776EE0FC3D81A3A34A6`。独立结构检查验证封面、半扉页、正扉页、唯一正式目录、三章顺序、授权馆藏图、真实双向尾注和仅有依据的后记/版权。原稿及旧输出未变；未使用 LLM 或外部图像模型。
- 修复共通的隐藏地标导航规范问题后，新导出结构夹具及这本真实 CJK Frost 经 [W3C EPUBCheck 5.4.0](https://www.w3.org/publishing/epubcheck/) 均 **0 错误、0 警告**。没有把旧七份失败文件追认为合格，没有对书样宣称发行。
- 独立 Chrome 在 320 / 778 CSS px 检查可读性，封面 120px 缩略可装下。**视觉评审仍 HOLD**：封面偏淡、识别度不够；半/正扉页接近，桌面正文约 45 个汉字宽偏宽，尾注与版权不共用版心。后续用不同的原创封面与收窄内页重新验收。这不是 42 套中的「已过出版」。叙事样书的合法图片和场景锚点还在另行接通；实体阅读器和纸本尚未验证。

## 第二十三批：纸纹、章首图和封面兼容

- 离线整书可显式选择核验过的 ambientCG Paper001，纸纹只绑定章首，可关闭；ZIP 内仅一份贴图，单列来源与授权，不改变正文及图版。章首图与章中图分角色，必须分别绑定到作者首标题或分场锚点；同素材只打包一次，未选图的章节无占位。封面保留适应窄屏的无 CSS 尺寸提示。
- 实际《薄霜簿》古典纸纹稿 858246 字节，SHA-256 `4A3B1BD7B87188A71E30DBBD9A257B3C370BEE19AEA0456D4C8B6F20E956D90F`，保留窄栏、竖题、章中图和可返跳尾注。独立组合夹具 `approved-combined.epub` SHA-256 `5D0CBCFDB759ACC27623E3D1811BE536CE23EC2B8EF0C342A79C63BBD3A44BB7`，实际验证章首图在活标题前，章中图不移位。两者 EPUBCheck 5.4.0 零错误、零警告。组合夹具在 Chromium 320/778 像素、开关样式下无横向裁切，正文无纸纹。
- 仍为离线预览：《东站末班来信》没有随意套用演示章首图；铁路素材另行核对授权与视觉适配。完整视觉样本、真实阅读器、适用的印刷样张及不少于 42 套逐套验收未完成。

### 第二十三批补验：整书实际样页

- 根级离线回归：Rust 458 通过、8 跳过，Studio 82、Web 36，通过 Tauri 检查、Studio 生产构建和独立 3 项真实 Typst PDF 测试。跳过项未计为通过。
- 《薄霜簿》实物在 Chromium 下关闭作者样式后 120/320/778 像素视口封面均为 104×156，不裁切。正常样式保持响应式。320 和 778 像素逐像素对照证明只有章首因纸纹变化，正文无改动，正文行宽保持 276 / 544 像素。不能据此推断实机或印刷合格；横式章首仍较单一。

## 第二十四批：真实铁路章首图与视觉阻断项

- 独立核验 Getty 藏品 84.XM.695.22《The Hand of Man》图像专属 IIIF 记录标为 CC0。将经过尺寸与哈希校验的原始 JPG 纳入封闭授权表；仅显式允许作为所选原稿的首标题前图版，不允许以任意文件、封面或正文图版替用。Met 同题藏品因授权页面与 API 不一致未导入。
- 实际离线《东站末班来信》8,041,010 字节，SHA-256 `2BF738C8DA7BEC64EC28C5B9EEF614680ADCF6260E30F1DE99C2A5F4E3DD154A`，章首铁路图、原分场图、章内注释分别保留，来源页含准确编号；图片仅为历史题材参考，不伪称虚构东站实景。根级必备角色与独立 EPUBCheck 5.4.0 通过。
- 逐页对照辅助工具仅给本地 Browser 证据，不表示过稿。实际检查发现打开样式时铁路章首图有效，但过长图注拖开标题、封面出现单字断行；关闭作者样式时旧图版口径少算垂直滚动条，修正后在 320px 测到 7px 横向溢出。以上均保留为改稿项，未认定出版级。

## 第二十五至二十七批：古典章法与叙事开篇复核

- 《薄霜簿》可选章法绑定确切原稿与原有韵文。三章独立变换留白、对齐、规则线和入文距离；第二章四行原韵文保留、顺序不变。真实 EPUB 320/778 像素独立比对，实际章首不同不靠配色，保持同一正文行宽、版次、注释和图版链接。HTML 图像无作者样式回退改到 240 像素并由原有比例计算，样式开启的尺寸、图片原字节和文字不变。最新 Frost 预览 SHA-256 `92976A874F65116585C5F1B21BABB15EB9AA2806F2732CC69ACDAFF4B1D442AB`；通过 EPUBCheck 5.4.0。
- 《东站末班来信》封面标题从 5+1 字变为平衡两行；Getty 图注与作品页详细署名分离，保留历史照片而非虚构实景的说明。320 像素实际图注约 121 → 40 像素，幕标题提前约 69 像素，除首章图注外 ZIP 内文档不变。最新 East 预览 SHA-256 `79CFC1C0E7189FAA2CC544387465063F910C3CEB4110A73758058E78EF200DF1`，待最终独立报告核对。
- 为 Studio 提前抽出仅内存的整书计划校验，固定确切原稿、素材与配置，不读写或收发路径，不声称已接 UI。两样书仍是技术验收稿；叙事系统信息、真实阅读器、纸书打样和 42 套逐套出版级验收继续处理。

## 第二十八至二十九批：系统提示、目录与数字打样

- 叙事整书只对显式原稿段首 `【系统】` 两处提供可选信息块；普通对白和文本顺序、书签及图版不变。实际 P28 EPUB 经独立 EPUBCheck 通过。P29 两种整书目录只在官方导航文档上加受控样式；原目录、地标、所有页面和图片保留。实际 Frost SHA `11D62E5A5DCB76995EC5A93B1C50A27E19DFA1A63E5563DC51B04D935EF3DFD2`、East SHA `10E9CD7F0F03C2E707BA0B19C12C18FA328B8F01D6B0DB8D493462E77796B123` 均官方零错误零警告；320px、200% 文字、键盘焦点与关闭样式的长目录夹具通过。真实硬件阅读器未测。
- 单列 A5 数字打样工具。用锁定 Typst 0.15.1 真实导出的原创新短稿 4 页，页面规格 419.528×595.276pt，两个正文标记在第 2/3 页、尾注只在第 4 页、可提取文字未超边。这个原生 PDF 没有栅格图，不继承精排 EPUB。不是实物印刷、色彩或出血验收。新增 PDF 辅助测试 2 项通过。
- 本批最终根级离线回归 Rust 471 通过 / 8 跳过，Studio 82、Web 36、Tauri/生产构建与真实 Typst 3 项均通过。两种后续学术/教学原始小样暴露旧 `##` 分章问题，不计完成套数；先修复明确选择的结构策略，再回归注释和版式。

## 第三十至三十二批：样稿结构及离线规划与导出一致

- 《雨量札记》和《纸桥实验》暴露默认导入把二级标题拆成新章的真实缺口。整书现可显式选 Markdown 层级：一级开新章、下层仍留章内，默认旧行为不变；位置型旧侧车和新层级的危险混用先拒绝。实际原稿无改动，两个 EPUB 各两章，一章一个真实子标题；学术稿四处双向脚注跳转、跨章同名注号独立。两者官方 EPUBCheck 5.4.0 零错误/警告；学术注字号相对缩放，教学长标识开启作者样式可在窄屏和 200% 换行，裸样式长标识仍未验收。
- P29 两种主样书共 48 个本地 Chromium 对照视图，真实 305px 可视宽度下，字体、240px 图版和 104px 无 CSS 封面未出现横溢。实际东站系统信息不改原文，普通对白维持正文。环境未找到可直接使用的独立 EPUB 阅读器或实体打样，不给出版证书。
- 已完成只在进程内的精排预览链：重新校验计划，重新用同一份素材和稿件字节打包，64 MiB 上限；真实合成稿的 ZIP 字节与原文件导出一致。尚未接入 Studio 原生文件选择、授权、界面和保存；不接受 WebView 自报路径。已实现并实测作者可以提供封面词组断行的独立渲染 API，未改变当前 EPUB 成品。
- 独立 Typst 160×240 mm 数字内页样张实测奇偶左右镜像 14 / 32 mm，尾注在末页唯一一次，导出不可覆盖既有文件。不是 EPUB 精排搬入 PDF、实际出血、色彩或上机印刷验收。

## 第三十三至三十六批：原生入口、授权素材与扩展版式

- 实际东站 EPUB 版式只改 CSS，桌面正文宽 720→576px、狭窄图注移到图下，原文本、图、来源、章首和 EPUB 顺序不动。SHA-256 `3AE1108E0D6FC7AC3EC0EBA9FC51EB603BB760F7F4324C18CABEFCF5DAE41F55`；结合古典 P29 对照共 48 屏及另外 10 项 200% 文字检查不横溢。长图注仍偏长，物理浏览和印刷未验收。
- 原生精排会话已通过合成输入的过期、取消、一次消费及真实内存 EPUB 测试。Windows 受控选稿入口真实本地文件句柄与 NTFS 限制测试 4 项通过；不信任网页自行传路径，无原稿、授权、链路以外访问。只编译原生选择器和调用骨架，未实机点验、未接安全保存，也未发布。普通 Studio 工作流保持原样。
- 原生 `pdf-interior-proof` 实测 160×240 mm 镜像装订边，新增 `--running-furniture` 才印书名及交替外角页码，扉页无运行页眉，尾注保留。另增只读取用户明确指定两份 Bookfile 的清单对比，报告结构和字段，不读取被引用文件，不等同工程档案历史对比。
- 沈周馆藏 CC0 虎丘画实际进入《虎丘短记》原章首，画、活标题、图注、版权各自有真实位置。实际 EPUB SHA `53AB7E963DEB9AF9767343345EBB7075A40B2ADB6A2EDD7C74E0FC53E1219370`，零 EPUB 格式错误/警告，实际 320/778 像素含无样式无横向溢出。另两件 CC0 材料已证实，均不得用作错体裁的填充素材。
- 同一原始混合书稿实际输出两个新增候选：`centered-gate` 原行诗节居中、窄栏节奏；`exercise-workbook` 可读教学框、同章注释。确切修正稿 SHA `1B11E319BA18DC3087782DEA8990F56DEF9250F38D510C0505297C2A59398122` / `830B9CF63D77865F3EBA9EE5B3015BBB22821F781A15DD7D4EE6465AB41548C0`，官方 EPUBCheck、12 屏对比及双向注释已核对。只是候选版式，不是整书出版验收。
- 42 套真实证据编译器独立单测与原工具共 10 项通过：照片、颜色或贴图不算独立差异；必需 EPUB/PDF、真实阅读器、实体样张、编辑证据任一缺失都不计达标。真实 42 套尚未逐个验收。

## 第三十七批：Windows 本地另存试验与十套实际可导出候选

- 原生系统菜单窗口首次完成选择明确本地 EPUB 包、原生确认、离线生成、单独的原生另存确认。既有完整字节和指纹写入同卷新文件，未重新生成、不覆盖旧文件；过期、取消和窗口变化停用。具备真实 NTFS 对照并通过 12 项 Windows 测试及 locked 离线检查，独立读取源码复核无覆盖回退或浏览器数据传输。未实地点击窗口，崩溃时可能残留临时文件。项目中新增中文操作指南及独立合成样稿；未发布或替换旧版。
- 根级回归曾因旧测试仍要求精确 6 个候选 ID 失败；更正后严格逐一实际导出 10 个，仍拒绝不支持和覆盖。最终根级离线 Rust 491 通过、9 跳过，Studio 82、Web 36、生产构建和独立真实 Typst 3 通过，Windows 原生另外验证。此数字不是出版通过数。
- 新增分级论纲和书信清单，同一确切原稿真实分为 H1/H2/H3，章节顺序、对话、四行诗、双向注记均不变。真实浏览器 12 次 320/778 像素（含关作者样式和 200% 字号）不溢出，官方 EPUBCheck 通过。注意大字号长注需要更多滚动，不计出版验收。
- 闵贞《仿米芾山水》通过限定许可与原段落锚点接入古典正文图版，而非裁成横幅；《雨后藏页》实际 EPUB SHA-256 `a1d9403941753a07c17a4bdacd153a68a9c8f86f37e27d84c5a2bb9edc5512f3`，320/778 含无样式及官方 EPUBCheck通过。其他用户原稿和旧试用版未作替换。

## 第三十八批：Windows 内测试用包与排版候选扩展

- 新建本地未签名 Windows x64 内测 ZIP `dist/AutoBookForge-Studio-0.1.0-win-x64-p38-internal-unsigned.zip`，4,273,586 字节，SHA-256 `4BEF5CC6D97DB155A53848F5DC10CCE41D1A2434F7F145BF0D6D7CD3ABF12C6F`。对实际 PE/前端嵌入资源、两件 x64 二进制、原生菜单文字、档内六文件以及压缩内容复核；初次绝对路径构建未嵌入前端，拦截未打包，改项目相对路径复建后通过。七个既往包和旧 EXE 未改；没有打开实际窗口、安装、上传、签名或发布。
- 中文先上手指南与原生输入小样单列；严格核对压缩包 `edition.json` 与原始 LF Markdown，真实 P34→P33 内存 EPUB 6,490 字节、两章和原尾注，从模型到保存的链路不走网页传路径。仅固定该案例稿件 Git LF；改动副本为 CRLF 会先拒绝。不以 CLI 等同 UI 交互通过。
- 原生试用包与继续演进的 headless 目录分别记证据。源码新增 `procedure-card` 操作卡片与 `suspense-silence` 悬疑留白，两种同稿真实 EPUB SHA `89B7E4BFF9670DBF0FD39D8E4E02464522017A9527096F08401F5E9D73B45BD3` / `5C879A06CCD7DA26EC0C83CB03612DA9E98D6239A2CA5B70BEF3CF4D1ACE0700`。真正保留三级标题、注释、旁栏、舞台提示和分场，实际列宽与段落节奏不同。12 项浏览器证据、独立 EPUBCheck 零错误与警告；新版严格 CLI 目录验证恰好 12 个可渲染 ID，但试用包不单宣称内置数量。大字号会有更长阅读纵深，实机 EPUB 与实体印刷未验收，不计 42 套出版完成。

## 第三十九至四十批：批量预检、离线分析、有声书与阅读器

- 独立批量交付新增选择性 `abf batch <本地工程或父目录> --content-gate [--dry-run] --json`。逐本准备同一份受限 TXT/MD 输入；试运行不写，阻断错误不输出成品，非阻断警告以代码报告，通过稿使用每次新目录并消费同一检查快照，不覆盖旧产物或自动发布。真实合成一好一坏批次输出 HarborBatch EPUB，SHA `618BFC34C596E7DE1E588690E1921E3721E7F3B8236FC8EB8C14F75871994639`；三项针对测试通过。Windows 本地固定卷限定，真实出版社直连未接。
- 离线 BI 新增显式 `【分卷】` 意图及对话说话人回跳。冲突分卷不产生半成品；对白统计区分无对白、无归属和有归属，不将普通提及当作发言或猜人物同一性。21 项 BI 测试通过，不改稿。
- `abf ssml --pacing-plan` 已生成真实本地 SSML：85% 语速、350ms 停顿，源指纹、指定段落、界限均验证，精确结果 SHA `CA1D756ED090BC822F6AC9BE1CE86AE725592174B7A83E7354F4A06BAE4924C8`；原语音导出默认不变，不合成或发送音频。离线翻译复用仅提供与确切原段、版本及语言配对的已审核候选，冲突或过期显式报告，不自动填入；是原生 API，尚未连 Studio/CLI。
- 本地网页阅读器可恢复批注，新版备份对已载入落点的正文逐章验证，旧版只声明坐标核对；切换版本须手动，旧注不移植；后续版本只说明已声明章节增删、改名和相对顺序，不推测正文、日期或线上最新。阅读器和包生成 32 项验证，无上传、持久保存或新增网络。全 Web 本批 41 通过。
- 16 种候选实际可导出。合辑与参考、传记与教材侧栏均以相同原稿跨版式核对：真实标题层级、场景、原侧栏、脚注与作者日期保留；窄屏回流、屏幕几何和官方 EPUBCheck 通过。不把候选数当出版验收。新增 Smithsonian 980px CC0 蕨类素材只限画面观察课，正文原锚保留；不声称字迹辨读、物种鉴定或印刷能力。字体实际登记 8/35；思源宋体台湾子集官方许可证与实际字节、64 字本地样张及 PDF 嵌入通过，不代表其他稿件字形完整或自动嵌入。
- 根级合并验证 Rust 507 / 0 失败 / 10 跳过，Studio 82、Web 41、原生 locked check、Studio 生产构建、Typst 单列 3、质量门两组 10 与数字 PDF 检测 2 均通过。另有下一批显示用比较凭证仍独立验证，旧 P38 试用包未替换。

## 第四十一至四十三批：重试回执、权利语义与按章纸纹

- 受控批量支持 `--only-project <确切项目标识>`；实测只重试修好的工程，先前成功的 EPUB 字节未变。新成功尝试单独封存精确输入、门禁计数与 EPUB 回执；原生只读核验要求确切项目根、运行号与留存摘要。被修改或未封存时拒绝，不执行回滚或发布，不是签名。
- 离线译文复用以 `translation … suggest` 按确切原段和语言配对从明示本地参考提出候选，不填译文或自动批准。`glossary` 提供作者字典优选词、别名、歧义和段内 UTF-8/UTF-16 锚点，不修改原稿。网页漫画新增按作者顺序的离线可打印纯文字版，原图文导出和可编辑 JSON 不变。
- 权利页只由原生明确的 `copyright-page` 区分，版权、图版出处、版本说明不混淆，真实旧无标签产物门禁保持。新对照预览凭证绑定源/设置/权利/角色/输出摘要，只可展示，不批准保存、模型或发布；实体设备、美术编辑证据未假造。
- 按章纸纹原生样书可选择细纤维、折痕和无纹理，精确 CC0 素材只用于章首，不作用于正文及打印样式。实际 SHA `4C7713719B3BED974C8721EBFFBBE380986B799C776742F34359E64E022F7275`，18 个桌面、手机、关样式/打印视图无横向溢出，EPUBCheck 零错误和警告。全关保持原导出字节；当前原生 API，另接 CLI，不宣称 Studio 已有此控件。
- 第 17 套可出原生 EPUB 的系统栏候选仅高亮作者明确开启的通知段。同源两份实际文件 SHA `CDF156A2384E64AB7D26E1AC85BFA1EED971762562B3B11B12F1CB95A57993A3` 与 `8DCF9A18D457496AAE53F7079A0E740F6457111C46B541066FFA29DD2FAEC053`，原文和馆藏图不变，官方 EPUBCheck 均通过；仍不计 42 套出版验收，已交付 P38 试用包未替换。

## 第四十四至四十五批：已集成能力与尚未验收范围

- `whole-book plan/build --chapter-papers` 已实际导出纤维、折痕、无纸纹三章，原图版和权利内容不变；样书 SHA `9c1afed15519965ae0fc66b5a4f14063fa7621dfd1ec51749c2277385dbdb1d8`，官方 EPUBCheck 通过；不支持的章首图/高级章法混用明确拒绝，不冒充 Desktop 已接入。
- 批量只读 `--inspect-run ... --receipt-blake3 ...` 真实旧合成件通过，篡改副本拒绝，未覆盖或重建。新增本地审批交接绑定、ISBN/版本只读核对和超过预览范围的替换留空，均有各自本地针对测试。Illustrated Serial 需要明确授权图版；确切同稿两书均通过 EPUBCheck；全局回归另列最终快照，不把并行编辑期间的中间编译当成最终验收。
- 本阶段仍是持续开发，不将机器检测、浏览器缩略图、本地模拟和出版验收混同；内测包未更换。

### P45 consolidated checkpoint

On the frozen source snapshot, the locked/offline Rust workspace passed **519 tests** (10 ignored); Studio passed **82** and the reader/comics suite passed **43**. Native Tauri compilation and the production Studio frontend build passed. Three separately enabled tests passed with pinned local Typst; the editorial gate passed 14 Node and 7 Python checks. This is not desktop interaction, physical print or final publication acceptance.

The exact Illustrated Serial / Illustration Lead matched-source EPUB pair passed offline EPUBCheck 5.4.0 with no fatal errors, errors or warnings. The working catalog now has 18 exportable candidates. The exact browser comparison, external-reader compatibility and print verification are distinct requirements, not implied by conformance.

### P45 independent visual comparison

The same-source Illustrated Serial (`F67010A0E1AAEF4BE2EADAF679160DF29970053C459E2E9BEA4B936112EFC2CA`) and Illustration Lead (`8DCF9A18D457496AAE53F7079A0E740F6457111C46B541066FFA29DD2FAEC053`) preserve the exact authored narrative, Getty/Met bytes, both system messages, notes, metadata, captions and credits. Eight headless Chromium conditions (320/778 px × CSS on/off × two files) showed no horizontal overflow. CSS off both are equal and image fallback decodes at 240×277. On desktop the Serial uses a 672×777 illustration with 432 px prose vs. Lead's 400×462 with 576 px prose, thinner dialogue rhythm and a left-aligned chapter title. This is an actual proportion/reading-hierarchy change, not color only. Both captions are below the illustration. EPUB re-pagination across the large portrait, caption and note links is still unverified in external reader engines; no physical or publication sign-off.

### P46 functional and page-risk checkpoint

- The offline whole-book CLI now combines declared chapter opener, anchored body plate and per-chapter approved textures. The exact three-chapter proof `mountain-gate-combined.epub` hashes to `98291317714C774580E8E46D257FB17E94703ECAB9E86EB554F550972A4B9B82`. Original manuscript/figures/captions/rights remain. Chromium 12 cases showed no horizontal overflow; EPUBCheck 5.4.0 returned zero issues. Stale combinations are refused. No Studio or release change.
- `abf publisher ... handoff` reads exact local package bytes and prints a retained digest; subsequent local action takes that exact edition and package. Scoped process and legacy executable suites both pass. This is not authorization for shared or external publication.
- Replacement safety is now consistent between desktop-native and browser fallback; Studio communicates the hold. Focused UI/logic suite 8 and typecheck pass.
- Independent Chromium pagination is a compatibility risk discovery tool, not external e-reader approval. Verify the exact 778×610 oversized portrait/caption and 200% text behavior before any release claims.

### P46 independent packages

- `editorial-spread.epub` (`53CB308083EB5B41B0D78FF709CD1DC256275C1910E568F90DCB1C51F9CF3E37`) and same-source `illustration-lead.epub` (`8DCF9A18D457496AAE53F7079A0E740F6457111C46B541066FFA29DD2FAEC053`) both independently passed pinned offline EPUBCheck 5.4.0 with zero notices. The 19th CLI candidate has a wide-screen reflowable two-column screen treatment with narrow, plain fallback, not a print spread. Browser verification of this exact pair separately pending.
- Actual `reviewed.tmx` (`BC22372CF5E74E2753ABD7587205AEDCAC1A631A0497CA05CB88E84AA1F8F9E9`) returned exact reviewed en-GB/fr-FR strings with CR/LF, literal markup-like text, source fingerprint and no external entities. An independent standard XML parser confirmed it. Ten scoped Rust and four CLI tests pass; stale or draft input fails without creating a file. No CAT import or online translation tested.

### P46 independent browser geometry

Twelve browser runs on the exact EPUB pair at 320/778 CSS px (including 200% text and author CSS disabled) showed no horizontal overflow. Editorial Columns used two measured prose axes on wide desktop (x14 and x400; 36.8 px gap), while heading, illustration, caption and notes span the columns. At 320 px and when CSS is disabled it follows ordinary single-flow source order. Both exact books preserve the manuscript, captions, navigation, notes and artwork. The 647 px desktop picture merits real reader repagination verification; no such acceptance is implied.

### P46 frozen consolidated verification

Locked/offline root verification exited 0: Rust **522 passed, 0 failed, 10 ignored**; Studio **83 passed**, native Tauri compiled, production Vite built; Web Reader/comics **43 passed**. Three separately enabled actual Typst tests, fourteen Node gate tests and seven Python tests passed. The illustration registry passed, and eight of the planned thirty-five fonts are staged and exact-byte-verified. Git diff check found no whitespace failures; tracked Windows working-copy line-ending notices and one unused-test-import warning remain. This does not assert live Studio desktop, physical readers, commercial printing or P47.

### P47 concrete workbench, facing proof and spoken-text checkpoint

- Checksummed `middle.pdf` (`F6ED0293174B92054924E58D860AD0EB87A9A80822F344A351E0A8AF8891C089`) displays authored source interior pages 2 and 3 in corresponding positions using vector PDF page Forms. The matched opening and closing include a blank leaf as marked. The example's 3 mm bands provide reference guides, not expanded artwork; no PDF tags/links, proof printer, color or commercial production sign-off. The existing explicit interior projection duplicates its first same-name Markdown heading; reproducing it faithfully in the spread does not fix upstream typesetting. This is queued separately.
- Exact local WebVTT fixture (`D2738418F9858E8F051140ED893A724372D05D7659126C91F7F6AEF86132EFF8`) was demuxed independently into the expected two packets at 10/80 ms, durations 60/100 ms. Source text/selected track/recorded timing are unchanged; this is timed manuscript text, not speech recognition.
- Existing local command `publisher next --actor` is read-only and projects permitted actions from the same transition table as actual approval. Current version, reason flags and package binding must still be respected.
- The P47 `illustrated-serial` and `editorial-spread` exact EPUBs changed only CSS from the respective P45/P46 editions. Independent EPUBCheck returned 0 fatal/errors/warnings/info for both. Browser viewport runs preserve CSS-off content and the wide, tall screen plate treatment, while a short true desktop viewport uses a 342px portrait. The paginated model and external EPUB device acceptance are separate checks.

### P47 pagination continuation gate

Independent exact three-artifact Chromium pagination evidence at genuine inner viewport height 610 px, widths 320/778 and both default/200% text: all 12 cases fit the portrait and start the caption on the figure's same page; all note forward/back pairs resolve and return to the source page. The longest captions may continue at 200%. Editorial Columns has a confirmed actual scrollable blank fourth page in the 778×610, 200% simulation, after three populated pages (scroll width 3184, viewport 778, stride 802). There is no blank interior page in any probe. Exact proof is still held for release. This is a stock-browser nested column model, not an external reader certification.

### P47 frozen consolidated verification

Root after all Rust and P47 Studio writes were frozen: Rust 526 passed (0 failed, 10 ignored); Studio 84 passed and production Vite built; native Tauri compiled; 43 Web Reader/comics tests, 3 separately enabled Typst tests, 14 Node gate tests and 7 Python checks passed; exit 0. Updated semantic-diff filter work is not part of this snapshot because it started after the P47 frontend build. Real reader and press approval remain open.

### P48 proof and usability checkpoint

- The strict actual CLI now builds 20 candidate styles. The exact Note Reference and Compact Reference pair plus the corrected Editorial Columns EPUB passed independent EPUBCheck 5.4.0 with zero issues. The paired Note Reference sample deliberately retains the four authored note relationships, not a generated index, and browser interrogation is separate.
- The exact corrected Editorial Columns EPUB removes a reachable blank fourth page in a 778×610 browser model at 200% without moving any of the three occupied bands. Only CSS changed; image/caption start together and note links remain. External readers and physical print remain unaccepted.
- Explicit Typst interior/facing projections suppress only redundant synthetic headings. Actual solo pages show the correct authored headings once while both note links still jump to page five; vector facing proofs and legacy default path retain intended behavior.
- A 4,014-byte real sealed synthetic EPUB was restored byte-for-byte to a fresh Windows target (exact SHA256 `0FC88785BA7073E773D14EB81A3DA005F9030B099CDEA2B5EC2702BF1E5AB282`). The same-path/changed-input/no-clobber guards included a competing destination after the staging file was created.
- Actual EPUB package accessibility audit was checked independently against ZIP/XML. Studio semantic comparison filtering and packaged offline trial exact-text search were exercised locally; no publishing or source manuscript change.

### P48 verified integrated snapshot

Frozen root verification exited 0: Rust 533 passed, 0 failed, 10 ignored; Studio 84 passed; offline Reader/comics 45 passed. Native Tauri compiled, production Vite built, 3 separate pinned Typst runtime tests, 14 Node quality-gate and 7 Python checks passed. Eight of the planned thirty-five fonts remain verified staged. The exact Note Reference paired book on 778px uses two measured ~272px authored note lanes, versus one 576px in Compact Reference; each narrow/CSS-off view keeps original sequential reading and four paired backlinks, no horizontal overflow across eight cases. This is not a functioning EPUB reader or print inspection.

### P49 verified samples and workflow checkpoint

- The exact Journey Chapters pair (`D34C7DDE48CC43C7FB99730B96D3615B8DF2517FD8AF4BA66861F31F762B8417` and `A1F4FEE57849BEF8A226864469E90AE10927901834993503899A113217A943F1`) passed pinned EPUBCheck and eight independent 320/778 CSS on/off browser runs, 0 horizontal overflow. Browser measurement shows separate authored cue, four-line verse rail and three consecutive dialogue blocks. Mobile rail indentation creates two extra wraps in the fixture; not a claim of readability sign-off. No title, manuscript or linking content changed.
- Archival interior proof embeds exact verified original Min Zhen JPEG within the placed 60.996×95.000 mm rectangle at measured 909.05 DPI. Existing body, headers, folios and note link remain; the sole additional page is the visible CMA/CC0 credit. Synthetic process scope is one explicit existing authorized plate, not a generic commercial print system or physical certification.
- Selected-series build has two actual checked EPUBs proving shared imprint/template inheritance and a distinct book-level override. No workspace originals or unrelated series were accessed for content or rewritten; Windows local only.
- Trial-tail biography was independently parsed from an actual sample archive. It did not repeat into OPF text, disclose source path, bring back excluded ISBN or hidden chapters, or affect the full edition. Explicit file and checksum bind the biography.
- Studio Import Review samples selected extracted text and blocks blank or duplicate identity; no draft mutation until confirmation. Standalone reader returns from current-chapter TOC to the current paragraph in an independent paged fixture, no extra read or publication.

### P49 frozen integrated verification

Root command exited 0 after locked/offline Cargo workspace (536 passed, 0 failed, 10 ignored), native Tauri check, Studio (87 passed) and Vite build, offline Web Reader/comics (45 passed), assets/font/runner/diff checks, 3 explicitly enabled Typst runtime tests, 14 Node editorial-gate checks and 7 Python checks. P49 sample archives, proof-only print geometry, and exact ebook browser comparison are independent of simulated or actual external reader acceptance. No source manuscripts or publication output were distributed.

### P50 paired layout, vector facing and standalone reader fixes

- Vignette Sections uses the existing literal H2-adjacent paragraphs as standfirsts and never generates prose. Exact paired EPUB browser proof at 778 shows 595px/17.6px lead vs 416px/16px body; three real H2s and two original note/backlinks. Eight CSS-on/off 320/778 views have no horizontal overflow, CSS-off is identical. Long standfirsts can still occupy more vertical room on mobile. Earlier external-device/print limitations are unchanged.
- Exact archival facing PDF (`824A6F44C35674C9A649D6651DA969819AA9FADAF6A43EEC7B06E9535AE7F5B0`) uses actual leaves 2/3 on 302×216mm; the actual 60.996×95mm source JPEG is byte-identical. A separate leaves 4/5 proof retains the note and visible CMA/CC0 credit. Standalone retains links; the facing proof doesn't promise link/tag retention, color or press approval.
- The packaged offline reader fixture reproduces slow A/fast B file completion and now guards stale success, failure, detached panel activation and input reset. It doesn't push revisions, read/upload other files or auto-switch the edition. Other P50 lanes and integrated verification are recorded after freeze checks.

### P50 integrated snapshot and exact safeguards

Root locked offline regression returned exit 0 with 539 Rust pass /0 failed/10 ignored, Studio 89, Web Reader/comics 45, Tauri check, Vite build, 3 verified Typst runtime checks, 14 Node/7 Python gate checks. Independent exact Vignette pair EPUBCheck returned 0 problems on both. P50 proof suggestions use exact UTF-8/active AST anchors; real rejected single/partial/racing edits do not approve or replace draft, while the exact repeated occurrence can be applied. Structural package audit verified against a real EPUB and negative fixtures. Parent/child registration/diff exercised through actual second export; sources/archive unchanged.

### P51 measured cover proof and offline workflows

- Evidence Plates is the 23rd actual candidate, with exact paired 0-problem EPUBCheck. Eight browser comparisons show a real 376px picture and 251px caption next to each other at 778; narrow and CSS-off are linear. Exact protected image, rights, notes and narrative remain. Real-size short viewport with 200% text (Chromium synthetic paged layout, not external reader) produces a near-blank second page (only 46 px occupied of 610, 561 px below); stacked-only diagnostic did not fix it. Keep release hold pending production correction and physical evidence.
- The PDF cover proof is exact `EB9D199616AB69931A6DA026ECE93007FF0BA4695BACBD4FC17D0506A7238222`, 314.5×216.0 mm physical vector sheet; pinned staged font matched all six literal page/spine lines, and an existing fixture EAN-13 software scanline decodes 95 modules with 0.330 mm nominal module and measured 3.643/2.338 mm quiet bands. No issued ISBN, printer, physical barcode-scanner or color claim. Missing glyph, clipped title, invalid ISBN checksum and existing output fail closed.
- Exact Studio entity source roundtrip, same-edition private note source jump, Python→actual CLI dry-run CI and native read-only TMX inspection were tested through local fixtures. No original manuscripts, online storage or release effects.

### P51 verified integrated snapshot

Root acquired frozen source and ran locked/offline checks to exit 0: Rust 539 passed (0 failed, 10 ignored), Studio 90 passed, Web reader 45 passed, native Tauri compiled, Vite production built, 3 separate Typst runtime tests, 14 Node gate tests and 7 Python gate tests. CI discovery included the actual local native executable: 4 passed and 1 old link-creation permission case skipped. The cover proof adds a separately tested Python command, not a GUI or deployed service. The Evidence Plates short-large-text hold remains until a new frozen artifact demonstrates the model fix, with real external reader approval still independent.

### P52 native layout, verified font forms and workbench checkpoint

- Four exact corrected/control EPUB checks passed official offline EPUBCheck. At 778/320 on/off CSS (8 checks), actual Diary preserves 3 author datelines and 2 exact linked note pairs, no horizontal overflow; on 778 the H2 uses a right 158px measure compared with a left 560px measure in the same-source control. Long dateline content remains a fixture-matrix gap.
- The exact revised Evidence candidate physically models 4 occupied pages at 778×610 and 200% instead of 5; the earlier 46px near-blank page is removed, artwork and caption still start on same page. A deliberately nested 850px CSS viewport fragmented into 610px remains 5 pages with near-blank page and +21px overshoot; it is an explicit compatibility hold, not covered by the successful true viewport condition. Taller desktop layout and mobile retain previous proportions and exact links/role/text.
- 10/35 staged verified resource entries, not 10 complete all-script font families. The Added Source Serif 4 exact released Windows TrueType Roman/Italic VF pair plus exact original Ma Shan Zheng single Regular have full upstream OFL. Actual pinned no-fallback 3-page Typst specimen `712A1DD47C60D9C485D795F0B4409DC36BFE9310DD8160AB326AF3DAF3402057` verifies intended scripts and rejected missing glyphs; no supported full coverage or release install implied.
- Targeted and full 94 Studio tests and tsc passed after exact Preflight stale-guard and explicit chapter-note preview. The stricter true-viewport QA and actual packaged table/a11y tests are representative local evidence. No actual desktop interaction or accessibility certification declared.

### P52 frozen integrated verification

Complete root frozen snapshot exited 0: 540 Rust passed, 0 failed, 10 ignored; Studio 94 and Web Reader/comics 45 passed, native Tauri check and Vite production succeeded. Actual local Windows native-CI 4 passed/1 link-creation authorization skip; 3 separately pinned Typst runtime checks, editorial gate Node 14 and Python 9 passed. Ten local font registry entries verified. All four exact EPUBCheck packages independently returned 0 fatal/errors/warnings/info. No real device/physical press evidence was added by this run.

### P53 case briefs and reversible workflow checks

- Case Brief exact paired EPUBs passed EPUBCheck and 8 measured 320/778 on/off browser views. Only the two explicit, adjacent authored exercise/critique pairs show measured parallel columns on supported desktop; mobile and no-CSS retain exact linear structure. The standalone exercise and ordinary aside remain unpaired. All source codepoints, two note pairs and navigation are preserved. This does not prove private-answer enforcement, long-form pagination, device, or print sign-off.
- 12/35 verified font entries: exact official immutable Newsreader TrueType Roman/Italic VF and standard Cinzel upright TrueType VF, complete upstream OFL and all intended file forms. Three isolated pinned Typst specimens in one PDF SHA `CA178428DB20F83C3BEC0B4AE0A45ABC89AF5C239473FBAC643060E4E9576F78` embed the expected fonts, no silent fallback, no default or release change. Not a claim of comprehensive glyph or script coverage.
- Two actual review packages (one EPUB source and one annotated Markdown source) verify exact hash and byte size against local publisher handoff. Native Windows fixed-local ordinary destinations only; real junction, existing output, same input and overcap are refused. The receipt is an identity-of-bytes check, not approval/authorship.
- Multi-selection outline preview is cancellable, then exact once-only with existing undo; known revision can be opened explicitly without note mixing. Strict TMX candidate preparation uses original trusted handoff and existing preview, no automatic apply.

### P53 integrated checkpoint
Verified after the six lanes froze: Rust workspace 542 passed, 0 failed, 10 ignored; Studio 94 passed and production build passed; local Reader 46 passed; locked Tauri check passed. Pinned Typst exercised 3 runtime PDF checks; editorial gates 14 Node and 9 Python passed; local CI fixture 4 passed, 1 skipped. Root independently verified both same-source Case Brief/Workbook packages with EPUBCheck 5.4.0. Inventory: 25 offline EPUB candidates; 12 exact font roles staged and verified. These are not publication approvals: true reader/physical print and the remaining distinct layouts and PRD requirements are open.

### P54 integrated checkpoint
Frozen root checks: Rust 544 passed, 0 failed, 10 ignored; Studio 96 passed with production build; Reader 47 passed; locked Tauri check, 3 Typst runtime checks, 14 Node and 9 Python editorial checks, local CI 4 passed with 1 skipped. EPUBCheck 5.4.0 reported no findings on both exact same-source Article Abstract and Scholarly Reader files. Independent 8-view Chromium check showed zero width clipping and exact note backlinks; the mobile abstract adds around 69 px and requires actual reader pagination review. Exact staged OFL fonts now 14 of 35 (added LXGW Marker Gothic and Long Cang verified with embedded-face PDF specimens). These are local proofs, not publication or physical acceptance.

### P55 integrated checkpoint
Frozen root checks: Rust 547 passed, 0 failed, 10 ignored; Studio 97 and Reader 47 passed, as did locked Tauri, Studio production build, three installed Typst runtime checks, 14 Node and 9 Python editorial checks, and local CI 4 passed with 1 skipped. Exact Manuscript Frame and Journey pair both passed EPUBCheck 5.4.0 with no findings and 8 independent browser views. Long cues, large text, actual paginated devices and print remain open. Six-lane work used 6.2 Sol default; exact font roles now 16/35, with Libre Baskerville Roman/Italic and Fira Code native embedded-face samples. No release or cleanup.

### P56 integrated checkpoint
Root locked/offline: Rust 550 passed, 0 failed, 10 ignored; Studio 98 and Reader 47 passed; locked Tauri, Vite and three real Typst checks passed, plus 14 Node and 9 Python editorial checks. Both exact same-source Specimen Catalog and Evidence Plates EPUBs passed EPUBCheck 5.4.0 and independent 8-view Chromium review. New 16-character typed cue fits 320 px at 200% text in exact native EPUB. Real readers, physical print and 40+ publication-grade styles remain open. Cleveland Museum of Art CC0 Moon Plum 1978.49 was verified and used in a standalone A5 half-title proof, not production. Studio exact last replacement undo, read-only version trace, semantic note backlink checks, and preserving author note disclosure within the current chapter passed targeted and integrated tests.

### P57 integrated checkpoint
Root rerun after correction of the stale inventory assertion: 552 Rust passed / 0 failed / 10 ignored; Studio 99, Reader 47, Tauri locked check, Vite build, font registry, and git diff --check passed. Exact same-source Notebook Fragments and Vignette Sections passed EPUBCheck and independent Chromium 8/8 with original two note links; 29 export candidates, not publication accepted. Exact Cleveland CC0 Moon Plum staged with provenance but EPUB half-title has no picture slot. Studio locates import issues without modifying the draft; native series origin view and explicit-hidden-image EPUB audit passed. Deliberate 1050-CSS / 610-fragment, 2x Specimen mismatch holds with 183px excess caption extent, separate from matched simulated results. Actual reader and physical printing remain unverified.

### P58 integrated checkpoint
Root offline rerun verified Rust 556 passed / 0 failed / 11 ignored, Studio 100 and Reader 47 passed, locked Tauri, Vite production build, font registry, and diff check passed. Clue Dossier is the 30th export candidate; same-source Notebook control and Dossier passed EPUBCheck and 8 independent browser views with exact two footnote round trips. Moon Plum (CMA 1978.49) is an opt-in native exporter prototype: exact 240x227 display at 320/778 with or without CSS in browser, live title, alt, caption, full credit, no defaults; no CLI/Studio and test cover is a white placeholder. Project Bookfile preflight is read-only with in-memory simulated repairs and no renderer. Studio suppresses stale accessibility downloads; exact body language conflict diagnostics don't infer content. Specimen default retains held CSS viewport/shorter fragment mismatch. Explicit linear with compact 340px art passed the tested mismatched Chromium simulation but is not a delivered option or real-reader clearance.

### P59 integrated checkpoint
- Native integration 559 passed / 0 failed / 11 ignored; locked Tauri check, Studio 102 tests and Vite build; reader 47 tests; font registry and diff check passed. Transcript: `target/abf-root-check-tmp/integration-p59-20261220150539682.txt`.
- #31 Monograph Handbook: matched `97AF951B…F07B42` handbook / `BB17DD71…5CB55F` procedure-control EPUBs, both EPUBCheck 5.4.0 clean, 8 independent 320/778 CSS on/off views; exact author order, distinct H3/checkpoint grouping, and both footnote pairs retained.
- Whole-book plan/build opt-in Moon Plum CLI `c4c05a98…9454b4` matched no-option `01fe2e3b…6e207` (real identical cover); 8 browser views no horizontal overflow, original art, live heading and provenance present; gate passed on malformed or colliding selections without writing over anything.
- Studio U+FFFD review only and bounded offline mixed ellipsis advisory (no speculative auto-edit); batch content-gate can bind an exact previously reviewed input, refuses stale evidence or matching blocked channels. 9 exact targeted CLI fixtures passed.
- Readily reproducible local EPUB/browser proof only. 31 offline layouts, not 40+ publication-certified; real reading engines, devices, print, and formal release remain unverified.

### P60 integrated checkpoint (layout 32 conformance held)
- Frozen native integration: 562 passed / 0 failed / 12 ignored; locked Tauri check, Studio 102 and Vite build; reader 47; font registry and diff check. Transcript: `target/abf-root-check-tmp/integration-p60-20261220151124539.txt`.
- Scoped proofreading A/R requires keyboard focus on the active comparison and ignores IME/repeat/outside; exact UTF-8 source projection is API-only and reports unmappable rather than guessing. Reviewed batch dry-run is opt-in, has distinct match/mismatch/review_blockers/unavailable statuses and writes no render/receipt; targeted Windows CLI 8 tests passed.
- Moon Plum opt-in in-memory planner binds the image fingerprint and role to reviewed plan; stale/tampered input refused, explicit None same bytes as previous behavior. Actual `356d4ec7…151446` EPUB format check clean. Native Studio selector integration not yet done.
- #32 alternating plates initial `FE89D825…25AFB` browser geometry/authored anchors verified, but EPUBCheck CSS-008 on Selector Level 4. Do not count as accepted until new exact artifact passes EPUBCheck and independent browser/fragment checks; repair scoped to selector. 31 independently checked layouts remain accepted for the offline scope only.
- P59 disabled-style/2x stress verified in tested Chromium geometries only. Real devices and physical print remain unverified, and no same-input wrap/interior pair with independently substantiated trim, bleed, and font proof found yet.

### P61 integrated checkpoint (P60 layout hold resolved)
- Root frozen integration: Rust 564 passed / 0 failed / 12 ignored; Studio 102/Vite, reader 47, locked Tauri check, font registry and diff check green. Transcript: `target/abf-root-check-tmp/integration-p61-20261220152024715.txt`.
- #32 alternating plate now passes EPUBCheck 5.4.0 and 12/12 independent Chromium rows after the Selectors 4 repair. Revised exact EPUB SHA256 `1F40CD460F3F7C7B649A1B2F71EB642FCEEC532B867C690C9200EC2615FCC521`. Old unsupported candidate remains held, never overwritten. Dual same-art native positions/author captions, stylesheet-off order, exact note pairs, and 2x reflow checked. Count 32 for offline sample validation only.
- Native whole-book CompactLinear option: default specimen bytes identical; only style.css differs in opt-in `c23092af52ff57bb64e2103b4f121464d6cea8e47f3bd9087ad2f83416c3e9ad`. EPUBCheck clean and 8 independent browser conditions; caption end in the CSS 1050 / fragment 610 stress at 2x changes from y793 to y542, two exact note pairs intact. Not a device claim and not another profile for inventory.
- Studio native fixed Moon Plum input opt-in: 4 core, 14 standard native plus explicit exact-asset native test all passed. Default off, no arbitrary path, wrong or stale selection rejected; no live GUI/release claim.
- Exact source-proofread TXT CLI verified on unchanged CRLF CJK bytes [35,44), no path/text output or source mutation. Plain MarkDown/other formats remain unsupported for original byte coordinates. Reviewed-batch Windows CLI instructions verified; 4 combined process tests passed.
- Independent print verifier: 11 Python tests; existing separately made PDFs do not pass explicit TrimBox/BleedBox gate and are not treated as a shared-input proof. Device, physical press and 40+ publication signoff remain open.

### P62 integrated checkpoint

- Offline integration: 566 Rust passed, 13 ignored; 103 Studio and 47 Reader passed, zero failures. Locked Tauri check, Studio production build, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p62-20261220153017269.txt.
- Candidate 33, Still Between (场景图帧): exact same-input EPUBs pass EPUBCheck 5.4.0. 12 independent Chromium probes verified authored scene markers, registered artwork, source captions and footnotes. Evidence: target/abf-p62-stills-independent-proof.json. This is a sample, not a production approval.
- Bookfile preflight now has a bounded actionable list without manuscript or filesystem disclosure. Opt-in TXT proofing now reports verified CRLF/Unicode line and column locations. Studio added accessible navigation between proofing levels.
- An actual four-page digital trim proof has 154×216 mm media and an explicit 148×210 mm trim with a 3 mm inset. It has no explicit BleedBox; never use it as a press or bleed receipt. Separate paired-print verification is stricter and has 14 passing Python tests. No physical print or native readers were verified.


### P63 integrated checkpoint

- Offline integration: 569 Rust passed, 13 ignored; 104 Studio and 47 Reader passed, zero failures. Locked Tauri check, Studio production build, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p63-20261220154626984.txt.
- Candidate 34, Portrait Essay (肖像散章): only two explicitly authored self-voice dialogue blocks are framed. Actual same-input EPUBs pass EPUBCheck 5.4.0. All 12 independent browser views passed (target/abf-p63-portrait-independent-proof/evidence.json), preserving ordinary dialogue, two actual subsection headings, reading order, both footnote round-trips and narrow fallback. Physical readers and print remain unverified.
- Six existing category starters now have a documented Windows init/preflight workflow and real CLI smoke coverage. Optional Markdown proofreading uses a strict ATX prose subset and rejects ambiguous markup before output; default behavior and author files are unchanged. Studio W acts only on the exact focused allowlist action.
- Digital trim proof is now an explicit opt-in output on the actual PDF CLI. Exact native four-page artifact verifies 3 mm inset, 148x210 mm explicit TrimBox, unchanged text/embedded fonts and original note destination/translated rectangle. BleedBox absent; digital proof only. Independent digital trim checker has 15 passing Python QA tests, and is separate from paired print verification.


### P64 integrated checkpoint

- Offline integration: 573 Rust passed, 13 ignored; 106 Studio and 47 Reader passed, zero failures. Locked Tauri check, Studio build, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p64-20261220160029259.txt.
- Candidate 35, Inline Story (随文图记): exact same-input EPUBs passed EPUBCheck 5.4.0. 12 independent browser views verified the first figure pairs with its immediate author paragraph only when room permits; second remains unpaired; narrow/short and enlarged text flow below, preserving actual images, captions and two note round-trips. Evidence: target/abf-p64-inline-independent-proof.json. Physical reader and print are unverified.
- Channel-pack verification now compares unique observed original EPUB title/language against declarations without exposing values or changing artifact approval. Studio Preflight conditionally documents the existing native Windows x64 menu; web remains read-only. The separate local EPUB accessibility-declarations observer has 17 Python QA cases passing; literal declarations are not certification.
- Opt-in digital PDF note returns: 26-page native control/variant preserve source text, source rectangles and forward note identity; all three new return links target their exact visible superscript (including cross-page repeat and same-number distinct chapter). Later note target reflows naturally after controls; default export unchanged. Exact audit: target/abf-p64-digital-note-returns/audit.json. No PDF/UA or print certification.


### P65 integrated checkpoint

- Offline integration (test-fixture boundary corrected, no production artifact change): 575 Rust passed, 13 ignored; 107 Studio and 47 Reader passed, zero failures. Locked Tauri check, Studio build, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p65r-20261220161341543.txt.
- Candidate 36, Crest Saga (长卷史诗): two exact same-input EPUBs passed EPUBCheck 5.4.0 and 14 independent browser rows. Four original short Han lines are measured top-to-bottom within columns and right-to-left across them at 100%/200% in tall mode; short and mixed stanzas, prose, CSS-off path, and two paired native notes remain in original order. Evidence: target/abf-p65-crest-independent-proof/evidence.json. Native readers and print unverified.
- Channel delivery refuses a mimetype-only EPUB before creating output; it validates the exact bounded selected bytes through existing normalization, not a reopened source. Metadata comparison is still report-only. Studio now asks before global draft repair instead of presenting a misleading per-diagnostic action; cancellation/stale selection writes nothing and source files are untouched.
- Offline PDF raster check verified two existing native samples at 909.05 effective DPI, accepting a requested 300 and holding a requested 1000; no print claim. Separate exact EPUB credit checker tested matching twice-used image bytes and both source/license links within one record; 22 Python QA checks passed; no external legal certification.


### P66 integrated checkpoint

- Offline integration: 577 Rust passed, 13 ignored; 108 Studio and 47 Reader passed, zero failures. Locked Tauri check, Vite production build, fonts and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p66-20261220162013304.txt.
- Candidate 37, Wide Picture Page (宽幅图页): exact Getty 84.XM.695.22 landscape chapter opener only, not ordinary portrait insertion. Matched EPUBs passed EPUBCheck 5.4.0 and 16 independent Chromium rows. At 778x1050 the 749px image overhangs 480px caption/body by about 135px per side, retaining aspect ratio; CSS-off views equal, 2x and narrow flow preserve captions and notes. Evidence: target/abf-p66-wide-picture-independent-proof.json. Wide screen proof, not physical bleed, reader pagination or press approval.
- EPUB import now uses real supported explicit breaks rather than XML formatting newline to recognize authored line breaks; Unicode spaces and referenced notes remain. Local HTML review adds accessible summary/annotation/return structure and exact original UTF-8 marks only when reliable. Studio scopes derived history to its actual export snapshot, including delayed and previous-import results.
- Separate local PDF review helper adds true highlight/plain-text comments to a specifically supported untagged copy, never rewrites the source, and intentionally rejects ordinary tagged production outputs. Standalone pinned-Typst Chinese fixture and 3 tests verified links/text/layout and refusal. Representative actual browser contrast plus a synthetic low-contrast link measured; unknown art kept for manual review. No accessibility certification.


### P67 integrated checkpoint

- Offline integration: 578 Rust passed, 13 ignored; 109 Studio and 47 Reader passed, zero failures. Locked Tauri check, Vite, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p67-20261220163433917.txt.
- Candidate 38, Caption Companion (并行题注): exact same-input EPUBCheck 5.4.0 and 12 independent Chromium views (target/abf-p67-caption-independent-proof.json). Author caption and original verified credit share two columns below the figure when room permits; omission keeps one credit only, wide at 200% wraps naturally. Exact images and two note round-trips. Separate 320x610 200% fragment audit observed final two provenance lines alone on following fragment; item remains a candidate, not publication signoff (target/abf-p68-caption-fragment-audit.json). No native-reader or press endorsement.
- Native Studio single rename now binds exact original chapter identity and explicit action, never blur; stale/reorder does not rename the wrong chapter. The local offline feedback reader verifies actual source/levels/HTML/ordinal and refuses stale or changed material without writes, automatic approval or application. Explicit grouped EPUB endnotes survive genuine native export/import; per-chapter normalized numbering remains distinct.
- A fresh opt-in untagged PDF review source is generated from the manuscript with pinned Typst, never by stripping production PDF tags. Same-source actual four-page standard output retained tags and exact body/positions/links/outline; local helper added a real CJK highlight on the fresh review copy only. Evidence: target/abf-p67-native-pdf-review-source/audit.json. Actual Chromium keyboard jumps in EPUB under forced-color emulation and in HTML review were independently witnessed; neither implies AT, reader or compliance certification.


### P68 integrated checkpoint

- Offline integration: 581 Rust passed, 13 ignored; 110 Studio and 47 Reader passed, zero failures. Locked Tauri check, Vite, font registry and Git whitespace check passed. Receipt: target/abf-root-check-tmp/integration-p68-20261220165332503.txt.
- Candidate 39, Margin Annotation (边注读本): real exact EPUBs passed EPUBCheck 5.4.0 and 14 independent browser rows (target/abf-p68-margin-independent-proof.json). Two author-declared critical annotations align to their own previous paragraph in the tall view; other blocks do not float into them. 200% reflows linearly and intact original text/notes remain. No real-reader or press claim.
- Exact archived release inventory can be recovered to a fresh explicit local NTFS directory. Two actual exported EPUB revisions proved recovery leaves the successor, manuscript and archive intact. Wrong digest, altered archive, an existing destination and a competing reservation fail closed in the supported trusted/quiescent scope. Studio chapter split now requires author preview/selection and blocks known note severing. Actual EPUB blockquotes round-trip to Quote without treating ordinary XML/CSS as author intent.
- Facing interior/cover dimension pairing uses actual Typst full interior page count plus explicitly supplied paper caliper and exact authored trim/spine manifest. Real 10/11 page inputs verify 1250/1500 µm authored spine at specified 250 µm caliper and 0 tolerance; mismatch leaves no final output. It neither renders cover art nor certifies press or binding. Proof: target/abf-p68-paired-cover-facing-pinned/proof.json. Separate in-memory simulation found a possible fix for candidate 38's large-type short-page credit continuation; no product or EPUB change made.


### P69 integrated checkpoint

- Offline integration: 583 Rust passed, 13 ignored; 112 Studio and 47 Reader passed, zero failures. Separate locked Tauri check, Vite, font checks and Git whitespace passed. Receipt: target/abf-root-check-tmp/integration-p69-20261220171058872.txt.
- Candidate 40, Travel Itinerary (行记途程): one native official TOC with unchanged ordered chapter links; previous/next appear only between immediately adjacent authored route signatures and never jump across unsigned chapter. Both exact EPUBs passed EPUBCheck 5.4.0 and 48 independent isolated Chromium keyboard/viewport cases for official TOC, exact local adjacent anchors and two real note pairs (target/abf-p69-travel-independent-proof.json). Forty candidates, not forty publication-approved styles.
- Studio export history now previews exact archived versus current record and explicitly confirms recovery to a new bound local sibling directory. Short-lived exact selection grant, no legacy copy on stale/tamper, native core exercised with two real local EPUB versions; actual desktop GUI untested. Studio merge also refuses definite duplicate or newly captured cross-chapter note references. Existing safe merges remain direct/undoable.
- Opt-in paired offline review ZIP contains four roles: exact native facing PDF, actual solid-panel cover SVG, bounded proof receipt and one static local launch page. Both artifacts independently byte-match separate exports with stable engine clock; missing raster, copy overflow and existing target held. This is not bleed, binding or press approval. EPUB import sidecar retains native single-image source-declared captions only where unambiguous, as explicitly unverified text; no rendered/licensing changes.


### P70 integrated checkpoint

- 586 Rust tests passed, 13 ignored; 114 Studio tests and 47 Reader tests passed. Locked offline Tauri check, Studio production build, font registry and Git diff verification also passed (target/abf-root-check-tmp/integration-p70-20261220171836504.txt).
- Offline sample 41, Gallery Leaves: one optional illustration index for exactly two explicitly captioned verified plates, each with a return link. The omitted figure remains unindexed; original TOC, artwork, credits and notes remain. Both exact EPUBs passed EPUBCheck 5.4.0; 12/12 independent Chromium keyboard and geometry checks passed.
- Studio Shelf checks only the selected saved member against its effective preset without changing the draft. Imported source captions remain explicitly unverified, not permission evidence. Cross-volume chapter merge now requires explicit reassignment first.
- The exact approved Met 53.101.50 original can appear in a contained, credited cover inset in the paired review package. This is a review proof, not a press certification.
- Still unverified: native e-reader behavior and physical print, and overall publication-grade acceptance across all 41 candidates. PRD delivery remains in progress.

### P71 integrated checkpoint

- 591 Rust tests passed, 13 ignored; 117 Studio and 47 Reader tests passed. Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p71-20261220173555744.txt).
- Studio Shelf creates a new local EPUB proof of one selected saved book only after explicit confirmation and fresh source check. Reopened real proof uses effective series/book metadata; no active draft or other member was modified and no publication occurs.
- Optional Markdown import treats level-one ATX headings as chapters, preserving deeper headings inside, with default behavior unchanged. Explicit chapter selections can be reassigned to one existing volume or left unassigned; the author applies once and may undo once.
- Caption Companion opt-in shortens two on-page source lines for the exact verified art, preserving the full source at the rear, text, notes, artwork and link destinations. Both exact EPUBs passed EPUBCheck. In eight independent Chromium check cases, the short credit stays with its plate at 320x610 and 200% text; the baseline split four plus two lines.
- Separate exact OFL Source Serif specimen is Chromium-only (four Latin strings; tested Han glyph absent); pinned Typst ignored the font embedding. No new certified template, real e-reader, physical print or full PRD acceptance.

### P72 integrated checkpoint

- 596 Rust tests passed, 13 ignored; 120 Studio and 48 Reader tests passed. Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p72-20261220174808937.txt).
- Batch failed-only local retry checks the prior report and matching root, re-prepares only approved failed IDs, and stops before output on changed approvals. The fixture verifies exact unchanged bytes and mtime for a previously successful book.
- Studio creates six starter categories in an explicitly loaded workspace after review, without overwriting, auto-registration or replacing the draft. Import Review stages chapter reorder until explicit confirmation; existing source issue locations and note text remain stable.
- Local publisher CLI two-project role and revision checks passed; no remote authentication. Real local Reader package and trial-delta lifecycle proved withheld content absent, wrong base refused, explicit apply, and notes still edition-bound.
- Opt-in typed dialogue PDF proof: both exact pinned Typst PDFs have the same 5 A5 pages, extracted text and note target; only editorial output adds three measured rules, with no overflowing text (target/abf-p72-native-editorial-dialogue-v2/audit.json). No single dialogue-block page-split or physical print claim.
- Exact Gallery EPUB passed six Chromium accessibility-tree checks for named navigation, image and note labels, order and focus. This is browser-side evidence, not screen-reader compliance or native e-reader signoff.

### P73 integrated checkpoint

- 600 Rust tests passed, 13 ignored; 122 Studio and 48 Reader tests passed. Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p73-20261220180010615.txt).
- Exact verified local sealed EPUB can be packaged for manual channel handoff after explicitly provided metadata matches the book's observed title/language. Native tests passed for later source edits, tampered EPUB, wrong receipt, wrong metadata and unsafe/existing destinations. No upload or publication.
- Studio can open a just-created starter as a draft after the author confirms; only the exact original generated Bookfile and two chapters are read, with dirty draft and changed starter guards. Local publisher receipt comparison checks declared snapshot consistency, not live trust, identity or authorization.
- Opt-in canonical import diagnostics follow the existing renderer's explicit numeric-note resolution without guessing corrections. Preflight now emits an exact located error for out-of-range heading levels without rewriting content.
- A real same-source A5 comparison located a legacy PDF hierarchy defect: both proof books duplicated their subsection headings and promoted them to top-level chapters; Rain preserved two of four note jumps. Evidence in target/abf-p73-hierarchy-parity/audit.json. This remains a separate repair and not a native reader/print signoff.

### P74 integrated checkpoint

- 603 Rust tests passed, 13 ignored; 124 Studio and 48 Reader tests passed. One optional Studio CLI-bridge test was skipped by default and passed independently against the prelinked native CLI. Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p74-20261220181208327.txt).
- Opt-in Markdown chapter hierarchy in one-up PDFs fixes the exact two-genre parity gap. The actual Rain and Paper A5 PDFs have two top-level body chapters with single subordinate headings. Rain now has all four clickable note jumps to three verified, correct destinations, including separate chapter-scoped copies of the same label. Source, prior EPUB and new legacy-default PDF bytes match the unaffected controls.
- Multiple sealed local EPUB handoffs can be checked together without writing a release. The two-project native path verified selected receipt bytes and metadata and reported blockers separately. No approval or online delivery was inferred.
- Studio Shelf verifies the selected saved EPUB proof separately from whether its current saved manuscript is the same, changed or unavailable. Opt-in Markdown review can locate exact verified numeric-note findings with no edits. Offline proofreading protects literal tilde and longer Markdown fences across mismatched closers.
- Existing 41 offline candidates are not claimed as 41 publication-qualified layouts; no native reader or print proof was performed.

### P75 integrated checkpoint

- 606 Rust tests passed, 13 ignored; 124 Studio and 48 Reader tests passed with one optional Studio CLI-bridge test skipped by default. Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p75-20261220182812443.txt).
- Explicitly select one book from a reviewed release plan, bind the local root and chosen channel, then recheck only that member and create a new local handoff. Tests cover a ready member among blocked ones, byte-exact EPUB, stale plan/channel, and untouched siblings. No remote publication.
- Compare two exact successful EPUB proofs for the same saved book in the current Studio session: chapter and block counts, file size, metadata field changes and artifact differences. No semantic diff or current source reread. Snapshot before/after now offers shared workspace/320/768 viewports without rerendering either copy.
- Offline L1-L2 protects matching inline literal spans. Pure note-relink verification proves one exact unambiguous same-chapter marker can produce the expected link/backlink without changing other text; not yet exposed as an author editing action.
- Exact Frost PDF preserves all four lines but splits the stanza 2+2 across A5 pages; exact EPUB requests keep-together. Evidence in target/abf-p75-frost-verse-parity-v2/audit.json. Fix is separate. No native e-reader or physical print signoff.

### P76 integrated checkpoint

- 610 Rust tests passed, 13 ignored; 128 Studio and 48 Reader tests passed, one optional Studio CLI bridge skipped by default (independently passed previously). Locked offline Tauri check, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p76-20261220184206888.txt).
- Independently checked real Frost A5 PDF: opt-in keeps all four literal verse lines together on page 4 instead of splitting after two, with exact words and note p3-to-p6 destination preserved. Legacy/default PDF and the seven-line unsupported case remain byte-identical; original manuscript/EPUB unchanged.
- Educational Fern/Paper003 specimen used the exact preapproved archive study image at the authored placement and a separately licensed CC0 chapter opener texture. Official EPUBCheck clean; eight actual Chromium views showed no overflow with 320/778 and CSS on/off. This reuses an existing style, not a new style count or reader/print signoff.
- Studio can preview and explicitly confirm one native-validated same-chapter numeric note relink without editing the source file, search/replace within a separately selected chapter, and browse registered edition branches and history-record associations without opening archived books.
- Read-only handoff verification binds a selected local seal and observed title/language. Offline proofreading reports exact review-only crossed CJK delimiters, not automatic repair.

### P77 integrated checkpoint

- Corrected a scheduled UI test fixture to wait for the actual enabled preview rather than a wall-clock sleep, retaining both oversized and zero-width safeguards. Full locked offline rerun passed: 611 Rust with 13 ignored, 132 Studio with one optional bridge skipped, 48 Reader; Tauri/build/font registry/diff verification passed (target/abf-root-check-tmp/integration-p77-r2-20261220190908772.txt).
- Explicit Studio trial by chapter or percentage fails closed on empty/invalid values instead of exporting the whole book. The native fixture exports actual watermarked EPUB excerpts with unpublished body omitted and preserves full/default behavior.
- Same-import pending metadata now survives unrelated body edits and blocks concurrent edits to the same field until resolved. Fresh native EPUB import can optionally omit the old edition publisher, ISBN and date, keeping original rights and manuscript. Registered edition lineage now navigates to an existing exact unique history row without rerunning export, recovery or reading another file.
- The two-book authored material comparison preserves exact EPUBs and rights links. Across 20 320/778 CSS-on/off Chromium views, no overflow; classical pre-title landscape and narrower prose differ from instructions-first fern study with exercise blocks. Actual mobile title is late in the classical opener; existing lesson texture reads too heavy. Findings at target/abf-p77-authored-material-comparison/compare.html.
- No new independent style count, real device/print, formal artwork approval, or overall PRD completion.

### P78 integrated checkpoint

- 611 Rust tests passed, 13 ignored; 135 Studio plus one optional bridge skipped, 48 Reader and three witnessed-reflow tests all passed. Locked offline Tauri check, production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p78-20261220192510463.txt).
- Studio explicit trial EPUBs now omit inherited unpublished metadata; only explicitly entered public synopsis is included, while title, author, language and rights stay. Independent exact ZIP audit inspected all nine decompressed text members in both files: eight excluded metadata/body markers absent; approved excerpt, trial label and explicit external link retained, not visited. Full/legacy behavior unchanged.
- Soft Paper003 reuses the same exact approved tile and credits on the selected opener only. The existing strong control is byte-identical. The new EPUB passed EPUBCheck and 32 real Chromium views; the opener texture range reduced to roughly one-third, with visible crease, same layout and no overflow. CSS-off shows no texture; print-stylesheet preview is white, not a physical print claim.
- Same-source Gallery Browser witness now binds exact EPUBs and matched conditions. Across 18 equal cases no improvement was demonstrated, so no promotion or artwork approval follows. EPUB import can explicitly correct the derived language tag; edition view can trace ancestry without rereading files; retired semantic comparison baseline must be explicitly reselected.
- No new independent style count, real reader certification, physical print or overall PRD completion.

### P79 integrated checkpoint

- After correcting a legacy import test selector to target the actual Back control, full locked rerun passed: 611 Rust (13 ignored), 137 Studio (one optional bridge skipped), 48 Reader and 3 reflow-witness tests; Tauri, production build, font registry and Git diff also passed (target/abf-root-check-tmp/integration-p79-r2-20261220195326055.txt).
- Exact registered Shen Zhou opener has a compact narrow-screen treatment. At 320px, the live title begins about 82px earlier at normal and enlarged text, with uncropped art and exactly preserved caption/credit reading order. Sixteen Chromium states and clean pinned EPUBCheck are evidenced at target/abf-p79-tiger-hill-narrow. Desktop and CSS-off matched; enlarged title still wraps to three lines. No real reader/print claim.
- Checked Studio Preflight validates actual active sample settings and reports retained source chapters/blocks without writing or making a full-book fallback. Review original extracted chapter text by blocks without reopening source. Revision preview refuses malformed or stale anchors instead of depicting a different word.
- A selected verified retained history EPUB now supports bounded read-only package accessibility observations; no recovery takes place and no compliance is inferred.
- Exact comparison kept the deterministic baseline because real measured evidence was insufficient, not an art approval; the same fixture independently proves visible shortened credit text differs. No new style count or PRD completion.

### P80 integrated checkpoint

- 613 Rust tests passed (13 ignored), 140 Studio (one optional previous bridge skipped), 48 Reader, three witnessed-reflow and six EPUB note-semantics tests. Locked Tauri, Studio production build, font registry and Git diff checks passed (target/abf-root-check-tmp/integration-p80-20261220200419958.txt).
- Explicit current Local Quality trial can be copied byte-exact to one new local EPUB without sidecars or overwrite; actual 5,280-byte copy matched the source, archive checked, collision fixture remained unchanged, no upload. A selected chapter can be reviewed and manually copied in plain text without peer chapters or source edits.
- EPUB import now leaves visible labels unconverted for ambiguous same-document note IDs rather than guessing a target. Independent opt-in strict note semantics checks role and reciprocal explicitly authored backlinks, while valid repeated cross-document notes and absent optional backlink are supported. Studio holds overlapping proofreading batch intervals before sending a request; backend direct callers are unchanged in this milestone.
- Two actual same-text illustrated narrative renderings passed EPUBCheck and 36 measured Chromium views. Manuscript Frame exposed nine actual styled cues while Illustration Lead retained a continuous narrative feel. Large-text on-page credit occupies too much vertical space; candidate improvement remains separate.
- No new style count, native device/compliance signoff, physical print, upload or whole PRD acceptance.

### P81 integrated checkpoint

- 617 Rust tests passed (13 ignored), 143 Studio (one optional bridge skipped), 48 Reader, 3 reflow-witness and 6 note-semantics tests; no failures. Locked Tauri, Studio production build, registry and diff verification passed (target/abf-root-check-tmp/integration-p81-20261220202725642.txt).
- Opt-in Met JP1812 compact credit changes exactly one on-page credit and keeps the author caption, ALT, image, order, and full rear credit identical. Both exact EPUBs pass EPUBCheck. At 320px and enlarged text caption area falls 44%/53% for the two tested layouts. Separate paginated Chromium proof still puts credit after the art leaf at 320x610; compacting does not solve same-page attribution.
- Native and browser proofreading batch edits are all-or-none against original exact spans; touching/disjoint accepted. Whole-line cleanup cannot rewrite protected bytes. Author-controlled contiguous rearrangement of one volume has exact preview, stale hold, and undo.
- Optional local channel navigation integrity observes actual digest-verified bytes and holds on missing/broken targets. Optional Rust import reporting counts only proven ambiguous notes left literal and limited ordinal positions; not yet a Studio feature.
- No new style count, native reader compliance, print, distribution platform upload, or full PRD completion.

### P82 integrated checkpoint

- Locked offline workspace: 619 Rust tests passed (13 ignored), 146 Studio tests passed (one optional bridge skipped), 48 Reader, three witnessed-reflow and six note-semantics tests passed. Tauri compile check, Studio production build, registry and diff verification exited clean (integration-p82-20261220210048571.txt).
- Offline SSML now supports explicitly chosen pronunciations for pinned manuscript spans. It rejects stale or conflicting spans before creating output and does not request audio. In Studio, the author can explicitly generate and copy a selected chapter's escaped SSML excerpt. The separate pronunciation plan is a CLI feature.
- Studio opt-in EPUB duplicate-note review exposes bounded chapter and block locations for the imported text without guessing note targets or rewriting them. Existing ordinary import and artwork inspection are separate; targeted browser bridge tests passed. The integrated Tauri check was compile-only. The exact Windows native adapter test then passed: protected local synthetic EPUB parsed, result was sanitized, input stayed unchanged, and unsafe path/size/link cases were rejected. No desktop GUI was launched.
- Two narrative editions kept uncropped illustration, exact caption and source together at 320x610 and doubled text in isolated Chromium when the image was constrained to 178x206 px. The same treatment still split at 520/480 height. This was a local experiment, not a shipped EPUB change or a real reader qualification.
- 41 style candidates remain; no new print, original manuscript edit, real-reader/compliance, public distribution, or full PRD acceptance.

### P83 integrated checkpoint

- Final locked offline rerun passed: 627 Rust tests (13 ignored), 148 Studio (one optional bridge skipped), 48 reader, three measured-reflow, six note-semantics, plus Tauri check, production build, font registry and diff checks; integration-p83r2-20261220211920666.txt.
- Studio can preview, confirm and undo one replacement across explicitly selected noncontiguous chapters, invalidating preview on source/layer/order change. Native and browser tests verified the same bounded scope, with no original file writes.
- Failed-only batch replay reports can be chained without rebuilding successful, omitted or ready jobs; the preview identifies the original report and fresh source digests needed to build newly ready jobs. Actual CLI tests verified output preservation and refused the wrong receipt.
- Advisory offline editorial review round binds exact request and EPUB; stale edition/round cannot apply or show a decision, and none verifies identity, authorizes finalization, or publishes. The initial integration discovered a malformed native Windows output name; explicit UTF-16 terminator and exact opened-path confirmation preserve no-overwrite behavior. The exact native test passed 12 Unicode path variants and preserved a collision. No failed fixture or source manuscript was modified.
- EPUB accessibility observation checks only declared page-list links and explicit checked-spine markers; optional absence is neutral. The synthetic actual package verified two valid links and five advisories, not formal compliance or real print equivalence.
- Actual bilingual review EPUB contains only two selected reviewed translations, markup escaped, original ordering and note return preserved, old ISBN omitted. Source language stays en-GB; no per-span language/direction or voice guarantee. Independent exact ZIP audit passed; no EPUBCheck result for this bilingual specimen.
- Separate textbook answer EPUB has two authored chapter headings and an answer-only lookup list, without prompts or teacher material. Its actual paired student EPUB and retained fixtures passed pinned EPUBCheck. Twenty-four Chromium states show the answer column differs materially from student flow; styled views fit, but an intentionally unbroken long token still overflows CSS-off. These are offline examples, not a new style count, device/print release, or complete PRD.

### P84 integrated checkpoint

- Locked offline regression passed: 629 Rust (13 ignored), 151 Studio (one optional bridge skipped), 48 Reader, three witnessed-reflow and six note-semantics tests. Tauri compile check, Studio build, font registry and Git diff passed (integration-p84-20261220213706709.txt).
- Keyboard command palette exposes the live command while keeping input focus and clears stale active references. Controlled Editorial Review shows exact verified selected text before and after an approved edit even late in a long multilingual chapter; rollback, clipping and reconciliation guards passed. Added a first-time Chinese local review handover guide linked from the README and Rust documentation.
- Static EPUB image-source observations are independent of alternate-text checks and verify only local archive membership: missing local source, absent source and unassessed complex or external references stay distinct. Actual ZIP fixtures and a separate existing Getty cover package were checked without opening asset bytes or fetching URLs.
- Opt-in bilingual review rendition marks translated spans with explicitly selected language and LTR/RTL while preserving source language, original paragraph and note order. Legacy review EPUB is byte-identical to P83. Actual French/Arabic EPUBs passed 12 Chromium direction checks, including CSS-off and doubled text, without horizontal overflow. Chromium AX confirmed reading order, not per-node locale or spoken output.
- Explicit horizontal centered-gate verse mode shows an authored line's wraps as continuations. Actual same-source pair passed EPUBCheck and 24 Chromium conditions. At 320px and doubled text, every tested line started at x54.69 and its continuations at x93.08 (38.39px indent); unchanged short stanza, no-CSS breaks, and notes verified. A three-row wrap at large text remains possible. No new style count, real-reader speech verification, print approval or whole PRD completion.

### P85 integrated checkpoint

- Locked offline regression passed: 634 Rust tests (13 ignored), 153 Studio (one optional bridge skipped), 48 Reader, three witnessed-reflow, six note-semantics; Tauri compile check, production build, font registry and Git diff passed (integration-p85-20261220215508123.txt). The standalone active-voice native fixture also passed.
- A delayed import note correction cannot replace a newer or edited draft or load after leaving the wizard. The consumed stale result asks to reimport. Proofreading displays the exact first overlapping suggestion pair and lets the editor inspect either without automatically applying or rejecting it.
- Optional CLI ISBN evidence tests same-title editions against the selected local SKU using only explicit OPF ISBN URNs. It reports missing, invalid or ambiguous separately and does not assign identifiers or validate registry ownership. Optional reader receipt checks exact local EPUB bytes before evaluating a supplied observation card; device results are still self-reported, not signoff or a transfer.
- Explicit character voice SSML writes scripts only. Native structured dialogue requires a recognized contiguous group; standalone lookalike stays prose. The actual two chapters and independent XML check confirmed three approved cue omissions and exact remaining text/escaping, while default plain output is byte-identical on repeat. No audio, voice availability, provider behavior, or spoken timing verified.
- Exact named archival plate plus immediate author-selected commentary displays side by side in the test wide editorial layout. Both paired local EPUBs passed EPUBCheck and 16 Chromium conditions; at 778px/16px the two columns started at the same height, commentary about 587px earlier. Narrow, enlarged or styles-off views remained linear; no artwork, caption, credits or source text changed. The tall portrait leaves roughly 489px blank below short commentary; bracket this sample, do not advertise all pairings as polished. Print/browser emulation unchanged; no print stock/reader certification or new publication-approved style count.

### P86 integrated checkpoint

- Final locked offline regression passed: 635 Rust (13 ignored), 158 Studio (one optional bridge skipped), 50 Reader, three witnessed-reflow and six note-semantics tests. Tauri check, production build, font registry and Git diff passed (integration-p86r3-20261220221819025.txt). A test-only directory race was corrected with a unique per-process fixture ordinal; targeted parallel replay passed. A previous Windows art bundle AccessDenied did not reproduce twice or in the last two broad attempts; no demonstrated fix or cause for that separate issue.
- Cover mockup now routes to current Preflight instead of triggering a generic misleading print-PDF build; manual checked export preserves the author's selected formats and draft. Skills Playground can compare exact validated A/B values at a changed path without rerunning, and distinguishes missing from null. Controlled Editorial Review offers further single-step undo only when the verified native overlay has another batch; actual native tests covered two approved edits and two explicit undos.
- Optional handoff directory inspection runs only after exact existing package evidence, rejects unexpected leaves/nonordinary entries/missing instructions or partial markers without reading or reporting private names. Its success does not review README contents or distribute anything.
- Reader feedback can save/import one bounded structured paragraph issue card without prose/private notes/device IDs or autosending. Actual packaged trial and Chrome fixtures proved the original paragraph can be located after explicit import, and any changed text even in another chapter invalidates an old card.
- Standalone pinned Typst benchmark produced a three-page A5 PDF with numeric index locators validated against actual visible word rectangles; three term occurrences on pages 1,1,2 produced distinct references 1,2, preserving body geometry/raster and an original note link. Unknown/stale source refused. This is target-only evidence, not a shipped scholarly PDF feature, new independent style, device/print certification, or whole PRD completion.

### P87 integrated checkpoint

- Locked offline regression passed 641 Rust (13 ignored), 160 Studio (one optional bridge skipped), 51 Reader, three witnessed-reflow and six note-semantics tests; Tauri, build, fonts and diff passed (integration-p87-20261220223426699.txt).
- Actual native opt-in scholarly digital A5 PDF generated an appended linked index. Five source pages are visually pixel-identical to control, same physical boxes and original note links. Three actual numeric annotations land in visible target word rectangles: source pages 2 and 4 for the repeated term, page 3 for the other; repeated same-page term deduped. Native stale pin, unsupported visible mismatch, escaped markers and output collision create no output or preserve existing. This is bounded and intentionally not a full CSL, physical printing, or device certification.
- Explicit selected-chapter review HTML carries only chosen chapters in manuscript order; excluded text/secondary layers/private metadata do not accompany it. Exact same-source and same-scope feedback validation is read-only; required missing out-of-scope interpretation blocks rather than fabricates. Default whole-book review unchanged.
- A Reader can explicitly continue at the unique unchanged paragraph after staging a locally verified edition delta; actual packaged Chromium focused moved paragraph 2 to 3 and refused duplicate ambiguity while retaining old edition. Ordinary switch remains available, private notes not transferred and no automatic navigation.
- Actual authored event-date conflict detects only exact typed whole-block markers and reports two source dates with precise chapter/UTF-8 anchors. Explicitly invalid markers are noted without inventing facts; ordinary flashbacks and prose unchanged. Headings and separators no longer distort sentence-length/readability estimates; raw character and heading counts stay as before.
- Studio mockup displays only entered ISBN instead of decorative fake bars, and still routes to Preflight. Existing real independent cover-wrap export unchanged. No added promotion count for templates, real device/print acceptance or completed full PRD.

### P88 integrated checkpoint

- The locked offline integration reached its verified checkpoint after Rust workspace tests, Tauri check, Studio tests/build, Reader tests, witnessed reflow, note semantics, font registry and Git diff. Transcript: integration-p88-20261220225950999.txt. The terminal counts were not retained; no aggregate count is asserted. Six native focused tests passed separately for whole-book history and asset/credits checks.
- An explicitly public, source-bound edition history can appear as one new linked EPUB leaf; a private history entry is refused. The exact opted-in and control EPUBs passed EPUBCheck 5.4.0; old reading-order leaves, prose, notes and rights stayed intact. Eight Chromium conditions were inspected. Styled narrow/wide normal and enlarged text fit; a deliberately long unbroken Latin note overflowed with styles disabled.
- The offline Web picture-book package preserves declared image panel positions and author cues, with accessible transcript before interaction, explicit progression/reset, and no autoplay. The actual synthetic package was inspected at widths 320 and 778. This does not change EPUB FXL or demonstrate publishable art. The separate full-edition chapter self-check supports explicit play-through and reset without storing responses; trial editions are refused rather than disclosing answers.
- Studio outline moves stop when the source changes during drag, with preview and one undo on valid explicit moves. Translation-only comparison isolates changed translated fields from source changes and refuses stale or duplicate anchors. Selected package assets can be checked against the exact file and distinct attribution evidence; this does not grant rights or copy/distribute assets.
- The candidate count remains 41; no real-reader qualification, print acceptance or complete PRD signoff.


### P89 integrated checkpoint

- Locked offline regression passed: 644 Rust tests (13 ignored), 164 Studio (one optional bridge skipped), 55 Reader, three witnessed-reflow and six note-semantics tests. Tauri check, Studio build, font registry and Git diff checks passed. Durable log: target/abf-root-check-tmp/durable-integration-p89-20261221011546471.txt.
- Same-source Wuxia Scroll and Manuscript Frame native EPUBs both passed EPUBCheck 5.4.0 and fit 16 measured Chromium cases. They preserve two chapters, three stage cues, seven speeches, four authored verse lines, note links, and the same attributed archival image. Wuxia uses a wider horizontal stage rule and compact speech; Manuscript Frame uses a centered box and a separate name column. At 320px and 200% text, Wuxia's stanza occupied 512px versus 218px; a temporary padding override diagnosed the wrap without changing production behavior.
- Standalone offline picture-book index supports click or Enter to reach the named page and exact focus return. Changing pages paused the prior timeline without autoplay on the new page. Real synthetic package checked at 320px and 778px.
- Local duplicate-image review groups only observed matching bytes, does not group truly different equal-size files, and keeps every package's independent credit/rights record. New-project confirmation exposes submitted optional author/language and actual scaffold structure without creating anything early. Editorial readership guidance exposes the source subject or the generic fallback without pretending to have reader data.
- Actual legacy promo produced five deterministic SVG shapes twice from synthetic attributed text without external asset/script URLs. Legacy output can overwrite existing files and was deliberately exercised only in new directories. No publication occurred.
- No additional style candidates, physical-reader qualification, print acceptance or complete PRD signoff.


### P90 integrated checkpoint

- Locked offline regression passed: 646 Rust (13 ignored), 166 Studio (one optional bridge skipped), 56 Reader, three witnessed-reflow, six note-semantics and four local PNG crop tests. Tauri check, production build, font registry and Git diff passed; durable-integration-p90-20261221013808754.txt.
- Exact native Wuxia EPUB changed only its scoped stylesheet. At 320px and 200% text, authored verse returned from eight to four visual lines (about 512px down to 264px). The 320px normal-text poem stayed four lines; desktop and styles-off probes matched exactly. Both EPUBs passed EPUBCheck and 16 paired Chromium states were measured. Does not prove real-device or print rendering.
- Optional Windows NTFS fresh promo produced all five SVGs deterministically without replacing existing files or directories; two local attempts racing for the same target created only one complete result. Legacy mode retained. Only supplied marketing text is used; no project file read or external publication.
- Standalone local PNG crop preserves selected source pixels and alpha exactly without changing original bytes or time, strips source metadata, records exact input/result and crop geometry, and refuses invalid/stale/occupied requests. This is a local rectangular crop, not art approval or full asset-library integration.
- Offline Reader edits and cancels annotations without changing their ID/edition/anchor; real keyboard interaction in two widths checked literal text, cancellation and edition isolation. Studio filters by exact series ID without reopening any drafts and surfaces only source-verified author-declared date conflicts, not inferred events. No new style count, press/device acceptance or full PRD signoff.


### P91 integrated checkpoint

- Locked offline regression passed: 648 Rust (13 ignored), 166 Studio (one optional bridge skipped), 57 Reader, three witnessed-reflow, six note-semantics and four PNG crop tests; Tauri/build/fonts/diff checked. The durable integration log is durable-integration-p91-20261221020227614.txt. The first targeted compile identified a test-only dependency assumption, replaced with typed assertions without adding a crate.
- Actual Ribbon Romance and Manuscript Frame exports both passed EPUBCheck and preserved the same two chapters, eight typed speeches, note links, ordinary prose and exactly credited archival art. Forty-eight Chromium cases had no horizontal clipping. At standard desktop Ribbon speech boxes have variable widths; at 320px with doubled text they converge, and the long speech is about 837px high versus 477px in the control. Hold the long-dialogue typography instead of counting it as publication-ready.
- Native detached checking of a historical review accepts the exact original package with independently retained receipt digest and typed feedback, even after the synthetic manuscript changed/was not retained. A mismatched package, wrong receipt or unknown decision target was refused. This verifies artifact binding only; no HTML execution, reviewer identity or application of feedback.
- Optional in-process EPUB diagnostic distinguishes an actual resident valid raster envelope from a member containing malformed bytes, without following URLs, decoding pixels or claiming compliance. Existing default membership reporting remains unchanged. Native validation includes exact member deduplication and bounded intake.
- Studio history can explicitly list all registered editions associated with a uniquely selected snapshot without reopening/restoring it. Editorial review asks before switching away from a scope that can still be undone; Cancel retains Undo and Continue neither invokes the engine nor changes the draft.
- Offline Reader explicitly distinguishes exact text changes in retained chapters from title/order edits, checked in isolated Chromium at 320 and 778 before and after explicit version switch. No body excerpts, note transfer, auto-switch or assessment of unsupported picture text.
- No new independent style count, reader-device or print signoff, public release, or full PRD finish.

### P92 checkpoint — 模板、字体与资产矩阵全量补全（分支 `feat/template-font-asset-matrix`）

- **35 / 35 字体矩阵**：全部 PRD §5.3 的 35 个字族已下载暂存至本机 `assets/fonts/`，固定上游版本与原始许可齐全（新增 `assets/fonts/.gitattributes` 保护许可文件 LF 字节；字体二进制与高分博物馆原图已写入 `.gitignore` 避免仓库膨胀）。`node tools/font-registry/verify.mjs --manifest assets/fonts/staged-manifest.json --root assets/fonts --require all` 输出 **`PASS: True VERIFIED: 35 / 35`**；纯 Rust FIPS 180-4 SHA-256（`abf-assets::sha256`）与 `abf asset-registry fonts` 独立核验 **`35 / 35 verified`**。
- **EPUB 3.3 字体嵌入闭环**：`abf-export::EmbeddedFont` 支持将已验证字体写入 `OEBPS/fonts/`、注册 OPF `<manifest>`、注入 `@font-face` CSS；导出前校验魔数与文件名安全性，损坏字体不产出空文件。
- **42 / 42 精品模板与视觉修复**：`premium_candidate.rs` 补齐缺失的第 42 套候选 `photographic-essay`（达成 **42 / 42** 可导出）；收敛 `ribbon-romance` 窄屏（≤26em）长对白内边距与行距以修复垂直拉长 HOLD；为全部 40 套基础 `TemplateDef` 与 42 套 `PremiumProfile` 绑定 `recommended_font_ids()`（单测验证全部 ID 均存在于 `tools/font-registry/catalog.json`）。本地 W3C EPUBCheck 5.4.0 实测全部 **42 / 42 clean（0 错误、0 警告）**。
- **13 资产源、联网同步与跨项目素材库**：`abf-assets` 新增 PRD §5.1–5.2 全部 13 个正式开源资产源目录（保留 `chinese-traditional-patterns` CC BY-NC 商用红线隔离），`CuratedIndex` 移除全部 `example.org` 占位并替换为真实 CC0 馆藏来源；新增 `HttpFetcher`（系统 `curl` + 测试 Mock）与 `LiveMuseumProvider`（The Met / AIC / CMA），实测 CMA API 返回 3 件 CC0 馆藏记录；新增跨项目 `PersonalAssetLibrary`（CRUD / 标签检索 / 商用审计 / 署名生成）。CLI 新增 `abf asset-registry <fonts|sync-fonts|catalog|museum-search|museum-fetch|library>`。
- **Studio UI 集成**：扩展 `AssetsReportDto`（向后兼容 `#[serde(default)]` 字段 `fonts`、`official_sources`、`library_count`），升级 `Assets.tsx` 展示真实 35 字族登记矩阵与 13 官方开源资产源矩阵。
- **工程验证**：`abf-assets` **31 / 31**、`template_matrix_check` **2 / 2**、`studio/src-tauri` 离线检查通过、Studio **75/75 文件（170 通过、1 跳过）+ `tsc --noEmit && vite build`** 通过、W3C EPUBCheck 5.4.0 **42 / 42 零错误零警告**。仍待人工/真机阅读器与印厂验收，不含远端推送或公开发布。



### P92 integrated checkpoint

- Locked offline regression passed: 651 Rust tests (13 ignored), 168 Studio (one optional bridge skipped), 58 Reader, three witnessed-reflow, six note-semantics and four PNG crop tests. Tauri/build/fonts/diff passed. Durable log: durable-integration-p92-20261221022652903.txt. Separate nine native focused tests all passed.
- An author can explicitly choose one precisely anchored Ribbon Romance dialogue turn to use a wider reading layout, without modifying the actual speech or its note. In the same-source native EPUB pair, only one XHTML class and stylesheet changed, with every other archive member identical; both passed EPUBCheck. In 24 measured Chromium states, 320px/doubled text selected speech reduced from 837px to 560px; unselected turns and styles-off remained identical, no clipping. The result remains substantial and does not represent real-reader pagination or publication acceptance.
- Opt-in local Windows package diagnostic now shows malformed resident PNG structure separately from presence of the archive member, without external requests or full image decoding. Real same-structure test packages prove the difference and preserve the default report.
- New percentage sample check refuses cases that would cut a definition of a retained, originally working numeric note. It does not include omitted definitions or other unpublished text. Actual safe larger sample kept its note and backlink; existing unresolved text and ordinary publication paths remain distinct.
- Offline catalog metadata search lets a reader find the exact work and use its existing trial/full action by keyboard. 320px and 778px real Chromium verified; chapter text and notes are not searchable via catalog. Studio compares same-chapter changed blocks without stale scroll, and shows bounded independent local contexts for ambiguous repeated text without deciding which occurrences match.
- 41 candidate styles remain; no new physical print/reader acceptance, public release or full PRD signoff.

