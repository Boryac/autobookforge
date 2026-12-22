//! 精校引擎编排：把 L1→L2→L3→L4 四层漏斗串成一条产出结构化补丁的管线。
//!
//! 漏斗语义：L1 在全文上做确定性清洗；L2 在剩余空间做词典/统计；L3 仅在启用且注入模型
//! 时给出建议；L4 仅在按需触发（`enable_l4`）时对滑动窗口跑分级路由。各层补丁统一以原文
//! 字节区间为坐标并保证互不重叠，最终以 [`ProofreadReport`] 返回——绝不直接改写原文。

use abf_ir::{AuthorSource, Span};

use crate::cleaning;
use crate::dictionary;
use crate::firewall::{self, FirewallPolicy};
use crate::llm::{self, LlmRouter};
use crate::model::LocalModel;
use crate::patch::{ProofLevel, ProofPatch, ProofreadReport};
use crate::util::{inside_any, overlaps_any};

/// 精校配置。
#[derive(Debug, Clone)]
pub struct ProofreadConfig {
    /// 启用的层级。
    pub levels: Vec<ProofLevel>,
    /// 专有名词表（L2 一致性 / L4 动态术语表）。
    pub terms: Vec<String>,
    /// 受保护区类别（`poetry` / `code` / `ascii_table`），自动探测为字节区间后并入。
    pub protect_categories: Vec<String>,
    /// 额外的受保护区（字节区间），与自动探测结果合并。
    pub protect_regions: Vec<Span>,
    /// 是否按需触发 L4（默认关闭）。
    pub enable_l4: bool,
    /// L4 滑动窗口最大字符数。
    pub l4_max_chars: usize,
    /// L4 滑动窗口重叠字符数。
    pub l4_overlap_chars: usize,
    /// 幻觉防火墙策略。
    pub firewall: FirewallPolicy,
}

impl Default for ProofreadConfig {
    fn default() -> Self {
        Self {
            levels: vec![ProofLevel::L1, ProofLevel::L2],
            terms: Vec::new(),
            protect_categories: Vec::new(),
            protect_regions: Vec::new(),
            enable_l4: false,
            l4_max_chars: 1200,
            l4_overlap_chars: 200,
            firewall: FirewallPolicy::default(),
        }
    }
}

impl ProofreadConfig {
    /// 解析逗号分隔的层级串，如 `"L1,L2,L4"`；忽略无法识别的项。
    pub fn parse_levels(s: &str) -> Vec<ProofLevel> {
        s.split(',').filter_map(ProofLevel::parse).collect()
    }

    /// 解析逗号分隔的受保护区类别串，如 `"poetry,code"`；忽略无法识别的项。
    pub fn parse_protect_categories(s: &str) -> Vec<String> {
        s.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| matches!(x.as_str(), "poetry" | "code" | "ascii_table"))
            .collect()
    }

    pub fn has(&self, level: ProofLevel) -> bool {
        self.levels.contains(&level)
    }
}

/// 精校引擎（无状态）。
pub struct ProofreadEngine;

impl ProofreadEngine {
    /// Run without model providers and share one proposal budget across L1 and L2.
    pub fn run_offline_with_proposal_capacity(
        source: &AuthorSource, cfg: &ProofreadConfig, max_count: usize, max_payload_bytes: usize,
    ) -> Result<ProofreadReport, cleaning::L1CapacityError> {
        Self::run_inner(source, cfg, None, None, Some((max_count, max_payload_bytes, true)))
    }

    /// Run without model providers, with a count and UTF-8 payload budget for L1 only.
    /// A refusal returns no partial report. L2 still uses its ordinary proposal rules.
    pub fn run_offline_with_l1_capacity(
        source: &AuthorSource, cfg: &ProofreadConfig, max_count: usize, max_payload_bytes: usize,
    ) -> Result<ProofreadReport, cleaning::L1CapacityError> {
        Self::run_inner(source, cfg, None, None, Some((max_count, max_payload_bytes, false)))
    }

    /// 运行精校。`l3` / `l4` 为可选的端侧模型与云端路由；为 `None` 时对应层自动跳过。
    pub fn run(
        source: &AuthorSource,
        cfg: &ProofreadConfig,
        l3: Option<&dyn LocalModel>,
        l4: Option<&LlmRouter>,
    ) -> ProofreadReport {
        Self::run_inner(source, cfg, l3, l4, None).expect("unbounded proofread cannot reach L1 capacity")
    }

    fn run_inner(
        source: &AuthorSource,
        cfg: &ProofreadConfig,
        l3: Option<&dyn LocalModel>,
        l4: Option<&LlmRouter>,
        capacity: Option<(usize, usize, bool)>,
    ) -> Result<ProofreadReport, cleaning::L1CapacityError> {
        let text = source.as_str();
        let mut regions = detect_protect_regions(text);
        regions.extend(detect_category_regions(text, &cfg.protect_categories));
        regions.extend_from_slice(&cfg.protect_regions);
        regions.sort_by_key(|s| s.start);

        let mut taken: Vec<Span> = regions.clone();
        let mut patches: Vec<ProofPatch> = Vec::new();
        let mut id: u32 = 1;
        let mut budget = capacity.map(|(count, bytes, _)| cleaning::ProposalBudget::new(count, bytes));

        // L1 确定性清洗（全文）。
        if cfg.has(ProofLevel::L1) {
            let mut p = match &mut budget {
                Some(budget) => cleaning::run_with_budget(text, &regions, &mut id, budget)?,
                None => cleaning::run(text, &regions, &mut id),
            };
            taken.extend(p.iter().map(|x| x.span));
            patches.append(&mut p);
        }

        // L2 离线词典 / 统计（避开 L1 已占用区间）。
        if cfg.has(ProofLevel::L2) {
            let mut p = match (&mut budget, capacity) {
                (Some(budget), Some((_, _, true))) => dictionary::run_with_budget(
                    text, &regions, &taken, &cfg.terms, &mut id, budget,
                )?,
                _ => dictionary::run(text, &regions, &taken, &cfg.terms, &mut id),
            };
            taken.extend(p.iter().map(|x| x.span));
            patches.append(&mut p);
        }

        // L3 端侧模型。
        if cfg.has(ProofLevel::L3) {
            if let Some(model) = l3 {
                for s in model.suggest(text, 0) {
                    push_checked(
                        &mut patches,
                        &mut taken,
                        &regions,
                        text,
                        s.span,
                        &s.proposed,
                        s.confidence,
                        &s.reason,
                        ProofLevel::L3,
                        &cfg.firewall,
                        &mut id,
                    );
                }
            }
        }

        // L4 云端 LLM 分级路由（按需，滑动窗口 + 动态术语表 + 强制 JSON Patch）。
        if cfg.enable_l4 {
            if let Some(router) = l4 {
                if !router.is_empty() {
                    let glossary = llm::build_glossary(&cfg.terms);
                    for (ws, we) in
                        llm::sliding_windows(text, cfg.l4_max_chars, cfg.l4_overlap_chars)
                    {
                        if inside_any(ws, we, &regions) {
                            continue;
                        }
                        let seg = &text[ws..we];
                        let req = llm::LlmRequest {
                            doc_id: "book".to_string(),
                            glossary: glossary.clone(),
                            base_offset: ws,
                            text: seg.to_string(),
                        };
                        for s in router.route(&req) {
                            push_checked(
                                &mut patches,
                                &mut taken,
                                &regions,
                                text,
                                s.span,
                                &s.proposed,
                                s.confidence,
                                &s.reason,
                                ProofLevel::L4,
                                &cfg.firewall,
                                &mut id,
                            );
                        }
                    }
                }
            }
        }

        let mut report = ProofreadReport::new(patches);
        report.stats.scanned_bytes = text.len();
        report.stats.protected_bytes = regions
            .iter()
            .map(|r| r.len())
            .sum::<usize>()
            .min(text.len());
        Ok(report)
    }
}

#[allow(clippy::too_many_arguments)]
fn push_checked(
    patches: &mut Vec<ProofPatch>,
    taken: &mut Vec<Span>,
    regions: &[Span],
    text: &str,
    span: Span,
    proposed: &str,
    confidence: f32,
    reason: &str,
    level: ProofLevel,
    policy: &FirewallPolicy,
    next_id: &mut u32,
) {
    if span.is_empty() || span.end > text.len() {
        return;
    }
    if overlaps_any(span, regions) || overlaps_any(span, taken) {
        return;
    }
    let Some(original) = text.get(span.start..span.end) else {
        return;
    };
    if !text.is_char_boundary(span.start) || !text.is_char_boundary(span.end) {
        return;
    }
    match firewall::check(original, proposed, false, policy) {
        firewall::Verdict::Reject(_) => {
            // 直接丢弃幻觉 / HTML / 误删建议。
        }
        firewall::Verdict::Downgrade(why) => {
            patches.push(ProofPatch::review(
                *next_id,
                span,
                original,
                proposed,
                level,
                format!("{reason}（⚠ 转人工：{why}）"),
                confidence.min(0.5),
            ));
            *next_id += 1;
            taken.push(span);
        }
        firewall::Verdict::Pass => {
            patches.push(ProofPatch::review(
                *next_id, span, original, proposed, level, reason, confidence,
            ));
            *next_id += 1;
            taken.push(span);
        }
    }
}

/// 探测受保护区：代码围栏、ASCII 表、行内代码和有界成对显示公式。
///
/// 诗歌 / 剧本等无法可靠自动识别的区块，应由调用方通过 [`ProofreadConfig::protect_regions`]
/// 显式标注（`preserve_line_breaks` 恒开启，L1/L2 从不改动换行）。
pub fn detect_protect_regions(text: &str) -> Vec<Span> {
    let mut regions = Vec::new();
    let mut offset = 0usize;
    let mut fence_open: Option<(usize, u8, usize)> = None;
    // ASCII 表：连续含 '|' 的行组成的块。
    let mut table_start: Option<usize> = None;
    let mut table_end = 0usize;
    let mut table_has_sep = false;

    for chunk in text.split_inclusive('\n') {
        let raw_line = chunk.trim_end_matches(['\n', '\r']);
        let line_start = offset;
        let line_end = offset + chunk.len();
        offset = line_end;

        if let Some((start, marker, width)) = fence_open {
            if fence_delimiter(raw_line).is_some_and(|(closing_marker, closing_width, tail)| {
                closing_marker == marker
                    && closing_width >= width
                    && tail.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
            }) {
                regions.push(Span::new(start, line_end));
                fence_open = None;
            }
            continue;
        }
        if let Some((marker, width, tail)) = fence_delimiter(raw_line) {
            if marker != b'`' || !tail.contains('`') {
                fence_open = Some((line_start, marker, width));
                flush_table(&mut regions, &mut table_start, table_end, table_has_sep);
                table_has_sep = false;
                continue;
            }
        }

        let line = raw_line.trim();
        let has_pipe = line.contains('|');
        if has_pipe {
            if table_start.is_none() {
                table_start = Some(line_start);
            }
            table_end = line_end;
            if is_table_separator(line) {
                table_has_sep = true;
            }
        } else {
            flush_table(&mut regions, &mut table_start, table_end, table_has_sep);
            table_has_sep = false;
        }
    }
    // 未闭合的围栏 / 表格也要保护到文末。
    if let Some((start, _, _)) = fence_open {
        regions.push(Span::new(start, text.len()));
    }
    flush_table(&mut regions, &mut table_start, table_end, table_has_sep);


    // Only standalone explicitly paired LaTeX display markers. Existing
    // block-level literals are barriers and retain precedence.
    if text.contains("\\[") && text.contains("\\]") {
        let math = display_math_regions(text, &regions);
        if !math.is_empty() {
            regions.extend(math);
            regions.sort_unstable_by_key(|span| span.start);
        }
    }

    // Block spans are in source order and have priority over inline spans.
    let mut inline = Vec::new();
    let mut blocks = regions.iter().peekable();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        while blocks.peek().is_some_and(|span| span.end <= offset) {
            blocks.next();
        }
        if !blocks.peek().is_some_and(|span| span.start < end) && line.contains('\x60') {
            inline_code_spans(line, offset, &mut inline);
        }
        offset = end;
    }
    regions.extend(inline);
    regions.sort_unstable_by_key(|span| span.start);

    regions
}

fn display_math_regions(text: &str, existing: &[Span]) -> Vec<Span> {
    const MAX_ROWS: usize = 64;
    const MAX_BYTES: usize = 16 * 1024;
    let mut protected = Vec::new();
    let mut offset = 0usize;
    let mut blocks = existing.iter().peekable();
    let mut opening: Option<(usize, usize, bool)> = None;
    for (row, chunk) in text.split_inclusive('\n').enumerate() {
        let start = offset;
        let end = start + chunk.len();
        offset = end;
        while blocks.peek().is_some_and(|span| span.end <= start) {
            blocks.next();
        }
        if blocks.peek().is_some_and(|span| span.start < end) {
            opening = None;
            continue;
        }
        if opening.is_some_and(|(origin_row, origin_byte, _)| {
            row - origin_row >= MAX_ROWS || end - origin_byte > MAX_BYTES
        }) {
            opening = None;
        }
        let raw = chunk.strip_suffix('\n').unwrap_or(chunk);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = raw.trim_start_matches(' ');
        let marker = (raw.len() - trimmed.len() <= 3)
            .then(|| trimmed.trim_end_matches([' ', '\t']));
        match marker {
            Some("\\[") => {
                // An earlier unmatched opener is never extended through a new opener.
                opening = Some((row, start, false));
            }
            Some("\\]") => {
                if let Some((_, origin, true)) = opening.take() {
                    protected.push(Span::new(origin, end));
                }
            }
            _ if !raw.trim().is_empty() => {
                if let Some((_, _, content)) = &mut opening {
                    *content = true;
                }
            }
            _ => {}
        }
    }
    protected
}

// Same-line code spans only. Index matching runs from right to left to
// avoid repeatedly scanning the remainder for unmatched delimiters.
fn inline_code_spans(line: &str, offset: usize, into: &mut Vec<Span>) {
    let bytes = line.as_bytes();
    let mut runs = Vec::new();
    let (mut i, mut escape) = (0, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\x60' => {
                let start = i;
                while i < bytes.len() && bytes[i] == b'\x60' {
                    i += 1;
                }
                runs.push((start, i - start, escape, None));
                escape = false;
            }
            b'\\' => {
                escape = !escape;
                i += 1;
            }
            _ => {
                escape = false;
                i += 1;
            }
        }
    }
    let mut next = std::collections::HashMap::new();
    for (i, (_, len, _, matching)) in runs.iter_mut().enumerate().rev() {
        *matching = next.insert(*len, i);
    }
    let mut i = 0;
    while i < runs.len() {
        let (start, _, escaped_open, matching) = runs[i];
        if let Some(j) = matching.filter(|_| !escaped_open) {
            let (close, len, _, _) = runs[j];
            into.push(Span::new(offset + start, offset + close + len));
            i = j + 1;
        } else {
            i += 1;
        }
    }
}


/// 按类别探测受保护区。`code` / `ascii_table` 已由 [`detect_protect_regions`]
/// 恒开探测，这里只补充 `poetry`：保守的短行群启发式——空行围定的 ≥4 行连续短行
/// （每行 ≤20 字符）视为诗节；任何长行或空行都会中断判定，宁漏勿误。
pub fn detect_category_regions(text: &str, categories: &[String]) -> Vec<Span> {
    let mut regions = Vec::new();
    if categories.iter().any(|c| c == "poetry") {
        regions.extend(detect_poetry_regions(text));
    }
    regions
}

/// 诗歌短行群启发式探测（字节区间，面向原始 AuthorSource 文本）。
pub fn detect_poetry_regions(text: &str) -> Vec<Span> {
    const MAX_LINE_CHARS: usize = 20;
    const MIN_RUN_LINES: usize = 4;

    let mut regions = Vec::new();
    let mut run_start: Option<usize> = None;
    let mut run_lines = 0usize;
    let mut offset = 0usize;

    for chunk in text.split_inclusive('\n') {
        let line_start = offset;
        let line_end = offset + chunk.len();
        offset = line_end;
        let trimmed = chunk.trim_end_matches(['\n', '\r']).trim();

        let is_verse = !trimmed.is_empty()
            && trimmed.chars().count() <= MAX_LINE_CHARS
            && !trimmed.starts_with('|')
            && !trimmed.starts_with("```");
        if is_verse {
            if run_start.is_none() {
                run_start = Some(line_start);
            }
            run_lines += 1;
        } else {
            if run_lines >= MIN_RUN_LINES {
                let start = run_start.unwrap_or(line_start);
                regions.push(Span::new(start, line_start));
            }
            run_start = None;
            run_lines = 0;
        }
    }
    if run_lines >= MIN_RUN_LINES {
        regions.push(Span::new(run_start.unwrap_or(0), text.len()));
    }
    regions
}

// Keep root-level fence protection aligned with the Markdown ingest route.
// Preserve the original byte range; no Markdown rewriting is done here.
fn fence_delimiter(line: &str) -> Option<(u8, usize, &str)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let marker = *rest.as_bytes().first()?;
    if !matches!(marker, b'`' | b'~') {
        return None;
    }
    let width = rest.bytes().take_while(|&byte| byte == marker).count();
    (width >= 3).then(|| (marker, width, &rest[width..]))
}

fn flush_table(regions: &mut Vec<Span>, start: &mut Option<usize>, end: usize, has_sep: bool) {
    if let Some(s) = start.take() {
        if has_sep && end > s {
            regions.push(Span::new(s, end));
        }
    }
}

fn is_table_separator(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    !t.is_empty()
        && t.chars().all(|c| matches!(c, '|' | '-' | ':' | '+'))
        && t.contains('-')
        && t.contains('|')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn funnel_runs_l1_and_l2() {
        let src = AuthorSource::new("他迫不急待地出发了\u{200B}。");
        let cfg = ProofreadConfig::default();
        let rep = ProofreadEngine::run(&src, &cfg, None, None);
        // 应至少修复成语错字 + 剥离零宽字符。
        assert!(rep.patches.iter().any(|p| p.level == ProofLevel::L1));
        assert!(rep.patches.iter().any(|p| p.level == ProofLevel::L2));
        assert_eq!(rep.stats.scanned_bytes, src.as_str().len());
    }

    #[test]
    fn l4_disabled_by_default() {
        let src = AuthorSource::new("普通文本。");
        let cfg = ProofreadConfig::default();
        assert!(!cfg.enable_l4);
        let rep = ProofreadEngine::run(&src, &cfg, None, None);
        assert!(rep.patches.iter().all(|p| p.level != ProofLevel::L4));
    }

    #[test]
    fn code_fence_is_protected() {
        let text = "正文\n```\nlet x = 1\u{200B};\n```\n结尾";
        let regions = detect_protect_regions(text);
        assert!(!regions.is_empty());
        // 零宽字符在代码块内 → 不应被 L1 剥离。
        let src = AuthorSource::new(text);
        let mut id = 0;
        let patches = cleaning::run(src.as_str(), &regions, &mut id);
        assert!(patches.is_empty(), "代码块内的零宽字符不应被处理");
    }

    #[test]
    fn exact_fences_protect_l1_l2_until_matching_closer() {
        for (opening, body, closing) in [
            ("   ~~~text", "\x60\x60\x60\n~~\n~~~ not a closer", "  ~~~~  "),
            ("\x60\x60\x60\x60text", "\x60\x60\x60\n~~~~\n\x60\x60\x60\x60 not a closer", "\x60\x60\x60\x60\x60"),
        ] {
            let fenced = format!("{opening}\r\n{body}\n迫不急待\u{200B}。\n{closing}\n");
            let outside = "迫不急待\u{200B}。";
            let src = AuthorSource::new(format!("{fenced}{outside}"));
            assert_eq!(detect_protect_regions(src.as_str()), vec![Span::new(0, fenced.len())]);
            let report = ProofreadEngine::run(&src, &ProofreadConfig::default(), None, None);
            assert_eq!(report.patches.len(), 2);
            assert!(report.patches.iter().any(|p| p.level == ProofLevel::L2
                && p.span == Span::new(fenced.len(), fenced.len() + "迫不急待".len())));
            assert!(report.patches.iter().any(|p| p.level == ProofLevel::L1
                && p.span == Span::new(fenced.len() + "迫不急待".len(), fenced.len() + "迫不急待\u{200B}".len())));
            assert!(src.as_str().starts_with(&fenced));
        }

        let unclosed = "~~~text\n~~~ not a closer\n迫不急待\u{200B}。";
        assert_eq!(detect_protect_regions(unclosed), vec![Span::new(0, unclosed.len())]);
        let report = ProofreadEngine::run(&AuthorSource::new(unclosed), &ProofreadConfig::default(), None, None);
        assert!(report.patches.is_empty());
    }


    #[test]
    fn inline_code_pairs_preserve_literals_and_exact_outside_offsets() {
        let word = "迫不急待\u{200B}";
        let line = format!("标题 \x60\x60 {word} \x60 byte \x60\x60 ， {word}。");
        let source = AuthorSource::new(line.as_str());
        let start = line.find("\x60\x60").unwrap();
        let end = line.rfind("\x60\x60").unwrap() + 2;
        assert_eq!(detect_protect_regions(&line), vec![Span::new(start, end)]);
        let report = ProofreadEngine::run(&source, &ProofreadConfig::default(), None, None);
        let outside = line.rfind(word).unwrap();
        assert_eq!(report.patches.len(), 2);
        let typo_end = outside + "迫不急待".len();
        assert!(report.patches.iter().any(|p| p.level == ProofLevel::L2
            && p.span == Span::new(outside, typo_end)));
        assert!(report.patches.iter().any(|p| p.level == ProofLevel::L1
            && p.span == Span::new(typo_end, outside + word.len())));
        assert_eq!(source.as_str().as_bytes(), line.as_bytes());

        assert!(detect_protect_regions("escaped \\\x60first\x60\nunclosed \x60\x60\nnext \x60\x60").is_empty());
        let multiple = "plain \x60one\x60 and \x60\x60two\x60two\x60\x60";
        let regions = detect_protect_regions(multiple);
        assert_eq!(regions.iter().map(|s| &multiple[s.start..s.end]).collect::<Vec<_>>(),
            vec!["\x60one\x60", "\x60\x60two\x60two\x60\x60"]);
        let block = "~~~text\nliteral \x60one\x60\n~~~\n| a \x60b\x60 |\n| --- |\n";
        assert_eq!(detect_protect_regions(block).len(), 2);
    }


    #[test]
    fn poetry_category_protects_short_line_runs() {
        let text = "序言说明文字。\n\n白日依山尽，\n黄河入海流。\n欲穷千里目，\n更上一层楼。\n\n这是一段很长的正文叙述文字，用来确认散文段落不会被误判为诗歌区域。";
        let cfg = ProofreadConfig {
            protect_categories: vec!["poetry".into()],
            ..Default::default()
        };
        let src = AuthorSource::new(text);
        let rep = ProofreadEngine::run(&src, &cfg, None, None);
        // 诗节整体落入保护区（受保护字节数覆盖四行诗）。
        let poem_bytes = "白日依山尽，\n黄河入海流。\n欲穷千里目，\n更上一层楼。\n".len();
        assert!(
            rep.stats.protected_bytes >= poem_bytes,
            "诗歌区应受保护，protected={}",
            rep.stats.protected_bytes
        );
        // 无类别时不保护。
        let rep2 = ProofreadEngine::run(&src, &ProofreadConfig::default(), None, None);
        assert!(rep2.stats.protected_bytes < rep.stats.protected_bytes);
    }

    #[test]
    fn parse_protect_categories_filters_unknown() {
        let cats = ProofreadConfig::parse_protect_categories("poetry, code, x, ascii_table");
        assert_eq!(cats, vec!["poetry", "code", "ascii_table"]);
    }

    #[test]
    fn cleanup_review_keeps_literal_fences_and_only_applies_explicit_outside_edits() {
        use crate::review::ReviewConsole;

        let tilde = concat!(
            "   ~~~~text\r\n",
            "\r\n【广告】下载本站APP\r\n\r\n",
            "~~~\r\n",
            "\r\n上一章 | 目录 | 下一章\r\n\r\n",
            "~~~~ text-is-not-a-closer\r\n",
            "第三章：字面示例\r\n",
            "~~~~~\t\r\n",
        );
        let backticks = concat!(
            "unrecognised preceding prose\r\n",
            "````text\r\n",
            "```\r\n",
            "\r\n【推广】关注本站公众号\r\n\r\n",
            "````\r\n",
        );
        let controls = "上一页｜返回目录｜下一页";
        let advert = "【推广】请关注本站公众号！";
        let source = format!(
            "第一章\r\n\r\n{tilde}\r\n{backticks}\r\n{controls}\r\n\r\n{advert}\r\n\r\n第二章\r\n正文。"
        );
        let protected = detect_protect_regions(&source);
        let literal_backticks = &backticks["unrecognised preceding prose\r\n".len()..];
        assert_eq!(protected.len(), 2);
        assert_eq!(&source[protected[0].start..protected[0].end], tilde);
        assert_eq!(
            &source[protected[1].start..protected[1].end],
            literal_backticks
        );

        let author = AuthorSource::new(source.clone());
        let report = ProofreadEngine::run(&author, &ProofreadConfig::default(), None, None);
        assert_eq!(report.stats.by_level[0], 2);
        assert_eq!(
            report.stats.protected_bytes,
            tilde.len() + literal_backticks.len()
        );
        assert_eq!(report.to_overlay().apply(&author).unwrap(), source);
        let navigation = report
            .patches
            .iter()
            .find(|patch| patch.original == controls)
            .unwrap()
            .id;
        let mut review = ReviewConsole::new(author, report.patches);
        assert_eq!(review.proposed_count(), 2);
        assert!(review.accept(navigation));
        let effective = review.effective_text().unwrap();
        assert_eq!(effective, source.replace(controls, ""));
        assert!(effective.contains(advert));
        assert!(effective.contains(tilde));
        assert!(effective.contains(literal_backticks));
        assert_eq!(review.source_text(), source);
        assert!(review.revert(navigation));
        assert_eq!(review.effective_text().unwrap(), source);
    }

    #[test]
    fn unclosed_fence_is_protected_but_false_openers_leave_real_advisories_visible() {
        let valid = "正文。\n\n~~~text\n\n【广告】下载本站APP\n\n";
        let start = valid.find("~~~").unwrap();
        assert_eq!(
            detect_protect_regions(valid),
            vec![Span::new(start, valid.len())]
        );
        let author = AuthorSource::new(valid);
        assert!(
            ProofreadEngine::run(&author, &ProofreadConfig::default(), None, None)
                .patches
                .is_empty()
        );
        for false_open in ["    ~~~text", "word ~~~ text", "   ```inline`"] {
            let source = AuthorSource::new(format!("{false_open}\n\n【广告】下载本站APP\n\n"));
            assert!(detect_protect_regions(source.as_str()).is_empty());
            assert_eq!(
                ProofreadEngine::run(&source, &ProofreadConfig::default(), None, None)
                    .stats
                    .by_level[0],
                1
            );
        }
    }

    #[test]
    fn offline_proposal_capacity_is_shared_by_l1_and_l2() {
        use cleaning::L1CapacityError::{Count, PayloadBytes};

        let cfg = ProofreadConfig::default();
        let l2 = ProofreadConfig { levels: vec![ProofLevel::L2], ..cfg.clone() };
        let punctuation = "甲！！乙\n";
        let source = AuthorSource::new(punctuation.repeat(4097));
        assert!(matches!(
            ProofreadEngine::run_offline_with_proposal_capacity(&source, &l2, 4096, usize::MAX),
            Err(Count)
        ));
        let full = ProofreadEngine::run(&source, &l2, None, None);
        assert_eq!(full.patches.len(), 4097);
        let capped = ProofreadEngine::run_offline_with_proposal_capacity(&source, &l2, 4097, usize::MAX).unwrap();
        assert_eq!(capped.patches, full.patches);

        let mixed = AuthorSource::new(format!("甲\u{200b}乙\n{}\x60\x60\x60\n{}\x60\x60\x60\n",
            punctuation.repeat(4096), punctuation));
        let legacy = ProofreadEngine::run(&mixed, &cfg, None, None);
        assert_eq!(legacy.patches.len(), 4097);
        assert_eq!(legacy.patches.iter().filter(|patch| patch.level == ProofLevel::L1).count(), 1);
        assert_eq!(legacy.patches.iter().filter(|patch| patch.level == ProofLevel::L2).count(), 4096);
        let bytes: usize = legacy.patches.iter().map(|patch| patch.original.len()
            + patch.replacement.as_ref().map_or(0, String::len) + patch.reason.len()).sum();
        assert!(matches!(
            ProofreadEngine::run_offline_with_proposal_capacity(&mixed, &cfg, 4096, usize::MAX),
            Err(Count)
        ));
        assert!(matches!(
            ProofreadEngine::run_offline_with_proposal_capacity(&mixed, &cfg, 4097, bytes - 1),
            Err(PayloadBytes)
        ));
        let exact = ProofreadEngine::run_offline_with_proposal_capacity(&mixed, &cfg, 4097, bytes).unwrap();
        assert_eq!(exact.patches, legacy.patches);
        let old_l1_option = ProofreadEngine::run_offline_with_l1_capacity(&mixed, &cfg, 1, bytes).unwrap();
        assert_eq!(old_l1_option.patches, legacy.patches);
    }

    #[test]
    fn offline_l1_capacity_rejects_overflow_without_changing_the_default_engine() {
        let source = AuthorSource::new(format!("A{}\n\n~~~text\n{}\n~~~\n", "\u{200B}".repeat(4097), "\u{200B}".repeat(4097)));
        let config = ProofreadConfig { levels: vec![ProofLevel::L1], ..Default::default() };
        let ordinary = ProofreadEngine::run(&source, &config, None, None);
        assert_eq!(ordinary.patches.len(), 4097);
        assert!(matches!(
            ProofreadEngine::run_offline_with_l1_capacity(&source, &config, 4096, usize::MAX),
            Err(cleaning::L1CapacityError::Count)
        ));
        let bytes = ordinary.patches.iter().map(|patch| patch.original.len() + patch.reason.len()).sum();
        let bounded = ProofreadEngine::run_offline_with_l1_capacity(&source, &config, 4097, bytes).unwrap();
        assert_eq!(bounded.patches, ordinary.patches);
        assert_eq!(bounded.stats.scanned_bytes, ordinary.stats.scanned_bytes);
        assert_eq!(bounded.stats.protected_bytes, ordinary.stats.protected_bytes);
        assert!(matches!(
            ProofreadEngine::run_offline_with_l1_capacity(&source, &config, 4097, bytes - 1),
            Err(cleaning::L1CapacityError::PayloadBytes)
        ));

        let source = AuthorSource::new("A\u{200B}B\n");
        let l2_only = ProofreadConfig { levels: vec![ProofLevel::L2], ..Default::default() };
        let bounded = ProofreadEngine::run_offline_with_l1_capacity(&source, &l2_only, 0, 0).unwrap();
        assert_eq!(bounded.patches, ProofreadEngine::run(&source, &l2_only, None, None).patches);
    }

    #[test]
    fn standalone_display_math_protects_exact_bytes_without_hiding_outside_noise() {
        use crate::{EditorialSession, ReviewConsole};
        let formula = concat!(
            "  \\[\r\n",
            "\\begin{gathered}\r\n",
            "\\text{\r\n",
            "【广告】下载本站APP\r\n",
            "迫不急待\u{200B}\r\n",
            "}\r\n",
            "\\end{gathered}\r\n",
            "  \\]\r\n",
        );
        let outside = "上一页｜返回目录｜下一页";
        let before = "第一章\r\n\r\n";
        let source = format!("{before}{formula}\r\n{outside}\r\n\r\n正文。");
        let protected = Span::new(before.len(), before.len() + formula.len());
        assert_eq!(detect_protect_regions(&source), vec![protected]);
        assert_eq!(protected.slice(&source), Some(formula));

        let author = AuthorSource::new(source.clone());
        let mut desktop_review = EditorialSession::new(author.clone(), author.full_span()).unwrap();
        let ambiguous_word = source.find("迫不急待").unwrap();
        let clipped = Span::new(ambiguous_word, ambiguous_word + "迫不急待".len());
        assert!(desktop_review.preview(clipped).unwrap().patches.is_empty());

        let report = ProofreadEngine::run(&author, &ProofreadConfig::default(), None, None);
        assert_eq!(report.stats.protected_bytes, formula.len());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].original, outside);
        let mut review = ReviewConsole::new(author, report.patches);
        let proposal = review.patches()[0].id;
        let ticket = review.approval_ticket(proposal).unwrap();
        review.accept_exact(&ticket).unwrap();
        assert_eq!(review.effective_text().unwrap(), source.replace(outside, ""));
        assert!(review.revert(proposal));
        assert_eq!(review.effective_text().unwrap(), source);
    }

    #[test]
    fn display_math_requires_a_bounded_standalone_pair_outside_other_literals() {
        let unclosed = "正文。\n\\[\n\n上一页｜返回目录｜下一页\n";
        let inline = "说明里写有 \\[。\n上一页｜返回目录｜下一页\n\\]\n";
        let oversized = format!("\\[\n{}\\]\n", "短式\n".repeat(65));
        for plain in [unclosed, inline, oversized.as_str()] {
            assert!(detect_protect_regions(plain).is_empty(), "{plain:?}");
        }
        let code = "~~~tex\n\\[\n x+1\n\\]\n~~~\n";
        let second = "\\[\n x+2\n\\]\n";
        let table = "|literal|\n|-:|\n|end|\n";
        let table_interrupted = format!("\\[\n{table}\\]\n");
        assert_eq!(
            detect_protect_regions(&table_interrupted),
            vec![Span::new("\\[\n".len(), "\\[\n".len() + table.len())]
        );
        let text = format!("{code}{second}");
        assert_eq!(
            detect_protect_regions(&text),
            vec![Span::new(0, code.len()), Span::new(code.len(), text.len())]
        );
    }
}
