# 在完整阅读版加入一段章音频

如果已有作者同意随这一版分发的 PCM WAV，打包器可以把它放入指定章节。读者在章末看到「本章音频」，按下播放才开始收听。正文始终可读；试读、纸样和默认打包都不附音频。

1. 用以下命令核验 SSML 和录音。录音必须完整对应一个 SSML 分块；共用 WAV 或截取时段的录音不能用来打包。分块未必等于整章。

   ~~~powershell
   python tools/check_ssml_audio_delivery.py 作者朗读稿.zip 作者音频映射.json delivery.json
   ~~~

2. 将自愿公开的 WAV、delivery.json 和下列 JSON 清单放在同一个本地目录。把三个摘要占位值换成对应文件的完整小写 SHA-256。章节从 1 开始；版本 ID 应与打包参数 --edition-id 一致，未指定时用 full。

   ~~~json
   {
     "schema_version": 1,
     "source_sha256": "<书稿.json SHA-256>",
     "edition_id": "full",
     "chapter": 2,
     "delivery": "delivery.json",
     "delivery_sha256": "<delivery.json SHA-256>",
     "wav": "author-recording.wav",
     "wav_sha256": "<WAV SHA-256>",
     "ssml_chunk": "chapter-002-001.ssml"
   }
   ~~~

3. 打包并预览，确认后自行决定是否分发。

   ~~~powershell
   node tools/web-reader/package.mjs --input 书稿.json --out 新站点目录 --full --public-audio 公开章音频.json
   ~~~

### 范围与验收

功能限一段作者明确选定、最大 8 MiB 的完整 WAV。站点只包含精确匹配的 chapter-audio.wav，不包含 SSML、核验凭证、映射清单或原始 WAV 文件名。章关联来自作者清单、章节序号、版本 ID 和文件摘要，不证明录音语义与正文一致，不推定配音或版权许可。浏览器使用本包同源的相对文件及原生控件（无预加载、自动播放或外部语音服务）；音频的字节数和摘要纳入站点目录，不同录音会生成不同目录摘要。录音字节在打包时核验；原生播放器不重新计算摘要，不能检测打包后同一站点文件被替换的情况。旧版纯正文统计、问题卡及版本增量协议不把带音频的版本误当作纯文本版本，精确目录绑定的问题卡 v2 仍可用。
