//! 阅读器兼容性矩阵（PRD #25）。静态估计与指定版本样张观察相互独立。

use std::collections::BTreeMap;

use abf_ir::{Block, BlockKind, Book, Span};
use serde::{Deserialize, Serialize};

use crate::compat_evidence::{
    default_reader_targets, fixture_index, reader_names, CompatEvidence, CompatEvidenceError,
    ReaderFixtureObservation, ReaderTarget, FEATURE_IDS,
};

/// 单格兼容状态：没有观察不能算通过。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompatStatus {
    Pass,
    Warn,
    Fail,
    Unknown,
}

impl CompatStatus {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Pass => "OK",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
            Self::Unknown => "?",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderProfile {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ReaderTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatCell {
    pub status: CompatStatus,
    pub note: String,
    #[serde(default)]
    pub evidence: CompatEvidence,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatScope {
    Package,
    Template,
    #[default]
    Manuscript,
}

/// Indices refer to the Book IR; source_span is included only if carried by the block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatLocation {
    pub chapter_index: usize,
    pub chapter_id: String,
    pub chapter_title: String,
    pub section_title: String,
    pub block_index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatRow {
    pub feature: String,
    pub label_zh: String,
    pub label_en: String,
    pub cells: Vec<CompatCell>,
    #[serde(default)]
    pub scope: CompatScope,
    /// Number of detected IR blocks using the feature. Locations may be capped.
    #[serde(default)]
    pub occurrences: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<CompatLocation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatMatrix {
    pub readers: Vec<ReaderProfile>,
    pub rows: Vec<CompatRow>,
    pub passed: usize,
    pub warned: usize,
    pub failed: usize,
    #[serde(default)]
    pub unknown: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FeatureFlags {
    pub vertical: bool,
    pub ruby: bool,
    pub footnotes: bool,
    pub verse: bool,
    pub semantic_blocks: bool,
    pub bilingual: bool,
    pub multi_column: bool,
    pub custom_fonts: bool,
}

impl FeatureFlags {
    pub fn detect(book: &Book) -> Self {
        let mut result = Self::default();
        for block in book.chapters.iter().flat_map(|c| &c.blocks) {
            let local = block_flags(block);
            result.verse |= local.verse;
            result.semantic_blocks |= local.semantic_blocks;
            result.bilingual |= local.bilingual;
            result.footnotes |= local.footnotes;
            result.ruby |= local.ruby;
        }
        result
    }

    fn supports(self, feature: &str) -> bool {
        match feature {
            "epub3" => true,
            "vertical" => self.vertical,
            "ruby" => self.ruby,
            "footnotes" => self.footnotes,
            "verse" => self.verse,
            "semantic_blocks" => self.semantic_blocks,
            "bilingual" => self.bilingual,
            "multi_column" => self.multi_column,
            "custom_fonts" => self.custom_fonts,
            _ => false,
        }
    }
}

fn block_flags(block: &Block) -> FeatureFlags {
    let text = block.text.as_str();
    FeatureFlags {
        verse: matches!(block.kind, BlockKind::Verse),
        semantic_blocks: matches!(
            block.kind,
            BlockKind::Dialogue
                | BlockKind::StageDirection
                | BlockKind::Exercise
                | BlockKind::KnowledgeBox
                | BlockKind::Sidebar
        ),
        bilingual: block
            .translation
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty()),
        footnotes: text.starts_with("注：") || text.starts_with("注:") || numeric_note_marker(text),
        ruby: looks_ruby(text),
        ..Default::default()
    }
}

fn numeric_note_marker(text: &str) -> bool {
    text.match_indices("[^").any(|(start, _)| {
        let tail = &text[start + 2..];
        let len = tail.bytes().take_while(u8::is_ascii_digit).count();
        len > 0 && tail.as_bytes().get(len) == Some(&b']')
    })
}

fn looks_ruby(text: &str) -> bool {
    let mut chars = text.chars();
    let mut prev = None;
    let mut in_ruby = false;
    let mut has_latin = false;
    for ch in &mut chars {
        if ch == '(' {
            in_ruby = prev.is_some_and(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
            has_latin = false;
        } else if in_ruby {
            if ch == ')' {
                if has_latin {
                    return true;
                }
                in_ruby = false;
            } else if ch.is_ascii_alphabetic() {
                has_latin = true;
            }
        }
        prev = Some(ch);
    }
    false
}

const MAX_LOCATIONS: usize = 32;
type Locations = BTreeMap<&'static str, (usize, Vec<CompatLocation>)>;

fn feature_locations(book: &Book) -> Locations {
    let mut usage = Locations::new();
    for (chapter_index, chapter) in book.chapters.iter().enumerate() {
        let mut section_title = chapter.title.as_str();
        for (block_index, block) in chapter.blocks.iter().enumerate() {
            if matches!(block.kind, BlockKind::Heading { .. }) && !block.text.trim().is_empty() {
                section_title = &block.text;
            }
            let flags = block_flags(block);
            for feature in ["ruby", "footnotes", "verse", "semantic_blocks", "bilingual"] {
                if !flags.supports(feature) {
                    continue;
                }
                let (count, locations) = usage.entry(feature).or_default();
                *count += 1;
                if locations.len() < MAX_LOCATIONS {
                    locations.push(CompatLocation {
                        chapter_index,
                        chapter_id: chapter.id.clone(),
                        chapter_title: chapter.title.clone(),
                        section_title: section_title.to_string(),
                        block_index,
                        source_span: block.span,
                    });
                }
            }
        }
    }
    usage
}

fn static_risk(feature: &str, reader: &str) -> Option<&'static str> {
    match (feature, reader) {
        ("vertical", "kindle") => Some("竖排另有转换风险；用目标工作流核对字向和分页"),
        ("footnotes", "kindle" | "wechat-read") => Some("用目标版本核对脚注弹窗、跳转和返回"),
        ("multi_column", "kindle" | "wechat-read" | "jd-read") => {
            Some("用目标版本核对多栏回退和阅读顺序")
        }
        ("custom_fonts", "kindle") => Some("用目标工作流核对内嵌字体是否发生回退"),
        _ => None,
    }
}

fn feature_label(feature: &str) -> (&'static str, &'static str, CompatScope) {
    use CompatScope::{Manuscript, Package, Template};
    match feature {
        "epub3" => ("EPUB 3.3 基础结构", "EPUB 3.3 baseline", Package),
        "vertical" => ("中文竖排 Vertical-RL", "Vertical-RL", Template),
        "ruby" => ("注音 Ruby", "Ruby annotations", Manuscript),
        "footnotes" => ("脚注 / 尾注", "Footnotes / endnotes", Manuscript),
        "verse" => ("诗行组按行排布", "Verse line breaks", Manuscript),
        "semantic_blocks" => (
            "语义块（对白 / 习题 / 知识点框 / 旁注）",
            "Semantic blocks",
            Manuscript,
        ),
        "bilingual" => ("双语对照", "Bilingual pairing", Manuscript),
        "multi_column" => ("多栏流式（column-count）", "Multi-column flow", Template),
        "custom_fonts" => ("自定义字体族", "Custom font stacks", Template),
        _ => ("其它", "Other", Manuscript),
    }
}

/// Static screening using default target families; no capability is marked passed
/// without a fixture for an explicitly identified reader and workflow.
pub fn analyze(book: &Book, flags: FeatureFlags) -> CompatMatrix {
    analyze_with_evidence(book, flags, &default_reader_targets(), &[])
        .expect("built-in reader family entries are valid by construction")
}

/// Assess enabled content and read user-supplied fixture records without network
/// or file access. A fixture result applies only to its exact reader/version/
/// platform/workflow/feature, and is not certification of the whole manuscript.
pub fn analyze_with_evidence(
    book: &Book,
    flags: FeatureFlags,
    targets: &[ReaderTarget],
    observations: &[ReaderFixtureObservation],
) -> Result<CompatMatrix, CompatEvidenceError> {
    let indexed = fixture_index(targets, observations)?;
    let mut usage = feature_locations(book);
    let readers = targets
        .iter()
        .map(|target| {
            let (zh, en) =
                reader_names(&target.reader_id).expect("targets validated by fixture_index");
            let display = |name: &str| {
                target
                    .version
                    .as_ref()
                    .map_or_else(|| name.to_string(), |version| format!("{name} {version}"))
            };
            ReaderProfile {
                id: target.reader_id.clone(),
                name_zh: display(zh),
                name_en: display(en),
                target: Some(target.clone()),
            }
        })
        .collect();
    let (mut passed, mut warned, mut failed, mut unknown) = (0, 0, 0, 0);
    let mut rows = Vec::new();
    for &feature in FEATURE_IDS {
        if !flags.supports(feature) && !usage.contains_key(feature) {
            continue;
        }
        let (label_zh, label_en, scope) = feature_label(feature);
        let (occurrences, locations) = usage.remove(feature).unwrap_or_default();
        let cells = targets
            .iter()
            .map(|target| {
                let (status, note, evidence) = match indexed.get(&(target, feature)) {
                    Some(item) => (
                        item.status,
                        format!("据所提交的样张观察（不等于本书实机验收）：{}", item.notes),
                        CompatEvidence::ReportedFixture {
                            fixture_id: item.fixture_id.clone(),
                            observation_id: item.observation_id.clone(),
                            method: item.method,
                        },
                    ),
                    None => match static_risk(feature, &target.reader_id) {
                        Some(note) => (
                            CompatStatus::Warn,
                            format!("静态风险提示，未验证：{note}"),
                            CompatEvidence::StaticEstimate,
                        ),
                        None => (
                            CompatStatus::Unknown,
                            "无匹配版本与工作流的样张观察；未验证".to_string(),
                            CompatEvidence::Unverified,
                        ),
                    },
                };
                match status {
                    CompatStatus::Pass => passed += 1,
                    CompatStatus::Warn => warned += 1,
                    CompatStatus::Fail => failed += 1,
                    CompatStatus::Unknown => unknown += 1,
                }
                CompatCell {
                    status,
                    note,
                    evidence,
                }
            })
            .collect();
        rows.push(CompatRow {
            feature: feature.to_string(),
            label_zh: label_zh.to_string(),
            label_en: label_en.to_string(),
            cells,
            scope,
            occurrences,
            locations,
        });
    }
    Ok(CompatMatrix {
        readers,
        rows,
        passed,
        warned,
        failed,
        unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat_evidence::{FixtureMethod, ReaderWorkflow};
    use abf_ir::{Block, BookMeta, Chapter};

    fn fixture_book() -> Book {
        let mut book = Book::new(BookMeta {
            title: "兼容性测试".into(),
            ..Default::default()
        });
        let mut ch = Chapter::new("c0", "第一章");
        ch.push(Block::heading(2, "专题"));
        ch.push(Block::paragraph("注：这是一个脚注。").with_span(Span::new(40, 70)));
        ch.push(Block::verse(["白日依山尽", "黄河入海流"]));
        ch.push(Block::exercise("【习题】仿写。"));
        book.push(ch);
        book
    }

    fn test_target(version: &str, workflow: ReaderWorkflow) -> ReaderTarget {
        ReaderTarget {
            reader_id: "kindle".into(),
            version: Some(version.into()),
            platform: Some("Synthetic test environment".into()),
            workflow,
        }
    }

    #[test]
    fn static_estimates_never_assert_support_and_detect_real_source_anchors() {
        let book = fixture_book();
        let mut flags = FeatureFlags::detect(&book);
        assert!(flags.footnotes && flags.verse && flags.semantic_blocks);
        flags.vertical = true;
        let m = analyze(&book, flags);
        assert_eq!(m.readers.len(), 5);
        assert_eq!(
            m.rows
                .iter()
                .map(|r| r.feature.as_str())
                .collect::<Vec<_>>(),
            ["epub3", "vertical", "footnotes", "verse", "semantic_blocks"]
        );
        let footnotes = &m.rows[2];
        assert_eq!(footnotes.cells[0].status, CompatStatus::Warn);
        assert_eq!(footnotes.cells[0].evidence, CompatEvidence::StaticEstimate);
        assert_eq!(footnotes.cells[1].status, CompatStatus::Unknown);
        assert_eq!(footnotes.locations[0].chapter_id, "c0");
        assert_eq!(footnotes.locations[0].section_title, "专题");
        assert_eq!(footnotes.locations[0].block_index, 1);
        assert_eq!(footnotes.locations[0].source_span, Some(Span::new(40, 70)));
        assert_eq!(m.rows[0].scope, CompatScope::Package);
        assert_eq!(m.rows[1].scope, CompatScope::Template);
        assert!(m.rows[1].locations.is_empty());
        assert_eq!(m.passed, 0);
        assert_eq!(m.warned + m.unknown, m.rows.len() * m.readers.len());
    }

    #[test]
    fn fixture_only_applies_to_exact_version_platform_workflow_and_feature() {
        let book = fixture_book();
        let a = test_target("TEST-v1", ReaderWorkflow::ConvertedEpub);
        let b = test_target("TEST-v2", ReaderWorkflow::ConvertedEpub);
        let c = test_target("TEST-v1", ReaderWorkflow::NativeEpub);
        let mut d = a.clone();
        d.platform = Some("Different synthetic platform".into());
        let fixture = ReaderFixtureObservation {
            target: a.clone(),
            feature: "footnotes".into(),
            fixture_id: "unit-test-sample".into(),
            observation_id: "unit-test-observation".into(),
            method: FixtureMethod::ReportedEmulator,
            status: CompatStatus::Fail,
            notes: "Synthetic failure".into(),
        };
        let m = analyze_with_evidence(
            &book,
            FeatureFlags::default(),
            &[a.clone(), b, c, d],
            std::slice::from_ref(&fixture),
        )
        .unwrap();
        let footnotes = m.rows.iter().find(|r| r.feature == "footnotes").unwrap();
        assert_eq!(footnotes.cells[0].status, CompatStatus::Fail);
        assert_eq!(m.failed, 1);
        assert!(matches!(
            footnotes.cells[0].evidence,
            CompatEvidence::ReportedFixture { .. }
        ));
        assert!(footnotes.cells[1..]
            .iter()
            .all(|c| c.status == CompatStatus::Warn));
        assert!(m.rows[0]
            .cells
            .iter()
            .all(|c| c.status == CompatStatus::Unknown));
        assert!(matches!(
            analyze_with_evidence(
                &book,
                FeatureFlags::default(),
                std::slice::from_ref(&a),
                &[fixture.clone(), fixture.clone()]
            ),
            Err(CompatEvidenceError::DuplicateObservation)
        ));
        let mut invalid = fixture;
        invalid.target.version = None;
        assert!(matches!(
            analyze_with_evidence(&book, FeatureFlags::default(), &[a], &[invalid]),
            Err(CompatEvidenceError::InvalidFixture)
        ));
    }

    #[test]
    fn false_markers_do_not_create_rows_and_location_lists_are_bounded() {
        let mut book = fixture_book();
        let ch = &mut book.chapters[0];
        ch.push(Block::paragraph("普通说明 (unrelated) 和不完整的 [^foo]"));
        assert!(!FeatureFlags::detect(&book).ruby);
        for _ in 0..40 {
            book.chapters[0].push(Block::paragraph("正文[^1]"));
        }
        let report = analyze(&book, FeatureFlags::default());
        let notes = report
            .rows
            .iter()
            .find(|r| r.feature == "footnotes")
            .unwrap();
        assert_eq!(notes.occurrences, 41);
        assert_eq!(notes.locations.len(), 32);
        assert_eq!(notes.locations[1].source_span, None);
        let empty = analyze(&Book::new(BookMeta::default()), FeatureFlags::default());
        assert_eq!(empty.rows.len(), 1);
        assert_eq!(empty.unknown, 5);
    }
}
