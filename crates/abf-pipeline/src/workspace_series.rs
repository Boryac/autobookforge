//! Offline explicit workspace-series builds based on one owned configuration
//! and source snapshot per selected member. No source configuration writeback.
use super::*;
use abf_project::{workspace::RecipeFieldOrigin, Workspace, WorkspaceBook};
use std::collections::BTreeSet;

const MAX_MEMBERS: usize = 8;
const MAX_SERIES_SOURCE: usize = 32 * MIB;

#[derive(Debug, Error)]
pub enum WorkspaceSeriesError {
    #[error(transparent)]
    Input(#[from] BatchContentError),
    #[error("unknown, empty, or oversized series; select 1–8 registered members")]
    Selection,
    #[error("select one exact registered workspace book")]
    SingleSelection,
    #[error("workspace catalog could not be validated")]
    Catalog,
    #[error("selected member {id} could not be prepared: {error}")]
    Member {
        id: String,
        error: BatchContentError,
    },
    #[error("selected member {0} has an invalid effective Bookfile")]
    EffectiveBook(String),
    #[error("series preflight found a blocking issue; no output was created")]
    NotReady,
    #[error(
        "select a new local run directory outside the workspace, with an existing ordinary parent"
    )]
    Destination,
    #[error("series run did not finish; its isolated directory remains marked INCOMPLETE")]
    Incomplete,
}

#[derive(Serialize)]
pub struct SeriesMemberPlan {
    pub id: String,
    pub title: String,
    pub series_name: Option<String>,
    pub publisher: Option<String>,
    pub template: Option<String>,
    pub inputs_blake3: String,
    pub gate: ContentGate,
}

#[derive(Serialize)]
pub struct SeriesBuildArtifact {
    pub id: String,
    pub epub: String,
}

pub struct PreparedWorkspaceSeries {
    root: PathBuf,
    id: String,
    name: String,
    members: Vec<(SeriesMemberPlan, PreparedBatchContent)>,
}

impl PreparedWorkspaceSeries {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ready(&self) -> bool {
        self.members
            .iter()
            .all(|(plan, _)| plan.gate.ready && plan.gate.errors.is_empty())
    }

    pub fn members(&self) -> impl ExactSizeIterator<Item = &SeriesMemberPlan> {
        self.members.iter().map(|(plan, _)| plan)
    }

    /// Build the exact owned review on a local output that did not previously
    /// exist. A processing failure does not get a completed report; the newly
    /// owned directory stays marked INCOMPLETE, with no automatic cleanup.
    pub fn build(
        self,
        destination: &Path,
    ) -> Result<Vec<SeriesBuildArtifact>, WorkspaceSeriesError> {
        if !self.ready() {
            return Err(WorkspaceSeriesError::NotReady);
        }
        let chosen = check_local_selection(destination)?;
        let name = chosen
            .file_name()
            .filter(|name| ordinary_name(name))
            .ok_or(WorkspaceSeriesError::Destination)?;
        let parent = chosen.parent().ok_or(WorkspaceSeriesError::Destination)?;
        if !ordinary_path(parent)?.is_dir() {
            return Err(WorkspaceSeriesError::Destination);
        }

        #[cfg(windows)]
        let _pins = receipt::recovery_windows::pin_dirs(parent)?;
        let parent = parent
            .canonicalize()
            .map_err(|_| WorkspaceSeriesError::Destination)?;
        if parent.starts_with(&self.root) {
            return Err(WorkspaceSeriesError::Destination);
        }
        let run = parent.join(name);
        fs::create_dir(&run).map_err(|_| WorkspaceSeriesError::Destination)?;
        let marker = run.join("INCOMPLETE");
        let mut status = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&marker)
            .map_err(|_| WorkspaceSeriesError::Incomplete)?;
        status
            .write_all(
                b"Local workspace series; outputs are unverified until this marker is removed.\n",
            )
            .and_then(|_| status.sync_all())
            .map_err(|_| WorkspaceSeriesError::Incomplete)?;
        drop(status);
        let mut outputs = Vec::with_capacity(self.members.len());
        for (plan, mut prepared) in self.members {
            let member_dir = format!("book-{}", plan.id);
            prepared.request.out_dir = run.join(&member_dir);
            fs::create_dir(&prepared.request.out_dir)
                .map_err(|_| WorkspaceSeriesError::Incomplete)?;
            let result = super::super::build_book(&prepared.request)
                .map_err(|_| WorkspaceSeriesError::Incomplete)?;
            let epub = result
                .epub
                .filter(|file| {
                    file.parent() == Some(prepared.request.out_dir.as_path())
                        && result.pdf.is_none()
                })
                .ok_or(WorkspaceSeriesError::Incomplete)?;
            let leaf = epub
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| ordinary_name(n.as_ref()))
                .ok_or(WorkspaceSeriesError::Incomplete)?;
            outputs.push(SeriesBuildArtifact {
                id: plan.id,
                epub: format!("{member_dir}/{leaf}"),
            });
        }
        fs::remove_file(marker).map_err(|_| WorkspaceSeriesError::Incomplete)?;
        Ok(outputs)
    }
}

struct WorkspaceSeriesSelection {
    root: PathBuf,
    workspace: Workspace,
    name: String,
    selected: Vec<WorkspaceBook>,
}

fn read_workspace_catalog(catalog: &Path) -> Result<(PathBuf, Workspace), WorkspaceSeriesError> {
    let (root, workspace, _) = capture_workspace_catalog(catalog)?;
    Ok((root, workspace))
}

pub(super) fn capture_workspace_catalog(
    catalog: &Path,
) -> Result<(PathBuf, Workspace, Vec<u8>), WorkspaceSeriesError> {
    let catalog = check_local_selection(catalog)?;
    if !ordinary_path(&catalog)?.is_file() {
        return Err(WorkspaceSeriesError::Catalog);
    }
    let catalog_path = catalog
        .canonicalize()
        .map_err(|_| WorkspaceSeriesError::Catalog)?;
    let root = catalog_path
        .parent()
        .ok_or(WorkspaceSeriesError::Catalog)?
        .to_path_buf();
    let catalog = bounded_read(&catalog_path, MAX_CONFIG)?;
    let workspace = Workspace::from_catalog_snapshot(
        root.clone(),
        std::str::from_utf8(&catalog).map_err(|_| WorkspaceSeriesError::Catalog)?,
    )
    .map_err(|_| WorkspaceSeriesError::Catalog)?;
    Ok((root, workspace, catalog))
}

fn select_workspace_series(
    catalog: &Path,
    series_id: &str,
) -> Result<WorkspaceSeriesSelection, WorkspaceSeriesError> {
    let (root, workspace) = read_workspace_catalog(catalog)?;
    let series = workspace
        .series()
        .get(series_id)
        .ok_or(WorkspaceSeriesError::Selection)?;
    let name = series.name.clone();
    let mut selected: Vec<_> = workspace
        .books()
        .iter()
        .filter(|book| book.series.as_deref() == Some(series_id))
        .cloned()
        .collect();
    if !(1..=MAX_MEMBERS).contains(&selected.len()) {
        return Err(WorkspaceSeriesError::Selection);
    }
    let mut portable_ids = BTreeSet::new();
    if series_id.len() > 64
        || selected
            .iter()
            .any(|book| book.id.len() > 64 || !portable_ids.insert(book.id.to_ascii_lowercase()))
    {
        return Err(WorkspaceSeriesError::Selection);
    }
    selected.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    Ok(WorkspaceSeriesSelection {
        root,
        workspace,
        name,
        selected,
    })
}

fn read_member_config(
    root: &Path,
    member: &WorkspaceBook,
    seen: &mut BTreeSet<PathBuf>,
) -> Result<(PathBuf, String), WorkspaceSeriesError> {
    let member_error = |error| WorkspaceSeriesError::Member {
        id: member.id.clone(),
        error,
    };
    let registered = member
        .bookfile
        .to_str()
        .ok_or_else(|| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
    let path = scoped_input(root, registered).map_err(member_error)?;
    if !seen.insert(path.clone()) {
        return Err(WorkspaceSeriesError::EffectiveBook(member.id.clone()));
    }
    let bytes = bounded_read(&path, MAX_CONFIG).map_err(member_error)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
    Ok((path, text))
}

#[derive(Serialize)]
pub struct WorkspaceOriginReport {
    pub schema_version: u8,
    pub operation: &'static str,
    pub read_only: bool,
    pub manuscripts_checked: bool,
    pub series: String,
    pub series_name: String,
    pub members: Vec<WorkspaceMemberOrigin>,
}

#[derive(Serialize)]
pub struct WorkspaceMemberOrigin {
    pub id: String,
    pub fields: BTreeMap<String, RecipeFieldOrigin>,
}

/// Read only the selected catalog and exact registered Bookfiles; this
/// explains configuration, not manuscript validity or edition readiness.
pub fn inspect_workspace_series(
    catalog: &Path,
    series_id: &str,
) -> Result<WorkspaceOriginReport, WorkspaceSeriesError> {
    let WorkspaceSeriesSelection {
        root,
        workspace,
        name,
        selected,
    } = select_workspace_series(catalog, series_id)?;
    let mut seen = BTreeSet::new();
    let mut members = Vec::with_capacity(selected.len());
    for member in selected {
        let (_, config) = read_member_config(&root, &member, &mut seen)?;
        let fields = workspace
            .member_recipe_origins(&member.id, &config)
            .map_err(|_| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
        members.push(WorkspaceMemberOrigin {
            id: member.id,
            fields,
        });
    }
    Ok(WorkspaceOriginReport {
        schema_version: 1,
        operation: "series_recipe_origins",
        read_only: true,
        manuscripts_checked: false,
        series: series_id.to_owned(),
        series_name: name,
        members,
    })
}

#[derive(Serialize)]
pub struct WorkspaceSavedBookCheck {
    pub member_id: String,
    pub template: Option<String>,
    pub template_origin: abf_project::workspace::RecipeOrigin,
    pub formats: Vec<project_preflight::ConfiguredFormat>,
    pub channel: Option<project_preflight::OfflineChannel>,
    pub actions: project_preflight::ActionItems,
    pub content: ContentGate,
    pub ready_for_export_review: bool,
    pub renderers_run: bool,
    pub publication_approved: bool,
}

/// Static read-only preflight of exactly one selected registered saved book.
/// Selects and reads only that Bookfile and its scoped saved sources. It
/// neither loads a Studio draft nor interprets other members' Bookfiles.
pub fn preflight_workspace_saved_book(
    catalog: &Path,
    id: &str,
) -> Result<WorkspaceSavedBookCheck, WorkspaceSeriesError> {
    Ok(inspect_workspace_saved_book_for_proof(catalog, id)?.0)
}

/// Host-only evidence: not serialized into Shelf or accepted from WebView.
pub struct WorkspaceEpubProofPlan {
    base: PathBuf,
    expected: ExpectedInputDigest,
}

/// Prepare one bounded static review and optional full-EPUB proof eligibility.
/// This call is read-only and does not keep a manuscript in an IPC grant.
pub fn inspect_workspace_saved_book_for_proof(
    catalog: &Path,
    id: &str,
) -> Result<(WorkspaceSavedBookCheck, Option<WorkspaceEpubProofPlan>), WorkspaceSeriesError> {
    inspect_saved_request(catalog, id).map(|(review, plan, _)| (review, plan))
}

fn inspect_saved_request(
    catalog: &Path,
    id: &str,
) -> Result<
    (
        WorkspaceSavedBookCheck,
        Option<WorkspaceEpubProofPlan>,
        PreparedBatchContent,
    ),
    WorkspaceSeriesError,
> {
    if id.is_empty() || id.len() > 64 {
        return Err(WorkspaceSeriesError::SingleSelection);
    }
    let (root, workspace) = read_workspace_catalog(catalog)?;
    let member = workspace
        .books()
        .iter()
        .find(|member| member.id == id)
        .ok_or(WorkspaceSeriesError::SingleSelection)?;
    let (path, captured) = read_member_config(&root, member, &mut BTreeSet::new())?;
    let effective = workspace
        .resolve_member_snapshot(id, &captured)
        .map_err(|_| WorkspaceSeriesError::EffectiveBook(id.to_owned()))?;
    let template_origin = workspace
        .member_recipe_origins(id, &captured)
        .map_err(|_| WorkspaceSeriesError::EffectiveBook(id.to_owned()))?
        .get("style.template")
        .map(|field| field.origin)
        .ok_or_else(|| WorkspaceSeriesError::EffectiveBook(id.to_owned()))?;
    let base = path
        .parent()
        .ok_or_else(|| WorkspaceSeriesError::EffectiveBook(id.to_owned()))?;
    let input_identity = serde_json::to_vec(&(id, &member.bookfile, &captured, &effective))
        .map_err(|_| WorkspaceSeriesError::EffectiveBook(id.to_owned()))?;
    let (request, inputs) = prepare_bounded_request(&effective, base, &input_identity, MAX_TOTAL)
        .map_err(|error| WorkspaceSeriesError::Member {
        id: id.to_owned(),
        error,
    })?;
    let native = PreflightCenter::run(
        &request.book,
        &PreflightOptions {
            commercial: request.commercial,
            run_proofread: false,
            ..Default::default()
        },
    );
    let actions = project_preflight::project_actions(&request.book, &native);
    let content = content_counts(&native);
    let (formats, channel) = project_preflight::offline_review_parts(&request);
    let ready_for_export_review =
        content.ready && project_preflight::offline_checks_allow(&formats, channel.as_ref());
    let proof_supported = ready_for_export_review
        && request.formats.len() == 1
        && request.formats[0].extension() == "epub"
        && request.sample_chapters.is_none()
        && ordinary_name(std::ffi::OsStr::new(&super::super::safe_name(
            &effective.book.title,
        )));
    let digest = inputs.fingerprint.finalize().to_hex().to_string();
    let plan = proof_supported.then(|| WorkspaceEpubProofPlan {
        base: base.to_path_buf(),
        expected: ExpectedInputDigest(digest.clone()),
    });
    let prepared = PreparedBatchContent {
        request,
        gate: content.clone(),
        source_bytes: inputs.total,
        inputs_blake3: digest,
    };
    Ok((
        WorkspaceSavedBookCheck {
            member_id: id.to_owned(),
            template: effective.style.template,
            template_origin,
            formats,
            channel,
            actions,
            content,
            ready_for_export_review,
            renderers_run: false,
            publication_approved: false,
        },
        plan,
        prepared,
    ))
}

/// Native-owned locator of one successful Shelf proof; not deserializable IPC input.
#[derive(Clone)]
pub struct WorkspaceEpubProofObservation {
    base: PathBuf,
    run_id: String,
    receipt_blake3: String,
    chapters: usize,
    blocks: usize,
    metadata: [Option<String>; 5],
}

#[derive(Debug, Serialize)]
pub struct WorkspaceProofComparison {
    pub member_id: String,
    pub earlier: WorkspaceProofCounts,
    pub later: WorkspaceProofCounts,
    pub saved_inputs_changed: bool,
    pub epub_bytes_changed: bool,
    pub changed_source_fields: Vec<&'static str>,
    pub publication_approved: bool,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceProofCounts {
    pub chapters: usize,
    pub blocks: usize,
    pub epub_bytes: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedProofSourceState {
    Matches,
    Changed,
    Unavailable,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceProofVerification {
    pub member_id: String,
    pub artifact_bytes: u64,
    pub artifact_intact: bool,
    pub saved_source: SavedProofSourceState,
    pub publication_approved: bool,
}

impl WorkspaceEpubProofObservation {
    pub fn same_project_as(&self, later: &Self) -> bool {
        self.base == later.base && self.run_id != later.run_id
    }

    /// Compare only two distinct sealed artifacts from the same saved member location.
    /// Counts and field fingerprints are the known reviewed source/report, not
    /// inferred differences in the rendered words. Do not reread current sources.
    pub fn compare(
        &self,
        later: &Self,
        member: &str,
    ) -> Result<WorkspaceProofComparison, WorkspaceSeriesError> {
        if !self.same_project_as(later) {
            return Err(WorkspaceSeriesError::SingleSelection);
        }
        let earlier_receipt =
            inspect_receipt(&self.base, &self.run_id, &self.receipt_blake3)?.receipt;
        let later_receipt =
            inspect_receipt(&later.base, &later.run_id, &later.receipt_blake3)?.receipt;
        let changed_source_fields = ["title", "author", "language", "publisher", "template"]
            .into_iter()
            .zip(self.metadata.iter().zip(&later.metadata))
            .filter_map(|(field, (before, after))| (before != after).then_some(field))
            .collect();
        Ok(WorkspaceProofComparison {
            member_id: member.to_owned(),
            earlier: WorkspaceProofCounts {
                chapters: self.chapters,
                blocks: self.blocks,
                epub_bytes: earlier_receipt.artifact.bytes,
            },
            later: WorkspaceProofCounts {
                chapters: later.chapters,
                blocks: later.blocks,
                epub_bytes: later_receipt.artifact.bytes,
            },
            saved_inputs_changed: earlier_receipt.inputs_blake3 != later_receipt.inputs_blake3,
            epub_bytes_changed: earlier_receipt.artifact.blake3 != later_receipt.artifact.blake3,
            changed_source_fields,
            publication_approved: false,
        })
    }

    /// Verify exactly the generated proof first. Only when it is intact,
    /// inspect the currently saved selection as a separate observation.
    pub fn verify(
        &self,
        catalog: &Path,
        member: &str,
    ) -> Result<WorkspaceProofVerification, WorkspaceSeriesError> {
        let sealed = inspect_receipt(&self.base, &self.run_id, &self.receipt_blake3)?;
        let saved_source = match inspect_saved_request(catalog, member) {
            Ok((_, _, prepared))
                if prepared.request.out_dir.parent() == Some(self.base.as_path())
                    && prepared.inputs_blake3 == sealed.receipt.inputs_blake3 =>
            {
                SavedProofSourceState::Matches
            }
            Ok(_) => SavedProofSourceState::Changed,
            Err(_) => SavedProofSourceState::Unavailable,
        };
        Ok(WorkspaceProofVerification {
            member_id: member.to_owned(),
            artifact_bytes: sealed.receipt.artifact.bytes,
            artifact_intact: true,
            saved_source,
            publication_approved: false,
        })
    }
}

impl WorkspaceEpubProofPlan {
    /// Resolve the same registered saved member again, then render only the
    /// exact owned snapshot matching the approved receipt. Revalidation and
    /// static blockers precede any output selection or mkdir.
    pub fn build(
        self,
        catalog: &Path,
        member: &str,
    ) -> Result<GatedBatchBuild, WorkspaceSeriesError> {
        self.build_with_observation(catalog, member)
            .map(|(result, _)| result)
    }

    pub fn build_with_observation(
        self,
        catalog: &Path,
        member: &str,
    ) -> Result<(GatedBatchBuild, WorkspaceEpubProofObservation), WorkspaceSeriesError> {
        let (review, current_plan, prepared) = inspect_saved_request(catalog, member)?;
        if current_plan
            .as_ref()
            .is_none_or(|current| current.base != self.base)
        {
            return Err(BatchContentError::InputsChanged.into());
        }
        prepared.verify_expected_inputs(&self.expected)?;
        check_output_scope(&self.base)?;
        #[cfg(windows)]
        let _pins = receipt::recovery_windows::pin_dirs(&self.base)?;
        let source = &prepared.request.book.meta;
        let metadata = [
            Some(source.title.as_str()),
            source.author.as_deref(),
            source.language.as_deref(),
            source.publisher.as_deref(),
            review.template.as_deref(),
        ]
        .map(|value| value.map(|value| abf_ir::content_fingerprint(value.as_bytes())));
        let completed = prepared.build_with_expected_inputs(&self.expected)?;
        let observation = WorkspaceEpubProofObservation {
            base: self.base,
            run_id: completed.seal.receipt.run_id.clone(),
            receipt_blake3: completed.seal.receipt_blake3.clone(),
            chapters: completed.report.chapters,
            blocks: completed.report.blocks,
            metadata,
        };
        Ok((completed, observation))
    }
}

pub fn prepare_workspace_series(
    catalog: &Path,
    series_id: &str,
) -> Result<PreparedWorkspaceSeries, WorkspaceSeriesError> {
    let WorkspaceSeriesSelection {
        root,
        workspace,
        name,
        selected,
    } = select_workspace_series(catalog, series_id)?;
    let mut members = Vec::with_capacity(selected.len());
    let mut budget = MAX_SERIES_SOURCE;
    let mut seen = BTreeSet::new();
    for member in selected {
        let member_error = |error| WorkspaceSeriesError::Member {
            id: member.id.clone(),
            error,
        };
        let (path, config) = read_member_config(&root, &member, &mut seen)?;
        let base = path
            .parent()
            .ok_or_else(|| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
        let effective = workspace
            .resolve_member_snapshot(&member.id, &config)
            .map_err(|_| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
        // Include the effective merged config and selection identity in the
        // bounded source receipt; do not include filenames or manuscript text.
        let config_identity = serde_json::to_vec(&(series_id, &member.id, &effective))
            .map_err(|_| WorkspaceSeriesError::EffectiveBook(member.id.clone()))?;
        let prepared = prepare_effective_member(&effective, base, &config_identity, budget)
            .map_err(member_error)?;
        budget -= prepared.source_bytes;
        members.push((
            SeriesMemberPlan {
                id: member.id.clone(),
                title: effective.book.title,
                series_name: effective.book.series_name,
                publisher: effective.book.publisher,
                template: effective.style.template,
                inputs_blake3: prepared.inputs_blake3.clone(),
                gate: prepared.gate.clone(),
            },
            prepared,
        ));
    }
    Ok(PreparedWorkspaceSeries {
        root,
        id: series_id.to_owned(),
        name,
        members,
    })
}
