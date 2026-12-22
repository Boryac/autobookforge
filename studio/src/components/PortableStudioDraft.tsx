import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { DEFAULT_OPTIONS, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { compareStudioDraftVersions } from '../core/compareStudioDraftVersions';
import { MAX_STUDIO_DRAFT_BYTES, parseStudioDraft, saveStudioDraft, type PortableStudioDraft } from '../core/portableStudioDraft';

export function PortableStudioDraft({ apply }: { apply: (ast: BookAst) => void }) {
  const { ast, options, busy, dirty, captureStudioBuild, setOptions } = useStudio();
  const latest = useRef(0);
  const [proposal, setProposal] = useState<{ draft: PortableStudioDraft; current: () => boolean } | null>(null);
  const [status, setStatus] = useState('');
  const [compareRequested, setCompareRequested] = useState(false);
  useLayoutEffect(() => () => { latest.current++; }, []);
  const active = proposal?.current() ? proposal : null;
  const comparison = useMemo(() => ast && active && compareRequested
    ? compareStudioDraftVersions(ast, active.draft.ast) : null, [ast, active, compareRequested]);

  async function read(file?: File) {
    const id = ++latest.current;
    const current = captureStudioBuild();
    const valid = () => latest.current === id && current();
    setProposal(null);
    setCompareRequested(false);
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
      {dirty && <p>当前稿件有未保存的编辑，打开草稿会替换这些编辑。</p>}
      {ast && <button type="button" onClick={() => {
        if (active.current()) setCompareRequested(true);
      }}>只读对比当前稿件</button>}
      {ast && compareRequested && <section aria-label="草稿版本对比">
        <p>以选中的草稿为旧版，对比当前编辑稿。对比不修改稿件，也不比对排版设置。</p>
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
