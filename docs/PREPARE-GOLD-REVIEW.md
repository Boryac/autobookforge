# 一次运行离线精校检查包

从同一份原作者 TXT 同时收集已有的七类确定性精校证据，不需要 LLM，也不需要上传、覆盖原文或自动修改。适合先检查，再逐条审阅、明确批准修改，最后重新跑当前稿件。报告绝不代表出版批准或文学质量评价。

    python tools/prepare_gold_review.py manuscript.txt review.json

默认检查配对标点、明确结构编号、异常章长、现有本地规则建议、保守清理前后对照。可选作者提供的严格章节范围与术语表：

    python tools/prepare_gold_review.py manuscript.txt review.json --repeat-scope scope.json --lexicon terms.json

范围与词表沿用原工具的 JSON 约束；重复段落范围必须绑定当前原稿精确 SHA-256。拒绝陈旧或不合规的明确 sidecar，不会偷偷退回不检查。以 0 起始的 Unicode 码位定位，以 UTF-8 BOM 之后的原文为基准。报告保留各原生检查结果，不拼接或猜测修改内容。输入总限 4 MiB，独立规则检查限 128 KiB，清理对照限 512 KiB 和现有行数限制；巨大稿件仍会对支持的项目进行检查，并标出未评估项目。报告总限 2 MiB。

状态含义：collected 表示收集到检查结果；not_assessed 表示没有可用检查范围或触发预算/拒绝；not_requested 表示作者未给可选检查资料。coverage_holds 表示未评估、截断、未列出建议或未核实的部分。即使没有发现，也不是精校通过。人工需要考虑作者语气、引文、精确上下文、意图和出版规范。

报告是本地私有资料；它可能含有限的原句/建议、术语和原文摘要。不要无授权共享。示例和精校模块均为本地确定性路线，不声称模型或真实编辑已审查。
