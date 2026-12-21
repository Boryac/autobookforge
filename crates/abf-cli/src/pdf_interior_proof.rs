//! Explicit local Typst proof; geometry is independent from EPUB design.
use std::{fs, io::Write, path::{Path, PathBuf}};

use abf_export::{PdfExporter, PdfFacingProofOptions, PdfInteriorGeometry};
use abf_ingest::structure::{reconstruct, reconstruct_with_heading_policy, HeadingPolicy};
use abf_ir::BookMeta;
use abf_layout::{DesignTokens, LayoutSettings};
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

#[derive(Clone, Copy, clap::ValueEnum)]
enum PdfHeadingPolicy {
    MarkdownAtxHierarchy,
}

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Existing ordinary local Markdown or TXT file.
    input: PathBuf,
    /// New PDF filename in an existing directory.
    #[arg(long)]
    out: PathBuf,
    /// Physical PDF page width in millimetres.
    #[arg(long)]
    width_mm: f64,
    /// Physical PDF page height in millimetres.
    #[arg(long)]
    height_mm: f64,
    /// Inside (binding) margin, mirrored across facing pages.
    #[arg(long)]
    inner_mm: f64,
    /// Outside margin, mirrored across facing pages.
    #[arg(long)]
    outer_mm: f64,
    /// Top margin in millimetres.
    #[arg(long)]
    top_mm: f64,
    /// Bottom margin in millimetres.
    #[arg(long)]
    bottom_mm: f64,
    /// Add the live book-title running head and physical page folios (requires ≥12 mm top/bottom).
    #[arg(long)]
    running_furniture: bool,
    /// Render one actual two-page visual proof (0 starts with a blank left leaf).
    #[arg(long)]
    facing_spread_index: Option<u32>,
    /// Read one exact source-bound Min Zhen archival figure sidecar.
    #[arg(long)]
    archival_figure: Option<PathBuf>,
    /// Add a symmetric digital trim inset in millimetres (1–12, at most two decimals).
    /// Typst 0.15.1 only; not an explicit BleedBox or print certification.
    #[arg(long, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture"])]
    digital_trim_inset_mm: Option<f64>,
    /// Add reciprocal endnote navigation to the horizontal digital review PDF only.
    #[arg(long, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm"])]
    digital_note_returns: bool,
    /// Generate a fresh untagged *.review-source.pdf only; keeps standard tagged output unchanged.
    #[arg(long, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm", "digital_note_returns"])]
    digital_review_source: bool,
    /// Give authored, structurally recognized dialogue a monochrome side rule in the one-up PDF proof.
    #[arg(long, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm", "digital_note_returns", "digital_review_source"])]
    editorial_dialogue: bool,
    /// Opt in to # chapters with ## subheadings in a plain one-up Markdown PDF proof.
    #[arg(long, value_enum, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm", "digital_note_returns", "digital_review_source", "editorial_dialogue"])]
    heading_policy: Option<PdfHeadingPolicy>,
    /// Keep short typed stanzas together only when measured to fit a horizontal one-up A5 proof.
    #[arg(long, conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm", "digital_note_returns", "digital_review_source", "editorial_dialogue"])]
    keep_verse_stanzas: bool,
    /// Build a linked physical-page term index from a manuscript with this exact BLAKE3.
    #[arg(long, value_name = "SOURCE_BLAKE3", conflicts_with_all = ["facing_spread_index", "archival_figure", "running_furniture", "digital_trim_inset_mm", "digital_note_returns", "digital_review_source", "editorial_dialogue", "keep_verse_stanzas"])]
    digital_scholarly_index: Option<String>,
    /// Outer bleed guide band in millimetres for facing proofs (default 3).
    #[arg(long, requires = "facing_spread_index")]
    bleed_mm: Option<f64>,
    /// Thickness of one physical sheet for spine estimate (default 0.1 mm).
    #[arg(long, requires = "facing_spread_index")]
    paper_caliper_mm: Option<f64>,
    /// Verify a source-bound authored cover geometry against this facing proof before publishing the PDF.
    #[arg(long, requires_all = ["facing_spread_index", "paper_caliper_mm"], conflicts_with_all = ["archival_figure", "running_furniture"])]
    cover_pairing: Option<PathBuf>,
    /// Write a fresh offline .zip with the verified solid cover wrap and visual facing PDF.
    #[arg(long, requires = "cover_pairing")]
    paired_review_bundle: bool,
    /// Exact authorized Met70033 JPEG beside the pairing sidecar; optional front-window review only.
    #[arg(long, requires = "paired_review_bundle")]
    paired_cover_met70033: Option<String>,
}

struct CoverPairing {
    source_blake3: String,
    cover_blake3: String,
    spec: abf_export::CoverWrapSpec,
    tolerance_um: u32,
    review_cover: Option<abf_export::cover_wrap::PairedReviewCover>,
    review_art_blake3: Option<String>,
}

impl CoverPairing {
    fn read(path: &Path, manuscript: &[u8], geometry: &PdfInteriorGeometry, bundle: bool, met_filename: Option<&str>) -> Result<Self> {
        let path = io::input(path)?;
        let v: Value = serde_json::from_slice(&io::bounded(&path, 16 * 1024)?)?;
        io::object(&v, &["schema_version", "source_blake3", "cover_manifest", "cover_manifest_blake3", "spine_tolerance_um"])?;
        if v["schema_version"].as_u64() != Some(1) {
            return Err("unsupported cover pairing schema".into());
        }
        let source_blake3 = abf_ir::content_fingerprint(manuscript);
        if v["source_blake3"].as_str() != Some(source_blake3.as_str()) {
            return Err("cover pairing manuscript fingerprint mismatch".into());
        }
        let file = v["cover_manifest"].as_str().ok_or("missing exact local cover manifest filename")?;
        if !io::safe_part(file) || !Path::new(file).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
            return Err("cover manifest must be a .json filename beside the pairing manifest".into());
        }
        let parent = path.parent().ok_or("missing cover pairing parent")?;
        let cover = io::input(&parent.join(file))?;
        if cover.parent() != Some(parent) {
            return Err("cover manifest is not beside the pairing manifest".into());
        }
        let document = io::bounded(&cover, 64 * 1024)?;
        let cover_blake3 = abf_ir::content_fingerprint(&document);
        if v["cover_manifest_blake3"].as_str() != Some(cover_blake3.as_str()) {
            return Err("cover pairing manifest fingerprint mismatch".into());
        }
        let recipe = serde_json::from_slice(&document)?;
        let spec = crate::cover_wrap::dimensions(&recipe)?;
        if ![(geometry.width_mm, spec.trim_width_um), (geometry.height_mm, spec.trim_height_um)]
            .into_iter().all(|(mm, um)| mm.is_finite() && (mm * 1000.0 - f64::from(um)).abs() < 1e-7)
        {
            return Err("authored cover trim does not exactly match the interior trim".into());
        }
        let tolerance_um = v["spine_tolerance_um"].as_u64().filter(|n| *n <= 500)
            .ok_or("cover pairing requires an explicit spine tolerance from 0 to 500 micrometres")? as u32;
        let image = met_filename.map(|name| {
            if !bundle || !io::safe_part(name) || !Path::new(name).extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
            {
                return Err("Met front review image must be a local JPEG filename beside the pairing manifest".into());
            }
            let path = io::input(&parent.join(name))?;
            let exact_size = abf_export::cover_wrap::PAIRED_MET70033_BYTES;
            if path.parent() != Some(parent) || fs::metadata(&path)?.len() != exact_size {
                return Err("Met front review image has the wrong local location or size".into());
            }
            io::bounded(&path, exact_size)
        }).transpose()?;
        let review_cover = bundle.then(|| crate::cover_wrap::prepare_bound_review(&recipe, image.as_deref())).transpose()?;
        let review_art_blake3 = image.as_deref().map(abf_ir::content_fingerprint);
        Ok(Self { source_blake3, cover_blake3, spec, tolerance_um, review_cover, review_art_blake3 })
    }

    fn validate_spine(&self, page_count: u32, mm: f64) -> Result<Value> {
        // The facing exporter already validated 0.02..=0.60 mm with three decimals.
        let caliper_um = (mm * 1000.0).round() as u32;
        let sheets = page_count.div_ceil(2);
        let estimated_um = sheets.checked_mul(caliper_um).ok_or("estimated spine overflows")?;
        let difference = self.spec.spine_width_um.abs_diff(estimated_um);
        if difference > self.tolerance_um {
            return Err(format!("authored cover spine differs by {difference} µm from the {estimated_um} µm estimate; allowed {} µm", self.tolerance_um).into());
        }
        Ok(json!({
            "source_blake3": self.source_blake3, "cover_manifest_blake3": self.cover_blake3,
            "source_page_count": page_count, "paper_sheets_rounded_up": sheets,
            "declared_sheet_caliper_um": caliper_um, "estimated_spine_um": estimated_um,
            "authored_spine_um": self.spec.spine_width_um, "spine_difference_um": difference,
            "spine_tolerance_um": self.tolerance_um,
            "matched_trim_um": [self.spec.trim_width_um, self.spec.trim_height_um],
            "cover_rendered": false, "press_approved": false,
            "scope": "Authored cover dimensions only. Paper-block estimate, not binding validation; no cover artwork, ISBN, bleed or press verification."
        }))
    }
}

struct PairedProofStage(PathBuf);

impl PairedProofStage {
    fn new(parent: &Path) -> Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let dir = parent.join(format!(".abf-cover-pair-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err("cannot reserve a private facing proof folder".into())
    }

    fn pdf(&self) -> PathBuf { self.0.join("facing.pdf") }
    fn bundle(&self) -> PathBuf { self.0.join("review.zip") }
}

impl Drop for PairedProofStage {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.pdf());
        let _ = fs::remove_file(self.bundle());
        let _ = fs::remove_dir(&self.0);
    }
}

pub(crate) fn run(args: Args) -> Result<()> {
    let out = io::out(&args.out, if args.paired_review_bundle { "zip" } else { "pdf" })?;
    let source = io::input(&args.input)?;
    let extension = source.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
    let markdown = ["md", "markdown"].iter().any(|ext| extension.eq_ignore_ascii_case(ext));
    let plain_text = ["txt", "text"].iter().any(|ext| extension.eq_ignore_ascii_case(ext));
    if !markdown && !plain_text {
        return Err("pdf-interior-proof expects a local Markdown or TXT manuscript".into());
    }
    if args.heading_policy.is_some() && !markdown {
        return Err("Markdown ATX hierarchy requires a .md or .markdown manuscript".into());
    }
    let bytes = io::bounded(&source, 8 * 1024 * 1024)?;
    if let Some(pin) = args.digital_scholarly_index.as_deref() {
        if pin.len() != 64 || !pin.bytes().all(|c| c.is_ascii_hexdigit())
            || !abf_ir::content_fingerprint(&bytes).eq_ignore_ascii_case(pin)
        {
            return Err("Scholarly page index requires the exact manuscript BLAKE3; source is stale or the pin is invalid".into());
        }
    }
    let (text, _) = abf_ingest::decode(&bytes);
    if text.trim().is_empty() {
        return Err("the manuscript is empty".into());
    }
    let title = source.file_stem().and_then(|s| s.to_str()).ok_or("invalid manuscript filename")?;
    let (book, _) = match args.heading_policy {
        Some(PdfHeadingPolicy::MarkdownAtxHierarchy) => reconstruct_with_heading_policy(
            &text, BookMeta { title: title.to_string(), ..Default::default() },
            HeadingPolicy::MarkdownAtxHierarchy,
        )?,
        None => reconstruct(&text, title),
    };
    let geometry = PdfInteriorGeometry {
        width_mm: args.width_mm, height_mm: args.height_mm,
        inner_mm: args.inner_mm, outer_mm: args.outer_mm,
        top_mm: args.top_mm, bottom_mm: args.bottom_mm,
    };
    let settings = LayoutSettings::default();
    let exporter = PdfExporter::new(
        DesignTokens::default_simple(), "", "abf", settings.clone(), "zh-CN",
    );
    if args.editorial_dialogue {
        let report = exporter.export_editorial_dialogue_proof(&book, &out, &geometry)?;
        println!("{}", json!({
            "schema_version": 1, "artifact_kind": "editorial_dialogue_proof",
            "pdf": report.path, "engine": report.engine, "bytes": report.bytes,
            "dialogue_presentation_requested": "monochrome_side_rule",
            "pdf_visuals_independently_inspected": false, "press_approved": false,
            "scope": "Digital review proof for recognized authored dialogue. Plain prose unchanged by the style selector; this receipt does not assess layout or printing."
        }));
        return Ok(());
    }
    if args.digital_review_source {
        let report = exporter.export_digital_review_source(&book, &out, &geometry)?;
        println!("{}", json!({
            "schema_version": 1, "artifact_kind": "untagged_digital_review_source",
            "pdf": report.path, "engine": report.engine, "bytes": report.bytes,
            "tags_requested": false, "pdf_structure_independently_inspected": false,
            "existing_pdf_converted": false, "press_approved": false, "pdf_ua_approved": false,
            "scope": "Fresh review source from the authored manuscript only. Keep the standard tagged production PDF. Verify SHA-256 separately before adding annotations."
        }));
        return Ok(());
    }
    if args.digital_note_returns {
        let report = exporter.export_digital_note_return_proof(&book, &out, &geometry)?;
        println!("{}", json!({
            "schema_version": 1, "artifact_kind": "digital_endnote_navigation_proof",
            "pdf": report.path, "engine": report.engine, "bytes": report.bytes,
            "binding": "left", "notes": "book_endnotes", "note_returns_requested": true,
            "pdf_links_independently_inspected": false,
            "pdf_ua_approved": false, "press_approved": false,
            "scope": "Digital reciprocal endnote navigation proof only. This receipt does not inspect link destinations, certify accessibility or approve print."
        }));
        return Ok(());
    }
    if let Some(inset) = args.digital_trim_inset_mm {
        let report = exporter.export_digital_trim_proof(&book, &out, &geometry, inset)?;
        println!("{}", json!({
            "schema_version": 1, "artifact_kind": "digital_trim_proof",
            "pdf": report.path, "engine": report.engine, "bytes": report.bytes,
            "binding": "left", "notes": "book_endnotes",
            "requested_trim_inset_mm": inset,
            "requested_trim_mm": { "width": geometry.width_mm, "height": geometry.height_mm },
            "requested_media_mm": { "width": geometry.width_mm + 2.0 * inset, "height": geometry.height_mm + 2.0 * inset },
            "pdf_page_boxes_inspected": false, "explicit_bleed_box_verified": false, "press_approved": false,
            "scope": "Digital trim proof only. Dimensions are requested, not independently inspected. No explicit BleedBox, extended artwork, PDF/X, or print certification is claimed."
        }));
        return Ok(());
    }
    let figures = args.archival_figure.as_deref().map(|path| {
        let digest = abf_ir::content_fingerprint(&bytes);
        crate::editorial_edition::editorial_figures::read_for_whole_book(path, &digest, &book, &settings)
    }).transpose()?;
    let archival = figures.as_ref().map(|figures| figures.selection());
    if let Some(spread_index) = args.facing_spread_index {
        let options = PdfFacingProofOptions {
            spread_index,
            bleed_mm: args.bleed_mm.unwrap_or(3.0),
            paper_caliper_mm: args.paper_caliper_mm.unwrap_or(0.1),
            running_furniture: args.running_furniture,
        };
        let pairing = args.cover_pairing.as_deref().map(|p|
            CoverPairing::read(p, &bytes, &geometry, args.paired_review_bundle, args.paired_cover_met70033.as_deref())).transpose()?;
        let stage = pairing.as_ref().map(|_| {
            PairedProofStage::new(out.parent().ok_or("missing proof parent directory")?)
        }).transpose()?;
        let stage_target = stage.as_ref().map(PairedProofStage::pdf);
        let target = stage_target.as_deref().unwrap_or(&out);
        let report = match &archival {
            Some(figure) => exporter.export_facing_spread_proof_with_archival_figure(&book, target, &geometry, &options, figure)?,
            None => exporter.export_facing_spread_proof(&book, target, &geometry, &options)?,
        };
        let mut receipt = json!({
            "schema_version":1, "pdf":out, "engine":report.pdf.engine,
            "bytes":report.pdf.bytes, "binding":"left", "spread_index":spread_index,
            "source_page_count":report.source_page_count, "spread":report.spread,
            "running_furniture":args.running_furniture, "notes":"book_endnotes",
            "scope":"Visual facing proof with bleed reference bands and paper-block estimate only; no artwork extension, original PDF tags and links, or press/physical print certification."
        });
        if let Some(pairing) = pairing {
            receipt["cover_pairing"] = pairing.validate_spine(report.source_page_count, options.paper_caliper_mm)?;
            if let Some(cover) = &pairing.review_cover {
                receipt["cover_pairing"]["cover_rendered"] = json!(true);
                receipt["cover_pairing"]["scope"] = json!("Matched authored dimensions and solid cover SVG. Paper-block estimate only; no artwork bleed, ISBN or press verification.");
                if let Some(blake3) = &pairing.review_art_blake3 {
                    receipt["cover_pairing"]["scope"] = json!("Matched authored dimensions and a review-only front inset. Paper-block estimate only; no artwork bleed, ISBN or press verification.");
                    receipt["cover_art"] = json!({
                        "asset_key": "met-70033", "role": "front_safe_inset_review_only",
                        "title": "Stencil with Pattern of Waves", "accession": "53.101.50",
                        "credit": "The Metropolitan Museum of Art, Gift of Clarence McKenzie Lewis, 1953",
                        "rights": "CC0-1.0", "object_url": "https://www.metmuseum.org/art/collection/search/70033",
                        "blake3": blake3, "source_bytes": abf_export::cover_wrap::PAIRED_MET70033_BYTES,
                        "presentation": "proportionally contained, uncropped; no artwork bleed"
                    });
                }
                receipt.as_object_mut().ok_or("invalid facing receipt")?.remove("pdf");
                receipt["artifact_kind"] = json!("paired_digital_print_review");
                let facing = io::bounded(target, 16 * 1024 * 1024)?;
                receipt["artifacts"] = json!({
                    "cover-wrap.svg": {
                        "role": if pairing.review_art_blake3.is_some() { "cover_wrap_with_review_inset" } else { "solid_panel_cover_wrap" },
                        "bytes": cover.as_bytes().len(),
                        "blake3": abf_ir::content_fingerprint(cover.as_bytes())
                    },
                    "facing.pdf": {
                        "role": "visual_facing_spread", "bytes": facing.len(),
                        "blake3": abf_ir::content_fingerprint(&facing)
                    }
                });
                let proof_json = serde_json::to_vec_pretty(&receipt)?;
                let archive = abf_export::cover_wrap::build_paired_review_zip(cover, &facing, &proof_json)?;
                let zip = stage.as_ref().ok_or("missing paired review stage")?.bundle();
                fs::File::create_new(&zip)?.write_all(&archive)?;
                fs::hard_link(zip, &out)?;
                println!("{}", json!({
                    "schema_version": 1, "artifact_kind": "paired_digital_print_review",
                    "zip": out, "bytes": archive.len(), "blake3": abf_ir::content_fingerprint(&archive),
                    "open_after_extraction": "open-review.html", "press_approved": false
                }));
                return Ok(());
            }
            fs::hard_link(target, &out)?;
        }
        if archival.is_some() {
            receipt["interior_archival_selection"] = json!({
                "asset_key":"cma-1985.71.4", "rights":"CC0-1.0",
                "scope":"One authorized archival plate in the source interior. Only the requested physical pages are shown."
            });
        }
        println!("{receipt}");
        return Ok(());
    }
    if let Some(figure) = &archival {
        let report = exporter.export_archival_interior_proof(
            &book, &out, &geometry, figure, args.running_furniture,
        )?;
        println!("{}", json!({
            "schema_version":1, "pdf":report.pdf.path, "engine":report.pdf.engine,
            "bytes":report.pdf.bytes, "binding":"left", "running_furniture":args.running_furniture,
            "notes":"book_endnotes", "asset_key":"cma-1985.71.4", "rights":"CC0-1.0",
            "source_width_px":report.source_width_px, "source_height_px":report.source_height_px,
            "image_height_mm":report.image_height_mm, "effective_dpi":report.effective_dpi,
            "scope":"Local visual interior proof with one verified archival plate; no color management, press approval, or physical print certification."
        }));
        return Ok(());
    }
    let proof = if args.digital_scholarly_index.is_some() {
        exporter.export_scholarly_index_proof(&book, &out, &geometry)?
    } else if args.keep_verse_stanzas {
        exporter.export_verse_keep_proof(&book, &out, &geometry)?
    } else if args.running_furniture {
        exporter.export_interior_proof_with_running_furniture(&book, &out, &geometry)?
    } else {
        exporter.export_interior_proof(&book, &out, &geometry)?
    };
    let mut receipt = json!({
        "schema_version":1, "pdf":proof.path, "engine":proof.engine, "bytes":proof.bytes,
        "binding":"left", "notes":"book_endnotes",
        "geometry_mm": {
            "width":geometry.width_mm, "height":geometry.height_mm,
            "inner":geometry.inner_mm, "outer":geometry.outer_mm,
            "top":geometry.top_mm, "bottom":geometry.bottom_mm
        },
        "scope":"Offline interior proof only; no EPUB artwork, bleed, font embedding guarantees, color approval, or physical print certification."
    });
    if args.running_furniture { receipt["running_furniture"] = json!(true); }
    if args.digital_scholarly_index.is_some() {
        receipt["scholarly_index"] = json!({
            "kind": "measured_physical_source_pages",
            "source_blake3": abf_ir::content_fingerprint(&bytes),
            "page_links_independently_inspected": false
        });
    }
    if args.keep_verse_stanzas {
        receipt["verse_keep_requested"] = json!("measured_short_stanzas");
        receipt["pdf_verse_pagination_independently_inspected"] = json!(false);
    }
    if args.heading_policy.is_some() {
        receipt["heading_policy"] = json!(HeadingPolicy::MarkdownAtxHierarchy.key());
        receipt["source_blake3"] = json!(abf_ir::content_fingerprint(&bytes));
    }
    println!("{receipt}");
    Ok(())
}
