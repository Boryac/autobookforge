// 全局状态（React Context）：模式、AST、构建选项、构建报告。
// AST 编辑操作以不可变方式更新，保留 originalAst 快照供 Diff 审校对比。
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { BlockDto, BookAst, BuildOptions, BuildReportDto, StudioMode } from '../types';

export const DEFAULT_OPTIONS: BuildOptions = {
  preset: 'simple',
  formats: ['epub'],
  base_font_size: null,
  vertical: false,
  enable_ruby: true,
  enable_bilingual: false,
  palette: 0,
  art_direction: null,
  cost_tier: 'L1',
  commercial: false,
  allow_noncommercial: false,
  emit_artwork: true,
  out_dir: 'output',
};

export type DraftBlockEdit = { chapterId: string; blockIndex: number; block: BlockDto; text: string };

export interface OutlineEditCommit {
  sourceAst: BookAst;
  chapterId: string;
  blockIndex?: number;
  block?: BlockDto;
  text: string;
}

export interface StudioState {
  mode: StudioMode;
  ast: BookAst | null;
  original: BookAst | null;
  options: BuildOptions;
  report: BuildReportDto | null;
  busy: boolean;
  error: string | null;
  setMode: (m: StudioMode) => void;
  setOptions: (patch: Partial<BuildOptions>) => void;
  setAst: (ast: BookAst) => void;
  /** 载入新书：同时刷新原文快照。 */
  loadAst: (ast: BookAst) => void;
  captureQuickImport: () => () => boolean;
  beginStudioImport: () => { current: () => boolean; release: () => void } | null;
  captureQuickBuild: () => () => boolean;
  captureStudioBuild: () => () => boolean;
  setReport: (r: BuildReportDto | null) => void;
  setBusy: (b: boolean) => void;
  setError: (e: string | null, revisionCurrent?: () => boolean) => void;
  /** 更新某章某块的正文。 */
  updateBlockText: (chapterId: string, blockIndex: number, text: string) => void;
  /** 更新章标题。 */
  updateChapterTitle: (chapterId: string, title: string) => void;
  /** 提交绑定来源 AST 的纲要草稿；来源稿被替换或目标不唯一时拒绝。 */
  commitOutlineEdit: (edit: OutlineEditCommit) => BookAst | null;
  commitDraftBlockBatch: (source: BookAst, edits: readonly DraftBlockEdit[]) => BookAst | null;
  /** 丢弃编辑，回到原文快照。 */
  resetToOriginal: () => void;
  /** 是否有未保存的编辑。 */
  dirty: boolean;
}

const Ctx = createContext<StudioState | null>(null);

function countCodePoints(text: string): number {
  let count = 0;
  for (const _ of text) count++;
  return count;
}

function recompute(ast: BookAst): BookAst {
  let total_blocks = 0;
  let word_count = 0;
  const chapters = ast.chapters.map(chapter => {
    const chapterCount = chapter.blocks.reduce((count, block) => count + countCodePoints(block.text), 0);
    total_blocks += chapter.blocks.length;
    word_count += chapterCount;
    return chapter.word_count === chapterCount ? chapter : { ...chapter, word_count: chapterCount };
  });
  return { ...ast, chapters, total_blocks, word_count };
}

export function sameAst(a: BookAst | null, b: BookAst | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (
    a.title !== b.title || a.author !== b.author || a.language !== b.language ||
    a.total_blocks !== b.total_blocks || a.word_count !== b.word_count ||
    a.source_kind !== b.source_kind || a.source_encoding !== b.source_encoding ||
    a.encoding_confidence !== b.encoding_confidence
  ) return false;
  if (a.chapters === b.chapters) return true;
  if (a.chapters.length !== b.chapters.length) return false;
  for (let i = 0; i < a.chapters.length; i++) {
    const ac = a.chapters[i], bc = b.chapters[i];
    if (ac === bc) continue;
    if (ac.id !== bc.id || ac.title !== bc.title || ac.word_count !== bc.word_count) return false;
    if (ac.blocks === bc.blocks) continue;
    if (ac.blocks.length !== bc.blocks.length) return false;
    for (let j = 0; j < ac.blocks.length; j++) {
      const ab = ac.blocks[j], bb = bc.blocks[j];
      if (ab !== bb && (ab.kind !== bb.kind || ab.level !== bb.level || ab.text !== bb.text)) return false;
    }
  }
  return true;
}

export function uniqueChapterIndex(ast: BookAst | null, chapterId: string): number {
  if (!ast) return -1;
  let found = -1;
  for (let i = 0; i < ast.chapters.length; i += 1) {
    if (ast.chapters[i].id !== chapterId) continue;
    if (found !== -1) return -1;
    found = i;
  }
  return found;
}

function blockChapterIndex(ast: BookAst, chapterId: string, blockIndex: number, expectedBlock?: BlockDto): number {
  const chapterIndex = uniqueChapterIndex(ast, chapterId);
  if (chapterIndex < 0) return -1;
  const blocks = ast.chapters[chapterIndex].blocks;
  if (!Number.isInteger(blockIndex) || blockIndex < 0 || blockIndex >= blocks.length) return -1;
  if (expectedBlock !== undefined && blocks[blockIndex] !== expectedBlock) return -1;
  return chapterIndex;
}

function applyBlockText(
  ast: BookAst,
  chapterId: string,
  blockIndex: number,
  text: string,
  expectedBlock?: BlockDto,
): BookAst | null {
  const chapterIndex = blockChapterIndex(ast, chapterId, blockIndex, expectedBlock);
  if (chapterIndex < 0) return null;
  const chapter = ast.chapters[chapterIndex];
  const block = chapter.blocks[blockIndex];
  if (block.text === text) return ast;
  const delta = countCodePoints(text) - countCodePoints(block.text);
  const blocks = chapter.blocks.slice();
  blocks[blockIndex] = { ...block, text };
  const chapters = ast.chapters.slice();
  chapters[chapterIndex] = { ...chapter, blocks, word_count: chapter.word_count + delta };
  return { ...ast, chapters, word_count: ast.word_count + delta };
}

function applyDraftBlockBatch(ast: BookAst, edits: readonly DraftBlockEdit[]): BookAst | null {
  if (edits.length < 1 || edits.length > 8 || ast.chapters.length > 10_000) return null;
  const groups = new Map<number, Map<number, DraftBlockEdit>>();
  let units = 0;
  for (const edit of edits) {
    const ci = blockChapterIndex(ast, edit.chapterId, edit.blockIndex, edit.block);
    if (ci < 0 || edit.block.text === edit.text || edit.block.kind === 'separator' ||
        (units += edit.block.text.length + edit.text.length) > 2_000_000) return null;
    const group = groups.get(ci) ?? new Map<number, DraftBlockEdit>();
    if (group.has(edit.blockIndex)) return null;
    group.set(edit.blockIndex, edit);
    groups.set(ci, group);
  }
  const chapters = ast.chapters.slice();
  let total = 0;
  for (const [ci, editsForChapter] of groups) {
    const chapter = ast.chapters[ci];
    const blocks = chapter.blocks.slice();
    let delta = 0;
    for (const [bi, edit] of editsForChapter) {
      delta += countCodePoints(edit.text) - countCodePoints(edit.block.text);
      blocks[bi] = { ...edit.block, text: edit.text };
    }
    chapters[ci] = { ...chapter, blocks, word_count: chapter.word_count + delta };
    total += delta;
  }
  return { ...ast, chapters, word_count: ast.word_count + total };
}

function applyChapterTitle(ast: BookAst, chapterId: string, title: string): BookAst | null {
  const chapterIndex = uniqueChapterIndex(ast, chapterId);
  if (chapterIndex < 0) return null;
  return {
    ...ast,
    chapters: ast.chapters.map((c, i) => (i === chapterIndex ? { ...c, title } : c)),
  };
}

function applyOutlineEdit(ast: BookAst, edit: OutlineEditCommit): BookAst | null {
  if (edit.block !== undefined) {
    if (edit.blockIndex === undefined) return null;
    return applyBlockText(ast, edit.chapterId, edit.blockIndex, edit.text, edit.block);
  }
  return applyChapterTitle(ast, edit.chapterId, edit.text);
}

export function StudioProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<StudioMode>('quick');
  const currentMode = useRef<StudioMode>('quick');
  const manuscriptRevision = useRef(0);
  const optionsRevision = useRef(0);
  const astRef = useRef<BookAst | null>(null);
  const [ast, setAstState] = useState<BookAst | null>(null);
  const [original, setOriginal] = useState<BookAst | null>(null);
  const [options, setOptionsState] = useState<BuildOptions>(DEFAULT_OPTIONS);
  const [report, setReport] = useState<BuildReportDto | null>(null);
  const [busy, setBusyState] = useState(false);
  const busyOwner = useRef<boolean | symbol>(false);
  const [storedError, setStoredError] = useState<{ message: string; revisionCurrent?: () => boolean } | null>(null);
  const setError = useCallback((message: string | null, revisionCurrent?: () => boolean) => {
    setStoredError(message === null ? null : { message, revisionCurrent });
  }, []);
  const error = storedError && (storedError.revisionCurrent?.() ?? true) ? storedError.message : null;

  useEffect(() => {
    astRef.current = ast;
  }, [ast]);

  const setMode = useCallback((next: StudioMode) => {
    if (currentMode.current !== next) manuscriptRevision.current++;
    currentMode.current = next;
    setModeState(next);
  }, []);

  const setBusy = useCallback((value: boolean) => {
    busyOwner.current = value;
    setBusyState(value);
  }, []);

  const beginStudioImport = useCallback(() => {
    if (currentMode.current !== 'studio' || busyOwner.current) return null;
    const revision = manuscriptRevision.current;
    const owner = Symbol();
    busyOwner.current = owner;
    setBusyState(true);
    return {
      current: () => busyOwner.current === owner &&
        currentMode.current === 'studio' && manuscriptRevision.current === revision,
      release: () => {
        if (busyOwner.current !== owner) return;
        busyOwner.current = false;
        setBusyState(false);
      },
    };
  }, []);

  const captureQuickImport = useCallback(() => {
    const revision = manuscriptRevision.current;
    return () => currentMode.current === 'quick' && manuscriptRevision.current === revision;
  }, []);

  const captureQuickBuild = useCallback(() => {
    const manuscriptIsCurrent = captureQuickImport();
    const revision = optionsRevision.current;
    return () => manuscriptIsCurrent() && optionsRevision.current === revision;
  }, [captureQuickImport]);

  const captureStudioBuild = useCallback(() => {
    const manuscript = manuscriptRevision.current;
    const options = optionsRevision.current;
    const mode = currentMode.current;
    return () =>
      manuscriptRevision.current === manuscript &&
      optionsRevision.current === options &&
      currentMode.current === mode;
  }, []);

  const setOptions = useCallback((patch: Partial<BuildOptions>) => {
    optionsRevision.current++;
    setOptionsState((o) => ({ ...o, ...patch }));
  }, []);

  const setAst = useCallback((next: BookAst) => {
    manuscriptRevision.current++;
    const computed = recompute(next);
    astRef.current = computed;
    setAstState(computed);
  }, []);

  const loadAst = useCallback((next: BookAst) => {
    manuscriptRevision.current++;
    const n = recompute(next);
    astRef.current = n;
    setAstState(n);
    setOriginal(n);
    setReport(null);
    setError(null);
  }, [setError]);

  const updateBlockText = useCallback((chapterId: string, blockIndex: number, text: string) => {
    manuscriptRevision.current++;
    setAstState((prev) => {
      if (!prev) return prev;
      const next = applyBlockText(prev, chapterId, blockIndex, text);
      if (!next) return prev;
      astRef.current = next;
      return next;
    });
  }, []);

  const updateChapterTitle = useCallback((chapterId: string, title: string) => {
    manuscriptRevision.current++;
    setAstState((prev) => {
      if (!prev) return prev;
      const next = { ...prev, chapters: prev.chapters.map((c) => (c.id === chapterId ? { ...c, title } : c)) };
      astRef.current = next;
      return next;
    });
  }, []);

  const commitDraftBlockBatch = useCallback((source: BookAst, edits: readonly DraftBlockEdit[]) => {
    if (astRef.current !== source) return null;
    const updated = applyDraftBlockBatch(source, edits);
    if (!updated) return null;
    astRef.current = updated;
    setAstState(prev => {
      if (prev !== source) {
        if (prev) astRef.current = prev;
        return prev;
      }
      manuscriptRevision.current++;
      astRef.current = updated;
      return updated;
    });
    return updated;
  }, []);

  const commitOutlineEdit = useCallback((edit: OutlineEditCommit) => {
    const current = astRef.current;
    if (!current || current !== edit.sourceAst) return null;
    const preview = applyOutlineEdit(current, edit);
    if (!preview) return null;
    astRef.current = preview;
    setAstState((prev) => {
      if (!prev || prev !== edit.sourceAst) {
        if (prev) astRef.current = prev;
        return prev;
      }
      manuscriptRevision.current++;
      astRef.current = preview;
      return preview;
    });
    return preview;
  }, []);

  const resetToOriginal = useCallback(() => {
    if (original) {
      manuscriptRevision.current++;
      astRef.current = original;
      setAstState(original);
    }
  }, [original]);

  const dirty = useMemo(() => !sameAst(ast, original), [ast, original]);

  const value: StudioState = {
    mode,
    ast,
    original,
    options,
    report,
    busy,
    error,
    setMode,
    setOptions,
    setAst,
    loadAst,
    captureQuickImport,
    beginStudioImport,
    captureQuickBuild,
    captureStudioBuild,
    setReport,
    setBusy,
    setError,
    updateBlockText,
    updateChapterTitle,
    commitOutlineEdit,
    commitDraftBlockBatch,
    resetToOriginal,
    dirty,
  };

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStudio(): StudioState {
  const v = useContext(Ctx);
  if (!v) throw new Error('useStudio 必须在 <StudioProvider> 内使用');
  return v;
}
