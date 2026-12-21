# AutoBookForge 离线阅读室

## 给读者

在项目根目录运行：

```powershell
python -m http.server 8765 --bind 127.0.0.1 --directory web/reader
```

在浏览器打开 `http://127.0.0.1:8765/`。初始书库为空；在页尾选择自己的书库清单或 AutoBookForge 书稿 JSON。书库支持按书名、作者、书系查找；正文支持目录、全文查找、分页、阅读设置与本章可打印文本。

私人批注、选择的修订版和可选本地统计仅保留在当前标签页；不会上传。关闭标签页前可以手动导出批注备份。修订文件不会自动切换，不会把旧版批注移到新版。已保存的阅读设置不包含书稿或批注。

## 给制作方

用 [离线打包工具](../../tools/web-reader/README.md) 生成独立目录。试读标记不是访问控制；不要在试读目录中保留完整正文，也不要寄出制作目录或原文件。本目录不包含图片、书稿、线上服务或账号功能。

清单为 UTF-8 JSON，包含 `version:1`、`authors`、可选 `series`、`works`；作品通过作者/书系 ID 关联，版本包含 `id`、`label`、`format:"web"`、`chapters`。章节使用稳定 ID、标题和纯文本 `paragraphs`。本地导入也接受受支持的 Rust Book IR 和 Studio BookAst 文本块。
