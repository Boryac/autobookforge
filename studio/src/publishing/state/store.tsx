// 全局状态（React Context）：工作台视图、语言、书稿 AST、构建选项、锻造流水线、四层校对队列。
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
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
import { api, isTauri } from '../ipc';
import { anchorOf, pulseStatusBar, shootSightline, triggerCameraSweep } from '../components/fx';
import { byteOffset, charIndex } from '../core/text';
import type { EntityFocus } from '../core/entities';
import { applyMetadata, metadataRevision, METADATA_HISTORY_LIMIT, type MetadataDraft, type MetadataRevision } from '../core/metadata';

import { validProofTerms } from '../core/proofTerms';

export function supportsLocalExportFormats(formats: readonly string[]): boolean {
  return formats.length >= 1 && formats.length <= 2 && new Set(formats).size === formats.length
    && formats.every(format => format === 'epub' || format === 'pdf');
}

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
  sourceChapterId?: string;
  at: number;
  patch: ProofPatchDto;
}

/** 状态栏左侧的可本地化提示（随语言切换重算）。 */
export interface StatusNote {
  key: I18nKey;
  vars?: Vars;
}

export const DEFAULT_OPTIONS: BuildOptions = {
  local_quality: true,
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
  const start = at >= 0 && text.startsWith(original, at) ? at : -1;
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
  const index = block ? charIndex(block.text, p.block_start) : -1;
  const at = block && byteOffset(block.text, index) === p.block_start ? index : -1;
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
    sourceChapterId: block ? ast.chapters[p.chapter_index]?.id : undefined,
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
  currentExportReport: BuildReportDto | null;
  busy: boolean;
  error: string | null;
  layout: LayoutTokens;
  entityFocus: EntityFocus | null;
  setEntityFocus: (focus: EntityFocus | null) => void;
  setLayout: (patch: Partial<LayoutTokens>) => void;
  setOptions: (patch: Partial<BuildOptions>) => void;
  setAst: (ast: BookAst) => void;
  loadAst: (ast: BookAst) => void;
  captureImportWorkspace: (draft: BookAst | null, options: BuildOptions) => () => boolean;
  metadataHistory: readonly MetadataRevision[];
  applyDraftMetadata: (source: BookAst, draft: MetadataDraft) => boolean;
  /** 经 IPC 摄取书稿并载入（文件 / 内置示例 / 拖放共用）；失败时提示并返回 null。 */
  importBook: (load: () => Promise<BookAst>, label: string) => Promise<BookAst | null>;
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
  buildCheckedDraft: (title?: string) => Promise<void>;
  fixPreflightDraft: () => Promise<void>;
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
  setProofTerms: (source: BookAst, expected: readonly string[], terms: string[]) => boolean;
  decidePatch: (item: ProofItem, status: 'Approved' | 'Rejected') => Promise<boolean>;
  acceptL12: () => Promise<void>;
  /** 出版前体检报告（画布运行，上下文栏与导航徽标消费）。 */
  pfReport: PreflightReport | null;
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

// Native conversion can reformat AST metadata as it bridges the IR. Apply
// only the explicit text changes to the exact draft, never its reconstructed
// metadata, volumes, structural annotations, IDs, or original baseline.
function mergePreflightRepair(source: BookAst, repaired: BookAst): BookAst | null {
  if (source.chapters.length !== repaired.chapters.length) return null;
  const chapters = [...source.chapters];
  let changed = false;
  for (const [index, before] of source.chapters.entries()) {
    const after = repaired.chapters[index];
    if (!after || before.id !== after.id || before.blocks.length !== after.blocks.length) return null;
    const blocks = [...before.blocks];
    let chapterChanged = false;
    for (const [offset, block] of before.blocks.entries()) {
      const updated = after.blocks[offset];
      if (!updated || block.kind !== updated.kind || block.level !== updated.level) return null;
      if (block.text !== updated.text) {
        blocks[offset] = { ...block, text: updated.text };
        chapterChanged = true;
      }
    }
    if (chapterChanged) {
      chapters[index] = { ...before, blocks,
        word_count: blocks.reduce((count, block) => count + Array.from(block.text).length, 0) };
      changed = true;
    }
  }
  return changed ? { ...source, chapters } : source;
}

let toastSeq = 1;

export function StudioProvider({ children }: { children: ReactNode }) {
  const [view, setViewState] = useState<ViewName>('overview');
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [ast, setAstState] = useState<BookAst | null>(null);
  const currentAst = useRef<BookAst | null>(null);
  const currentOptions = useRef<BuildOptions>(DEFAULT_OPTIONS);
  const preflightEpoch = useRef(0);
  const preflightRequest = useRef(0);
  const preflightAction = useRef(false);
  const proofGeneration = useRef(0);
  const proofApplying = useRef(false);
  const [metadataHistory, setMetadataHistory] = useState<readonly MetadataRevision[]>([]);
  const [original, setOriginal] = useState<BookAst | null>(null);
  const [options, setOptionsState] = useState<BuildOptions>(DEFAULT_OPTIONS);
  const exportImportEpoch = useRef(0);
  const [exportRecord, setExportRecord] = useState<{ ast: BookAst; options: BuildOptions; report: BuildReportDto } | null>(null);
  const report = exportRecord?.report ?? null;
  const currentExportReport = exportRecord && exportRecord.ast === ast && exportRecord.options === options ? exportRecord.report : null;
  const [busy, setBusyState] = useState(false);
  const busyNow = useRef(false);
  const [error, setError] = useState<string | null>(null);
  const [layout, setLayoutState] = useState<LayoutTokens>(DEFAULT_LAYOUT);
  const [entityFocus, setEntityFocus] = useState<EntityFocus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [forge, setForge] = useState<ForgeState>({ open: false, title: '', pct: 0, logs: [] });
  const [proof, setProof] = useState<ProofItem[]>([]);
  const [proofLayer, setProofLayer] = useState<ProofLevelName>('L2');
  const [proofScanned, setProofScanned] = useState<{ scanned: number; protected: number } | null>(null);
  const [proofSelectedId, setProofSelectedId] = useState<number | null>(null);
  const [proofOpts, setProofOptsState] = useState<ProofreadOptions>(DEFAULT_PROOF);
  const currentProofOpts = useRef(proofOpts);
  const [pfReport, setPfReport] = useState<PreflightReport | null>(null);
  const [statusNote, setStatusNote] = useState<StatusNote | null>(null);
  const viewRef = useRef<ViewName>('overview');
  const viewRevision = useRef(0);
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

  const invalidatePreflight = useCallback(() => {
    ++preflightEpoch.current;
    ++preflightRequest.current;
    setPfReport(null);
  }, []);
  // Unmount must also invalidate pending confirmation before native rendering.
  useEffect(() => () => { ++preflightEpoch.current; ++preflightRequest.current; }, []);

  const setBusy = useCallback((next: boolean) => {
    busyNow.current = next;
    setBusyState(next);
  }, []);

  const snapshotIsCurrent = useCallback((draft: BookAst, opts: BuildOptions, epoch: number) =>
    currentAst.current === draft && currentOptions.current === opts && preflightEpoch.current === epoch, []);
  const stalePreflight = useCallback(() => toast(lang === 'en'
    ? 'The draft, export options or view changed. Run the check again; no changes were made.'
    : '草稿、导出选项或视图已变化。没有应用修改，请重新检查。', '#F79009'), [lang, toast]);

  const setView = useCallback((v: ViewName, sourceEl?: Element | null) => {
    const from = sourceEl ? anchorOf(sourceEl) : null;
    if (v !== viewRef.current) {
      ++viewRevision.current;
      if (viewRef.current === 'preflight') ++preflightEpoch.current;
      triggerCameraSweep();
    }
    viewRef.current = v;
    setViewState(v);
    if (from) {
      requestAnimationFrame(() => shootSightline(from, document.querySelector(`.nav-btn[data-view="${v}"]`)));
    }
  }, []);

  const setOptions = useCallback((patch: Partial<BuildOptions>) => {
    const next = { ...currentOptions.current, ...patch };
    currentOptions.current = next;
    invalidatePreflight();
    setOptionsState(next);
  }, [invalidatePreflight]);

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
    currentAst.current = recompute(next);
    invalidatePreflight();
    setAstState(currentAst.current);
  }, [invalidatePreflight]);

  const applyDraftMetadata = useCallback((source: BookAst, draft: MetadataDraft) => {
    if (source !== ast) return false;
    const next = applyMetadata(source, draft);
    const revision = metadataRevision(source, next);
    if (!revision) return false;
    setAst(next);
    setMetadataHistory(history => [revision, ...history].slice(0, METADATA_HISTORY_LIMIT));
    return true;
  }, [ast, setAst]);

  const loadAst = useCallback((next: BookAst) => {
    setMetadataHistory([]);
    const n = recompute(next);
    currentAst.current = n;
    if (currentProofOpts.current.terms.length) {
      const reset = { ...currentProofOpts.current, terms: [] };
      currentProofOpts.current = reset;
      setProofOptsState(reset);
    }
    invalidatePreflight();
    ++proofGeneration.current;
    setProof([]);
    setProofScanned(null);
    setProofSelectedId(null);
    setAstState(n);
    setOriginal(n);
    setEntityFocus(null);
    if (currentOptions.current.epub_volume_toc || currentOptions.current.pdf_book_endnotes) {
      setOptions({ epub_volume_toc: false, pdf_book_endnotes: false });
    }
    ++exportImportEpoch.current;
    setExportRecord(null);
    setError(null);
  }, [invalidatePreflight, setOptions]);

  // Read live host state, not a render closure: another import or edit can
  // replace the workspace before React publishes the next context value.
  const captureImportWorkspace = useCallback((draft: BookAst | null, opts: BuildOptions) => {
    const source = exportImportEpoch.current;
    const draftRevision = preflightEpoch.current;
    const navigation = viewRevision.current;
    return () => currentAst.current === draft && currentOptions.current === opts && !busyNow.current
      && exportImportEpoch.current === source && preflightEpoch.current === draftRevision
      && viewRevision.current === navigation;
  }, []);

  const resetToOriginal = useCallback(() => {
    if (original) {
      currentAst.current = original;
      invalidatePreflight();
      ++proofGeneration.current;
      setProof([]);
      setProofScanned(null);
      setProofSelectedId(null);
      setAstState(original);
      setMetadataHistory([]);
    }
  }, [original, invalidatePreflight]);

  const importBook = useCallback(
    async (load: () => Promise<BookAst>, label: string) => {
      if (busyNow.current) return null;
      const epoch = ++preflightEpoch.current;
      const navigation = viewRevision.current;
      const current = () => preflightEpoch.current === epoch && viewRevision.current === navigation;
      setBusy(true);
      // 瞬时完成的导入不弹「解析中」，仅在超过 400ms 时才提示。
      const hint = window.setTimeout(() => toast(t('toast_importing'), '#F79009'), IMPORT_HINT_MS);
      try {
        const book = await load();
        if (!current()) return null;
        loadAst(book);
        toast(`${t('toast_import_done')} · ${label}`, '#12B76A');
        return book;
      } catch (e) {
        if (current()) toast(t('toast_import_fail', { msg: (e as Error).message }), '#F04438');
        return null;
      } finally {
        window.clearTimeout(hint);
        setBusy(false);
      }
    },
    [loadAst, setBusy, t, toast],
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

  const exportSnapshot = useCallback(
    async (ast: BookAst, options: BuildOptions, title?: string) => {
      const importEpoch = exportImportEpoch.current;
      openForge(title);
      stepForge(18, `[ingest] Book IR AST: ${ast.chapters.length} chapters / ${ast.total_blocks} blocks…`);
      stepForge(42, `[layout] Safe CSS subset + tokens (${options.preset})…`);
      try {
        const r = await api.buildFromAst(ast, options);
        stepForge(74, '[export] EPUB 3.3 + Typst/PDF pipeline…');
        if (r.local_quality) {
          stepForge(88, t('export_offline_summary', { n: r.local_quality.normalization_count, warnings: r.local_quality.preflight_warning_count }));
        }
        stepForge(
          100,
          `[done] ✓ ${r.epub ?? ''}${r.pdf ? ` + ${r.pdf}` : ''} — ${r.chapters}ch · ${r.elapsed_ms}ms · cache=${r.cache_hit ? 'hit' : 'miss'}`,
        );
        // A real completed export remains historical within this import. It cannot
        // populate a different manuscript loaded while that export was running.
        if (importEpoch === exportImportEpoch.current) setExportRecord({ ast, options, report: r });
        const note: StatusNote = { key: 'toast_forge_done', vars: { ch: r.chapters, ms: r.elapsed_ms } };
        setStatusNote(note);
        pulseStatusBar();
        toast(t(note.key, note.vars), '#12B76A');
      } catch (e) {
        stepForge(100, `[error] ${(e as Error).message}`);
        toast(t('toast_forge_fail', { msg: (e as Error).message }), '#F04438');
      }
    },
    [openForge, stepForge, t, toast],
  );

  const buildCheckedDraft = useCallback(async (title?: string) => {
    const draft = currentAst.current;
    const opts = currentOptions.current;
    const epoch = preflightEpoch.current;
    if (!draft || !isTauri() || busyNow.current || preflightAction.current) return;
    if (proofApplying.current) {
      toast(lang === 'en' ? 'Wait for the approved proofreading change, then try again.'
        : '请等待已接受的校对修改完成后重试。', '#F79009');
      return;
    }
    if (!supportsLocalExportFormats(opts.formats)) {
      toast(t('pre_local_formats_hold'), '#F79009');
      return;
    }
    preflightAction.current = true;
    setBusy(true);
    try {
      const checked = await api.preflight(draft, opts);
      if (!snapshotIsCurrent(draft, opts, epoch)) {
        stalePreflight();
        return;
      }
      ++preflightRequest.current;
      setPfReport(checked);
      if (!checked.ready || checked.summary.errors !== 0 ||
          (opts.formats.includes('pdf') && opts.pdf_book_endnotes && !checked.pdf_typst_on_path)) {
        toast(lang === 'en' ? 'Export stopped: this draft did not pass preflight.' : '当前草稿未通过预检，未导出。', '#F79009');
        return;
      }
      await exportSnapshot(draft, opts, title);
    } catch (e) {
      if (snapshotIsCurrent(draft, opts, epoch)) toast(t('toast_pf_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      preflightAction.current = false;
      setBusy(false);
    }
  }, [exportSnapshot, lang, setBusy, snapshotIsCurrent, stalePreflight, t, toast]);

  const fixPreflightDraft = useCallback(async () => {
    const draft = currentAst.current;
    const opts = currentOptions.current;
    const epoch = preflightEpoch.current;
    if (!draft || busyNow.current || preflightAction.current) return;
    if (proofApplying.current) {
      toast(lang === 'en' ? 'Wait for the approved proofreading change, then try again.'
        : '请等待已接受的校对修改完成后重试。', '#F79009');
      return;
    }
    preflightAction.current = true;
    try {
      const result = await api.preflightAutoFix(draft, opts);
      if (!snapshotIsCurrent(draft, opts, epoch)) {
        stalePreflight();
        return;
      }
      const repaired = result.skipped === 0 ? mergePreflightRepair(draft, result.ast) : null;
      if (!repaired || (result.applied === 0 && repaired !== draft)) {
        toast(lang === 'en' ? 'No changes applied: the repair was incomplete or changed document structure.'
          : '没有应用修改：修复不完整，或返回的文档结构有变化。', '#F79009');
        return;
      }
      if (repaired !== draft) setAst(repaired);
      toast(t(repaired !== draft ? 'toast_pf_fixed' : 'toast_pf_nothing', { n: result.applied }), '#12B76A');
    } catch (e) {
      if (snapshotIsCurrent(draft, opts, epoch)) toast(t('toast_fix_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      preflightAction.current = false;
    }
  }, [lang, setAst, snapshotIsCurrent, stalePreflight, t, toast]);

  const setProofOpts = useCallback((patch: Partial<ProofreadOptions>) => {
    const next = { ...currentProofOpts.current, ...patch };
    currentProofOpts.current = next;
    setProofOptsState(next);
  }, []);

  const setProofTerms = useCallback((source: BookAst, expected: readonly string[], terms: string[]) => {
    if (currentAst.current !== source || currentProofOpts.current.terms !== expected || busyNow.current || !validProofTerms(terms)) return false;
    setProofOpts({ terms: terms.slice() });
    return true;
  }, [setProofOpts]);

  const runProofread = useCallback(async () => {
    if (!ast || currentAst.current !== ast || currentProofOpts.current !== proofOpts) return;
    const generation = ++proofGeneration.current;
    const isCurrent = () => currentAst.current === ast && currentProofOpts.current === proofOpts && proofGeneration.current === generation;
    try {
      const dto = await api.proofreadText(ast, proofOpts);
      if (!isCurrent()) return;
      const mapped = dto.patches.map((p) => toItem(p, ast));
      ++proofGeneration.current;
      setProof(mapped);
      setProofScanned({ scanned: dto.scanned_bytes, protected: dto.protected_bytes });
      setProofSelectedId(mapped[0]?.id ?? null);
    } catch (e) {
      if (isCurrent()) toast(t('toast_proof_fail', { msg: (e as Error).message }), '#F04438');
    }
  }, [ast, proofOpts, t, toast]);

  const runPreflight = useCallback(async () => {
    if (!ast || currentAst.current !== ast || currentOptions.current !== options) return;
    const epoch = preflightEpoch.current;
    const request = ++preflightRequest.current;
    const currentRequest = () => preflightRequest.current === request && snapshotIsCurrent(ast, options, epoch);
    try {
      const checked = await api.preflight(ast, options);
      if (currentRequest()) setPfReport(checked);
    } catch (e) {
      if (currentRequest()) toast(t('toast_pf_fail', { msg: (e as Error).message }), '#F04438');
    }
  }, [ast, options, snapshotIsCurrent, t, toast]);

  const applyPatches = useCallback(async (patches: ProofItem[]) => {
    if (!ast || currentAst.current !== ast || patches.length === 0 || proofApplying.current) return false;
    if (busyNow.current || preflightAction.current) {
      toast(lang === 'en' ? 'Wait for the current export or preflight repair, then apply the proofreading changes again.'
        : '请等待当前导出或预检修复完成后，再应用校对修改。', '#F79009');
      return false;
    }
    const generation = proofGeneration.current;
    const warn = () => toast(lang === 'en'
      ? 'No patches applied. The draft or source anchors changed. Rescan before applying again.'
      : '未应用补丁。草稿或原文位置已变化，请重新校对后再应用。', '#F79009');
    if (patches.some(item => {
      const chapter = ast.chapters[item.patch.chapter_index];
      const block = chapter?.blocks[item.patch.block_index];
      return !item.sourceChapterId || chapter?.id !== item.sourceChapterId || block?.text !== item.src;
    })) {
      warn();
      return false;
    }
    proofApplying.current = true;
    try {
      const res = await api.applyProofPatches(ast, patches.map(({ patch }) => ({
        chapter_index: patch.chapter_index,
        block_index: patch.block_index,
        block_start: patch.block_start,
        original: patch.original,
        replacement: patch.replacement,
      })));
      if (currentAst.current !== ast || proofGeneration.current !== generation ||
          res.applied !== patches.length || res.skipped !== 0) {
        warn();
        return false;
      }
      setAst(res.ast);
      return true;
    } finally {
      proofApplying.current = false;
    }
  }, [ast, setAst, toast, lang]);

  const decidePatch = useCallback(
    async (item: ProofItem, status: 'Approved' | 'Rejected') => {
      if (!proof.includes(item) || item.status !== 'Proposed' || proofApplying.current) return false;
      if (status === 'Approved') {
        try {
          if (!await applyPatches([item])) return false;
        } catch (e) {
          toast(t('toast_apply_fail', { msg: (e as Error).message }), '#F04438');
          return false;
        }
      }
      setProof(prev => prev.map(x => x === item ? { ...x, status } : x));
      toast(t(status === 'Approved' ? 'toast_approved' : 'toast_rejected', { ch: item.ch }), status === 'Approved' ? '#12B76A' : '#F04438');
      const next = proof.find(x => x.status === 'Proposed' && x !== item);
      const generation = proofGeneration.current;
      setTimeout(() => {
        if (proofGeneration.current === generation) setProofSelectedId(cur => cur === item.id && next ? next.id : cur);
      }, 650);
      return true;
    },
    [applyPatches, proof, t, toast],
  );

  const acceptL12 = useCallback(async () => {
    const l12 = proof.filter(x => (x.layer === 'L1' || x.layer === 'L2') && x.status === 'Proposed');
    if (l12.length === 0) return;
    try {
      if (!await applyPatches(l12)) return;
      const done = new Set(l12);
      setProof(prev => prev.map(x => done.has(x) ? { ...x, status: 'Approved' as const } : x));
      toast(t('toast_batch', { n: l12.length }), '#12B76A');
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
    currentExportReport,
    busy,
    error,
    layout,
    entityFocus,
    setEntityFocus,
    setLayout,
    setOptions,
    setAst,
    loadAst,
    captureImportWorkspace,
    metadataHistory,
    applyDraftMetadata,
    importBook,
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
    build: buildCheckedDraft,
    buildCheckedDraft,
    fixPreflightDraft,
    proof,
    proofLayer,
    proofScanned,
    proofSelectedId,
    setProofLayer,
    setProofSelectedId,
    runProofread,
    proofOpts,
    setProofOpts,
    setProofTerms,
    decidePatch,
    acceptL12,
    pfReport,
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
