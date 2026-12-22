import { useState } from 'react';
import { prepareAnnalManifest, type StudioAnnalManifest } from '../core/authoredAnnalManifest';

export function StudioAuthoredAnnal({ lines, current, busy, chapterIndex = 0, chapterTitle, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterIndex?: number; chapterTitle: string;
  save: (manifest: StudioAnnalManifest) => void;
}) {
  const [start, setStart] = useState('');
  const preview = start !== '' && current() ? prepareAnnalManifest(lines, Number(start), chapterIndex) : null;
  if (lines.length > 500) return <p>请选择不超过 500 个非空段的章节。</p>;
  if (lines.length < 3) return <p>纪事条目需要至少三段非空原文。</p>;
  return <section aria-label="选择纪事原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择日期原文的起始段，紧接的两段依次为记录和按语。不解析、补写或转换日期，也不改变原文顺序。</p>
    <label>日期原文所在段 <select value={start} disabled={busy} onChange={event => {
      if (current()) setStart(event.currentTarget.value);
    }}>
      <option value="">请选择起始段</option>
      {lines.slice(0, -2).map((line, index) => <option key={index} value={index}>
        第 {index + 1} 段：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}
      </option>)}
    </select></label>
    {start && !preview && <p role="status">这三段并非唯一有效组合，或超过清单大小上限。</p>}
    {preview && <section aria-label="纪事清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>当前章（零基章号）</dt><dd>{chapterTitle} · {preview.chapter_index}</dd>
        <dt>日期原文</dt><dd>{preview.date}</dd><dt>记录</dt><dd>{preview.record}</dd>
        <dt>按语</dt><dd>{preview.editorial_note}</dd></dl>
      <p>Python 会按最终分章再次核对。此处不预览最终排版，也不修改稿件。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载纪事清单 JSON</button>
    </section>}
  </section>;
}
