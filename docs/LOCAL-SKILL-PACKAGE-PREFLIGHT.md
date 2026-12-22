# 本地技能包：核对审核时的确切文件

收到候选包后，用独立保管的审阅清单核对，不使用提交者随包提供的自我声明。此步骤检查包的当前字节是否与清单一致；它不执行技能、也不替代既有 `skills-repo validate`、人审或版权核验。

```powershell
python tools/check_skill_package_receipt.py ./candidate ./review-records/expected.json
```

清单使用 UTF-8 JSON：`schema` 为 `autobookforge.skill-package-review.v1`；`name`、`version`、`author`、`license` 为审阅时记录的 `pack.toml` 值；`files` 是以相对路径为键、小写 SHA-256 为值的对象，必须写入 `pack.toml`、`SKILL.md`、`LICENSE`，并写入确实存在的 `schema.json` 和所有 `fixtures/*.json`。字节更换（包括换行修改）、额外文件、缺件、超限及非普通文件会让核对失败。审阅清单上限 16 KiB，每个包成员上限 128 KiB，最多 24 件 fixture。

例如，审阅者可在独立留存的样本上用 `Get-FileHash -Algorithm SHA256 -LiteralPath <文件>` 记录每件文件的摘要。把提交者的摘要和同批提交者文件相互核对，只能检查它们自称一致，不能建立归属、授权或可信来源。

通过后只得到 `matched: true`，以及明确的 `rights_review: not-performed`、`listed: false`。不要用于正在被另一个程序修改的工作目录；这是本地收件检查，不是文件系统沙箱、签名或上架流程。
