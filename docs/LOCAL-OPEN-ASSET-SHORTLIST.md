# 现有馆藏图和底纹：来源核对不等于使用批准

这份清单只针对旧版 AutoBookForge 目录下的两个专用素材文件夹：`assets/premium-open-art`、`assets/premium-textures`。没有从参考 EPUB、MOBI 或 AZW3 中提取任何内容；也没有下载或安装新素材。新版工作副本不自动继承这些图片。

```powershell
python tools/audit_local_open_assets.py "C:\Users\22334\Desktop\autobookforge"
```

本次实际结果：**7 项来源与本地文件精确匹配，0 项有独立使用决定**。五张馆藏 JPEG、两张装饰 PNG 均重核了实际字节、且图片尺寸与快照一致；两张纸纹各自的原始颜色图也符合记录。图片和来源记录的摘要见[可机读清单](LOCAL-OPEN-ASSET-SHORTLIST.json)。

| 在场素材 | 建议范围，不是批准 | 官方记录 |
| --- | --- | --- |
| 波纹型版、梅花与波浪扇面、莨苕叶 | 古典卷首、小幅装饰或建筑章首的参考。旧记录只保留原图，不等于裁切版或成品图已批准。 | [波纹型版](https://www.metmuseum.org/art/collection/search/70033)、[扇面](https://www.metmuseum.org/art/collection/search/54400)、[莨苕叶](https://www.metmuseum.org/art/collection/search/342932)标为公共领域；[Met 开放获取政策](https://www.metmuseum.org/hubs/open-access)。 |
| 颜辉《月下梅花》 | 副扉页居中小图校样，保留图框和署名，不改作满版底图。 | [Cleveland 1978.49](https://www.clevelandart.org/art/1978.49)及[官方开放获取政策](https://www.clevelandart.org/open-access)；精确 rendition 的 CC0 记在本地来源快照。 |
| Alfred Stieglitz《The Hand of Man》 | 铁路史或虚构铁路章节的主题图；不能当作虚构站点的实景。 | [Getty 作品页](https://www.getty.edu/art/collection/object/104JBV)及[开放内容政策](https://www.getty.edu/projects/open-content-program/)；这份印本的 CC0 来自本地 IIIF 留存记录，本轮没有重新取得该条 IIIF 响应。 |
| ambientCG Paper001、Paper003 | 用已在场的小 PNG 做章题浅底纹，不压正文；不嵌入原始材质包。 | [Paper001](https://ambientcg.com/view?id=Paper001)、[Paper003](https://ambientcg.com/view?id=Paper003)及[官方 CC0 政策](https://docs.ambientcg.com/license/)。 |

## 想采用其中一项时

先人工打开确切图像，决定它是否适合该书、该章节和该位置。另存使用记录 JSON：`schema` 为 `autobookforge.local-open-asset-use-decisions.v1`，填写清点报告的 `catalog_sha256`，`decisions` 数组中每项填写 `id`、`asset_sha256`、`provenance_sha256`、原有 `role`、本次 `scope`、`decision`（`accept` 或 `veto`）、`reviewer` 及 `reason`。使用 `--scope`、`--decisions` 与 `--decisions-sha256` 指向这份独立记录，工具只重核，不替人批准。

确认后，仅把批准的文件和独立证据送入[本地素材登记](PREPARE-LOCAL-ASSET-INTAKE.md)。馆藏 JPEG 若要用于当前 EPUB 插图，先做并审阅目标用途的 PNG 衍生版，不能把原 JPEG 的摘要用作衍生版的摘要；可参考[非破坏性衍生流程](PREPARE-ASSET-DERIVATIVES.md)。现有纸纹 PNG 通过[章首底纹清单](AUTHORED-CHAPTER-WATERMARK.md)按准确章号和章名引用。来源页面说明、个人选用记录与实际使用权是三回事，报告不作法律、印刷或出版批准。
