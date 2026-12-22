import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { DEFAULT_OPTIONS, useStudio } from '../state/store';
import { StudioSnapshotMetadata, snapshotMetadataFields } from './StudioSnapshotMetadata';
import { validateStudioBookMetadata } from '../core/studioBookMetadata';
import type { BookAst } from '../types';
import { StudioSnapshotChapterCompare } from './StudioSnapshotChapterCompare';
import { compareStudioDraftSettings, compareStudioDraftVersions } from '../core/compareStudioDraftVersions';
import { MAX_STUDIO_DRAFT_BYTES, parseStudioDraft, saveStudioDraft, type PortableStudioDraft } from '../core/portableStudioDraft';

export function PortableStudioDraft({ apply }: { apply: (ast: BookAst) => void }) {
  const { ast, options, busy, dirty, captureStudioBuild, setOptions, commitBookMetadata } = useStudio();
  const latest = useRef(0);
  const [proposal, setProposal] = useState<{ draft: PortableStudioDraft; current: () => boolean } | null>(null);
  const [status, setStatus] = useState('');
  const [compareRequested, setCompareRequested] = useState(false);
  const [copyField, setCopyField] = useState<typeof snapshotMetadataFields[number]['key'] | null>(null);
  const [snapshotCompare, setSnapshotCompare] = useState(false);
  useLayoutEffect(() => () => { latest.current++; }, []);
  const active = proposal?.current() ? proposal : null;
  const comparison = useMemo(() => ast && active && compareRequested
    ? compareStudioDraftVersions(ast, active.draft.ast) : null, [ast, active, compareRequested]);
  const settingsChanges = useMemo(() => active && compareRequested
    ? compareStudioDraftSettings(options, active.draft.options) : [], [options, active, compareRequested]);

  async function read(file?: File) {
    const id = ++latest.current;
    const current = captureStudioBuild();
    const valid = () => latest.current === id && current();
    setProposal(null);
    setCompareRequested(false);
    setCopyField(null);
    setSnapshotCompare(false);
    setStatus('');
    if (!file) return;
    try {
      if (file.size > MAX_STUDIO_DRAFT_BYTES) throw new Error('Size limit');
      const bytes = await file.arrayBuffer();
      if (!valid()) return;
      if (bytes.byteLength > MAX_STUDIO_DRAFT_BYTES) throw new Error('Size limit');
      const draft = parseStudioDraft(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
      if (valid()) setProposal({ draft, current: valid });
    } catch {
      if (valid()) setStatus('无法读取 Studio 草稿，请选择有效的 2 MiB 以内草稿文件。');
    }
  }

  function confirmMetadataCopy() {
    if (busy || !ast || !active?.current() || !copyField) return;
    const value = active.draft.ast[copyField];
    try {
      const exact = validateStudioBookMetadata({ title: 'Draft', author: '', language: '', [copyField]: value ?? '' });
      if ((exact[copyField] ?? undefined) !== (value ?? undefined)) throw new Error('Not exact');
    } catch {
      setStatus('此快照值不符合当前编辑规则，未复制；可手动编辑项目书目信息。');
      return;
    }
    const next = commitBookMetadata(ast, { title: ast.title, author: ast.author, language: ast.language, [copyField]: value });
    if (!next) return;
    latest.current++;
    setProposal(null);
    setCopyField(null);
    setStatus('已复制所选书目字段；未打开快照，未修改正文或排版设置。');
  }

  function download() {
    if (!ast || busy) return;
    try {
      const blob = new Blob([saveStudioDraft(ast, options)], { type: 'application/json;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const revoke = URL.revokeObjectURL.bind(URL);
      const anchor = document.createElement('a');
      anchor.href = url;
      anchor.download = 'autobookforge.studio-draft.json';
      document.body.append(anchor);
      try { anchor.click(); } finally {
        anchor.remove();
        setTimeout(() => revoke(url), 1000);
      }
      setStatus('已请求浏览器保存草稿副本。');
    } catch {
      setStatus('无法保存草稿，请检查稿件格式及 2 MiB 大小限制。');
    }
  }

  return <section aria-label="本地 Studio 草稿">
    <p className="abf-hint">草稿副本含正文和排版设置，不含本机导出路径或版权审批设置；不是 Bookfile 或导出成品。</p>
    {ast && <button type="button" className="abf-btn tiny" disabled={busy} onClick={download}>保存草稿副本</button>}
    <label>打开草稿文件 <input aria-label="打开草稿文件" type="file" accept=".json,application/json" disabled={busy}
      onChange={event => { void read(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
    {active && <div>
      <p>草稿：{active.draft.ast.title} · {active.draft.ast.chapters.length} 章</p>
      <button type="button" onClick={() => setSnapshotCompare(open => !open)}>
        {snapshotCompare ? '关闭两份草稿对比' : '与另一份草稿只读对比'}
      </button>
      {snapshotCompare && <StudioSnapshotChapterCompare first={active.draft} firstCurrent={active.current} />}
      {dirty && <p>当前稿件有未保存的编辑，打开草稿会替换这些编辑。</p>}
      {ast && <button type="button" onClick={() => {
        if (active.current()) setCompareRequested(true);
      }}>只读对比当前稿件</button>}
      {ast && compareRequested && <section aria-label="草稿版本对比">
        <p>以选中的草稿为旧版，对比当前编辑稿和可携带的排版设置。对比不修改稿件或设置。</p>
        <StudioSnapshotMetadata before={active.draft.ast} after={ast} beforeLabel="旧版草稿" afterLabel="当前草稿" />
        <p>可只复制一个书目字段，不替换正文或排版设置。</p>
        {snapshotMetadataFields.filter(({ key }) => active.draft.ast[key] !== ast[key]).map(({ key, label }) =>
          <button key={key} type="button" disabled={busy} aria-pressed={copyField === key}
            onClick={() => { if (active.current()) { setCopyField(key); setStatus(''); } }}>选取旧版{label}</button>
        )}
        {copyField && <div>
          <p>只复制已选字段，以上表中的旧版值为准。</p>
          <button type="button" disabled={busy} onClick={confirmMetadataCopy}>确认复制所选书目字段</button>
          <button type="button" onClick={() => setCopyField(null)}>取消复制</button>
        </div>}
        <h4>排版和导出偏好</h4>
        <p>只比较保存的设置，不核验已导出的 EPUB 或 PDF，也不比较本机路径及版权审批。</p>
        {settingsChanges.length ? <table>
          <caption>变化的排版和导出偏好</caption>
          <thead><tr><th scope="col">设置</th><th scope="col">旧版草稿</th><th scope="col">当前设置</th></tr></thead>
          <tbody>{settingsChanges.map(row => <tr key={row.key}>
            <th scope="row">{row.label}</th><td>{row.previous}</td><td>{row.current}</td>
          </tr>)}</tbody>
        </table> : <p>可携带的排版设置没有变化。</p>}
        {!comparison && <p role="status">稿件超出对比范围，或有缺失、重复的章节标识；未尝试猜测对应关系。</p>}
        {comparison && <>
          <p>旧版：{comparison.previousTitle} · 当前：{comparison.currentTitle}</p>
          {comparison.metadataChanged && <p>书名、作者或语言有变更。</p>}
          {comparison.rows.length === 0 && <p>没有章节变化。</p>}
          {comparison.rows.length > 200 && <p>共 {comparison.rows.length} 个变化章节，显示前 200 个。</p>}
          <ol>{comparison.rows.slice(0, 200).map(row => <li key={row.id}>
            <span>{row.title || '无标题章节'}</span>
            {row.added && <span> · 当前新增</span>}
            {row.removed && <span> · 当前删除</span>}
            {row.moved && <span> · 相对顺序变更</span>}
            {row.titleChanged && <span> · 标题变更</span>}
            {row.blocksChanged && <span> · 内容块变更</span>}
            {row.exact && <details>
              <summary>核对第 {row.exact.block} 块的原文</summary>
              <p>旧版：<del>{row.exact.before}</del></p>
              <p>当前：<ins>{row.exact.after}</ins></p>
            </details>}
            {row.blocksChanged && !row.exact && <p>块结构、多块内容或长文本有变更，不自动逐块配对。</p>}
          </li>)}</ol>
        </>}
      </section>}
      <button type="button" disabled={busy} onClick={() => {
        if (busy || !active.current()) return;
        latest.current++;
        setProposal(null);
        setOptions({ ...active.draft.options, commercial: DEFAULT_OPTIONS.commercial,
          allow_noncommercial: DEFAULT_OPTIONS.allow_noncommercial });
        apply(active.draft.ast);
      }}>确认打开草稿</button>
      <button type="button" onClick={() => { latest.current++; setProposal(null); }}>取消打开草稿</button>
    </div>}
    {status && <p role="status">{status}</p>}
  </section>;
}
