// 精校 / 修复 / 检索替换的前端副本：与 crates/abf-studio-core/src/editing.rs 同语义。
// 供浏览器 mock 与 vitest 复用（Tauri 环境下走真实 Rust 引擎，不经过这里）。
import type {
  ApplyPatchesResult,
  AutoFixResult,
  BookAst,
  BuildOptions,
  PatchApplyInput,
  PreflightReport,
  ProofPatchDto,
  ProofreadDto,
  ProofreadOptions,
  SearchMatch,
  SearchReport,
  SearchRequest,
} from '../types';
import { computePreflight } from './preflight';
import { validateChapterSet } from './searchChapterScope';
import { byteLength, byteOffset, charIndex } from './text';

const HALF_TO_FULL: Record<string, string> = {
  ',': '，', ';': '；', ':': '：', '!': '！', '?': '？', '(': '（', ')': '）',
};

const IDIOMS: Record<string, string> = {
  迫不急待: '迫不及待',
  按耐不住: '按捺不住',
  一如继往: '一如既往',
  甘败下风: '甘拜下风',
  谈笑风声: '谈笑风生',
  委屈求全: '委曲求全',
  人情事故: '人情世故',
  饮鸩止渴: '饮鸩止渴',
};

function isCjk(c: string): boolean {
  const n = c.codePointAt(0) ?? 0;
  return (n >= 0x3400 && n <= 0x4dbf) || (n >= 0x4e00 && n <= 0x9fff) || (n >= 0xf900 && n <= 0xfaff);
}

function nextId(list: ProofPatchDto[]): number {
  return list.reduce((m, p) => Math.max(m, p.id), 0) + 1;
}

/** 前端精校副本：L1 零宽剥离 + L2 词典/标点规范，映射到块坐标。 */
export function mockProofread(ast: BookAst, options: ProofreadOptions): ProofreadDto {
  const levels = options.levels.split(',').map((s) => s.trim().toUpperCase());
  const patches: ProofPatchDto[] = [];
  let scanned = 0;

  ast.chapters.forEach((ch, chapter_index) => {
    ch.blocks.forEach((b, block_index) => {
      scanned += byteLength(b.text);
      // 诗行组并入受保护区：不产出任何改写补丁（与引擎 protect_regions 行为一致）。
      if (b.kind === 'verse') return;
      const chars = Array.from(b.text);

      // L1：零宽字符剥离。
      if (levels.includes('L1')) {
        for (let i = 0; i < b.text.length; i++) {
          const c = b.text[i];
          if (c === '\u200b' || c === '\ufeff') {
            patches.push({
              id: nextId(patches),
              chapter_index,
              block_index,
              block_start: byteOffset(b.text, i),
              original: c,
              replacement: '',
              kind: 'strip',
              level: 'L1',
              reason: 'L1 清洗：零宽字符（不可见污染）',
              confidence: 0.99,
              actionable: true,
            });
          }
        }
      }

      // L2：词典成语错字。
      if (levels.includes('L2')) {
        for (const [wrong, right] of Object.entries(IDIOMS)) {
          if (wrong === right) continue;
          const idx = b.text.indexOf(wrong);
          if (idx >= 0) {
            patches.push({
              id: nextId(patches),
              chapter_index,
              block_index,
              block_start: byteOffset(b.text, idx),
              original: wrong,
              replacement: right,
              kind: 'review',
              level: 'L2',
              reason: '成语/固定搭配错字（词典）',
              confidence: 0.95,
              actionable: true,
            });
          }
        }

        // L2：CJK 语境半角标点 → 全角。
        let utf16 = 0;
        for (let i = 0; i < chars.length; i++) {
          const prev = chars[i - 1];
          const c = chars[i];
          if (HALF_TO_FULL[c] && (isCjk(prev ?? '') || (chars[i + 1] && isCjk(chars[i + 1])))) {
            patches.push({
              id: nextId(patches),
              chapter_index,
              block_index,
              block_start: byteOffset(b.text, utf16),
              original: c,
              replacement: HALF_TO_FULL[c],
              kind: 'review',
              level: 'L2',
              reason: '标点规范：CJK 语境半角标点（建议全角）',
              confidence: 0.9,
              actionable: true,
            });
          }
          utf16 += c.length;
        }

        // L2：重复标点（，， → ，）。
        const dup = b.text.match(/([，。！？；])\1+/);
        if (dup && dup.index !== undefined) {
          patches.push({
            id: nextId(patches),
            chapter_index,
            block_index,
            block_start: byteOffset(b.text, dup.index),
            original: dup[0],
            replacement: dup[1],
            kind: 'review',
            level: 'L2',
            reason: '重复标点',
            confidence: 0.97,
            actionable: true,
          });
        }
      }
    });
  });

  const protected_bytes = options.protect.length > 0 ? Math.floor(scanned * 0.08) : 0;
  return {
    patches,
    total: patches.length,
    scanned_bytes: scanned,
    protected_bytes,
  };
}

/**
 * Validates all source spans against the untouched snapshot, then applies
 * disjoint patches back-to-front as a single candidate transaction.
 */
export function mockApplyPatches(ast: BookAst, patches: PatchApplyInput[]): ApplyPatchesResult {
  const sorted = [...patches].sort(
    (a, b) =>
      b.chapter_index - a.chapter_index ||
      b.block_index - a.block_index ||
      b.block_start - a.block_start,
  );
  const plan: { patch: PatchApplyInput; start: number; end: number }[] = [];
  const hold = (detail: string): ApplyPatchesResult => ({
    ast: JSON.parse(JSON.stringify(ast)), applied: 0, skipped: patches.length, details: [detail],
  });
  for (const p of sorted) {
    const location = p.chapter_index + ':' + p.block_index;
    const block = ast.chapters[p.chapter_index]?.blocks[p.block_index];
    if (!block || !p.original || !Number.isSafeInteger(p.block_start) || p.block_start < 0) {
      return hold('Stale patch at ' + location);
    }
    const start = charIndex(block.text, p.block_start);
    const end = start + p.original.length;
    if (byteOffset(block.text, start) !== p.block_start || !block.text.startsWith(p.original, start) ||
        /[\uDC00-\uDFFF]/.test(block.text.charAt(end))) {
      return hold('Stale patch at ' + location);
    }
    const prior = plan[plan.length - 1];
    if (prior?.patch.chapter_index === p.chapter_index && prior.patch.block_index === p.block_index && end > prior.start) {
      return hold('Overlapping patches at ' + location);
    }
    plan.push({ patch: p, start, end });
  }
  const next: BookAst = JSON.parse(JSON.stringify(ast));
  for (const { patch, start, end } of plan) {
    const block = next.chapters[patch.chapter_index].blocks[patch.block_index];
    block.text = block.text.slice(0, start) + (patch.replacement ?? '') + block.text.slice(end);
  }
  return { ast: next, applied: plan.length, skipped: 0, details: [] };
}

/** 体检低风险项一键自动修复（半角标点归一）+ 复检。 */
export function mockAutoFix(ast: BookAst, options: BuildOptions): AutoFixResult {
  const next: BookAst = JSON.parse(JSON.stringify(ast));
  let applied = 0;
  let skipped = 0;
  const details: string[] = [];
  next.chapters.forEach((ch, ci) => {
    ch.blocks.forEach((b, bi) => {
      const chars = Array.from(b.text);
      const hasCjk = chars.some(isCjk);
      if (!hasCjk) return;
      let changed = false;
      for (let i = 0; i < chars.length; i++) {
        const full = HALF_TO_FULL[chars[i]];
        if (full) {
          chars[i] = full;
          changed = true;
          applied++;
        }
      }
      if (changed) {
        b.text = chars.join('');
        details.push(`HalfwidthPunct: normalize_punct（第 ${ci + 1} 章第 ${bi + 1} 块）`);
      }
    });
  });
  if (applied === 0) skipped = 0;
  const report: PreflightReport = computePreflight(next, options);
  return { ast: next, applied, skipped, details, report };
}

/** 全文检索替换（字符索引坐标 + 上下文预览）。 */
export function mockSearchReplace(ast: BookAst, req: SearchRequest): SearchReport {
  const chapterSet = req.scope_chapter_ids === undefined ? null : validateChapterSet(ast, req.scope_chapter_ids);
  if (req.scope_chapter_ids !== undefined && (!chapterSet || req.scope_chapter != null)) {
    return { error: 'select 1–100 unique chapters in current manuscript order', matches: [], total: 0, truncated: false, replaced_blocks: 0 };
  }
  if (!req.query) return { matches: [], total: 0, truncated: false, replaced_blocks: 0 };
  const next: BookAst = JSON.parse(JSON.stringify(ast));
  const matches: SearchMatch[] = [];
  const MAX = 500;
  const CONTEXT = 20;
  let truncated = false;
  let total = 0;
  let replaced_blocks = 0;

  let re: RegExp | null = null;
  if (req.regex) {
    try {
      re = new RegExp(req.query, req.case_insensitive ? 'giu' : 'gu');
    } catch (error) {
      return { error: error instanceof Error ? error.message : String(error), matches: [], total: 0, truncated: false, replaced_blocks: 0 };
    }
  }
  const needle = req.case_insensitive ? req.query.toLowerCase() : req.query;

  const hold = (reason: NonNullable<SearchReport['replacement_hold']>): SearchReport => ({
    replacement_hold: reason,
    matches: reason === 'match_limit' ? matches : [],
    total: reason === 'match_limit' ? MAX + 1 : 0,
    truncated: reason === 'match_limit',
    replaced_blocks: 0,
  });

  for (const [ci, ch] of next.chapters.entries()) {
    if (chapterSet && !chapterSet.has(ci)) continue;
    if (req.scope_chapter != null && ci !== req.scope_chapter) continue;
    for (const [bi, b] of ch.blocks.entries()) {
      if (!b.text || !['paragraph', 'quote', 'heading'].includes(b.kind)) continue;
      const ranges: Array<[number, number]> = [];
      if (re) {
        re.lastIndex = 0;
        let m: RegExpExecArray | null;
        while ((m = re.exec(b.text)) !== null) {
          if (req.replace && m[0].length === 0) return hold('zero_width_match');
          ranges.push([m.index, m.index + m[0].length]);
          if (req.replace && total + ranges.length > MAX) break;
          if (m[0].length === 0) re.lastIndex += (b.text.codePointAt(m.index) ?? 0) > 0xffff ? 2 : 1;
        }
      } else {
        const hay = req.case_insensitive ? b.text.toLowerCase() : b.text;
        let from = 0;
        for (;;) {
          const pos = hay.indexOf(needle, from);
          if (pos < 0) break;
          ranges.push([pos, pos + needle.length]);
          if (req.replace && total + ranges.length > MAX) break;
          from = pos + Math.max(1, needle.length);
        }
      }
      if (ranges.length === 0) continue;
      total += ranges.length;

      const chars = Array.from(b.text);
      for (const [rs, re_] of ranges) {
        const cs = Array.from(b.text.slice(0, rs)).length;
        const ce = Array.from(b.text.slice(0, re_)).length;
        if (matches.length < MAX) {
          matches.push({
            chapter_index: ci,
            block_index: bi,
            start: cs,
            end: ce,
            before: chars.slice(Math.max(0, cs - CONTEXT), cs).join(''),
            text: chars.slice(cs, ce).join(''),
            after: chars.slice(ce, ce + CONTEXT).join(''),
            block_kind: b.kind,
          });
        } else {
          if (req.replace) return hold('match_limit');
          truncated = true;
        }
      }

      if (req.replace) {
        let out = '';
        let last = 0;
        for (const [rs, re_] of ranges) {
          out += b.text.slice(last, rs);
          out += req.replacement;
          last = re_;
        }
        out += b.text.slice(last);
        if (re) out = b.text.replace(re, req.replacement);
        if (out !== b.text) {
          b.text = out;
          replaced_blocks++;
        }
      }
    }
  }

  return {
    matches,
    total,
    truncated,
    ast: req.replace ? next : undefined,
    replaced_blocks,
  };
}

/** 与导出同源的打印 HTML（浏览器 demo 的简化版）。 */
export function mockPreviewHtml(ast: BookAst, options: BuildOptions): string {
  const presets: Record<string, { serif: boolean; lh: number }> = {
    simple: { serif: false, lh: 1.68 },
    literary: { serif: true, lh: 1.82 },
    business: { serif: false, lh: 1.56 },
    classic: { serif: true, lh: 1.92 },
  };
  const p = presets[options.preset] ?? presets.simple;
  const family = p.serif ? "'Noto Serif SC', serif" : "'Noto Sans SC', sans-serif";
  const body = ast.chapters
    .map(
      (ch) =>
        `<section class="abf-chapter"><h2>${escapeHtml(ch.title)}</h2>` +
        ch.blocks
          .map((b) => {
            if (b.kind === 'heading') return `<h3>${escapeHtml(b.text)}</h3>`;
            if (b.kind === 'quote') return `<blockquote>${escapeHtml(b.text)}</blockquote>`;
            if (b.kind === 'separator') return `<p class="sep">＊　＊　＊</p>`;
            if (b.kind === 'verse') {
              const lines = b.text.split('\n').map((l) => escapeHtml(l)).join('<br/>');
              return `<p class="abf-verse">${lines}</p>`;
            }
            if (b.kind === 'dialogue') return `<p class="abf-dialogue">${escapeHtml(b.text)}</p>`;
            if (b.kind === 'stage_direction') return `<p class="abf-stage-direction">${escapeHtml(b.text)}</p>`;
            if (b.kind === 'exercise') return `<div class="abf-exercise">${escapeHtml(b.text)}</div>`;
            if (b.kind === 'knowledge') return `<div class="abf-knowledge">${escapeHtml(b.text)}</div>`;
            if (b.kind === 'sidebar') return `<aside class="abf-sidebar">${escapeHtml(b.text)}</aside>`;
            const tr = b.translation ? `<span class="abf-translation">${escapeHtml(b.translation)}</span>` : '';
            return `<p>${escapeHtml(b.text)}${tr}</p>`;
          })
          .join('') +
        `</section>`,
    )
    .join('\n');
  return `<!DOCTYPE html>
<html lang="${ast.language ?? 'zh-CN'}">
<head><meta charset="utf-8"><title>${escapeHtml(ast.title)}</title>
<style>
body{font-family:${family};line-height:${p.lh};max-width:640px;margin:0 auto;padding:24px;color:#222;}
.abf-chapter h2{border-bottom:1px solid #ccc;padding-bottom:.3em;}
blockquote{border-left:3px solid #999;margin-left:0;padding-left:1em;color:#555;}
p{text-indent:2em;margin:.4em 0;}
p.sep{text-indent:0;text-align:center;color:#888;}
p.abf-verse{text-indent:0;text-align:center;line-height:1.9;margin:.8em 0;}
p.abf-dialogue{text-indent:0;margin:.3em 0 .3em 1.5em;}
p.abf-stage-direction{text-indent:0;text-align:center;color:#777;font-style:italic;}
div.abf-exercise,div.abf-knowledge{text-indent:0;border-left:3px solid #c0392b;padding:.4em .7em;margin:.6em 0;break-inside:avoid;}
aside.abf-sidebar{text-indent:0;color:#666;font-size:.9em;border-left:2px solid #bbb;padding-left:.6em;margin:.5em 0 .5em 1em;}
.abf-translation{display:block;color:#666;font-size:.92em;margin-top:.2em;}
</style></head>
<body class="${options.preset}">
<h1>${escapeHtml(ast.title)}</h1>
${ast.author ? `<p class="author" style="text-align:center;">${escapeHtml(ast.author)}</p>` : ''}
${body}
</body></html>`;
}

function escapeHtml(s: string): string {
  return s.replace(/[<>&'"]/g, (m) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', "'": '&apos;', '"': '&quot;' })[m] as string);
}
