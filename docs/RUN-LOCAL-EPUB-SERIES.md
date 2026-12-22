# 离线多书系批量导出

这是对现有 [有界本地 EPUB 批处理](LOCAL-EPUB-BATCH.md) 的顺序编排。将 2–16 份确切本地 TXT 按作者明确清单顺序分为 2–4 份文件的子组。每份档案保持原稿来源 SHA、书名、作者、语言和精确版式身份；不推断作者，不自动调用模型、选取封面或下载字体。

在现有 batch v1 清单的基础上仅将 schema 改为 autobookforge.local-epub-series.v1，将 batch_id 改为 series_id。每组原稿总大小不超过原生批处理上限（768 KiB），每份原稿 256 KiB；子组最大成品 2 MiB/本、6 MiB/组，四组最多保留 24 MiB EPUB。输入组不满足时须人工分小清单，不自动丢弃稿件。

```powershell
python tools/run_local_epub_series.py series.json C:/books/source C:/books/output --sha256 <计划字节摘要>
python tools/run_local_epub_series.py series.json C:/books/source C:/books/output --sha256 <相同摘要> --accept <刚才预览的accept>
```

预览不创建输出。按完全相同的输入与显式接受摘要执行后，另建 series-ID 目录，子组计划、各成功或失败子组的标准回执及总回执均独立留存。已完成的子组不覆写；某组源文件过期或失败保持记录，继续其他已有授权的精确组，不能自动重试或发布。现有失败重试功能可针对各子组的真实不完整回执另行明确核验。运行前检查当前卷剩余空间至少 256 MiB 加计划最大成品估算；不是磁盘预留或 OS 配额。没有自动清理，也未测试所有实际长书或实体出版。
