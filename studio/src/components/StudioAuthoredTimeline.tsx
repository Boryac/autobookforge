import { useState } from 'react';
import { prepareTimelineManifest, type StudioTimelineManifest } from '../core/authoredTimelineManifest';

export function StudioAuthoredTimeline({ lines, current, busy, chapterTitle, chapterIndex = 0, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string; chapterIndex?: number;
  save: (manifest: StudioTimelineManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [count, setCount] = useState('');
  const preview = first !== '' && count !== '' && current() ? prepareTimelineManifest(lines, Number(first), Number(count), chapterIndex) : null;
  if (lines.length < 5) return <p role="status">时间线至少需要 5 行非空原文。</p>;

  return <section aria-label="选择时间线原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择原稿中的标题和事件组数。标题下依次是 2–8 组日期标签与事件，每组各占两行。不推断日期，也不改变原文顺序。</p>
    <label>时间线标题所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setCount(''); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -4).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>时间线事件组数 <select value={count} disabled={busy || first === ''} onChange={event => {
      if (current()) setCount(event.currentTarget.value);
    }}>
      <option value="">请选择 2–8 组</option>
      {[2, 3, 4, 5, 6, 7, 8].filter(events => first !== '' && Number(first) + events * 2 + 1 <= lines.length)
        .map(events => <option value={events} key={events}>{events} 组日期与事件</option>)}
    </select></label>
    {first && count && !preview && <p role="status">原文序列重复、超限或不完整，不能下载清单。</p>}
    {preview && <section aria-label="时间线清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>Studio 当前章节</dt><dd>{chapterTitle || '无标题章节'}</dd>
        <dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
        <dt>原标题</dt><dd>{preview.title}</dd>
        <dt>原文事件顺序</dt><dd><ol>{preview.events.map((entry, index) => <li key={index}>
          <dl><dt>日期标签</dt><dd>{entry.date_label}</dd><dt>事件</dt><dd>{entry.event}</dd></dl>
        </li>)}</ol></dd></dl>
      <p>此处只核对原文，不预览成品；由 CLI 对清洗、分章后的稿件重新核对。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载时间线清单 JSON</button>
    </section>}
  </section>;
}
