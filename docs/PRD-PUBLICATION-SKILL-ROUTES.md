# 十个 PRD 命名出版 Skill：本地可执行路线

下表十个名称与 PRD 6.2 一一对应。每个有项目内 Markdown 声明、有限 JSON 输出形状和实际可执行的 Python 校验/提案路线、被核实的本地回归。不是十个 Rust 内置运行时注册，也不是十次真实 LLM 调用。所有候选默认只进入人工复核，原稿不覆写，自动核验不是正式出版审美审批。

| PRD Skill | 真实执行路线 | 边界 |
| --- | --- | --- |
| [skill-semantic-chapter](../skills/examples/skill-semantic-chapter/SKILL.md) | [精确原生分章核对](VET-AUTHOR-STRUCTURE-SKILLS.md) | 只核对现有章题、物理行及原生正文，不生成标题 |
| [skill-dialogue-classifier](../skills/examples/skill-dialogue-classifier/SKILL.md) | [作者精确对白清单 dry-run](VET-AUTHOR-STRUCTURE-SKILLS.md) | 不推断普通引号，不改写对白 |
| [skill-system-panel](../skills/examples/skill-system-panel/SKILL.md) | [原生作者系统面板](AUTHORED-SYSTEM-PANEL.md)与[候选核对](VET-AUTHOR-STRUCTURE-SKILLS.md) | 原文已存在才选，不生成系统数值、动画 |
| [skill-poetry-detector](../skills/examples/skill-poetry-detector/SKILL.md) | [原生诗行 dry-run](VET-AUTHOR-STRUCTURE-SKILLS.md) | 保留作者行/节，不能自动生成诗 |
| [skill-historical-annotator](../skills/examples/skill-historical-annotator/SKILL.md) | [作者注释清单 dry-run](VET-AUTHOR-STRUCTURE-SKILLS.md) | 不核证历史事实，不补引文 |
| [skill-glossary-extractor](../skills/examples/skill-glossary-extractor/SKILL.md) | [作者术语及引用 dry-run](VET-AUTHOR-STRUCTURE-SKILLS.md) | 不推断词义、人物与关系 |
| [skill-anti-piracy-cleaner](../skills/examples/skill-anti-piracy-cleaner/SKILL.md) | [确切可疑行复核](PRD-ART-AND-AD-SKILLS.md) | 只报告，保护署名版权，不自动删除 |
| [skill-art-director](../skills/examples/skill-art-director/SKILL.md) | [完整策略的真实基线/候选证据门](PRD-ART-AND-AD-SKILLS.md) | 不生成任意 CSS/素材，不虚构评分 |
| [skill-alt-text-writer](../skills/examples/skill-alt-text-writer/SKILL.md) | [精确作者替代文字选择与后续接受](../skills/examples/skill-alt-text-writer/SKILL.md) | 只能选择给定描述；核对 PNG、证据和范围，另需人工批准 |
| [skill-de-censorship](../skills/examples/skill-de-censorship/SKILL.md) | [作者提供底本的确切恢复提案](PROPOSE-SOURCE-RESTORATION.md) | 仅相同上下文与来源字句，不猜测缺失文本 |

优先使用默认无模型的确定性路线；如果选用模型，其输出仅作为受限选择并进行实际本地核对。底层 Rust 当前三套内置技能未在本轮重构为这十套；Studio 真实模型单步调试、权限、热插拔、跨会话编排及原生构建验收仍待。不得因为有十个声明和可运行 Python 验证工具就标记完整 PRD 6.1–6.2 完成。
