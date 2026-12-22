# 导出作者翻译记忆 TMX

这是一条**仅供作者本地使用**的命令。它从明确选择的完整原稿 JSON 和已核对的公开译文清单导出翻译对。命令不会自动找稿、生成翻译、读取读者批注或向任何地方发送文件。不要把输出放进试读站或公开 Reader 目录。

```powershell
node tools/web-reader/export-translation-memory.mjs --author-full --input book.json --public-translation translation.json --out author-memory
```

原稿须是 Rust Book IR 或 Studio BookAst，而非 Reader 书库或试读包，并须明确声明原文语种。译文清单使用 [单段或多段公开译文格式](PUBLIC-TRANSLATION.md)，原稿摘要、章号、段号和锚点需要全数匹配。导出段落文字与 Reader 归一化后的原稿及作者译文一致，不包含未选段落、原稿路径、书库记录或私人批注。

- `memory.tmx`：TMX 1.4 UTF-8 XML，按原稿顺序列出核对通过的语言对。译文方向另作自定义属性记录，第三方翻译软件未必展示。
- `receipt.json`：独立核对记录，只含原稿、TMX 的 SHA-256、条数及明确的完整作者范围。摘要不证明作者身份、授权或翻译准确性。

输出目录必须是新目录。命令不覆盖旧文件，也不会把 TMX 或核对记录加入全书包或试读包。
