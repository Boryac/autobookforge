# Studio：从本地整书包保存 EPUB

想先看看效果？仓库里的 [`samples/studio-local-epub/`](samples/studio-local-epub/) 已经配好两章示例和一条书末注，无需配图、账号或联网。**选择整个文件夹，不要单独选书稿。**

## 快速开始

1. 将示例文件夹原样复制到 Windows 本机固定 NTFS 磁盘，例如 `C:\ABF\studio-local-epub`。使用包含该功能的正式构建；旧版 EXE、网页演示或开发窗口不一定有此入口。
2. 在 Studio 窗口打开 Windows **系统菜单**（通常是 `Alt+Space`），选择 **「审阅整书预览包…」**，再选示例文件夹。核对版式、章节数和校验码后继续。此时只在内存生成并核对 EPUB，不会自动打开或落盘。
3. 选 **「保存这份本地 EPUB？」** 的「是」，选择本机目标文件夹并填一个**尚不存在**的 `.epub` 名称。在最后的 **「确认保存到选定位置」** 提示里核对路径，再确认。看到「已保存本地 EPUB」后，可用自己的电子书阅读器打开。

任一确认步骤都可取消；预览约 45 秒到期，过期就重新生成。不会覆盖已有文件，不会改书稿，也不会上传或发布。网络盘、移动盘、非 NTFS 目录和经过连接点/符号链接的路径不受支持。为免依赖同步状态，示例和输出都放普通本地文件夹，不放同步盘。

## 换成自己的稿件

新建文件夹，准备固定文件名：

| 文件 | 用途 |
| --- | --- |
| `manuscript.md` | UTF-8 Markdown；用 `#` 标章，`##` 标章内标题 |
| `edition.json` | 版式、书名、语言和书稿的精确 BLAKE3 校验值 |

先复制[示例配置](samples/studio-local-epub/edition.json)，把 `source.title` 换成书名，按需改 `source.language`（例如 `zh-CN`）。示例里的 `source.manuscript_blake3` 只适用于随附文件的原始字节；改正文、BOM 或换行都要重新计算，否则 Studio 会拒绝旧配置。书末注模式用 `book_endnotes`；想按章放注释就用 `chapter_notes`。示例不用任何额外素材。

## 开发者复核

已有本地项目 CLI 时，可在仓库根目录运行：

```powershell
abf whole-book plan .\samples\studio-local-epub\manuscript.md
```

将返回的 `manuscript_blake3` 放入配置的 `source.manuscript_blake3`。示例预期：两章，`folio-quiet`，半扉页及书末注，无封面图。入口为 Windows x64 本地原生菜单，不是 WebView 按钮。命令行可复核输入和哈希，但不能替代对真实 Studio 弹窗、取消、超时和保存行为的验收；本指南不代表旧 EXE 已更新。
