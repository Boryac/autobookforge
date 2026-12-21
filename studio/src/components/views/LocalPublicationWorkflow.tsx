import { useId } from 'react';
import { LocalPublisherReview } from './LocalPublisherReview';
import { isTauri } from '../../ipc';
import { useStudio } from '../../state/store';

export function LocalPublicationWorkflow() {
  const control = useId();
  const { lang, options, setOptions, busy, report } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  if (!isTauri()) return <p className="panel-subtitle" style={{ marginTop: 8 }}>
    {t('网页版仅用于预览示例；真实离线精排和文件导出请使用桌面版。', 'Browser Studio previews samples. Use the desktop app for real offline editorial exports.')}
  </p>;
  const enabled = !!options.local_quality;
  const result = enabled ? report?.local_quality : null;
  return <section style={{ margin: '10px 0' }} aria-label={t('出版流程', 'Publication workflow')}>
    <label htmlFor={control}>{t('出版流程', 'Publication workflow')}</label>{' '}
    <select id={control} value={enabled ? 'local' : 'standard'} disabled={busy}
      onChange={e => setOptions({ local_quality: e.target.value === 'local' })}>
      <option value="local">{t('本地精排（默认）', 'Offline editorial (default)')}</option>
      <option value="standard">{t('标准导出', 'Standard export')}</option>
    </select>
    <p className="panel-subtitle">{enabled
      ? t('不用大模型。只在导出副本中做保守的 Unicode 规范化；词句与标点问题列为待审，不自动修改。EPUB 加入章首版式，PDF 沿用原排版；产物另存到新的目录，原稿和标准产物不覆盖。',
          'No LLM. Only conservative Unicode normalization is applied to the export copy. Wording and punctuation findings are flagged for review, not changed. EPUB gets chapter treatments; PDF uses the existing layout. A new output folder keeps the source and standard artifacts untouched.')
      : t('按现有样式直接导出，不启用本地精排的逐章版式或机械精校。', 'Exports with the existing layout, without the offline chapter designs or mechanical pass.')}</p>
    {result && <details>
      <summary>{t('上一次本地精排结果', 'Last offline editorial result')}</summary>
      <p>{t(`规范化 ${result.normalization_count} 处；预检提醒 ${result.preflight_warning_count} 条。`,
        `${result.normalization_count} Unicode normalizations; ${result.preflight_warning_count} preflight warnings.`)}</p>
      {result.review && <>
        <p>{t(`待审 ${result.review.total} 条，未自动修改。`, `${result.review.total} findings for review; none were changed automatically.`)}</p>
        <p>{t(`扫描读取 ${result.review.scanned_blocks} 个正文块。非正文 ${result.review.non_paragraph} 块、受保护 ${result.review.source_protection} 块、结构复杂或不确定 ${result.review.structured_or_ambiguous} 块未做规则检查。`,
          `Inspected ${result.review.scanned_blocks} body blocks. Rules did not run on ${result.review.non_paragraph} non-body, ${result.review.source_protection} protected, or ${result.review.structured_or_ambiguous} structured/ambiguous blocks.`)}</p>
        {result.review.coverage_limited && <p>{t(`达到扫描上限，另有 ${result.review.budget} 块未扫描；待审数不代表全书问题总数。`,
          `The scan limit left ${result.review.budget} blocks unscanned. The count is not a whole-book total.`)}</p>}
        {result.review.items_truncated && <p>{t('审计只列出前 64 条定位；计数仍包含本次扫描的全部命中。',
          'The audit lists locations for the first 64 findings; its count includes all findings from this scan.')}</p>}
      </>}
      {result.bounded_skips > 0 && <p>{t(`${result.bounded_skips} 段因扫描上限未处理。`, `${result.bounded_skips} paragraphs skipped at scan limits.`)}</p>}
      {result.epub_editorial && <p>{t(`EPUB 章首版式：${result.designed_chapters} 章。`, `EPUB chapter treatments: ${result.designed_chapters} chapters.`)}</p>}
      {result.pdf_standard_layout && <p>{t('PDF 沿用原排版。', 'PDF uses the existing layout.')}</p>}
      {result.audit_path && <p style={{ overflowWrap: 'anywhere' }}>{t('精排审计：', 'Editorial audit: ')}<code>{result.audit_path}</code></p>}
    </details>}
    <LocalPublisherReview />
  </section>;
}

