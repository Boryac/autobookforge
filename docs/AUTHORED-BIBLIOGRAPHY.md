# 原稿引文与参考文献

一份明确的本地声明把正文中已有的引用标记连到书末参考文献，并保留逐处返回正文的链接。不会猜测哪段该加引文，也不会查找 DOI、补作者或出版信息、执行 CSL 转换或联网。

声明为 UTF-8 JSON，最大 48 KiB。允许 1–12 条文献，每条 1–4 处已存在的引用，每个选中段落只选一个标记；段落和标记必须在选中范围分别唯一且逐字匹配。参考文献按声明顺序，文献本身使用作者原样提供的整行记录，而非软件补填的元数据。

```json
{
  "schema": "autobookforge.authored-bibliography.v1",
  "entries": [
    {
      "marker": "[材料甲]",
      "reference": "示例档案：河岸巡查簿，示例页三。",
      "citations": [
        {"chapter_index": 0, "paragraph": "巡查簿[材料甲]保留了当天的测量原数。"}
      ]
    }
  ]
}
```

`chapter_index` 从零开始，按最终拆章顺序填写；`paragraph` 是完整可见原稿段落，不包含章标题。标记所在段落只增加内部链接，不替换原字符。未选择的相同标记仍保留为正文。若原稿编辑后出现重复或失配，需重新人工明确选择。

导出横排 EPUB（不使用 LLM）：

```powershell
autobookforge convert manuscript.txt --format epub --correct-level 0 --authored-bibliography bibliography.json
```

可与章末注释共存，两者必须选择不同的原稿段落。其他章内结构声明与分段装饰仍有限制。已明确声明的公开版本历史可保留，并位于参考文献之后。未授权或失配时拒绝输出。验证范围为本地解析、原稿精确选择和 EPUB 内部往返链接，不等同于学术引用正确性、文献版权或阅读器/印刷验收。

## 在 Web 中核对正文并导出

在高级设置选择单独的参考文献 JSON，再运行「检查选段」。检查只匹配原稿和最终章节的段落及引用标记，不生成 EPUB，也不验证书目真伪、版权或学术标准。不自动生成书目；仅导出作者明确给出的公开内容。Web 入口只支持独立横排 EPUB，关闭 LLM、分节页饰，不与其他清单（包括公开版本历史）组合；CLI 的明确出版配置不受此限制。

## 从 BibTeX 或 CSL JSON 准备文献清单

安装本项目的 Python 包与 Pandoc 后，在项目根目录运行。已使用 Pandoc 3.12.1 验证。

1. 按上面的格式建立 `mapping.json`，保留原稿标记和引用段落，将 `reference` 写成 `@river`。
2. 建立 UTF-8 文件 `sources.bib`，内容为 `@book{river,title={河岸巡查簿},author={{渡口记录组}},year={2020}}`。也可以使用包含相同文献键的 CSL JSON 数组。
3. 运行转换并人工核对作者、年份、标题及标点。确认后再导出 EPUB。

```powershell
python tools/prepare_bibliography.py sources.bib mapping.json bibliography.json
autobookforge convert manuscript.txt --format epub --correct-level 0 --authored-bibliography bibliography.json
```

转换器在本机调用 Pandoc citeproc，使用默认样式生成单行纯文本。它保留清单顺序和原有标记，不改正文，不自动编号。文献库最大 256 KiB，文献键须与清单逐一匹配，输出文件必须尚不存在。暂不支持自定义 CSL 样式或保留书名斜体。

## 从带结构标记的原稿生成校样

Rust 命令行工具可直接读取不超过 8 MiB 的 Markdown 或 TXT 稿件。它会先核对原始文件的 BLAKE3 摘要，再处理交叉引用和索引。下例需要本机安装 `b3sum`，请先确认稿件版本。

```powershell
$hash = (b3sum manuscript.md).Split(' ')[0]
abf scholarly-epub-proof manuscript.md --source-blake3 $hash --out proof.epub
```

Markdown 中的 `## {#sec:method} 研究方法` 可用 `[[ref:sec:method]]` 引用，索引示例为 `潮汐[[idx:潮汐]]`。目标缺失或重复时拒绝生成，已有校样不会被覆盖。此命令单独处理原稿标记，书末文献清单请使用前面的 Python 导出命令。
