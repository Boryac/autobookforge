# 核对 EPUB 里的插图像素尺寸

拿到 EPUB 后，如果想确认它实际装入的是 PNG 还是 JPEG、导出后保留了多少像素，可以检查包里的那一张图。无需解包，也不要用编辑前的源图尺寸代替实际交付尺寸。

在仓库根目录运行。第二个参数是 **EPUB 内的成员路径**，用正斜线，区分大小写。下面以实测样书中的章内插图为例：

```text
python -B tools/check_epub_raster.py delivery/sample.epub EPUB/images/figure-001.png
```

不知道成员名时，先列出包内文件：

```text
python -B -m zipfile -l delivery/sample.epub
```

实测样书返回：

```json
{"ok": true, "media_type": "image/png", "width_px": 1024, "height_px": 512}
```

退出码为 `0` 表示该成员的 PNG 或 JPEG 声明与实际解码一致。退出码为 `1` 时，先复核包内路径、OPF 中的媒体类型和素材文件本身；缺失成员、声明与字节不符、截断图片和不支持的输入都不会记为通过。不要靠改文件扩展名修复类型问题。

本检查仅支持一个 EPUB 包内明确声明的静态 PNG 或 JPEG，不检查 GIF、SVG、动画或外链。上限：EPUB 128 MiB、插图 8 MiB、最长边 8192 像素、总像素数 1600 万。超界表示未通过本工具的检查，不等于 EPUB 文件一定不合规。

**尺寸是图片文件的像素数，不是页面显示尺寸，也不是印刷 DPI。** 读屏中的缩放、清晰度和印刷成品仍要按读器、版面和印样核验。该命令也不判断许可或出版批准；若还要核对指定素材字节、图注、位置和独立证据，请见[离线插图交付核对](PUBLISHER-ASSET-PREFLIGHT.md)。
