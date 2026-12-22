import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import {
  buildStudioDesignGateCommand, DESIGN_DOSSIER_MAX, DESIGN_EPUB_MAX, DESIGN_GATE_MAX, readStudioEditorialGate,
  studioGateEpubMatches, type StudioEditorialGate,
} from '../core/studioEditorialDesignGate';

type Inputs = { baseline?: File; candidate?: File; dossier?: File; report?: File };
type Result = { gate: StudioEditorialGate; current: () => boolean; names: { baseline: string; candidate: string; dossier: string } };
const fields = [
  { key: 'baseline', label: '原确定性基线 EPUB', extension: '.epub', limit: DESIGN_EPUB_MAX },
  { key: 'candidate', label: '候选 EPUB', extension: '.epub', limit: DESIGN_EPUB_MAX },
  { key: 'dossier', label: '人工审阅材料 JSON', extension: '.json', limit: DESIGN_DOSSIER_MAX },
  { key: 'report', label: '本地设计关口结果 JSON', extension: '.json', limit: DESIGN_GATE_MAX },
] as const;
const visual = { 'not_reviewed': '人工尚未完成复核', veto: '人工否决，保留基线',
  'operator_reviewed_no_veto': '记录为人工已审、无否决' } as const;

export function StudioEditorialDesignGate() {
  const { busy, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState(false);
  const [inputs, setInputs] = useState<Inputs>({});
  const [verified, setVerified] = useState<Result | null>(null);
  const [showCommand, setShowCommand] = useState(false);
  const [status, setStatus] = useState('');
  const generation = useRef(0), output = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => () => { generation.current++; }, []);
  const active = verified?.current() ? verified : null;
  const gate = active?.gate;
  const command = showCommand && active ? buildStudioDesignGateCommand(active.names.baseline, active.names.candidate, active.names.dossier, active.gate) : null;

  function clear() {
    generation.current++; setVerified(null); setShowCommand(false); setStatus('');
  }

  async function verify() {
    const { baseline, candidate, dossier, report } = inputs;
    if (busy || !baseline || !candidate || !dossier || !report) return;
    clear();
    const token = generation.current, snapshot = captureStudioBuild();
    const current = () => generation.current === token && snapshot();
    if (fields.some(field => {
      const file = inputs[field.key];
      return !file || !file.name.toLowerCase().endsWith(field.extension) || !file.size || file.size > field.limit;
    })) {
      setStatus('请选择两个 32 MiB 内的 EPUB、16 KiB 内的审阅材料和 64 KiB 内的关口结果。'); return;
    }
    // Sequential reads; EPUB bytes are not kept in UI state.
    const check = async (file: File, expected: string) => studioGateEpubMatches(await file.arrayBuffer(), expected);
    try {
      const dossierBytes = await dossier.arrayBuffer();
      if (!current()) return;
      const parsed = await readStudioEditorialGate(dossierBytes, await report.arrayBuffer());
      if (!current()) return;
      if (!parsed) { setStatus('关口结果格式、状态、证据记录或审阅材料摘要不匹配；未核对 EPUB。'); return; }
      const baselineMatches = await check(baseline, parsed.baseline);
      if (!current()) return;
      const candidateMatches = baselineMatches && await check(candidate, parsed.candidate);
      if (!current()) return;
      if (!baselineMatches || !candidateMatches) {
        setStatus('所选 EPUB 不是结果记录中的精确基线或候选文件；请重新核对。'); return;
      }
      setVerified({ gate: parsed, current, names: { baseline: baseline.name, candidate: candidate.name, dossier: dossier.name } });
    } catch { if (current()) setStatus('无法读取本地文件或计算其摘要。'); }
  }

  async function copy() {
    if (!command || !active?.current() || busy) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current()) setStatus('已复制本地复核命令，未执行。');
    } catch {
      if (active.current()) {
        output.current?.focus(); output.current?.select();
        setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  return <section aria-label="本地设计关口核对" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      clear(); setInputs({}); setOpen(!open);
    }}>核对本地设计关口结果</button>
    {open && <>
      <p>选择两本已导出的 EPUB、独立人工审阅材料及 Python 关口的原结果。Studio 核对文件摘要及结果的证据字段，不重新评价视觉效果、证据内容、版权或出版批准。</p>
      {fields.map(field => <label key={field.key}>{field.label} <input type="file" accept={field.extension} disabled={busy}
        onChange={event => {
          const file = event.currentTarget.files?.[0];
          clear(); setInputs(previous => ({ ...previous, [field.key]: file })); event.currentTarget.value = '';
        }} /></label>)}
      <button type="button" disabled={busy || fields.some(field => !inputs[field.key])} onClick={() => void verify()}>核对两本 EPUB 与关口结果</button>
      {gate && <>
        <h3>{gate.state === 'hold' ? '暂缓：不进入下一轮审阅' : '仅可进入进一步编辑审阅'}</h3>
        <p>{visual[gate.visual]}。此结果没有授权出版，也不验证审核人身份。</p>
        <dl><dt>已核对的基线 EPUB SHA-256</dt><dd><code>{gate.baseline}</code></dd>
          <dt>已核对的候选 EPUB SHA-256</dt><dd><code>{gate.candidate}</code></dd>
          <dt>人工审阅材料 SHA-256</dt><dd><code>{gate.dossierPin}</code></dd>
          <dt>当前关口结果 SHA-256（未签名）</dt><dd><code>{gate.reportPin}</code></dd></dl>
        {!!gate.reasons.length && <ul aria-label="原结果暂缓原因">{gate.reasons.map((reason,index) => <li key={index}>{reason}</li>)}</ul>}
        <details><summary>人工材料声明的独立证据（{gate.evidence.length} 项）</summary>
          {gate.evidence.length ? <ul>{gate.evidence.map((record, index) => <li key={index}>{record.role}：
            {' '}{record.files.map((file, i) => <code key={i}>{i > 0 ? '、' : ''}{file}</code>)}
          </li>)}</ul> : <p>此材料未声明图片、封面、字体或底纹附件，不表示关口已判定无需证据。</p>}
          <p>以上是审阅材料中的文件名；Studio 未读取或重新检查这些附件。Python 需要它们与材料文件相邻。</p>
        </details>
        <p>原结果记录：内文图回执 {gate.verifiedImageReceipts}，封面回执 {gate.coverEvidence ? 1 : 0}，字体 {gate.verifiedFonts}，章题底纹 {gate.verifiedWatermarks}，同章独立叠放 {gate.stacked}。</p>
        {gate.visual !== 'veto' && <button type="button" disabled={busy} onClick={() => {
          if (active?.current()) { setShowCommand(true); setStatus(''); }
        }}>预览本地关口复核命令</button>}
        {showCommand && !command && <p>文件重名或名称不能安全放进复制命令，请参照工具说明在本地手动运行。</p>}
        {command && <section aria-label="本地设计关口复核命令">
          <p>把相同 EPUB、审阅材料及其证据放到项目根目录，再手动运行。命令只重新核对材料、输出结果，不归档、覆盖、上传或发布。</p>
          <label>PowerShell 复核命令 <textarea ref={output} readOnly rows={3} value={command} spellCheck={false} /></label>
          <button type="button" disabled={busy} onClick={() => void copy()}>复制关口复核命令</button>
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
