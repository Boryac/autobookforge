# 核对已记录的 EPUB 阅读器实机结果

这个命令汇总作者或审阅者**亲自记录**的测试，不运行阅读器，也不推断兼容性。准备一份准确的 EPUB 和人工观察清单，列出具体设备、应用、版本、测试日期、方向、主题和大字比例。

清单结构示意（未观察到的项目可留空或明确写 not_checked）：

    {
      "schema": "autobookforge.epub-reader-observations.v1",
      "epub_sha256": "替换为准确的64位小写摘要",
      "epub_bytes": 1234,
      "readers": [{
        "device": "实际设备或模拟器型号",
        "application": "实际阅读应用",
        "version": "实际应用版本",
        "recorded_on": "2026-12-21",
        "orientation": "portrait",
        "theme": "light",
        "large_text_percent": 200,
        "checks": {
          "toc_navigation": {"status": "not_checked", "conditions": "未实测目录跳转"}
        }
      }]
    }

固定观察项目：toc_navigation（目录至目标）、annotation_return（注释跳转和返回）、large_text（至少 150% 的大字读序和遮挡）、reading_order（翻页或阅读先后）。每个 pass/fail 必须明确记录条件，并附 evidence 对象，内含同目录普通证据文件的 file 文件名及 sha256。工具只核对证据字节，不阅读、解码图像或证实其内容。有缺失、未检查、失败、错指纹、失效证据或不适用条件时，不能报告所有项目通过。

    python tools/check_epub_reader_matrix.py .\book.epub .\reader-observations.json

只输出范围受限的 JSON，不上传、不修改文件：最多 6 个不同设置，证据单文件最多 4 MiB，总读取预算 16 MiB。相同设备/应用/版本和条件的重复行拒绝。all_recorded_pass 只表示所填项目均报通过且附件字节匹配；不等于独立实测、EPUBCheck 或兼容性认证。状态暂缓退出码为 2。
