# 手动取得社区规则候选，不启用

只在你明确运行命令时联网。允许两个已核查的公开入口：`tickmao` 的 [purify.json](https://raw.githubusercontent.com/tickmao/Novel/master/rules/legado/purify.json)，以及 `aoaostar` 的 [3f067eb2.json](https://legado.aoaostar.com/sources/3f067eb2.json)。可选择 `live`，或通过 `--version` 指定同一项目及文件路径下的完整提交 ID。不能输入任意网址；不跟随跳转、不传登录或 Cookie、不走配置代理，传输上限 1 MiB、独立进程时限 8 秒。

```powershell
python tools/fetch_community_cleanup_candidate.py tickmao incoming.json --version <完整提交ID> --sha256 <独立取得的小写SHA-256>
python tools/fetch_community_cleanup_candidate.py tickmao repeated.json --version <同一完整提交ID> --version-receipt retained-receipt.json
```

正文写入一个全新的本地候选 JSON，标准输出包含 `version_receipt` 和不含规则表达式的只读盘点。需要留存时，单独保管输出里的 `version_receipt` 对象。收据只能重取同一来源、同一版本、同一字节；选择新规则必须另行核对并指定新 SHA-256。网址即使仍是 `live`，字节改变也会拒绝存档，不会视为默许升级。

这两个规则集合的内容权利未独立核实，不应以同步仓库的授权推定规则内容可再分发。候选尚无可用的权利声明，始终不激活；另备来源/许可声明后，依次走[离线预检](COMMUNITY-CLEANUP-RULE-PREFLIGHT.md)、[对比/回退](LOCAL-COMMUNITY-RULE-VERSIONS.md)及人工选行。没有自动同步或后台定时。未把第三方规则内容随工具附带。
