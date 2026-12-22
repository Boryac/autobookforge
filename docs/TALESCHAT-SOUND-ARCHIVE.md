# 天亮前的第三响：TalesChat 原生对照

同一份原创短篇《桥洞录音簿》分别走 `taleschat` 和 `literary`。第一章用现有项目程序绘制的石拱夜巷做章首，保留准确的替代文字和署名。在两段普通叙述之间，六条对话按作者指定左右侧保留顺序；第二、三章只是普通叙述，不套聊天样式或配图。

对照并不禁用聊天语义：两个 EPUB 都有同一份有序列表、说话人、消息、章节结构、目录和 PNG 字节。TalesChat 样式单独调整聊天卡片的宽度、左右轮廓、署名分隔和换行；两包的 OPF 可有独立生成时间，测试只允许该字段差异。其余归档成员做字节比较。这一证据不是浏览器截图、实体阅读器验收、EPUBCheck 或出版审批。

在已有 AutoBookForge Python 依赖的环境下，从仓库根目录运行：

```powershell
$env:PYTHONPATH = 'src;tools;tests'
python -X utf8 -B -m unittest tools.test_taleschat_sound_archive
```
