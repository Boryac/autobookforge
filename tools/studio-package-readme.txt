AutoBookForge Studio —— 桌面端排版工作台（Windows x64）
==========================================================

运行
----
1. 保持 autobookforge-studio.exe 与 WebView2Loader.dll 在同一目录，双击 autobookforge-studio.exe。
2. 依赖 Microsoft Edge WebView2 运行时（Windows 10/11 通常已内置；缺失时窗口会白屏或闪退，
   请安装“Evergreen WebView2 Runtime”后重试）。

上手
----
- 启动后自动载入内置示例《山海异闻录》，并自动跑一遍校对与印前预检；在“项目总览”点另一张书架卡片可切换示例，
  拖入或点选 TXT / Markdown / 旧版 EPUB 即可导入自己的书稿。
- 数字键 1–7 切换视图：总览 / 排版 / 封面 / 校对 / 预检 / 资产 / 设置；Ctrl+K 打开命令面板（指令 + 书稿全文检索 / 替换）。
- 窗口为无边框样式：拖动顶部工具栏空白处移动窗口，双击最大化 / 还原；右上角三个按钮为最小化 / 最大化·还原 / 关闭。
- 中 / 英界面切换在“设置（7）”视图左侧的“界面语言”卡片，默认中文。
- “立即锻造”把 EPUB / PDF / Web 输出到“文档\AutoBookForge”目录（可在“设置 → 导出与兼容性”修改）。

故障排查
--------
- 双击后窗口白屏并在数秒内退出：说明 exe 被以“低完整性”级别运行（常见于从带有 Low 完整性标签的目录启动，
  例如某些沙箱工具标记过的桌面目录）。把整个文件夹移到其他目录，或在本目录执行：
      icacls autobookforge-studio.exe /setintegritylevel M
      icacls WebView2Loader.dll /setintegritylevel M
- 窗口正常但内容空白：确认 WebView2Loader.dll 与 exe 在同一目录，且已安装 WebView2 运行时。
