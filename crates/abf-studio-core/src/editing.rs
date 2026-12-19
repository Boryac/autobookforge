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

/// 把采纳的补丁写回 AST。按块内字节起点从后向前应用，避免偏移失效；
/// 起点失配时回退到字符串查找，仍找不到则计入 skipped。
pub fn apply_proof_patches(ast: &BookAst, patches: &[PatchApplyInput]) -> ApplyPatchesResult {
    let mut ast = ast.clone();
    let mut sorted: Vec<&PatchApplyInput> = patches.iter().collect();
    sorted.sort_by(|a, b| {
        (b.chapter_index, b.block_index, b.block_start).cmp(&(
            a.chapter_index,
            a.block_index,
            a.block_start,
        ))
    });

    let mut applied = 0usize;
    let mut skipped = 0usize;
    let mut details = Vec::new();
    for p in sorted {
        let Some(block) = ast
            .chapters
            .get_mut(p.chapter_index)
            .and_then(|c| c.blocks.get_mut(p.block_index))
        else {
            skipped += 1;
            details.push(format!("跳过：块坐标越界 {}:{}（可能已被删除）", p.chapter_index, p.block_index));
            continue;
        };
        let replacement = p.replacement.clone().unwrap_or_default();
        let spliced = p.block_start + p.original.len() <= block.text.len()
            && block.text.is_char_boundary(p.block_start)
            && block.text.is_char_boundary(p.block_start + p.original.len())
            && block.text[p.block_start..p.block_start + p.original.len()] == *p.original;
        if spliced {
            block
                .text
                .replace_range(p.block_start..p.block_start + p.original.len(), &replacement);
            applied += 1;
            continue;
        }
        if let Some(pos) = block.text.find(p.original.as_str()) {
            block.text.replace_range(pos..pos + p.original.len(), &replacement);
            applied += 1;
        } else {
            skipped += 1;
            details.push(format!("跳过：原文已变化，未找到「{}」", p.original));
        }
    }
    ApplyPatchesResult {
        ast,
        applied,
        skipped,
        details,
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
    let ast = book_to_ast(&book, "edited", None, None);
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
    /// 按正则表达式解析（失败时回退字面量）。
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub case_insensitive: bool,
    /// 限定章节（`None` 为全书）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_chapter: Option<usize>,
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
    pub matches: Vec<SearchMatch>,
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

const MAX_MATCHES: usize = 500;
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
    let mut matches: Vec<SearchMatch> = Vec::new();
    let mut truncated = false;
    let mut replaced_blocks = 0usize;
    let mut ast_out = ast.clone();

    let matcher = build_matcher(req);
    let replacement = req.replacement.clone();

    for (ci, ch) in ast_out.chapters.iter_mut().enumerate() {
        if let Some(sc) = req.scope_chapter {
            if ci != sc {
                continue;
            }
        }
        for (bi, block) in ch.blocks.iter_mut().enumerate() {
            if block.text.is_empty() || !is_searchable(&block.kind) {
                continue;
            }
            let ranges = matcher.ranges(&block.text);
            if ranges.is_empty() {
                continue;
            }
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
                let mut new_text = String::with_capacity(block.text.len());
                let mut last = 0usize;
                for (rb, re) in &ranges {
                    new_text.push_str(&block.text[last..*rb]);
                    new_text.push_str(&matcher.expand(&block.text[*rb..*re], &replacement));
                    last = *re;
                }
                new_text.push_str(&block.text[last..]);
                if new_text != block.text {
                    block.text = new_text;
                    replaced_blocks += 1;
                }
            }
        }
    }

    let total = matches.len();
    SearchReport {
        matches,
        total,
        truncated,
        ast: req.replace.then(|| ast_out.clone()),
        replaced_blocks,
    }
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
    fn ranges(&self, text: &str) -> Vec<(usize, usize)> {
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
                .map(|m| (m.start(), m.end()))
                .collect(),
        }
    }

    fn expand(&self, matched: &str, replacement: &str) -> String {
        match &self.inner {
            MatcherKind::Regex { re } => re
                .replace(matched, replacement)
                .to_string(),
            MatcherKind::Literal { .. } => replacement.to_string(),
        }
    }
}

fn build_matcher(req: &SearchRequest) -> Matcher {
    if req.regex {
        let pattern = if req.case_insensitive {
            format!("(?i){}", req.query)
        } else {
            req.query.clone()
        };
        if let Ok(re) = regex::Regex::new(&pattern) {
            return Matcher {
                inner: MatcherKind::Regex { re },
            };
        }
    }
    Matcher {
        inner: MatcherKind::Literal {
            query: if req.case_insensitive {
                req.query.to_lowercase()
            } else {
                req.query.clone()
            },
            folded: req.case_insensitive,
        },
    }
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
    fn auto_fix_normalizes_punct_and_rechecks() {
        let ast = sample_ast();
        let opts = BuildOptions::default();
        let res = preflight_auto_fix(&ast, &opts);
        assert_eq!(res.applied, 1, "半角标点块应被修复");
        assert!(res.ast.chapters[1].blocks[0].text.contains('，'));
        assert_eq!(res.report.summary.errors, 0);
    }

    #[test]
    fn search_preview_and_replace() {
        let ast = sample_ast();
        let req = SearchRequest {
            query: "半角".into(),
            regex: false,
            case_insensitive: false,
            scope_chapter: Some(1),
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
    fn search_scope_and_truncation() {
        let ast = sample_ast();
        let req = SearchRequest {
            query: "第".into(),
            regex: false,
            case_insensitive: false,
            scope_chapter: Some(0),
            replacement: String::new(),
            replace: false,
        };
        let rep = search_replace(&ast, &req);
        assert!(rep.matches.iter().all(|m| m.chapter_index == 0));
    }
}
