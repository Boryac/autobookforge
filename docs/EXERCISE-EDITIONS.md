# 从同一份原稿导出学生册、答案册和教师用册

先保存 UTF-8 的 `workbook.txt`。按题目、答案、可选教师说明排列；空行可用来分隔：

```text
观察练习：写下河面一件看见的事。
答案示例：桥下浮过一片圆叶。
教师专用：先让同伴依次描述，不评价。

第二题：给观察日记拟一个标题。
参考标题：石桥边的清早。
```

保存对应的 UTF-8 `workbook.json`：

```json
{
  "items": [
    {
      "question": "观察练习：写下河面一件看见的事。",
      "answer": "答案示例：桥下浮过一片圆叶。",
      "teacher": "教师专用：先让同伴依次描述，不评价。"
    },
    {
      "question": "第二题：给观察日记拟一个标题。",
      "answer": "参考标题：石桥边的清早。"
    }
  ]
}
```

```powershell
autobookforge exercise-edition workbook.txt workbook.json --edition student -o student.epub
autobookforge exercise-edition workbook.txt workbook.json --edition answer -o answers.epub
autobookforge exercise-edition workbook.txt workbook.json --edition teacher -o teacher.epub
```

学生册只收录题目，答案册只收录答案，两册按原顺序自动编号。另行选择教师用册时，每题按题目、答案、可选教学说明排列。没有说明的题不显示空栏；说明不进入学生册或答案册。三册的书名和目录都不会沿用原稿。程序不会根据题目猜答案；如果把答案手动写进题目，仍属于该题文字，要先由编者删掉。

清单最多 24 题，每个字段必须是单行。原稿最多 128 KiB、清单最多 64 KiB；空行和行首尾空白不参与匹配，其他正文须完整逐行对应清单。不接受额外正文，不能覆盖已有文件，输出目录须存在且支持同卷硬链接（如本机 NTFS）。这是独立的本地 EPUB 命令，不触发自动校对、联网、封面或素材处理；不提供印刷版。每次命令只导出所选的一册，不会自动生成或发送其他版本。教师册包含答案和教学说明，发给学生前请确认文件名。
