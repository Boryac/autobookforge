import { useState } from 'react';
import { buildSelfCheckPowerShell } from '../core/authoredPythonHandoff';
import { prepareSelfCheckManifest, SELF_CHECK_STYLES, type SelfCheckStyle, type StudioSelfCheckManifest } from '../core/authoredSelfCheckManifest';

export function StudioAuthoredSelfCheck({ lines, current, busy, chapterIndex = 0, sourceName, sourceSha, save }: {
  chapterIndex?: number; sourceName?: string; sourceSha?: string;
  lines: readonly string[]; current: () => boolean; busy: boolean; save: (manifest: StudioSelfCheckManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [count, setCount] = useState('');
  const [style, setStyle] = useState<SelfCheckStyle>('literary'), [confirmed, setConfirmed] = useState(false);
  const preview = first !== '' && count !== '' && current() ? prepareSelfCheckManifest(lines, Number(first), Number(count), chapterIndex) : null;
  const command = preview && !busy && sourceName && sourceSha ? buildSelfCheckPowerShell(sourceName, sourceSha, style) : null;
  if (lines.length < 5) return <p role="status">自查题至少需要 5 行非空原文。</p>;

  return <section aria-label="选择自查题原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择题目所在行和选项数量。原文须依次包含题目、2–6 个不同选项、与其中一个选项完全相同的答案、解析。不会生成答案。</p>
    <p>答案和解析将包含在 EPUB 文件中；此功能不用于保密考试或正式测评。</p>
    <label>题目所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setCount(''); setConfirmed(false); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -4).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>自查题选项数量 <select value={count} disabled={busy || first === ''} onChange={event => {
      if (current()) { setCount(event.currentTarget.value); setConfirmed(false); }
    }}>
      <option value="">请选择 2–6 个选项</option>
      {[2, 3, 4, 5, 6].filter(options => first !== '' && Number(first) + options + 3 <= lines.length)
        .map(options => <option value={options} key={options}>{options} 个选项</option>)}
    </select></label>
    {first && count && !preview && <p role="status">原文序列重复、超限、选项重复或答案不对应，不能下载清单。</p>}
    {preview && <section aria-label="自查题清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
        <dt>题目</dt><dd>{preview.question}</dd>
        <dt>选项</dt><dd><ol>{preview.options.map(option => <li key={option}>{option}</li>)}</ol></dd>
        <dt>答案</dt><dd>{preview.answer}</dd>
        <dt>解析</dt><dd>{preview.explanation}</dd></dl>
      <p>此处只核对原文，不预览成品；由 CLI 对清洗、分章后的稿件重新核对。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载自查题清单 JSON</button>
      <label>自查题预览样式 <select name="self-check-style" value={style} disabled={busy} onChange={event => {
        const next = SELF_CHECK_STYLES.find(item => item === event.currentTarget.value);
        if (next && current()) { setStyle(next); setConfirmed(false); }
      }}>
        {SELF_CHECK_STYLES.map(item => <option key={item} value={item}>
          {item === 'literary' ? '文艺（默认）' : item === 'practicefolio' ? '习读（practicefolio）' :
            item === 'reviewworksheet' ? '复习页（reviewworksheet）' : item}
        </option>)}
      </select></label>
      {(style === 'practicefolio' || style === 'reviewworksheet') && <p>习读偏重题目与答案提示；复习页在宽屏并排展示选项，窄屏仍按原顺序展示。答案仍包含在 EPUB 中。</p>}
      {!busy && !command && <p>缺少可用的原稿摘要，或文件名不适用于命令。未生成命令。</p>}
      {command && <label><input name="self-check-consent" type="checkbox" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对题目、选项和原稿已有的答案与解析。</label>}
      {command && confirmed && <>
        <p>在原稿目录按名保存 self-check.json 后手动运行。命令先核对原稿摘要，Studio 不执行、上传或发布。</p>
        <label>self-check.json <textarea name="self-check-preview-json" readOnly rows={3} value={JSON.stringify(preview, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="self-check-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </section>}
  </section>;
}
