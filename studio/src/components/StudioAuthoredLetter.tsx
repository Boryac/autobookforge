import { useState } from 'react';
import { buildLetterPowerShell } from '../core/authoredPythonHandoff';
import { LETTER_STYLES, prepareLetterManifest, type LetterStyle, type StudioLetterManifest } from '../core/authoredLetterManifest';

export function StudioAuthoredLetter({ lines, current, busy, chapterIndex = 0, sourceName, sourceSha, save }: {
  chapterIndex?: number; sourceName?: string; sourceSha?: string;
  lines: readonly string[]; current: () => boolean; busy: boolean; save: (manifest: StudioLetterManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [body, setBody] = useState('');
  const [style, setStyle] = useState<LetterStyle | ''>(''), [confirmed, setConfirmed] = useState(false);
  const preview = first !== '' && body !== '' && current() ? prepareLetterManifest(lines, Number(first), Number(body), chapterIndex) : null;
  const command = preview && !busy && sourceName && sourceSha && style ? buildLetterPowerShell(sourceName, sourceSha, style) : null;

  if (lines.length < 4) return <p role="status">书信至少需要 4 行非空原文。</p>;
  return <section aria-label="选择书信原文" style={{ overflowWrap: 'anywhere' }}>
    <p>请指定日期原文所在行和正文字段的行数，按顺序取日期、称呼、正文、落款。不会推断任何字段。</p>
    <label>书信日期所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setBody(''); setConfirmed(false); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -3).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>书信正文行数 <select value={body} disabled={busy || first === ''} onChange={event => {
      if (current()) { setBody(event.currentTarget.value); setConfirmed(false); }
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
      <label>书信预览样式 <select name="letter-style" value={style} disabled={busy} onChange={event => {
        const value = event.currentTarget.value;
        setStyle(LETTER_STYLES.find(item => item === value) ?? ''); setConfirmed(false);
      }}>
        <option value="">请选择</option>
        <option value="letterdesk">书札（letterdesk）</option>
        <option value="correspondencedocket">函展（correspondencedocket）</option>
      </select></label>
      {style && !busy && !command && <p>缺少可用的原稿摘要，或原稿文件名不适用于命令。</p>}
      {command && <label><input type="checkbox" name="letter-consent" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对原稿中的日期、称呼、完整正文和落款。</label>}
      {command && confirmed && <>
        <p>将 UTF-8 清单 letter.json 保存到原稿目录后手动运行。命令先核对原稿摘要，Studio 不执行、上传或发布。</p>
        <label>letter.json <textarea name="letter-manifest" readOnly rows={3} value={JSON.stringify(preview, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="letter-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </section>}
  </section>;
}
