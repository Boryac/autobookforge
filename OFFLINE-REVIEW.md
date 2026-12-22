# 把一本 EPUB 交给别人审阅

适合需要回答「这份意见针对的是哪一版书？」的时候。作者把选定的 EPUB 和审阅卡交给审阅人；审阅人只回传意见卡；作者再在本地核对。AutoBookForge 不发送文件、不修改书稿，也不会自动定稿或发布。

如果想核对的是**审阅 HTML 中的逐条批注**，用 [离线审阅反馈](RUST.md#离线审阅反馈核对版次不改原稿)。本页是对**整份 EPUB、整轮审阅**给出一条意见，不是批注往返。

## 发出前：只带需要审阅的文件

- **发给审阅人**：准备好且有权分享的 EPUB、一张请求卡 `request.json`，以及终端给出的 `request_blake3`。发出去的 EPUB 必须和生成请求卡时使用的文件完全一样。
- **审阅人只回传** `response.json`。作者保留原请求卡和原摘要，不用把源码、原稿、`Bookfile.toml`、审计报告、缓存或整个导出目录一起发出去。
- 审阅卡不是私密通信。意见会以普通文本保存在回应文件，请不要写密码、未授权的引文或不该转发的个人资料。命令不验证对方身份；请通过你自己信任的方式传递文件。

## 三步命令

在 Windows PowerShell 里运行 Rust CLI 的 `abf`（不是 Python 的 `autobookforge`）。在普通本地 NTFS 文件夹里操作。以下示例默认当前目录已有 `book.epub`，生成的两个 JSON 文件名必须是新的。若在不同电脑操作，分别在各自存放这些文件的目录运行对应步骤。

### 1. 作者创建请求

```powershell
$request = abf review-round request --epub book.epub --round copyedit-1 --scope proofreading --out request.json | ConvertFrom-Json
$request.request_blake3
```

保留打印出的 64 位小写十六进制摘要，并和文件一起交给审阅人。范围可选 `editorial`（编辑审阅）、`proofreading`（校对）、`layout`（版式审阅）。发起新一轮时换一个轮次编号和请求卡文件名，不要手改旧卡。

### 2. 审阅人回传意见

先打开并实际审阅收到的 EPUB，再把下面的占位文字替换为作者给出的摘要。下方理由只是演示；实际意见可能留在终端历史里，请只写可以交给对方的内容：

```powershell
$requestHash = '<作者提供的原始 request_blake3>'
abf review-round respond --epub book.epub --request request.json --request-blake3 $requestHash --decision changes-requested --reason '请核对目录中的小标题。' --out response.json
```

`changes-requested` 表示建议退修；`recommend-finalize` 表示这位审阅人建议定稿。回传原始 `response.json`，不要用编辑器重排 JSON 或改字后再回传。

### 3. 作者核对回传

```powershell
abf review-round inspect --epub book.epub --request request.json --request-blake3 $request.request_blake3 --response response.json
```

如果已经关闭 PowerShell，先把当时保留的原始摘要赋给 `$requestHash`，再把上方的 `$request.request_blake3` 替换为 `$requestHash`。

- **`current`**：意见对应保留的原请求、该轮次和当前所选 EPUB。它只是一条未验证身份的意见；即使是建议定稿，作者也仍要自行决定。
- **`stale`**：意见对应另一轮或另一份 EPUB，不显示为当前意见，不会应用，也不会改变原文件。修订后应对新 EPUB 建立新一轮。
- **摘要不符或文件无效**：命令会拒绝。请找回未经改写的原始 JSON 和 EPUB，不要为迁就旧意见而替换已保留的摘要。
