// 全局状态（React Context）：模式、AST、构建选项、构建报告。
// AST 编辑操作以不可变方式更新，保留 originalAst 快照供 Diff 审校对比。
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from 'react';
import type { BookAst, BuildOptions, BuildReportDto, StudioMode } from '../types';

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
  setReport: (r: BuildReportDto | null) => void;
  setBusy: (b: boolean) => void;
  setError: (e: string | null) => void;
  /** 更新某章某块的正文。 */
  updateBlockText: (chapterId: string, blockIndex: number, text: string) => void;
  /** 更新章标题。 */
  updateChapterTitle: (chapterId: string, title: string) => void;
  /** 丢弃编辑，回到原文快照。 */
  resetToOriginal: () => void;
  /** 是否有未保存的编辑。 */
  dirty: boolean;
}

const Ctx = createContext<StudioState | null>(null);

function recompute(ast: BookAst): BookAst {
  const total_blocks = ast.chapters.reduce((s, c) => s + c.blocks.length, 0);
  const word_count = ast.chapters.reduce(
    (s, c) => s + c.blocks.reduce((w, b) => w + Array.from(b.text).length, 0),
    0,
  );
  return { ...ast, total_blocks, word_count };
}

function sameAst(a: BookAst | null, b: BookAst | null): boolean {
  if (!a || !b) return a === b;
  return JSON.stringify(a) === JSON.stringify(b);
}

export function StudioProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<StudioMode>('quick');
  const currentMode = useRef<StudioMode>('quick');
  const manuscriptRevision = useRef(0);
  const [ast, setAstState] = useState<BookAst | null>(null);
  const [original, setOriginal] = useState<BookAst | null>(null);
  const [options, setOptionsState] = useState<BuildOptions>(DEFAULT_OPTIONS);
  const [report, setReport] = useState<BuildReportDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const setMode = useCallback((next: StudioMode) => {
    if (currentMode.current !== next) manuscriptRevision.current++;
    currentMode.current = next;
    setModeState(next);
  }, []);

  const captureQuickImport = useCallback(() => {
    const revision = manuscriptRevision.current;
    return () => currentMode.current === 'quick' && manuscriptRevision.current === revision;
  }, []);

  const setOptions = useCallback((patch: Partial<BuildOptions>) => {
    setOptionsState((o) => ({ ...o, ...patch }));
  }, []);

  const setAst = useCallback((next: BookAst) => {
    manuscriptRevision.current++;
    setAstState(recompute(next));
  }, []);

  const loadAst = useCallback((next: BookAst) => {
    manuscriptRevision.current++;
    const n = recompute(next);
    setAstState(n);
    setOriginal(n);
    setReport(null);
    setError(null);
  }, []);

  const updateBlockText = useCallback((chapterId: string, blockIndex: number, text: string) => {
    manuscriptRevision.current++;
    setAstState((prev) => {
      if (!prev) return prev;
      const chapters = prev.chapters.map((c) =>
        c.id === chapterId
          ? {
              ...c,
              blocks: c.blocks.map((b, i) => (i === blockIndex ? { ...b, text } : b)),
              word_count: 0,
            }
          : c,
      );
      return recompute({ ...prev, chapters });
    });
  }, []);

  const updateChapterTitle = useCallback((chapterId: string, title: string) => {
    manuscriptRevision.current++;
    setAstState((prev) =>
      prev ? { ...prev, chapters: prev.chapters.map((c) => (c.id === chapterId ? { ...c, title } : c)) } : prev,
    );
  }, []);

  const resetToOriginal = useCallback(() => {
    if (original) {
      manuscriptRevision.current++;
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
    setReport,
    setBusy,
    setError,
    updateBlockText,
    updateChapterTitle,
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
