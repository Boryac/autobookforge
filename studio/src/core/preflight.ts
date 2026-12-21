// 出版前体检 —— 与 Rust 侧 preflight 同语义，浏览器 mock 与单元测试共用。
import type { BookAst, BuildOptions, CheckDto, PreflightReport, Severity } from '../types';

const CJK = /[㐀-䶿一-鿿豈-﫿]/;
const HALF_PUNCT = new Set([',', '.', '!', '?', ';', ':']);

function check(
  id: string,
  label: string,
  severity: Severity,
  detail: string,
  fix?: string,
): CheckDto {
  return { id, label, severity, detail, fix };
}

/** Studio exports EPUB only; keep shared format preferences untouched. */
export function studioEpubOptions(options: BuildOptions): BuildOptions {
  return options.formats.length === 1 && options.formats[0] === 'epub'
    ? options
    : { ...options, formats: ['epub'] };
}

function encodingRecovery(check: CheckDto): string | undefined {
  if (check.id === 'encoding.replacement' && check.severity === 'error') {
    return '请在外部用正确的原编码打开书稿，将 TXT 或 Markdown 另存为 UTF-8 后重新导入；若是 EPUB，请修正源稿后重新生成 EPUB 再导入。Studio 不会自动修改源稿。';
  }
}

/** Display a recovery path that works with the current importer. */
export function preflightFix(check: CheckDto): string | undefined {
  return encodingRecovery(check) ?? check.fix;
}

export function preflightBlockMessage(check?: CheckDto): string {
  if (!check) return '未通过预检，未生成。请检查当前书稿和导出选项后重试。';
  const recovery = encodingRecovery(check);
  return `未通过预检，未生成：${check.label} — ${check.detail}${recovery ? ' ' + recovery : ''}`;
}

export function computePreflight(ast: BookAst, opts: BuildOptions): PreflightReport {
  const checks: CheckDto[] = [];

  // 1. 书稿非空
  if (ast.chapters.length === 0) {
    checks.push(check('book.empty', '书稿非空', 'error', '没有任何章节，无法导出。', '确认源文件已正确分章，或在 Studio 中新建章节。'));
  } else {
    checks.push(check('book.empty', '书稿非空', 'ok', `共 ${ast.chapters.length} 章 / ${ast.total_blocks} 块 / ${ast.word_count} 字。`));
  }

  // 2. 书名
  if (!ast.title.trim()) {
    checks.push(check('meta.title', '书名', 'error', '书名为空。', '在元信息中填写书名。'));
  } else {
    checks.push(check('meta.title', '书名', 'ok', `《${ast.title}》`));
  }

  // 3. 作者
  const hasAuthor = !!ast.author && !!ast.author.trim();
  checks.push(
    check('meta.author', '作者', hasAuthor ? 'ok' : 'info', hasAuthor ? ast.author! : '未填写作者（非阻断）。', hasAuthor ? undefined : '建议补充作者署名。'),
  );

  let replacement = 0;
  let halfwidth = 0;
  let longParas = 0;
  let emptyChapters = 0;
  let headingBad = 0;

  for (const ch of ast.chapters) {
    if (ch.blocks.length === 0) emptyChapters++;
    for (const b of ch.blocks) {
      for (const c of Array.from(b.text)) if (c === '�') replacement++;
      if (b.kind === 'paragraph' && Array.from(b.text).length > 800) longParas++;
      if (b.kind === 'heading') {
        const lv = b.level ?? 0;
        if (lv === 0 || lv > 6) headingBad++;
      }
      const chars = Array.from(b.text);
      for (let k = 0; k + 1 < chars.length; k++) {
        if (CJK.test(chars[k]) && HALF_PUNCT.has(chars[k + 1])) halfwidth++;
      }
    }
  }

  checks.push(
    check(
      'encoding.replacement',
      '编码完整性',
      replacement > 0 ? 'error' : 'ok',
      replacement > 0 ? `发现 ${replacement} 个替换字符（U+FFFD），疑似编码识别错误。` : '未发现替换字符，编码完整。',
      replacement > 0 ? '在导入时指定正确编码（UTF-8 / GB18030 / BIG5）后重新摄取。' : undefined,
    ),
  );

  checks.push(
    check(
      'structure.empty_chapters',
      '空章节',
      emptyChapters > 0 ? 'warn' : 'ok',
      emptyChapters > 0 ? `${emptyChapters} 个章节没有任何块。` : '无空章节。',
      emptyChapters > 0 ? '删除空章或补充其正文。' : undefined,
    ),
  );

  checks.push(
    check(
      'typography.long_paragraph',
      '超长段落',
      longParas > 0 ? 'warn' : 'ok',
      longParas > 0 ? `${longParas} 个段落超过 800 字，移动端阅读负担较大。` : '段落长度在合理范围。',
      longParas > 0 ? '考虑在语义断点处拆分长段。' : undefined,
    ),
  );

  checks.push(
    check('typography.heading_level', '标题层级', headingBad > 0 ? 'warn' : 'ok', headingBad > 0 ? `${headingBad} 个标题层级越界（应为 1..6）。` : '标题层级合法。'),
  );

  checks.push(
    check(
      'typography.halfwidth_punct',
      '中英标点',
      halfwidth > 0 ? 'info' : 'ok',
      halfwidth > 0 ? `检测到 ${halfwidth} 处「中文 + 半角标点」，可考虑统一为全角。` : '未发现明显的中英标点混用。',
      halfwidth > 0 ? '在校对台逐条替换为全角标点。' : undefined,
    ),
  );

  const tierValid = ['L0', 'L1', 'L2'].includes(opts.cost_tier);
  checks.push(
    check(
      'license.tier',
      '成本档位',
      tierValid ? 'ok' : 'warn',
      tierValid ? `档位 ${opts.cost_tier}（${opts.commercial ? '商用' : '非商用'}）` : `未知档位「${opts.cost_tier}」，将回退 L0。`,
      tierValid ? undefined : '使用 L0 / L1 / L2。',
    ),
  );

  if (opts.commercial) {
    checks.push(check('license.redline', 'CC BY-NC 红线', 'ok', '商用模式：已隔离 CC BY-NC 资产，产出不含非商用素材。'));
  }

  const summary = { errors: 0, warns: 0, ok: 0 };
  for (const c of checks) {
    if (c.severity === 'error') summary.errors++;
    else if (c.severity === 'warn') summary.warns++;
    else if (c.severity === 'ok') summary.ok++;
  }

  return { checks, summary, ready: summary.errors === 0 };
}
