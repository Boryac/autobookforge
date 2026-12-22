
import { useRef, useState } from 'react';
import type { CleanerOriginal } from '../core/studioProductionCleaner';
import { configuredApproval, configuredPreviewCommand, configuredValidatorCommand, CONFIG_FIELDS, CONFIGURED_CLEANER_LIMITS,
  readConfiguredFile, verifyConfigValidation, verifyConfiguredCleaner, type ConfiguredFile,
  type ConfiguredReview, type ConfiguredSlot, type ConfigValidation } from '../core/studioConfiguredCleaner';

const inputs: Record<ConfiguredSlot, [string, string]> = {
  config: ['原样 JSON/YAML 配置', '.json,.yaml,.yml'],
  validation: ['Python 实际配置校验回执', '.json,application/json'],
  report: ['Python 实际清洗报告', '.json,application/json'],
  candidate: ['Python 未批准候选 TXT', '.txt,text/plain'],
};
const excerpt = (row: string) => [...row.slice(0, 320)].slice(0, 160).join('');

export function StudioConfiguredCleanerReview({ original }: { original: CleanerOriginal }) {
  const [open, setOpen] = useState(false);
  const [files, setFiles] = useState<Partial<Record<ConfiguredSlot, ConfiguredFile>>>({});
  const [validated, setValidated] = useState<ConfigValidation | null>(null);
  const [previewWanted, setPreviewWanted] = useState(false);
  const [review, setReview] = useState<ConfiguredReview | null>(null);
  const [accepted, setAccepted] = useState(false), [status, setStatus] = useState('');
  const serial = useRef({ config: 0, validation: 0, report: 0, candidate: 0, verify: 0 });
  const config = files.config;
  const validator = config ? configuredValidatorCommand(config) : null;
  const preview = config && validated && previewWanted ? configuredPreviewCommand(original, config, validated) : null;
  const approval = accepted && config && review ? configuredApproval(original, config, review) : null;

  function dropReview() { serial.current.verify++; setReview(null); setAccepted(false); setStatus(''); }
  async function choose(slot: ConfiguredSlot, file?: File) {
    const token = ++serial.current[slot];
    dropReview();
    const previousStage = slot === 'config' || slot === 'validation';
    if (previousStage) {
      setValidated(null); setPreviewWanted(false);
      serial.current.report++; serial.current.candidate++;
      if (slot === 'config') serial.current.validation++;
    }
    setFiles(previous => ({
      ...previous, [slot]: undefined, ...(previousStage ? { report: undefined, candidate: undefined } : {}),
      ...(slot === 'config' ? { validation: undefined } : {}),
    }));
    if (!file) return;
    try {
      if (!file.size || file.size > CONFIGURED_CLEANER_LIMITS[slot]) throw new Error();
      const raw = await file.arrayBuffer();
      if (token !== serial.current[slot]) return;
      const loaded = await readConfiguredFile(file.name, raw, slot);
      if (token !== serial.current[slot]) return;
      if (!loaded) throw new Error();
      setFiles(previous => ({ ...previous, [slot]: loaded }));
    } catch { if (token === serial.current[slot]) setStatus('请选择原样文件，检查后缀及该步骤的大小限制。'); }
  }

  function validate() {
    dropReview(); setValidated(null); setPreviewWanted(false);
    if (!config || !files.validation) return;
    const result = verifyConfigValidation(config, files.validation);
    setValidated(result);
    setStatus(result ? result.eligible ? '配置回执已对上原样字节。尚未生成候选。' :
      '配置仍有未声明字段或被暂缓的模式。不能进入字面清洗。' :
      '回执未通过核对：配置字节、格式、字段计数或禁用状态不符。');
  }
  async function check() {
    dropReview(); const token = serial.current.verify;
    if (!config || !validated || !files.report || !files.candidate || !preview) return;
    const verified = await verifyConfiguredCleaner(original, config, validated, files.report, files.candidate);
    if (token !== serial.current.verify) return;
    setReview(verified);
    setStatus(verified ? '已核对原稿、配置、报告与实际候选，未批准或写文件。' :
      '核对未通过：源文件、配置、报告、实际候选或差异范围不一致。');
  }
  function pick(slot: ConfiguredSlot) {
    const [label, accept] = inputs[slot];
    return <div>
      <label>{label} <input type="file" name={'configured-cleaner-' + slot} accept={accept} onChange={event => {
        void choose(slot, event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {files[slot] && <p style={{ overflowWrap: 'anywhere' }}>{files[slot]?.name}：{files[slot]?.sha}</p>}
    </div>;
  }
  return <section aria-label="本地 JSON 或 YAML 字面清洗">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) {
        for (const slot of Object.keys(CONFIGURED_CLEANER_LIMITS) as ConfiguredSlot[]) serial.current[slot]++;
        dropReview(); setFiles({}); setValidated(null); setPreviewWanted(false);
      }
      setOpen(!open);
    }}>本地配置：字面清洗审阅</button>
    {open && <>
      <p>只读当前原稿和你明示选择的本地配置字节。Studio 不解析或执行 JSON/YAML 配置、标签、脚本或正则，不会启用任何默认配置。</p>
      {pick('config')}
      {validator && <>
        <label>手动校验配置命令 <textarea name="configured-cleaner-validator" readOnly rows={4} value={validator}
          onFocus={event => event.currentTarget.select()} /></label>
        {pick('validation')}
        <button type="button" disabled={!files.validation} onClick={validate}>核对配置校验回执</button>
      </>}
      {config && !validator && <p>此配置文件名不适用于命令。</p>}
      {validated && <>
        <ul>{CONFIG_FIELDS.map(field => <li key={field}><code>{field}</code>：{validated.counts[field] ?? '未声明'}</li>)}</ul>
        {validated.held > 0 && <p>{validated.held} 个 extra_patterns 被暂缓，不会执行。请用单独的作者正则只读定位审阅，或从配置中移除后重新校验。</p>}
        {!validated.eligible && <p>只有四组字面字段全都明确列出（可为空列表），且没有额外正则时，才能进入清洗预览。</p>}
        {validated.eligible && <button type="button" onClick={() => { dropReview(); setPreviewWanted(true); }}>确认此配置仅用于候选预览</button>}
      </>}
      {previewWanted && !preview && <p>无法生成命令；请检查原稿名称和配置回执。</p>}
      {preview && <>
        <label>生成未批准候选的命令 <textarea name="configured-cleaner-preview-command" readOnly rows={4} value={preview}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>在项目目录手动运行。若校验命令拒绝或没有生成新文件，不要继续。再次选择原样报告和实际候选，不写回任何文件。</p>
        {pick('report')}{pick('candidate')}
        <button type="button" disabled={!files.report || !files.candidate} onClick={() => void check()}>核对生产报告与候选</button>
      </>}
      {review && <>
        <details><summary>差异证据（{review.regionCount} 组，只显示前 12 组短片段）</summary>
          <ol>{review.regions.slice(0, 12).map((row, index) => <li key={index}>
            原稿 [{row.sourceFirst}, {row.sourceStop}) → 候选 [{row.draftFirst}, {row.draftStop})
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))', gap: '1rem' }}>
              <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{excerpt(row.before) || '（无原文行）'}</pre>
              <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{excerpt(row.after) || '（无候选行）'}</pre>
            </div>
          </li>)}</ol>
        </details>
        {review.lineEndingsChanged && <p>原稿和候选换行或 BOM 有变化，请核对完整文件。</p>}
        {review.truncated ? <p>报告截断，只能查看，不能接受。</p> : original.text === review.draft ?
          <p>候选未改变，无需生成新副本。</p> :
          <label><input name="configured-cleaner-accept" type="checkbox" checked={accepted} onChange={event => setAccepted(event.currentTarget.checked)} />
            我已核对实际完整候选，接受另存为独立的新 TXT。</label>}
      </>}
      {approval && <>
        <label>决定 JSON <textarea name="configured-cleaner-decision" readOnly rows={4} value={approval.decision}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>手动生成新副本 <textarea name="configured-cleaner-apply-command" readOnly rows={4} value={approval.command}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>将决定原样保存为 {approval.leaf} 后手动运行。原稿和配置不被修改；不会自动导入或发布。</p>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
