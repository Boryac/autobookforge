import { useState } from 'react';
import { buildWitnessPowerShell } from '../core/authoredPythonHandoff';
import { prepareWitnessManifest, witnessJson, WITNESS_STYLES, type StudioWitnessManifest, type WitnessStyle } from '../core/authoredWitnessManifest';

export function StudioAuthoredWitness({ lines, raw, chapterIndex, title, current, busy, sourceName, sourceSha, save }: {
  lines: readonly string[]; raw: readonly string[]; chapterIndex: number; title: string; current: () => boolean;
  busy: boolean; sourceName: string; sourceSha: string; save: (manifest: StudioWitnessManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [decision, setDecision] = useState(false);
  const [style, setStyle] = useState<WitnessStyle>('literary');
  const [approval, setApproval] = useState<{ attempt: object; command?: string; failed?: boolean } | null>(null);
  const preview = first !== '' && current() ? prepareWitnessManifest(lines, raw, Number(first), decision, chapterIndex) : null;

  async function confirm(manifest: StudioWitnessManifest) {
    if (!current() || busy) return;
    const attempt = {};
    setApproval({ attempt });
    try {
      const buffer = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(witnessJson(manifest)));
      const pin = Array.from(new Uint8Array(buffer), byte => byte.toString(16).padStart(2, '0')).join('');
      const command = buildWitnessPowerShell(sourceName, sourceSha, pin, style);
      setApproval(active => current() && active?.attempt === attempt
        ? command ? { attempt, command } : { attempt, failed: true } : active);
    } catch { setApproval(active => current() && active?.attempt === attempt ? { attempt, failed: true } : active); }
  }

  return <section aria-label="选择异文校勘原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择 5 行非空原文：小标题、底本甲名称与原文、底本乙名称与原文。只有你明确选择时，才把接下来的两行作为取舍和理由；不会代选底本。</p>
    <label>异文小标题 <select name="witness-start" value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setApproval(null); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -4).map((line, index) => <option key={index} value={index}>非空正文第 {index + 1} 行：{Array.from(line.slice(0, 64)).slice(0, 30).join('')}</option>)}
    </select></label>
    <label><input type="checkbox" name="witness-decision" checked={decision} disabled={busy || first === ''} onChange={event => {
      if (current()) { setDecision(event.currentTarget.checked); setApproval(null); }
    }} /> 包含紧随其后的原文取舍和理由</label>
    {first !== '' && !preview && <p role="status">所选原文不完整、在代码块内、重复或超限；底本名和读文也必须分别不同。未生成清单。</p>}
    {preview && <section aria-label="异文清单预览">
      <p>章节：{title}（清单编号 {chapterIndex}）</p>
      <h4>{preview.heading}</h4>
      <dl>{preview.witnesses.flatMap(({ label, reading }, i) => [<dt key={i + '-label'}>{label}</dt>, <dd key={i + '-reading'}>{reading}</dd>])}</dl>
      {preview.decision ? <><p>原文取舍：{preview.decision.statement}</p><p>原文理由：{preview.decision.reason}</p></> :
        <p>未选取舍，不会推断或新增结论。</p>}
      <label>异文预览样式 <select name="witness-style" disabled={busy} value={style} onChange={event => {
        const next = WITNESS_STYLES.find(value => value === event.currentTarget.value);
        if (current() && next) { setStyle(next); setApproval(null); }
      }}>
        <option value="literary">文艺（对照）</option><option value="witnessfolio">异文校勘（候选）</option>
      </select></label>
      <label><input type="checkbox" name="witness-consent" checked={!!approval && !approval.failed} disabled={busy}
        onChange={event => { if (current()) { if (event.currentTarget.checked) void confirm(preview); else setApproval(null); } }}
      /> 我已核对当前章、两套底本、取舍范围和预览样式</label>
      {approval?.failed && <p role="status">无法核验文件名或摘要，未生成命令。</p>}
      {approval?.command && !busy && <>
        <p>将下载的清单与原始 TXT 放在同一文件夹。请保留清单原名和字节，命令会核对两份文件后才在新目录生成预览。Studio 不执行、不写原稿或发布。</p>
        <button type="button" onClick={() => { if (!busy && current()) save(preview); }}>下载异文清单 JSON</button>
        <label>PowerShell 预览命令 <textarea name="witness-command" readOnly rows={5} value={approval.command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </section>}
  </section>;
}
