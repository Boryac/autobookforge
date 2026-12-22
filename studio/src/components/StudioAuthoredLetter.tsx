import { useState } from 'react';
import { prepareLetterManifest, type StudioLetterManifest } from '../core/authoredLetterManifest';

export function StudioAuthoredLetter({ lines, current, busy, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; save: (manifest: StudioLetterManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [body, setBody] = useState('');
  const preview = first !== '' && body !== '' && current() ? prepareLetterManifest(lines, Number(first), Number(body)) : null;

  if (lines.length < 4) return <p role="status">书信至少需要 4 行非空原文。</p>;
  return <section aria-label="选择书信原文" style={{ overflowWrap: 'anywhere' }}>
    <p>请指定日期原文所在行和正文字段的行数，按顺序取日期、称呼、正文、落款。不会推断任何字段。</p>
    <label>书信日期所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setBody(''); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -3).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>书信正文行数 <select value={body} disabled={busy || first === ''} onChange={event => {
      if (current()) setBody(event.currentTarget.value);
    }}>
      <option value="">请选择 1–4 行</option>
      {[1, 2, 3, 4].filter(count => first !== '' && Number(first) + count + 3 <= lines.length)
        .map(count => <option value={count} key={count}>{count} 行正文</option>)}
    </select></label>
    {first && body && !preview && <p role="status">书信段有歧义、超限或缺少字段，不能生成清单。</p>}
    {preview && <section aria-label="书信清单预览">
      <dl style={{ whiteSpace: 'pre-wrap' }}>
        <dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
        <dt>日期</dt><dd>{preview.date}</dd>
        <dt>称呼</dt><dd>{preview.salutation}</dd>
        <dt>正文</dt><dd><ol>{preview.paragraphs.map((paragraph, index) => <li key={index}>{paragraph}</li>)}</ol></dd>
        <dt>落款</dt><dd>{preview.signoff}</dd>
      </dl>
      <p>CLI 会以实际原稿和清洗、分章后的文本重新核对；此预览不代表通过 EPUB 校验。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载书信清单 JSON</button>
    </section>}
  </section>;
}
