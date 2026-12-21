import { useId, useState } from 'react';
import type { BookAst, ChapterRenameEntry } from '../../types';
import { DEFAULT_RENAME_PATTERN, MAX_RENAME_BATCH, planBatchRename } from '../../core/batchOutlineRename';

type Preview = { ast: BookAst; selected: Set<string>; pattern: string; entries: ChapterRenameEntry[] };

export function BatchOutlineRename({ ast, selected, busy, lang, apply }: {
  ast: BookAst; selected: Set<string>; busy: boolean; lang: 'zh' | 'en';
  apply: (entries: ChapterRenameEntry[]) => void;
}) {
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const id = useId();
  const [pattern, setPattern] = useState(DEFAULT_RENAME_PATTERN);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState('');
  const current = preview && preview.ast === ast && preview.selected === selected && preview.pattern === pattern ? preview : null;
  return <details style={{ marginTop: 6 }} onToggle={e => {
    if (!e.currentTarget.open) { setPreview(null); setError(''); }
  }}>
    <summary>{copy('批量重命名', 'Batch rename')}</summary>
    <p>{copy('此操作只改大纲标题，不改正文。{n} 按原稿顺序为选中章节编号，{title} 表示原大纲标题。',
      'Changes only outline titles, never manuscript text. {n} numbers the selection in manuscript order; {title} is the existing outline title.')}</p>
    <form onSubmit={e => {
      e.preventDefault();
      if (busy) return;
      setPreview(null); setError('');
      try { setPreview({ ast, selected, pattern, entries: planBatchRename(ast.chapters, selected, pattern) }); }
      catch (error) {
        const kind = error instanceof Error ? error.message : '';
        setError(kind === 'pattern'
          ? copy('请使用 {n} 或 {title}，不要使用其他花括号。', 'Use {n} or {title}; no other braces are supported.')
          : kind === 'unchanged'
            ? copy('预览中没有标题变化。', 'The proposed titles have not changed.')
            : kind === 'title'
              ? copy('标题不能为空、含控制字符或超过 512 字节。', 'Titles must be nonempty, free of control characters and no longer than 512 bytes.')
              : copy('请选择 2–200 个有效章节。', 'Select 2–200 valid chapters.'));
      }
    }}>
      <label htmlFor={id}>{copy('批量标题格式', 'Batch title pattern')}</label>{' '}
      <input id={id} value={pattern} maxLength={240} disabled={busy} onChange={e => { setPattern(e.target.value); setError(''); }} />{' '}
      <button className="btn-secondary" disabled={busy || selected.size < 2 || selected.size > MAX_RENAME_BATCH}>
        {copy('预览标题修改', 'Preview title changes')}
      </button>
    </form>
    {error && <p role="alert">{error}</p>}
    {preview && !current && <p role="status">{copy('大纲、选区或格式已改变。请重新预览。', 'The outline, selection or pattern changed. Preview again.')}</p>}
    {current && <div>
      <table aria-label={copy('标题修改预览', 'Proposed title changes')}>
        <thead><tr><th>{copy('原大纲标题', 'Current outline title')}</th><th>{copy('新大纲标题', 'Proposed outline title')}</th></tr></thead>
        <tbody>{current.entries.map(row => <tr key={row.chapter_id}><td>{row.expected_title}</td><td>{row.title}</td></tr>)}</tbody>
      </table>
      <button type="button" className="btn-secondary" disabled={busy} onClick={() => {
        setPreview(null); apply(current.entries);
      }}>{copy('确认批量重命名', 'Confirm batch rename')}</button>{' '}
      <button type="button" className="btn-secondary" onClick={() => setPreview(null)}>{copy('取消预览', 'Cancel preview')}</button>
    </div>}
  </details>;
}

