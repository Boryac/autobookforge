# 从旧翻译记忆查找可复用的译文

当新书里出现以前译过的一段，可以让 AutoBookForge 在你指定的本地翻译记忆里查找**原文完全相同、语言版本也相同**的已审阅译文。它只给建议，不会改书稿、不把建议标成已审阅，也不联网上传。

## 快速开始

1. 准备当前工程，以及一到八份你信任的旧翻译记忆。旧记忆可直接使用旧工程里的 `.abf-translation-memory.json`。
2. 在当前工程的同名文件里，找到 `paragraphs` 下的段落 ID。把该条目的 `source_revision`、`fingerprint`、`source_language` 抄到查询里，新增目标语言。别从旧记忆里抄这三个值。
3. 把查询另存成 UTF-8 的 `query.json`，并运行：

```powershell
abf translation .\current-book suggest .\query.json --reference .\old-book\.abf-translation-memory.json --out suggestions.json
```

`suggestions.json` 会写到当前工程里，必须是新文件名。要查询第二份记忆，重复写一个 `--reference`。

```json
{
  "schema_version": 1,
  "queries": [
    {
      "paragraph_id": "chapter-1:paragraph-1",
      "source_revision": 3,
      "source_blake3": "替换为当前段落记录里的 fingerprint",
      "source_language": "en-GB",
      "target_language": "fr-FR"
    }
  ]
}
```

## 怎么读建议

- `suggestion`：找到一致的已审阅译文。先核对上下文，再决定要不要录入。
- `conflict`：不同参考记录给出的译文不一致。不会替你选一个。
- `missing`：没有符合条件的译文；`fr-FR` 不会自动用 `fr-CA` 替代。
- `stale_anchor` / `unregistered_anchor`：查询和当前记忆记录不符，重新核对段落与修订。已有草稿、已审阅或过期译文也只报状态，不改内容。

匹配依据是你提供的本地记忆记录，不会重新打开书稿验证当前正文。只使用你信任的文件；文件里的“已审阅”状态不是来源认证，新建议仍需人工复核。


## 把已审阅段落交给本地翻译工具（TMX）

如果另一个翻译工具支持纯文本 TMX，可以只导出你明确选定的双语段落。和上面的“建议”不同，TMX 只接受当前修订中已经审阅的译文，而且你要在清单中写出每段准确的原文。

```json
{
  "schema_version": 1,
  "source_language": "en-GB",
  "target_language": "fr-FR",
  "units": [
    {
      "paragraph_id": "chapter-1:paragraph-1",
      "source_revision": 3,
      "source_text": "The bell marks noon."
    }
  ]
}
```

```powershell
abf translation .\current-book export-tmx .\tmx-selection.json --out reviewed-fr.tmx
```

把段落 ID、修订号和原文换成自己的实际记录。所选段落有一条原文不匹配、未审阅或已过期，就不会生成文件。TMX 含你选定的原文和译文；文件只留在本地，不覆盖已有文件。这里保留文字和来源校验值，不保留排版，也不代表任何第三方工具已完成导入。


## 检查返回的 TMX，不写入译文

```powershell
abf translation .\current-book inspect-tmx .\returned-fr.tmx
```

只支持 AutoBookForge 的纯文本 TMX 1.4 子集，要求保留每段的 ID、原文修订号和指纹。若其他工具删除了这些字段、加了行内标记或改变了文件结构，检查会拒绝该文件。命令只在终端按文件中的段落顺序给出状态，不显示书稿或译文，也不会登记草稿、更新翻译记忆或批准出版。

- `exact_local_reviewed_match`：与当前本地已审阅译文完全相同。
- `differs_from_local_reviewed` / `requires_local_review`：与已审阅译文不同，或尚无当前已审阅译文。请人工确认。
- `unknown_unit` / `stale_or_different_source` / `source_digest_mismatch`：未找到段落，或原文/修订不一致。不要当作可直接使用的译文。


## 把 TMX 改稿整理成审阅回传

若交接时保留了原始 `handoff.json`，可以把翻译工具返回的 AutoBookForge 纯文本 TMX 整理成回传文件，再用已有命令查看前后差异：

```powershell
abf translation .\current-book prepare-tmx-return .\returned-fr.tmx --handoff handoff.json --out returned-fr.json
abf translation .\current-book preview-return --handoff handoff.json --returned .\current-book\returned-fr.json --out checked-fr.json
```

必须使用交接时保留的原始清单，而不是由对方重新生成的版本。任何回传段落未选入原清单、原文或修订不符，或者项目里已有译文在交接后改变，都会停止并保留现有文件。回传和预览都包含译文，请按书稿资料保管。整理和预览不会修改翻译记忆，也不会批准译文。
