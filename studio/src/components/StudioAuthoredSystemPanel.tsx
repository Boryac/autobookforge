import { useState } from 'react';
import { prepareSystemPanelManifest, type StudioSystemPanelManifest } from '../core/authoredSystemPanelManifest';

export function StudioAuthoredSystemPanel({ lines, original, current, busy, chapterIndex, chapterTitle, save }: {
  lines: readonly string[]; original: readonly string[]; current: () => boolean; busy: boolean; chapterIndex: number;
  chapterTitle: string; save: (manifest: StudioSystemPanelManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [count, setCount] = useState('');
  const preview = first !== '' && count !== '' && current() ?
    prepareSystemPanelManifest(lines, original, chapterIndex, chapterTitle, Number(first), Number(count)) : null;
  if (lines.length < 2) return <p role="status">面板至少需要原有标题和一行内容。</p>;

  return <section aria-label="选择系统面板原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择作者已经写好的面板标题与紧随其后的 1–8 行。不会从普通对话猜测状态、提示或按钮，也不会生成动画。</p>
    <label>系统面板标题所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setCount(''); }
    }}>
      <option value="">请选择标题行</option>
      {lines.slice(0,-1).map((line, index) =>
        <option key={index} value={index}>本章正文第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>系统面板内容行数 <select value={count} disabled={busy || first === ''} onChange={event => {
      if (current()) setCount(event.currentTarget.value);
    }}>
      <option value="">请选择 1–8 行</option>
      {[1, 2, 3, 4, 5, 6, 7, 8].filter(n => first !== '' && Number(first) + n + 1 <= lines.length)
        .map(n => <option key={n} value={n}>{n} 行</option>)}
    </select></label>
    {first && count && !preview && <p role="status">选段不唯一、超限或章号标题不精确，不能下载该清单。</p>}
    {preview && <section aria-label="系统面板清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>原章题及章号（从 0 开始）</dt><dd>{preview.chapter_title} · {preview.chapter_index}</dd>
        <dt>原面板标题</dt><dd>{preview.title}</dd>
        <dt>原面板内容</dt><dd>{preview.rows.map((row, index) => <p key={index}>{row}</p>)}</dd></dl>
      <details><summary>核对系统面板清单 JSON</summary><pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(preview, null, 2)}</pre></details>
      <p>此预览只核对原文；可单独导出横排 EPUB，也可与其他章节的版式一起加入组合清单；同章不能叠加其他显式结构。CLI 会重新核对最终分章。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载系统面板清单 JSON</button>
    </section>}
  </section>;
}
