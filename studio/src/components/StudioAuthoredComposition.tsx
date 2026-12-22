import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { StudioTranscriptCompositionPreview, isTranscriptPair } from './StudioTranscriptCompositionPreview';
import { StudioPythonPreviewHandoff } from './StudioPythonPreviewHandoff';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';
import {
  COMPOSITION_CHILD_LIMITS, MAX_COMPOSITION_PLACEMENTS, MAX_COMPOSITION_TXT_BYTES, COMPOSITION_V2_PAIRS,
  buildCompositionManifest, childMatchesChapter, compositionAdditionFits, compositionDraftRows, compositionPairAllowed,
  locateCompositionRawSpan, parseCompositionChild, validCompositionChildName, verifyCompositionOriginal,
  type CompositionKind, type CompositionVersion, type StoredCompositionSelection,
} from '../core/authoredCompositionManifest';

const labels: Record<CompositionKind, string> = {
  chat: '对话气泡', epigraph: '章前引语', interview: '访谈', letter: '书信', 'self-check': '自查题',
  sidenote: '旁注', timeline: '时间线', verse: '诗节', procedure: '技术流程', 'reference-table': '双列参考表', 'system-panel': '系统面板',
};

const reviewJson = (manifest: NonNullable<ReturnType<typeof buildCompositionManifest>>) => JSON.stringify(manifest, null, 2) + '\n';
async function byteDigest(bytes: ArrayBuffer) {
  try {
    const bytesHash = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
    return Array.from(bytesHash, byte => byte.toString(16).padStart(2, '0')).join('');
  } catch { return ''; }
}

type Draft = { current: () => boolean; selections: StoredCompositionSelection[] };

export function StudioAuthoredComposition({ source }: { source: BookAst }) {
  const { dirty, importOrigin, busy, captureStudioBuild } = useStudio();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [version, setVersion] = useState<CompositionVersion>('v1');
  const [sourceName, setSourceName] = useState('');
  const [sourceSha, setSourceSha] = useState(''), [designSha, setDesignSha] = useState('');
  const [rawRows, setRawRows] = useState<string[] | null>(null);
  const [chapter, setChapter] = useState('');
  const [kind, setKind] = useState<CompositionKind | ''>('');
  const [message, setMessage] = useState('');
  const [review, setReview] = useState<ReturnType<typeof buildCompositionManifest>>(null);
  const latestFile = useRef(0);
  const eligible = !dirty && importOrigin === 'desktop-local' && source.source_kind === 'txt' && source.chapters.length >= 1;
  const active = eligible && draft?.current() ? draft : null;
  const isOpen = !!active;
  const rows = useMemo(() => isOpen ? compositionDraftRows(source) : null, [source, isOpen]);
  useLayoutEffect(() => () => { latestFile.current++; }, [source]);
  if (!eligible) return null;

  const needsOriginal = version === 'v2' && !rawRows;
  const systemNeedsOriginal = kind === 'system-panel' && !rawRows;
  const group = active?.selections.filter(row => row.index === Number(chapter)) ?? [];

  function invalidateReview() { latestFile.current++; setReview(null); setDesignSha(''); setMessage(''); }
  async function readOriginal(file?: File) {
    if (!active?.current() || !rows || busy) return;
    const token = ++latestFile.current;
    const valid = () => token === latestFile.current && active.current();
    setReview(null); setDesignSha(''); setMessage(''); setChapter(''); setKind(''); setRawRows(null); setSourceName(''); setSourceSha('');
    if (version === 'v2') setDraft({ ...active, selections: [] });
    if (!file) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!valid()) return;
      const original = verifyCompositionOriginal(source, rows, bytes);
      if (!original) throw new Error();
      const sha = version === 'v2' ? await byteDigest(bytes) : '';
      if (!valid()) return;
      setRawRows(original); setSourceName(file.name); setSourceSha(sha);
      setMessage('已核对原始 TXT 的所有非空行，可以选择无重叠的子清单。');
    } catch {
      if (valid()) setMessage('原始 TXT 须是 2 MiB 内的 UTF-8 文件，所有非空行必须与当前已导入书稿严格一致。');
    }
  }

  async function upload(file?: File) {
    const token = ++latestFile.current;
    setReview(null); setDesignSha(''); setMessage('');
    if (!file || !kind || chapter === '' || !active?.current() || !rows || needsOriginal || systemNeedsOriginal || busy) return;
    const index = Number(chapter), selectedChapter = source.chapters[index];
    const valid = () => token === latestFile.current && active.current();
    if (active.selections.length >= MAX_COMPOSITION_PLACEMENTS ||
        active.selections.some(row => row.name.toLowerCase() === file.name.toLowerCase())) {
      setMessage('子清单数已达上限，或文件名与已选子清单重复。先移除旧条目再添加。');
      return;
    }
    if (!validCompositionChildName(file.name) || file.size > COMPOSITION_CHILD_LIMITS[kind] * 1024) {
      setMessage('子清单文件名不兼容或文件超出设计上限。');
      return;
    }
    try {
      const bytes = await file.arrayBuffer();
      if (!valid()) return;
      const selection = parseCompositionChild(kind, file.name, bytes);
      if (!selection) { setMessage('子清单格式、字段或字节数与所选版式不匹配。'); return; }
      if (!selectedChapter || !childMatchesChapter(rows, selection, index, selectedChapter)) {
        setMessage('子清单章号或章题不符，或所选原文不在该章唯一匹配。未添加。');
        return;
      }
      if (active.selections.reduce((size, prior) => size + prior.bytes, selection.bytes) > 192 * 1024) {
        setMessage('子清单总大小超过 192 KiB。');
        return;
      }
      const row = { ...selection, chapter: selectedChapter };
      if (!compositionAdditionFits(version, rawRows, active.selections, row)) {
        setMessage('同章组合不受支持，或者原始 TXT 中的选段不唯一、有重叠。未添加。');
        return;
      }
      const sha256 = version === 'v2' && (row.kind === 'chat' || row.kind === 'sidenote') ? await byteDigest(bytes) : undefined;
      if (!valid()) return;
      setDraft({ ...active, selections: [...active.selections, { ...row, sha256 }] });
      setChapter(''); setKind('');
      setMessage('已核对并加入子清单，只记录其文件名。');
    } catch { if (valid()) setMessage('无法读入所选本地文件。'); }
  }

  function download() {
    if (!review || !active?.current() || busy || !rows) return;
    const manifest = buildCompositionManifest(source, rows, active.selections, version, rawRows);
    if (!manifest) return;
    const json = reviewJson(manifest);
    if (new TextEncoder().encode(json).byteLength > 12 * 1024) return;
    const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url; link.download = 'design.json'; document.body.append(link);
    try { link.click(); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
    setMessage('已请求下载 design.json，没有复制或修改子清单。');
  }

  return <section aria-label="组合版式父清单" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={!!active} disabled={busy} onClick={() => {
      invalidateReview(); setChapter(''); setKind(''); setRawRows(null); setSourceName(''); setSourceSha(''); setVersion('v1');
      setDraft(active ? null : { current: captureStudioBuild(), selections: [] });
    }}>组装组合版式清单</button>
    {active && <>
      <p>选择 2–12 份子清单，且至少两种版式。章号从 0 开始；子清单的章号与原文必须与当前未编辑的 TXT 匹配。Studio 不猜测 Python 分章。</p>
      <label>组合规则 <select value={version} disabled={busy} onChange={event => {
        if (!active.current()) return;
        invalidateReview(); setChapter(''); setKind(''); setRawRows(null); setSourceName(''); setSourceSha('');
        setDraft({ ...active, selections: [] });
        setVersion(event.currentTarget.value === 'v2' ? 'v2' : 'v1');
      }}>
        <option value="v1">v1 · 每章一个版式（默认）</option>
        <option value="v2">v2 · 允许指定的同章组合</option>
      </select></label>
      <p className="abf-hint">切换组合规则将清除当前选择。{version === 'v1' && source.chapters.length === 1 ? '单章需要显式选择 v2 才能组合。' : ''}</p>
      {rows && <>
        {version === 'v2' && <p>只允许以下同章组合，各子清单不得使用同一行：{COMPOSITION_V2_PAIRS.map(([a, b]) => labels[a] + '＋' + labels[b]).join('、')}。</p>}
        {version === 'v1' && <p>系统面板必须核对完整原始 TXT。其他 v1 版式可选做此核对，以生成本地命令。</p>}
        <label>核对完整原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy}
          onChange={event => { void readOriginal(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      </>}
      {!rows ? <p role="status">当前书稿的章节标识、章题或段落不能可靠核对，请直接用 Python CLI 验证原稿与清单。</p> : <>
        <label>组合目标章节 <select aria-label="组合目标章节" value={chapter} disabled={busy || needsOriginal || active.selections.length >= MAX_COMPOSITION_PLACEMENTS}
          onChange={event => { if (active.current()) { invalidateReview(); setChapter(event.currentTarget.value); setKind(''); } }}>
          <option value="">请选择当前稿件中的确切章节</option>
          {source.chapters.map((item, index) => <option key={item.id} value={index}
            disabled={active.selections.filter(row => row.index === index).length >= (version === 'v2' ? 2 : 1)}>{index} · {item.title}</option>)}
        </select></label>
        <label>组合子清单种类 <select aria-label="组合子清单种类" value={kind} disabled={busy || needsOriginal || active.selections.length >= MAX_COMPOSITION_PLACEMENTS}
          onChange={event => {
            if (!active.current()) return;
            const next = event.currentTarget.value;
            if (next !== '' && !Object.prototype.hasOwnProperty.call(labels, next)) return;
            invalidateReview(); setKind(next as CompositionKind | '');
          }}>
          <option value="">请选择版式</option>
          {(Object.keys(labels) as CompositionKind[]).map(value => <option value={value} key={value} disabled={version === 'v2' && group.length > 0 &&
            (group.length !== 1 || !compositionPairAllowed(group[0].kind, value))}>{labels[value]}</option>)}
        </select></label>
        {systemNeedsOriginal && <p role="status">系统面板需先核对完整原始 TXT，之后再选择章号和子清单。</p>}
        <label>选择并核对子清单 <input type="file" accept=".json,application/json"
          disabled={busy || needsOriginal || systemNeedsOriginal || chapter === '' || kind === '' || active.selections.length >= MAX_COMPOSITION_PLACEMENTS}
          onChange={event => { void upload(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        {active.selections.length > 0 && <ul aria-label="已核对的子清单">
          {active.selections.map(row => <li key={row.name}>
            {row.index} · {row.chapter.title} · {labels[row.kind]} · <code>{row.name}</code>{' '}
            <button type="button" disabled={busy} onClick={() => {
              if (!active.current()) return;
              invalidateReview(); setDraft({ ...active, selections: active.selections.filter(item => item !== row) });
            }}>移除此子清单</button>
          </li>)}
        </ul>}
        <button type="button" disabled={busy || needsOriginal || active.selections.length < 2} onClick={() => {
          if (!active.current()) return;
          const token = ++latestFile.current;
          setDesignSha('');
          const preview = buildCompositionManifest(source, rows, active.selections, version, rawRows);
          setReview(preview);
          if (preview && version === 'v2' && isTranscriptPair(active.selections)) {
            void byteDigest(new TextEncoder().encode(reviewJson(preview)).buffer).then(sha => {
              if (token === latestFile.current && active.current()) setDesignSha(sha);
            });
          }
          setMessage(preview ? '' : '至少需要两种版式；章号、标题、文件名与原文也必须一一匹配。');
        }}>预览组合父清单</button>
        {review && <section aria-label="组合父清单映射">
          {version === 'v2' && <p>v2 同章组合 · 下列行号按重新核对的 TXT 非空行计数。</p>}
          <ol>{review.placements.map(row => {
            const selected = active.selections.find(item => item.name === row.selection);
            const span = version === 'v2' && rawRows && selected ? locateCompositionRawSpan(rawRows, selected) : null;
            return <li key={row.selection}>
              {selected?.index} · {row.chapter_title} · {labels[row.kind]} · <code>{row.selection}</code>
              {span && <span> · 原稿第 {span.start + 1}–{span.end} 个非空行</span>}
            </li>;
          })}</ol>
          <p>请把 design.json 和所有子清单放在同一目录，保持所示文件名。无法从 Studio 验证目录或 Python 最终分章；Python CLI 会重新读取并核对实际原稿。</p>
          <button type="button" disabled={busy} onClick={download}>下载组合父清单 design.json</button>
          {sourceName && <StudioPythonPreviewHandoff sourceName={sourceName} mode="composition" children={review.placements.map(row => row.selection)} />}
          {sourceName && version === 'v2' && isTranscriptPair(active.selections) &&
            <StudioTranscriptCompositionPreview key={designSha} sourceName={sourceName} sourceSha={sourceSha} designSha={designSha}
              selections={active.selections} busy={busy} current={active.current} />}
        </section>}
      </>}
      {message && <p role="status">{message}</p>}
    </>}
  </section>;
}
