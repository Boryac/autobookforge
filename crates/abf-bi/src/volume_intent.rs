//! Explicit manuscript volume markers, not inferred editorial changes.
use std::collections::BTreeSet;

use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};

use crate::SourceAnchor;

const MAX_CHAPTERS: usize = 4096;
const MAX_BLOCKS: usize = 100_000;
const MAX_VOLUMES: usize = 32;
const MARKER: &str = "【分卷】";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeIntentStatus {
    #[default]
    NotDeclared,
    NeedsReview,
    Preview,
    LimitExceeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeIssueKind {
    DuplicateChapterIdentity,
    MissingFirstDeclaration,
    InvalidLabel,
    NotAtChapterStart,
    DuplicateDeclarationInChapter,
    RepeatedLabel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeIssue {
    pub kind: VolumeIssueKind,
    pub anchor: SourceAnchor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredVolume {
    pub ordinal: usize,
    pub declaration: SourceAnchor,
    pub last_chapter: SourceAnchor,
    pub chapter_count: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeIntentReport {
    pub status: VolumeIntentStatus,
    pub declarations: usize,
    pub volumes: Vec<DeclaredVolume>,
    pub issues: Vec<VolumeIssue>,
}

/// Collect only explicit paragraph markers. Their labels and prose never leave
/// this parser. Range endpoints are existing IR anchors (not offset guesses).
pub fn analyze_volume_intent(book: &Book) -> VolumeIntentReport {
    if book.chapters.len() > MAX_CHAPTERS
        || book
            .chapters
            .iter()
            .fold(0usize, |n, ch| n.saturating_add(ch.blocks.len()))
            > MAX_BLOCKS
    {
        return VolumeIntentReport {
            status: VolumeIntentStatus::LimitExceeded,
            ..Default::default()
        };
    }
    let mut report = VolumeIntentReport::default();
    let mut chapter_ids = BTreeSet::new();
    let mut labels = BTreeSet::new();
    let mut starts = Vec::new();
    for (i, chapter) in book.chapters.iter().enumerate() {
        if !chapter_ids.insert(&chapter.id) || chapter.id.trim().is_empty() {
            report.issues.push(VolumeIssue {
                kind: VolumeIssueKind::DuplicateChapterIdentity,
                anchor: SourceAnchor::new(chapter, i, None),
            });
        }
        let mut at_start = true;
        let mut seen = false;
        for (j, block) in chapter.blocks.iter().enumerate() {
            let text = block.text.trim();
            if block.kind == BlockKind::Paragraph {
                if let Some(raw) = text.strip_prefix(MARKER) {
                    report.declarations += 1;
                    if report.declarations > MAX_VOLUMES {
                        return VolumeIntentReport {
                            status: VolumeIntentStatus::LimitExceeded,
                            declarations: report.declarations,
                            ..Default::default()
                        };
                    }
                    let label = raw.trim();
                    let kind = if seen {
                        Some(VolumeIssueKind::DuplicateDeclarationInChapter)
                    } else if !at_start {
                        Some(VolumeIssueKind::NotAtChapterStart)
                    } else if label.is_empty()
                        || label.len() > 240
                        || raw.chars().any(char::is_control)
                    {
                        Some(VolumeIssueKind::InvalidLabel)
                    } else if !labels.insert(label) {
                        Some(VolumeIssueKind::RepeatedLabel)
                    } else {
                        None
                    };
                    let anchor = SourceAnchor::new(chapter, i, Some(j));
                    if let Some(kind) = kind {
                        report.issues.push(VolumeIssue { kind, anchor });
                    } else {
                        starts.push((i, anchor));
                    }
                    seen = true;
                    at_start = false;
                    continue;
                }
            }
            if !text.is_empty() && !matches!(block.kind, BlockKind::Heading { level: 1 }) {
                at_start = false;
            }
        }
    }
    if report.declarations == 0 {
        return VolumeIntentReport::default();
    }
    if starts.first().is_some_and(|(i, _)| *i != 0) {
        report.issues.push(VolumeIssue {
            kind: VolumeIssueKind::MissingFirstDeclaration,
            anchor: SourceAnchor::new(&book.chapters[0], 0, None),
        });
    }
    if !report.issues.is_empty() {
        report.status = VolumeIntentStatus::NeedsReview;
        return report;
    }
    for (idx, (from, anchor)) in starts.iter().enumerate() {
        let end = starts.get(idx + 1).map_or(book.chapters.len(), |(x, _)| *x) - 1;
        report.volumes.push(DeclaredVolume {
            ordinal: idx + 1,
            declaration: anchor.clone(),
            last_chapter: SourceAnchor::new(&book.chapters[end], end, None),
            chapter_count: end + 1 - from,
        });
    }
    report.status = VolumeIntentStatus::Preview;
    report
}
