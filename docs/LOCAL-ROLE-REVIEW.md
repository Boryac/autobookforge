# 本地多角色编辑复核

此工具是明确角色分工的 **离线工作流**，不是账号、角色权限服务器、电子签名或多人实时协作。它要求同一 EPUB 的三个必需角色专用复核请求（编辑、精校、视觉），可再加无障碍和交付角色。每个请求有独立随机 ID，不能拿同一份其他角色的答复来冒充本角色完成。保留独立回合摘要和每个文件摘要。

```powershell
python tools/local_role_review.py prepare book.epub role-round --sha256 <EPUB的精确摘要> --role editorial --role proofreading --role visual
```

新目录中的 request-ROLE.json 是只用于该角色的既有 EPUB 审阅卡。用户自行向已授权的实际人员分享确切成品及对应请求（工具不自动联系或分享）。将收到的对应现有回复卡分别保存成 response-ROLE.json，不改变 round.json；准备结束时报告的 round_sha256 须另行保留。

```powershell
python tools/local_role_review.py inspect book.epub role-round/round.json --round-sha256 <单独保留的回合摘要>
```

每个角色的请求、确切当前 EPUB 和回复的回合 ID/摘要必须匹配。缺失、过期、错角色、无法审核或建议修改都会暂停；完整无问题的建议只进入 ready_for_owner_review，仍非出版批准。报告不包含原稿、回复文件名、真实人员身份、在线数据或自动发布动作。作者需要单独确认最终样书、版权和发行事项；该功能不是完整 PRD RBAC/出版社协同系统。

## 作者另行接受（仅本地归档）

当全部角色的独立当前回复均无未决问题时，仍须作者另行给出 JSON 决定。inspect 输出对象按排序键、ASCII JSON、两空格缩进、末尾 LF 编码后的 SHA-256 需准确写入 review_sha256（可从 Python 导入本地模块的 encode 函数计算）。决定字段为 schema=autobookforge.local-role-owner-decision.v1、decision=accept、round_sha256、epub_sha256、review_sha256。Veto、缺少角色回复、当前回复/成品改变或无法核实均不归档。

```powershell
python tools/local_role_review.py accept book.epub role-round/round.json owner-decision.json candidate.zip --round-sha256 <独立回合摘要>
```

独立真实 EPUB 摘要再次核对后才会另存标准本地归档 ZIP。不会对外推送、修改原稿或旧版，不代表真实人员身份认证、市场发行、合规或出版批准。

## Start the same offline round from a Web export

After checking the completed EPUB's fingerprint, open **分角色离线审阅**. Keep the three required declared roles (editorial, proofreading, and visual) and optionally add accessibility and delivery. Generate the round and review its SHA-256, then explicitly download the ZIP. The Web page rechecks the current EPUB before offering the download. Nothing is sent to reviewers or stored as a server-side assignment.

The ZIP contains only the standard `round.json` and `request-<role>.json` files, plus `round-sha256.txt` as a convenience. Retain the displayed pin separately. Unpack into a fresh folder, share each corresponding request JSON and the exact EPUB manually, and place the resulting response JSON beside the manifest with the expected `response-<role>.json` name. Use the same local inspection/owner acceptance flow above. This is a declared workflow role, not identity, authority, archival approval, or publication.
