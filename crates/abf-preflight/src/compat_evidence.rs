//! Explicit reader versions and user-supplied fixture observations.
//! An observation is provenance, not hardware verification by this program.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::compat::CompatStatus;

pub const FEATURE_IDS: &[&str] = &[
    "epub3",
    "vertical",
    "ruby",
    "footnotes",
    "verse",
    "semantic_blocks",
    "bilingual",
    "multi_column",
    "custom_fonts",
];

pub const READERS: &[(&str, &str, &str)] = &[
    ("kindle", "Kindle", "Kindle"),
    ("apple-books", "Apple Books", "Apple Books"),
    ("wechat-read", "微信读书", "WeChat Read"),
    ("jd-read", "京东读书", "JD Read"),
    ("ireader", "掌阅 iReader", "iReader"),
    ("kobo", "Kobo", "Kobo"),
    ("thorium", "Thorium", "Thorium"),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReaderWorkflow {
    #[default]
    Unspecified,
    NativeEpub,
    ConvertedEpub,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderTarget {
    pub reader_id: String,
    pub version: Option<String>,
    /// Device/OS or emulator configuration; must be exact for fixture binding.
    pub platform: Option<String>,
    #[serde(default)]
    pub workflow: ReaderWorkflow,
}

impl ReaderTarget {
    pub fn unspecified(reader_id: impl Into<String>) -> Self {
        Self {
            reader_id: reader_id.into(),
            version: None,
            platform: None,
            workflow: ReaderWorkflow::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureMethod {
    ReportedHardware,
    ReportedEmulator,
    ReportedReaderApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderFixtureObservation {
    pub target: ReaderTarget,
    pub feature: String,
    /// Caller-supplied reference to the actual test book/fixture.
    pub fixture_id: String,
    /// Caller-supplied reference to the record describing how the fixture was tested.
    pub observation_id: String,
    pub method: FixtureMethod,
    pub status: CompatStatus,
    pub notes: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompatEvidence {
    #[default]
    Unverified,
    StaticEstimate,
    ReportedFixture {
        fixture_id: String,
        observation_id: String,
        method: FixtureMethod,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompatEvidenceError {
    #[error("expected 1..=40 unique reader targets and at most 500 fixture observations")]
    TooManyRecords,
    #[error("unknown reader ID: {0}")]
    UnknownReader(String),
    #[error("blank or oversized reader version / platform")]
    InvalidTarget,
    #[error("duplicate reader target")]
    DuplicateTarget,
    #[error("unknown EPUB compatibility feature: {0}")]
    UnknownFeature(String),
    #[error("fixture requires an explicit version, platform, workflow, references and a determinate status")]
    InvalidFixture,
    #[error("multiple observations for the same exact target and feature")]
    DuplicateObservation,
}

pub fn default_reader_targets() -> Vec<ReaderTarget> {
    READERS
        .iter()
        .take(5)
        .map(|(id, _, _)| ReaderTarget::unspecified(*id))
        .collect()
}

pub(crate) fn reader_names(id: &str) -> Option<(&'static str, &'static str)> {
    READERS
        .iter()
        .find(|(reader, _, _)| *reader == id)
        .map(|(_, zh, en)| (*zh, *en))
}

type FixtureIndex<'a> = BTreeMap<(&'a ReaderTarget, &'a str), &'a ReaderFixtureObservation>;

pub(crate) fn fixture_index<'a>(
    targets: &[ReaderTarget],
    observations: &'a [ReaderFixtureObservation],
) -> Result<FixtureIndex<'a>, CompatEvidenceError> {
    if targets.is_empty() || targets.len() > 40 || observations.len() > 500 {
        return Err(CompatEvidenceError::TooManyRecords);
    }
    let mut seen = BTreeSet::new();
    for target in targets {
        validate_target(target)?;
        if !seen.insert(target) {
            return Err(CompatEvidenceError::DuplicateTarget);
        }
    }

    let mut fixtures = BTreeMap::new();
    for item in observations {
        validate_target(&item.target)?;
        if !FEATURE_IDS.contains(&item.feature.as_str()) {
            return Err(CompatEvidenceError::UnknownFeature(item.feature.clone()));
        }
        if item.target.version.is_none()
            || item.target.platform.is_none()
            || item.target.workflow == ReaderWorkflow::Unspecified
            || !is_label(&item.fixture_id, 256)
            || !is_label(&item.observation_id, 256)
            || !is_label(&item.notes, 2_048)
            || item.status == CompatStatus::Unknown
        {
            return Err(CompatEvidenceError::InvalidFixture);
        }
        if fixtures
            .insert((&item.target, item.feature.as_str()), item)
            .is_some()
        {
            return Err(CompatEvidenceError::DuplicateObservation);
        }
    }
    Ok(fixtures)
}

fn validate_target(target: &ReaderTarget) -> Result<(), CompatEvidenceError> {
    if reader_names(&target.reader_id).is_none() {
        return Err(CompatEvidenceError::UnknownReader(target.reader_id.clone()));
    }
    if target.version.as_ref().is_some_and(|s| !is_label(s, 96))
        || target.platform.as_ref().is_some_and(|s| !is_label(s, 160))
    {
        return Err(CompatEvidenceError::InvalidTarget);
    }
    Ok(())
}

fn is_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && value.trim() == value
}
