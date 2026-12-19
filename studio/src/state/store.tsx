// 全局状态（React Context）：工作台视图、语言、书稿 AST、构建选项、锻造流水线、四层校对队列。
import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import type {
  BookAst,
  BuildOptions,
  BuildReportDto,
  PreflightReport,
  ProofLevelName,
  ProofPatchDto,
  ProofreadOptions,
} from '../types';
import { translate, type I18nKey, type Lang } from '../i18n';
import { api } from '../ipc';
import { anchorOf, pulseStatusBar, shootSightline, triggerCameraSweep } from '../components/fx';
import { charIndex } from '../core/text';

export type ViewName = 'overview' | 'layout' | 'cover' | 'proofread' | 'preflight' | 'assets' | 'settings';

export type Vars = Record<string, string | number>;

export interface Toast {
  id: number;
  msg: string;
  accent: string;
}

export interface ForgeState {
  open: boolean;
  title: string;
  pct: number;
  logs: string[];
}

export interface LayoutTokens {
  chapterIdx: number;
  /** `html` = 与导出一致的 Reflowable HTML 同源预览。 */
  device: 'kindle' | 'ipad' | 'iphone' | 'print' | 'html';
  fontSize: number;
  fontFamily: 'serif' | 'kaiti' | 'sans' | 'mono';
  lineHeight: number;
  indent: number;
  verticalRL: boolean;
}

/** 校对队列条目（由真实 ProofPatchDto 映射）。 */
export type ProofTag = 'format' | 'cleanup' | 'correction';
export type ProofStatus = 'Proposed' | 'Approved' | 'Rejected';

export interface ProofItem {
  id: number;
  ch: string;
  from: string;
  /** `null` 表示剥离格式标记（strip 补丁无替换文本）。 */
  to: string | null;
  tag: ProofTag;
  layer: ProofLevelName;
  conf: number;
  status: ProofStatus;
  note: string;
  /** 所在块的完整原文与命中点的 UTF-16 下标（-1 表示失配，展示时回退到首次出现）。 */
  src: string;
  at: number;
  patch: ProofPatchDto;
}

/** 状态栏左侧的可本地化提示（随语言切换重算）。 */
export interface StatusNote {
  key: I18nKey;
  vars?: Vars;
}

export const DEFAULT_OPTIONS: BuildOptions = {
  preset: 'classic',
  category: 'novel',
  template: null,
  formats: ['epub', 'pdf'],
  base_font_size: 15,
  vertical: false,
  enable_ruby: true,
  enable_bilingual: false,
  palette: 1,
  art_direction: '仙侠',
  cost_tier: 'L1',
  commercial: false,
  allow_noncommercial: false,
  emit_artwork: true,
  out_dir: 'AutoBookForge',
  colophon: true,
  title_page: null,
  channel: null,
  sample_chapters: null,
};

export const DEFAULT_LAYOUT: LayoutTokens = {
  chapterIdx: 0,
  device: 'ipad',
  fontSize: 15,
  fontFamily: 'serif',
  lineHeight: 1.72,
  indent: 2,
  verticalRL: false,
};

export const DEFAULT_PROOF: ProofreadOptions = {
  levels: 'L1,L2',
  terms: [],
  protect: ['code', 'ascii_table'],
  enable_l4: false,
};

const LANG_KEY = 'abf.lang';
const IMPORT_HINT_MS = 400;

/** 默认中文；仅在用户显式切换过英文时沿用其选择。 */
function initialLang(): Lang {
  try {
    return localStorage.getItem(LANG_KEY) === 'en' ? 'en' : 'zh';
  } catch {
    return 'zh';
  }
}

const SNIPPET_CONTEXT = 6;
const SNIPPET_MAX = 28;

function clip(s: string): string {
  const chars = Array.from(s);
  return chars.length <= SNIPPET_MAX ? s : `${chars.slice(0, SNIPPET_MAX).join('')}…`;
}

/** 以命中点为中心截取上下文片段，返回 [原文片段, 改后片段]。 */
function snippets(text: string, at: number, original: string, replacement: string): [string, string] {
  const start = text.startsWith(original, at) ? at : text.indexOf(original);
  if (start < 0) return [clip(original), clip(replacement)];
  const end = start + original.length;
  const left = text.slice(Math.max(0, start - SNIPPET_CONTEXT), start);
  const right = text.slice(end, end + SNIPPET_CONTEXT);
  const head = start - SNIPPET_CONTEXT > 0 ? '…' : '';
  const tail = end + SNIPPET_CONTEXT < text.length ? '…' : '';
  return [clip(`${head}${left}${original}${right}${tail}`), clip(`${head}${left}${replacement}${right}${tail}`)];
}

function toItem(p: ProofPatchDto, ast: BookAst): ProofItem {
  const block = ast.chapters[p.chapter_index]?.blocks[p.block_index];
  const src = block?.text ?? p.original;
  const at = block ? charIndex(block.text, p.block_start) : -1;
  const replacement = p.replacement ?? '';
  const [from, to] = snippets(src, at, p.original, replacement);
  return {
    id: p.id,
    ch: ast.chapters[p.chapter_index]?.title ?? `Ch.${p.chapter_index + 1}`,
    from,
    to: replacement ? to : null,
    tag: p.kind === 'strip' ? 'format' : p.level === 'L1' ? 'cleanup' : 'correction',
    layer: p.level,
    conf: Math.round(p.confidence * 100),
    status: 'Proposed',
    note: p.reason,
    src,
    at,
    patch: p,
  };
}

export interface StudioState {
  view: ViewName;
  /** 切换视图；`sourceEl` 为跳转发起元素，会向目标导航按钮射出视线激光。 */
  setView: (v: ViewName, sourceEl?: Element | null) => void;
  lang: Lang;
  setLang: (l: Lang) => void;
  t: (key: I18nKey, vars?: Vars) => string;
  ast: BookAst | null;
  original: BookAst | null;
  options: BuildOptions;
  report: BuildReportDto | null;
  busy: boolean;
  error: string | null;
  layout: LayoutTokens;
  setLayout: (patch: Partial<LayoutTokens>) => void;
  setOptions: (patch: Partial<BuildOptions>) => void;
  setAst: (ast: BookAst) => void;
  loadAst: (ast: BookAst) => void;
  /** 经 IPC 摄取书稿并载入（文件 / 内置示例 / 拖放共用）；失败时提示并返回 null。 */
  importBook: (load: () => Promise<BookAst>, label: string) => Promise<BookAst | null>;
  setReport: (r: BuildReportDto | null) => void;
  setBusy: (b: boolean) => void;
  setError: (e: string | null) => void;
  resetToOriginal: () => void;
  dirty: boolean;
  toasts: Toast[];
  toast: (msg: string, accent?: string) => void;
  dismissToast: (id: number) => void;
  forge: ForgeState;
  openForge: (title?: string) => void;
  stepForge: (pct: number, log: string) => void;
  closeForge: () => void;
  /** 真实构建流水线：锻造弹窗 + build_from_ast + 报告与状态栏。 */
  build: (title?: string) => Promise<void>;
  /** 四层校对队列（真实引擎补丁，进视图自动运行）。 */
  proof: ProofItem[];
  proofLayer: ProofLevelName;
  proofScanned: { scanned: number; protected: number } | null;
  proofSelectedId: number | null;
  setProofLayer: (l: ProofLevelName) => void;
  setProofSelectedId: (id: number | null) => void;
  runProofread: () => Promise<void>;
  /** 校对引擎设置（层级 / 保护区域），由「项目配置」编辑。 */
  proofOpts: ProofreadOptions;
  setProofOpts: (patch: Partial<ProofreadOptions>) => void;
  decidePatch: (item: ProofItem, status: 'Approved' | 'Rejected') => Promise<void>;
  acceptL12: () => Promise<void>;
  /** 出版前体检报告（画布运行，上下文栏与导航徽标消费）。 */
  pfReport: PreflightReport | null;
  setPfReport: (r: PreflightReport | null) => void;
  /** 按当前 AST 与构建选项重跑体检。 */
  runPreflight: () => Promise<void>;
  /** 状态栏左侧提示；为空时回落到书稿 / 空闲文案。 */
  statusNote: StatusNote | null;
  setStatusNote: (note: StatusNote | null) => void;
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

let toastSeq = 1;

export function StudioProvider({ children }: { children: ReactNode }) {
  const [view, setViewState] = useState<ViewName>('overview');
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [ast, setAstState] = useState<BookAst | null>(null);
  const [original, setOriginal] = useState<BookAst | null>(null);
  const [options, setOptionsState] = useState<BuildOptions>(DEFAULT_OPTIONS);
  const [report, setReport] = useState<BuildReportDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [layout, setLayoutState] = useState<LayoutTokens>(DEFAULT_LAYOUT);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [forge, setForge] = useState<ForgeState>({ open: false, title: '', pct: 0, logs: [] });
  const [proof, setProof] = useState<ProofItem[]>([]);
  const [proofLayer, setProofLayer] = useState<ProofLevelName>('L2');
  const [proofScanned, setProofScanned] = useState<{ scanned: number; protected: number } | null>(null);
  const [proofSelectedId, setProofSelectedId] = useState<number | null>(null);
  const [proofOpts, setProofOptsState] = useState<ProofreadOptions>(DEFAULT_PROOF);
  const [pfReport, setPfReport] = useState<PreflightReport | null>(null);
  const [statusNote, setStatusNote] = useState<StatusNote | null>(null);
  const viewRef = useRef<ViewName>('overview');
  const layoutRef = useRef(layout);

  // 消失动画由 <ToastItem> 负责：到点后先淡出再调用 dismissToast。
  const toast = useCallback((msg: string, accent = '#12B76A') => {
    const id = toastSeq++;
    setToasts((prev) => [...prev.slice(-4), { id, msg, accent }]);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((x) => x.id !== id));
  }, []);

  const t = useCallback((key: I18nKey, vars?: Vars) => translate(lang, key, vars), [lang]);

  const setLang = useCallback(
    (l: Lang) => {
      setLangState(l);
      try {
        localStorage.setItem(LANG_KEY, l);
      } catch {
        // 存储不可用时仅保持会话内切换。
      }
      // 提示语跟随目标语言，而不是切换前的当前语言。
      toast(translate(l, 'shell_lang_toast'), '#111113');
    },
    [toast],
  );

  const setView = useCallback((v: ViewName, sourceEl?: Element | null) => {
    const from = sourceEl ? anchorOf(sourceEl) : null;
    if (v !== viewRef.current) triggerCameraSweep();
    viewRef.current = v;
    setViewState(v);
    if (from) {
      requestAnimationFrame(() => shootSightline(from, document.querySelector(`.nav-btn[data-view="${v}"]`)));
    }
  }, []);

  const setOptions = useCallback((patch: Partial<BuildOptions>) => {
    setOptionsState((o) => ({ ...o, ...patch }));
  }, []);

  const setLayout = useCallback((patch: Partial<LayoutTokens>) => {
    const next = { ...layoutRef.current, ...patch };
    layoutRef.current = next;
    setLayoutState(next);
    // 令牌（非章节）变化 → 状态栏同步当前排版参数。
    if (Object.keys(patch).some((k) => k !== 'chapterIdx')) {
      setStatusNote({
        key: 'shell_status_tokens',
        vars: {
          size: next.fontSize,
          lh: next.lineHeight,
          indent: next.indent,
          dir: next.verticalRL ? 'vertical-rl' : 'horizontal-tb',
        },
      });
      pulseStatusBar();
    }
  }, []);

  const setAst = useCallback((next: BookAst) => {
    setAstState(recompute(next));
  }, []);

  const loadAst = useCallback((next: BookAst) => {
    const n = recompute(next);
    setAstState(n);
    setOriginal(n);
    setReport(null);
    setError(null);
  }, []);

  const resetToOriginal = useCallback(() => {
    if (original) setAstState(original);
  }, [original]);

  const importBook = useCallback(
    async (load: () => Promise<BookAst>, label: string) => {
      setBusy(true);
      // 瞬时完成的导入不弹「解析中」，仅在超过 400ms 时才提示。
      const hint = window.setTimeout(() => toast(t('toast_importing'), '#F79009'), IMPORT_HINT_MS);
      try {
        const book = await load();
        loadAst(book);
        toast(`${t('toast_import_done')} · ${label}`, '#12B76A');
        return book;
      } catch (e) {
        toast(t('toast_import_fail', { msg: (e as Error).message }), '#F04438');
        return null;
      } finally {
        window.clearTimeout(hint);
        setBusy(false);
      }
    },
    [loadAst, t, toast],
  );

  const dirty = useMemo(() => !sameAst(ast, original), [ast, original]);

  const openForge = useCallback(
    (title?: string) => {
      setForge({ open: true, title: title ?? t('shell_forge_title'), pct: 0, logs: [] });
    },
    [t],
  );

  const stepForge = useCallback((pct: number, log: string) => {
    setForge((f) => ({ ...f, pct, logs: [...f.logs, log] }));
  }, []);

  const closeForge = useCallback(() => {
    setForge((f) => ({ ...f, open: false }));
  }, []);

  const build = useCallback(
    async (title?: string) => {
      if (!ast) return;
      setBusy(true);
      openForge(title);
      stepForge(18, `[ingest] Book IR AST: ${ast.chapters.length} chapters / ${ast.total_blocks} blocks…`);
      stepForge(42, `[layout] Safe CSS subset + tokens (${options.preset})…`);
      try {
        const r = await api.buildFromAst(ast, options);
        stepForge(74, '[export] EPUB 3.3 + Typst/PDF pipeline…');
        stepForge(
          100,
          `[done] ✓ ${r.epub ?? ''}${r.pdf ? ` + ${r.pdf}` : ''} — ${r.chapters}ch · ${r.elapsed_ms}ms · cache=${r.cache_hit ? 'hit' : 'miss'}`,
        );
        setReport(r);
        const note: StatusNote = { key: 'toast_forge_done', vars: { ch: r.chapters, ms: r.elapsed_ms } };
        setStatusNote(note);
        pulseStatusBar();
        toast(t(note.key, note.vars), '#12B76A');
      } catch (e) {
        stepForge(100, `[error] ${(e as Error).message}`);
        toast(t('toast_forge_fail', { msg: (e as Error).message }), '#F04438');
      } finally {
        setBusy(false);
      }
    },
    [ast, options, openForge, stepForge, t, toast],
  );

  const setProofOpts = useCallback((patch: Partial<ProofreadOptions>) => {
    setProofOptsState((o) => ({ ...o, ...patch }));
  }, []);

  const runProofread = useCallback(async () => {
    if (!ast) return;
    try {
      const dto = await api.proofreadText(ast, proofOpts);
      const mapped = dto.patches.map((p) => toItem(p, ast));
      setProof(mapped);
      setProofScanned({ scanned: dto.scanned_bytes, protected: dto.protected_bytes });
      setProofSelectedId(mapped[0]?.id ?? null);
    } catch (e) {
      toast(t('toast_proof_fail', { msg: (e as Error).message }), '#F04438');
    }
  }, [ast, proofOpts, t, toast]);

  const runPreflight = useCallback(async () => {
    if (!ast) return;
    try {
      setPfReport(await api.preflight(ast, options));
    } catch (e) {
      toast(t('toast_pf_fail', { msg: (e as Error).message }), '#F04438');
    }
  }, [ast, options, t, toast]);

  const applyPatches = useCallback(
    async (patches: ProofItem[]) => {
      if (!ast || patches.length === 0) return null;
      const res = await api.applyProofPatches(
        ast,
        patches.map((x) => ({
          chapter_index: x.patch.chapter_index,
          block_index: x.patch.block_index,
          block_start: x.patch.block_start,
          original: x.patch.original,
          replacement: x.patch.replacement,
        })),
      );
      if (res.applied > 0) setAst(res.ast);
      return res;
    },
    [ast, setAst],
  );

  const decidePatch = useCallback(
    async (item: ProofItem, status: 'Approved' | 'Rejected') => {
      if (status === 'Approved') {
        try {
          const res = await applyPatches([item]);
          if (res && res.skipped > 0) {
            toast(t('toast_apply_partial', { applied: res.applied, skipped: res.skipped }), '#F79009');
          }
        } catch (e) {
          toast(t('toast_apply_fail', { msg: (e as Error).message }), '#F04438');
          return;
        }
      }
      setProof((prev) => prev.map((x) => (x.id === item.id ? { ...x, status } : x)));
      toast(t(status === 'Approved' ? 'toast_approved' : 'toast_rejected', { ch: item.ch }), status === 'Approved' ? '#12B76A' : '#F04438');
      // 印章动画（0.9s）播放过半后，再前进到下一条待审补丁。
      const next = proof.find((x) => x.status === 'Proposed' && x.id !== item.id);
      setTimeout(() => setProofSelectedId((cur) => (cur === item.id && next ? next.id : cur)), 650);
    },
    [applyPatches, proof, t, toast],
  );

  const acceptL12 = useCallback(async () => {
    const l12 = proof.filter((x) => (x.layer === 'L1' || x.layer === 'L2') && x.status === 'Proposed');
    if (l12.length === 0) return;
    try {
      const res = await applyPatches(l12);
      const done = new Set(l12.map((x) => x.id));
      setProof((prev) => prev.map((x) => (done.has(x.id) ? { ...x, status: 'Approved' as const } : x)));
      toast(t('toast_batch', { n: res?.applied ?? 0 }), '#12B76A');
    } catch (e) {
      toast(t('toast_batch_fail', { msg: (e as Error).message }), '#F04438');
    }
  }, [proof, applyPatches, t, toast]);

  const value: StudioState = {
    view,
    setView,
    lang,
    setLang,
    t,
    ast,
    original,
    options,
    report,
    busy,
    error,
    layout,
    setLayout,
    setOptions,
    setAst,
    loadAst,
    importBook,
    setReport,
    setBusy,
    setError,
    resetToOriginal,
    dirty,
    toasts,
    toast,
    dismissToast,
    forge,
    openForge,
    stepForge,
    closeForge,
    build,
    proof,
    proofLayer,
    proofScanned,
    proofSelectedId,
    setProofLayer,
    setProofSelectedId,
    runProofread,
    proofOpts,
    setProofOpts,
    decidePatch,
    acceptL12,
    pfReport,
    setPfReport,
    runPreflight,
    statusNote,
    setStatusNote,
  };

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStudio(): StudioState {
  const v = useContext(Ctx);
  if (!v) throw new Error('useStudio 必须在 <StudioProvider> 内使用');
  return v;
}
