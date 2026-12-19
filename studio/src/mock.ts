// 浏览器内 mock 服务：无 Tauri 运行时（纯前端 demo / vitest）下模拟 IPC 命令。
// 与 src/ipc.ts 的契约一致；复杂逻辑复用 core/diff 与 core/preflight。
import type {
  AssetsReportDto,
  BookAst,
  BuildOptions,
  BuildReportDto,
  ChapterDto,
  VisualPreviewDto,
} from './types';
import { diffText } from './core/diff';
import { computePreflight } from './core/preflight';
import { mockApplyPatches, mockAutoFix, mockPreviewHtml, mockProofread, mockSearchReplace } from './core/editing';

const SAMPLE_TITLE = '山海异闻录';
const SAMPLE_AUTHOR = '青梧';

function chapters(): ChapterDto[] {
  return [
    {
      id: 'ch01',
      title: '第一章 · 山雨',
      blocks: [
        { kind: 'heading', level: 1, text: '第一章 · 山雨' },
        { kind: 'paragraph', text: '山雨欲来,风满楼。少年立在断崖之上,衣袂被狂风撕扯得猎猎作响。' },
        { kind: 'paragraph', text: '远处的云海翻涌如沸,隐约有巨影在其中穿行,那是传说中镇压了千年的异兽。' },
        { kind: 'quote', text: '「山中有异,勿近。」族老的告诫犹在耳畔。' },
      ],
      word_count: 96,
    },
    {
      id: 'ch02',
      title: '第二章 · 古卷',
      blocks: [
        { kind: 'heading', level: 1, text: '第二章 · 古卷' },
        { kind: 'paragraph', text: '藏经阁深处，一盏残灯摇曳。泛黄的古卷在少年指尖缓缓展开，墨迹如新。' },
        { kind: 'paragraph', text: '卷首绘着九座连绵的山脉，山下压着一行小字，笔力遒劲，却因年岁久远而模糊难辨。' },
        { kind: 'separator', text: '＊　＊　＊' },
        { kind: 'paragraph', text: '他屏住呼吸，一字一顿地辨认，额头沁出细密的汗珠。' },
      ],
      word_count: 112,
    },
    {
      id: 'ch03',
      title: '第三章 · 入山',
      blocks: [
        { kind: 'heading', level: 1, text: '第三章 · 入山' },
        { kind: 'paragraph', text: '晨雾未散，少年背起行囊，沿着青石小径一步步走向深山。' },
        { kind: 'paragraph', text: '路旁的野草沾满露水，打湿了他的裤脚，凉意顺着脚踝一路攀爬。' },
      ],
      word_count: 64,
    },
  ];
}

export function sampleBook(path?: string): BookAst {
  const isEpub = !!path && path.toLowerCase().endsWith('.epub');
  const chs = chapters();
  const totalBlocks = chs.reduce((s, c) => s + c.blocks.length, 0);
  const totalWords = chs.reduce((s, c) => s + c.word_count, 0);
  return {
    title: SAMPLE_TITLE,
    author: SAMPLE_AUTHOR,
    language: 'zh-CN',
    chapters: chs,
    total_blocks: totalBlocks,
    word_count: totalWords,
    source_kind: isEpub ? 'epub' : 'txt',
    source_encoding: isEpub ? undefined : 'UTF-8',
    encoding_confidence: isEpub ? undefined : 0.99,
  };
}

function paletteColors(palette: number): { bg: string; fg: string; accent: string } {
  const sets = [
    { bg: '#1f2933', fg: '#f5f0e6', accent: '#c9a227' },
    { bg: '#33415c', fg: '#e8eaf2', accent: '#7fa6d9' },
    { bg: '#3d2c2e', fg: '#f3e7d3', accent: '#c46b4b' },
    { bg: '#243b2c', fg: '#e9f0e4', accent: '#8fbf7f' },
    { bg: '#12100e', fg: '#e6ddd0', accent: '#b8925a' },
    { bg: '#2b2b33', fg: '#e9e9f0', accent: '#9a8fd6' },
  ];
  return sets[palette % sets.length];
}

function coverSvg(title: string, palette: number): string {
  const c = paletteColors(palette);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="2560" viewBox="0 0 1600 2560" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1600" height="2560" fill="${c.bg}"/>` +
    `<rect x="120" y="120" width="1360" height="2320" fill="none" stroke="${c.accent}" stroke-width="6"/>` +
    `<text x="800" y="1180" fill="${c.fg}" font-size="150" font-family="'Noto Serif SC',serif" text-anchor="middle">${escapeXml(title)}</text>` +
    `<line x1="520" y1="1300" x2="1080" y2="1300" stroke="${c.accent}" stroke-width="4"/>` +
    `<text x="800" y="1420" fill="${c.accent}" font-size="64" font-family="'Noto Serif SC',serif" text-anchor="middle">AutoBookForge</text>` +
    `</svg>`
  );
}

function bannerSvg(text: string, palette: number): string {
  const c = paletteColors(palette);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="240" viewBox="0 0 1200 240" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1200" height="240" fill="${c.bg}"/>` +
    `<line x1="80" y1="120" x2="400" y2="120" stroke="${c.accent}" stroke-width="3"/>` +
    `<text x="600" y="140" fill="${c.fg}" font-size="72" font-family="'Noto Serif SC',serif" text-anchor="middle">${escapeXml(text)}</text>` +
    `<line x1="800" y1="120" x2="1120" y2="120" stroke="${c.accent}" stroke-width="3"/>` +
    `</svg>`
  );
}

function openingSvg(title: string, palette: number): string {
  const c = paletteColors(palette);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1600" viewBox="0 0 1200 1600" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1200" height="1600" fill="${c.bg}"/>` +
    `<circle cx="600" cy="700" r="360" fill="none" stroke="${c.accent}" stroke-width="6"/>` +
    `<text x="600" y="740" fill="${c.fg}" font-size="110" font-family="'Noto Serif SC',serif" text-anchor="middle">${escapeXml(title)}</text>` +
    `</svg>`
  );
}

function escapeXml(s: string): string {
  return s.replace(/[<>&'"]/g, (m) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', "'": '&apos;', '"': '&quot;' }[m] as string));
}

export async function mockInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  switch (cmd) {
    case 'ingest_book':
      return sampleBook(args.path as string) as unknown as T;

    case 'build_from_input':
    case 'build_from_ast': {
      const opts = args.options as BuildOptions;
      const ast = cmd === 'build_from_ast' ? (args.ast as BookAst) : sampleBook(args.input as string);
      return fakeReport(ast, opts) as unknown as T;
    }

    case 'plan_assets':
      return fakeAssets(args.tier as string, args.chapters as number, args.commercial as boolean) as unknown as T;

    case 'visual_preview': {
      const title = (args.title as string) || SAMPLE_TITLE;
      const palette = (args.palette as number) ?? 0;
      const c = paletteColors(palette);
      const preview: VisualPreviewDto = {
        sheet: {
          name: 'deterministic-serif',
          background: c.bg,
          foreground: c.fg,
          accent: c.accent,
          display_family: "'Noto Serif SC',serif",
          body_family: "'Noto Serif SC',serif",
          motif: 'landscape',
          line_weight: 1.0,
          density: 0.4,
        },
        cover_svg: coverSvg(title, palette),
        volume_opening_svg: openingSvg(title, palette),
        chapter_banner_svg: bannerSvg('第一章', palette),
      };
      return preview as unknown as T;
    }

    case 'preflight':
      return computePreflight(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'diff_text':
      return diffText(args.original as string, args.revised as string) as unknown as T;

    case 'render_preview_html':
      return mockPreviewHtml(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'proofread_text':
      return mockProofread(args.ast as BookAst, args.options as import('./types').ProofreadOptions) as unknown as T;

    case 'apply_proof_patches':
      return mockApplyPatches(args.ast as BookAst, args.patches as import('./types').PatchApplyInput[]) as unknown as T;

    case 'preflight_auto_fix':
      return mockAutoFix(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'search_replace':
      return mockSearchReplace(args.ast as BookAst, args.request as import('./types').SearchRequest) as unknown as T;

    default:
      throw new Error(`未知 mock 命令：${cmd}`);
  }
}

function fakeReport(ast: BookAst, opts: BuildOptions): BuildReportDto {
  const slug = ast.title.replace(/[\\/:*?"<>|]/g, '_') || '未命名';
  const epub = opts.formats.includes('epub') ? `${opts.out_dir}/${slug}.epub` : undefined;
  const pdf = opts.formats.includes('pdf') ? `${opts.out_dir}/${slug}.pdf` : undefined;
  return {
    book_title: ast.title,
    chapters: ast.chapters.length,
    blocks: ast.total_blocks,
    cache_hit: false,
    changed_chapters: ast.chapters.length,
    cover: opts.emit_artwork ? `${opts.out_dir}/cover.svg` : undefined,
    artworks: opts.emit_artwork
      ? [
          `${opts.out_dir}/volume-opening.svg`,
          ...ast.chapters.map((_, i) => `${opts.out_dir}/banner-${String(i + 1).padStart(3, '0')}.svg`),
          `${opts.out_dir}/divider-1.svg`,
          `${opts.out_dir}/endpiece-1.svg`,
        ]
      : [],
    cost_tier: opts.cost_tier,
    estimated_cost_micros: opts.cost_tier === 'L2' ? 120000 : 0,
    epub,
    pdf,
    elapsed_ms: 74,
  };
}

function fakeAssets(tier: string, chapters: number, commercial: boolean): AssetsReportDto {
  const slots = ['cover', 'volume-opening', 'chapter-banner', 'scene-divider', 'endpiece'];
  const perSlotCost = tier === 'L2' ? 24000 : 0;
  const plans = slots.map((slot) => ({
    slot,
    mode: tier === 'L0' ? 'procedural' : tier === 'L1' ? 'curated' : 'ai',
    est_cost_micros: perSlotCost,
  }));
  const museum = [
    { id: 'met.ink-landscape', title: '水墨山水', provider: 'Met', license: 'CC0', tags: ['山水', '水墨'] },
    { id: 'met.bamboo', title: '墨竹', provider: 'Met', license: 'CC0', tags: ['植物'] },
    { id: 'artic.moon-night', title: '月夜', provider: 'ArtIC', license: 'CC0', tags: ['夜景'] },
    { id: 'smithsonian.floral', title: '花卉纹样', provider: 'Smithsonian', license: 'CC0', tags: ['花卉'] },
    { id: 'rijks.wave', title: '巨浪', provider: 'Rijks', license: 'CC0', tags: ['水波'] },
    { id: 'met.geometry', title: '几何纹', provider: 'Met', license: 'CC0', tags: ['几何'] },
  ];
  return {
    tier,
    notes: tier === 'L0' ? '全程序化，零外部依赖' : tier === 'L1' ? 'CC0 典藏优先，成本为零' : 'AI 生成，成本最高',
    total_cost_micros: perSlotCost * slots.length * Math.max(1, Math.ceil(chapters / 10)),
    plans,
    allowed: commercial ? 4 : 7,
    isolated: commercial ? 3 : 0,
    isolated_ids: commercial ? ['font.kaiti-hand', 'vec.han-border'] : [],
    museum,
    curated_count: 6,
  };
}
