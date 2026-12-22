# 离线导出有声书朗读脚本

此命令为制作人员准备 SSML，不播放、不合成音频，也不把书稿发送到服务。你明确填写每段使用的角色，程序不会认定引号里的话该由哪个人读。

先将手稿保存成 UTF-8 的 `reading.txt`。每章的首个非空行是明确的章名，后续每段写在单独一行：

```text
第一章 长堤
清晨，桥边的人打开了旧地图。
“请看标记 <A> & <B>。”

第二章 归岸
The water was quiet.
```

另存 UTF-8 的 `voices.json`：

```json
{
  "language": "zh-CN",
  "roles": {
    "narrator": {"voice": "DemoNarrator", "language": "zh-CN"},
    "guest": {"voice": "DemoGuest", "language": "zh-CN"},
    "english": {"voice": "DemoEnglish", "language": "en-US"}
  },
  "chapters": [
    {
      "title": "第一章 长堤",
      "passages": [
        {"role": "narrator", "text": "清晨，桥边的人打开了旧地图。"},
        {"role": "guest", "text": "“请看标记 <A> & <B>。”"}
      ]
    },
    {
      "title": "第二章 归岸",
      "passages": [{"role": "english", "text": "The water was quiet."}]
    }
  ]
}
```

```powershell
autobookforge ssml-reading-script reading.txt voices.json -o reading-script.zip
```

ZIP 内有按章分块的 `chapter-001-001.ssml` 等文件以及结果 `manifest.json`。章名写入结果清单，不自动加入朗读正文。清单为稿件、角色计划和每个脚本记录 SHA-256，并列出每个脚本包含的原段编号及角色。角色音色名只是标签，示例名不保证任何引擎都有；语言只做有限语法检查，不查询语言表或引擎。

- 稿件最大 256 KiB，角色计划最大 384 KiB；最多 8 个角色、12 章，每章最多 48 个原段，每段最多 1200 字符。每个脚本至多 10 段、3000 字符正文，不在段落中断开。
- 空行与行首尾空白不参与匹配；其余文字必须完整、依序对应。引号、尖括号等留在朗读文字里，不会变成额外 SSML 指令。
- 输出目录须已存在并支持同卷硬链接（如本机 NTFS）。命令不覆盖旧 ZIP。它不验证真实音色、语音时长、EPUB Media Overlays 或特定厂商 SSML 兼容性。
