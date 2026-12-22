# 诗注：诗节对读与章末校注

为需要并读诗节、同时保留版本说明的选本设计。横排宽屏从左到右并置完整诗节，第二组另起一行；末尾未成对的诗节占整行。正文使用较窄的读栏，章末校注横贯整个版心，以细线隔开，不混入诗节网格。窄屏、竖排、打印及无 CSS 环境保持原序单列，不把长行截成两句。

```powershell
autobookforge convert poems.txt --format epub --style annotatedverse --authored-verse verse.json --scholarly-note note.json --correct-level 0 --no-llm -o ./verse-proof
```

诗节用[原文行和诗节清单](AUTHORED-VERSE.md)精确指定；[校注](AUTHORED-SCHOLARLY-NOTE.md)绑定普通正文段，不绑定已被结构化诗节占用的行。注号、回跳、诗句和原有阅读顺序不因版式而改变。

这是 Python 原生 EPUB 候选，不是出版认证。回归测试对同一书稿生成候选版和诗页版，核对 XHTML、目录、三组诗节、原始硬换行和双向注释链接；静态样式断言不代替真实阅读器、印样或编辑审图。

## Web 本地工作台

选择「诗注」，分别上传作者指定的诗行和章节尾注 JSON（每份 16 KiB 上限）。两份清单都有时可检查原稿选段；只有生产管线通过两个选段才会显示「诗行与章节尾注均已核对」。替换原稿、清单或设置会清除这条结果。检查不导出；转换由你手动开始，并再次核对选段。
