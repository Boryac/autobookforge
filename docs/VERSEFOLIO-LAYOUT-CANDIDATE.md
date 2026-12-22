# 诗笺 Versefolio｜诗集候选

适合有明确原文分行和诗节的书稿。章题是居中开场；真实诗节使用独立、窄于正文的上下细线阅读区，保留原有分行、顺序及长诗行续行缩进，不为了对称强行截断诗句。普通题记、后记依旧是原稿正文。窄屏折行、宽屏居中的阅读面由 CSS 控制；关样式仍按原始 BR 与诗句顺序阅读。

```powershell
autobookforge convert poems.txt --format epub --style versefolio --authored-verse verse.json --correct-level 0 --no-llm -o ./verse-proof
```

`verse.json` 按 [真实作者诗行与诗节清单](AUTHORED-VERSE.md) 明示原文。此样式不推断诗句或自动修正文言诗，不是已通过出版验收的整书模板。Python CLI 候选，Rust/Tauri Studio 不会自动获得此样式；完整纸书诗集、竖排、实际设备和大字验收待完成。

## 实际样书静态验证

真实合成诗稿两节六行（含一条长行）和前后普通正文，候选 EPUB SHA-256 `82be6250febe7c7fb1f7f7bd0fbee9b21c2f0468e8e7d1350933793fc8e43fe0`。与文艺基础样式相同的章内 XHTML、可核对阅读顺序及段落语义；CSS 仅改变视觉布局。第 2 个 spine 位置在 Chromium 的 320/778 px × CSS 开关四个情形均横向溢出 0 px、9/9 抽样文本节点可见。实际视觉复看中，长诗行续行有缩进、节间留白、前后正文在独立阅读面。真实设备、字体放大、印刷和编辑审核仍待验证。
