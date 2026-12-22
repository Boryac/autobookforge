# 译读：原文主栏与译文伴读栏

为需要逐段比对的双语书籍设计。宽横屏上，章题横贯版心，普通说明文字走较窄的单栏；每对已核对的原文与译文使用较宽的原文主栏和稍窄的伴读栏，并排齐首行。不同于把连续文章拆成两栏，每对段落始终是一个对照单元。原文是从左往右时从左开始；从右往左时从右开始。原文和译文各自保留原语言标签与阅读方向。

窄屏、不支持网格或打印时，按原文、译文顺序叠放。原文和译文是作者给出的书稿，不自动翻译，也不把段落换到别处。关闭样式时，没有主辅栏，但原文、译文和普通正文的顺序不变。

将下文保存为 UTF-8 的 study.txt：

```text
第一章 一封旧信

我们先取出信纸，再核对两种语言的对应段落。

旧信没有署名。

لم تحمل الرسالة توقيعًا.

请保留原信单独存档，不要修改两段原文。

第二章 岸边的灯

下面一句记录了小船靠岸时的景象。

أضاء المصباح عند وصول القارب.

小船靠岸时，灯亮了。

记下原句后，抄写员把书稿收起。
```

把对应清单保存为 pairs.json：

```json
{"pairs":[
  {"chapter_index":0,"source":"旧信没有署名。","translation":"لم تحمل الرسالة توقيعًا.","source_lang":"zh-Hans","translation_lang":"ar","source_dir":"ltr","translation_dir":"rtl"},
  {"chapter_index":1,"source":"أضاء المصباح عند وصول القارب.","translation":"小船靠岸时，灯亮了。","source_lang":"ar","translation_lang":"zh-Hans","source_dir":"rtl","translation_dir":"ltr"}
]}
```

```powershell
autobookforge convert study.txt --format epub --style parallelfolio --parallel-text pairs.json --correct-level 0 --no-cover --font-embed none -o ./study-output
```

可用中文别名 `译读`。要求沿用[作者指定的双语清单](AUTHORED-PARALLEL-TEXT.md)。候选已核对真实 EPUB 中两种方向、原文和目录；尚未在目标阅读器、放大字、窄屏实际渲染、混合字体或纸书跨页上验收。此样式不模拟纸质书左右对页，也不计作已核准的出版级模板。
