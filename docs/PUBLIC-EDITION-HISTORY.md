# 公开版本历史

作者可明确提供仅用于发行版本的历史清单。没有清单时，EPUB 不新增历史页；程序不会把 Git 提交、私人校对或阅读批注写进去，也不会补写出版商或出版日期。

    {
      "schema": "autobookforge.public-edition-history.v1",
      "public": true,
      "entries": [
        {"version": "1.0", "date": "2025-01-02", "changes": ["初版"]},
        {"version": "1.1", "date": "2025-06-15", "changes": ["修订经确认的注释"]}
      ]
    }

作者明确给出 2–8 个不同版本，按原有时间顺序，日期为有效的 YYYY-MM-DD，允许同日。每个版本的 1–5 条修改说明都来自清单，单行且长度受限。明确 public=true 才接受，额外字段、重复键、私密标记、重复版本、倒序或无效日期拒绝。JSON 最大 16 KiB，只读取普通本地文件。

    autobookforge convert book.txt --format epub --public-edition-history history.json --correct-level 0 -o ./output

实际 EPUB 增加末尾一个实时文字版本历史页和一个目录项，普通章节内容、既有目录顺序和原有作者信息不变；可与支持的作者指定结构（如整书组合）并用。当前只接受横排 EPUB。文档中的版本号和日期为合成示例。CLI 参数已接线，当前环境缺 Typer 所需运行时，实际测试使用 Python 原生 Pipeline API；未进行 EPUBCheck、真实阅读器或印刷验收。

禁用 CSS 不影响原有项目的阅读顺序。版本历史不代表身份、事实及权利已核验，不是发布或批准操作。

实际《潮汐札记》三章合成样书增加两个明确公开的示例版本，输出 EPUB SHA-256 52b9e2a1d9c13bae1d56bb1cc1303d37957f56c810004309e9107c906163f897，末尾第七个 spine 为版本历史。三章 XHTML 和归档插图/底纹与原版逐字节一致。完整静态板 book-review-with-history.html 的 SHA-256 5e1c8e03b242759fb6e2c09444ec0bff4d758b763fc1855789e8da03393b1cba。未运行视觉阅读器，仍待验收。

## 在 Web 中使用

在高级设置里选择公开版本历史 JSON。可使用「检查选段」验证清单及当前导出设置，预检只显示条目数量，不显示记录内容，也不生成 EPUB。若要附在书末并加入目录，请勾选「将所选公开版本历史附在 EPUB 书末」再开始转换；换文件后需重新勾选。Web 此入口仅支持独立横排 EPUB，关闭 LLM 和分节页饰，不与其他清单合用。不要选择内部变更、私人校对或读者数据。
