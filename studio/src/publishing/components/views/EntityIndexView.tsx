import { useState } from 'react';
import { useStudio } from '../../state/store';
import { resolveMention, type EntityIndex } from '../../core/entities';

export function EntityIndexView({ index }: { index: EntityIndex }) {
  const { ast, lang, entityFocus, setEntityFocus, setLayout, setView } = useStudio();
  const [selection, setSelection] = useState('');
  const [shown, setShown] = useState(12);
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  if (!ast) return null;
  const focus = entityFocus?.source === ast ? entityFocus : null;
  const active = index.entries.find(item => item.id === (selection || focus?.entryId)) ?? index.entries[0];
  const mentions = active ? index.mentions.filter(mention => mention.candidate_ids.includes(active.id)) : [];
  return <section aria-label={t('术语与人物索引', 'Term and character index')} style={{ marginTop: 12 }}>
    <h3>{t('术语与人物索引', 'Term and character index')}</h3>
    {index.truncated && <p role="status">{t('较后的提及已截断。', 'Later mentions are not included.')}</p>}
    {!active ? <p>{t('未找到明确标记的术语或说话人。', 'No explicitly marked terms or speakers were found.')}</p> : <>
      <label>{t('查看条目', 'Entry')} <select value={active.id} onChange={e => { setSelection(e.target.value); setShown(12); }}>
        {index.entries.map(item => <option key={item.id} value={item.id}>{item.label} · {item.kind === 'term' ? t('术语', 'Term') : t('人物', 'Character')}</option>)}
      </select></label>
      <p>{active.confirmed_by_dictionary ? t('来自工程词典', 'Project dictionary') : t('来自原文标记，未确认身份', 'From source markers; identity not verified')} · {mentions.length}</p>
      {active.aliases.length > 0 && <p>{t('别名', 'Aliases')}：{active.aliases.join(' · ')}</p>}
      <ol>
        {mentions.slice(0, shown).map(mention => {
          const hit = resolveMention(ast, mention);
          const candidates = mention.candidate_ids.map(id => index.entries.find(entry => entry.id === id)?.label ?? id);
          return <li key={`${mention.anchor.chapter_id}:${mention.anchor.block_index}:${mention.start_utf16}`}>
            {mention.surface}{candidates.length > 1 ? ` · ${t('多个候选', 'Ambiguous candidates')}: ${candidates.join(' / ')}` : ''}{' '}
            {hit ? <button className="btn-secondary" onClick={e => {
              setEntityFocus({ source: ast, mention, entryId: active.id, candidates });
              setLayout({ chapterIdx: hit.chapterIndex });
              setView('layout', e.currentTarget);
            }}>{t('查看原文', 'View source')} · {hit.chapter.title} · {hit.blockIndex + 1}</button> : <small>{t('定位不可用', 'Anchor unavailable')}</small>}
          </li>;
        })}
      </ol>
      {shown < mentions.length && <button className="btn-secondary" onClick={() => setShown(count => count + 12)}>{t('更多提及', 'More mentions')}</button>}
    </>}
  </section>;
}

export function EntitySourcePanel() {
  const { ast, lang, entityFocus, setEntityFocus, setView } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  if (!ast || !entityFocus || entityFocus.source !== ast) return null;
  const hit = resolveMention(ast, entityFocus.mention);
  if (!hit) return null;
  const leading = Array.from(hit.text.slice(0, hit.start));
  const trailing = Array.from(hit.text.slice(hit.end));
  return <section aria-label={t('原文提及', 'Source mention')} className="glass-card" style={{ padding: 12, margin: '8px 0' }}>
    <strong>{hit.chapter.title} · {t('第 ', 'Block ')}{hit.blockIndex + 1}{lang === 'zh' ? ' 段' : ''}</strong>
    <p style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-wrap' }}>
      {leading.length > 60 ? '…' : ''}{leading.slice(-60).join('')}
      <mark>{hit.text.slice(hit.start, hit.end)}</mark>
      {trailing.slice(0, 60).join('')}{trailing.length > 60 ? '…' : ''}
    </p>
    {entityFocus.candidates.length > 1 && <p>{t('候选未消歧：', 'Unresolved candidates: ')}{entityFocus.candidates.join(' / ')}</p>}
    <button className="btn-secondary" onClick={e => setView('overview', e.currentTarget)}>{t('返回索引条目', 'Back to index entry')}</button>{' '}
    <button className="btn-secondary" onClick={() => setEntityFocus(null)}>{t('关闭定位', 'Close source mention')}</button>
  </section>;
}
