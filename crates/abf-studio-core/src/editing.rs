//! 编辑服务：精校审校（补丁产出与应用）、体检自动修复、全文检索替换。
//!
//! 与 [`abf_proofread`] 的铁律一致：精校只产出结构化补丁；本模块把补丁映射回
//! AST 块坐标，供审校台逐条 / 批量采纳后写回 AST（原文层在 IR 中始终可还原）。

use abf_ir::{AuthorSource, BlockKind};
use abf_proofread::{ProofreadConfig, ProofreadEngine};
use serde::{Deserialize, Serialize};

use crate::{ast_to_book, book_to_ast, BuildOptions, BookAst};

// ============================================================================
// 精校审校
// ============================================================================

/// 精校选项（审校台入参）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofreadOptionsDto {
    /// 逗号分隔层级：`L1,L2`（默认）。
    #[serde(default = "default_proof_levels")]
    pub levels: String,
    /// 专有名词表。
    #[serde(default)]
    pub terms: Vec<String>,
    /// 受保护区类别：`poetry` / `code` / `ascii_table`。
    #[serde(default)]
    pub protect: Vec<String>,
    /// 是否启用 L4（需外部路由，服务层恒不注入 Provider，此字段仅透传配置）。
    #[serde(default)]
    pub enable_l4: bool,
}

fn default_proof_levels() -> String {
    "L1,L2".into()
}

impl Default for ProofreadOptionsDto {
    fn default() -> Self {
        Self {
            levels: default_proof_levels(),
            terms: Vec::new(),
            protect: Vec::new(),
            enable_l4: false,
        }
    }
}

/// 一条映射到 AST 块坐标的补丁。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofPatchDto {
    pub id: u32,
    pub chapter_index: usize,
    pub block_index: usize,
    /// 块内字节起点（同一版 AST 下可精确回写；失配时回退字符串查找）。
    pub block_start: usize,
    pub original: String,
    /// `None` 表示剥离（删除）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
    /// `review` / `strip`。
    pub kind: String,
    /// `L1`..`L4`。
    pub level: String,
    pub reason: String,
    pub confidence: f32,
    /// 是否完整落在一个块内（跨块补丁不可自动应用）。
    pub actionable: bool,
}

/// 精校结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofreadDto {
    pub patches: Vec<ProofPatchDto>,
    pub total: usize,
    pub scanned_bytes: usize,
    pub protected_bytes: usize,
}

/// 块锚点：块文本在拼接全文中的字节起点。
struct Anchor {
    chapter: usize,
    block: usize,
    start: usize,
    len: usize,
}

/// 以与体检残余检查一致的方式把书拼接为全文（块文本 + '\n'）。
/// 同时返回诗行组的全文区间：诗行不做标点归一，直接并入受保护区。
fn flatten(book: &abf_ir::Book) -> (String, Vec<Anchor>, Vec<abf_ir::Span>) {
    let mut text = String::new();
    let mut anchors = Vec::new();
    let mut verse_spans = Vec::new();
    for (ci, ch) in book.chapters.iter().enumerate() {
        for (bi, b) in ch.blocks.iter().enumerate() {
            let start = text.len();
            anchors.push(Anchor {
                chapter: ci,
                block: bi,
                start,
                len: b.text.len(),
            });
            if b.kind == BlockKind::Verse {
                verse_spans.push(abf_ir::Span::new(start, start + b.text.len()));
            }
            text.push_str(&b.text);
            text.push('\n');
        }
    }
    (text, anchors, verse_spans)
}

fn anchor_of(anchors: &[Anchor], span: abf_ir::Span) -> Option<&Anchor> {
    anchors
        .iter()
        .find(|a| span.start >= a.start && span.end <= a.start + a.len)
}

/// 运行精校，产出映射到 AST 块坐标的补丁列表。
pub fn run_proofread(ast: &BookAst, opts: &ProofreadOptionsDto) -> ProofreadDto {
    let book = ast_to_book(ast);
    let (text, anchors, verse_spans) = flatten(&book);
    let cfg = ProofreadConfig {
        levels: ProofreadConfig::parse_levels(&opts.levels),
        terms: opts.terms.clone(),
        protect_categories: opts
            .protect
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| matches!(c.as_str(), "poetry" | "code" | "ascii_table"))
            .collect(),
        enable_l4: opts.enable_l4,
        protect_regions: verse_spans,
        ..Default::default()
    };
    let src = AuthorSource::new(text);
    let report = ProofreadEngine::run(&src, &cfg, None, None);

    let mut patches = Vec::new();
    for p in &report.patches {
        let Some(a) = anchor_of(&anchors, p.span) else {
            continue;
        };
        patches.push(ProofPatchDto {
            id: p.id,
            chapter_index: a.chapter,
            block_index: a.block,
            block_start: p.span.start - a.start,
            original: p.original.clone(),
            replacement: p.replacement.clone(),
            kind: p.kind.as_str().to_string(),
            level: p.level.as_str().to_string(),
            reason: p.reason.clone(),
            confidence: p.confidence,
            actionable: true,
        });
    }
    let total = report.stats.total;
    ProofreadDto {
        total,
        scanned_bytes: report.stats.scanned_bytes,
        protected_bytes: report.stats.protected_bytes,
        patches,
    }
}

/// 审校台回写的单条补丁（采纳后应用）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchApplyInput {
    pub chapter_index: usize,
    pub block_index: usize,
    pub block_start: usize,
    pub original: String,
    /// `None` 表示剥离（删除该片段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
}

/// 补丁应用结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyPatchesResult {
    pub ast: BookAst,
    pub applied: usize,
    pub skipped: usize,
    pub details: Vec<String>,
}

/// Validate exact, disjoint UTF-8 spans in one immutable source snapshot
/// before producing a candidate AST. A held batch never yields partial edits.
pub fn apply_proof_patches(ast: &BookAst, patches: &[PatchApplyInput]) -> ApplyPatchesResult {
    let hold = |detail| ApplyPatchesResult {
        ast: ast.clone(),
        applied: 0,
        skipped: patches.len(),
        details: vec![detail],
    };
    let mut sorted: Vec<&PatchApplyInput> = patches.iter().collect();
    sorted.sort_by(|a, b| {
        (b.chapter_index, b.block_index, b.block_start).cmp(&(
            a.chapter_index,
            a.block_index,
            a.block_start,
        ))
    });

    let mut plan = Vec::with_capacity(sorted.len());
    let mut previous: Option<(usize, usize, usize)> = None;
    for p in sorted {
        let Some(block) = ast
            .chapters
            .get(p.chapter_index)
            .and_then(|c| c.blocks.get(p.block_index))
        else {
            return hold(format!("跳过：块坐标越界 {}:{}（可能已被删除）", p.chapter_index, p.block_index));
        };
        let Some(end) = p.block_start.checked_add(p.original.len()).filter(|&end| {
            !p.original.is_empty() && block.text.get(p.block_start..end) == Some(p.original.as_str())
        }) else {
            return hold(format!("Stale patch at {}:{}", p.chapter_index, p.block_index));
        };
        if previous.is_some_and(|(chapter, block, start)| {
            chapter == p.chapter_index && block == p.block_index && end > start
        }) {
            return hold(format!("Overlapping patches at {}:{}", p.chapter_index, p.block_index));
        }
        previous = Some((p.chapter_index, p.block_index, p.block_start));
        plan.push((p, end));
    }

    let mut ast = ast.clone();
    for (p, end) in plan {
        let text = &mut ast.chapters[p.chapter_index].blocks[p.block_index].text;
        text.replace_range(p.block_start..end, p.replacement.as_deref().unwrap_or_default());
    }
    ApplyPatchesResult {
        ast,
        applied: patches.len(),
        skipped: 0,
        details: Vec::new(),
    }
}

// ============================================================================
// 体检自动修复
// ============================================================================

/// 一键自动修复结果（含修复后复检报告）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoFixResult {
    pub ast: BookAst,
    pub applied: usize,
    pub skipped: usize,
    pub details: Vec<String>,
    /// 修复后的复检报告（与 `preflight` 同一契约）。
    pub report: crate::PreflightReport,
}

/// 对 AST 执行体检自动修复（仅 risk=low），并返回修复后复检报告。
pub fn preflight_auto_fix(ast: &BookAst, opts: &BuildOptions) -> AutoFixResult {
    let mut book = ast_to_book(ast);
    let gate = abf_preflight::PreflightCenter::run(
        &book,
        &abf_preflight::PreflightOptions {
            commercial: opts.commercial,
            ..Default::default()
        },
    );
    let outcome = abf_preflight::FixBusExec::auto_fix(&mut book, &gate);
    let mut fixed = book_to_ast(&book, "edited", None, None);
    fixed.studio_volumes = ast.studio_volumes.clone();
    for volume in &mut fixed.studio_volumes {
        volume.chapter_ids.retain(|id| fixed.chapters.iter().any(|chapter| &chapter.id == id));
    }
    let ast = fixed;
    let report = crate::preflight(&ast, opts);
    AutoFixResult {
        ast,
        applied: outcome.applied,
        skipped: outcome.skipped,
        details: outcome.details,
        report,
    }
}

// ============================================================================
// 全文检索替换
// ============================================================================

/// 检索请求。`replace=false` 时仅预览命中。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchRequest {
    pub query: String,
    /// 按正则表达式解析；不支持的模式明确返回错误，不回退成字面量。
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub case_insensitive: bool,
    /// 限定章节（`None` 为全书）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_chapter: Option<usize>,
    /// Optional explicit chapter set, in exact manuscript order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_chapter_ids: Option<Vec<String>>,
    /// 替换文本（正则模式下支持 `$1` 等捕获组引用）。
    #[serde(default)]
    pub replacement: String,
    /// 是否执行替换（false 仅返回命中预览）。
    #[serde(default)]
    pub replace: bool,
}

/// 单条命中（字符索引为块内坐标，便于前端高亮）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchMatch {
    pub chapter_index: usize,
    pub block_index: usize,
    pub start: usize,
    pub end: usize,
    pub before: String,
    pub text: String,
    pub after: String,
    pub block_kind: String,
}

/// 检索 / 替换报告。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchReport {
    /// Machine-readable reason a replacement preview produced no draft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_hold: Option<ReplacementPreviewHold>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub matches: Vec<SearchMatch>,
    /// Exact for search; on a replacement match-limit hold this is a lower bound.
    pub total: usize,
    /// 超过上限被截断。
    pub truncated: bool,
    /// 仅 `replace=true` 时返回替换后的 AST。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ast: Option<BookAst>,
    /// 替换执行的块数。
    #[serde(default)]
    pub replaced_blocks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementPreviewHold {
    MatchLimit,
    ZeroWidthMatch,
}

const MAX_MATCHES: usize = 500;

fn replacement_hold(
    reason: ReplacementPreviewHold,
    matches: Vec<SearchMatch>,
    total: usize,
) -> SearchReport {
    let error = match reason {
        ReplacementPreviewHold::MatchLimit => "替换预览超过 500 条匹配，未生成草稿。请缩小章节或检索范围。",
        ReplacementPreviewHold::ZeroWidthMatch => "替换会命中空位置，未生成草稿。请改用匹配实际文字的表达式。",
    };
    SearchReport {
        replacement_hold: Some(reason),
        error: Some(error.into()),
        matches,
        total,
        truncated: reason == ReplacementPreviewHold::MatchLimit,
        ast: None,
        replaced_blocks: 0,
    }
}
const CONTEXT_CHARS: usize = 20;

fn block_kind_name(b: &crate::BlockDto) -> &'static str {
    match b.kind.as_str() {
        "heading" => "heading",
        "quote" => "quote",
        "separator" => "separator",
        _ => "paragraph",
    }
}

/// 全文检索替换（字符索引坐标，命中上下文预览，批量替换返回新 AST）。
pub fn search_replace(ast: &BookAst, req: &SearchRequest) -> SearchReport {
    let chapter_set = match checked_search_chapter_set(ast, req) {
        Ok(set) => set,
        Err(error) => return SearchReport {
            error: Some(error.into()), matches: Vec::new(), total: 0,
            truncated: false, ast: None, replaced_blocks: 0, replacement_hold: None,
        },
    };
    let mut matches: Vec<SearchMatch> = Vec::new();
    let mut truncated = false;
    let mut replaced_blocks = 0usize;
    let mut total = 0usize;
    let matcher = match build_matcher(req) {
        Ok(matcher) if !req.query.is_empty() => matcher,
        result => return SearchReport {
            error: result.err().map(|error| error.to_string()),
            matches: Vec::new(), total: 0, truncated: false, ast: None, replaced_blocks: 0, replacement_hold: None,
        },
    };
    let mut ast_out = ast.clone();

    for (ci, ch) in ast_out.chapters.iter_mut().enumerate() {
        if chapter_set.as_ref().is_some_and(|positions| positions.binary_search(&ci).is_err()) {
            continue;
        }
        if let Some(sc) = req.scope_chapter {
            if ci != sc {
                continue;
            }
        }
        for (bi, block) in ch.blocks.iter_mut().enumerate() {
            if block.text.is_empty() || !is_searchable(&block.kind) {
                continue;
            }
            // Mutation candidates are bounded to one more range than can be
            // reviewed. Search-only still computes the exact match count.
            let cap = if req.replace { MAX_MATCHES + 1 - total } else { usize::MAX };
            let ranges = matcher.ranges(&block.text, cap);
            if ranges.is_empty() {
                continue;
            }
            if req.replace && ranges.iter().any(|(start, end)| start == end) {
                return replacement_hold(ReplacementPreviewHold::ZeroWidthMatch, Vec::new(), 0);
            }
            total += ranges.len();
            let chars: Vec<char> = block.text.chars().collect();
            // 字节偏移 → 字符索引映射。
            let byte_to_char: Vec<usize> = {
                let mut m = Vec::with_capacity(chars.len() + 1);
                for (idx, (b, _)) in block.text.char_indices().enumerate() {
                    m.push((b, idx));
                }
                m.push((block.text.len(), chars.len()));
                let mut map = vec![0usize; block.text.len() + 1];
                for (b, idx) in m {
                    map[b] = idx;
                }
                map
            };

            for (rb, re) in &ranges {
                let cs = byte_to_char[*rb];
                let ce = byte_to_char[*re];
                if matches.len() < MAX_MATCHES {
                    let before: String =
                        chars[cs.saturating_sub(CONTEXT_CHARS)..cs].iter().collect();
                    let after: String = chars[ce..(ce + CONTEXT_CHARS).min(chars.len())]
                        .iter()
                        .collect();
                    matches.push(SearchMatch {
                        chapter_index: ci,
                        block_index: bi,
                        start: cs,
                        end: ce,
                        before,
                        text: chars[cs..ce].iter().collect(),
                        after,
                        block_kind: block_kind_name(block).to_string(),
                    });
                } else {
                    truncated = true;
                }
            }

            if req.replace {
                if total > MAX_MATCHES {
                    return replacement_hold(ReplacementPreviewHold::MatchLimit, matches, total);
                }
                let new_text = matcher.replace(&block.text, &ranges, &req.replacement);
                if new_text != block.text {
                    block.text = new_text;
                    replaced_blocks += 1;
                }
            }
        }
    }

    SearchReport {
        replacement_hold: None,
        error: None,
        matches,
        total,
        truncated,
        ast: req.replace.then(|| ast_out.clone()),
        replaced_blocks,
    }
}

fn checked_search_chapter_set(ast: &BookAst, req: &SearchRequest) -> Result<Option<Vec<usize>>, &'static str> {
    use std::collections::BTreeMap;
    let Some(ids) = &req.scope_chapter_ids else { return Ok(None) };
    const INVALID: &str = "select 1–100 unique chapters in current manuscript order";
    if req.scope_chapter.is_some() || ids.is_empty() || ids.len() > 100 {
        return Err(INVALID);
    }
    let mut locations = BTreeMap::new();
    for (position, chapter) in ast.chapters.iter().enumerate() {
        locations.entry(chapter.id.as_str()).and_modify(|old| *old = None).or_insert(Some(position));
    }
    let mut positions = Vec::with_capacity(ids.len());
    for id in ids {
        if id.trim().is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
            return Err(INVALID);
        }
        let position = locations.get(id.as_str()).copied().flatten().ok_or(INVALID)?;
        if positions.last().is_some_and(|previous| position <= *previous) {
            return Err(INVALID);
        }
        positions.push(position);
    }
    Ok(Some(positions))
}

fn is_searchable(kind: &str) -> bool {
    matches!(kind, "paragraph" | "quote" | "heading")
}

/// 命中区间（字节坐标）收集器。
struct Matcher {
    inner: MatcherKind,
}

enum MatcherKind {
    Literal {
        query: String,
        folded: bool,
    },
    Regex {
        re: regex::Regex,
    },
}

impl Matcher {
    fn ranges(&self, text: &str, cap: usize) -> Vec<(usize, usize)> {
        match &self.inner {
            MatcherKind::Literal { query, folded } => {
                let hay = if *folded { text.to_lowercase() } else { text.to_string() };
                let mut out = Vec::new();
                let mut from = 0usize;
                while let Some(pos) = hay[from..].find(query.as_str()) {
                    let s = from + pos;
                    let e = s + query.len();
                    if text.is_char_boundary(s) && text.is_char_boundary(e) {
                        out.push((s, e));
                        if out.len() == cap { break; }
                    }
                    from = e.max(s + 1);
                    if from >= hay.len() {
                        break;
                    }
                }
                out
            }
            MatcherKind::Regex { re } => re
                .find_iter(text)
                .take(cap)
                .map(|m| (m.start(), m.end()))
                .collect(),
        }
    }

    fn replace(&self, text: &str, ranges: &[(usize, usize)], replacement: &str) -> String {
        match &self.inner {
            MatcherKind::Regex { re } => re.replace_all(text, replacement).into_owned(),
            MatcherKind::Literal { .. } => {
                let mut changed = String::with_capacity(text.len());
                let mut last = 0usize;
                for (start, end) in ranges {
                    changed.push_str(&text[last..*start]);
                    changed.push_str(replacement);
                    last = *end;
                }
                changed.push_str(&text[last..]);
                changed
            }
        }
    }
}

fn build_matcher(req: &SearchRequest) -> Result<Matcher, regex::Error> {
    if req.regex {
        let pattern = if req.case_insensitive {
            format!("(?i){}", req.query)
        } else {
            req.query.clone()
        };
        let re = regex::Regex::new(&pattern)?;
        return Ok(Matcher { inner: MatcherKind::Regex { re } });
    }
    Ok(Matcher {
        inner: MatcherKind::Literal {
            query: if req.case_insensitive {
                req.query.to_lowercase()
            } else {
                req.query.clone()
            },
            folded: req.case_insensitive,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockDto, ChapterDto};

    fn sample_ast() -> BookAst {
        BookAst {
            title: "测试书".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            chapters: vec![
                ChapterDto {
                    id: "c0".into(),
                    title: "第一章".into(),
                    blocks: vec![
                        BlockDto { kind: "heading".into(), level: Some(2), text: "第一章".into(), translation: None },
                        BlockDto { kind: "paragraph".into(), level: None, text: "他迫不急待地出发了。".into(), translation: None },
                    ],
                    word_count: 12,
                },
                ChapterDto {
                    id: "c1".into(),
                    title: "第二章".into(),
                    blocks: vec![
                        BlockDto { kind: "paragraph".into(), level: None, text: "中文,半角:标点!".into(), translation: None },
                    ],
                    word_count: 8,
                },
            ],
            total_blocks: 3,
            word_count: 20,
            source_kind: "edited".into(),
            source_encoding: None,
            encoding_confidence: None,
            ..Default::default()
        }
    }

    #[test]
    fn proofread_maps_patches_to_blocks() {
        let ast = sample_ast();
        let dto = run_proofread(&ast, &ProofreadOptionsDto::default());
        assert!(dto.total >= 1);
        let patch = dto
            .patches
            .iter()
            .find(|p| p.original.contains("迫不急待"))
            .expect("应检出成语错字");
        assert_eq!(patch.chapter_index, 0);
        assert_eq!(patch.block_index, 1);
        assert!(patch.actionable);
        assert!(patch.level == "L2");
    }

    #[test]
    fn verse_blocks_are_protected_from_proofread() {
        // 诗行组不参与精校改写：纵然含 L2 可检出的模式，也不产出补丁。
        let mut ast = sample_ast();
        ast.chapters[1].blocks.insert(
            0,
            BlockDto {
                kind: "verse".into(),
                level: None,
                text: "月落乌啼霜满天\n他迫不急待地赶路\n江枫渔火对愁眠".into(),
                translation: None,
            },
        );
        let dto = run_proofread(&ast, &ProofreadOptionsDto::default());
        assert!(
            dto.patches.iter().all(|p| !(p.chapter_index == 1 && p.block_index == 0)),
            "诗行组内不应产出补丁：{:?}",
            dto.patches
        );
        assert!(dto.protected_bytes >= "月落乌啼霜满天\n他迫不急待地赶路\n江枫渔火对愁眠".len());
        // 相同内容作为普通段落则照常检出。
        ast.chapters[1].blocks[0].kind = "paragraph".into();
        let dto = run_proofread(&ast, &ProofreadOptionsDto::default());
        assert!(dto
            .patches
            .iter()
            .any(|p| p.chapter_index == 1 && p.block_index == 0));
    }

    #[test]
    fn apply_patches_writes_back() {
        let ast = sample_ast();
        let dto = run_proofread(&ast, &ProofreadOptionsDto::default());
        let inputs: Vec<PatchApplyInput> = dto
            .patches
            .iter()
            .map(|p| PatchApplyInput {
                chapter_index: p.chapter_index,
                block_index: p.block_index,
                block_start: p.block_start,
                original: p.original.clone(),
                replacement: p.replacement.clone(),
            })
            .collect();
        let res = apply_proof_patches(&ast, &inputs);
        assert!(res.applied >= 1);
        assert!(res.ast.chapters[0].blocks[1].text.contains("迫不及待"));
        assert!(!res.ast.chapters[0].blocks[1].text.contains("迫不急待"));
    }


    #[test]
    fn proof_patches_avoid_relocation_and_bad_utf8_anchors() {
        let mut ast = sample_ast();
        ast.chapters[0].blocks[0].text = "雪😀 word word".into();
        let try_offset = |offset, original: &str| {
            apply_proof_patches(&ast, &[PatchApplyInput {
                chapter_index: 0, block_index: 0, block_start: offset,
                original: original.into(), replacement: Some("fixed".into()),
            }])
        };
        for (offset, original) in [(0, "word"), (4, "😀"), (usize::MAX, "word"), (0, "")] {
            let result = try_offset(offset, original);
            assert_eq!((result.applied, result.skipped), (0, 1));
            assert_eq!(result.ast.chapters[0].blocks[0].text, "雪😀 word word");
            assert!(original.is_empty() || !result.details.join("").contains(original));
        }
        assert_eq!(try_offset(13, "word").ast.chapters[0].blocks[0].text, "雪😀 word fixed");
        assert_eq!(ast.chapters[0].blocks[0].text, "雪😀 word word");
    }


    #[test]
    fn proof_transaction_rejects_overlap_and_stale_against_original_utf8_spans() {
        let mut ast = sample_ast();
        let source = "雪😀word word";
        ast.chapters[0].blocks[0].text = source.into();
        ast.chapters[0].blocks[1].text = "word".into();
        let original = serde_json::to_vec(&ast).unwrap();
        let patch = |block_index, block_start, original: &str, replacement: &str| PatchApplyInput {
            chapter_index: 0,
            block_index,
            block_start,
            original: original.into(),
            replacement: Some(replacement.into()),
        };
        let left = patch(0, 7, "word ", "left ");
        let right = patch(0, 12, "word", "right");
        let other = patch(1, 0, "word", "other");
        for batch in [
            vec![patch(0, 7, "word", "word-prefix"), other.clone(), patch(0, 7, "word", "word-tail")],
            vec![patch(0, 7, "word word", "new"), right.clone()],
            vec![right.clone(), patch(0, 4, "😀", "invalid")],
            vec![right.clone(), patch(0, 7, "", "invalid")],
        ] {
            let report = apply_proof_patches(&ast, &batch);
            assert_eq!((report.applied, report.skipped), (0, batch.len()));
            assert_eq!(serde_json::to_vec(&report.ast).unwrap(), original);
            assert!(!report.details.join(" ").contains("word"));
        }
        for batch in [
            vec![left.clone(), right.clone(), other.clone()],
            vec![other, right, left],
        ] {
            let report = apply_proof_patches(&ast, &batch);
            assert_eq!((report.applied, report.skipped), (3, 0));
            assert_eq!(report.ast.chapters[0].blocks[0].text, "雪😀left right");
            assert_eq!(report.ast.chapters[0].blocks[1].text, "other");
        }
        assert_eq!(serde_json::to_vec(&ast).unwrap(), original);
    }

    #[test]
    fn auto_fix_normalizes_punct_and_rechecks() {
        let ast = sample_ast();
        let opts = BuildOptions::default();
        let res = preflight_auto_fix(&ast, &opts);
        assert_eq!(res.applied, 1, "半角标点块应被修复");
        assert!(res.ast.chapters[1].blocks[0].text.contains('，'));
        assert_eq!(res.report.summary.errors, 0);
    }

    #[test]
    fn explicit_chapter_set_is_noncontiguous_atomic_and_order_bound() {
        let mut ast = sample_ast();
        let template = ast.chapters[0].clone();
        ast.chapters = ["a", "middle", "z"].into_iter().map(|id| {
            let mut chapter = template.clone();
            chapter.id = id.to_owned();
            chapter.blocks.truncate(1);
            chapter.blocks[0].kind = "paragraph".into();
            chapter.blocks[0].text = "文🙂原文".into();
            chapter
        }).collect();
        let mut request = SearchRequest {
            query: "原文".into(), regex: false, case_insensitive: false,
            scope_chapter: None, scope_chapter_ids: Some(vec!["a".into(), "z".into()]),
            replacement: "改文".into(), replace: false,
        };
        let found = search_replace(&ast, &request);
        assert_eq!(found.total, 2);
        assert!(found.ast.is_none());
        assert_eq!(found.matches.iter().map(|item| item.chapter_index).collect::<Vec<_>>(), [0, 2]);
        assert!(found.matches.iter().all(|item| item.start == 2));
        request.replace = true;
        let output = search_replace(&ast, &request).ast.unwrap();
        assert_eq!(output.chapters[0].blocks[0].text, "文🙂改文");
        assert_eq!(output.chapters[1], ast.chapters[1]);
        assert_eq!(output.chapters[2].blocks[0].text, "文🙂改文");
        let mut reordered = ast.clone();
        reordered.chapters.swap(0, 2);
        assert!(search_replace(&reordered, &request).error.is_some());
        let mut ambiguous = ast.clone();
        ambiguous.chapters[1].id = "a".into();
        assert!(search_replace(&ambiguous, &request).error.is_some());
        for invalid_ids in [vec![], vec!["z", "a"], vec!["a", "a"], vec!["a", "missing"], vec!["a"; 101]] {
            let mut invalid = request.clone();
            invalid.scope_chapter_ids = Some(invalid_ids.into_iter().map(str::to_owned).collect());
            let hold = search_replace(&ast, &invalid);
            assert!(hold.error.is_some());
            assert!(hold.ast.is_none());
            assert_eq!(hold.total, 0);
        }
        let mut conflict = request.clone();
        conflict.scope_chapter = Some(1);
        assert!(search_replace(&ast, &conflict).ast.is_none());
        ast.chapters[0].blocks[0].text = "原文 ".repeat(251);
        ast.chapters[2].blocks[0].text = "原文 ".repeat(250);
        let hold = search_replace(&ast, &request);
        assert_eq!(hold.replacement_hold, Some(ReplacementPreviewHold::MatchLimit));
        assert_eq!(hold.total, 501);
        assert!(hold.ast.is_none());
    }

    #[test]
    fn search_preview_and_replace() {
        let ast = sample_ast();
        let req = SearchRequest {
            query: "半角".into(),
            regex: false,
            case_insensitive: false,
            scope_chapter: Some(1),
            scope_chapter_ids: None,
            replacement: "全角".into(),
            replace: false,
        };
        let rep = search_replace(&ast, &req);
        assert_eq!(rep.matches.len(), 1);
        assert!(rep.matches[0].text == "半角");
        assert!(rep.ast.is_none());

        let mut req2 = req.clone();
        req2.replace = true;
        let rep2 = search_replace(&ast, &req2);
        assert_eq!(rep2.replaced_blocks, 1);
        let new_ast = rep2.ast.expect("替换应返回新 AST");
        assert!(new_ast.chapters[1].blocks[0].text.contains("全角"));
        assert!(!new_ast.chapters[1].blocks[0].text.contains("半角"));
    }

    #[test]
    fn regex_search_with_capture_expand() {
        let ast = sample_ast();
        let req = SearchRequest {
            query: "迫不(急)待".into(),
            regex: true,
            case_insensitive: false,
            scope_chapter: None,
            scope_chapter_ids: None,
            replacement: "迫不$1待!".into(),
            replace: true,
        };
        let rep = search_replace(&ast, &req);
        assert_eq!(rep.matches.len(), 1);
        let new_ast = rep.ast.unwrap();
        // $1 捕获原字「急」，展开为「迫不急待!」。
        assert!(new_ast.chapters[0].blocks[1].text.contains("迫不急待!"));
    }

    #[test]
    fn replacement_reports_invalid_pattern_and_counts_uncapped_matches() {
        let mut ast = sample_ast();
        ast.chapters[0].blocks[0].text = "a ".repeat(700);
        let mut req = SearchRequest {
            query: "a".into(), regex: true, case_insensitive: false,
            scope_chapter: Some(0),
            scope_chapter_ids: None, replacement: "X".into(), replace: true,
        };
        let report = search_replace(&ast, &req);
        assert_eq!(report.total, 501, "bounded replacement count is a lower bound");
        assert_eq!(report.matches.len(), 500);
        assert!(report.truncated);
        assert_eq!(report.replacement_hold, Some(ReplacementPreviewHold::MatchLimit));
        assert!(report.ast.is_none());
        req.replace = false;
        let search = search_replace(&ast, &req);
        assert!(search.total >= 700, "search only still gives the full count");
        assert!(search.truncated && search.error.is_none());
        req.replace = true;
        req.query = "(?=a)".into();
        let invalid = search_replace(&ast, &req);
        assert!(invalid.error.is_some());
        assert!(invalid.ast.is_none());
    }

    #[test]
    fn replacement_preview_boundary_and_scope_never_change_the_input() {
        for count in [499, 500, 501] {
            let mut ast = sample_ast();
            ast.chapters[0].blocks[0].text = "x".repeat(count - 1);
            ast.chapters[0].blocks[1].text = "x".to_owned();
            ast.chapters[1].blocks[0].text = "x".repeat(700);
            let source = serde_json::to_vec(&ast).unwrap();
            let req = SearchRequest {
                query: "x".into(), regex: false, case_insensitive: false,
                scope_chapter: Some(0),
                scope_chapter_ids: None, replacement: "$1".into(), replace: true,
            };
            let report = search_replace(&ast, &req);
            assert_eq!(report.total, count);
            if count == 501 {
                assert_eq!(report.replacement_hold, Some(ReplacementPreviewHold::MatchLimit));
                assert_eq!(report.replaced_blocks, 0);
                assert!(report.ast.is_none());
            } else {
                let proposed = report.ast.unwrap();
                assert_eq!(proposed.chapters[0].blocks[1].text, "$1");
                assert_eq!(proposed.chapters[1].blocks[0].text, "x".repeat(700));
                assert_eq!(report.replaced_blocks, 2);
            }
            assert_eq!(serde_json::to_vec(&ast).unwrap(), source);
        }
    }

    #[test]
    fn invisible_insertion_is_held_but_search_only_can_show_zero_width_match() {
        let mut ast = sample_ast();
        ast.chapters[0].blocks[0].text = "start".into();
        let before = serde_json::to_vec(&ast).unwrap();
        let mut req = SearchRequest {
            query: "^".into(), regex: true, case_insensitive: false,
            scope_chapter: Some(0),
            scope_chapter_ids: None, replacement: "prefix".into(), replace: true,
        };
        let report = search_replace(&ast, &req);
        assert_eq!(report.replacement_hold, Some(ReplacementPreviewHold::ZeroWidthMatch));
        assert_eq!(report.replaced_blocks, 0);
        assert!(report.ast.is_none());
        assert_eq!(serde_json::to_vec(&ast).unwrap(), before);
        req.replace = false;
        let search = search_replace(&ast, &req);
        assert!(search.total > 0 && search.error.is_none());
        assert!(search.matches.iter().all(|m| m.start == m.end));
    }

    #[test]
    fn search_scope_and_truncation() {
        let ast = sample_ast();
        let req = SearchRequest {
            query: "第".into(),
            regex: false,
            case_insensitive: false,
            scope_chapter: Some(0),
            scope_chapter_ids: None,
            replacement: String::new(),
            replace: false,
        };
        let rep = search_replace(&ast, &req);
        assert!(rep.matches.iter().all(|m| m.chapter_index == 0));
    }
}
