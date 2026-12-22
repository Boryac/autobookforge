# 讲席：课堂对读页

面向教师用册。在宽屏将题目和解答并排，共享同一视觉起点，便于逐项讲解；教学说明另起通栏，长说明不被挤到窄边栏。没有教学说明时不保留空区，仍并列题目与解答。窄屏、打印和关闭样式时按原始顺序阅读：题目、解答、教学说明。

只用于明确生成的[教师用册](EXERCISE-EDITIONS.md)，不会出现在普通书稿的样式列表中，也不改变学生版或答案版的内容归属。

```powershell
autobookforge exercise-edition source.txt manifest.json --edition teacher --teacher-style teacherfolio -o teacher.epub
```

对照样书核验两章：有、无教学说明；章节、目录 XHTML 完全一致，题目、答案、说明仍是原文，学生版与答案版无教师说明。候选尚未完成真实电子书设备、印样或编辑验收。
