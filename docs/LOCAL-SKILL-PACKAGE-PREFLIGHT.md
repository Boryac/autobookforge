# 本地技能包：核对审核时的确切文件

收到候选包后，用独立保管的审阅清单核对，不使用提交者随包提供的自我声明。此步骤检查包的当前字节是否与清单一致；它不执行技能、也不替代既有 `skills-repo validate`、人审或版权核验。

```powershell
python tools/check_skill_package_receipt.py ./candidate ./review-records/expected.json
```

清单使用 UTF-8 JSON：`schema` 为 `autobookforge.skill-package-review.v1`；`name`、`version`、`author`、`license` 为审阅时记录的 `pack.toml` 值；`files` 是以相对路径为键、小写 SHA-256 为值的对象，必须写入 `pack.toml`、`SKILL.md`、`LICENSE`，并写入确实存在的 `schema.json` 和所有 `fixtures/*.json`。字节更换（包括换行修改）、额外文件、缺件、超限及非普通文件会让核对失败。审阅清单上限 16 KiB，每个包成员上限 128 KiB，最多 24 件 fixture。

例如，审阅者可在独立留存的样本上用 `Get-FileHash -Algorithm SHA256 -LiteralPath <文件>` 记录每件文件的摘要。把提交者的摘要和同批提交者文件相互核对，只能检查它们自称一致，不能建立归属、授权或可信来源。

通过后只得到 `matched: true`，以及明确的 `rights_review: not-performed`、`listed: false`。不要用于正在被另一个程序修改的工作目录；这是本地收件检查，不是文件系统沙箱、签名或上架流程。

## Rust 调用方：提交前的原始字节审阅

Rust 的 `abf_skillreg::review_local_intake` 不打开目录；调用方提交已安全读取的完整文件清单、独立保存的审阅清单和当时核对的 UTF-8 来源说明。它对包成员与来源说明逐一重新计算 BLAKE3，再将完全一致的同一批字节交给现有 Rust Schema 与输出防火墙。审阅清单不能由包自行声明，来源说明不能作为命令执行。

原生清单的 `schema` 为 `autobookforge.native-skill-package-review.v1`。身份字段为 `name`、`version`、`author`、`license`，另有 `source_label`、`source_evidence_blake3` 及 `files`。其中 `files` 是形如 `{"name":"pack.toml","blake3":"<64 位小写十六进制摘要>"}` 的条目数组；它与当前提交的完整成员集合必须相等，包括许可证正文。版本只接受稳定的 `MAJOR.MINOR.PATCH`。清单限 16 KiB，来源说明限 64 KiB，单成员限 128 KiB，样例最多 24 件。未知、重名、仅大小写不同、缺失、超限、字节变化以及原生格式校验失败一律暂停审阅。

原生清单与上面的 Python SHA-256 清单不是相同格式。返回匹配并通过静态检查，不代表文件系统读取安全、发行者身份真实、许可有效、技能已经安装/运行或允许上架。没有替调用方获取源文件、安装、执行或发布的副作用。

**尚待修正。** 旧的 Rust `skills-repo review` 命令只模拟审核角色和发布状态，即使输出“已发布”，也不能当成真实发布或审阅证据；它没有接入上面的原始字节入口。
