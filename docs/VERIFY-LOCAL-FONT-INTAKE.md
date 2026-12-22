# 核验一件已备好的本地字体

这是[35 个字体候选](FONT-ACQUISITION-PLAN.md)与[项目字体清点](AUDIT-CONFIGURED-FONTS.md)之间的一步。它不获取字体，也不修改工程：只核对一件你已经持有的字体和单独留存的来源记录。

把 `face.otf`、`source-record.json` 和 `intake.json` 放在同一个本地目录。来源记录填写：
- `schema`：`autobookforge.local-font-source-evidence.v1`。
- `family`：候选清单的准确家族名；`font_sha256`：该字体的确切小写 SHA-256。
- `source_url`、`license_url`：清单中该项的两个准确链接。`release_label` 写发行标签或提交；`release_url` 填清单认可的官方 GitHub 仓库中具体发布标签页面，或带完整 40 位 SHA 的提交页面。不允许用 `main`、`latest` 或第三方下载站替代。
- 正式留档时另存原始发行包随附的版权与授权文件；来源记录本身不是授权。

在 `intake.json` 写入：

```json
{
  "schema": "autobookforge.local-font-intake.v1",
  "family": "Source Han Serif CN",
  "font": "face.otf",
  "expected_font_sha256": "填入确切的 64 位小写摘要",
  "evidence": "source-record.json",
  "evidence_sha256": "另算来源记录文件的确切摘要",
  "coverage_sample": "正标题和实际生僻字"
}
```

```powershell
python tools/verify_local_font_intake.py .\font-review\intake.json
```

- 逐件检查文件头、字节数、摘要和字体内部第一个字面的家族名。家族名与清单不完全相同时保持 `HOLD`，即使文件名看起来正确也不推定是别名。
- `coverage_sample` 可省略。环境已有 FontTools 时，核对该样句的非空白字符是否有 Unicode 映射；缺字会列出码点。未安装则标明无法检查，不会安装依赖，也不从替代字符猜测覆盖。这一步不是字形成形、排版、阅读器或授权验收。
- `LOCAL-FILE-VERIFIED` 仅表示在这台电脑上找到与所填证据、摘要和家族名一致的单个文件。工具不访问网络核实发布页或签名，不复制、安装、改名或登记字体，不把某项自动计入已备齐家族数。需要纳入项目时，先由人工确认使用与嵌入范围，再按配置路径另行安排并重跑[项目字体清点](AUDIT-CONFIGURED-FONTS.md)。
