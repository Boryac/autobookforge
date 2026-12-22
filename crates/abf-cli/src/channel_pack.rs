use abf_export::{Channel, ChannelIssue, IssueSeverity, check_channel};
use abf_ingest::epub::{ObservedEpubField, normalize_epub_bytes, observe_epub_metadata};
use abf_ir::{Book, BookMeta, fingerprint::content_fingerprint};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[path = "sealed_release_review.rs"]
mod sealed_release_review;

const MAX_METADATA: usize = 1024 * 1024;
const MAX_BUNDLE: usize = 128 * 1024 * 1024;
const MAX_MANIFEST: usize = 2 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(long)]
    channel: String,
    /// Publisher-provided BookMeta JSON, only for a new package.
    #[arg(long, required_unless_present_any = ["verify_dir", "review_release"])]
    metadata: Option<PathBuf>,
    /// Exactly one existing file per supported format, repeat as needed.
    #[arg(long, required_unless_present_any = ["verify_dir", "sealed_project", "review_release"])]
    artifact: Vec<PathBuf>,
    #[arg(short, long, required_unless_present_any = ["verify_dir", "review_release"])]
    out: Option<PathBuf>,
    /// Verify one existing ordinary local manual package without writing.
    #[arg(long, requires = "manifest_blake3", conflicts_with_all = ["metadata", "artifact", "out"])]
    verify_dir: Option<PathBuf>,
    /// Retained exact manifest receipt, not read or inferred from a second file.
    #[arg(long, requires = "verify_dir")]
    manifest_blake3: Option<String>,
    /// Check actual packaged EPUB navigation after retained digest verification. Does not establish conformance.
    #[arg(long, requires = "verify_dir")]
    check_epub_navigation: bool,
    /// Check the exact package directory file list, without opening unexpected entries.
    #[arg(long, requires = "verify_dir")]
    check_handoff_files: bool,
    /// For read-only verification, require the package to match one exact batch attempt.
    #[arg(long, requires_all = ["verify_dir", "verify_sealed_run", "verify_sealed_receipt_blake3"])]
    verify_sealed_project: Option<PathBuf>,
    /// Exact source attempt for read-only sealed verification.
    #[arg(long, requires = "verify_sealed_project")]
    verify_sealed_run: Option<String>,
    /// Exact retained attempt receipt digest; this is not a signature or approval.
    #[arg(long, requires = "verify_sealed_project")]
    verify_sealed_receipt_blake3: Option<String>,
    /// Source project containing exactly one caller-selected sealed attempt.
    #[arg(long, requires_all = ["sealed_run", "sealed_receipt_blake3", "metadata", "out"],
        conflicts_with_all = ["artifact", "verify_dir", "manifest_blake3"])]
    sealed_project: Option<PathBuf>,
    /// Exact sealed run ID; never select a previous attempt implicitly.
    #[arg(long, requires = "sealed_project")]
    sealed_run: Option<String>,
    /// Caller-retained exact attempt receipt digest, not a publication authorization.
    #[arg(long, requires = "sealed_project")]
    sealed_receipt_blake3: Option<String>,
    /// Review only: explicit local manifest of two to eight prior sealed project editions.
    #[arg(long, requires_all = ["review_root", "json"], conflicts_with_all = ["metadata", "artifact", "verify_dir",
        "manifest_blake3", "sealed_project", "sealed_run", "sealed_receipt_blake3"])]
    review_release: Option<PathBuf>,
    /// Exact selected local parent; review reads only the named direct projects.
    #[arg(long, requires = "review_release")]
    review_root: Option<PathBuf>,
    /// Recheck and create one NEW local package from the exact reviewed member.
    #[arg(long, requires_all = ["review_release", "expected_handoff_binding_blake3", "out"])]
    handoff_member: Option<String>,
    /// Retained integrity digest for this plan, local root and channel; not publication approval.
    #[arg(long, requires = "handoff_member")]
    expected_handoff_binding_blake3: Option<String>,
    /// Emit machine-readable receipt when creating a new package.
    #[arg(long)]
    json: bool,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let channel = Channel::parse(&args.channel).ok_or("unknown offline channel preset")?;
    if let Some(plan) = args.review_release.as_deref() {
        let root = args.review_root.as_deref().ok_or("explicit local release review root required")?;
        if let Some(member) = args.handoff_member.as_deref() {
            let binding = args.expected_handoff_binding_blake3.as_deref().ok_or("retained review binding required")?;
            let out = args.out.as_deref().ok_or("explicit fresh local handoff directory required")?;
            return sealed_release_review::handoff(plan, root, channel, member, binding, out);
        }
        if args.out.is_some() { return Err("release review is read-only; --out requires an explicit --handoff-member".into()); }
        return sealed_release_review::run(plan, root, channel);
    }
    if let Some(directory) = args.verify_dir {
        let expected = args
            .manifest_blake3
            .as_deref()
            .ok_or("retained manifest digest required")?;
        let mut report = verify(&directory, channel, expected, args.check_epub_navigation, args.check_handoff_files)?;
        if let Some(project) = args.verify_sealed_project.as_deref() {
            let run = args.verify_sealed_run.as_deref().ok_or("explicit sealed run ID required")?;
            let receipt = args.verify_sealed_receipt_blake3.as_deref().ok_or("retained sealed receipt digest required")?;
            verify_source_attempt(&mut report, project, run, receipt)?;
        }
        let navigation_blocked = args.check_epub_navigation && report["epub_navigation_review"]["ready"] != true;
        let inventory_blocked = args.check_handoff_files && report["handoff_inventory"]["matches_expected_files"] != true;
        println!("{}", serde_json::to_string_pretty(&report)?);
        if inventory_blocked {
            return Err("do not send this folder; review the local file list or rebuild into a new clean handoff folder".into());
        }
        if navigation_blocked {
            return Err("local package EPUB navigation review blocked; inspect the JSON evidence".into());
        }
        return Ok(());
    }
    if let Some(project) = args.sealed_project.as_deref() {
        return build_from_sealed(&args, project, channel);
    }
    let out = args
        .out
        .as_deref()
        .ok_or("new channel package directory required")?;
    let metadata = args
        .metadata
        .as_deref()
        .ok_or("publisher-provided metadata required")?;
    let digest = build(metadata, channel, &args.artifact, out)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "schema_version": 1, "channel": channel.id(), "manifest_blake3": digest,
                "mode": "manual-handoff", "publication_approved": false,
            }))?
        );
    } else {
        println!("已创建本地发行交付包（未上传）：{}", out.display());
        println!("Manifest BLAKE3: {digest}");
    }
    Ok(())
}

// EPUB's first stored ZIP member must be the exact uncompressed mimetype. This
// checks the identifying header only; it does not decompress user archives.
pub(crate) fn epub_header(data: &[u8]) -> bool {
    if !data.starts_with(b"PK\x03\x04") || data.len() < 30 {
        return false;
    }
    let field = |offset| u16::from_le_bytes([data[offset], data[offset + 1]]);
    let name = field(26) as usize;
    let extra = field(28) as usize;
    let offset = 30 + name + extra;
    field(6) & 1 == 0
        && field(8) == 0
        && extra == 0
        && data.get(30..30 + name) == Some(b"mimetype")
        && data.get(offset..offset + b"application/epub+zip".len()) == Some(b"application/epub+zip")
}

fn pdf_header(data: &[u8]) -> bool {
    data.starts_with(b"%PDF-")
        && data[data.len().saturating_sub(1024)..]
            .windows(5)
            .any(|part| part == b"%%EOF")
}

/// Validate the exact resident bytes that will be copied or were just verified.
fn require_readable_epub(bytes: &[u8]) -> Result<()> {
    let book = normalize_epub_bytes(bytes, Path::new("publication.epub"))
        .map_err(|_| "EPUB could not be parsed by the offline reader")?;
    if book.chapters.is_empty() || book.total_blocks() == 0 {
        return Err("EPUB contains no readable text chapters in the offline reader".into());
    }
    Ok(())
}

fn build(metadata: &Path, channel: Channel, artifacts: &[PathBuf], out: &Path) -> Result<String> {
    if artifacts.is_empty() || artifacts.len() > channel.formats().len() {
        return Err("每种渠道支持的格式只能提供一个非空产物".into());
    }
    let metadata: BookMeta =
        serde_json::from_slice(&crate::picture_book::read_bounded(metadata, MAX_METADATA)?)?;
    let book = Book::new(metadata);
    // Metadata describes the edition being submitted. Artifacts are independently
    // copied and fingerprinted; this command does not attest to their provenance.
    let issues: Vec<_> = check_channel(&book, channel)
        .into_iter()
        .filter(|issue| issue.field != "chapters")
        .collect();
    let errors: Vec<_> = issues
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Error)
        .map(|issue| issue.message.as_str())
        .collect();
    if !errors.is_empty() {
        return Err(format!("渠道元数据缺项：{}", errors.join("；")).into());
    }

    let mut files = std::collections::BTreeMap::new();
    let mut remaining = MAX_BUNDLE;
    for source in artifacts {
        let format = source
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !channel.formats().contains(&format.as_str()) {
            return Err(format!(
                "渠道 {} 不接受打包此格式：{}",
                channel.id(),
                source.display()
            )
            .into());
        }
        if files.contains_key(&format) {
            return Err(format!("重复的产物格式：{format}").into());
        }
        let data = crate::picture_book::read_bounded(source, remaining)?;
        let valid = match format.as_str() {
            "epub" => epub_header(&data),
            "pdf" => pdf_header(&data),
            _ => false,
        };
        if !valid {
            return Err(format!("产物不是可识别的 {format} 文件：{}", source.display()).into());
        }
        if format == "epub" {
            require_readable_epub(&data)?;
        }
        remaining -= data.len();
        files.insert(format, data);
    }

    let entries = files.iter().map(|(kind, content)| json!({
        "file": format!("publication.{kind}"),
        "format": kind,
        "bytes": content.len(),
        "blake3": content_fingerprint(content),
    })).collect();
    let manifest = pack_manifest(&book, channel, &issues, entries)?;

    // Structural validation also finishes before directory creation. Existing destination and
    // unexpected pre-existing files must not be overwritten by the handoff.
    fs::create_dir(out)?;
    for (kind, content) in files {
        File::create_new(out.join(format!("publication.{kind}")))?.write_all(&content)?;
    }
    File::create_new(out.join("manifest.json"))?.write_all(&manifest)?;
    File::create_new(out.join("README.txt"))?.write_all(
        "AutoBookForge 本地发行交付包\n本工具未登录平台，也未上传任何文件。\n\
         提交前，请核对 manifest.json 中的元数据、散列值以及产物版本。\n\
         EPUB 已通过本地文本读取检查；PDF 只检查文件头和尾标记。这不代表平台的最新要求或验收结果。\n"
            .as_bytes(),
    )?;
    Ok(content_fingerprint(&manifest))
}

fn pack_manifest(book: &Book, channel: Channel, issues: &[ChannelIssue], artifacts: Vec<Value>) -> Result<Vec<u8>> {
    let manifest = json!({
        "schema": "abf-channel-pack-v1",
        "mode": "manual-handoff",
        "channel": {
            "id": channel.id(), "name": channel.name().0,
            "allowed_formats": channel.formats(), "required_metadata": channel.required_fields(),
            "rule_source": "autobookforge-offline-profile",
        },
        "metadata": book.meta,
        "metadata_relation": "publisher-provided-not-verified-against-artifact",
        "issues": issues,
        "artifacts": artifacts,
    });
    let mut bytes = serde_json::to_vec_pretty(&manifest)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_MANIFEST { return Err("channel package manifest exceeds 2 MiB".into()); }
    Ok(bytes)
}

fn sealed_channel_issues(book: &Book, channel: Channel) -> Result<Vec<ChannelIssue>> {
    let issues = check_channel(book, channel).into_iter()
        .filter(|issue| issue.field != "chapters").collect::<Vec<_>>();
    if let Some(issue) = issues.iter().find(|issue| issue.severity == IssueSeverity::Error) {
        return Err(format!("publisher metadata rejected for the local channel: {}", issue.message).into());
    }
    Ok(issues)
}

fn check_sealed_metadata(bytes: &[u8], book: &Book) -> Result<(&'static str, &'static str)> {
    if !epub_header(bytes) { return Err("sealed EPUB mimetype envelope is not valid".into()); }
    require_readable_epub(bytes)?;
    let observed = observe_epub_metadata(bytes).map_err(|_| "sealed EPUB title and language could not be observed reliably")?;
    let title = metadata_status(Some(&book.meta.title), &observed.title, false);
    let language = metadata_status(book.meta.language.as_deref(), &observed.language, true);
    if !matches!(title, "exact_match" | "normalized_match") || !matches!(language, "exact_match" | "normalized_match") {
        return Err(format!("explicit publisher title or language does not match the sealed EPUB (title: {title}, language: {language}); review before creating a handoff").into());
    }
    Ok((title, language))
}

fn build_from_sealed(args: &Args, project: &Path, channel: Channel) -> Result<()> {
    use abf_pipeline::batch_release::{VerifiedSealedEpub, read_sealed_epub};
    if !channel.formats().contains(&"epub") {
        return Err("selected offline channel does not accept EPUB".into());
    }
    let metadata = args.metadata.as_deref().ok_or("explicit publisher BookMeta JSON is required")?;
    let metadata: BookMeta = serde_json::from_slice(&VerifiedSealedEpub::read_handoff_metadata(metadata)?)?;
    let book = Book::new(metadata);
    let issues = sealed_channel_issues(&book, channel)?;
    let run = args.sealed_run.as_deref().ok_or("sealed run ID is required")?;
    let digest = args.sealed_receipt_blake3.as_deref().ok_or("retained sealed receipt BLAKE3 is required")?;
    let verified = read_sealed_epub(project, run, digest)?;
    let out = args.out.as_deref().ok_or("explicit fresh local handoff directory required")?;
    write_sealed_package(verified, &book, channel, &issues, out, args.json, None)
}

fn write_sealed_package(
    verified: abf_pipeline::batch_release::VerifiedSealedEpub,
    book: &Book,
    channel: Channel,
    issues: &[ChannelIssue],
    out: &Path,
    as_json: bool,
    release_selection: Option<Value>,
) -> Result<()> {
    let (title, language) = check_sealed_metadata(verified.bytes(), book)?;
    let artifact = &verified.seal().receipt.artifact;
    let manifest = pack_manifest(book, channel, issues, vec![json!({
        "file": "publication.epub", "format": "epub", "bytes": artifact.bytes, "blake3": artifact.blake3
    })])?;
    let manifest_blake3 = content_fingerprint(&manifest);
    let seal = verified.write_handoff(out, &manifest, b"AutoBookForge local manual handoff from one verified sealed EPUB.\nNothing was uploaded, published or submitted.\nTitle and language were compared with the EPUB; other business metadata remains publisher-provided.\n")
        .map_err(|error| format!("could not complete a fresh local handoff; no existing output was overwritten: {error}"))?;
    if as_json {
        let mut receipt = json!({
            "schema_version": 1, "mode": "manual-handoff", "channel": channel.id(), "manifest_blake3": manifest_blake3,
            "source_attempt": {"run_id": seal.receipt.run_id, "receipt_blake3": seal.receipt_blake3, "artifact": seal.receipt.artifact},
            "metadata_comparison": {"title": title, "language": language, "basis": "explicit_opf_dc_elements"},
            "publication_approved": false,
        });
        if let Some(selection) = release_selection { receipt["release_selection"] = selection; }
        println!("{}", serde_json::to_string_pretty(&receipt)?);
    } else {
        println!("Verified local manual handoff created. Nothing uploaded.\nManifest BLAKE3: {manifest_blake3}");
    }
    Ok(())
}

fn is_blake3(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, b'a'..=b'f'))
}

fn local_selection(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(abf_pipeline::batch_release::check_local_selection(path)?);
    #[cfg(not(windows))]
    return Ok(std::path::absolute(path)?);
}

fn read_regular(path: &Path, maximum: usize) -> Result<(File, Vec<u8>)> {
    let unsafe_file = || "channel package must contain ordinary readable local files";
    if !crate::batch::absolute_no_links(path)
        .map_err(|_| unsafe_file())?
        .is_file()
    {
        return Err(unsafe_file().into());
    }
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1).custom_flags(0x0020_0000);
    }
    let mut file = open.open(path).map_err(|_| unsafe_file())?;
    let meta = file.metadata().map_err(|_| unsafe_file())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(unsafe_file().into());
        }
    }
    if !meta.is_file() || !(1..=maximum as u64).contains(&meta.len()) {
        return Err("channel package file is empty, invalid or exceeds its byte limit".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&mut file)
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unsafe_file())?;
    if bytes.len() as u64 != meta.len() || bytes.len() > maximum {
        return Err("channel package file changed during read or exceeds its size limit".into());
    }
    Ok((file, bytes))
}

fn metadata_status(
    provided: Option<&str>,
    observed: &ObservedEpubField,
    language: bool,
) -> &'static str {
    let provided = provided.filter(|value| !value.trim().is_empty());
    match (provided, observed) {
        (_, ObservedEpubField::Ambiguous) => "artifact_ambiguous",
        (None, ObservedEpubField::Missing) => "both_missing",
        (None, ObservedEpubField::Unique(_)) => "manifest_missing",
        (Some(_), ObservedEpubField::Missing) => "artifact_missing",
        (Some(left), ObservedEpubField::Unique(right)) if left == right => "exact_match",
        (Some(left), ObservedEpubField::Unique(right)) => {
            let normalized_equal = if language {
                left.trim().eq_ignore_ascii_case(right.trim())
            } else {
                left.split_whitespace().eq(right.split_whitespace())
            };
            if normalized_equal {
                "normalized_match"
            } else {
                "different"
            }
        }
    }
}

fn evaluate_epub_navigation(bytes: &[u8]) -> Value {
    let Ok(audit) = abf_ingest::epub::inspect_accessibility_bytes(bytes) else {
        return json!({ "status":"unavailable", "ready":false, "blocking_codes":["epub_navigation_inspection_unavailable"] });
    };
    let mut blocking = Vec::new();
    if audit.toc_links_checked == 0 {
        blocking.push("toc_missing_or_empty");
    }
    if audit.broken_targets != 0 {
        blocking.push("broken_local_navigation_targets");
    }
    json!({ "status":"observed", "ready":blocking.is_empty(), "blocking_codes":blocking,
        "spine_documents":audit.spine_documents, "toc_links_checked":audit.toc_links_checked,
        "landmark_targets_checked":audit.landmark_targets_checked, "broken_local_targets":audit.broken_targets,
        // The native findings are bounded codes and zero-based indices, never paths, links or excerpts.
        "findings_total":audit.findings_total, "findings_truncated":audit.findings.len() < audit.findings_total,
        "findings":audit.findings,
        "advisory_counts":{ "missing_image_alt":audit.image_alt_missing,
            "note_target_review":audit.noteref_target_advisories, "note_backlink_review":audit.note_backlink_advisories,
            "scoped_language_conflict_review":audit.scoped_language_conflict_advisories,
            "tables_without_header_review":audit.native_tables_without_header_advisories }
    })
}

/// Bounded name-only inspection after digest verification. This is not a
/// content scan of the folder or permission to distribute it.
fn inspect_handoff_files(package: &Path, artifacts: &[Value]) -> Value {
    const MAX_ENTRIES: usize = 32;
    let mut expected = BTreeSet::from(["README.txt", "manifest.json"]);
    // The preceding verifier already enforces these fixed manifest names.
    for artifact in artifacts {
        match artifact["format"].as_str() {
            Some("epub") => { expected.insert("publication.epub"); }
            Some("pdf") => { expected.insert("publication.pdf"); }
            _ => {}
        }
    }

    let mut present = BTreeSet::new();
    let mut unsafe_leaves = Vec::new();
    let mut unexpected = 0usize;
    let mut incomplete_marker = false;
    let mut scan_complete = true;
    if let Ok(entries) = fs::read_dir(package) {
        for (index, entry) in entries.enumerate() {
            if index == MAX_ENTRIES { scan_complete = false; break; }
            let Ok(entry) = entry else { scan_complete = false; break; };
            let name = entry.file_name();
            let name = name.to_str();
            if name.is_some_and(|s| s.eq_ignore_ascii_case("INCOMPLETE")) {
                incomplete_marker = true;
                continue;
            }
            let Some(&known) = name.and_then(|leaf| expected.get(leaf)) else {
                // Never open the entry or emit its name.
                unexpected += 1;
                continue;
            };
            present.insert(known);
            let ordinary = fs::symlink_metadata(entry.path()).is_ok_and(|meta| {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 { return false; }
                }
                meta.is_file() && !meta.file_type().is_symlink()
            });
            if !ordinary { unsafe_leaves.push(known); }
        }
    } else {
        scan_complete = false;
    }
    unsafe_leaves.sort_unstable();
    let missing = scan_complete.then(|| expected.difference(&present).copied().collect::<Vec<_>>());
    let exact = scan_complete && unexpected == 0 && !incomplete_marker && unsafe_leaves.is_empty()
        && missing.as_ref().is_some_and(Vec::is_empty);
    json!({
        "matches_expected_files":exact, "scan_complete":scan_complete,
        "expected_files":expected, "missing_expected_files":missing,
        "nonordinary_expected_files":unsafe_leaves, "unexpected_entries_at_least":unexpected,
        "incomplete_marker_present":incomplete_marker, "instruction_contents_verified":false,
        "scope":"Exact direct package filenames at inspection time; unknown entries are not read. This does not certify README, metadata, or transport.",
        "next_action":if exact {"Review the named files before manually sending."} else {"Do not send this folder. Review its local contents or rebuild a new clean handoff folder."},
    })
}

fn verify(
    directory: &Path, expected_channel: Channel, expected_digest: &str, check_navigation: bool, check_handoff_files: bool,
) -> Result<Value> {
    if !is_blake3(expected_digest) {
        return Err("expected an exact retained lowercase manifest BLAKE3".into());
    }
    let selected = local_selection(directory)?;
    if !crate::batch::absolute_no_links(&selected)
        .map_err(|_| "invalid local channel package directory")?
        .is_dir()
    {
        return Err("invalid local channel package directory".into());
    }
    let package = selected.canonicalize()?;
    let (_manifest_handle, manifest_bytes) =
        read_regular(&package.join("manifest.json"), MAX_MANIFEST)?;
    if content_fingerprint(&manifest_bytes) != expected_digest {
        return Err("channel package manifest does not match the retained receipt".into());
    }
    let value: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| "invalid local channel-pack manifest format")?;
    crate::authoring_io::object(
        &value,
        &[
            "schema",
            "mode",
            "channel",
            "metadata",
            "metadata_relation",
            "issues",
            "artifacts",
        ],
    )?;
    let profile = &value["channel"];
    crate::authoring_io::object(
        profile,
        &[
            "id",
            "name",
            "allowed_formats",
            "required_metadata",
            "rule_source",
        ],
    )?;
    if value["schema"] != "abf-channel-pack-v1"
        || value["mode"] != "manual-handoff"
        || value["metadata_relation"] != "publisher-provided-not-verified-against-artifact"
        || profile["rule_source"] != "autobookforge-offline-profile"
        || profile["id"] != expected_channel.id()
        || profile["name"] != expected_channel.name().0
        || profile["allowed_formats"] != json!(expected_channel.formats())
        || profile["required_metadata"] != json!(expected_channel.required_fields())
        || !value["issues"]
            .as_array()
            .is_some_and(|issues| issues.len() <= 128)
    {
        return Err(
            "manifest channel or offline profile does not match the requested local verification"
                .into(),
        );
    }
    let metadata: BookMeta = serde_json::from_value(value["metadata"].clone())
        .map_err(|_| "invalid publisher-provided metadata")?;
    if check_channel(&Book::new(metadata.clone()), expected_channel)
        .iter()
        .any(|issue| issue.field != "chapters" && issue.severity == IssueSeverity::Error)
    {
        return Err(
            "publisher-provided metadata does not meet the offline profile's required fields"
                .into(),
        );
    }
    let artifacts = value["artifacts"]
        .as_array()
        .filter(|entries| !entries.is_empty() && entries.len() <= expected_channel.formats().len())
        .ok_or("invalid channel package artifact list")?;
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_BUNDLE;
    let mut verified = Vec::new();
    for entry in artifacts {
        crate::authoring_io::object(entry, &["file", "format", "bytes", "blake3"])?;
        let format = entry["format"]
            .as_str()
            .filter(|kind| expected_channel.formats().contains(kind))
            .ok_or("unsupported channel package artifact format")?;
        if !seen.insert(format) {
            return Err("duplicate channel package artifact format".into());
        }
        // Infer the safe fixed leaf from the known format; no path read from JSON.
        let leaf = match format {
            "epub" => "publication.epub",
            "pdf" => "publication.pdf",
            _ => return Err("unsupported channel package artifact format".into()),
        };
        let expected_size = entry["bytes"]
            .as_u64()
            .filter(|size| (1..=remaining as u64).contains(size))
            .ok_or("invalid channel package artifact byte count")?;
        let expected = entry["blake3"]
            .as_str()
            .filter(|value| is_blake3(value))
            .ok_or("invalid channel package artifact digest")?;
        if entry["file"] != leaf {
            return Err("invalid fixed channel package filename".into());
        }

        let path = package.join(leaf);
        let (_artifact_handle, bytes) = read_regular(&path, expected_size as usize)?;
        if bytes.len() as u64 != expected_size || content_fingerprint(&bytes) != expected {
            return Err("channel package artifact does not match the sealed digest or size".into());
        }
        let mut metadata_comparison = None;
        let check = if format == "epub" {
            if !epub_header(&bytes) {
                return Err("EPUB mimetype envelope is not valid".into());
            }
            require_readable_epub(&bytes)?;
            // Observe the same captured bytes that matched the exact retained receipt.
            // An unsupported metadata envelope does not change the pre-existing
            // structural check and must not produce an apparent match.
            metadata_comparison = Some(match observe_epub_metadata(&bytes) {
                Ok(observed) => json!({
                    "status": "observed",
                    "basis": "explicit_opf_dc_elements",
                    "title": metadata_status(Some(&metadata.title), &observed.title, false),
                    "language": metadata_status(metadata.language.as_deref(), &observed.language, true),
                }),
                Err(_) => json!({"status": "unavailable"}),
            });
            "local_epub_text_parse"
        } else {
            if !pdf_header(&bytes) {
                return Err("PDF envelope is not valid".into());
            }
            "pdf_header_trailer_only"
        };
        remaining -= expected_size as usize;
        let mut artifact_report = json!({
            "file": leaf, "format": format, "bytes": expected_size,
            "blake3": expected, "structure": check,
        });
        if let Some(comparison) = metadata_comparison {
            artifact_report["metadata_comparison"] = comparison;
        }
        if check_navigation && format == "epub" {
            artifact_report["epub_navigation"] = evaluate_epub_navigation(&bytes);
        }
        verified.push(artifact_report);
    }
    let inventory = check_handoff_files.then(|| inspect_handoff_files(&package, &verified));
    let mut report = json!({
        "schema_version": 1, "verified": true, "read_only": true,
        "channel": expected_channel.id(), "mode": "manual-handoff",
        "manifest_blake3": expected_digest, "artifacts": verified,
        "metadata_relation_verified": false, "platform_acceptance_checked": false,
        "publication_approved": false, "extra_files_checked": false,
    });
    if let Some(inventory) = inventory {
        report["extra_files_checked"] = inventory["scan_complete"].clone();
        report["handoff_inventory"] = inventory;
    }
    if check_navigation {
        let epub = report["artifacts"].as_array().and_then(|items| items.iter().find(|item| item["format"] == "epub"));
        let (ready, status) = match epub {
            Some(item) => (item["epub_navigation"]["ready"] == true,
                item["epub_navigation"]["status"].as_str().unwrap_or("unavailable")),
            None => (false, "epub_artifact_missing"),
        };
        report["epub_navigation_review"] = json!({ "ready":ready, "status":status, "conformance_checked":false,
            "scope":"Automated local EPUB navigation within the exact verified archive; no reader/device or accessibility certification." });
    }
    Ok(report)
}

/// Legacy structural verification is deliberately advisory on publisher metadata.
/// Explicit sealed mode independently verifies the trusted attempt and binds the
/// one verified package EPUB to it; no source drafts or package paths from JSON.
fn verify_source_attempt(
    report: &mut Value, project: &Path, run: &str, receipt: &str,
) -> Result<()> {
    use abf_pipeline::batch_release::read_sealed_epub;

    let (artifact, comparison) = {
        let artifacts = report["artifacts"].as_array()
            .filter(|items| items.len() == 1 && items[0]["format"] == "epub")
            .ok_or("sealed verification requires exactly one declared EPUB artifact")?;
        let item = &artifacts[0];
        let observed = &item["metadata_comparison"];
        if observed["status"] != "observed"
            || !matches!(observed["title"].as_str(), Some("exact_match" | "normalized_match"))
            || !matches!(observed["language"].as_str(), Some("exact_match" | "normalized_match"))
        {
            return Err("sealed verification requires matching title and language in the package EPUB".into());
        }
        (item, observed.clone())
    };

    // The package payload remains independently anchored to the retained
    // manifest digest. Its bytes have already been dropped before this read.
    let verified = read_sealed_epub(project, run, receipt)?;
    let seal = verified.seal();
    if artifact["blake3"].as_str() != Some(seal.receipt.artifact.blake3.as_str())
        || artifact["bytes"].as_u64() != Some(seal.receipt.artifact.bytes)
    {
        return Err("package EPUB does not match the retained source attempt".into());
    }
    let source = json!({
        "run_id":seal.receipt.run_id, "receipt_blake3":seal.receipt_blake3,
        "artifact":seal.receipt.artifact,
    });
    report["sealed_source_verified"] = json!(true);
    report["source_attempt"] = source;
    report["sealed_metadata_comparison"] = comparison;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ObservedEpubField::*, metadata_status};

    #[test]
    fn metadata_status_distinguishes_missing_ambiguity_and_field_specific_equivalence() {
        let title = Unique("Départ & arrivée".into());
        assert_eq!(
            metadata_status(Some("Départ & arrivée"), &title, false),
            "exact_match"
        );
        assert_eq!(
            metadata_status(Some("  Départ &  arrivée"), &title, false),
            "normalized_match"
        );
        assert_eq!(
            metadata_status(Some("départ & arrivée"), &title, false),
            "different"
        );
        assert_eq!(metadata_status(None, &title, false), "manifest_missing");
        assert_eq!(metadata_status(None, &Missing, false), "both_missing");
        assert_eq!(
            metadata_status(Some("A title"), &Missing, false),
            "artifact_missing"
        );
        assert_eq!(
            metadata_status(Some("A title"), &Ambiguous, false),
            "artifact_ambiguous"
        );
        assert_eq!(
            metadata_status(None, &Ambiguous, false),
            "artifact_ambiguous"
        );
        let language = Unique("zh-CN".into());
        assert_eq!(
            metadata_status(Some("ZH-cn"), &language, true),
            "normalized_match"
        );
        assert_eq!(metadata_status(Some("zh_CN"), &language, true), "different");
        assert_eq!(
            metadata_status(Some("zh - CN"), &language, true),
            "different"
        );
    }
}
