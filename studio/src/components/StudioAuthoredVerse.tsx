import { useState, type ReactNode } from 'react';
import { prepareVerseManifest, type StudioVerseManifest } from '../core/authoredVerseManifest';

export function StudioAuthoredVerse({ lines, current, busy, chapterTitle, save, companion }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string;
  save: (manifest: StudioVerseManifest) => void;
  companion?: (manifest: StudioVerseManifest) => ReactNode;
}) {
  const [first, setFirst] = useState('');
  const [stanzas, setStanzas] = useState('');
  const [counts, setCounts] = useState<string[]>([]);
  const chosen = first !== '' && counts.length > 0 && counts.every(Boolean);
  const preview = chosen && current() ? prepareVerseManifest(lines, Number(first), counts.map(Number)) : null;
  if (lines.length < 2) return <p role="status">诗节至少需要两行非空原文。</p>;

  return <section aria-label="选择诗节原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择第一行与诗节数，再指定每节包含的原文行数。空行不自动切节，不合并、续写或重排诗行。</p>
    <label>首个诗行所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setStanzas(''); setCounts([]); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -1).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>诗节数 <select value={stanzas} disabled={busy || first === ''} onChange={event => {
      if (current()) {
        const value = event.currentTarget.value;
        setStanzas(value); setCounts(Array.from({ length: Number(value) }, () => ''));
      }
    }}>
      <option value="">请选择 1–8 节</option>
      {[1, 2, 3, 4, 5, 6, 7, 8].filter(n => first !== '' && Number(first) + Math.max(n, 2) <= lines.length)
        .map(n => <option key={n} value={n}>{n} 节</option>)}
    </select></label>
    {counts.map((count, index) => {
      if (!counts.slice(0, index).every(Boolean)) return null;
      const start = counts.slice(0, index).reduce((row, value) => row + Number(value), Number(first));
      const remaining = counts.length - index - 1;
      return <div key={index}>
        <p style={{ whiteSpace: 'pre-wrap' }}>第 {index + 1} 节从第 {start + 1} 行开始：{lines[start]}</p>
        <label>第 {index + 1} 节诗行数 <select value={count} disabled={busy} onChange={event => {
          if (!current()) return;
          const value = event.currentTarget.value;
          setCounts(counts.map((prior, position) => position < index ? prior : position === index ? value : ''));
        }}>
          <option value="">请选择诗行数</option>
          {[1, 2, 3, 4, 5, 6, 7, 8].filter(n => start + n + remaining <= lines.length && (counts.length > 1 || n >= 2))
            .map(n => <option key={n} value={n}>{n} 行</option>)}
        </select></label>
      </div>;
    })}
    {chosen && !preview && <p role="status">诗行选段不唯一、字段超限或清单超过 16 KiB，不能下载。</p>}
    {preview && <section aria-label="诗节清单预览">
      <p>Studio 当前章节：{chapterTitle || '无标题章节'}；Python 清单章号（从 0 开始）：{preview.chapter_index}。</p>
      {preview.stanzas.map((stanza, index) => <section key={index} aria-label={'第 ' + (index + 1) + ' 诗节'}>
        <p style={{ whiteSpace: 'pre-wrap' }}>{stanza.join('\n')}</p>
      </section>)}
      <details><summary>核对诗节清单 JSON</summary><pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(preview, null, 2)}</pre></details>
      <p>只核对诗行与诗节，不预览 EPUB 成品。CLI 会重新核对最终分章和原文。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载诗节清单 JSON</button>
      {companion?.(preview)}
    </section>}
  </section>;
}
