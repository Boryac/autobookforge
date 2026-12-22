# 查看本地阅读活动汇总

先按原流程汇总读者明确分享的报告。增加 `--with-catalog-binding` 后，汇总会保留生成时核对过的书库摘要；不加该选项的旧汇总不能用来生成下方的 HTML。不要把原始读者报告交给 HTML 工具：它只接收已脱敏并绑定版本的单个汇总文件。

```powershell
node tools/web-reader/aggregate-reading.mjs --catalog trial-reader/catalog.json --report report-a.json --report report-b.json --with-catalog-binding --out bound-aggregate.json
node tools/web-reader/render-reading-aggregate.mjs --catalog trial-reader/catalog.json --aggregate bound-aggregate.json --out local-report.html
```

打开新的本地 HTML。只有达到报告份数门槛的章节指标会显示计数；缺失的指标写作「未公开」，不补零，也不计算可以反推缺失格的总计。章节没有任何可公开指标就不会列出。每份报告的单项贡献上限为 100。汇总时先校验全部字段，再将单项次数截到 100，并忽略全零章节行；有效贡献相同的报告只计一份。门槛按可区分的有效贡献计算，不代表独立读者人数。

工具核对绑定的确切书库字节及作品／版本／章节范围，不证明报告来源、真实性或作者身份。不显示原稿、私人批注、原始报告内容、文件路径或账号信息，不追踪活动、不覆盖旧 HTML，也不上传。

单份输入报告仍限 250 个章节行；多份报告的结果可覆盖所选精确书库的完整单一版本，最多 1,000 章。HTML 转换只读取不超过 512 KiB 的汇总，拒绝不在该版本的章节或重复章节。这不会放宽原报告大小、计数裁剪或公开门槛。
