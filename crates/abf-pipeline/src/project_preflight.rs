//! Read-only configured publishing checks using the existing bounded source
//! ingest and native preflight. No output probing, renderer invocation or write.
use super::*;
use abf_export::{check_channel, IssueSeverity};
use std::collections::BTreeSet;

#[derive(Serialize)]
pub struct ProjectPreflightReport {
    pub schema_version: u8,
    pub read_only: bool,
    pub publication_approved: bool,
    pub renderers_run: bool,
    pub ready_for_export_review: bool,
    pub inputs_blake3: String,
    pub original_content_gate: ContentGate,
    pub action_items: ActionItems,
    pub formats: Vec<ConfiguredFormat>,
    pub channel: Option<OfflineChannel>,
    pub configured_sample_chapters: Option<usize>,
    pub fix_preview: Option<FixPreview>,
}

#[derive(Serialize)]
pub struct ConfiguredFormat {
    pub format: &'static str,
    pub channel_compatible: Option<bool>,
    pub renderer: &'static str,
}

#[derive(Serialize)]
pub struct OfflineChannel {
    pub id: &'static str,
    pub issues: Vec<OfflineIssue>,
}

#[derive(Serialize)]
pub struct OfflineIssue {
    pub field: String,
    pub severity: IssueSeverity,
}

#[derive(Serialize)]
pub struct FixPreview {
    pub applied: usize,
    pub skipped: usize,
    pub committed: bool,
    pub recheck: Option<ContentGate>,
}

const MAX_ACTION_ITEMS: usize = 64;

#[derive(Serialize)]
pub struct ActionItems {
    pub location_basis: &'static str,
    pub total: usize,
    pub truncated: bool,
    pub items: Vec<PreflightAction>,
}

#[derive(Serialize)]
pub struct PreflightAction {
    pub code: &'static str,
    pub severity: Severity,
    pub repair_hint: &'static str,
    pub location: Option<NormalizedOrdinal>,
}

#[derive(Serialize)]
pub struct NormalizedOrdinal {
    pub chapter_ordinal: usize,
    pub block_ordinal: Option<usize>,
}

fn normalized_ordinal(
    book: &abf_ir::Book,
    location: &abf_preflight::Location,
) -> Option<NormalizedOrdinal> {
    fn index(raw: &str) -> Option<usize> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        raw.parse().ok()
    }

    if location.doc != "book" {
        return None;
    }
    let (chapter_raw, suffix) = location
        .node
        .as_deref()?
        .strip_prefix("chapter[")?
        .split_once(']')?;
    let chapter_idx = index(chapter_raw)?;
    let chapter = book.chapters.get(chapter_idx)?;
    let block_ordinal = if suffix.is_empty() {
        None
    } else {
        let idx = index(suffix.strip_prefix(".block[")?.strip_suffix(']')?)?;
        chapter.blocks.get(idx)?;
        Some(idx + 1)
    };
    Some(NormalizedOrdinal {
        chapter_ordinal: chapter_idx + 1,
        block_ordinal,
    })
}

fn describe_diagnostic(code: &str) -> (&'static str, &'static str) {
    match code {
        "EmptyBook" => ("EmptyBook", "check_chapter_sources"),
        "MissingTitle" => ("MissingTitle", "fill_book_title"),
        "EmptyChapter" => ("EmptyChapter", "review_empty_chapter"),
        "HeadingSkip" => ("HeadingSkip", "review_heading_hierarchy"),
        "EncodingReplacement" => ("EncodingReplacement", "reimport_source_encoding"),
        "HalfwidthPunct" => ("HalfwidthPunct", "preview_low_risk_punctuation"),
        "LongParagraph" => ("LongParagraph", "review_paragraph_breaks"),
        "LicenseTier" => ("LicenseTier", "verify_commercial_asset_licenses"),
        "ProofreadResidual" => ("ProofreadResidual", "review_proofreading"),
        _ => ("OtherPreflight", "review_original_preflight"),
    }
}

pub(super) fn project_actions(
    book: &abf_ir::Book,
    gate: &abf_preflight::GateReport,
) -> ActionItems {
    let mut items = Vec::with_capacity(MAX_ACTION_ITEMS.min(gate.diagnostics.len()));
    // Errors always precede warnings and then notices. Within each tier,
    // document-wide actions precede node actions; source order is otherwise stable.
    'severity: for severity in [Severity::Error, Severity::Warning, Severity::Info] {
        for document_wide in [true, false] {
            for diagnostic in gate
                .diagnostics
                .iter()
                .filter(|item| item.severity == severity)
            {
                let location = normalized_ordinal(book, &diagnostic.location);
                if location.is_none() != document_wide {
                    continue;
                }
                let (code, repair_hint) = describe_diagnostic(&diagnostic.code);
                items.push(PreflightAction {
                    code,
                    severity,
                    repair_hint,
                    location,
                });
                if items.len() == MAX_ACTION_ITEMS {
                    break 'severity;
                }
            }
        }
    }
    ActionItems {
        location_basis: "normalized_book_ordinals",
        total: gate.diagnostics.len(),
        truncated: gate.diagnostics.len() > items.len(),
        items,
    }
}

/// Reuse the bounded Bookfile source parser for a no-write inspection of an
/// explicitly selected project. Readiness is static checks on original bytes;
/// simulated fixes do not grant readiness or become an export input.
pub fn preflight_configured_project(
    path: &Path,
    simulate_fix: bool,
) -> Result<ProjectPreflightReport, BatchContentError> {
    let (base, config, bytes) = load_bounded_project(path)?;
    let (request, inputs) = prepare_bounded_request(&config, &base, &bytes, MAX_TOTAL)?;
    let options = PreflightOptions {
        commercial: request.commercial,
        run_proofread: false,
        ..Default::default()
    };
    let native_gate = PreflightCenter::run(&request.book, &options);
    let original_content_gate = content_counts(&native_gate);
    let action_items = project_actions(&request.book, &native_gate);
    let fix_preview = simulate_fix.then(|| {
        let mut proposed = request.book.clone();
        let outcome = abf_preflight::FixBusExec::auto_fix(&mut proposed, &native_gate);
        let recheck = (outcome.skipped == 0)
            .then(|| content_counts(&PreflightCenter::run(&proposed, &options)));
        FixPreview {
            applied: outcome.applied,
            skipped: outcome.skipped,
            committed: false,
            recheck,
        }
    });

    let (formats, channel) = offline_review_parts(&request);
    let ready_for_export_review =
        original_content_gate.ready && offline_checks_allow(&formats, channel.as_ref());
    Ok(ProjectPreflightReport {
        schema_version: 1,
        read_only: true,
        publication_approved: false,
        renderers_run: false,
        ready_for_export_review,
        inputs_blake3: inputs.fingerprint.finalize().to_hex().to_string(),
        original_content_gate,
        action_items,
        formats,
        channel,
        configured_sample_chapters: request.sample_chapters,
        fix_preview,
    })
}

pub(super) fn offline_review_parts(
    request: &BuildRequest,
) -> (Vec<ConfiguredFormat>, Option<OfflineChannel>) {
    let channel = request.channel.map(|profile| OfflineChannel {
        id: profile.id(),
        issues: check_channel(&request.book, profile)
            .into_iter()
            .map(|issue| OfflineIssue {
                field: issue.field,
                severity: issue.severity,
            })
            .collect(),
    });
    let mut seen = BTreeSet::new();
    let formats: Vec<_> = request
        .formats
        .iter()
        .map(|format| format.extension())
        .filter(|format| seen.insert(*format))
        .map(|format| ConfiguredFormat {
            format,
            channel_compatible: request
                .channel
                .map(|channel| channel.formats().contains(&format)),
            renderer: "not_checked",
        })
        .collect();
    (formats, channel)
}

pub(super) fn offline_checks_allow(
    formats: &[ConfiguredFormat],
    channel: Option<&OfflineChannel>,
) -> bool {
    !formats.is_empty()
        && formats
            .iter()
            .all(|format| format.channel_compatible != Some(false))
        && channel.is_none_or(|profile| {
            !profile
                .issues
                .iter()
                .any(|issue| issue.severity == IssueSeverity::Error)
        })
}
