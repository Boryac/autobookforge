import { useState } from 'react';
import { prepareReferenceTableManifest, type StudioReferenceTableManifest } from '../core/authoredReferenceTableManifest';

export function StudioAuthoredReferenceTable({ lines, current, busy, chapterTitle, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string;
  save: (manifest: StudioReferenceTableManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [count, setCount] = useState('');
  const preview = first !== '' && count !== '' && current() ? prepareReferenceTableManifest(lines, Number(first), Number(count)) : null;
  if (lines.length < 3) return <p role="status">参考表至少需要表题、表头与一行数据。</p>;

  return <section aria-label="选择参考表原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择原稿表题与数据行数。表题下必须紧跟双列表头和 1–8 行数据，原文每行两列以 <code> | </code> 精确分隔。不推断表头、不修改数据。</p>
    <label>参考表表题所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setCount(''); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -2).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>参考表数据行数 <select value={count} disabled={busy || first === ''} onChange={event => {
      if (current()) setCount(event.currentTarget.value);
    }}>
      <option value="">请选择 1–8 行</option>
      {[1, 2, 3, 4, 5, 6, 7, 8].filter(n => first !== '' && Number(first) + n + 2 <= lines.length)
        .map(n => <option value={n} key={n}>{n} 行数据</option>)}
    </select></label>
    {first && count && !preview && <p role="status">表格原文重复、分隔符不精确、单元格超限或缺失，不能下载清单。</p>}
    {preview && <section aria-label="参考表清单预览">
      <p>Studio 当前章节：{chapterTitle || '无标题章节'}；Python 清单章号（从 0 开始）：{preview.chapter_index}。</p>
      <table style={{ width: '100%', tableLayout: 'fixed', whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
        <caption>{preview.caption}</caption>
        <thead><tr>{preview.header.map((cell, index) => <th key={index} scope="col">{cell}</th>)}</tr></thead>
        <tbody>{preview.rows.map(([left, right], index) => <tr key={index}>
          <th scope="row">{left}</th><td>{right}</td>
        </tr>)}</tbody>
      </table>
      <details><summary>核对清单 JSON</summary><pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(preview, null, 2)}</pre></details>
      <p>仅展示本地原文和清单，不是 EPUB 成品。CLI 会重新核对最终分章和原文。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载参考表清单 JSON</button>
    </section>}
  </section>;
}
