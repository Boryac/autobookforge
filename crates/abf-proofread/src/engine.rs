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

    pub fn has(&self, level: ProofLevel) -> bool {
        self.levels.contains(&level)
    }
}

/// 精校引擎（无状态）。
pub struct ProofreadEngine;

impl ProofreadEngine {
    /// 运行精校。`l3` / `l4` 为可选的端侧模型与云端路由；为 `None` 时对应层自动跳过。
    pub fn run(
        source: &AuthorSource,
        cfg: &ProofreadConfig,
        l3: Option<&dyn LocalModel>,
        l4: Option<&LlmRouter>,
    ) -> ProofreadReport {
        let text = source.as_str();
        let mut regions = detect_protect_regions(text);
        regions.extend_from_slice(&cfg.protect_regions);
        regions.sort_by_key(|s| s.start);

        let mut taken: Vec<Span> = regions.clone();
        let mut patches: Vec<ProofPatch> = Vec::new();
        let mut id: u32 = 1;

        // L1 确定性清洗（全文）。
        if cfg.has(ProofLevel::L1) {
            let mut p = cleaning::run(text, &regions, &mut id);
            taken.extend(p.iter().map(|x| x.span));
            patches.append(&mut p);
        }

        // L2 离线词典 / 统计（避开 L1 已占用区间）。
        if cfg.has(ProofLevel::L2) {
            let mut p = dictionary::run(text, &regions, &taken, &cfg.terms, &mut id);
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
        report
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

/// 探测受保护区：代码围栏（```…```）与 ASCII 表。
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
}
