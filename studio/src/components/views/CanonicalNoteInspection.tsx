import { useMemo, useState } from 'react';
import { inspectCanonicalNoteLinks } from '../../core/canonicalNoteLinks';

export function CanonicalNoteInspection({ html, lang }: { html: string; lang: string }) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [open, setOpen] = useState(false);
  const audit = useMemo(() => open ? inspectCanonicalNoteLinks(html) : null, [html, open]);
  const labels = {
    invalid_reference: t('无效或非本文档的引用', 'Invalid or non-local reference'),
    missing_target: t('缺少目标', 'Missing target'),
    duplicate_id: t('编号重复', 'Duplicate ID'),
    non_note_target: t('目标不是注释', 'Target is not a note'),
    missing_return: t('缺少返回此处的链接', 'Missing return link'),
    duplicate_return: t('返回链接重复', 'Duplicate return link'),
  };
  return <details aria-label={t('注释链接检查', 'Note-link inspection')}
    style={{ padding: 8 }} onToggle={e => setOpen(e.currentTarget.open)}>
    <summary>{t('检查 HTML 注释链接', 'Inspect HTML note links')}</summary>
    <p>{t('只检查当前 HTML 的双向链接，不代替阅读器或无障碍实测。', 'Checks links in this HTML only, not real-reader behavior or accessibility.')}</p>
    {audit?.status === 'limit' && <p role="status">{t('文档超出检查上限，未输出部分结果。', 'Document exceeds the inspection limit. No partial results.')}</p>}
    {audit?.status === 'checked' && <>
      <p role="status">{audit.references
        ? t(`${audit.references} 处引用，${audit.reciprocal} 处可原路返回。`, `${audit.references} note references; ${audit.reciprocal} round-trip links.`)
        : t('未找到带注释语义的引用。', 'No semantic note references found.')}</p>
      {audit.references !== audit.reciprocal && <ul>
        {Object.entries(audit.reasons).filter(([, count]) => count > 0)
          .map(([reason, count]) => <li key={reason}>{labels[reason as keyof typeof labels]}: {count}</li>)}
      </ul>}
    </>}
  </details>;
}
