import { useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri, type ShelfCatalog, type ShelfDetails, type ShelfSavedCheck, type ShelfProofReceipt, type ShelfProofVerification, type ShelfProofComparison } from '../../ipc';
import { useStudio } from '../../state/store';
import { WorkspaceStarter } from './WorkspaceStarter';

export function WorkspaceShelf() {
  const { ast, busy, dirty, lang, loadAst, options, captureImportWorkspace } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [path, setPath] = useState('');
  const [seriesScope, setSeriesScope] = useState('all');
  const [catalog, setCatalog] = useState<{ path: string; data: ShelfCatalog } | null>(null);
  const [entry, setEntry] = useState<{ id: string; data: ShelfDetails } | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState('');
  const [consent, setConsent] = useState<{ draft: typeof ast; path: string; id: string } | null>(null);
  const [savedCheck, setSavedCheck] = useState<ShelfSavedCheck | null>(null);
  const [showProof, setShowProof] = useState(false);
  const [proofReceipt, setProofReceipt] = useState<ShelfProofReceipt | null>(null);
  const [proofVerified, setProofVerified] = useState<ShelfProofVerification | null>(null);
  const [comparison, setComparison] = useState<ShelfProofComparison | null>(null);
  const activeVerification = useRef<number | null>(null);

  const checkSelection = useRef<{ path: string; id: string } | null>(null);
  const activeProof = useRef<number | null>(null);
  const mounted = useRef(false);

  const cancelProof = (id: number) => { void api.workspaceShelfCancelProof(id).catch(() => {}); };
  const forgetProof = (id: number) => { void api.workspaceShelfForgetProof(id).catch(() => {}); };

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      checkSelection.current = null;
      if (activeProof.current !== null) cancelProof(activeProof.current);
      activeProof.current = null;
      if (activeVerification.current !== null) forgetProof(activeVerification.current);
      activeVerification.current = null;
    };
  }, []);

  function clearSavedCheck(preserveProof = false) {
    checkSelection.current = null;
    if (activeProof.current !== null) cancelProof(activeProof.current);
    activeProof.current = null;
    setSavedCheck(null);
    setShowProof(false);
    if (!preserveProof) {
      if (activeVerification.current !== null) forgetProof(activeVerification.current);
      activeVerification.current = null;
      setProofReceipt(null);
    }
    setProofVerified(null);
    setComparison(null);
  }
  const latestSelection = useRef({ catalog, entry });
  latestSelection.current = { catalog, entry };
  const confirmed = consent !== null && consent.draft === ast && consent.path === catalog?.path && consent.id === entry?.id;
  const locked = useRef(false);
  async function execute(fn: () => Promise<void>) {
    if (locked.current || busy) return;
    locked.current = true;
    setPending(true); setError(''); setReceipt('');
    try { await fn(); } catch (e) { if (mounted.current) setError(e instanceof Error ? e.message : String(e)); }
    finally { if (mounted.current) setPending(false); locked.current = false; }
  }
  async function preflightSavedBook() {
    if (!catalog || !entry || locked.current || busy) return;
    clearSavedCheck(true);
    const request = { path: catalog.path, id: entry.id };
    checkSelection.current = request;
    await execute(async () => {
      const result = await api.workspaceShelfPreflight(request.path, request.id);
      if (checkSelection.current !== request || result.member_id !== request.id) {
        if (result.proof_confirmation_id !== null) cancelProof(result.proof_confirmation_id);
        if (checkSelection.current !== request) return;
        throw new Error(t('返回的书籍与当前选择不符，请重试。', 'The saved check returned a different book. Try again.'));
      }
      activeProof.current = result.proof_confirmation_id;
      setSavedCheck(result);
    });
  }

  async function buildSavedProof() {
    if (!showProof || locked.current || busy || !savedCheck || !catalog || !entry) return;
    const id = savedCheck.proof_confirmation_id;
    const source = checkSelection.current;
    if (id === null || activeProof.current !== id || !source || source.id !== entry.id
        || source.path !== catalog.path || savedCheck.member_id !== entry.id) return;
    activeProof.current = null;
    setShowProof(false);
    setSavedCheck({ ...savedCheck, proof_confirmation_id: null });
    await execute(async () => {
      const completed = await api.workspaceShelfBuildEpubProof(source.path, source.id, id);
      if (!mounted.current || checkSelection.current !== source || completed.member_id !== source.id) {
        forgetProof(completed.verification_id);
        return;
      }
      activeVerification.current = completed.verification_id;
      setProofReceipt(completed);
      setProofVerified(null);
      setComparison(null);
    });
  }

  async function verifySavedProof() {
    if (locked.current || busy || !catalog || !entry || !proofReceipt) return;
    const proof = proofReceipt.verification_id;
    const source = checkSelection.current;
    if (activeVerification.current !== proof || !source || source.path !== catalog.path
      || source.id !== entry.id || proofReceipt.member_id !== entry.id) return;
    setProofVerified(null);
    await execute(async () => {
      const checked = await api.workspaceShelfVerifyEpubProof(source.path, source.id, proof);
      if (mounted.current && checkSelection.current === source && activeVerification.current === proof
        && checked.member_id === source.id && checked.artifact_intact) setProofVerified(checked);
    });
  }

  async function compareProofs() {
    if (locked.current || busy || !catalog || !entry || !proofReceipt || proofReceipt.previous_verification_id === null) return;
    const earlier = proofReceipt.previous_verification_id;
    const later = proofReceipt.verification_id;
    const source = checkSelection.current;
    if (activeVerification.current !== later || !source || source.path !== catalog.path
      || source.id !== entry.id || proofReceipt.member_id !== entry.id) return;
    setComparison(null);
    await execute(async () => {
      const result = await api.workspaceShelfCompareEpubProofs(source.path, source.id, earlier, later);
      if (mounted.current && checkSelection.current === source && activeVerification.current === later
        && result.member_id === source.id) setComparison(result);
    });
  }

  async function open() {
    if (!catalog || !entry || locked.current || busy || (dirty && !confirmed)) return;
    setConsent(null);
    const workspaceIsCurrent = captureImportWorkspace(ast, options);
    const selectionIsCurrent = () => mounted.current && latestSelection.current.catalog === catalog
      && latestSelection.current.entry === entry && workspaceIsCurrent();
    await execute(async () => {
      const stale = () => new Error(t('当前工作区已变化，未打开书稿。请重新确认。', 'The active workspace changed. The book was not opened. Confirm again.'));
      if (!selectionIsCurrent()) throw stale();
      const next = await api.workspaceShelfOpen(catalog.path, entry.id);
      if (!mounted.current) return;
      if (!selectionIsCurrent()) throw stale();
      loadAst(next);
      setReceipt(t('已从只读源文件打开 Studio 草稿：', 'Opened a Studio draft without modifying its sources: ') + next.title);
    });
  }
  const desktop = isTauri();
  const info = entry?.data;
  const matchesSeries = (book: ShelfCatalog['books'][number], scope: string) =>
    scope === 'all' || (book.series === null ? scope === 'standalone' : scope === 'series:' + book.series);
  const visibleBooks = catalog?.data.books.filter(book => matchesSeries(book, seriesScope)) ?? [];
  function filterSeries(scope: string) {
    if (!catalog || locked.current || busy) return;
    if (scope !== 'all' && scope !== 'standalone' && !catalog.data.series.some(series => scope === 'series:' + series.id)) return;
    setSeriesScope(scope);
    if (entry && !catalog.data.books.some(book => book.id === entry.id && matchesSeries(book, scope))) {
      setEntry(null);
      setConsent(null);
      clearSavedCheck();
      setError('');
      setReceipt('');
    }
  }
  return <details style={{ marginTop: 12 }}>
    <summary>{t('本地书架与丛书', 'Local bookshelf and series')}</summary>
    {!desktop ? <p>{t('网页版本无法读取本地书架，请用桌面版。', 'Use desktop Studio to open a local bookshelf.')}</p> : <>
      <p style={{ fontSize: 12 }}>{t('加载目录不会打开稿件。只有选择具体书籍后才会读取它的配置。', 'Loading a catalog does not open a manuscript. Selecting a book reads only its configuration.')}</p>
      <form onSubmit={(e) => { e.preventDefault(); if (!path.trim() || locked.current || busy) return; const input = path.trim(); setCatalog(null); setSeriesScope('all'); setEntry(null); setConsent(null); clearSavedCheck(); void execute(async () => setCatalog({ path: input, data: await api.workspaceShelf(input) })); }}>
        <label htmlFor="workspace-shelf-path">{t('Workspace.toml 完整路径', 'Full Workspace.toml path')}</label>
        <input id="workspace-shelf-path" value={path} disabled={pending || busy} onChange={(e) => { setPath(e.target.value); setCatalog(null); setSeriesScope('all'); setEntry(null); setConsent(null); clearSavedCheck(); setError(''); setReceipt(''); }} style={{ width: '100%' }} />
        <button type="submit" className="btn-secondary" disabled={!path.trim() || pending || busy}>{t('加载书架', 'Load shelf')}</button>
      </form>
      {catalog && <>
        <p>{t('丛书：', 'Series: ')}{catalog.data.series.map((s) => s.name).join(' · ') || t('无', 'None')}</p>
        {catalog.data.books.length === 0 && <p>{t('目录中没有书籍。', 'This catalog has no books.')}</p>}
        {catalog.data.books.length > 0 && catalog.data.series.length > 0 && <p>
          <label htmlFor="workspace-shelf-series">{t('按丛书筛选', 'Filter by series')}</label>{' '}
          <select id="workspace-shelf-series" disabled={pending || busy} value={seriesScope} onChange={event => filterSeries(event.target.value)}>
            <option value="all">{t('全部书籍', 'All books')}</option>
            <option value="standalone">{t('独立书籍', 'Standalone')}</option>
            {catalog.data.series.map(series => <option key={series.id} value={'series:' + series.id}>{series.name} ({series.id})</option>)}
          </select>
        </p>}
        {catalog.data.books.length > 0 && visibleBooks.length === 0 && <p role="status">
          {t('此范围没有书籍。', 'No books in this scope.')}
        </p>}
        {visibleBooks.length > 0 && <form onSubmit={(e) => e.preventDefault()}>
          <label htmlFor="workspace-shelf-book">{t('选择书籍查看配置', 'Choose a book to inspect')}</label>{' '}
          <select id="workspace-shelf-book" disabled={pending || busy} value={entry?.id ?? ''} onChange={(e) => {
            const id = e.target.value;
            setEntry(null); setConsent(null); clearSavedCheck();
            if (visibleBooks.some(book => book.id === id)) void execute(async () => setEntry({ id, data: await api.workspaceShelfDetails(catalog.path, id) }));
          }}>
            <option value="">{t('请选择', 'Choose a book')}</option>
            {visibleBooks.map((b) => <option key={b.id} value={b.id}>{b.id} · {catalog.data.series.find((s) => s.id === b.series)?.name ?? t('独立书籍', 'Standalone')} · {b.bookfile}</option>)}
          </select>
        </form>}
        {info && <section aria-label={t('生效配置', 'Effective configuration')}>
          <h3>{info.title}</h3>
          <p style={{ fontSize: 12 }}>{t('此处显示合并结果：书架默认值→丛书默认值→本书覆盖。打开草稿仅加载元数据与 TXT／Markdown 内容，不复制素材，也不应用下列出版预设。', 'Effective values combine workspace defaults, then series defaults, then book overrides. Opening a draft loads metadata and TXT/Markdown chapters only; it does not copy assets or apply the publishing settings shown below.')}</p>
          <dl>
            {[[t('作者', 'Author'), info.author], [t('语种', 'Language'), info.language], [t('出版社', 'Publisher'), info.publisher], [t('版权', 'Rights'), info.rights], [t('丛书', 'Series'), info.series_name], [t('模板', 'Template'), info.template], [t('字号', 'Font size'), `${info.base_font_size} pt`], [t('方向', 'Direction'), info.vertical ? t('竖排', 'Vertical') : t('横排', 'Horizontal')], [t('章节源文件数', 'Chapter source files'), info.chapter_files]].map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value ?? '—'}</dd></div>)}
          </dl>
          <button type="button" className="btn-secondary" disabled={pending || busy} onClick={() => void preflightSavedBook()}>
            {t('预检已保存书籍', 'Check saved book')}
          </button>
          {savedCheck && savedCheck.member_id === entry?.id && <section aria-label={t('已保存书籍预检', 'Saved book preflight')}>
            <p role="status">{savedCheck.ready_for_export_review
              ? t('已通过静态预检，可以核对导出设置。', 'Static checks passed. You can review export settings.')
              : t('静态预检发现阻断项。', 'Static checks found blockers.')}</p>
            <p>{t('只检查选中书籍的磁盘文件，不读取当前未保存稿，也不构建或发布。', 'Only the selected book on disk was checked. The active unsaved draft was not read, and nothing was built or published.')}</p>
            <p>{t('模板', 'Template')}: {savedCheck.template ?? t('内置默认', 'Built-in default')} ({
              ({ builtin: t('内置默认', 'Built-in default'), workspace: t('书架默认', 'Workspace default'),
                series: t('丛书默认', 'Series default'), book: t('本书覆盖', 'Book override') })[savedCheck.template_origin]
            }) · {savedCheck.formats.map(format => format.format.toUpperCase()).join(' / ') || '—'}</p>
            {savedCheck.channel && <div>
              <p>{t('离线渠道规则', 'Offline channel rules')}: {savedCheck.channel.id}</p>
              <ul>{savedCheck.formats.filter(format => format.channel_compatible === false).map(format =>
                <li key={format.format}>{t('渠道配置不支持此格式', 'This format is not supported by the configured channel')}: {format.format.toUpperCase()}</li>)}
                {savedCheck.channel.issues.map((issue, i) => <li key={`${issue.field}-${i}`}>{issue.field} · {issue.severity}</li>)}</ul>
            </div>}
            {savedCheck.actions.items.length > 0 && <ul>
              {savedCheck.actions.items.map((item, i) => <li key={`${item.code}-${i}`}>
                {item.location && <>{t('第', 'Chapter ')}{item.location.chapter_ordinal}{t('章', '')}{item.location.block_ordinal && <> · {t('段落', 'block')} {item.location.block_ordinal}</>} · </>}
                {savedCheckHint(item.repair_hint, t)} · {item.severity}
              </li>)}
            </ul>}
            {savedCheck.actions.truncated && <p>{t('仅显示最优先的检查项', 'Showing the highest-priority findings first')}: {savedCheck.actions.items.length} / {savedCheck.actions.total}</p>}
          </section>}
          {savedCheck?.ready_for_export_review && savedCheck.proof_confirmation_id !== null && !showProof && <button type="button"
            className="btn-secondary" disabled={pending || busy} onClick={() => setShowProof(true)}>
            {t('生成 EPUB 校样…', 'Build an EPUB proof…')}
          </button>}
          {showProof && <section aria-label={t('确认生成 EPUB 校样', 'Confirm EPUB proof')}>
            <p>{t('只使用选中书籍刚检查过的磁盘版本，校样写入本项目的独立新目录；不修改或出版。', 'Use only the just-reviewed saved copy of this book. The proof goes into a fresh isolated folder for this project; nothing is edited or published.')}</p>
            <button type="button" className="btn-secondary" onClick={() => {
              if (activeProof.current !== null) cancelProof(activeProof.current);
              activeProof.current = null;
              if (savedCheck) setSavedCheck({ ...savedCheck, proof_confirmation_id: null });
              setShowProof(false);
            }}>{t('取消校样', 'Cancel proof')}</button>{' '}
            <button type="button" className="btn-vermilion" disabled={pending || busy} onClick={() => void buildSavedProof()}>{t('确认生成校样', 'Confirm proof build')}</button>
          </section>}
          {proofReceipt && <>
            <p role="status">{t('已生成未发布的 EPUB 校样：', 'Unpublished EPUB proof saved to: ')} <code>{proofReceipt.epub}</code></p>
            <button className="btn-secondary" type="button" disabled={busy || pending} onClick={() => void verifySavedProof()}>
              {t('核对这份 EPUB 校样', 'Verify this EPUB proof')}
            </button>
            {proofReceipt.previous_verification_id !== null && <button className="btn-secondary" type="button" disabled={busy || pending} onClick={() => void compareProofs()}>
              {t('对比最近两份校样', 'Compare last two proofs')}
            </button>}
          </>}
          {proofVerified && <p role="status">{t('校样文件和回执完整。', 'The proof and its receipt are intact.')} ({proofVerified.artifact_bytes} B) {
            proofVerified.saved_source === 'matches' ? t(' 当前已保存的源文件与生成校样时一致。', ' The saved source matches what produced this proof.')
              : proofVerified.saved_source === 'changed' ? t(' 已保存的源文件已变化；这是旧版校样。', ' The saved source has changed; this is an older proof.')
                : t(' 当前源文件无法核对，不能判断校样是否为最新版。', ' Current source could not be checked; this may not be the latest proof.')
          }</p>}

          {comparison && <section aria-label={t('最近两份校样对比', 'Last two proof comparison')}>
            <p role="status">{t('两份校样均已核对，只显示变化摘要，不修改原稿。', 'Both proofs were verified. This is a change summary; the manuscript is unchanged.')}</p>
            <dl>
              <div><dt>{t('章节', 'Chapters')}</dt><dd>{comparison.earlier.chapters} → {comparison.later.chapters}</dd></div>
              <div><dt>{t('内容块', 'Content blocks')}</dt><dd>{comparison.earlier.blocks} → {comparison.later.blocks}</dd></div>
              <div><dt>{t('EPUB 大小（字节）', 'EPUB size (bytes)')}</dt><dd>{comparison.earlier.epub_bytes} → {comparison.later.epub_bytes}</dd></div>
              <div><dt>{t('保存的输入 / 校样文件', 'Saved inputs / EPUB bytes')}</dt><dd>
                {comparison.saved_inputs_changed ? t('输入有变化', 'Inputs changed') : t('输入相同', 'Inputs identical')} · {' '}
                {comparison.epub_bytes_changed ? t('校样有变化', 'Different EPUB bytes') : t('校样字节相同', 'Identical EPUB bytes')}
              </dd></div>
              <div><dt>{t('变化的书籍字段', 'Changed book fields')}</dt><dd>{comparison.changed_source_fields.map(field => ({
                title: t('书名', 'Title'), author: t('作者', 'Author'), language: t('语种', 'Language'),
                publisher: t('出版社', 'Publisher'), template: t('模板', 'Template'),
              })[field]).join(' · ') || t('无', 'None')}</dd></div>
            </dl>
          </section>}
          {dirty && <p><label><input type="checkbox" checked={confirmed} disabled={pending || busy} onChange={event => setConsent(event.target.checked && entry ? { draft: ast, path: catalog.path, id: entry.id } : null)} /> {t('确认替换当前未保存的草稿', 'Replace current unsaved draft')}</label></p>}
          <button type="button" className="btn-secondary" onClick={() => void open()} disabled={pending || busy || (dirty && !confirmed) || !info.chapter_files}>{t('打开为 Studio 草稿', 'Open as Studio draft')}</button>
        </section>}
        <WorkspaceStarter path={catalog.path} busy={pending || busy} language={lang} activeDraft={ast} dirtyDraft={dirty} loadDraft={loadAst} />
      </>}
      {pending && <p role="status">{t('正在读取…', 'Reading…')}</p>}
      {receipt && <p role="status">{receipt}</p>}
      {error && <p role="alert">{error}</p>}
    </>}
  </details>;
}



function savedCheckHint(code: string, t: (zh: string, en: string) => string): string {
  const labels: Record<string, [string, string]> = {
    check_chapter_sources: ['检查章节来源', 'Check chapter sources'],
    fill_book_title: ['补充书名', 'Add a book title'],
    review_empty_chapter: ['检查空白章节', 'Inspect the empty chapter'],
    review_heading_hierarchy: ['检查标题层级', 'Inspect the heading hierarchy'],
    reimport_source_encoding: ['检查并重新导入原始文件的编码', 'Check encoding and reimport the original file'],
    preview_low_risk_punctuation: ['预览标点修复建议', 'Preview punctuation suggestions'],
    review_paragraph_breaks: ['检查段落断行', 'Inspect paragraph breaks'],
    verify_commercial_asset_licenses: ['核对素材商用授权', 'Verify commercial asset licenses'],
    review_proofreading: ['查看精校建议', 'Review proofreading suggestions'],
  };
  const label = labels[code];
  return label ? t(...label) : t('查看原始预检项', 'Review the preflight finding');
}
