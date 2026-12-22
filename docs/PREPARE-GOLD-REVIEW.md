# 一次运行离线精校检查包

从同一份原作者 TXT 同时收集已有的七类确定性精校证据，不需要 LLM，也不需要上传、覆盖原文或自动修改。适合先检查，再逐条审阅、明确批准修改，最后重新跑当前稿件。报告绝不代表出版批准或文学质量评价。

    python tools/prepare_gold_review.py manuscript.txt review.json

默认检查配对标点、明确结构编号、异常章长、现有本地规则建议、保守清理前后对照。可选作者提供的严格章节范围与术语表：

    python tools/prepare_gold_review.py manuscript.txt review.json --repeat-scope scope.json --lexicon terms.json

范围与词表沿用原工具的 JSON 约束；重复段落范围必须绑定当前原稿精确 SHA-256。拒绝陈旧或不合规的明确 sidecar，不会偷偷退回不检查。以 0 起始的 Unicode 码位定位，以 UTF-8 BOM 之后的原文为基准。报告保留各原生检查结果，不拼接或猜测修改内容。输入总限 4 MiB，独立规则检查限 128 KiB，清理对照限 512 KiB 和现有行数限制；巨大稿件仍会对支持的项目进行检查，并标出未评估项目。报告总限 2 MiB。

状态含义：collected 表示收集到检查结果；not_assessed 表示没有可用检查范围或触发预算/拒绝；not_requested 表示作者未给可选检查资料。coverage_holds 表示未评估、截断、未列出建议或未核实的部分。即使没有发现，也不是精校通过。人工需要考虑作者语气、引文、精确上下文、意图和出版规范。

报告是本地私有资料；它可能含有限的原句/建议、术语和原文摘要。不要无授权共享。示例和精校模块均为本地确定性路线，不声称模型或真实编辑已审查。

## 从报告选择明确编辑建议

人工确认报告中的候选 ID 后，使用相同原稿、原报告和相同可选检查输入生成尚未批准的提案：

    python tools/prepare_gold_review.py manuscript.txt proposal.json --packet review.json --rule-id rule-12-16 --repeat-scope scope.json --lexicon terms.json

这里的 ID 仅示例；从自己的实际报告选择 1–8 个不同 ID。命令重新计算精确报告并核对字节；原稿、规则、范围、词表或报告发生变化即拒绝。复用已有原文替换提案的规则、位置和唯一性核对；仅生成新 JSON，不执行修改。只有作者再按 editorial_proposal.py 的明确批准步骤生成新版本，内容才会改变。后续应对新稿重新检查，不直接以旧报告批准新版。

实际合成三章样本：原稿 SHA-256 2801803a784c2d30f8d1378a2ba0a501a224080f7b17af8f2dd2aef09aa218c3，确认 7 项 collected（一条规则建议、一项重复段落、一项术语、一项未配对标点，其余也是独立报告）。精确选择 rule-8-12 后另存提案，再明确批准该合成稿的新版本，实际生成 EPUB SHA-256 c7399d5a6fa5123297f3432eb5cfb59cf83ffbab6b2ac8063f3a63a1dc1f30a2；原稿字节不变、修订仅一次替换、结构自检通过，不引入虚假出版者。此验证不是人工出版批准。
