import { useLayoutEffect, useRef, useState } from 'react';
import { encodeAuthoredGlossary, glossaryReference, GLOSSARY_CLI, type GlossaryEntry, type GlossaryRef } from '../core/authoredGlossaryManifest';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';

export function StudioAuthoredGlossary({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState(false);
  const [proof, setProof] = useState<{ rows: string[][]; current: () => boolean } | null>(null);
  const [term, setTerm] = useState(''), [definition, setDefinition] = useState('');
  const [chapter, setChapter] = useState(0), [row, setRow] = useState('');
  const [refs, setRefs] = useState<GlossaryRef[]>([]), [entries, setEntries] = useState<GlossaryEntry[]>([]);
  const [status, setStatus] = useState('');
  const generation = useRef(0);
  const permitted = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt';

  function clear() {
    setProof(null); setTerm(''); setDefinition(''); setRefs([]); setEntries([]); setChapter(0); setRow(''); setStatus('');
  }
  useLayoutEffect(() => { clear(); return () => { generation.current++; }; }, [ast, permitted]);

  async function verify(file?: File) {
    const token = ++generation.current, snapshot = captureStudioBuild();
    const current = () => token === generation.current && snapshot();
    clear();
    if (!file || !permitted || busy) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast);
      if (!rows) throw new Error();
      const raw = await file.arrayBuffer();
      if (!current()) return;
      if (!verifyCompositionOriginal(ast, rows, raw)) throw new Error();
      setProof({ rows, current });
    } catch { if (current()) setStatus('无法将原始 TXT 与当前章节和段落顺序可靠对应。'); }
  }

  if (!permitted) return null;
  const input = proof?.current() ? proof : null;
  const requested = input && /^[1-9][0-9]{0,4}$/.test(row) ? glossaryReference(input.rows, term, chapter, Number(row) - 1) : null;
  const used = requested && [...entries.flatMap(entry => entry.references), ...refs].some(
    ref => ref.chapter_index === requested.chapter_index && ref.paragraph === requested.paragraph);
  const bytes = input ? encodeAuthoredGlossary(input.rows, entries) : null;
  const candidate = { term, definition, references: refs };
  const canAdd = !!input && !!encodeAuthoredGlossary(input.rows, [...entries, candidate]);
  function save() {
    if (!input?.current() || !bytes || term || definition || refs.length || busy) return;
    const blob = new Blob([Uint8Array.from(bytes).buffer], { type: 'application/json' });
    const href = URL.createObjectURL(blob), a = document.createElement('a');
    a.href = href; a.download = 'glossary.json'; document.body.append(a);
    try { a.click(); setStatus('已请求保存本地清单。未修改稿件或生成 EPUB。'); }
    finally { a.remove(); setTimeout(() => URL.revokeObjectURL(href), 1000); }
  }

  return <section aria-label="独立术语表清单">
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      generation.current++; clear(); setOpen(!open);
    }}>准备术语表清单</button>
    {open && <>
      <p>仅为 Python 独立 EPUB 模式准备清单。术语与定义由作者填写，引用必须是匹配的原段；原文会保留在清单内。</p>
      <label>重新选择原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void verify(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {input && <>
        <fieldset disabled={busy || entries.length >= 6}>
          <legend>添加术语（最多六个）</legend>
          <label>术语 <input value={term} maxLength={160} onChange={event => {
            setTerm(event.currentTarget.value); setRefs([]);
          }} /></label>
          <label>释义 <input value={definition} maxLength={1600} onChange={event => setDefinition(event.currentTarget.value)} /></label>
          <label>章节 <select value={chapter} onChange={event => { setChapter(Number(event.currentTarget.value)); setRow(''); }}>
            {ast.chapters.map((item, index) => <option key={item.id} value={index}>{item.title}</option>)}
          </select></label>
          <label>原段序号（不含章标题，1 至 {input.rows[chapter].length}）
            <input value={row} inputMode="numeric" maxLength={5} onChange={event => setRow(event.currentTarget.value)} /></label>
          {requested ? <p>{requested.paragraph}{used ? '（此段已选）' : ''}</p> : row && <p>此序号未找到唯一且只出现一次术语的完整原段。</p>}
          <button type="button" disabled={!requested || used || refs.length >= 3} onClick={() => {
            if (requested && !used && input.current()) { setRefs([...refs, requested]); setRow(''); }
          }}>添加此段引用</button>
          <p>已选 {refs.length} / 3 处</p>
          {refs.length > 0 && <ol>{refs.map(ref => <li key={ref.chapter_index + ':' + ref.paragraph}>{ast.chapters[ref.chapter_index].title}：{ref.paragraph}</li>)}</ol>}
          <button type="button" disabled={!canAdd} onClick={() => {
            if (!input.current() || !canAdd) return;
            setEntries([...entries, candidate]); setRefs([]); setTerm(''); setDefinition(''); setRow('');
          }}>确认此术语</button>
          {(term || definition || refs.length > 0) && !canAdd && <small>需填入不同术语、有效释义和 1–3 处未复用引用，且整份 JSON 不得超过 32 KiB。</small>}
        </fieldset>
        {entries.length > 0 && <>
          <ol aria-label="术语清单预览">{entries.map(entry => <li key={entry.term}>
            <strong>{entry.term}</strong>：{entry.definition}<ul>{entry.references.map((ref, index) =>
              <li key={index}>{ast.chapters[ref.chapter_index].title}：{ref.paragraph}</li>)}</ul>
          </li>)}</ol>
          <button type="button" disabled={busy} onClick={() => setEntries(entries.slice(0, -1))}>移除最后一条术语</button>
          <button type="button" disabled={busy || !bytes || !!term || !!definition || refs.length > 0} onClick={save}>保存本地 glossary.json</button>
          <p>终端预览：用原文件名替换 manuscript.txt，指定尚不存在的输出目录。Python 将再次核对具体章节和原段。</p>
          <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{GLOSSARY_CLI}</pre>
          <button type="button" disabled={busy} onClick={() => {
            if (!navigator.clipboard?.writeText) { setStatus('无法复制，请手动选中上方命令。'); return; }
            void navigator.clipboard.writeText(GLOSSARY_CLI).then(() => {
              if (input.current()) setStatus('已复制命令模板，未运行。');
            }).catch(() => { if (input.current()) setStatus('无法复制，请手动选中上方命令。'); });
          }}>复制命令模板</button>
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
