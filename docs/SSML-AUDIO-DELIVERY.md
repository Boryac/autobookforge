# 核对本地录音和朗读脚本的交付清单

完成[离线 SSML 朗读脚本](SSML-READING-SCRIPT.md)后，如果已经在本地准备好录音，可给每个脚本分块明确指定 WAV。这个工具只核对已有文件和时间范围，不合成、播放、复制、切割或转换录音，也不检查录音实际读了什么。

把 WAV 和 UTF-8 的 `audio-map.json` 放在同一目录。下面示例对应前一份指南的两章。将占位值换成实际文件的 64 位小写 SHA-256：

```json
{
  "schema": "autobookforge.ssml-audio-map.v1",
  "ssml_sha256": "朗读脚本 ZIP 的摘要",
  "mappings": [
    {"chunk": "chapter-001-001.ssml", "wav": "first.wav", "sha256": "第一章 WAV 的摘要"},
    {"chunk": "chapter-002-001.ssml", "wav": "second.wav", "sha256": "第二章 WAV 的摘要"}
  ]
}
```

```powershell
python tools/check_ssml_audio_delivery.py reading-script.zip audio-map.json audio-delivery.json
```

- 每个 SSML 分块必须明确映射一次。单独使用一份 WAV 时可不填范围。若多个分块引用同一份 WAV，各项都须有整数 `start_ms`、`end_ms`；按脚本顺序前后不得重叠，而且结束时间不能超出 PCM 采样帧的实际时长。允许留空档，不会推测音频与文字的句级对齐。
- 只读相邻的本地、普通 PCM WAV（单声道或双声道，8–96 kHz，单份最大 32 MiB，合计最大 96 MiB）。只接受简单 ASCII WAV 文件名。结果 JSON 记录原文件名、摘要、帧数、采样率和声明的片段；不会另存 WAV。
- 核对失败时不生成回执。目标 JSON 须尚不存在，其所在目录须支持同卷硬链接（如本机 NTFS）。这不是录音内容、朗读顺序或发音的认证，也不是 EPUB Media Overlays 或可听有声书。
