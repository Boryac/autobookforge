# 本地字体就绪核查与官方来源

先核对项目目录实际有什么。在项目根目录运行：

```powershell
python tools/audit_configured_fonts.py .
```

它只读 `configs/fonts.yaml` 中列出的文件及 `ttf/` 下对应的确切路径；不搜索系统字体、不猜测替代文件，也不下载或安装。报告分别列出配置条目数、声明的不同家族数、在场文件数与体积、从本地字体读取到的实际家族名及摘要。同一字体家族的多个字重不算多个家族；字体集合这里只读首个字面。文件存在但不合法、名称无法读取或超预算时，不计入已观察家族。一次最多查 128 个配置条目，单件最多读取 64 MiB、总计最多 128 MiB；可调低 `--max-inspected-bytes`。这不是安装量、字形覆盖或许可审核。

本次实际检视的项目工作副本中，有 **13 个配置条目、7 个不同的配置家族名**，对应 **0 个本地文件、0 个已观察家族**。没有取得任何字体文件，不能据此称已经准备了 35 个字体家族。

## 按项目获取，不按第三方下载站重命名

| 配置组 | 官方发布与授权说明 | 拿到文件后检查 |
| --- | --- | --- |
| 思源宋体 | Adobe [发布页](https://github.com/adobe-fonts/source-han-serif/releases)、[官方 LICENSE](https://github.com/adobe-fonts/source-han-serif/blob/master/LICENSE.txt) | 核对中国大陆区对应的 CN 文件和 Regular / SemiBold / Bold；这些是字重，不是三个不同家族。不要把其他地区版本直接改名冒充。 |
| 霞鹜文楷及等宽版 | [项目发布页](https://github.com/lxgw/LxgwWenKai/releases)、[官方 OFL](https://github.com/lxgw/LxgwWenKai/blob/main/OFL.txt) | 配置指向 v1.522；分别核对 WenKai / WenKai Mono 与对应字重，不要用 Lite、GB、TC 或 Screen 替换后沿用旧文件名。 |
| 霞鹜新致宋 | [项目发布页](https://github.com/lxgw/LxgwNeoZhiSong/releases)、[官方 IPA Font License 1.0 中文文本](https://github.com/lxgw/LxgwNeoZhiSong/blob/main/LICENSE_CHS.md)、[作者嵌入须知](https://github.com/lxgw/lxgw/blob/main/documents/xizhi_embedding_instructions.md) | **不是 OFL。** 是否允许在拟定条件下将原字体或子集随包分发，需要针对实际版本和交付方式核对上游条款；这项先留在人工审核。 |
| 寒蝉端黑宋 Pro | [项目发布页](https://github.com/Warren2060/ChillDuanHeiSong/releases)、[官方 LICENSE](https://github.com/Warren2060/ChillDuanHeiSong/blob/main/LICENSE) | 配置指向 v1.2 的普通版及 JP 变体；按实际使用语言选择，不把两者当成可互换的字形资源。 |
| 朱雀仿宋 | [TrionesType 发布页](https://github.com/TrionesType/zhuque/releases)、[官方 LICENSE](https://github.com/TrionesType/zhuque/blob/main/LICENSE.txt) | 配置中的 v0.212 被上游标为预览测试版。用于正文之前先做实际缺字、标点和阅读器检查。 |

如要补齐，先选本书实际需要的一个正文原版和一个标题字重，不要为凑数量整库下载。给每个确切文件记录项目链接、发行标签、文件名、SHA-256、版本随附的授权和版权材料，以及人工确认的嵌入/分发范围。若上游版本和既有路径不符，先确认版本与字形，再明确调整对应配置，不能靠重命名掩盖差异。最后重跑本地清点，并对成品用[EPUB 内嵌字体核查](CHECK-EPUB-FONT-INVENTORY.md)检查路径和体积。任何「可读」或摘要匹配都不能代替权利或出版审核。
