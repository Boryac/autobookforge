import { useLayoutEffect, useRef, useState } from 'react';
import { bibliographyCitation, encodeBibliographyManifest, type StudioBibliographyEntry } from '../core/authoredBibliographyManifest';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import type { GlossaryRef } from '../core/authoredGlossaryManifest';
import type { BookAst } from '../types';
import { useStudio } from '../state/store';
import { BIBLIOGRAPHY_STYLES, buildBibliographyPowerShell, type BibliographyStyle } from '../core/authoredPythonHandoff';

async function bibliographyDigest(bytes: BufferSource): Promise<string | undefined> {
  try {
    const result = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
    return Array.from(result, byte => byte.toString(16).padStart(2, '0')).join('');
  } catch { return undefined; }
}

const styleLabels: Record<BibliographyStyle, string> = {
  literary: '文艺（默认）', minimal: '简约', marginal: '侧题', stepmanual: '工序', registryfolio: '表册', versefolio: '诗笺',
  referencefolio: '文献（referencefolio）', citationcabinet: '引证匣（citationcabinet）',
};

export function StudioAuthoredBibliography({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt';
  const [open, setOpen] = useState(false), [status, setStatus] = useState('');
  const [proof, setProof] = useState<{ name: string; sha?: string; rows: string[][]; current: () => boolean } | null>(null);
  const [marker, setMarker] = useState(''), [reference, setReference] = useState('');
  const [chapter, setChapter] = useState(0), [paragraph, setParagraph] = useState('');
  const [cites, setCites] = useState<GlossaryRef[]>([]), [entries, setEntries] = useState<StudioBibliographyEntry[]>([]);
  const [saved, setSaved] = useState(false);
  const [style, setStyle] = useState<BibliographyStyle>('literary');
  const [approval, setApproval] = useState<{ attempt: object; command?: string; failed?: boolean } | null>(null);
  const generation = useRef(0);
  function clearEntry() { setMarker(''); setReference(''); setCites([]); setParagraph(''); }
  function clear() { clearEntry(); setChapter(0); setProof(null); setEntries([]); setSaved(false); setStyle('literary'); setApproval(null); setStatus(''); }
  useLayoutEffect(() => { clear(); return () => { generation.current++; }; }, [ast, allowed]);

  async function read(file?: File) {
    const token = ++generation.current, captured = captureStudioBuild();
    const current = () => token === generation.current && captured();
    clear();
    if (!file || busy || !allowed) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (!rows || !verifyCompositionOriginal(ast, rows, raw)) throw new Error();
      const sha = await bibliographyDigest(raw);
      if (current()) setProof({ name: file.name, sha, rows, current });
    } catch { if (current()) setStatus('请选择与当前章节和原段一致的完整 UTF-8 TXT。'); }
  }

  if (!allowed) return null;
  const active = proof?.current() ? proof : null;
  const cite = active && /^[1-9][0-9]{0,4}$/.test(paragraph) ?
    bibliographyCitation(active.rows, marker, chapter, Number(paragraph) - 1) : null;
  const duplicate = !!cite && [...cites,...entries.flatMap(entry => entry.citations)].some(row =>
    row.chapter_index === cite.chapter_index && row.paragraph === cite.paragraph);
  const candidate: StudioBibliographyEntry = { marker, reference, citations: cites };
  const canAdd = !!active && !!encodeBibliographyManifest(active.rows, [...entries, candidate]);
  const json = active ? encodeBibliographyManifest(active.rows, entries) : null;
  const pending = !!marker || !!reference || !!cites.length;

  async function confirm() {
    if (!active?.current() || !active.sha || !json || !saved || busy || pending) return;
    const attempt = {};
    setApproval({ attempt });
    const sha = await bibliographyDigest(new TextEncoder().encode(json));
    const command = sha ? buildBibliographyPowerShell(active.name, active.sha, sha, style) : null;
    setApproval(previous => active.current() && previous?.attempt === attempt
      ? command ? { attempt, command } : { attempt, failed: true } : previous);
  }

  function save() {
    if (!active?.current() || !json || busy || pending) return;
    const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'bibliography.json'; document.body.append(link);
    try { link.click(); setSaved(true); setStatus('已请求保存参考文献清单；未修改稿件。'); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
  }

  return <section aria-label="参考文献清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      generation.current++; clear(); setOpen(!open);
    }}>准备参考文献清单</button>
    {open && <>
      <p>作者明确填写文献说明并选择原文已有标记。不会查询 DOI、补写来源或修改稿件。清单保存所选完整原段。</p>
      <label>完整原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void read(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {active && <>
        <fieldset disabled={busy || entries.length >= 12}>
          <legend>添加参考文献（最多十二条）</legend>
          <label>原文引用标记 <input value={marker} maxLength={96} disabled={cites.length > 0} onChange={event => { setMarker(event.currentTarget.value); setApproval(null); }} /></label>
          <label>完整文献说明 <input value={reference} maxLength={2400} onChange={event => { setReference(event.currentTarget.value); setApproval(null); }} /></label>
          <label>章节 <select value={chapter} onChange={event => { setChapter(Number(event.currentTarget.value)); setParagraph(''); }}>
            {ast.chapters.map((ch,i) => <option key={ch.id} value={i}>{i} · {ch.title}</option>)}
          </select></label>
          <label>原段序号（不含章标题，1 至 {active.rows[chapter].length}）
            <input value={paragraph} inputMode="numeric" maxLength={5} onChange={event => setParagraph(event.currentTarget.value)} />
          </label>
          {cite ? <p style={{ overflowWrap: 'anywhere' }}>{cite.paragraph}{duplicate ? '（该段已选）' : ''}</p> :
            paragraph && <p>未找到唯一原段，或引用标记在该段不只出现一次。</p>}
          <button type="button" disabled={!cite || duplicate || cites.length >= 4} onClick={() => {
            if (!active.current() || !cite || duplicate) return;
            setCites([...cites, cite]); setParagraph('');
          }}>添加此段引文</button>
          {cites.length > 0 && <ol>{cites.map(row => <li style={{ overflowWrap: 'anywhere' }} key={row.chapter_index + ':' + row.paragraph}>
            {ast.chapters[row.chapter_index].title}：{row.paragraph}</li>)}</ol>}
          <button type="button" disabled={!canAdd} onClick={() => {
            if (!active.current() || !canAdd) return;
            setEntries([...entries, candidate]); setSaved(false); setApproval(null); clearEntry();
          }}>确认此条文献</button>
          {pending && <button type="button" onClick={clearEntry}>清空未确认文献</button>}
          {pending && !canAdd && <small>请填写唯一标记和文献说明，选择 1–4 处独立引文；JSON 上限 48 KiB。</small>}
        </fieldset>
        {entries.length > 0 && <>
          <ol aria-label="参考文献清单预览" style={{ overflowWrap: 'anywhere' }}>{entries.map(entry => <li key={entry.marker}>
            <strong>{entry.marker}</strong> {entry.reference}
            <ul>{entry.citations.map((row,i) => <li key={i}>{ast.chapters[row.chapter_index].title}：{row.paragraph}</li>)}</ul>
          </li>)}</ol>
          <button type="button" disabled={busy} onClick={() => { setEntries(entries.slice(0,-1)); setSaved(false); setApproval(null); }}>移除最后一条文献</button>
          <button type="button" disabled={!json || pending || busy} onClick={save}>保存参考文献清单 JSON</button>
          {saved && json && !pending && <section aria-label="参考文献 EPUB 预览">
            <label>参考文献预览样式 <select name="bibliography-style" disabled={busy} value={style} onChange={event => {
              const next = BIBLIOGRAPHY_STYLES.find(value => value === event.currentTarget.value);
              if (next && active.current()) { setStyle(next); setApproval(null); }
            }}>
              {BIBLIOGRAPHY_STYLES.map(key => <option key={key} value={key}>{styleLabels[key]}</option>)}
            </select></label>
            <p>两个参考文献样式沿用同一组作者确认的引文和返回链接，不核实文献真实性、著作权或 DOI。</p>
            {!active.sha && <p role="status">无法核验原稿摘要；仅可下载清单，未生成命令。</p>}
            {active.sha && <label><input type="checkbox" name="bibliography-consent" checked={!!approval && !approval.failed}
              disabled={busy} onChange={event => {
                if (active.current()) { if (event.currentTarget.checked) void confirm(); else setApproval(null); }
              }} /> 我已核对参考文献、原稿定位及预览样式</label>}
            {approval?.failed && <p role="status">无法核验文件名或清单摘要，未生成命令。</p>}
            {approval?.command && !busy && <>
              <p>请将原始 TXT 与下载的 bibliography.json 放在同一文件夹，从该文件夹手动运行。命令先核对两份文件的字节，再生成全新 EPUB 预览；Studio 不执行、不修改原稿或发布。</p>
              <label>PowerShell 预览命令 <textarea name="bibliography-command" readOnly rows={5} spellCheck={false}
                value={approval.command} onFocus={event => event.currentTarget.select()} /></label>
            </>}
          </section>}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
