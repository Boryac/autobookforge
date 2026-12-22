// 模块 2：排版工作室。上下文 = IR 结构树 + 设计令牌；画布 = 设备形变书页（真实 AST 内容，按容量分页）。
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useStudio, type LayoutTokens, type Vars } from '../../state/store';
import { ArrowDown, ArrowUp, BookStack, FileText, Folder, Merge, Pencil, Scissors } from '../icons';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { stagger } from '../stagger';
import { api } from '../../ipc';
import { PrintPreview } from './PrintPreview';
import { ReaderCompare } from './ReaderCompare';
import { SnapshotCompare } from './SnapshotCompare';
import { useHtmlPreview } from '../../core/useHtmlPreview';
import { SemanticVersionCompare } from './SemanticVersionCompare';
import { EntitySourcePanel } from './EntityIndexView';
import { ChapterTextReview } from './ChapterTextReview';
import { ChapterSsmlPreview } from './ChapterSsmlPreview';
import { ChapterNotesPreview } from './ChapterNotesPreview';
import { CanonicalNoteInspection } from './CanonicalNoteInspection';
import { resolveMention } from '../../core/entities';
import type { SnapshotInput } from '../../core/snapshotCompare';
import { moveSelection, outlineMovePreview, outlineSingleMovePreview, type MoveDirection, type OutlineMovePreview } from '../../core/outline';
import { VolumeOutline } from './VolumeOutline';
import { BatchOutlineRename } from './BatchOutlineRename';
import { BatchVolumeAssign } from './BatchVolumeAssign';
import { ChapterSplitForm } from './ChapterSplitForm';
import { splitChapterPreview } from '../../core/splitChapterPreview';
import { mergeChapterNotes } from '../../core/mergeChapterNotes';
import { assignVolumeSelection, mergeVolumeScope, volumesAfterEdit } from '../../core/volumes';
import type { BlockDto, BookAst, ChapterDto, StructureOp } from '../../types';
import type { I18nKey } from '../../i18n';

const FONT_MAP: Record<LayoutTokens['fontFamily'], string> = {
  serif: 'var(--font-serif)',
  kaiti: 'var(--font-kaiti)',
  sans: 'var(--font-sans)',
  mono: 'var(--font-mono)',
};

const DEVICES: Array<{ key: LayoutTokens['device']; name: I18nKey; sub: I18nKey }> = [
  { key: 'kindle', name: 'lay_dev_kindle', sub: 'lay_dev_kindle_sub' },
  { key: 'ipad', name: 'lay_dev_ipad', sub: 'lay_dev_ipad_sub' },
  { key: 'iphone', name: 'lay_dev_iphone', sub: 'lay_dev_iphone_sub' },
  { key: 'print', name: 'lay_dev_print', sub: 'lay_dev_print_sub' },
  { key: 'html', name: 'lay_dev_html', sub: 'lay_dev_html_sub' },
];

const SIZES: Array<[number, I18nKey]> = [[13.5, 'lay_opt_compact'], [15, 'lay_opt_classic'], [17, 'lay_opt_large']];
const FONTS: Array<[LayoutTokens['fontFamily'], string]> = [
  ['serif', 'Songti Serif 宋体'], ['kaiti', 'Kaiti 楷体'], ['sans', 'Heiti Sans 黑体'], ['mono', 'Geist Mono'],
];
const INDENTS: Array<[number, I18nKey]> = [[2, 'lay_opt_indent_std'], [0, 'lay_opt_indent_modern']];
const MAX_TREE_CHAPTERS = 12;
const snapshotSessions = new WeakMap<BookAst, { id: string; baseline?: SnapshotInput }>();
let nextSnapshotSession = 1;
// 书页可用高度（510px 版心 − 上下内边距 − 书眉）与各设备的版心宽度。
const PAGE_INNER_HEIGHT = 402;
const PAGE_INNER_WIDTH: Record<LayoutTokens['device'], number> = { kindle: 370, ipad: 358, iphone: 248, print: 358, html: 358 };

/** 单页容量估算：按版心宽度、字号与行高推算可容纳的 CJK 字符数（留 14% 给两端对齐损耗）。 */
function pageCapacity(device: LayoutTokens['device'], fontSize: number, lineHeight: number): number {
  const perLine = Math.max(6, Math.floor(PAGE_INNER_WIDTH[device] / fontSize));
  const lines = Math.max(4, Math.floor(PAGE_INNER_HEIGHT / (fontSize * lineHeight)));
  return Math.floor(perLine * lines * 0.86);
}

const SEPARATOR_RE = /^[＊*※·・•━—－=＝~～]{1,4}(?:[\s　]*[＊*※·・•━—－=＝~～]{1,4})*$/;
const NOTE_RE = /^注[：:]/;

/** 展示语义：真实摄取区分标题 / 段落 / 诗行组 / 语义块；分隔符与「注：」在排版时识别。 */
type DisplayKind =
  | 'heading'
  | 'separator'
  | 'note'
  | 'verse'
  | 'dialogue'
  | 'stage_direction'
  | 'exercise'
  | 'knowledge'
  | 'sidebar'
  | 'paragraph';

function displayKind(b: BlockDto): DisplayKind {
  if (b.kind === 'heading') return 'heading';
  if (b.kind === 'separator') return 'separator';
  if (b.kind === 'verse') return 'verse';
  if (
    b.kind === 'dialogue' ||
    b.kind === 'stage_direction' ||
    b.kind === 'exercise' ||
    b.kind === 'knowledge' ||
    b.kind === 'sidebar'
  ) {
    return b.kind;
  }
  const text = b.text.trim();
  if (SEPARATOR_RE.test(text)) return 'separator';
  if (b.kind === 'quote' || NOTE_RE.test(text)) return 'note';
  return 'paragraph';
}

/** 按容量把章内块切成书页；单个超长块独占一页，不做拆分。 */
function paginate(blocks: BlockDto[], capacity: number): BlockDto[][] {
  const pages: BlockDto[][] = [];
  let current: BlockDto[] = [];
  let used = 0;
  for (const b of blocks) {
    // 花饰、脚注药丸与语义框的留白折算为等效字符数；诗行按行数放宽。
    const kind = displayKind(b);
    const extra =
      kind === 'separator' ? 40
        : kind === 'heading' ? 36
        : kind === 'note' ? 24
          : kind === 'verse' ? b.text.split('\n').length * 8
            : kind === 'exercise' || kind === 'knowledge' ? 30
              : kind === 'sidebar' ? 16
                : kind === 'stage_direction' ? 12
                  : 10;
    const cost = Array.from(b.text).length + extra;
    if (current.length > 0 && used + cost > capacity) {
      pages.push(current);
      current = [];
      used = 0;
    }
    current.push(b);
    used += cost;
  }
  if (current.length > 0) pages.push(current);
  return pages;
}

/** 章首首段下沉首字，其余段落首行缩进；诗行组按行居中排布；语义块按专用版式渲染。 */
interface InlineMention {
  block: BlockDto;
  start: number;
  end: number;
  link: ReactNode;
}

function renderBlocks(blocks: BlockDto[], dropCap: boolean, indent: number, mention?: InlineMention) {
  let capUsed = false;
  return blocks.map((b, i) => {
    const kind = displayKind(b);
    const active = mention?.block === b ? mention : null;
    const text = active ? <>
      {b.text.slice(0, active.start)}{active.link}{b.text.slice(active.end)}
    </> : b.text;
    if (kind === 'separator') return <div className="fleuron" key={i}>— ❖ —</div>;
    if (kind === 'heading') {
      const level = b.level;
      const valid = typeof level === 'number' && Number.isInteger(level) && level >= 1 && level <= 6;
      const Tag = valid ? (`h${level}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6') : 'div';
      return <Tag key={i} dir="auto" data-authored-preview-heading
        style={{ fontFamily: 'inherit', fontWeight: 700, fontSize: valid && level <= 2 ? '1.17em' : '1.04em',
          lineHeight: 1.35, marginBlock: '.55em .25em', overflowWrap: 'anywhere', whiteSpace: 'pre-wrap' }}>{text}</Tag>;
    }
    if (kind === 'verse') {
      let verseOffset = 0;
      return (
        <p className="book-verse" key={i}>
          {b.text.split('\n').map((line, li) => {
            const lineStart = verseOffset;
            verseOffset += line.length + 1;
            const start = active ? active.start - lineStart : -1;
            const end = active ? active.end - lineStart : -1;
            return <span key={li} className="book-verse-line">
              {active && start >= 0 && end <= line.length ? <>{line.slice(0, start)}{active.link}{line.slice(end)}</> : line}
            </span>;
          })}
        </p>
      );
    }
    if (kind === 'dialogue') return <p className="book-dialogue" key={i}>{text}</p>;
    if (kind === 'stage_direction') return <p className="book-stage-direction" key={i}>{text}</p>;
    if (kind === 'exercise') return <div className="book-box book-exercise" key={i}>{text}</div>;
    if (kind === 'knowledge') return <div className="book-box book-knowledge" key={i}>{text}</div>;
    if (kind === 'sidebar') return <aside className="book-sidebar" key={i}>{text}</aside>;
    if (kind === 'note') return <div key={i}><span className="footnote-pill">{text}</span></div>;
    if (dropCap && !capUsed) {
      if (active) {
        capUsed = true;
        return <p className="book-p" style={{ textIndent: 0 }} key={i}>{text}</p>;
      }
      capUsed = true;
      const [first, ...rest] = Array.from(b.text);
      return (
        <p className="book-p" style={{ textIndent: 0 }} key={i}>
          <span className="drop-cap">{first}</span>{rest.join('')}
        </p>
      );
    }
    return <p className="book-p" style={{ textIndent: `${indent}em` }} key={i}>{text}</p>;
  });
}

/** 拆分位置：优先在第二个标题块前拆，否则取块数中点。 */
export function LayoutContext() {
  const { t, lang, ast, original, setAst, layout, setLayout, toast, options, setOptions, captureImportWorkspace, busy: studioBusy } = useStudio();
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const chapters = ast?.chapters ?? [];
  const chIdx = Math.min(layout.chapterIdx, Math.max(0, chapters.length - 1));
  const [renaming, setRenaming] = useState<{ source: BookAst; id: string; expected: string; value: string } | null>(null);
  const activeRename = renaming && renaming.source === ast ? renaming : null;
  const outlineHeading = useRef<HTMLSpanElement>(null);
  const chapterButtons = useRef(new Map<string, HTMLButtonElement>());
  const restoreRenameFocus = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (renaming && !activeRename) {
      restoreRenameFocus.current = renaming.id;
      setRenaming(null);
    } else if (!renaming && restoreRenameFocus.current) {
      (chapterButtons.current.get(restoreRenameFocus.current) ?? outlineHeading.current)?.focus();
      restoreRenameFocus.current = null;
    }
  }, [renaming, activeRename]);
  const [mergeNotice, setMergeNotice] = useState<{ source: BookAst; id: string; message: string } | null>(null);
  useEffect(() => { setMergeNotice(null); }, [ast]);
  const [splitChoice, setSplitChoice] = useState<{ source: BookAst; id: string } | null>(null);
  const activeSplit = splitChoice?.source === ast ? splitChoice : null;
  useLayoutEffect(() => {
    if (splitChoice && !activeSplit) {
      restoreRenameFocus.current = splitChoice.id;
      setSplitChoice(null);
    } else if (!splitChoice && restoreRenameFocus.current && !renaming) {
      (chapterButtons.current.get(restoreRenameFocus.current) ?? outlineHeading.current)?.focus();
      restoreRenameFocus.current = null;
    }
  }, [splitChoice, activeSplit, renaming]);
  const dragging = useRef<{ source: BookAst; chapterId: string } | null>(null);
  const [overIdx, setOverIdx] = useState<number | null>(null);
  const [structBusy, setStructBusy] = useState(false);
  const [selecting, setSelecting] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [movePlan, setMovePlan] = useState<{ source: BookAst; selection: ReadonlySet<string> | null; preview: OutlineMovePreview } | null>(null);
  const [shownMoves, setShownMoves] = useState(40);
  const moveOpener = useRef<HTMLElement | null>(null);
  const moveHeading = useRef<HTMLElement | null>(null);
  const activeMove = movePlan && movePlan.source === ast && (movePlan.selection === null || movePlan.selection === selectedIds)
    ? movePlan.preview : null;
  useEffect(() => { setMovePlan(null); }, [ast, selectedIds]);
  useLayoutEffect(() => { if (activeMove) moveHeading.current?.focus(); }, [activeMove]);
  useEffect(() => {
    dragging.current = null;
    setOverIdx(null);
  }, [ast, selecting, studioBusy]);
  const [shown, setShown] = useState(MAX_TREE_CHAPTERS);
  const [undo, setUndo] = useState<{ before: BookAst; after: BookAst } | null>(null);
  const canUndo = undo && undo.after.chapters === ast?.chapters && undo.after.studio_volumes === ast?.studio_volumes;
  const lock = useRef(false);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const latest = useRef({ ast, chIdx });
  latest.current = { ast, chIdx };
  const ids = chapters.map(chapter => chapter.id);
  const selectedCount = ids.filter(id => selectedIds.has(id)).length;
  const visibleChapters = Math.max(shown, chIdx + 1);

  useEffect(() => {
    setSelectedIds(new Set());
    setSelecting(false);
    setUndo(null);
    setMovePlan(null);
    setShown(MAX_TREE_CHAPTERS);
  }, [original]);

  function assignSelectedVolume(source: BookAst, selection: ReadonlySet<string>, target: string) {
    if (source !== ast || latest.current.ast !== source || selection !== selectedIds || studioBusy || lock.current) return;
    const assignment = assignVolumeSelection(source, selection, target);
    if (assignment.status !== 'ready') return;
    const next = { ...source, studio_volumes: assignment.volumes };
    setAst(next);
    setUndo({ before: source, after: next });
  }

  function previewMove(dir: MoveDirection, opener: HTMLElement) {
    if (!ast || lock.current || studioBusy) return;
    const preview = outlineMovePreview(ast, selectedIds, dir);
    if (!preview) {
      setMovePlan(null);
      toast(copy('无法生成移动预览。请核对章节编号和选区。', 'Could not preview this move. Check chapter IDs and the selection.'), '#F79009');
      return;
    }
    moveOpener.current = opener;
    setShownMoves(40);
    setMovePlan({ source: ast, selection: selectedIds, preview });
  }

  function previewSingleMove(source: BookAst | null, sourceId: string, targetId: string, opener?: HTMLElement) {
    if (!source || latest.current.ast !== source || selecting || lock.current || studioBusy) return;
    const preview = outlineSingleMovePreview(source, sourceId, targetId);
    if (!preview) return;
    moveOpener.current = opener ?? chapterButtons.current.get(sourceId) ?? null;
    setShownMoves(40);
    setMovePlan({ source, selection: null, preview });
  }

  function closeMove() {
    setMovePlan(null);
    const opener = moveOpener.current;
    moveOpener.current = null;
    if (opener?.isConnected) opener.focus();
    else outlineHeading.current?.focus();
  }

  function confirmMove() {
    if (!activeMove || !ast || latest.current.ast !== ast || lock.current || studioBusy) return;
    closeMove();
    void applyStructure({ kind: 'reorder', chapter_ids: activeMove.ids }, 'toast_struct_moved');
  }

  function closeRename() {
    if (activeRename) restoreRenameFocus.current = activeRename.id;
    setRenaming(null);
  }

  function saveRename() {
    if (!activeRename || !ast || latest.current.ast !== ast || lock.current || studioBusy) return;
    const { id, expected, value } = activeRename;
    const title = value.trim();
    const index = ast.chapters.findIndex(chapter => chapter.id === id);
    if (!title || title === expected || index < 0 || ast.chapters[index].title !== expected ||
        ast.chapters.some((chapter, other) => other !== index && chapter.id === id)) return;
    // The existing single operation receives this exact AST; source and expected
    // title above produce the ordinal only at confirmation, not when editing begins.
    closeRename();
    void applyStructure({ kind: 'rename', index, title }, 'toast_struct_renamed');
  }

  function mergeNext(id: string) {
    if (!ast || latest.current.ast !== ast || lock.current || studioBusy) return;
    const index = ast.chapters.findIndex(chapter => chapter.id === id);
    if (index < 0 || index + 1 >= ast.chapters.length ||
        ast.chapters.some((chapter, i) => i !== index && chapter.id === id)) return;
    const next = ast.chapters[index + 1];
    if (!id.trim() || !next.id.trim() || ast.chapters.some((chapter, i) => i !== index + 1 && chapter.id === next.id)) {
      setMergeNotice({ source: ast, id, message: copy(
        '章节编号为空或重复，无法安全合并。', 'A chapter ID is blank or duplicated. The chapters were not merged.',
      ) });
      return;
    }
    const volume = mergeVolumeScope(ast.studio_volumes ?? [], id, next.id);
    if (volume.status !== 'same') {
      const unassigned = copy('未分卷', 'Unassigned');
      const reason = volume.status === 'ambiguous'
        ? copy('章节的卷归属不唯一。', 'A chapter has ambiguous volume membership.')
        : copy(`前章：${volume.first ?? unassigned}；后章：${volume.next ?? unassigned}。`,
          `First chapter: ${volume.first ?? unassigned}; next chapter: ${volume.next ?? unassigned}.`);
      setMergeNotice({ source: ast, id, message: reason + copy(
        ' 未合并。请在「卷与章」中使用「当前章所属卷」，先将两章设为同卷或都未分卷。',
        ' No merge. In Volumes and chapters, use Move current chapter to so both chapters are in the same volume or both unassigned.',
      ) });
      return;
    }
    const checked = mergeChapterNotes(ast.chapters[index], ast.chapters[index + 1]);
    if (checked.result === 'clear') {
      setMergeNotice(null);
      void applyStructure({ kind: 'merge', index }, 'toast_struct_merged');
      return;
    }
    const lines: string[] = [];
    if (checked.result === 'limit') {
      lines.push(copy('注释检查超出上限，未合并。', 'Note checking exceeded its limit. The chapters were not merged.'));
    } else {
      // Keep the notice concise; the count remains exact when many keys conflict.
      const numbers = (keys: number[]) => keys.slice(0, 8).join(', ') + (keys.length > 8 ? ` (+${keys.length - 8})` : '');
      if (checked.collisions.length) lines.push(copy(`两章都定义了注释：${numbers(checked.collisions)}。`,
        `Both chapters define note numbers: ${numbers(checked.collisions)}.`));
      if (checked.leftToRight.length) lines.push(copy(`前章的注号会连到后章：${numbers(checked.leftToRight)}。`,
        `First-to-next chapter references would attach: ${numbers(checked.leftToRight)}.`));
      if (checked.rightToLeft.length) lines.push(copy(`后章的注号会连到前章：${numbers(checked.rightToLeft)}。`,
        `Next-to-first chapter references would attach: ${numbers(checked.rightToLeft)}.`));
      lines.push(copy('请先在原文核对注号再合并。', 'Review the note numbering in the source before merging.'));
    }
    setMergeNotice({ source: ast, id, message: lines.join(' ') });
  }

  function closeSplit() {
    if (activeSplit) restoreRenameFocus.current = activeSplit.id;
    setSplitChoice(null);
  }

  function commitSplit(at: number) {
    if (!activeSplit || !ast || latest.current.ast !== ast || lock.current || studioBusy) return;
    const index = ast.chapters.findIndex(chapter => chapter.id === activeSplit.id);
    if (index < 0 || ast.chapters.some((chapter, i) => i !== index && chapter.id === activeSplit.id)) return;
    const preview = splitChapterPreview(ast.chapters[index], String(at));
    if (!preview || preview.noteCheckLimited || preview.crossing.length) return;
    closeSplit();
    void applyStructure({ kind: 'split', index, at_block: at }, 'toast_struct_split');
  }

  function selectChapter(index: number, element: HTMLElement) {
    setLayout({ chapterIdx: index });
    shootSightline(anchorOf(element), document.getElementById('book-spread'));
  }

  function keepChapter(next: ChapterDto[], id: string | undefined, fallback: number) {
    const index = id ? next.findIndex(chapter => chapter.id === id) : -1;
    setLayout({ chapterIdx: index >= 0 ? index : Math.max(0, Math.min(fallback, next.length - 1)) });
  }

  async function applyStructure(op: StructureOp, okKey: I18nKey, vars?: Vars) {
    if (!ast || lock.current || studioBusy) return;
    const workspaceIsCurrent = captureImportWorkspace(ast, options);
    const mayApply = () => mounted.current && workspaceIsCurrent();
    if (!mayApply()) return;
    lock.current = true;
    setStructBusy(true);
    try {
      const result = await api.structureEdit(ast, op);
      if (!mayApply()) return;
      const next = { ...result, studio_volumes: volumesAfterEdit(ast, result, op) };
      const focus = latest.current.chIdx;
      const active = ast.chapters[focus]?.id;
      setAst(next);
      setUndo({ before: ast, after: next });
      keepChapter(next.chapters, active, op.kind === 'merge' && focus === op.index + 1 ? op.index : focus);
      toast(t(okKey, vars), '#12B76A');
    } catch (e) {
      if (mayApply()) toast(t('toast_struct_fail', { msg: e instanceof Error ? e.message : String(e) }), '#F04438');
    } finally {
      lock.current = false;
      if (mounted.current) setStructBusy(false);
    }
  }

  function undoStructure() {
    if (!ast || !undo || !canUndo || lock.current || studioBusy || !captureImportWorkspace(ast, options)()) return;
    setAst({ ...ast, chapters: undo.before.chapters, studio_volumes: undo.before.studio_volumes });
    keepChapter(undo.before.chapters, ast.chapters[chIdx]?.id, chIdx);
    setUndo(null);
    toast(copy('已撤销大纲修改', 'Outline change undone'), '#12B76A');
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('lay_title')}</h1>
        <div className="panel-subtitle">{t('lay_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 16 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
          <span ref={outlineHeading} tabIndex={-1} style={{ fontSize: 12, fontWeight: 700 }}>{t('lay_doc_struct')}</span>
          <span className="mono" style={{ fontSize: 11, color: 'var(--vermilion)' }}>IR v3.3</span>
        </div>
        <div className="ir-tree">
          <div className="ir-group"><FileText size={13} /> {t('lay_front')}</div>
          <div className="ir-node"><span>{t('lay_cover_node')}</span></div>
          <div className="ir-node"><span>{t('lay_colophon_node')}{options.colophon ? '' : t('lay_colophon_off')}</span></div>
          <div className="ir-group"><Folder size={13} /> {t('lay_body')}</div>
          {chapters.length === 0 && <div className="ir-node"><span>{t('lay_chapters_empty')}</span></div>}
          {ast && chapters.length > 0 && <VolumeOutline ast={ast} original={original}
            chapterIndex={chIdx} busy={structBusy} choose={index => setLayout({ chapterIdx: index })}
            reorder={(reviewed, ids) => {
              if (reviewed !== ast || latest.current.ast !== reviewed || lock.current || studioBusy) return;
              void applyStructure({ kind: 'reorder', chapter_ids: ids }, 'toast_struct_moved');
            }}
            change={(volumes) => {
              if (lock.current) return;
              const next = { ...ast, studio_volumes: volumes };
              setAst(next);
              setUndo({ before: ast, after: next });
            }} />}
          {chapters.length > 0 && <>
            <div role="group" aria-label={copy('大纲操作', 'Outline operations')} style={{ display: 'flex', gap: 6, flexWrap: 'wrap', padding: '4px 8px' }}>
              <button className="btn-secondary" aria-pressed={selecting} disabled={structBusy} onClick={() => {
                if (selecting) setSelectedIds(new Set());
                setMovePlan(null);
                setSelecting(!selecting);
              }}>{copy('批量排序', 'Reorder selection')}</button>
              {canUndo && <button className="btn-secondary" disabled={structBusy || studioBusy} onClick={undoStructure}>{copy('撤销大纲修改', 'Undo outline change')}</button>}
            </div>
            {selecting && <div style={{ padding: '4px 8px' }}>
              <div role="status">{copy(`已选 ${selectedCount} 章`, `${selectedCount} selected`)}</div>
              {ast && <BatchOutlineRename ast={ast} selected={selectedIds} busy={structBusy || studioBusy} lang={lang}
                apply={entries => void applyStructure({ kind: 'rename_batch', entries }, 'toast_struct_batch_renamed', { n: entries.filter(e => e.title !== e.expected_title).length })} />}
              {ast && <BatchVolumeAssign ast={ast} selected={selectedIds} lang={lang}
                busy={structBusy || studioBusy} apply={assignSelectedVolume} />}
              <div role="group" aria-label={copy('移动选中章节', 'Move selected chapters')} style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                {([
                  ['first', copy('置顶', 'First')], ['up', copy('上移', 'Up')],
                  ['down', copy('下移', 'Down')], ['last', copy('置底', 'Last')],
                ] as const).map(([direction, label]) => (
                  <button key={direction} className="btn-secondary" disabled={structBusy || selectedCount === 0 || moveSelection(ids, selectedIds, direction).every((id, i) => id === ids[i])}
                    onClick={event => previewMove(direction, event.currentTarget)}>{label}</button>
                ))}
              </div>
            </div>}
              {activeMove && <section id="outline-reorder-preview" tabIndex={-1} ref={moveHeading}
                onKeyDown={event => { if (event.key === 'Escape') { event.preventDefault(); closeMove(); } }} aria-label={copy('预览章节移动', 'Preview chapter move')} style={{ marginTop: 8 }}>
                <p role="status">{copy(
                  `共 ${activeMove.moves.length} 章位置会变化，所属分卷不变。确认前不会修改草稿。`,
                  `${activeMove.moves.length} chapter positions would change. Volume membership stays unchanged. The draft changes only after confirmation.`,
                )}</p>
                {activeMove.fragmentedVolumes.length > 0 && <p role="alert">
                  {copy('以下卷的章节将不再连续：', 'Chapters in these volumes would no longer be contiguous: ')}
                  {activeMove.fragmentedVolumes.map(volume => volume.name).join(', ')}
                </p>}
                <ul style={{ maxHeight: 180, overflow: 'auto', paddingInlineStart: 22, overflowWrap: 'anywhere' }}>
                  {activeMove.moves.slice(0, shownMoves).map(move => <li key={move.id}>
                    {move.title} (<code>{move.id}</code>): {move.before} → {move.after}
                    {move.selected && copy(' · 已选', ' · Selected')}
                  </li>)}
                </ul>
                {activeMove.moves.length > shownMoves && <button type="button" className="btn-secondary" onClick={() => setShownMoves(n => n + 40)}>
                  {copy('显示更多章节位置', 'Show more chapter positions')}
                </button>}{' '}
                <button type="button" className="btn-secondary" onClick={closeMove}>{copy('取消移动', 'Cancel move')}</button>{' '}
                <button type="button" className="btn-vermilion" disabled={structBusy || studioBusy} onClick={confirmMove}>
                  {copy('确认移动', 'Confirm move')}
                </button>
              </section>}
          </>}
          {chapters.slice(0, visibleChapters).map((c, i) => {
            const edit = activeRename?.id === c.id ? activeRename : null;
            const isRenaming = !!edit;
            const isSplitting = activeSplit?.id === c.id;
            return (
              <div
                key={c.id}
                className={`ir-node ir-chapter ${chIdx === i ? 'active' : ''} ${overIdx === i && dragging.current?.source === ast && dragging.current?.chapterId !== c.id ? 'drop-target' : ''}`}
                draggable={!isRenaming && !isSplitting && !selecting && !structBusy && !studioBusy}
                onDragStart={event => {
                  dragging.current = null;
                  if (!ast || latest.current.ast !== ast || structBusy || studioBusy || lock.current || selecting ||
                      isRenaming || isSplitting || !c.id.trim() || ast.chapters.filter(chapter => chapter.id === c.id).length !== 1) {
                    event.preventDefault();
                    return;
                  }
                  dragging.current = { source: ast, chapterId: c.id };
                  event.dataTransfer.effectAllowed = 'move';
                  event.dataTransfer.setData('text/plain', 'chapter');
                }}
                onDragOver={event => {
                  const source = dragging.current;
                  if (source && source.source === ast && source.chapterId !== c.id && !structBusy && !studioBusy) {
                    event.preventDefault();
                    setOverIdx(i);
                  }
                }}
                onDragLeave={() => { if (overIdx === i) setOverIdx(null); }}
                onDrop={event => {
                  event.preventDefault();
                  const source = dragging.current;
                  dragging.current = null;
                  setOverIdx(null);
                  if (!source || source.source !== ast || source.chapterId === c.id) return;
                  previewSingleMove(source.source, source.chapterId, c.id);
                }}
                onDragEnd={() => { dragging.current = null; setOverIdx(null); }}
              >
                {selecting && <input type="checkbox" checked={selectedIds.has(c.id)} aria-label={copy(`选择「${c.title}」`, `Select ${c.title}`)}
                  disabled={structBusy} onChange={e => {
                    const checked = e.currentTarget.checked;
                    setSelectedIds(previous => { const next = new Set(previous); if (checked) next.add(c.id); else next.delete(c.id); return next; });
                  }} />}
                {isSplitting ? <ChapterSplitForm chapter={c} lang={lang} busy={studioBusy || structBusy}
                  cancel={closeSplit} apply={commitSplit} /> : edit ? (
                  <div style={{ flex: 1, minWidth: 0, display: 'flex', gap: 4, flexWrap: 'wrap' }}
                    onKeyDown={e => {
                      if (e.nativeEvent.isComposing || e.key === 'Process' || e.nativeEvent.keyCode === 229) return;
                      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeRename(); }
                    }}>
                    <input className="ir-rename" autoFocus value={edit.value} aria-label={t('lay_struct_rename')}
                      onChange={e => setRenaming({ ...edit, value: e.target.value })}
                      onKeyDown={e => {
                        if (e.key === 'Enter' && !e.nativeEvent.isComposing && e.nativeEvent.keyCode !== 229) {
                          e.preventDefault();
                          saveRename();
                        }
                      }} />
                    <button type="button" className="btn-secondary"
                      disabled={structBusy || studioBusy || !edit.value.trim() || edit.value.trim() === edit.expected}
                      onClick={saveRename}>{copy('保存章节标题', 'Save chapter title')}</button>
                    <button type="button" className="btn-secondary" onClick={closeRename}>{copy('取消重命名', 'Cancel rename')}</button>
                  </div>
                ) : (
                  <button type="button" className="ellipsis ir-chapter-open" ref={button => {
                      if (button) chapterButtons.current.set(c.id, button);
                      else chapterButtons.current.delete(c.id);
                    }} title={c.title} aria-current={chIdx === i ? 'true' : undefined}
                    style={{ flex: 1, minWidth: 0, border: 0, background: 'transparent', color: 'inherit', font: 'inherit', textAlign: 'left', cursor: 'pointer' }}
                    onClick={e => selectChapter(i, e.currentTarget)}>{c.title}</button>
                )}
                {!isRenaming && !isSplitting && !selecting && (
                  <span className="ir-actions" onClick={(e) => e.stopPropagation()}>
                    <button className="ir-act" disabled={i === 0 || structBusy || studioBusy} aria-label={t('lay_struct_up')} title={t('lay_struct_up')} onClick={event => { const neighbor = chapters[i - 1]; if (neighbor) previewSingleMove(ast, c.id, neighbor.id, event.currentTarget); }}><ArrowUp size={12} /></button>
                    <button className="ir-act" disabled={i === chapters.length - 1 || structBusy || studioBusy} aria-label={t('lay_struct_down')} title={t('lay_struct_down')} onClick={event => { const neighbor = chapters[i + 1]; if (neighbor) previewSingleMove(ast, c.id, neighbor.id, event.currentTarget); }}><ArrowDown size={12} /></button>
                    <button className="ir-act" disabled={structBusy} aria-label={t('lay_struct_rename')} title={t('lay_struct_rename')} onClick={() => {
                      if (ast && c.id.trim() && ast.chapters.filter(chapter => chapter.id === c.id).length === 1) {
                        setSplitChoice(null);
                        setRenaming({ source: ast, id: c.id, expected: c.title, value: c.title });
                      }
                    }}><Pencil size={12} /></button>
                    <button className="ir-act" disabled={i === chapters.length - 1 || structBusy} aria-label={t('lay_struct_merge')} title={t('lay_struct_merge')} onClick={() => mergeNext(c.id)}><Merge size={12} /></button>
                    <button className="ir-act" disabled={c.blocks.length < 2 || structBusy} aria-label={t('lay_struct_split')} title={t('lay_struct_split')} onClick={() => {
                      if (ast && c.id.trim() && ast.chapters.filter(chapter => chapter.id === c.id).length === 1) {
                        setRenaming(null);
                        setSplitChoice({ source: ast, id: c.id });
                      }
                    }}><Scissors size={12} /></button>
                  </span>
                )}
                {mergeNotice?.source === ast && mergeNotice?.id === c.id &&
                  <small role="alert" style={{ overflowWrap: 'anywhere' }}>{mergeNotice.message}</small>}
                {chIdx === i && !isRenaming && <span className="ir-dot" />}
              </div>
            );
          })}
          {chapters.length > visibleChapters && (
            <button className="btn-secondary" onClick={() => setShown(visibleChapters + MAX_TREE_CHAPTERS)}>
              {copy(`显示更多章节（还有 ${chapters.length - visibleChapters} 章）`, `Show more chapters (${chapters.length - visibleChapters} left)`)}
            </button>
          )}
          <div className="ir-group"><BookStack size={13} /> {t('lay_back')}</div>
          <div className="ir-node"><span>{t('lay_glossary_node')}</span></div>
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 18, paddingTop: 14, borderTop: '1px solid var(--border)' })}>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 8 }}>{t('lay_tokens')}</div>
        <div className="token-row">
          <span>{t('lay_tok_scale')}</span>
          <select className="token-select" aria-label={t('lay_tok_scale')} value={layout.fontSize}
            onChange={(e) => setLayout({ fontSize: Number(e.target.value) })}>
            {SIZES.map(([v, k]) => <option key={v} value={v}>{t(k)}</option>)}
          </select>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_font')}</span>
          <select className="token-select" aria-label={t('lay_tok_font')} value={layout.fontFamily}
            onChange={(e) => setLayout({ fontFamily: e.target.value as LayoutTokens['fontFamily'] })}>
            {FONTS.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
          </select>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_lineheight')}</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <input type="range" min={1.35} max={2.15} step={0.05} value={layout.lineHeight} aria-label={t('lay_tok_lineheight')}
              onChange={(e) => setLayout({ lineHeight: Number(e.target.value) })} style={{ width: 82 }} />
            <span className="mono" style={{ fontSize: 11, width: 30 }}>{layout.lineHeight.toFixed(2)}</span>
          </div>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_indent')}</span>
          <select className="token-select" aria-label={t('lay_tok_indent')} value={layout.indent}
            onChange={(e) => setLayout({ indent: Number(e.target.value) })}>
            {INDENTS.map(([v, k]) => <option key={v} value={v}>{t(k)}</option>)}
          </select>
        </div>
        <div className="token-row" style={{ border: 'none' }}>
          <span>{t('lay_tok_vrl')}</span>
          <button
            className={`toggle-switch ${layout.verticalRL ? 'on' : ''}`}
            role="switch"
            aria-checked={layout.verticalRL}
            aria-label={t('lay_tok_vrl')}
            onClick={() => {
              setLayout({ verticalRL: !layout.verticalRL });
              setOptions({ vertical: !layout.verticalRL });
              toast(t(layout.verticalRL ? 'toast_vrl_off' : 'toast_vrl_on'), '#F04438');
            }}
          />
        </div>
      </div>
    </>
  );
}

export function LayoutCanvas() {
  const { t, lang, ast, original, layout, setLayout, toast, options, entityFocus, setView } = useStudio();
  const chapters = ast?.chapters ?? [];
  const chIdx = Math.min(layout.chapterIdx, Math.max(0, chapters.length - 1));
  const chapter = chapters[chIdx];
  const title = chapter?.title ?? t('lay_sample_chapter');
  const header = `${ast?.title ?? 'autobookforge'} · ${title}`;
  const [spread, setSpread] = useState(0);
  const [compare, setCompare] = useState(false);
  const [compareSnapshots, setCompareSnapshots] = useState(false);
  const [, refreshBaseline] = useState(0);
  let snapshotSession = original ? snapshotSessions.get(original) : undefined;
  if (original && !snapshotSession) {
    snapshotSession = { id: `manuscript-${nextSnapshotSession++}` };
    snapshotSessions.set(original, snapshotSession);
  }
  const importedSnapshot = original && snapshotSession ? {
    sourceId: snapshotSession.id, ast: original, options,
    label: lang === 'en' ? 'Imported draft, current settings' : '导入稿 · 当前排版',
  } : null;
  const firstSnapshot = snapshotSession?.baseline ?? importedSnapshot;
  const nextSnapshot = ast && snapshotSession ? {
    sourceId: snapshotSession.id, ast, options,
    label: lang === 'en' ? 'Current draft' : '当前草稿',
  } : null;
  const spreadRef = useRef<HTMLDivElement>(null);
  const { device, verticalRL } = layout;

  // 同源预览：由导出器把当前 AST 编译为 Reflowable HTML（与 EPUB 正文同源），仅在该页签下编译。
  // Render the exact canonical HTML, but only while its own viewport is visible.
  const {html: previewHtml, failed: previewFailed} = useHtmlPreview(
    device === 'html' && !compare && !compareSnapshots ? ast : null, options, api.renderPreviewHtml,
  );


  // 章节切换 / 直排切换 → 3D 翻页；切到 Kindle → 墨水屏整屏刷新。首次挂载不重放。
  const prev = useRef({ chIdx, device, vrl: verticalRL });
  useEffect(() => {
    const p = prev.current;
    prev.current = { chIdx, device, vrl: verticalRL };
    const el = spreadRef.current;
    if (!el || (p.chIdx === chIdx && p.device === device && p.vrl === verticalRL)) return;
    replayClass(el, device !== p.device && device === 'kindle' ? 'eink-flash' : 'page-flip');
  }, [chIdx, device, verticalRL]);

  const pages = useMemo(
    () => paginate(chapter?.blocks ?? SAMPLE_BLOCKS, pageCapacity(layout.device, layout.fontSize, layout.lineHeight)),
    [chapter, layout.device, layout.fontSize, layout.lineHeight],
  );
  const perSpread = layout.device === 'kindle' || layout.device === 'iphone' ? 1 : 2;
  const spreads = Math.max(1, Math.ceil(pages.length / perSpread));
  const mentionHit = useMemo(() => ast && entityFocus?.source === ast ? resolveMention(ast, entityFocus.mention) : null, [ast, entityFocus]);
  const hitBlock = mentionHit?.chapterIndex === chIdx ? chapter?.blocks[mentionHit.blockIndex] : undefined;
  const inlineBlock = hitBlock && device !== 'print' && device !== 'html' &&
    displayKind(hitBlock) !== 'separator' &&
    !(displayKind(hitBlock) === 'verse' && entityFocus?.mention.surface.includes('\n')) &&
    chapter?.blocks.indexOf(hitBlock) === chapter?.blocks.lastIndexOf(hitBlock) ? hitBlock : undefined;
  const mentionPage = inlineBlock ? pages.findIndex(blocks => blocks.includes(inlineBlock)) : -1;
  useEffect(() => {
    setSpread(mentionPage < 0 ? 0 : Math.floor(mentionPage / perSpread));
  }, [chIdx, layout.device, layout.fontSize, layout.lineHeight, mentionPage, entityFocus, perSpread]);

  const inline: InlineMention | undefined = inlineBlock && mentionHit && mentionPage >= 0 ? {
    block: inlineBlock, start: mentionHit.start, end: mentionHit.end,
    link: <button type="button" data-entity-mention
      style={{ display: 'inline', font: 'inherit', color: 'inherit', border: 0, background: 'none', padding: 0, textIndent: 0, cursor: 'pointer' }}
      aria-label={lang === 'en' ? `Back to index entry: ${entityFocus?.mention.surface}` : `返回索引条目：${entityFocus?.mention.surface}`}
      onClick={e => setView('overview', e.currentTarget)}>
      <mark>{mentionHit.text.slice(mentionHit.start, mentionHit.end)}</mark>
    </button>,
  } : undefined;

  const s = Math.min(spread, spreads - 1);
  const left = pages[s * perSpread] ?? [];
  const right = perSpread === 2 ? pages[s * perSpread + 1] ?? [] : [];
  const pageNo = (offset: number) => s * perSpread + offset + 1;

  function pageBody(blocks: BlockDto[], dropCap: boolean, no: number, chapterEnd: boolean) {
    return (
      <>
        <div className="running-header">{header}</div>
        {blocks.length > 0 ? renderBlocks(blocks, dropCap, layout.indent, inline) : (
          <div style={{ textAlign: 'center', marginTop: 120, fontFamily: 'var(--font-serif)', fontSize: 13, color: 'var(--slate-light)', letterSpacing: '0.2em' }}>
            {chapterEnd ? t('lay_chapter_end') : ''}
          </div>
        )}
        <div className="running-footer">{no}</div>
      </>
    );
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, flexWrap: 'wrap' })}>
        <div style={{ fontSize: 19, fontWeight: 700, fontFamily: 'var(--font-serif)' }}>{title}</div>
        <div className="device-tabs">
          {DEVICES.map((d) => (
            <button
              key={d.key}
              className={`device-btn ${layout.device === d.key && !compare && !compareSnapshots ? 'active' : ''}`}
              onClick={() => {
                setCompare(false);
                setCompareSnapshots(false);
                  setLayout({ device: d.key });
                toast(t(d.key === 'kindle' ? 'toast_kindle' : 'toast_device', { name: t(d.name) }), '#111113');
              }}
            >
              <div style={{ fontSize: 11.5, fontWeight: 700 }}>{t(d.name)}</div>
              <span className="d-sub">{t(d.sub)}</span>
            </button>
          ))}
          <button className={`device-btn ${compare ? 'active' : ''}`} aria-pressed={compare} onClick={() => { setCompareSnapshots(false); setCompare(current => !current); }}>
            {lang === 'en' ? 'Compare readers' : '多端对照'}
          </button>
          <button className={`device-btn ${compareSnapshots ? 'active' : ''}`} aria-pressed={compareSnapshots} disabled={!original || !ast}
            onClick={() => { setCompare(false); setCompareSnapshots(current => !current); }}>
            {lang === 'en' ? 'Compare snapshots' : '快照对比'}
          </button>
        </div>
      </div>

      <EntitySourcePanel />
      {!compare && !compareSnapshots && <ChapterTextReview draft={ast} imported={original} chapterIndex={chIdx} lang={lang} />}
      {!compare && !compareSnapshots && <ChapterSsmlPreview ast={ast} chapterIndex={chIdx} lang={lang} />}
      {!compare && !compareSnapshots && device === 'html' && previewHtml && <CanonicalNoteInspection html={previewHtml} lang={lang} />}
      {!compare && !compareSnapshots && device !== 'html' && device !== 'print' &&
        <ChapterNotesPreview chapter={chapter} lang={lang} />}
      <div className="book-stage stagger-item" style={stagger(1)}>
        {compareSnapshots ? (
          <div style={{ width: '100%', boxSizing: 'border-box', padding: 12 }}>
            {snapshotSession && nextSnapshot && <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 8 }}>
              <button className="btn-secondary" onClick={() => {
                snapshotSession.baseline = { ...nextSnapshot, label: lang === 'en' ? 'Captured baseline' : '已记录的基准' };
                refreshBaseline(value => value + 1);
              }}>{lang === 'en' ? 'Keep current as baseline' : '将当前稿设为基准'}</button>
              {snapshotSession.baseline && <button className="btn-secondary" onClick={() => {
                delete snapshotSession.baseline;
                refreshBaseline(value => value + 1);
              }}>{lang === 'en' ? 'Use imported draft' : '改用导入稿'}</button>}
            </div>}
            <SnapshotCompare before={firstSnapshot} after={nextSnapshot} render={api.renderPreviewHtml} />
            {snapshotSession && importedSnapshot && nextSnapshot && <SemanticVersionCompare run={api.projectSemanticDiff} versions={[
              { id: 'imported', input: { ...importedSnapshot, label: lang === 'en' ? 'Imported draft' : '导入稿' } },
              ...(snapshotSession.baseline ? [{ id: 'baseline', input: snapshotSession.baseline }] : []),
              { id: 'current', input: nextSnapshot },
            ]} />}
          </div>
        ) : compare ? <ReaderCompare key={chapter?.id ?? 'sample'} blocks={chapter?.blocks ?? SAMPLE_BLOCKS} /> : layout.device === 'print' ? (
          <PrintPreview key={chapter?.id ?? 'sample'} count={pages.length} pageBody={page => renderBlocks(pages[page - 1] ?? [], page === 1, layout.indent)} />
        ) : layout.device === 'html' ? (
          <div className="book-spread mode-html" id="book-spread" ref={spreadRef} style={{ display: 'block' }}>
            {previewHtml ? (
              <iframe title={t('lay_dev_html')} sandbox="" srcDoc={previewHtml} style={{ display: 'block', width: '100%', height: 510, border: 0, borderRadius: 12 }} />
            ) : (
              <div className="mono" style={{ display: 'grid', placeItems: 'center', minHeight: 510, fontSize: 12, color: 'var(--slate-light)' }}>
                {ast ? previewFailed ? (lang === 'en' ? 'HTML preview could not render.' : 'HTML 预览未能生成。') : t('lay_html_loading') : t('ov_import_hint')}
              </div>
            )}
          </div>
        ) : (
          <div
            className={`book-spread mode-${layout.device} ${layout.verticalRL ? 'vertical-rl' : ''}`}
            id="book-spread"
            ref={spreadRef}
            style={{ fontFamily: FONT_MAP[layout.fontFamily], fontSize: layout.fontSize, lineHeight: layout.lineHeight }}
          >
            <div className="book-page page-left">{pageBody(left, s === 0, pageNo(0), false)}</div>
            {perSpread === 2 && <div className="book-page page-right">{pageBody(right, false, pageNo(1), true)}</div>}
          </div>
        )}
      </div>

      {!compare && !compareSnapshots && layout.device !== 'html' && layout.device !== 'print' && (
        <div className="stagger-item" style={stagger(2, { display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 10, marginTop: 10 })}>
          <button className="btn-secondary" style={{ padding: '3px 11px', fontSize: 13 }} aria-label={t('lay_prev_page')} disabled={s === 0} onClick={() => setSpread(s - 1)}>‹</button>
          <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{t('lay_spread', { n: s + 1, total: spreads })}</span>
          <button className="btn-secondary" style={{ padding: '3px 11px', fontSize: 13 }} aria-label={t('lay_next_page')} disabled={s >= spreads - 1} onClick={() => setSpread(s + 1)}>›</button>
        </div>
      )}

      <div className="mono stagger-item" style={stagger(3, { fontSize: 11, color: 'var(--slate-light)', textAlign: 'center', marginTop: 4 })}>
        {t('lay_tokens_caption')}: {layout.fontSize}px / {layout.lineHeight} / indent {layout.indent}em / {t(layout.verticalRL ? 'lay_dir_vertical' : 'lay_dir_horizontal')} • Live Book IR
      </div>
    </>
  );
}

const SAMPLE_TEXT_P1 = '这是示例段落。点击 Overview 的拖拽区导入真实书稿后，此处将由 Book IR 驱动实时排版。';
const SAMPLE_BLOCKS: BlockDto[] = [
  { kind: 'paragraph', text: SAMPLE_TEXT_P1 },
  { kind: 'paragraph', text: '排版工作室支持四种设备形变：Kindle 墨水屏、iPad 双页摊开、iPhone 重排与 Typst 印刷 PDF。' },
  { kind: 'separator', text: '＊' },
  { kind: 'quote', text: '[1] 引文块会渲染为朱红脚注药丸，与出版物的注释体系一致。' },
  { kind: 'paragraph', text: '设计令牌（字号 / 字族 / 行高 / 缩进 / 直排）即时生效，并同步写回 Bookfile 构建选项。' },
];
