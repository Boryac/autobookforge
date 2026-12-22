// IPC 桥接：Tauri 运行时走 @tauri-apps/api invoke，否则回退 mock.ts，保证浏览器可跑。
import { BUILTIN_SAMPLE } from './samples';
import type {
  AssetsReportDto,
  BlockDto,
  BookAst,
  BuildOptions,
  BuildReportDto,
  DiffPart,
  PreflightReport,
  VisualPreviewDto,
} from './types';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const { mockInvoke } = await import('./mock');
  return mockInvoke<T>(cmd, args);
}

async function ingestBook(source: string | { sampleId: string }): Promise<BookAst> {
  if (typeof source === 'string') return call<BookAst>('ingest_book', { path: source });
  if (isTauri()) return call<BookAst>('ingest_builtin_sample', { sampleId: source.sampleId });
  if (source.sampleId !== BUILTIN_SAMPLE.source.sampleId) throw new Error('未知的内置示例稿件');
  const { default: sample } = await import('../src-tauri/samples/river-notebook.json');
  return structuredClone(sample as BookAst);
}

export const api = {
  /** 摄取文件为可编辑 AST。 */
  ingestBook,

  /** Quick Mode：直接由文件构建。 */
  buildFromInput: (input: string, options: BuildOptions) => call<BuildReportDto>('build_from_input', { input, options }),

  /** Studio Mode：由编辑后的 AST 重新构建。 */
  buildFromAst: (ast: BookAst, options: BuildOptions) => call<BuildReportDto>('build_from_ast', { ast, options }),
  renderPreviewHtml: (ast: BookAst, options: BuildOptions) => call<string>('render_preview_html', { ast, options }),

  /** 三级视觉成本路由 + 许可红线。 */
  planAssets: (tier: string, chapters: number, commercial: boolean) =>
    call<AssetsReportDto>('plan_assets', { tier, chapters, commercial }),

  /** 封面 / 卷首 / 章头 SVG。 */
  visualPreview: (title: string, genre: string | null, palette: number) =>
    call<VisualPreviewDto>('visual_preview', { title, genre, palette }),

  /** 出版前体检。 */
  preflight: (ast: BookAst, options: BuildOptions) => call<PreflightReport>('preflight', { ast, options }),

  /** 字符级 diff。 */
  diffText: (original: string, revised: string) => call<DiffPart[]>('diff_text', { original, revised }),
};

export type { BlockDto };
