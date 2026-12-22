import { useEffect, useId, useRef, useState } from 'react';
import type { BookAst } from '../../types';
import type { SnapshotInput } from '../../core/snapshotCompare';
import { ambiguousOccurrences, clipSemanticEvidence, filterSemanticDiff, translationEvidence, type SemanticDiffFilter, type SemanticDiffReport, type BlockAmbiguity, type ChapterChange, type BlockChange, semanticTextEvidence } from '../../core/semanticDiff';
import { useStudio } from '../../state/store';

import { replacementTextSection } from '../../core/replacementPreview';

interface Version { id: string; input: SnapshotInput }
interface Choice { id: string; sourceId: string; snapshot?: BookAst }

function compareVersion(versions: readonly Version[], choice: Choice | undefined, defaultId: string): Version | undefined {
  const possible = versions.filter(version => version.id === (choice?.id ?? defaultId));
  if (possible.length !== 1) return undefined;
  const version = possible[0];
  if (choice && (version.input.sourceId !== choice.sourceId || (choice.snapshot && version.input.ast !== choice.snapshot))) return undefined;
  return version;
}
interface Pair { before: SnapshotInput; after: SnapshotInput; beforeKey: string; afterKey: string }
type Runner = (before: BookAst, after: BookAst) => Promise<SemanticDiffReport>;
type Result = Pair & { report?: SemanticDiffReport; error?: string };

function RepeatedOccurrenceReview({ pair, chapter, item, t }: {
  pair: Pair; chapter: ChapterChange; item: BlockAmbiguity; t: (zh: string, en: string) => string;
}) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const side = (before: boolean) => {
    const label = before ? t('变更前', 'Before') : t('变更后', 'After');
    const result = before
      ? ambiguousOccurrences(pair.before.ast, chapter.id, chapter.before, item.excerpt, item.before_indices)
      : ambiguousOccurrences(pair.after.ast, chapter.id, chapter.after, item.excerpt, item.after_indices);
    return <section aria-label={label}>
      <h5>{label}</h5>
      <ul>{result.rows.map(({ index, context }) => <li key={index}>
        <strong>{t('内容块', 'Block')} {Number.isSafeInteger(index) && index >= 0 ? index + 1 : '—'}</strong>
        {!context ? <p>{t('位置无法核实', 'Location could not be verified')}</p>
          : <div style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
            {context.previous && <div>{t('前一块：', 'Previous: ')}{context.previous}</div>}
            <div><mark>{context.occurrence}</mark></div>
            {context.next && <div>{t('后一块：', 'Next: ')}{context.next}</div>}
          </div>}
      </li>)}</ul>
      {result.partial && <p>{t('只显示部分位置。', 'Showing a limited set of occurrences.')}</p>}
    </section>;
  };
  return <>
    <button type="button" className="btn-secondary" aria-expanded={open} aria-controls={open ? id : undefined}
      onClick={() => setOpen(value => !value)}>{open ? t('收起位置', 'Hide occurrences') : t('查看各次出现', 'Inspect occurrences')}</button>
    {open && <div role="group" id={id} aria-label={t('未匹配的原文位置', 'Unmatched occurrences')}>
      <p>{t('两个版本分别展示，不表示一一对应。', 'Occurrences are listed independently. No before/after matches are asserted.')}</p>
      {side(true)}{side(false)}
    </div>}
  </>;
}

function FullTextSide({ title, text, t }: { title: string; text: string | null; t: (zh: string, en: string) => string }) {
  const [page, setPage] = useState(0);
  if (text === null) return <section aria-label={title}><strong>{title}</strong><p>{t('此版本没有这一段。', 'This version has no block here.')}</p></section>;
  const part = replacementTextSection(text, page);
  return <section aria-label={title} style={{ flex: '1 1 16rem', minWidth: 0 }}>
    <strong>{title}</strong>
    <pre data-semantic-text-page style={{ maxHeight: 186, overflow: 'auto', whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
      {part.text || t('（空文本）', '(empty text)')}
    </pre>
    {part.total > 1 && <div>
      <button type="button" className="btn-secondary" disabled={page === 0} onClick={() => setPage(page - 1)}>{t('上一片段', 'Previous section')}</button>{' '}
      <span role="status">{page + 1}/{part.total}</span>{' '}
      <button type="button" className="btn-secondary" disabled={page + 1 >= part.total} onClick={() => setPage(page + 1)}>{t('下一片段', 'Next section')}</button>
    </div>}
  </section>;
}

export function SemanticVersionCompare({ versions, run }: { versions: Version[]; run: Runner }) {
  const { lang } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [beforeChoice, setBeforeChoice] = useState<Choice>();
  const [afterChoice, setAfterChoice] = useState<Choice>();
  const [result, setResult] = useState<Result | null>(null);
  const [pending, setPending] = useState<Pair | null>(null);
  const [visible, setVisible] = useState(20);
  const [filter, setFilter] = useState<SemanticDiffFilter>('all');
  const [opened, setOpened] = useState<{ result: Result; chapter: string; block: BlockChange } | null>(null);
  const generation = useRef(0);
  const first = compareVersion(versions, beforeChoice, 'imported');
  const second = compareVersion(versions, afterChoice, 'current');
  const before = first?.input;
  const after = second?.input;
  const same = before && after && before.sourceId.trim() && before.sourceId === after.sourceId;
  const canRun = Boolean(same && first?.id !== second?.id);
  const invalidChoice = Boolean((beforeChoice && !first) || (afterChoice && !second));
  useEffect(() => {
    if (beforeChoice?.id && !first) setBeforeChoice({ id: '', sourceId: beforeChoice.sourceId });
    if (afterChoice?.id && !second) setAfterChoice({ id: '', sourceId: afterChoice.sourceId });
  }, [beforeChoice, afterChoice, first, second]);
  useEffect(() => {
    setPending(null);
    setResult(null);
    setOpened(null);
    // Retire work for a changed/removed pair even if the same labels are reused.
    return () => { generation.current++; };
  }, [first?.id, second?.id, before?.ast, after?.ast, before?.sourceId, after?.sourceId]);
  function choose(id: string, side: 'before' | 'after') {
    const version = compareVersion(versions, undefined, id);
    if (!version) return;
    generation.current++;
    setPending(null);
    setResult(null);
    setOpened(null);
    const choice = {
      id, sourceId: version.input.sourceId,
      snapshot: id === 'current' ? undefined : version.input.ast,
    };
    if (side === 'before') setBeforeChoice(choice);
    else setAfterChoice(choice);
  }
  const matches = (pair: Pair | null) => pair && pair.before.ast === before?.ast && pair.after.ast === after?.ast &&
    pair.before.sourceId === before?.sourceId && pair.after.sourceId === after?.sourceId &&
    pair.beforeKey === first?.id && pair.afterKey === second?.id;
  const active = matches(result) ? result : null;
  const busy = Boolean(matches(pending));
  const report = active?.report ? filterSemanticDiff(active.report, filter) : null;
  const blockCount = report?.chapters.reduce((count, chapter) => count + chapter.blocks.length, 0) ?? 0;
  const unmatchedBlockGroups = report?.chapters.reduce((count, chapter) => count + chapter.ambiguous_blocks.length, 0) ?? 0;
  const kinds = { added: t('新增', 'Added'), removed: t('删除', 'Removed'), modified: t('修改', 'Modified') };
  const indices = (list: number[]) => list.map(value => value + 1).join(', ') || '—';
  const ordinal = (index: number | undefined) => index == null ? '—' : index + 1;

  async function compare() {
    if (!before || !after || !canRun || busy) return;
    const id = ++generation.current;
    const pair = { before, after, beforeKey: first.id, afterKey: second.id };
    setPending(pair);
    setResult(null);
    setOpened(null);
    setVisible(20);
    setFilter('all');
    try {
      const report = await run(before.ast, after.ast);
      if (id === generation.current) setResult({ ...pair, report });
    } catch (error) {
      if (id === generation.current) setResult({ ...pair, error: error instanceof Error ? error.message : String(error) });
    } finally {
      if (id === generation.current) setPending(null);
    }
  }

  return <section className="glass-card" style={{ marginTop: 16, padding: 12 }} aria-label={t('语义版本对比', 'Semantic version comparison')}>
    <h3 style={{ marginTop: 0 }}>{t('语义版本对比', 'Semantic version comparison')}</h3>
    <p>{t('对比同一书稿中选定的两个版本。段落序号按各版本计算，不是源文件字节位置。', 'Compare two selected drafts of the same manuscript. Block numbers refer to each draft, not file offsets.')}</p>
    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'end' }}>
      <label>{t('之前', 'Before')} <select value={first?.id ?? ''} onChange={event => choose(event.target.value, 'before')}>
        <option value="" disabled>{t('请选择版本', 'Choose a version')}</option>
        {versions.map(version => <option key={version.id} value={version.id}>{version.input.label}</option>)}
      </select></label>
      <label>{t('之后', 'After')} <select value={second?.id ?? ''} onChange={event => choose(event.target.value, 'after')}>
        <option value="" disabled>{t('请选择版本', 'Choose a version')}</option>
        {versions.map(version => <option key={version.id} value={version.id}>{version.input.label}</option>)}
      </select></label>
      <button className="btn-secondary" disabled={!canRun || busy} onClick={() => void compare()}>{t('分析改动', 'Analyze changes')}</button>
    </div>
    {invalidChoice && <p role="status">{t('先前选定的版本已不可用，请重新选择。', 'The selected version is no longer available. Choose a version again.')}</p>}
    {busy && <p role="status">{t('正在比较…', 'Comparing…')}</p>}
    {active?.error && <p role="alert">{active.error}</p>}
    {report && <>
      <label htmlFor="semantic-diff-filter">{t('变更类型', 'Change type')}{' '}</label>
      <select id="semantic-diff-filter" value={filter} onChange={event => {
        setFilter(event.target.value as SemanticDiffFilter);
        setVisible(20);
        setOpened(null);
      }}>
        <option value="all">{t('全部变更', 'All changes')}</option>
        <option value="text">{t('文字变更', 'Text edits')}</option>
        <option value="structure">{t('结构、顺序与元数据', 'Structure, order and metadata')}</option>
        <option value="unmatched">{t('待核对匹配', 'Needs matching')}</option>
      </select>
      <p role="status">{t(
        `当前视图：元数据 ${report.metadata.length} 项、章节 ${report.chapters.length} 组、文本块 ${blockCount} 处；待核对章节 ${report.ambiguous_chapters.length} 组、文本块 ${unmatchedBlockGroups} 组。`,
        `This view: ${report.metadata.length} metadata changes, ${report.chapters.length} chapter groups, ${blockCount} block changes; ${report.ambiguous_chapters.length} unmatched chapter groups and ${unmatchedBlockGroups} unmatched block groups.`,
      )}</p>
      {report.metadata.length === 0 && report.chapters.length === 0 && report.ambiguous_chapters.length === 0 &&
        <p>{t('此类型没有变更。', 'No changes in this category.')}</p>}
      {report.metadata.length > 0 && <details open>
        <summary>{t('元数据', 'Metadata')}</summary>
        <ul>{report.metadata.map(item => <li key={item.field}><strong>{item.field}</strong> · <del>{item.before ?? '—'}</del> → <ins>{item.after ?? '—'}</ins></li>)}</ul>
      </details>}
      {report.ambiguous_chapters.length > 0 && <details open>
        <summary>{t('未自动匹配的章节', 'Unmatched chapter identities')}</summary>
        <ul>{report.ambiguous_chapters.slice(0, visible).map(item => <li key={item.chapter_id}>{item.chapter_id}: {item.reason} · {indices(item.before_indices)} → {indices(item.after_indices)}</li>)}</ul>
      </details>}
      {report.chapters.slice(0, visible).map(chapter => <details key={chapter.id} style={{ marginTop: 8 }}>
        <summary>{filter === 'unmatched' ? t('待核对', 'Needs matching') : kinds[chapter.kind]} · {chapter.after?.title ?? chapter.before?.title ?? chapter.id}{(filter === 'all' || filter === 'structure') && chapter.renamed ? t(' · 重命名', ' · Renamed') : ''}{(filter === 'all' || filter === 'structure') && chapter.reordered ? t(' · 移动', ' · Moved') : ''}</summary>
        <p>{t('章节 ', 'Chapter ')}{ordinal(chapter.before?.index)} {chapter.before?.title} → {ordinal(chapter.after?.index)} {chapter.after?.title}</p>
        {chapter.blocks.slice(0, visible).map((block, index) => {
          const textChanged = block.kind !== 'modified' || block.changed_fields.includes('text');
          const moveOnly = block.reordered && block.changed_fields.length === 0;
          const hasTranslation = block.changed_fields.includes('translation');
          const translated = active && hasTranslation ? translationEvidence(active.before.ast, active.after.ast, chapter, block) : null;
          const showWhole = !!active && opened?.result === active && opened.chapter === chapter.id && opened.block === block;
          const wholeText = active && showWhole
            && !active.report?.ambiguous_chapters.some(item => item.chapter_id === chapter.id)
            ? semanticTextEvidence(active.before.ast, active.after.ast, chapter, block) : null;
          const absent = t('未填写译文', 'No translation');
          return <div key={index} style={{ paddingBlock: 6, overflowWrap: 'anywhere' }}>
            <strong>{moveOnly ? t('移动', 'Moved') : kinds[block.kind]} {' / '}
              {t('块 ', 'Block ')}{ordinal(block.before?.index)} {' → '}{ordinal(block.after?.index)}
              {block.reordered && !moveOnly ? t(' / 移动', ' / Moved') : ''}</strong>
            {textChanged ? <>
              {block.before && <div><del>{block.before.excerpt}</del></div>}
              {block.after && <div><ins>{block.after.excerpt}</ins></div>}
            </> : <div>{block.after?.excerpt ?? block.before?.excerpt}</div>}
            {textChanged && active && <button type="button" className="btn-secondary" aria-expanded={showWhole}
              onClick={() => setOpened(showWhole ? null : { result: active, chapter: chapter.id, block })}>
              {showWhole ? t('收起完整段落', 'Hide full block') : t('查看完整段落', 'Inspect full block')}
            </button>}
            {showWhole && (wholeText
              ? <div aria-label={t('已核对的完整段落', 'Verified full block')} role="group" style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                <FullTextSide title={t('修改前', 'Before edit')} text={wholeText.before} t={t} />
                <FullTextSide title={t('修改后', 'After edit')} text={wholeText.after} t={t} />
              </div>
              : <p role="status">{t('无法唯一核对原文位置，未显示完整段落。', 'The source anchors could not be verified. Full text is withheld.')}</p>)}
            {hasTranslation && (translated ? <div role="group" aria-label={t('译文变更', 'Translation changes')} style={{ whiteSpace: 'pre-wrap' }}>
              <strong>{t('译文', 'Translation')}</strong>
              <div>{translated.before ? <del>{clipSemanticEvidence(translated.before)}</del> : <span>{absent}</span>}</div>
              <div>{translated.after ? <ins>{clipSemanticEvidence(translated.after)}</ins> : <span>{absent}</span>}</div>
            </div> : <p>{t('无法确认译文位置，未显示译文对比。', 'Translation anchors could not be verified. Translation values are not shown.')}</p>)}
            {block.changed_fields.length > 0 && <small>{block.changed_fields.join(', ')}</small>}
          </div>;
        })}
        {chapter.ambiguous_blocks.length > 0 && <aside>
          <h4>{t('待核对的重复段落', 'Repeated blocks requiring review')}</h4>
          <ul>{chapter.ambiguous_blocks.slice(0, visible).map((block, index) => <li key={index}>{block.excerpt} · {block.reason} · {indices(block.before_indices)} → {indices(block.after_indices)}{' '}
            {active && <RepeatedOccurrenceReview pair={active} chapter={chapter} item={block} t={t} />}
          </li>)}</ul>
        </aside>}
      </details>)}
      {Math.max(report.chapters.length, report.ambiguous_chapters.length, ...report.chapters.map(c => Math.max(c.blocks.length, c.ambiguous_blocks.length))) > visible &&
        <button className="btn-secondary" onClick={() => setVisible(current => current + 20)}>{t('显示更多改动', 'Show more changes')}</button>}
    </>}
  </section>;
}
