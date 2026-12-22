import { useId, useMemo, useState } from 'react';
import type { ChapterDto } from '../../types';
import { splitChapterPreview } from '../../core/splitChapterPreview';

export function ChapterSplitForm({ chapter, lang, busy, cancel, apply }: {
  chapter: ChapterDto; lang: 'zh' | 'en'; busy: boolean; cancel: () => void; apply: (at: number) => void;
}) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const id = useId();
  const [boundary, setBoundary] = useState('');
  const preview = useMemo(() => splitChapterPreview(chapter, boundary), [chapter, boundary]);
  const ready = preview && !preview.noteCheckLimited && preview.crossing.length === 0 && !busy;
  return <form aria-label={t('预览章节拆分', 'Preview chapter split')}
    style={{ display: 'grid', gap: 4, flex: 1, minWidth: 0 }}
    onKeyDown={e => {
      if (e.key === 'Escape' && !e.nativeEvent.isComposing && e.nativeEvent.keyCode !== 229) {
        e.preventDefault(); e.stopPropagation(); cancel();
      }
    }}
    onSubmit={e => { e.preventDefault(); if (ready) apply(preview.at); }}>
    <label htmlFor={id}>{t('在哪个块之后拆分', 'Split after block')}</label>
    <input id={id} autoFocus className="ir-rename" inputMode="numeric" value={boundary}
      pattern="[0-9]+" maxLength={8} onChange={e => setBoundary(e.target.value)}
      aria-describedby={`${id}-limit`} />
    <small id={`${id}-limit`}>{t(`1–${chapter.blocks.length - 1}；按原顺序分开内容，不改写文字。`,
      `1–${chapter.blocks.length - 1}; blocks keep their order and text.`)}</small>
    {preview && <>
      <p role="status" style={{ margin: 0 }}>{t(`前章 ${preview.left} 块，续章 ${preview.right} 块。`,
        `First chapter: ${preview.left} blocks. Continuation: ${preview.right} blocks.`)}</p>
      <small style={{ overflowWrap: 'anywhere' }}>{t('拆分前', 'Before split')}: {preview.before.kind} · {preview.before.excerpt}</small>
      <small style={{ overflowWrap: 'anywhere' }}>{t('拆分后', 'After split')}: {preview.after.kind} · {preview.after.excerpt}</small>
      {preview.crossing.length > 0 && <p role="alert">{t('此位置会分离章内注号和注释：', 'This split would separate a note and its reference: ')}
        {preview.crossing.join(', ')}</p>}
      {preview.noteCheckLimited && <p role="alert">{t('注释检查超过上限，无法安全拆分。', 'Note checking exceeded its limit. This split is unavailable.')}</p>}
      <small>{t('只检查表明编号且可匹配的章内注释。',
        'Only explicitly numbered, resolvable chapter notes are checked.')}{preview.unresolved > 0 && t(
        ` 原章有 ${preview.unresolved} 处注号未匹配。`, ` ${preview.unresolved} references were already unresolved.`)}</small>
    </>}
    <div><button type="button" className="btn-secondary" onClick={cancel}>{t('取消拆分', 'Cancel split')}</button>{' '}
      <button type="submit" className="btn-vermilion" disabled={!ready}>{t('应用拆分', 'Apply split')}</button></div>
  </form>;
}
