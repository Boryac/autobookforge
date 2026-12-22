import { useState } from 'react';
import { prepareEpigraphManifest, type StudioEpigraphManifest } from '../core/authoredEpigraphManifest';

export function StudioAuthoredEpigraph({ lines, current, busy, chapterTitle, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string;
  save: (manifest: StudioEpigraphManifest) => void;
}) {
  const [confirmedSource, setConfirmedSource] = useState(false);
  const preview = confirmedSource && current() ? prepareEpigraphManifest(lines) : null;

  return <section aria-label="选择章前引语原文" style={{ overflowWrap: 'anywhere' }}>
    <p>章前引语只能使用章首两行：第一行引语，第二行原有署名，后面必须另有正文。不会补写引语、署名或核实其真伪。</p>
    {!confirmedSource && <button type="button" disabled={busy} onClick={() => {
      if (current()) setConfirmedSource(true);
    }}>核对章首两行并预览</button>}
    {confirmedSource && !preview && <p role="status">章首两行相同、选段重复、超限或缺少后续正文，不能下载清单。</p>}
    {preview && <section aria-label="章前引语清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <p>Studio 当前章节：{chapterTitle || '无标题章节'}；Python 清单章号（从 0 开始）：{preview.chapter_index}。</p>
      <figure><blockquote>{preview.quote}</blockquote><figcaption>{preview.attribution}</figcaption></figure>
      <details><summary>核对章前引语清单 JSON</summary><pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(preview, null, 2)}</pre></details>
      <p>此处只核对章首原文，不预览成品；CLI 会核对最终分章。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载章前引语清单 JSON</button>
    </section>}
  </section>;
}
