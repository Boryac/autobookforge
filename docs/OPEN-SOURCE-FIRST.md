# 工程复用原则（Open Source First）

这是 AutoBookForge 的持续开发约定。复杂功能不以自行实现为默认，不因语言不同重写成熟能力。保留 Rust Workspace、Book IR/Overlay、Bookfile、Tauri Studio，以及已验证的 Python 工具，明确可替换边界。

## 实施门槛

1. **先复用现有项目**：检查源码、现有依赖、测试、接口与交付台账，找实际缺口。
2. **比较上游方案**：复杂核心功能优先比较 2–5 个代表项目；优先 GitHub/GitLab/Gitee、官方包生态、规范和上游文档。核对版本/提交、维护状态、真实能力和兼容性，不用 Star 或 README 替代运行。
3. **按需求选择接入层**：现有能力 → 小型成熟依赖 → Adapter/CLI/FFI/IPC → 组合成熟组件 → 合法规则/数据复用 → Fork → 针对缺口自研。避免为小功能引入大型框架。
4. **安全与许可**：独立确认代码、字体、图片、模型、规则的实际许可及分发义务；明确来源、版本、摘要、引用范围。供应链输入按不可信数据处理，不自动运行远程脚本、不发送源稿或私密凭据、不隐式激活社区规则。
5. **可恢复交付**：保留原稿、明确选用、版本固定、异常回退、离线可用；第三方实现与核心解耦。以真实入口、输入样本、恶意/边界输入、兼容性、性能、回归和许可证据验收。
6. **真实台账**：记录采用/拒绝的候选与理由、上游地址、版本/摘要、许可证、复用范围、执行的测试、已知缺口。没有证据不声称出版、合规、真实设备或线上服务已经完成。

当前专项：[文本清洗 P0 验收](TEXT-CLEANING-P0-ACCEPTANCE.md)、[Legado 兼容研究](LEGADO-PURIFICATION-COMPATIBILITY.md)、[规则盘点与隔离](COMMUNITY-CLEANUP-RULE-PREFLIGHT.md)、[开放素材来源](OPEN-ASSET-SOURCES.md)、[馆藏图像](MUSEUM-INK-INTAKE.md)、[CC0 纸纹](AMBIENTCG-PAPER-INTAKE.md)。原版 PRD 和[56 项交付核对](PRD-V2-STATUS-AUDIT.md)继续作为总验收入口。

P0 已有独立 [中文归一/编码方案取舍](CHINESE-TXT-CLEANUP-OPTIONS.md) 与 [真实公开原文对照](CHINESE-TXT-REAL-CORPUS-BASELINE.md)。Unicode/encoding_rs/标准库的具体复用、拒绝未经审核的 Legado Java/JS 规则、公开原文的仅限本地验证均在相应文档保留版本/证据。真正确认的源素材保留摘要和授权边界，不将网页可访问当作再分发许可。
