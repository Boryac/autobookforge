# 从 Book IR 生成静态阅读站

无外部依赖；从项目根目录运行，输入为明确选择的 Rust Book IR 或 Studio BookAst UTF-8 JSON。MS Windows 路径有空格时请加引号。

```powershell
node tools/web-reader/package.mjs --input "book.json" --out "new-trial-site" --trial-chapters 1
```

如章内还要截断，可加 `--last-chapter-paragraphs 3`。试读只写选中的章节和段落、书名、作者/书系；没有后续正文、未采纳的译文、源路径、简介、二进制素材、原稿文件或链接到隐藏全文。输出严格不能包含全部正文；单章书稿可指定较短的末章段数。须确实生成完整版本时，把试读参数替换成独立的 `--full`；完整版包含原稿正文和有填写的简介。

输出父目录须已存在，目标必须是新目录。CLI 只创建所需运行文件，现有文件或目录绝不覆盖。生成的首页包含书名及作者信息；同站目录可打开作者、书系、作品及阅读器。

本地预览（不部署）：

```powershell
python -m http.server 8765 --bind 127.0.0.1 --directory new-trial-site
```

打开 `http://127.0.0.1:8765/`。不自动托管、不绑定域名、不执行发行上传/购买资格校验。计划公开时只分发生成的试读目录，不要一起分发原始 JSON 或完整版。此 CLI 没有接入 Studio 导出界面。

```powershell
node --test tools/web-reader/package.test.mjs
```

## 从两个已获准的发行版本生成本地修订增量

生成前先分别打包旧、新版权限范围。打包器可通过 `--edition-id`、`--edition-label` 和 `--supersedes` 设置可区分且可核验的版本。比如旧版使用 `--edition-id v1 --edition-label 第一版`，新版使用 `--edition-id v2 --edition-label 修订版 --supersedes v1`；两次打包的试读/完整版模式必须一致。

```powershell
node tools/web-reader/revision-delta.mjs --before "old/catalog.json" --after "revised/catalog.json" --out "v1-v2.delta.json" --trial
```

完整授权版本须明确改用 `--full`。只给增量工具已经过审、可以交付的版本清单；不要用标成试读的完整原稿。试读增量禁止新增章节或扩大段落范围，只写按段位置变化的内容、必要版本元数据及校验值。V1 暂不支持多作品/多版本、嵌入绘本/作者注释、作品级元数据变更。输出文件必须不存在。

在旧版打开对应章节，选择「本地版本更新」里的增量 JSON。工具先校验旧版和目标正文摘要、试读/完整版范围及新版本，确认切换前不改变任何内容。旧版/批注仍保留。摘要校验只证明内容一致，不验证发行者身份或购买资格；没有远程推送、发行后台或授权检查。浏览器校验需要 HTTPS 或本地回环。

```powershell
node --test tools/web-reader/revision-delta.test.mjs
```
## 手动离线汇总阅读统计

由具备权限的操作者明确选择同一作品、同一发行版本的本地自愿导出文件。脚本不获取追踪数据，不收集真实身份，不上网。输入必须为阅读室原生 `version: 1` 本地计数 JSON；含字段如姓名、备注、时间、浏览器信息、IP 或原始事件的其他 JSON 会被拒收。先由发布者核对报告来源确实来自同一发行站点，并自行确认收集与用途得到许可；工具不登记或验证个人同意，也不能识别冒用同样 ID 的站点。

范围 JSON 示例（只使用出版标识，不放个人信息）：

```json
{"work_id":"local-book","edition_id":"sample","chapter_ids":["chapter-1","chapter-2"]}
```

```powershell
node tools/web-reader/aggregate-reading.mjs --scope scope.json --report report-a.json --report report-b.json --out counts.json --minimum 5
```

可重复传入 `--report`，每次运行最多 300 份。输出只能写到不存在的新文件。相同的报告内容会在内存合并，不产生可追踪指纹、唯一读者 ID 或去重日志；来自不同读者的相同报告也可能合并，不同报告也不代表不同读者。每份报告每章每指标最多贡献 100 次。只有某章的某项指标受到至少 5 份不同且非零的报告支持才发布；可设置更严格阈值。未达标指标、完全未达标章节和其名称都不出现在结果中，也不会写入总输入、去重数或剔除数。因此示例只有两份报告时输出为空。

这是离线阈值抑制，不是匿名性、合规性或差分隐私保证。不要用对同一人群多次生成的重叠汇总做差分，也不要公开原始报告。没有远程收集、报告身份核验、合规/同意服务或自动上传。

```powershell
node --test tools/web-reader/aggregate-reading.test.mjs
```