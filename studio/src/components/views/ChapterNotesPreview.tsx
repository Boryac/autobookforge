import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ChapterDto } from '../../types';
import { chapterNotes } from '../../core/chapterNotes';

export function ChapterNotesPreview({ chapter, lang }: { chapter: ChapterDto | undefined; lang: string }) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const popupId = useId();
  const [requested, setRequested] = useState(false);
  const [open, setOpen] = useState<{ chapter: ChapterDto; key: string } | null>(null);
  const opener = useRef<HTMLButtonElement | null>(null);
  const referenceButtons = useRef(new Map<string, HTMLButtonElement>());
  const latestChapter = useRef(chapter);
  latestChapter.current = chapter;
  const [definitionLimit, setDefinitionLimit] = useState(40);
  const close = useRef<HTMLButtonElement | null>(null);
  const result = useMemo(() => requested && chapter ? chapterNotes(chapter) : null, [chapter, requested]);
  const active = open && open.chapter === chapter ? open.key : null;
  const title = t('本章注释预览', 'Chapter annotation preview');

  useEffect(() => {
    setOpen(null);
    opener.current = null;
    setDefinitionLimit(40);
  }, [chapter]);

  useLayoutEffect(() => {
    if (active) close.current?.focus();
  }, [active]);

  function dismiss() {
    opener.current?.focus();
    setOpen(null);
  }

  if (!chapter) return null;
  return <section aria-label={title} style={{ marginBlock: 8 }}>
    <button type="button" className="btn-secondary" aria-expanded={requested} onClick={() => {
      setRequested(v => !v);
      setOpen(null);
    }}>{title}</button>
    {requested && result?.status === 'limit' && <p role="status">
      {t('本章超出预览范围，不显示部分匹配。', 'Chapter exceeds the preview limit. No partial matches are shown.')}
    </p>}
    {requested && result?.status === 'ready' && <>
      <p>{t('仅核对本章显式编号注释，不影响原文或导出。', 'Checks explicitly numbered notes in this chapter only. The manuscript and exports are unchanged.')}</p>
      {!result.refs.length && <p role="status">{t('本章未找到显式注号。', 'No explicit note references in this chapter.')}</p>}
      {!!result.unreferenced && <p>{t(`未引用的注释编号：${result.unreferenced}`, `Note numbers without references: ${result.unreferenced}`)}</p>}
      <ol style={{ maxHeight: 360, overflow: 'auto' }}>{result.refs.map(ref => {
        const key = `${ref.blockIndex}:${ref.offset}`;
        return <li key={key} style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
          <small>{t(`第 ${ref.blockIndex + 1} 块 · `, `Block ${ref.blockIndex + 1} · `)}</small>
          {ref.before}
          {ref.state === 'linked' ? <button type="button" className="tag-pill"
            ref={node => { if (node) referenceButtons.current.set(key, node); else referenceButtons.current.delete(key); }}
            aria-expanded={active === key} aria-controls={active === key ? popupId : undefined}
            onClick={e => {
              opener.current = e.currentTarget;
              setOpen({ chapter, key });
            }}>{ref.marker}</button> : <code>{ref.marker}</code>}
          {ref.after}
          {ref.state !== 'linked' && <small>{ref.state === 'duplicate'
            ? t(' · 定义重复', ' · Duplicate definitions')
            : t(' · 缺少有效定义', ' · Missing note definition')}</small>}
          {active === key && ref.state === 'linked' && <div id={popupId} role="region"
            aria-label={t(`注释 ${ref.number}`, `Note ${ref.number}`)} className="glass-card"
            style={{ padding: 10, marginBlock: 6, maxHeight: 220, overflow: 'auto' }}
            onKeyDown={e => { if (e.key === 'Escape') { e.stopPropagation(); dismiss(); } }}>
            <div>{ref.note}</div>
            <button type="button" className="btn-secondary" ref={close} onClick={dismiss}>
              {t('返回注号', 'Return to reference')}
            </button>
          </div>}
        </li>;
      })}</ol>
      {result.definitions.length > 0 && <section aria-label={t('原文注释定义', 'Authored note definitions')}>
        <h4>{t('原文注释定义', 'Authored note definitions')}</h4>
        <ol>{result.definitions.slice(0, definitionLimit).map(row => <li key={row.blockIndex}>
          <strong>[^{row.number}] {' / '}{t('内容块', 'Block')} {row.blockIndex + 1}</strong>{' / '}
          {row.state === 'duplicate' ? t('重复定义，不提供链接', 'Duplicate definition; no links')
            : row.state === 'empty' ? t('空定义', 'Empty definition')
            : row.state === 'orphan' ? t('本章未引用', 'Unreferenced in this chapter')
            : t('已核实引用', 'Verified references')}
          {row.text && <div style={{ overflowWrap: 'anywhere' }}>
            {row.text.slice(0, 240).replace(/[\uD800-\uDBFF]$/, '')}{row.text.length > 240 ? '…' : ''}
          </div>}
          {row.references.map((ref, index) => <button type="button" className="btn-secondary"
            key={`${ref.blockIndex}:${ref.offset}`} onClick={() => {
              if (latestChapter.current === chapter) referenceButtons.current.get(`${ref.blockIndex}:${ref.offset}`)?.focus();
            }}>{t('前往引用', 'Go to reference')} {index + 1} {' / '}
            {t('内容块', 'Block')} {ref.blockIndex + 1}</button>)}
        </li>)}</ol>
        {definitionLimit < result.definitions.length && <button type="button" className="btn-secondary"
          onClick={() => setDefinitionLimit(current => current + 40)}>{t('显示更多定义', 'Show more definitions')}</button>}
      </section>}
    </>}
  </section>;
}
