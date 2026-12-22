import { useState } from 'react';
import { buildProcedurePowerShell } from '../core/authoredPythonHandoff';
import { prepareProcedureManifest, PROCEDURE_STYLES, type ProcedureStyle, type StudioProcedureManifest } from '../core/authoredProcedureManifest';

export function StudioAuthoredProcedure({ lines, current, busy, chapterTitle, chapterIndex = 0, sourceName, sourceSha, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string;
  chapterIndex?: number; sourceName?: string; sourceSha?: string;
  save: (manifest: StudioProcedureManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [prep, setPrep] = useState('');
  const [count, setCount] = useState('');
  const [caution, setCaution] = useState('');
  const [style, setStyle] = useState<ProcedureStyle | ''>(''), [confirmed, setConfirmed] = useState(false);
  const selectionMade = first !== '' && prep !== '' && count !== '' && (caution === 'yes' || caution === 'no');
  const preview = selectionMade && current() ?
    prepareProcedureManifest(lines, Number(first), Number(prep), Number(count), caution === 'yes', chapterIndex) : null;
  const command = preview && !busy && style && sourceName && sourceSha ? buildProcedurePowerShell(sourceName, sourceSha, style) : null;
  if (lines.length < 4) return <p role="status">技术流程至少需要标题、两行步骤和一行核验。</p>;

  return <section aria-label="选择技术流程原文" style={{ overflowWrap: 'anywhere' }}>
    <p>按原文连续选择标题、准备、步骤、核验与可选注意。不生成步骤或注意事项。</p>
    <label>流程标题所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setConfirmed(false); setPrep(''); setCount(''); setCaution(''); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -3).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>流程准备行数 <select value={prep} disabled={busy || first === ''} onChange={event => {
      if (current()) { setPrep(event.currentTarget.value); setConfirmed(false); setCount(''); setCaution(''); }
    }}>
      <option value="">请选择 0–2 行</option>
      {[0, 1, 2].filter(n => first !== '' && Number(first) + n + 4 <= lines.length)
        .map(n => <option value={n} key={n}>{n} 行准备</option>)}
    </select></label>
    <label>流程步骤行数 <select value={count} disabled={busy || first === '' || prep === ''} onChange={event => {
      if (current()) { setCount(event.currentTarget.value); setConfirmed(false); setCaution(''); }
    }}>
      <option value="">请选择 2–8 行</option>
      {[2, 3, 4, 5, 6, 7, 8].filter(n => prep !== '' && Number(first) + Number(prep) + n + 2 <= lines.length)
        .map(n => <option value={n} key={n}>{n} 行步骤</option>)}
    </select></label>
    <label>核验之后是否有一行原文注意事项 <select value={caution} disabled={busy || count === ''} onChange={event => {
      if (current()) { setCaution(event.currentTarget.value); setConfirmed(false); }
    }}>
      <option value="">请选择是否保留原文注意事项</option>
      <option value="no">没有，不添加</option>
      {count !== '' && Number(first) + Number(prep) + Number(count) + 3 <= lines.length && <option value="yes">有，采用下一行原文</option>}
    </select></label>
    {selectionMade && !preview && <p role="status">原文选段不唯一、超限或不完整，不能下载清单。</p>}
    {preview && <section aria-label="技术流程清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>Studio 当前章节</dt><dd>{chapterTitle || '无标题章节'}</dd>
        <dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
        <dt>原标题</dt><dd>{preview.title}</dd>
        <dt>准备</dt><dd>{preview.preparation.length ? <ul>{preview.preparation.map((line, index) => <li key={index}>{line}</li>)}</ul> : '不添加'}</dd>
        <dt>步骤</dt><dd><ol>{preview.steps.map((line, index) => <li key={index}>{line}</li>)}</ol></dd>
        <dt>核验</dt><dd>{preview.verification}</dd>
        <dt>注意</dt><dd>{preview.caution ?? '不添加'}</dd></dl>
      <p>可用作 Python CLI 的单独流程清单，或组合父清单的子清单。CLI 会重新核对最终分章和原文。</p>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载技术流程清单 JSON</button>
      <label>本地预览样式 <select name="procedure-style" value={style} disabled={busy} onChange={event => {
        const value = event.currentTarget.value;
        setStyle(PROCEDURE_STYLES.find(item => item === value) ?? ''); setConfirmed(false);
      }}>
        <option value="">请选择</option>
        <option value="stepmanual">工序手册（stepmanual）</option>
        <option value="labworksheet">实验单（labworksheet）</option>
      </select></label>
      {style && !busy && !command && <p>缺少可用的原稿摘要，或原稿文件名不适用于命令。</p>}
      {command && <label><input type="checkbox" name="procedure-consent" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对原稿段落、步骤和所选样式。</label>}
      {command && confirmed && <>
        <p>将已核对的清单保存到原稿目录，命名为 procedure.json 后手动运行。命令先核对 TXT 摘要。Studio 不执行或发布。</p>
        <label>procedure.json <textarea name="procedure-manifest" rows={3} readOnly value={JSON.stringify(preview, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="procedure-command" rows={4} readOnly value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </section>}
  </section>;
}
