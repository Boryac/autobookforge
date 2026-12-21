# 展开封面：本地 PDF 校验

本工具只读取现有 `abf cover-wrap` JSON 和指定的本地、已核验字体。它先用内置封面生成器产生可信 SVG，再用固定的 Typst 0.15.1 离线生成一页矢量 PDF。正常 SVG 导出不变，也不读取系统字体。需要现有 PyMuPDF，不会下载或安装任何内容。

```powershell
python tools/cover-proof/cover_proof.py --abf target/debug/abf.exe --typst <已核验的本地-0.15.1-typst.exe> --font assets/fonts/noto-serif-cjk-tc/NotoSerifTC-Regular.otf --manifest <封面.json> --out <新文件.pdf>
```

有作者已提供的 ISBN-13 时，才附加 `--isbn <号码>`。工具不会生成、分配或核查该 ISBN 的出版归属。正常输出先校验、再以不覆盖的方式创建。失败不会留最终 PDF；检查报告以 JSON 输出到控制台。

- 当前仅验证纯色封底、书脊、封面；含独立图像的封面仍用现有 SVG 工作流，不称已经校验。
- 对固定台湾地区思源宋体子集先查稿件实际字形，后检查 PDF 上的文字、物理尺寸与裁切安全框。不把有限字库当成全繁体字库。
- 有 ISBN 时，从实际 PDF 在 576 DPI 取样，独立解码 EAN-13 黑白单元、保护条、安静区、校验位。软件取样不能保证印张、扫描器、油墨或出版社验收。
- 字体遵循随 staged 字体保留的原版 SIL OFL 1.1 许可，PDF 为视觉几何校样，并非调色、印刷承诺、稿件发放或出版认证。

