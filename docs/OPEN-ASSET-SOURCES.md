# 可复用的书籍内页素材来源

以下只核对了公开来源与媒体许可页面；**没有下载、导入或分发素材**，也没有复制排版参考图中的美术作品。来源页面的公有领域或 CC0 标记是可保存的证据，不代表本项目已获出版批准，也不替代对所选文件和用途的人工核对。

## 先按书稿选素材

| 用途 | 推荐来源 | 适合怎样用 |
| --- | --- | --- |
| 古典文学、艺术史的作品插页 | [大都会艺术博物馆：沈周《溪山秋色图》](https://www.metmuseum.org/art/collection/search/45683)，藏品号 `1979.75.1`。藏品页标记图像为公有领域，[开放获取政策](https://www.metmuseum.org/hubs/open-access)对开放图像采用 CC0。 | 用于正文确实谈到沈周、水墨或山水手卷时。手卷从右到左阅读；如只截取一段，在图注明确写「局部」，不要把整卷挤在一张窄图里。署名记录作者、作品、馆名、藏品号以及馆方标注的 `Gift of Douglas Dillon, 1979`；参见[馆方署名指南](https://www.metmuseum.org/policies/frequently-asked-questions-image-and-data-resources)。 |
| 散文、观察笔记、文献手册的低调纸纹 | [ambientCG Paper 001](https://ambientcg.com/view?id=Paper001)，[素材许可](https://docs.ambientcg.com/license/)为 CC0 1.0。 | 优先选 1K 版本包内的基础颜色图，记录实际包名和文件成员。仅将所需纸纹做成内页 PNG，不嵌入没用到的 3D 贴图。许可不要求署名，但本项目建议留「Paper001 / ambientCG」方便追溯。避免用高反差纹理压低正文可读性。 |
| 西式古典装帧、工艺史的章节饰带 | [Cooper Hewitt / Smithsonian：Jean-Baptiste Fay《Arabesque Ornament Designs》](https://www.si.edu/object/arabesque-ornament-designs%3Achndm_1921-6-306-3)，记录号 `chndm_1921-6-306-3`；对象页面同时标注该图公有领域和 CC0。 | 原版有四条横向装饰，可选一条作窄饰带；截取须注明，不把它当成中国古典纹样。记录 Jean-Baptiste Fay、馆名、记录号、CC0、来源链接，以及馆方原始署名行 `Purchased for the Museum by the Advisory Council`。[Smithsonian FAQ](https://www.si.edu/openaccess/faq)说明 CC0 不强制署名，并建议保留基本出处。 |

## 入库前人工核对

1. 打开对象页面和许可页面，确认许可适用于**实际选取的图像文件**，不只是馆藏描述或网页文字。记录核对日期、稳定链接、作品名、作者、藏品号、页面的媒体使用标记和馆方署名。
2. 记下拟用书名或项目、输出渠道、是否要裁切或调整色彩，以及人工同意的确切使用范围。出版前还要按用途核对第三方权利、商标、肖像及适用地区的限制；缺证据或用途超出记录时不放入出版包。
3. 获准后，记录原始下载的文件名或版本、原文件 SHA-256；如果裁切、缩放或转色，再记录操作说明及衍生 PNG 的独立 SHA-256。把原始证据记录保存为单独的本地文件，再计算它自己的 SHA-256。不要把预览图、缩略图或临时截图的摘要冒充原文件摘要。
4. 章题底纹只适合装饰，不承载必须阅读的信息。实机和印样未验之前，先用实际 EPUB 样书检查窄屏、放大字、深浅主题、关闭样式后的顺序和署名，并确认该素材没有干扰正文。

## 用现有离线流程试排

用[本地素材登记表](LOCAL-ASSET-REGISTRY.md)的现有格式，把衍生 PNG 和证据文件放在登记表旁。登记 `source_label`、图注需显示的 `credit`、人工记录的 `human_use_scope`、两份文件各自的摘要。选择明确的登记 ID 和同一用途范围，生成[开场图或段后插图](CHAPTER-OPENER-FIGURE.md)清单。工具校验摘要、把登记署名放进图注，不会替作者选图或审核授权。

多章各一张图时，用[清单合并命令](COMBINE-FIGURE-MANIFESTS.md)合并作者已选实例。若只需要装饰性[章题底纹](AUTHORED-CHAPTER-WATERMARK.md)，使用核对后的 PNG 摘要、确切章题和可见署名明确填写底纹清单；不要沿用插图清单或假设工具会自动转移授权记录。交付时按[出版素材核对](PUBLISHER-ASSET-PREFLIGHT.md)核对支持的图文位置及本地证据，底纹另核对包内资源和阅读效果。

建议先试 Paper 001：在选定章节做一张轻量纸纹样书，先看正文对比和纹理有没有抢视线，再决定是否扩大使用。
