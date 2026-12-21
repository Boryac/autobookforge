# 本地漫画分镜编辑器（#07 原型）

独立编辑器，不访问 Studio、出版流水线、私人素材或外部服务。启动一册两页虚构样稿。当前标签页内修改，不自动保存；主动导出才下载 JSON，导入需确认替换。

```powershell
python -m http.server 8766 --bind 127.0.0.1 --directory web/comics
```

访问 `http://127.0.0.1:8766/`。页面操作：

1. 用「添加页」在当前页之后插入独立页面；选择页名打开，或使用上一页、下一页。可键盘操作各页选择/上移/下移按钮。删除会提示确认，至少保留一页。
2. 每页的分镜与台词独立。可以用矩形起稿、依序点选多边形顶点、或逐行填写 0–100 网格坐标。多边形不能自交。对话框使用 x,y,宽,高；台词只当作纯文字。
3. 每一页可选左到右或右到左。「按方向排列」先按每 10 格的垂直阅读带，再按带内横向顺序；分镜可以继续手动上移或下移调整。预览可用页序导航切换以及读取当前页的分镜顺序和台词。
4. 支持导入旧 `version: 1` 单页（包为一个稳定 ID 页面）；新导出为 `version: 2`，包含书名、默认阅读方向、带稳定 ID 的页序和每页旧格式的独立分镜数据。重排不会改变页 ID、分镜几何或台词。当前最多 48 页、600 分镜，JSON 上限 1 MB。

```powershell
node --test web/comics/page.test.mjs web/comics/book.test.mjs web/comics/comicReaderExport.test.mjs
```

尚无图层素材管理、固定版式 EPUB/PDF 生产导出、动画及主出版入口联动；不是 PRD #07 的完整生产交付。


## 导出离线漫画阅读页

在编辑器点「导出离线阅读 HTML」，下载独立 `abf-comic-reader.html`。下载后可在浏览器直接打开，无需启动本地服务器。它包含所有已保存页面、SVG 分镜轮廓、相对坐标对话框、可折叠台词、目录及上一页/下一页链接；页序与编辑器一致。网页禁止脚本和外部资源，仅提供显示与书内跳转。需要继续编辑请另存 JSON，HTML 不能作为项目导回。

此阅读件不包含自动运镜、动画、私人素材、外部字体链接或发布到平台。打印样式按页展开所有页面，实际纸质效果受浏览器和打印设置影响。
### Printable local transcript

Use **导出可打印文字版** for a separate offline HTML file: pages, panels and dialogue are listed in authored order, with native headings and nested numbered lists. No artwork, geometry, scripts or remote assets are needed. The text is available without JavaScript or author styles. Use the browser's print command; this is not a print-device or accessibility certification. The existing illustrated HTML and editable JSON exports are unchanged.
