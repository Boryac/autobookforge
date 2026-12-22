# 不调用模型：由明确原文标记生成组合排版候选

仅当作者原稿本身已经用明显的字面标记写出结构时，才建议自动将其交给出版引擎：

- 访谈：2–4 组相邻的 `问：...`、`答：...` 两行；标记文字也是原文，保留不删。不能猜测普通小说对白。
- 时间线：一行 `时间线：...`，紧接 2–8 组相邻 `日期：...`、`事件：...`。不推断时间，不替作者排序。
- 每章最多一处明确结构。在同一章有多个候选、超限或选段重复时，该章暂缓。至少需要两个不同类型的明确章节，才会生成组合清单。

作者明确选择一个原稿、完整摘要和已有 Python 样式：

```powershell
$env:PYTHONPATH='src'
$source='book.txt'
$sha=(Get-FileHash -Algorithm SHA256 -LiteralPath $source).Hash.ToLowerInvariant()
python tools/propose_explicit_layout.py $source --sha256 $sha --style marginal --out suggested-design
```

只处理有界本地 UTF-8 TXT（不超过 512 KiB、12,000 行）。原始编号先检查，候选经真实 Python 离线 dry-run 按最终结构再次核验；无法准确定位就拒绝生成。新目录里保存 `design.json`、明确选中的子清单和精确摘要回执。选中的作者正文位于本地清单，不应公开分享私有稿件。不会覆盖源文件或生成新 EPUB；作者看到清单后，可明确决定是否执行已有组合导出。普通原稿或含糊标签保持原样，不调用模型来填空。

```powershell
autobookforge convert book.txt --style marginal --authored-composition suggested-design/design.json --format epub --correct-level 0 --no-llm -o ./chosen-design
```

该工具不等于自动判断审美、稿件内容正确、素材权利或出版合格。选择指纹过期后需重做。
## 可选：明确指定对话气泡的两位说话人

只有同时提供两个不同的原文姓名，才会尝试生成对话气泡候选：

```powershell
python tools/propose_explicit_layout.py $source --sha256 $sha --style marginal --out suggested-dialogue --left-speaker '岚' --right-speaker '舟'
```

原稿必须已经有连续的「一行姓名、下一行原话」格式，例如：

```text
岚
钥匙已经放好。
舟
我会回来取走。
```

一个选段限 2–8 轮，两个姓名都须出现；姓名按整行字面匹配。中间不能插入空行，不猜说话人，不去掉冒号或姓名旁边的空格，也不改写原话。原话不能借用访谈、时间线或章节结构标记。原稿或排版视图中不能有重复、歧义的同一选段；同一章出现多个候选、残缺轮次或同时触发不同结构时暂不采用。回执记录指定的左右姓名及生成的子清单摘要，候选仍须经过真实 dry-run，不修改原稿或自动导出 EPUB。未提供姓名时，访谈和时间线的原规则不变。
## 可选：连同已经选好的章首图做预检

先按[章首图清单](CHAPTER-OPENER-FIGURE.md)准备现成的 2–8 张 PNG，明确写入每张图的章号、完整章名、图注、替代文字和 PNG 摘要，再同时提供清单路径及清单文件自身的摘要：

```powershell
$openers='assets/openers.json'
$openersSha=(Get-FileHash -Algorithm SHA256 -LiteralPath $openers).Hash.ToLowerInvariant()
python tools/propose_explicit_layout.py $source --sha256 $sha --style marginal --out illustrated-design --left-speaker '岚' --right-speaker '舟' --opener-manifest $openers --opener-sha256 $openersSha
```

工具只接受作者已选定的章首图集合，不挑图、不生成图，也不把正文插图移到章首；混入段落插图、摘要变动或章号/章名定位失败都会拒绝。预检使用真实离线导出路线的 dry-run，原始清单和 PNG 只在临时核验目录中冻结，候选目录只保留原清单文件名、清单摘要、各 PNG 文件名和对应摘要，不复制素材或修改原件。没有提供章首图时，原有无图流程不变。

人工确认后若另行导出，请使用生成的 `design.json` 和原来的 `$openers`，重新核对素材摘要。预检并不证明版权、视觉质量或可出版性。

### Explicit technical procedures

A chapter may also contain one consecutive, literal block of author-written rows:

- `流程：标题`
- zero to two `准备：内容` rows
- two to eight `步骤：内容` rows
- one `核验：内容` row
- optional one `注意：内容` row

Keep each row adjacent and nonempty. The markers and their entire contents remain visible in the EPUB; the engine produces a semantic procedure with preparation and ordered steps. Missing, repeated, interrupted, or competing marked blocks hold the entire chapter rather than guess. The proposal still requires at least two distinct structure types, performs only a deterministic dry-run, and never publishes or rewrites the manuscript.

### 明确作者标记的系统面板

当一章作者写有单独的 `【系统】标题`，并紧接 1–8 行非空 `状态：`、`记录：`、`提示：`、`任务：`、`进度：` 或 `奖励：` 原文时，可以候选化为系统面板。原文标题、字段及内容全部原样保留，绝不生成数值、状态、动画，也不把引号里的普通对白改为面板。重复标题、断开的字段、空字段、与其他同章结构竞争等保持待审。仍要求整书至少两种不同明确结构，实际生产 dry-run 后由作者选择再导出。

## 可选自动建议样式（不用 LLM）

将 --style marginal 换成 --style auto 只会推荐已注册且实际验证的候选。若至少两个明确选段属于某一类型，且占所有已选结构至少三分之二，选择与其匹配的访谈、年谱、工序、轻文或叙语候选。若结构混合，或存在未采用的歧义章节，保守采用通用侧题候选；缺少足够明确原文仍拒绝，不从题材名称、语气或普通对白臆测。实际 dry-run 使用所推荐样式与全部确切清单，然后仅写候选回执。回执记录各结构数量、选择原因、策略版本和仍需作者核对。不是审美判断，也不自动生成或批准成品。人工另行选择当前回执的 style 及 design.json 即可运行原生导出。

实际三章合成稿：两个作者明确访谈、一处时间线，推荐 interviewdesk，回执记录匹配数量与 dominant_verified_structure。只做 dry-run 时无 EPUB；明确另行选择回执样式后，实际 EPUB SHA-256 fae4630c8128c7a83d65dba04d97a2672c722f2d150366df677d9900c2e75b17，原稿完全未改，归档包含当前访谈 CSS，原始结构自检通过。混合平票或含歧义章测试回到 marginal，不把自动推荐当作视觉或出版批准。
