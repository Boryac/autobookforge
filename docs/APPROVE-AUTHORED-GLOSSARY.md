# 人工核准作者术语表，再另存 EPUB

[作者术语审阅技能包](../skills/examples/author-glossary-review/SKILL.md) 只整理手工提供的术语、释义和原稿锚点，不提取陌生词，不写释义，不修改书稿。它是以本地技能注册包约定组织的候选，不是原生已注册技能；本轮验证的是本地字段及伴随工具。

先确定可复核的 UTF-8 原稿 `manuscript.txt`。使用[确切术语表样稿](AUTHORED-GLOSSARY.md)的条目形状，并附上原稿文件完整 SHA-256；例如 `proposal.json`：

```json
{
  "schema": "autobookforge.author-glossary-proposal.v1",
  "source_sha256": "<manuscript.txt 原文件的小写 SHA-256>",
  "entries": [{
    "term": "潮线",
    "definition": "此处指观察时水位在岸边留下的边界。",
    "references": [{"chapter_index": 0, "paragraph": "我们在台阶上标记了潮线。"}]
  }]
}
```

作者逐条核对。若要修改、删减或重排，请另存一份提案，重新计算摘要再复核。作者负责写 `review.json`；否决时使用 `veto`，不会创建清单或 EPUB：

```json
{
  "schema": "autobookforge.author-glossary-review.v1",
  "proposal_sha256": "<proposal.json 完整文件的小写 SHA-256>",
  "decision": "accept"
}
```

在 AutoBookForge 工程目录内运行（未安装项目包时，PowerShell 可先执行 `$env:PYTHONPATH = "src"`）：

```powershell
python tools/approve_authored_glossary.py approve manuscript.txt proposal.json review.json reviewed-glossary.json
python tools/approve_authored_glossary.py export manuscript.txt proposal.json review.json reviewed-glossary.json reviewed.epub
```

第一步用实际确定性管线对冻结稿件试算，检查清洗和分章后仍有准确锚点，再写一个新的、原 EPUB 导出器可读取的标准术语表清单。不会生成 EPUB。第二步重新锁定整稿和提案摘要、作者接受记录及标准清单实际字节，再以同一份不可变快照生成新的横排 EPUB。这是额外的审批入口：标准 `reviewed-glossary.json` 只包含 `entries`，单独交给旧导出命令并不能强制检查整个书稿摘要。

只接受作者已经提供的 1–6 个不同术语，每个 1–3 个完整段落引用；术语在选中段落只允许出现一次。任一缺失、歧义、书稿任何字节变化、提案或清单变化都拒绝整次继续。两步都输出绑定摘要的本地回执，不覆写任何原件或旧文件，不调用模型、不联网、不上传、不等同于批准发行。不改变清洗和术语原样的既有约束。
