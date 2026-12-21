---
name: autobookforge-editorial-qa
description: Select, compare and validate premium book layouts, covers and illustrations for AutoBookForge. Produces evidence-based preview or hold decisions against a reproducible offline reference, not publication approvals.
---

# AutoBookForge 编辑视觉质量关

用在精品版式、AI 版式候选、封面或插图生成与验收。先读 [验收与审批](references/acceptance.md)。用户原稿、现有 Studio UI 和本地基础质量不由模型重写。普通排版默认零 LLM。

## 如何工作

1. **锁基准。** 对同一份冻结稿、相同素材许可、相同出口格式，生成已选离线基准。记录稿件、选项、输出指纹，以及选用的章节和压力页。没有真实作品或基准，只有「待验」。
2. **提出候选，不给模型放行权。** 模型只返回已注册结构 ID 和有限版式轴，不执行 CSS、HTML、命令、文件、网络或出版动作。默认给离线结果；响应空、超限、恶意、无合规增益或行为不明时，保留基准。推断出的场景不是作者事实。
3. **先做硬检查。** 比较原文顺序和内容、语言结构、注释、书签、图注、替代文字、合法材料、前后缝合和外联；再查窄屏、关闭样式、大字、灰阶和纸本。任一未通过或缺可靠证据，不能提交为过审。工具可用时执行 `tools/editorial-quality-gate/gate.mjs`，不让候选自己生成批准证据。
4. **同稿看美学。** 同时看章首、正文、对白/引用、插页和脚注。记录候选在哪一项确实优于基准、又没有牺牲哪些地方。换色、加纹样或挪标题不算新风格。出版证据必须来自独立审阅和相应真实阅读端或纸样，不是模型评分。
5. **图像两次确认。** 调用图像模型前，先批准用途、准确模型/渠道、将发送的材料、成本/数量上限及风格要求；批准与任务指纹绑定。出图后核实原件、权利和实际印样，再决定嵌入。模型图片不代替用本地版式排出的书名、作者、版权或 ISBN。批准制作、批准嵌入、批准发布互不替代。

## 只输出可解释的结论

`HOLD`（保留基准，列明确问题）、`PREVIEW`（可看，不称出版级）、`ACCEPTED_FOR_REVIEW`（技术过关且有验收证据，可以进入出版审阅，不自动发布）。提出返工清单、对照证据和剩余限制；证据不足，不给「金牌」或「已验收」标签。

