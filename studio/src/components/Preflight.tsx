import { useLayoutEffect, useRef, useState } from 'react';
import { api } from '../ipc';
import { preflightFix, studioEpubOptions } from '../core/preflight';
import { needsHeadingLevelCorrection, type PreflightHeadingTarget } from '../core/studioPreflightHeadingFix';
import { useStudio } from '../state/store';
import type { DraftSearchTarget } from '../core/studioDraftSearch';
import type { BlockDto, BookAst, BuildOptions, PreflightReport } from '../types';

const SEV_LABEL: Record<string, string> = { error: '阻断', warn: '警告', info: '提示', ok: '通过' };

export interface SavedPreflightReport {
  report: PreflightReport;
  ast: BookAst;
  options: BuildOptions;
  current: () => boolean;
}

function locateReplacementChapters(ast: BookAst) {
  if (!Array.isArray(ast.chapters) || ast.chapters.length > 10_000) return [];
  const counts = new Map<string, number>();
  for (const chapter of ast.chapters) counts.set(chapter.id, (counts.get(chapter.id) ?? 0) + 1);
  const hits: BookAst['chapters'] = [];
  let blocks = 0, units = 0;
  for (const chapter of ast.chapters) {
    if (!chapter.id.trim() || counts.get(chapter.id) !== 1) continue;
    for (const block of chapter.blocks) {
      if (++blocks > 10_000 || (units += block.text.length) > 1_000_000) return [];
      if (block.text.includes('\uFFFD')) { hits.push(chapter); break; }
    }
    if (hits.length === 20) break;
  }
  return hits;
}

const BLOCK_LOCATORS = [
  {
    id: 'typography.long_paragraph',
    label: '定位长段落',
    note: '定位当前稿中超过 800 字符的段落，最多显示 20 处。',
    matches: (block: BlockDto) => {
      if (block.kind !== 'paragraph' || block.text.length <= 800) return false;
      let scalars = 0;
      for (const _scalar of block.text) { if (++scalars === 801) return true; }
      return false;
    },
  }, {
    id: 'typography.heading_level',
    label: '定位标题层级',
    note: '定位当前稿中缺失层级或层级不在 1–6 的标题，最多显示 20 处。预览可能已回退到默认层级。',
    matches: needsHeadingLevelCorrection,
  },
] as const;

function locateBlocks(ast: BookAst, matches: (block: BlockDto) => boolean) {
  if (!Array.isArray(ast.chapters) || ast.chapters.length > 10_000) return [];
  const counts = new Map<string, number>();
  for (const chapter of ast.chapters) counts.set(chapter.id, (counts.get(chapter.id) ?? 0) + 1);
  const hits: { chapter: BookAst['chapters'][number]; index: number }[] = [];
  let blocks = 0, units = 0;
  for (const chapter of ast.chapters) {
    if (!chapter.id.trim() || counts.get(chapter.id) !== 1) continue;
    for (const [index, block] of chapter.blocks.entries()) {
      if (++blocks > 10_000 || (units += block.text.length) > 1_000_000) return [];
      if (matches(block)) hits.push({ chapter, index });
      if (hits.length === 20) return hits;
    }
  }
  return hits;
}

export function PreflightPanel({ buildGateReport = null, onLocateChapter, onLocateBlock }: {
  buildGateReport?: SavedPreflightReport | null;
  onLocateBlock?: (target: DraftSearchTarget) => void;
  onLocateChapter?: (source: BookAst, id: string) => void;
}) {
  const { ast, options, busy, setBusy, setError, captureStudioBuild, commitPreflightHeadingLevel, undoChapterStructure } = useStudio();
  const [saved, setSaved] = useState<SavedPreflightReport | null>(buildGateReport);
  const [discarded, setDiscarded] = useState(false);
  const [headingFix,setHeadingFix]=useState<{ from:SavedPreflightReport; target:PreflightHeadingTarget; choice:string }|null>(null);
  const [correction,setCorrection]=useState<{ from:BookAst; options:BuildOptions; message:string; undo:boolean }|null>(null);
  const latest = useRef({ ast, options });
  const mounted = useRef(true);
  const request = useRef(0);

  useLayoutEffect(() => {
    latest.current = { ast, options };
  }, [ast, options]);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useLayoutEffect(() => {
    setSaved(buildGateReport);
    setDiscarded(false);
  }, [buildGateReport]);

  async function run() {
    if (!ast || busy || request.current !== 0) return;
    const checkedAst = ast;
    const checkedOptions = options;
    const revisionCurrent = captureStudioBuild();
    const requestId = ++request.current;
    setSaved(null);
    setDiscarded(false);
    setBusy(true);
    setError(null);
    const acceptCurrent = () => {
      if (!mounted.current || request.current !== requestId) return false;
      const current = latest.current;
      if (!revisionCurrent() || current.ast !== checkedAst || current.options !== checkedOptions) {
        setDiscarded(true);
        return false;
      }
      return true;
    };
    try {
      const report = await api.preflight(checkedAst, studioEpubOptions(checkedOptions));
      if (!acceptCurrent()) return;
      setSaved({ report, ast: checkedAst, options: checkedOptions, current: revisionCurrent });
    } catch (e) {
      if (!acceptCurrent()) return;
      const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
      setError(`体检失败：${reason.trim() || '请检查当前书稿和导出选项后重试。'}`, revisionCurrent);
    } finally {
      if (request.current === requestId) {
        request.current = 0;
        setBusy(false);
      }
    }
  }

  const report = saved && saved.ast === ast && saved.options === options && saved.current() ? saved.report : null;
  const activeFix=report&&headingFix?.from===saved?headingFix:null;
  const correctionCurrent=correction?.from===ast&&correction.options===options?correction:null;
  function commitHeadingFix(){
    if(!ast||busy||!activeFix||!activeFix.choice||!activeFix.from.current())return;
    const next=commitPreflightHeadingLevel(ast,activeFix.target,Number(activeFix.choice));
    if(!next)return;
    setHeadingFix(null);
    setCorrection({from:next,options,message:'只调整了所选标题的层级，原稿文件未改。请重新检查。',undo:true});
  }
  const locations = onLocateChapter && ast && report?.checks.some(check => check.id === 'encoding.replacement' && check.severity === 'error')
    ? locateReplacementChapters(ast) : [];
  const blockLocations = new Map(onLocateBlock && ast && report
    ? BLOCK_LOCATORS.filter(locator => report.checks.some(check => check.id === locator.id && check.severity === 'warn'))
      .map(locator => [locator.id, { ...locator, hits: locateBlocks(ast, locator.matches) }] as const)
    : []);
  const ready = !!report && report.ready && report.summary.errors === 0;
  const stale = !report && (saved !== null || discarded);

  return (
    <div className="abf-preflight">
      <div className="abf-preflight-head">
        <button className="abf-btn primary" onClick={run} disabled={busy || !ast}>
          {busy ? '检查中…' : '运行出版前体检'}
        </button>
        <span
          role="status"
          aria-atomic="true"
          className={report ? `abf-badge ${ready ? 'success' : 'error'}` : stale ? 'abf-muted' : undefined}
        >
          {report ? (ready ? '体检通过' : '存在阻断项')
            : stale ? '当前书稿或导出选项已变更，请重新运行出版前体检。' : ''}
        </span>
      </div>

      {correctionCurrent&&<div aria-label="所选标题修正">
        <p role="status">{correctionCurrent.message}</p>
        {correctionCurrent.undo&&<button type="button" className="abf-btn tiny" disabled={busy} onClick={()=>{
          if(!ast||ast!==correctionCurrent.from)return;
          const prior=undoChapterStructure(ast);
          if(prior)setCorrection({from:prior,options,message:'已撤销标题层级修正，请重新检查。',undo:false});
        }}>撤销层级修正</button>}
      </div>}
      {report && (
        <>
          <p className="abf-hint">范围：整份当前书稿及 EPUB 导出选项，不是所选章节，也不是 EPUB 成品验证。</p>
          <div className="abf-preflight-summary">
            <span className="s-error">{report.summary.errors} 阻断</span>
            <span className="s-warn">{report.summary.warns} 警告</span>
            <span className="s-ok">{report.summary.ok} 通过</span>
          </div>
          <ul className="abf-checks">
            {report.checks.map((c) => {
              const fix = preflightFix(c);
              const locator = BLOCK_LOCATORS.find(item => item.id === c.id);
              const locationsForCheck = locator ? blockLocations.get(locator.id) : undefined;
              return (
                <li key={c.id} className={`abf-check sev-${c.severity}`}>
                  <span className="abf-check-sev">{SEV_LABEL[c.severity]}</span>
                  <div className="abf-check-main">
                    <div className="abf-check-label">{c.label}</div>
                    <div className="abf-check-detail">{c.detail}</div>
                    {c.id === 'encoding.replacement' && ast && locations.length > 0 && onLocateChapter && (
                      <div aria-label="定位编码问题" role="group">
                        <p>按当前稿件中的 U+FFFD 定位，最多显示 20 个标识唯一的章节。</p>
                        {locations.map(chapter => <button type="button" className="abf-btn tiny" key={chapter.id}
                          onClick={() => { if (saved?.current()) onLocateChapter(ast, chapter.id); }}>
                          {chapter.title || '无标题章节'}
                        </button>)}
                      </div>
                    )}
                    {ast && saved && !!locationsForCheck?.hits.length && onLocateBlock && (
                      <div aria-label={locationsForCheck.label} role="group">
                        <p>{locationsForCheck.note}</p>
                        {locationsForCheck.hits.map(({ chapter, index }) => (
                          <div key={JSON.stringify([chapter.id,index])}><button type="button" className="abf-btn tiny" data-preflight-locate-block
                            onClick={event => {
                              if (!saved.current()) return;
                              const button = event.currentTarget;
                              onLocateBlock({
                                source: ast, chapterId: chapter.id, blockIndex: index, current: saved.current,
                                returnToResult: () => {
                                  if (!saved.current() || !button.isConnected) return false;
                                  button.focus();
                                  return button.ownerDocument.activeElement === button;
                                },
                              });
                            }}>
                            {chapter.title || '无标题章节'} · 第 {index + 1} 块
                            {c.id === 'typography.heading_level' && (' · 层级：' + (chapter.blocks[index].level ?? '缺失'))}
                          </button>
                          {c.id==='typography.heading_level'&&<button type="button" className="abf-btn tiny" disabled={busy}
                            aria-label={`调整此标题层级：${chapter.title || chapter.id} · 第 ${index + 1} 段`} onClick={()=>{
                            if(saved.current())setHeadingFix({from:saved,target:{chapterId:chapter.id,blockIndex:index,original:chapter.blocks[index]},choice:''});
                          }}>调整此标题层级</button>}
                          </div>
                        ))}
                      </div>
                    )}
                    {c.id==='typography.heading_level'&&activeFix&&<section aria-label="调整所选标题层级">
                      <p>{activeFix.target.original.text.slice(0,160)}（当前：{activeFix.target.original.level??'缺失'}）</p>
                      <label>新层级 <select name="preflight-heading-new-level" disabled={busy} value={activeFix.choice} onChange={event=>{
                        setHeadingFix({...activeFix,choice:event.currentTarget.value});
                      }}><option value="">请选择新层级</option>{[1,2,3,4,5,6].map(level=><option key={level} value={level}>{level}</option>)}</select></label>
                      <button type="button" disabled={busy||!activeFix.choice} onClick={commitHeadingFix}>确认仅修正这个标题</button>
                      <button type="button" onClick={()=>setHeadingFix(null)}>取消修正</button>
                    </section>}
                    {fix && <div className="abf-check-fix">建议：{fix}</div>}
                  </div>
                </li>
              );
            })}
          </ul>
        </>
      )}
      {!report && !stale && (
        <p className="abf-hint">对当前书稿执行结构 / 编码 / 排印 / 许可四类检查。</p>
      )}
    </div>
  );
}
