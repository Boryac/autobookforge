# 在 Studio 阅读离线规则校对报告

先按[原工具说明](REVIEW-RULE-CORRECTIONS.md)在本地对原始 TXT 运行 inspect。然后在 Studio 打开「查看离线规则校对报告」，主动选择同一份原始 TXT（最多 128 KiB）和它生成的原报告 JSON（最多 256 KiB）。

Studio 独立计算 TXT 原始字节的 SHA-256，并检查报告格式及原文位置。遇到不一致就停止，不试图修复旧报告。报告中标点和编号部分只读；规则建议可选择 1–8 条，每段最多一条，截断报告不可生成提案。规则置信标记不等于统计准确率。Studio 不验证本地规则库或报告生成者的身份。

可复制生成的 PowerShell 命令，在项目根目录（具备 tools/review_rule_corrections.py 及两份原文件）手动运行。Python 再检查原稿、规则库与完整原报告，才会写入新的 selected-rule-proposal.json。命令不会修改原稿或自动确认修订。Studio 不运行命令，也不会把原稿、报告或建议上传到云端。
