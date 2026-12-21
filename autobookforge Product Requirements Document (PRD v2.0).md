# autobookforge — 产品需求文档 (PRD v2.0)

> **版本**: v2.0.0（全量 56 项出版级功能融合版）  
> **定位**: 大厂级重型桌面与出版社级协同出版工作台（Rust 确定性编译引擎 + 双层隔离 AI 编校 + 开放资产/Skills/生态市场）  
> **核心理念**: 确定性管线是底座（离线可用、零幻觉、毫秒级）；AI/LLM、受控编辑代理与 `Editorial Skills` 是可插拔增强层（物理隔离、Schema 校验、幻觉防火墙）。

---

## 1. 产品愿景与核心目标

1. **离线即出版级**: 无网络、无 API Key 环境下，仅靠 Rust 确定性管线、40+ 品类精排模板、预置开源素材/纹样/字体库与 L0 策展算法，生成的 EPUB 3.3、Typst PDF 与 Web 电子书即可对齐并超越传统人工精排典藏本（如《水浒传》《西游记》经典本与现代轻小说精排本）。
2. **一源多出与全生命周期闭环**: 从单一结构化书稿（Single Source of Truth）出发，覆盖 **摄取 → 精编 → 视觉装帧 → 多端仿真质检 → 渠道直连交付 → 有声/互动/多语言衍生 → 生态市场与读者数据回流**。
3. **高丰富度与轻量化交付**: 核心二进制轻量化，资产采用 **“Builtin 内置核心 + Asset Registry 软件内按需拉取 GitHub/公版源同步”** 模式，同时支持个人/团队私有素材库与版权溯源。

---

## 2. 技术选型与 Workspace 架构 (Rust)

### 2.1 核心技术栈
| 层级 | 技术选型 | 说明 |
|---|---|---|
| **核心引擎** | Rust Workspace (Edition 2021) | 极致性能、内存安全、跨平台单二进制交付 |
| **桌面端壳体** | Tauri v2 + TypeScript + React | 三层嵌套极简工作台（极黑 `#111113` + 暖石纸面 `#F4F1ED` + 纯白 `#FFFFFF` + 朱砂红 `#F04438`） |
| **PDF 排版后端** | Typst (原生集成) | 印刷级 PDF、学术双向引用/页码回填、纸质书全展开封面与对页预览 |
| **端侧离线模型** | `ort` (ONNX Runtime) / `candle` | L3 离线中文纠错、轻量化语义分析与 BI 诊断 |
| **词典与检索** | `aho-corasick` + `fst` + `regex` | L2 专有名词/错字/和谐词匹配、多索引视图正则检索替换 |
| **图像与矢量处理** | `image`, `tiny-skia`, `vtracer`, `roughr` | 非破坏性批处理流水线、位图转 SVG (`currentColor`)、手绘排线、矢量条形码/二维码 |
| **字体子集化** | `allsorts` / `harfbuzz_rs` | 按全书字符子集化、`.notdef` 缺字扫描与 Tree-Shaking |
| **哈希与版本谱系** | `blake3` + 类 Git Branch/Tag 模型 | 章节级增量编译、导出不可变快照哈希、版本回滚与语义 Diff |
| **学术与多语言** | BibTeX / CSL 解析器 + 平行语料对齐器 | 学术文献引用、术语至页码索引、翻译记忆库（TM） |
| **有声与富媒体** | 中文多音字/韵律引擎 + SSML / EPUB3 Media Overlays | 有声书脚本预处理、音文同步与互动书运行时 |
| **扩展沙箱** | `wasmtime` (WASM) + `rhai` | 开发者轨安全沙箱插件 |
| **协同与云端底座** | RBAC 状态机 + 对象存储 + CI/CD Webhook | 出版社级多角色协同、市场交易与读者端匿名脱敏数据回流 |

### 2.2 Workspace Crate 划分
* `abf-project`: `Bookfile.toml` 与 `Series/Workspace` 书系继承模型、Blake3 增量缓存、快照哈希、Undo/Redo、诊断总线。
* `abf-ingest`: 多格式解析、编码探测与 Mojibake 修复、私有方言归一化、**可视化存量书导入预检**。
* `abf-ir`: 双层隔离中间表示（`Author Source Layer` + `Editorial Overlay Layer`）、教辅/诗剧/杂志语义块、**Entity Graph 实体图谱**、`Document Feature Profile`。
* `abf-proofread`: L1–L4 四层精校引擎、修订模式变更集、语义级 Diff 引擎、幻觉防火墙。
* `abf-layout`: 声明式 Template Bundle、Design Tokens、Safe CSS Subset、条件编译（Conditional Build）、学术 BibTeX/CSL、Grid/Spread 跨页模型。
* `abf-visual`: 参数化封面模板库、Constraint Layout 全要素排版、条形码/二维码生成、L0–L2 视觉路由、开源资产/纹样引擎、宣发物料响应式派生。
* `abf-assets`: 双向资产库（下载源 + 个人/团队素材库）、许可证审计、字体子集化、非破坏性插图批处理流水线。
* `abf-preview`: 内嵌轻量化交互阅读器内核、多端并排同步滚动（Sync Scroll）、PDF 对页印前参考线、优化前后滑块对比。
* `abf-export`: EPUB 3.3 (Reflowable/FXL)、Typst PDF、Web 静态站点、渠道预设（Channel Profiles）、编译期切片样章、审阅交付包、EAA 无障碍报告。
* `abf-bi`: 书稿体检 BI 看板、小说知识图谱（人物/时间线/情绪曲线/伏笔追踪）、营销文案辅助。
* `abf-agent`: 多轮受控对话式编辑代理与项目级受控 Agent（最小权限 + 快照 + 审计 + 原子回滚）。
* `abf-derivative`: 有声书 SSML/Media Overlays、互动书运行时、绘本/分镜动态化、多语言 TM 协同。
* `abf-collab` & `abf-market`: 多角色协同、ISBN/定价轻量 ERP、数字资产市场、专业服务撮合、质量认证、Web 阅读器数据回流与修订推送。
* `abf-plugin` / `abf-skills` / `abf-cli` / `abf-mcp` / `abf-studio`: 沙箱插件、声明式 Skills 与调试台、命令行/CI、MCP Server、Tauri 桌面端。

---

## 3. 全量 56 项核心功能与实现路径

### 一、品类化版式与模板引擎（01–07）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **01** | **品类模板库与一键切换** | 内置 40+ 套主流出版模板（详见第 4 节），支持一键切换实时预览。<br>**实现路径**: 将 Design Tokens 向上封装为声明式 **`Template Bundle`**（含色板、字体分工、间距、章头、装饰），屏蔽底层参数实现“所选即所得”。 |
| **02** | **童书与绘本专项版式** | 支持图文混排、汉字拼音注音（Ruby）、大字版及亲子共读双区版式。<br>**实现路径**: 扩展 `abf-layout` 对 **Fixed-Layout EPUB** 与原生 `<ruby>` 的支持，建立图文框坐标绑定机制。 |
| **03** | **教材与教辅专项组件** | 内置习题块、知识点提要框、侧边栏注释、双色套印配置及独立答案分册。<br>**实现路径**: 在 `Book IR` 引入教辅语义块 AST；通过编译期条件过滤（**Conditional Build**）实现“正文版 / 教师版 / 答案分册”一源多出。 |
| **04** | **学术专著出版体系** | 公式自动编号、图表/章节交叉引用、参考文献自动生成、书后术语至页码索引。<br>**实现路径**: 接入 **BibTeX / CSL** 样式解析引擎；利用 **Typst** 双向引用与页码回填机制完成学术闭环。 |
| **05** | **诗集、剧本与对话体组件** | 原生支持诗歌强制分行/特殊对齐、剧本角色对白及舞台指示样式。<br>**实现路径**: 沉淀为独立强类型语义组件（`Poem` / `Dialogue` / `StageDirection` / `ChatBubble`），替代临时“格式保护区”，确保跨端不坍塌。 |
| **06** | **杂志与画册复杂版式** | 支持多栏流式布局、跨页大图、不规则图文绕排及实体书拉页设计。<br>**实现路径**: 引入网格系统（Grid Layout）与跨页对象（Spread-level Object）模型，优先适配 Typst/PDF 与 Web，并定义流式电子书降级策略。 |
| **07** | **漫画专向排版** | 支持漫画分镜格、气泡对话框与 RTL 日漫阅读方向控制。<br>**实现路径（战略边界）**: 漫画与文本排版架构差异极大。默认标记为**非核心赛道独立立项**：M1–M3 不纳入主文本引擎，待后期按独立画布引擎（或插件）另行立项。 |

### 二、深度编辑与内容生产工具（08–15）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **08** | **可视化书稿结构编辑** | Studio 内拖拽调整章节顺序、合并/拆分章节、批量重命名与重排卷章层级。<br>**实现路径**: 基于 `Bookfile` 目录树构建图形化大纲管理器，操作直接映射为底层结构元数据变更与文件重构。 |
| **09** | **可视化存量书导入向导** | 重排存量书（含多看/Kindle/Calibre 脏格式归一化）时，分步核对目录、注释、插图与版权页。<br>**实现路径**: 将全自动导入改为 **“解析预检 → 人工确认/纠偏 → 生成工程”** 三步白盒向导，降低返工率。 |
| **10** | **多形态注释系统** | 支持脚注、尾注、边注、交互弹窗注及图片注号，全书或章节级一键切换。<br>**实现路径**: 注释内容与渲染形态解耦，`Book IR` 统一存储结构化注释节点，按输出端特性（纸书用脚注/边注，电子书用弹窗注）动态映射。 |
| **11** | **术语表与人物表双向联动** | 自动提取专有术语与人物名，一致性校验、正文高亮标注及双向点击跳转。<br>**实现路径**: 构建工程级实体索引库（**Entity Graph**），结合正则/NLP 抽取与用户词典。 |
| **12** | **修订模式级交互校对** | 类 Word 修订模式，按错别字/标点/术语/一致性/格式筛选，逐条或批量接受/拒绝。<br>**实现路径**: 将 Overlay 升级为结构化变更集，支持快捷键流式审阅（`A` 采纳 / `R` 驳回 / `W` 加白名单）与差异高亮。 |
| **13** | **书稿与工程版本对比** | 新旧书稿正文 Diff，或两个 `Bookfile` 工程间的结构、样式与内容全维度对比。<br>**实现路径**: 构建面向出版语义的 **Semantic Diff 引擎**，区分正文变更、格式变更与章节移动。 |
| **14** | **增强型全文检索与替换** | 支持正则搜索替换，可限定仅搜原文、仅搜修订建议或指定章节。<br>**实现路径**: 编辑器层维护多索引视图（源文本层与 Overlay 层分离索引），替换前提供命中上下文预览。 |
| **15** | **元数据面板与版权页生成** | 专用表单编辑书名、作者、ISBN、CIP、出版日期、分类、标签、丛书及语言，自动套版版权页与版本历史页。<br>**实现路径**: 元数据写入 `Bookfile` 核心声明，作为 OPF、封面与版权页的 **Single Source of Truth**。 |

### 三、视觉设计、封面与素材体系（16–21）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **16** | **参数化封面模板库** | 多风格封面模板，参数化实时调节预览，支持单张封面局部区域重新生成。<br>**实现路径**: 在 `Grid × Typography × Motif × Palette` 参数化底座上补齐预设层与画布蒙版交互，局部重绘接入图像编辑 API。 |
| **17** | **封面全要素智能排版** | 书名、副标题、作者、译者、丛书名、社标 Logo、条形码、定价及 ISBN 合规排版。<br>**实现路径**: 升级为基于约束布局（**Constraint Layout**）的封面引擎，内置条形码/ISBN 矢量生成与安全边距校验。 |
| **18** | **全书视觉一致性控制面板** | 集中管理全书色板（`--accent` 一书一色联动）、字体组合、装饰纹样与留白规范。<br>**实现路径**: 作为 Design Tokens 可视化总控台，打通封面、内页与宣发物料的样式变量继承链路。 |
| **19** | **个人与团队素材库** | 集中管理图片、字体、纹样、配色与模板，支持跨项目复用、标签检索及版权记录。<br>**实现路径**: 将 Asset Registry 扩展为双向资产库（内置“我的素材库”），引入许可证元数据字段支撑合规拦截。 |
| **20** | **插图智能批处理流水线** | 批量色调统一、裁剪、暗黑模式反色/透明底适配、16 级灰度墨水屏优化及 `vtracer` 矢量化。<br>**实现路径**: 构建**非破坏性图像处理管线**（保留原图，在导出/渲染阶段按目标端应用滤镜预设）。 |
| **21** | **宣发物料细分派生** | 一键派生电商主图、详情页长图、社媒分享图、有声书方图、推广 Banner。<br>**实现路径**: 建立响应式设计模板，自动复用封面视觉变量与营销文案元数据（含纸质书书脊展开封面与出血线）。 |

### 四、高保真仿真预览与效果质检（22–26）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **22** | **多端并排对比预览** | 同视口并排展示 Kindle、手机、iPad、暗黑模式与超大字号渲染效果。<br>**实现路径**: 引入分屏同步滚动机制（**Sync Scroll**），按段落锚点实时对齐各端视口位置。 |
| **23** | **可交互阅读器仿真引擎** | 实时调字号/行距、切换夜间模式、真实翻页、目录跳转与点击触发注释弹窗。<br>**实现路径**: 内嵌轻量化 Web/EPUB 阅读器内核，绑定模拟终端 CSS 容器与交互事件。 |
| **24** | **纸质书内页打印仿真预览** | 还原开本尺寸、装订线/页边距、书脊厚度、出血线、奇偶页镜像版心及页码。<br>**实现路径**: 基于 Typst PDF 渲染层叠加对页跨屏视图（**Spread View**）与印前参考线。 |
| **25** | **阅读器兼容性矩阵看板** | 一屏可视化呈现各主流阅读器及版本的通过/警告/报错项。<br>**实现路径**: 维护主流阅读器 CSS/HTML 特性支持矩阵库，Preflight 扫描时逐项比对并输出带定位诊断矩阵。 |
| **26** | **优化前后效果对比视图** | 导入前后、切换模板前后、精校前后的左右分屏或滑块对比展示。<br>**实现路径**: 复用版本快照渲染能力，同时兼作产品价值验证与对外展示素材生成器。 |

### 五、交付导出、平台直连与合规闭环（27–33）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **27** | **发行渠道预设与平台直连** | 内置 Amazon KDP、Apple Books、微信读书、京东读书、当当及出版社预设，逐步打通直连上传。<br>**实现路径**: 在 `epub3`/`typst_pdf`/`web` 之上封装 **Channel Profiles** 配置层，自动注入平台特有元数据与合规规则。 |
| **28** | **检查-修复-导出一体化流水线** | 串联 Preflight 质检、一键自动修复与最终导出为单一自动化流程。<br>**实现路径**: 重构为三段式流水线（检出问题 → 自动修复/定位手修 → 确认导出）。 |
| **29** | **导出历史追踪与版本回滚** | 记录每次导出参数、产物包、时间戳与变更摘要，支持一键回滚。<br>**实现路径**: 每次导出绑定不可变快照哈希（**Snapshot Hash**）并归档构建产物。 |
| **30** | **审阅交付包导出** | 一键生成供作者/责编/外部审稿人查阅的独立审阅包，含高亮批注与修改对比。<br>**实现路径**: 输出自包含单页 HTML 或带批注层的 PDF。 |
| **31** | **书内交互外链与导流配置** | 规范嵌入官网、购买页、作者主页，纸书版本自动转对应二维码。<br>**实现路径**: 引入统一外链组件，电子书保留超链接，纸质 PDF 自动渲染高对比度矢量二维码。 |
| **32** | **试读版与样章自动生成** | 自动截取前若干章节，叠加版权水印、作者简介与购买引导页。<br>**实现路径**: 基于编译期切片（**Build Slicing**）按章节数/字数比例裁剪并追加营销尾页模板。 |
| **33** | **无障碍出版合规报告产品化** | 自动生成符合 EAA（欧洲无障碍法案）及 WCAG 的无障碍声明、审计包与对比度报告。<br>**实现路径**: 在 Preflight 内置无障碍规则引擎（Alt、阅读顺序、语义地标、对比度），输出可归档合规文档。 |

### 六、工作流提效与出版社级协同（34–39）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **34** | **品类项目初始化模板** | 新建项目选择小说、教材、学术、童书、诗集或剧本，自动预填 `Bookfile`、目录骨架与默认模板。<br>**实现路径**: 将品类模板与工程脚手架绑定，降低冷启动门槛。 |
| **35** | **书架与书系/丛书管理** | 多项目书库与“书系/丛书”实体管理，统一管控模板、视觉、术语与元数据，一处修改全系同步。<br>**实现路径**: 在 `Bookfile` 之上抽象 **Series / Workspace** 层级，支持配置继承与单书覆写（Override）。 |
| **36** | **版本谱系与修订归档** | 管理第 1 版、第 2 版、修订版、增订版，记录演进树、变更日志与定稿归档。<br>**实现路径**: 引入类 Git Branch/Tag 的出版版本模型，联动 Semantic Diff 工具。 |
| **37** | **全局命令面板与快捷键** | 全功能检索执行的 Command Palette 与可自定义键盘快捷键体系。<br>**实现路径**: 统一注册所有编辑、排版、预览与导出指令。 |
| **38** | **批量处理与自动化发布流水线** | 书系级批量质检/构建/导出与重试报告；文件夹监听及 Git Push 触发 CI 自动出包。<br>**实现路径**: 将 Headless CLI 产品化为可视化流水线编排器，开放标准 GitHub Actions / GitLab CI 模板。 |
| **39** | **出版社级多角色协同工作台** | 多项目隔离、RBAC 权限分配、审校流转状态机、归档审批，提供编辑/作者/校对/美编/发行视图。<br>**实现路径**: 配合云端同步存储、任务流转通知与操作审计日志实现 B 端商业化底座。 |

### 七、内容智能（BI 诊断）与受控编辑代理（40–45）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **40** | **书稿体检 BI 看板** | 结构化诊断章节节奏、字数分布、对话比例、可读性指数、重复段落、人物频次、术语一致性与敏感内容。<br>**实现路径**: 结合确定性统计分析与轻量模型检测，输出可视化“编辑体检”图表。 |
| **41** | **小说结构化深度分析** | 自动提取人物关系图谱、故事时间线、场景地图、伏笔埋设/回收追踪及章节情绪曲线。<br>**实现路径**: 基于长上下文信息抽取生成结构化知识图谱，支持点击节点反查原文。 |
| **42** | **非侵入式结构优化建议** | 识别篇幅失衡章节、建议分卷切点及过渡缺失处，仅提议不篡改原文。<br>**实现路径**: 每条提案附带依据说明与一键跳转对应章节功能。 |
| **43** | **营销文案与读者定位辅助** | 生成书名/简介/卖点候选并联动封面 A/B 预览；输出读者画像与投稿平台建议。<br>**实现路径**: 结合书稿摘要与市场体裁特征模型，直接复用到宣发物料与详情页。 |
| **44** | **受控对话式编辑代理** | 多轮自然语言交互完成复杂编辑任务（通读节奏建议、标拖沓段、生成修订方案）。<br>**实现路径**: 升级单次 `Editorial Skills` 为多轮编排 Agent，所有产出强制写入 Overlay 待审层。 |
| **45** | **项目级受控 Agent** | 跨章节、跨素材、跨模板全局读写，执行全书一致性校验与批量修订。<br>**实现路径**: 强制**最小权限声明 + 操作前自动快照 + 全链路审计留痕 + 一键原子回滚**安全护栏。 |

### 八、多形态内容衍生与多语言出版（46–49）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **46** | **有声书制作与脚本预处理包** | 多音字读音标注、数字/符号/缩写口语化展开、角色音色分配、章节切分，导出 TTS/平台脚本。<br>**实现路径**: 引入中文多音字/韵律标注引擎，输出兼容 **SSML** 及主流平台工程包，可衍生 **EPUB3 Media Overlays**（音文同步）。 |
| **47** | **互动书与富媒体出版** | 嵌入音频、视频、交互动画、随堂测验及分支剧情阅读逻辑。<br>**实现路径**: 基于 EPUB3 脚本扩展与 Web 互动运行时；纸书导出提供静态降级视图（测验转习题、视频转二维码）。 |
| **48** | **漫画与绘本动态化交付** | 静态分镜或绘本页面转化为带运镜、对话框浮现与仿真翻页的动态作品。<br>**实现路径**: 面向 Web 与移动端 H5，基于图层分离与时间轴关键帧配置实现轻量化播放。 |
| **49** | **多语言版本与翻译协同管理** | 多语种版本同步维护、内置翻译记忆库（TM）、跨语种术语强制一致及多语对照排版。<br>**实现路径**: 建立基于段落 ID 对齐的平行语料结构，源语言修订时自动标记目标语言待更新段落。 |

### 九、平台生态市场与读者端数据闭环（50–56）

| 序号 | 功能 | 描述与具体实现路径 |
|---|---|---|
| **50** | **数字资产与能力生态市场** | 模板市场、`Editorial Skills` 市场与素材市场，支持创作者上架分成与 License 自动传播。<br>**实现路径**: 标准化包格式（模板包/Skill 包/素材包）+ 分发计费 + 版权署名自动嵌入版权页。 |
| **51** | **专业出版服务撮合市场** | 对接封面设计、精装排版、人工精校、有声书制作，工具内发单、标准工程交付验收。<br>**实现路径**: 引入需求撮合、担保托管及工程权限临时授予机制。 |
| **52** | **官方质量认证体系** | 为市场模板、Skills 与素材建立审核测试标准并授予官方认证标识。<br>**实现路径**: 自动化兼容性测试套件（跨端渲染矩阵验证）+ 人工审核流程。 |
| **53** | **ISBN、定价与发行管理** | 集中管理 ISBN 号段分配、多渠道定价、促销日历排期及各平台上架状态。<br>**实现路径**: 轻量出版 ERP 模块，深度联动 Channel Profiles 与元数据系统。 |
| **54** | **独立 Web 阅读器与作者/书系主页** | 导出 Web 电子书升级为可部署的在线阅读/试读站点，自动聚合作品、版本与多形态主页。<br>**实现路径**: 静态站点一键托管/自定义域名，内置试读拦截、购买导流与社交分享卡片。 |
| **55** | **读者端数据回流与批注闭环** | 采集停留热区、注释点击率、跳读位置与完读率，书评与公开批注回流作者端。<br>**实现路径（隐私合规）**: 坚持**明确用户授权 + 匿名聚合脱敏**原则，首期依托自有 Web 阅读器闭环。 |
| **56** | **已购读者修订版更新推送** | 发布勘误或增订版后，向已购读者定向推送更新通知与增量补丁。<br>**实现路径**: 串联“版本谱系管理 + 读者端阅读器/发行渠道”实现出版物持续迭代。 |

---

## 4. 40+ 基础精排模板矩阵（Builtin 预载）

* **严肃文学与经典（10 套）**: 企鹅平装极简、岩波新书竖排、古典线装、现代散文留白、译作双语对照、短篇小说集、诗歌专排、剧本/对话体、名家选集、极简白描。
* **历史、人文与学术（10 套）**: 史部考据（重注脚）、社科专著、哲学思辨、书信/日记体、年表/纪事、古籍点校（竖排+纵中横）、双语学术、人物传记、方志档案、论文集。
* **类型小说与轻阅读（12 套）**: 悬疑冷峻、历史演义（章回装饰线）、武侠江湖、东方玄幻、硬科幻、赛博朋克、轻小说（状态栏+插图混排）、都市言情、无限流/系统面板、灵异恐怖（暗黑氛围）、校园青春、奇幻史诗。
* **实用、教材与技术（8+ 套）**: O'Reilly 技术书、编程教程（代码双模式）、教材/教辅（双色+习题框）、童书/绘本（FXL+拼音）、商业财经、杂志/专栏合集（多栏网格）、操作手册/指南、旅行游记/画册。

---

## 5. 开源资产、纹样库与字体预载清单（Built-in + GitHub 同步）

> **加载策略**: `core-builtin` 随安装包内置；`registry-sync` 通过 Asset Registry 从 GitHub / 官方 Open Access API 按需拉取缓存。

### 5.1 纹样库与程序化生成引擎（4+ 库/引擎）
| 名称 | 类型 | 地址 / 仓库 | 协议 | 策略 |
|---|---|---|---|---|
| **chinese-patterns** | 东方传统纹样 SVG (78个) | `https://github.com/enhaopang-dot/chinese-patterns` | MIT | 内置核心 / 全量同步 |
| **chinese-traditional-patterns** | Wényàng 高清纹样 (100+含元数据) | `https://github.com/dososo/chinese-traditional-patterns` | CC BY-NC 4.0 | 按需同步（强制标非商用） |
| **Hero Patterns** | 现代无缝 SVG 几何纹理 | `https://github.com/steveschoger/hero-patterns` | CC BY 4.0 | 内置 |
| **vintageart** | 西洋复古花饰与线稿 | `https://github.com/WelshPixie/vintageart` | CC0 1.0 | 内置 |
| **shan-shui-inf** | 程序化无限水墨山水引擎 | `https://github.com/LingDong-/shan-shui-inf` | MIT | 移植 Rust 内置 |
| **roughr** | Rust 手绘素描/排线渲染引擎 | `https://github.com/orhanbalci/roughr` | Apache-2.0 / MIT | Rust 原生内置 |
| **geo_pattern** | 字符串哈希确定性几何纹样 | `https://github.com/jasonlong/geo_pattern` | MIT | 移植 Rust 内置 |

### 5.2 开源插画、图标与公版博物馆素材库（4+ 库）
| 名称 | 内容 | 地址 / 仓库 | 协议 | 策略 |
|---|---|---|---|---|
| **game-icons** | 奇幻/科幻/网文徽章 SVG (数千枚) | `https://github.com/game-icons/icons` | CC BY 3.0 | 按需同步（版权页自动署名） |
| **Open Peeps** | 手绘人物插画组件库 | `https://github.com/pablostanley/open-peeps` | CC0 1.0 | 按需同步 |
| **The Met Open Access** | 大都会博物馆馆藏 (47万+含中国古画/浮世绘) | `https://github.com/metmuseum/openaccess` | CC0 1.0 | 内置精选索引 + API 拉取 |
| **Cleveland Museum of Art** | 克利夫兰艺术博物馆高清馆藏 | `https://github.com/ClevelandMuseumArt/openaccess` | CC0 1.0 | 内置精选索引 + API 拉取 |
| **Art Institute of Chicago** | 芝加哥艺术学院 (支持 IIIF 裁切) | `https://github.com/art-institute-of-chicago/api-data` | CC0 1.0 | 内置精选索引 + API 拉取 |
| **Smithsonian Open Access** | 史密森尼博物学/动植物版画 (280万+) | `https://github.com/Smithsonian/OpenAccess` | CC0 1.0 | 可选扩展源 |

### 5.3 开源字体库（35 种精选字体，Builtin + GitHub 同步）
* **中文宋体 / 衬线（8 种）**:
  1. 思源宋体 `Noto Serif CJK SC` (`https://github.com/notofonts/noto-cjk`) — *Builtin*
  2. 思源宋体繁 `Noto Serif CJK TC` (`https://github.com/notofonts/noto-cjk`) — *Sync*
  3. 霞鹜新致宋 `LXGW Neo ZhiSong` (`https://github.com/lxgw/LxgwNeoZhiSong`) — *Sync*
  4. 源流明体 `GenRyuMin` (`https://github.com/ButTaiwan/genryumin-font`) — *Sync*
  5. 源样明体 `GenYoMin` (`https://github.com/ButTaiwan/genyog-font`) — *Sync*
  6. 源云明体 `GenWanMin` (`https://github.com/ButTaiwan/genwan-font`) — *Sync*
  7. 汇文明朝体 `Huiwen-Mincho` (`https://github.com/lxgw/HuiwenMincho`) — *Sync*
  8. 朱雀仿宋 `Zhuque Fangsong` (`https://github.com/TrionesType/zhuque`) — *Sync*
* **中文黑体 / 无衬线（6 种）**:
  9. 思源黑体 `Noto Sans CJK SC` (`https://github.com/notofonts/noto-cjk`) — *Builtin*
  10. 霞鹜新晰黑 `LXGW Neo XiHei` (`https://github.com/lxgw/LxgwNeoXiHei`) — *Sync*
  11. 更纱黑体 `Sarasa Gothic` (`https://github.com/be5invis/Sarasa-Gothic`) — *Sync*
  12. 源泉圆体 `GenSenRounded` (`https://github.com/ButTaiwan/gensen-font`) — *Sync*
  13. 源石黑体 `GenSekiGothic` (`https://github.com/ButTaiwan/genseki-font`) — *Sync*
  14. 得意黑 `Smiley Sans` (`https://github.com/atelier-anchor/smiley-sans`) — *Builtin*
* **中文楷体 / 手写 / 书信体（6 种）**:
  15. 霞鹜文楷 `LXGW WenKai` (`https://github.com/lxgw/LxgwWenKai`) — *Builtin*
  16. 霞鹜文楷屏幕版 `LXGW WenKai Screen` (`https://github.com/lxgw/LxgwWenKai-Screen`) — *Sync*
  17. 霞鹜漫黑 `LXGW Marker Gothic` (`https://github.com/lxgw/LxgwMarkerGothic`) — *Sync*
  18. 霞鹜臻楷 `LXGW ZhenKai` (`https://github.com/lxgw/LxgwZhenKai`) — *Sync*
  19. 小赖字体 `Xiaolai SC` (`https://github.com/lxgw/kose-font`) — *Sync*
  20. 悠哉字体 `Yozai Font` (`https://github.com/lxgw/yozai-font`) — *Sync*
* **古典书法 / 标题展示体（4 种）**:
  21. 马善政毛笔 `Ma Shan Zheng` (`https://github.com/google/fonts` -> `ofl/mashanzheng`) — *Sync*
  22. 站酷小薇 `ZCOOL XiaoWei` (`https://github.com/google/fonts` -> `ofl/zcoolxiaowei`) — *Sync*
  23. 龙藏体 `Long Cang` (`https://github.com/google/fonts` -> `ofl/longcang`) — *Sync*
  24. 志莽行书 `Zhi Mang Xing` (`https://github.com/google/fonts` -> `ofl/zhimangxing`) — *Sync*
* **西文出版衬线、无衬线与等宽代码（8 种）**:
  25. `EB Garamond` (`https://github.com/octaviopardo/EBGaramond12`) — *Builtin*
  26. `Source Serif 4` (`https://github.com/adobe-fonts/source-serif`) — *Sync*
  27. `Libre Baskerville` (`https://github.com/impallari/Libre-Baskerville`) — *Sync*
  28. `Inter` (`https://github.com/rsms/inter`) — *Builtin*
  29. `Newsreader` (`https://github.com/productiontype/Newsreader`) — *Sync*
  30. `JetBrains Mono` (`https://github.com/JetBrains/JetBrainsMono`) — *Builtin*
  31. `Fira Code` (`https://github.com/tonsky/FiraCode`) — *Sync*
  32. `Cascadia Code` (`https://github.com/microsoft/cascadia-code`) — *Sync*
* **装饰花边与首字下沉字体（3 种）**:
  33. `IM Fell Flowers` (`https://github.com/google/fonts` -> `ofl/imfellflowers`) — *Builtin*
  34. `Typographer Woodcut Initials` (`https://github.com/google/fonts` 或公版镜像) — *Sync*
  35. `Cinzel` (`https://github.com/NDISCOVER/Cinzel`) — *Sync*

---

## 6. 多 Skills 融入、选配与调试体系 (`abf-skills`)

### 6.1 运行规范
* 纯 Markdown 声明式 `SKILL.md`（YAML Frontmatter + 规则 + Few-shot + JSON Output Schema）。
* 支持热插拔、全局/单书选配、拖拽编排与 **Studio 单步调试沙箱（Playground）**（实时预览 Prompt、上下文切片、Schema 校验、幻觉防火墙拦截原因与 A/B 版本 Diff）。

### 6.2 精选开源 Skills 与规则源适配
* **通用写作、润色与工作流 Skills**:
  1. `anthropics/skills` (`https://github.com/anthropics/skills`)
  2. `obra/superpowers` (`https://github.com/obra/superpowers`)
  3. `ComposioHQ/awesome-claude-skills` (`https://github.com/ComposioHQ/awesome-claude-skills`)
  4. `langgptai/LangGPT` (`https://github.com/langgptai/LangGPT`)
  5. `f/awesome-chatgpt-prompts` (`https://github.com/f/awesome-chatgpt-prompts`)
* **中文精校、排版与出版规范适配**:
  6. `sparanoid/chinese-copywriting-guidelines` (`https://github.com/sparanoid/chinese-copywriting-guidelines`)
  7. `mzlogin/chinese-copywriting-guidelines` (`https://github.com/mzlogin/chinese-copywriting-guidelines`)
  8. `W3C clreq` (`https://github.com/w3c/clreq`)
  9. `BYVoid/OpenCC` (`https://github.com/BYVoid/OpenCC`)
  10. `shibing624/pycorrector` (`https://github.com/shibing624/pycorrector`)
* **内置核心出版 Skills（10 套开箱即用）**:
  `skill-semantic-chapter` / `skill-dialogue-classifier` / `skill-system-panel` / `skill-poetry-detector` / `skill-historical-annotator` / `skill-glossary-extractor` / `skill-anti-piracy-cleaner` / `skill-art-director` / `skill-alt-text-writer` / `skill-de-censorship`。

---

## 7. 分阶段落地路线图（Roadmap）

* **M1 — 确定性核心引擎闭环 (MVP)**: `abf-ingest`（TXT/MD + 存量方言归一化 + Mojibake 修复）→ 双层 `Book IR` → 基础 `Template Bundle`（Safe CSS + 诗/剧/注释解耦）→ 基础 `abf-visual` → `abf-export`（EPUB 3.3 + Typst PDF）+ `Bookfile.toml` + Headless CLI + Benchmark。
* **M2 — 精编工作台、全品类版式与资产体系**: Tauri Studio 核心工作台（可视化大纲编辑、存量导入白盒向导、元数据与版权页面板、命令面板）、40+ 完整品类模板（含童书 FXL/Ruby、教材 Conditional Build、学术 BibTeX/CSL）、多端并排同步预览与纸书对页印前仿真、完整 `abf-visual`（Constraint Layout 封面 + L0–L2 路由 + 个人/团队素材库 + 非破坏性插图批处理 + 宣发衍生）、GitHub 资产与 35 种字体同步 Registry。
* **M3 — 智能精校、BI 诊断、受控代理与交付闭环**: L1–L4 四层精校与修订模式 Diff 台、Entity Graph 术语/人物双向联动、Semantic Diff 版本对比、BI 体检看板与小说结构化分析、`abf-skills` 编排调试沙箱、受控对话式/项目级 Agent、Preflight 兼容矩阵与 EAA 无障碍报告、发行渠道预设、导出快照回滚、样章切片、审阅交付包、CI/CD 流水线与 MCP Server。
* **M4 — 出版社协同、多形态衍生与生态市场**: 书系/丛书管理（Series）、多角色 RBAC 协同、有声书 SSML/Media Overlays、互动书与绘本动态化、多语言 TM 协同、独立 Web 阅读器与作者主页、匿名脱敏数据回流与修订版更新推送、ISBN/定价轻量 ERP、数字资产市场、专业服务撮合与官方质量认证体系。