# 在章题和正文之间插入开场图

把示例保存成 UTF-8 的 `opening.txt`：

```text
湾口手记

第一章 潮线

清晨，巡岸人记下了第一道潮线。他沿着旧栈桥走到尽头，往北望见一团很薄的雾。水落之后，石阶露出一道浅色的边，像有人用细笔在青灰色的石面上描过；他翻开湿润的记事本，把那道边的位置画了下来。

风把旧木牌吹得轻轻作响。海边还没有人来，昨夜的脚印却已经淡了。他把量尺放回木箱，朝山脚那间亮灯的小屋走去。远处的海鸥没有落下，只在桥边绕了两圈，便顺着早晨的风往外海飞去。

第二章 归岸

午后，风向变了，码头逐渐安静下来。
```

先用 `python tools/make_chapter_texture.py tidal-contour chapter.png` 生成图片。复制命令输出的 `sha256`，替换清单中的 `PNG_SHA256`，另存为与图片同目录的 `chapter.json`：

```json
{
  "chapter_index": 0,
  "chapter_title": "第一章 潮线",
  "placement": "chapter_opener",
  "png": "chapter.png",
  "sha256": "PNG_SHA256",
  "alt": "细密弯曲的浅砂色潮线",
  "caption": "图一：湾口潮线纹样。"
}
```

```powershell
autobookforge convert opening.txt --format epub --inline-figure chapter.json --correct-level 0 --no-cover --font-embed none -o ./opening-output
```

章号从 0 开始，章题必须与导出时实际渲染的章题完全相同。章号不对、章题不符或图片字节改动，导出会拒绝。原有 `after_paragraph` 清单仍可用于段后插图，不要把它与开场图的字段混用。图像放在正文之外，不覆盖文字；关闭样式时也按章题、开场图、正文的顺序显示。这不是整页底图或印刷认证。

## Web 本地工作台

选「图鉴」或「开卷」，上传单张 PNG 和对应清单。PNG 文件名用 ASCII 字母、数字、下划线或连字符，必须和 JSON 完全一致；上限 2 MiB 和 400 万像素，JSON 上限 16 KiB。检查选段不导出；成功回执显示核对过的图片 SHA-256，实际转换会再次核对原文与 PNG。仅单独横排 EPUB，不混用其他清单、LLM 或分节页饰。不验证图片授权，不接收多图清单。
