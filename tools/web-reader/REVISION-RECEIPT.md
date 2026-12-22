# 本地新版核对回执

先选定两份已经打包的 Reader 书库文件，核对原版、新版的范围和摘要。新版须明确声明它继承原版的版本 ID；不能把试读与完整版混在同一回执里。分别运行 `(Get-FileHash -Algorithm SHA256 .\old\catalog.json).Hash.ToLowerInvariant()` 和新文件对应的命令，然后执行：

```powershell
node tools/web-reader/compare-edition-receipt.mjs --before old/catalog.json --before-sha256 <旧摘要> --after next/catalog.json --after-sha256 <新摘要> --scope trial --out revision-receipt.json
```

完整版本改用 `--scope full`。回执仅列已声明的作品/版本/章节 ID、原版及新版的章序、变化类别和计数。只有完全一样的章节 ID 才计为保留；不猜段落对应关系，不输出正文、章标题、插图、私人批注或读者信息。包含部分富内容的章节标为「未核对」，不等于没有变化。两个 SHA-256 只绑定所选文件的确切字节，不证明来源、授权、审核批准或读者已收到更新。

此命令仅生成新文件，不会覆盖旧回执、发送通知、上传或切换版本。
