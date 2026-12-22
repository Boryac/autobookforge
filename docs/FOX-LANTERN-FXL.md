# 《小狐和灯》两页固定版式示例

这是两页原创合成试例，不是完整绘本或适龄认证。第一页白天在林边找到灯，第二页黄昏提灯过桥；两幅原画、图注、儿童句子和家长共读问句各不相同。图注、儿童区、家长区和「灯笼」注音都是 EPUB 中可读的文字，不烙在图里。

## 本地重现

用项目当前的 Python 环境，从仓库根目录运行。以下命令只创建演示目录和新成品；如果已存在相同文件，请换一个空目录：

```powershell
$env:PYTHONPATH = "src"
New-Item -ItemType Directory D:/fxl-fox
Copy-Item docs/FOX-LANTERN-FXL-PAGES.json D:/fxl-fox/pages.json
python tools/make_chapter_texture.py fox-meadow-lantern D:/fxl-fox/fox-meadow-lantern.png
python tools/make_chapter_texture.py fox-lantern-creek D:/fxl-fox/fox-lantern-creek.png
python -m autobookforge.cli fixed-layout-edition D:/fxl-fox/pages.json -o D:/fxl-fox/fox-lantern-fixed.epub
```

[原生作者清单](FOX-LANTERN-FXL-PAGES.json)锁定两张 900×520 PNG 的准确摘要。图片位置为 672×388，每页为 720×660；三个活文字区域留在插图下方。原生工具核对页界、区域不重叠、正文容量、确切注音位置和图片字节。若重现的图像字节不同，先检查生成器与 Pillow 环境；不要为绕过核验随手替换摘要。新素材须作为作者新版本再核对。

实际结构验证确认两页按「图片 → 图注 → 儿童文字 → 家长共读」排列，保留语义注音和原始图片，目录与 spine 顺序一致。静态核对不是设备翻页、字体、对比度、印刷、权利或适龄验收。[一般固定版式用法](FIXED-LAYOUT-EDITION.md)。


若本地使用的是只有出版引擎、没有 Typer 的验证环境，最后一条也可直接调用等效的原生函数：

```powershell
python -c "from autobookforge.core.fixed_layout_edition import build_fixed_layout_edition; print(build_fixed_layout_edition('D:/fxl-fox/pages.json','D:/fxl-fox/fox-lantern-fixed.epub'))"
```

本地实际同一 EPUB 的两个 720×660 静态校样已分别生成（fox-lantern-fxl-proof-54qdhzbf/review-page-1/css_on.html 和 review-page-2/css_on.html，附样式关闭页及摘要报告）；当前内存限制未启动浏览器，未完成视觉、适龄、实机或出版验收。

## 审图：对照原图与页位，而不是猜渲染效果

合成测试还会摆出两张原图和两张页位示意。示意图用实际 EPUB 内的两个图片成员，标出与打包 CSS 核对过的插图框、图注框、儿童文字框和共读框。它不绘制文字内容，也不预测阅读器表现；按原生 EPUB 复核内容与设备阅读体验。
