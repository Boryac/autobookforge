
import { StudioConfiguredCleanerReview } from './StudioConfiguredCleanerReview';
import { StudioAuthorProtectedTxt } from './StudioAuthorProtectedTxt';
import { StudioProtectedHtmlCleaner } from './StudioProtectedHtmlCleaner';
import { StudioLongBookCleanerReview } from './StudioLongBookCleanerReview';
import { StudioCommunityCleaningReview } from './StudioCommunityCleaningReview';
import { StudioAuthoredRegexPreview } from './StudioAuthoredRegexPreview';
import { StudioProductionCleanerReview } from './StudioProductionCleanerReview';
import { StudioNativeNavigationReview, type BeginNativeStructure } from './StudioNativeNavigationReview';
import { useMemo, useRef, useState } from 'react';
import { applyStudioCleaning, CLEANING_PROFILES, CLEANING_TXT_MAX, CLEANING_RULES, decodeStudioCleaningSource, parseCleaningProtection, previewStudioCleaning,
  type CleaningProfile, type CleaningRule } from '../core/studioTextCleaning';

type Decision = 'accept' | 'ignore';
const labels: Record<CleaningProfile, string> = { conservative: '保守', standard: '标准', deep: '深度', custom: '自定义' };
const ruleLabels: Record<CleaningRule, string> = { 'nav-exact': '标准导航栏', 'nav-expanded': '括号或分页导航', 'ascii-reflow': '英文硬换行' };
const profileNotes: Record<CleaningProfile, string> = {
  conservative: '只建议移除整行、完整匹配的网页导航。',
  standard: '在保守规则上增加已知的括号式及分页导航。',
  deep: '另提示部分可能由复制产生的英文硬换行；仅连接相邻两行，不自动合并中文、不删除连字符。',
  custom: '从内置固定规则中选择。作者正则可单独请求只读定位，不参与应用。',
};

export function StudioTextCleaningWorkbench({ entryLabel = '文本清洗与重排', fromImport = false, beginNativeStructure }: {
  entryLabel?: string; fromImport?: boolean; beginNativeStructure?: BeginNativeStructure;
} = {}) {
  const [open, setOpen] = useState(false);
  const [source, setSource] = useState<{ name: string; text: string; sha: string } | null>(null);
  const [profile, setProfile] = useState<CleaningProfile>('conservative');
  const [customRules, setCustomRules] = useState<CleaningRule[]>([]);
  const [protectedTerms, setProtectedTerms] = useState('');
  const [filter, setFilter] = useState('all'), [showReport, setShowReport] = useState(false);
  const [reviewFilter, setReviewFilter] = useState('all');
  const [choices, setChoices] = useState<Record<number, Decision>>({});
  const [applied, setApplied] = useState<ReadonlySet<number>>(new Set());
  const [status, setStatus] = useState(''), [exportConfirmed, setExportConfirmed] = useState(false);
  const token = useRef(0), resultRef = useRef<HTMLTextAreaElement>(null), reportRef = useRef<HTMLTextAreaElement>(null);
  const protection = useMemo(() => parseCleaningProtection(protectedTerms), [protectedTerms]);
  const preview = useMemo(() => source && protection ? previewStudioCleaning(source.text, profile, {
    custom: customRules, protection,
  }) : null, [source, profile, customRules, protection]);
  const copy = useMemo(() => source && preview ? applyStudioCleaning(source.text, preview.edits, applied) : null, [source, preview, applied]);
  const newName = source?.name.toLowerCase() === 'abf-cleaned-copy.txt' ? 'abf-reviewed-cleaned-copy.txt' : 'abf-cleaned-copy.txt';
  const exportable = source && copy !== null && copy !== source.text && applied.size > 0;
  const chosen = preview?.edits.filter(edit => choices[edit.id] === 'accept') ?? [];
  const visible = preview?.edits.filter(edit =>
    (filter === 'all' || filter === edit.kind || filter === edit.rule) &&
    (reviewFilter === 'all' || reviewFilter === (choices[edit.id] ?? 'unreviewed'))
  ) ?? [];
  const undecided = visible.filter(edit => choices[edit.id] === undefined);
  const ignored = preview?.edits.filter(edit => choices[edit.id] === 'ignore').length ?? 0;

  const report = source && preview ? JSON.stringify({
    type: 'autobookforge.studio-text-cleaning.v1', source_name: source.name, source_sha256: source.sha,
    profile, limited: preview.limited, protection_count: protection?.length ?? 0, candidate_count: preview.edits.length,
    changes: preview.edits.map(edit => ({ first_line: edit.first, last_line: edit.last, kind: edit.kind, rule: edit.rule,
      decision: choices[edit.id] ?? 'unreviewed', applied: applied.has(edit.id) })),
  }, null, 2) : null;

  function resetReview() { setFilter('all'); setReviewFilter('all'); setChoices({}); setApplied(new Set()); setShowReport(false); setExportConfirmed(false); setStatus(''); }
  async function load(file?: File) {
    const generation = ++token.current;
    setSource(null); resetReview();
    if (!file) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > CLEANING_TXT_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (generation !== token.current) return;
      const text = decodeStudioCleaningSource(raw);
      if (!text) throw new Error();
      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', raw));
      if (generation !== token.current) return;
      setSource({ name: file.name, text, sha: Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') });
      setStatus('已建立原始 TXT 快照，尚未应用任何改动。');
    } catch {
      if (generation === token.current) setStatus('无法核对原稿。请选择有效的 UTF-8 TXT（256 KiB、1 万行以内），或检查当前环境是否支持本地摘要计算。');
    }
  }

  function withdrawAppliedCopy() {
    if (applied.size > 0) setApplied(new Set());
    setExportConfirmed(false);
    setStatus('');
  }
  function decide(id: number, decision: Decision) {
    if (choices[id] === decision) return;
    setChoices({ ...choices, [id]: decision });
    withdrawAppliedCopy();
  }
  function withdrawDecision(id: number) {
    if (choices[id] === undefined) return;
    const next = { ...choices };
    delete next[id];
    setChoices(next);
    withdrawAppliedCopy();
  }
  function decideRemaining(decision: Decision) {
    if (undecided.length === 0) return;
    setChoices({ ...choices, ...Object.fromEntries(undecided.map(edit => [edit.id, decision])) });
    withdrawAppliedCopy();
  }
  async function copyResult(value: string | null, field = resultRef, message = '已复制当前工作副本；未写入磁盘。') {
    if (value === null) return;
    const current = token.current;
    try {
      await navigator.clipboard.writeText(value);
      if (current === token.current) setStatus(message);
    } catch {
      if (current === token.current) {
        field.current?.focus(); field.current?.select();
        setStatus('已选中文本，请手动复制。');
      }
    }
  }

  function downloadCopy() {
    if (!exportable || !exportConfirmed || copy === null) return;
    const anchor = document.createElement('a');
    let url: string | undefined;
    try {
      url = URL.createObjectURL(new Blob([copy], { type: 'text/plain;charset=utf-8' }));
      anchor.href = url; anchor.download = newName; document.body.append(anchor);
      anchor.click();
      setExportConfirmed(false);
      setStatus('已请求保存独立 TXT。请核对实际保存位置，再从导入入口选择新文件进行排版。');
    } catch { setStatus('无法保存独立 TXT。可复制工作副本并另存为新文件。'); }
    finally {
      anchor.remove();
      if (url) { const target = url; setTimeout(() => URL.revokeObjectURL(target), 1000); }
    }
  }

  return <section aria-label="文本清洗与重排工作台">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      if (open) { token.current++; setSource(null); resetReview(); }
      setOpen(!open);
    }}>{entryLabel}</button>
    {open && <>
      <p>本地 TXT 独立工作副本。不改当前书稿、不写回源文件。AI 尚未接入；社区规则只做禁用盘点，不发送正文。</p>
      {fromImport && <p>请亲自选择要清洗的原始 TXT。此处核对的是所选文件的实际字节，不从导入路径推断文件，也不从导入大纲重建原文。</p>}
      <label>本地 UTF-8 TXT <input name="cleaning-source" type="file" accept=".txt,text/plain" onChange={event => {
        void load(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      <label>清洗模式 <select name="cleaning-profile" value={profile} onChange={event => {
        const next = CLEANING_PROFILES.find(value => value === event.currentTarget.value);
        if (next && next !== profile) { setProfile(next); resetReview(); }
      }}>
        {CLEANING_PROFILES.map(item => <option key={item} value={item}>{labels[item]}</option>)}
      </select></label>
      <p>{profileNotes[profile]} 更改模式、规则或保护词会撤销当前审阅和应用结果。</p>
      {profile === 'custom' && <fieldset><legend>内置规则</legend>{CLEANING_RULES.map(rule =>
        <label key={rule}><input type="checkbox" name={'cleaning-rule-' + rule} checked={customRules.includes(rule)} onChange={event => {
          const checked = event.currentTarget.checked;
          setCustomRules(previous => checked ? [...previous, rule] : previous.filter(item => item !== rule)); resetReview();
        }} />{ruleLabels[rule]}</label>)}</fieldset>}
      <label>保护词白名单（每行一个，匹配的整行不改动）
        <textarea name="cleaning-protection" rows={2} maxLength={2420} value={protectedTerms} onChange={event => {
          setProtectedTerms(event.currentTarget.value); resetReview();
        }} />
      </label>
      {!protection && <p role="status">最多 20 个保护词，每个最多 120 字符。更正后才能继续预览。</p>}
      <StudioLongBookCleanerReview />
      <StudioProtectedHtmlCleaner />
      {<StudioCommunityCleaningReview key={source ? 'community:' + source.sha : 'community'} original={source ?? undefined} />}
      {source && <>
        <StudioNativeNavigationReview key={JSON.stringify([token.current, profile, customRules, protection])}
          source={source.text} profile={profile} customRules={customRules} protection={protection} beginStructure={beginNativeStructure} />
        <StudioProductionCleanerReview key={source.name + ':' + source.sha} original={source} />
        <StudioAuthorProtectedTxt key={'literal:' + source.name + ':' + source.sha} original={source} />
        <StudioConfiguredCleanerReview key={'cfg:' + source.name + ':' + source.sha} original={source} />
        <StudioAuthoredRegexPreview key={'regex:' + source.name + ':' + source.sha} original={source} />
      </>}
      {source && preview && <>
        <p style={{ overflowWrap: 'anywhere' }}>{source.name}，原稿 SHA-256：{source.sha}</p>
        <p>候选 {preview.edits.length} 项，接受 {chosen.length} 项，忽略 {ignored} 项，已应用 {applied.size} 项。</p>
        {preview.limited && <p>仅显示前 128 项，其余未处理也不会被改动。</p>}
        {!preview.edits.length && <p>当前模式未发现可建议的改动。</p>}
        {!!preview.edits.length && <>
          <label>按变更类型或规则筛选 <select name="cleaning-filter" value={filter} onChange={event => setFilter(event.currentTarget.value)}>
            <option value="all">全部候选</option>
            <option value="navigation">网页导航</option><option value="reflow">硬换行重排</option>
            {CLEANING_RULES.map(rule => <option key={rule} value={rule}>{ruleLabels[rule]}</option>)}
          </select></label>
          <label>审阅状态 <select name="cleaning-review-filter" value={reviewFilter} onChange={event => setReviewFilter(event.currentTarget.value)}>
            <option value="all">全部状态</option>
            <option value="unreviewed">待审阅</option>
            <option value="accept">已接受</option>
            <option value="ignore">已忽略</option>
          </select></label>
          {(filter !== 'all' || reviewFilter !== 'all') && <p role="status">
            当前筛选 {visible.length} 项，批量操作仅处理其中 {undecided.length} 项待审阅建议。应用时包含全稿已接受的 {chosen.length} 项。
          </p>}
          <button type="button" disabled={!undecided.length} onClick={() => decideRemaining('accept')}>接受其余候选</button>
          <button type="button" disabled={!undecided.length} onClick={() => decideRemaining('ignore')}>忽略其余候选</button>
          <ol>{visible.map(edit => <li key={edit.id}>
            <details>
              <summary>第 {edit.first}{edit.last === edit.first ? '' : '–' + edit.last} 行：{ruleLabels[edit.rule]}，
                {choices[edit.id] === 'accept' ? '已接受' : choices[edit.id] === 'ignore' ? '已忽略' : '待审阅'}</summary>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))', gap: '1rem' }}>
                <div>原文<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{edit.before}</pre></div>
                <div>建议<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{edit.after || '（整行移除）'}</pre></div>
              </div>
              <button type="button" aria-pressed={choices[edit.id] === 'accept'} onClick={() => decide(edit.id, 'accept')}>接受此项</button>
              <button type="button" aria-pressed={choices[edit.id] === 'ignore'} onClick={() => decide(edit.id, 'ignore')}>忽略此项</button>
              {choices[edit.id] !== undefined && <button type="button" onClick={() => withdrawDecision(edit.id)}>撤回此项审阅决定</button>}
            </details>
          </li>)}</ol>
          <button type="button" onClick={() => {
            setApplied(new Set(chosen.map(edit => edit.id)));
            setExportConfirmed(false);
            setStatus('已刷新工作副本；未写入磁盘。');
          }}>应用已接受项到工作副本</button>
          <button type="button" onClick={() => { resetReview(); setStatus('已完整恢复原始文本。'); }}>恢复原稿快照</button>
        </>}
        {copy !== null && <>
          <label>当前工作副本 <textarea name="cleaning-result" rows={8} ref={resultRef} readOnly value={copy} /></label>
          <button type="button" onClick={() => void copyResult(copy)}>复制工作副本</button>
          {exportable && <>
            <label><input name="cleaning-export-consent" type="checkbox" checked={exportConfirmed}
              onChange={event => setExportConfirmed(event.currentTarget.checked)} /> 确认将已应用的清洗工作副本另存为新 TXT</label>
            <button name="cleaning-export-copy" type="button" disabled={!exportConfirmed} onClick={downloadCopy}>下载新 TXT 供重新排版</button>
            <p>下载名：{newName}。请保留源文件并选新位置，随后用实际保存路径导入；不自动导入、替换书稿或生成 EPUB。</p>
          </> }
        </>}
        {report && <>
          <button type="button" aria-expanded={showReport} onClick={() => setShowReport(!showReport)}>查看或隐藏清洗报告</button>
          {showReport && <>
            <p>报告仅记录文件名、摘要、行号、规则和审阅结果，不含原文或保护词。</p>
            <label>清洗报告 JSON <textarea name="cleaning-report" ref={reportRef} rows={6} readOnly value={report} /></label>
            <button type="button" onClick={() => void copyResult(report, reportRef, '已复制清洗报告；未写入磁盘。')}>复制清洗报告</button>
          </>}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
