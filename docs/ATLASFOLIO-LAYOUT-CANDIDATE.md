# 图鉴 Atlasfolio｜图版读物候选

面向画册式散文、素材图鉴和有细致图注的非虚构作品。宽屏给原创图片独立的 3:1 图版/图注区域，作者的原始图注和署名在右侧自然折行；正文在下方保持独立阅读宽度。窄屏和关闭样式时保留原始顺序：章题、完整图、原图注、正文。不是把图片切出比例，也不是用写死文字替代真实署名。

```powershell
autobookforge convert book.txt --format epub --style atlasfolio --inline-figure opener.json --correct-level 0 --no-llm -o ./atlas-proof
```

别名 `图鉴`。作者明确提供[章首插图声明](CHAPTER-OPENER-FIGURE.md)、确切来源/署名和使用范围。此样式在当前 Python EPUB 中是候选，不注册到 Tauri 独立原生模板。

实际 EPUB 已验证图版前后原文、图注、图片字节与文艺基础样式一致；本机资源保护下暂不进行额外浏览器渲染，尚无专用阅读器、大字、实物打样或正式编辑签收。该候选不计为已经核准的出版级整书样式。