# 学术与教学用字：可选离线核验

这些角色只登记**用法和验证样本**，不改 `configs/fonts.yaml`、模板默认值、系统字体或发布包；当前本地核验素材为 8/35（包含台湾地区官方子集）。

| 角色 | 字体与官方版本 | 使用范围 |
|---|---|---|
| 学术正文与注释（简体中文） | [Noto Serif CJK SC 2.003](https://github.com/notofonts/noto-cjk/releases/tag/Serif2.003) | 正文、注释、页码、少量希腊符号与常见中文标点 |
| 教学示例（简体中文） | [LXGW WenKai Regular 1.511](https://github.com/lxgw/LxgwWenKai/commit/ead4f5c9853607f30497f73382288ed2018daf13) | 短例句、提示与观察记录，不替换全书正文 |
| 台湾繁体阅读 | [Noto Serif TC Regular 2.003](https://github.com/notofonts/noto-cjk/releases/tag/Serif2.003) | 台湾地区静态区域子集，用于明确选择该地区字形的文稿；不等同于全 CJK 字库或自动 EPUB 嵌入 |

原版文件、上游固定修订号、许可证及 SHA-256 继续由 `assets/fonts/staged-manifest.json` 管理。登记的字体均使用 [SIL OFL 1.1](https://openfontlicense.org/open-font-license-official-text/)。字体不得单独出售；分发字体文件时一并保留其版权声明和完整许可，且须遵守衍生版本保留字体名称等要求。用字体制作的文档不会因此转为 OFL。

```powershell
node tools/font-registry/test.mjs
python tools/font-registry/audit-verified-roles.py
```

角色核验需要现有 Node.js 与可导入 `pymupdf` 的 Python；不会安装软件、连接网络或读取系统字体。工具先复用字节/许可证验证器，再对每套固定样本查字，不允许回退。当前 MuPDF 无法读取 Inter WOFF2，故仅验证其本地字节及许可证，不标记为字形覆盖通过。不同文本须重新核查；有限样本不能证明全部简繁字、组合字、任意公式、EPUB 阅读器兼容或可交付印刷质量。

可独立使用 Typst 进行 PDF 实样核验：只向进程提供所选 staged 字体目录，且同时使用 `--ignore-system-fonts --ignore-embedded-fonts`。检查各页能提取原文、有对应嵌入字体子集、且没有意外回退。请勿把字形覆盖检查等同于 PDF 或 EPUB 自动嵌入验证。


