# 本地分角色审阅：保留接受依据

完成[离线分角色审阅](LOCAL-ROLE-REVIEW.md)且作者确认后，可额外要求归档该决定的确切摘要。普通 `accept` 不变，仍生成原来的两件式 EPUB 归档。新选项创建独立的两件式审计 ZIP，不上传也不发布。

```powershell
python tools/local_role_review.py accept book.epub role-round/round.json owner-decision.json audited.zip --round-sha256 <独立保留的回合摘要> --audit-bundle
python tools/local_role_review.py inspect-audit audited.zip --audit-sha256 <归档时独立保留的archive.audit_sha256>
```

ZIP 仅含字节未改动的 `book.epub` 与 `role-audit.json`。后者记录 EPUB、回合、审阅结果、作者决定，以及各声明角色回复的 SHA-256；不收录回复的内容、真实身份或邮箱。单独保留生成时的 `archive.audit_sha256`；不要用可疑 ZIP 内的数据自行计算「可信」摘要。

检查时用独立摘要确认审计元数据，核对 ZIP 内 EPUB 的确切字节和基本结构。若要回溯、重算原决定，仍须保留原始审阅目录及作者决定。这不是签名、账户权限、正式审批、版权确认或出版认证；`publication_approved` 和 `reviewer_identity_verified` 始终为 `false`。
