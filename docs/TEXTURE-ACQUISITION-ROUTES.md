# 底纹采购与自制：四条可核验的上游路线

先决定需要的是纸纤维、布面，还是能够重复生成的底纹。这里列的是 **2 个素材库 + 2 个创作工具**，不是四个已经接入的引擎。没有新增下载、安装、授权或内置素材。馆藏插图与装饰图样见[内页插图来源](OPEN-ASSET-SOURCES.md)，已经在本机核过摘要的资源见[本地短名单](LOCAL-OPEN-ASSET-SHORTLIST.md)。

| 路线 | 用在书里的地方 | 上游证据与限制 |
| --- | --- | --- |
| ambientCG 素材库 | [Paper 003](https://ambientcg.com/view?id=Paper003) 的纸褶适合书札、散文或卷首小区域；从项目中确实需要的基础色图开始，不把整套 3D 材质作为电子书依赖。 | [官方 CC0 条款](https://docs.ambientcg.com/license/)。记录素材 ID、所选档案和成员名；同一素材的原图、降采样图和不同分辨率不算三种来源。 |
| Poly Haven 素材库 | [Book Pattern](https://polyhaven.com/a/book_pattern) 是哑光粗平纹布面，优先考虑封面板或分卷页；不要直接铺到细小正文下。 | 条目本身标注 CC0，参见[官方素材许可及网站使用边界](https://polyhaven.com/license)。记录准确素材、成员与摘要；站点品牌、合作内容不能按素材许可推断。 |
| GIMP 3.0 创作工具 | [Solid Noise](https://docs.gimp.org/3.0/en/gimp-filter-noise-solid.html) 可生成灰阶细纹，启用可平铺和固定随机种子，适合轻微粗糙度、边缘晕染和装饰过渡。 | [GIMP 文档中的软件 GPL](https://docs.gimp.org/3.0/en/introduction.html)不是导出素材的许可凭据。留存版本、种子、尺度、细节、预设、输出文件摘要；不从示例或默认素材推断授权。 |
| Blender 创作工具 | [Wave Texture 5.2 LTS 节点](https://docs.blender.org/manual/en/latest/modeling/geometry_nodes/texture/wave.html)可用扭曲的带状或环状图案做细波、套线和横切面；优先导出单张静态二维 PNG。 | [官方 GPL 与用户创作作品说明](https://www.blender.org/about/license/)。保留确切版本、节点图、参数和任何导入图像的单独记录。应用许可不会改变第三方输入的使用限制，不把 Blender 当成 AutoBookForge 运行依赖。 |

## 已经有源文件时，怎样落到一本书

1. 先确定装饰用途与具体页位，再记录每个文件的上游条目、授权说明、取得日期、原文件名与 SHA-256。自制纹理则记录工具、版本、完整参数和有无外部输入。公开来源说明和项目内实际人工同意是两份证据。
2. 保持原始文件不变；若明确授权并需要转换，分别记录原件和派生件摘要。现有[派生工作流](PREPARE-ASSET-DERIVATIVES.md)只接收明确选定的本地静态 PNG/JPEG，输出独立 PNG；HDR、3D 节点、材质压缩包和整库不能直接送入 EPUB。
3. 初筛小幅章首底纹从约 384–720 像素宽开始，这是体积建议，不是印刷标准。按实际尺寸验证有效像素密度和深浅背景可读性。普通纸纹不要把整页塞满，也不要放在浅色正文背后。导出必须满足现有清单的单图/整册体积与像素限制。
4. 通过[本地登记](LOCAL-ASSET-REGISTRY.md)保存 PNG、证据摘要、可见署名和明确用途。需要混用已登记底纹时，按[放置清单](PREPARE-REGISTERED-WATERMARKS.md)准备，并核对适用来源角色与独立同意。这个现成的严格入口只认已经列档的外部候选；新来源不是自动可用，未经核对保持 HOLD。关闭样式时，不应丢失任何正文信息。

短期优先比较**已有**纸纹和内置程序纹样；布面与上游工具属于候选路线。不要为了凑数先引入大型素材或工具。
