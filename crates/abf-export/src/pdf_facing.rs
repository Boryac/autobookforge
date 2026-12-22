//! Opt-in print-geometry proof made from native interior PDF pages, not a press file.

use super::*;

use abf_layout::print_proof::{PrintSpec, PrintSpread};

#[derive(Debug, Clone, Copy)]
pub struct PdfFacingProofOptions {
    /// Zero-based reading spread; spread 0 starts with the right-hand first page.
    pub spread_index: u32,
    pub bleed_mm: f64,
    /// Thickness of a physical paper sheet, used only for the paper-block estimate.
    pub paper_caliper_mm: f64,
    pub running_furniture: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfFacingProofReport {
    pub pdf: PdfReport,
    pub spread: PrintSpread,
    pub source_page_count: u32,
}

impl PdfFacingProofOptions {
    fn validate(self) -> Result<(), ExportError> {
        if !(1.0..=12.0).contains(&self.bleed_mm)
            || !(0.02..=0.60).contains(&self.paper_caliper_mm)
            || (self.bleed_mm * 100.0 - (self.bleed_mm * 100.0).round()).abs() > 1e-8
            || (self.paper_caliper_mm * 1000.0 - (self.paper_caliper_mm * 1000.0).round()).abs() > 1e-8
            || self.spread_index > 1024
        {
            return Err(ExportError::Layout(
                "Facing proof requires 1–12 mm bleed (two decimals), 0.02–0.60 mm sheet caliper (three decimals), and spread index 0–1024".into()
            ));
        }
        Ok(())
    }
}

fn count_pages(value: &[u8]) -> Result<u32, ExportError> {
    let count = std::str::from_utf8(value).ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|n| (1..=2048).contains(n));
    count.ok_or_else(|| ExportError::Process("Typst did not report a valid 1–2048 source page count".into()))
}

fn typst_result(output: std::process::Output, phase: &str) -> Result<std::process::Output, ExportError> {
    if output.status.success() { return Ok(output); }
    let detail = String::from_utf8_lossy(&output.stderr).chars().take(1200).collect::<String>();
    Err(ExportError::Process(format!("Typst facing proof {phase} failed: {detail}")))
}

fn proof_source(proof: &PrintSpread) -> String {
    let (w, h) = (proof.bleed.width, proof.bleed.height);
    let mut out = format!("#set page(width: {w:.2}mm, height: {h:.2}mm, margin: 0mm, fill: rgb(\"#edf0f3\"))\n");
    for leaf in [&proof.left, &proof.right] {
        let r = leaf.trim;
        // Paint a paper rectangle for a real or intentionally blank leaf.
        writeln!(out, "#place(top + left, dx: {:.2}mm, dy: {:.2}mm, rect(width: {:.2}mm, height: {:.2}mm, fill: white, stroke: none))",
            r.x, r.y, r.width, r.height).unwrap();
        if let Some(n) = leaf.number {
            writeln!(out, "#place(top + left, dx: {:.2}mm, dy: {:.2}mm, image(\"interior.pdf\", page: {n}, width: {:.2}mm, height: {:.2}mm, fit: \"contain\", alt: \"Interior proof page {n}\"))",
                r.x, r.y, r.width, r.height).unwrap();
        }
    }
    // Fixed visual marks remain in the external bleed bands, never over content.
    let b = proof.left.trim.y;
    let bottom = h - b;
    let right = w - b;
    let mark = b * 0.68;
    let near = b * 0.13;
    for x in [b, right] {
        for y in [near, bottom + near] {
            writeln!(out, "#place(top + left, dx: {x:.3}mm, dy: {y:.3}mm, line(end: (0mm, {mark:.3}mm), stroke: .18mm + rgb(\"#475569\")))").unwrap();
        }
    }
    for x in [near, right + near] {
        for y in [b, bottom] {
            writeln!(out, "#place(top + left, dx: {x:.3}mm, dy: {y:.3}mm, line(end: ({mark:.3}mm, 0mm), stroke: .18mm + rgb(\"#475569\")))").unwrap();
        }
    }
    let fold = proof.fold_x_mm;
    for y in [near, bottom + near] {
        writeln!(out, "#place(top + left, dx: {fold:.2}mm, dy: {y:.3}mm, line(end: (0mm, {mark:.3}mm), stroke: .18mm + rgb(\"#6d28a8\")))").unwrap();
    }
    out
}

impl PdfExporter {
    /// Render one genuine left-to-right facing preview with local Typst 0.15+.
    /// The input is the same known manuscript projection as the interior proof; never
    /// accepts an arbitrary PDF path. The result is visual only, not tagged PDF or press approval.
    pub fn export_facing_spread_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
        options: &PdfFacingProofOptions,
    ) -> Result<PdfFacingProofReport, ExportError> {
        self.export_facing_spread_inner(book, out_path, geometry, options, None)
    }

    /// Impose a visual spread from the same explicit one-plate archival interior.
    /// The generated photo is not placed anew at spread scale. Original PDF tags
    /// and links are not preserved by this visual proof.
    pub fn export_facing_spread_proof_with_archival_figure(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
        options: &PdfFacingProofOptions, figure: &crate::MetFigureEdition<'_>,
    ) -> Result<PdfFacingProofReport, ExportError> {
        self.export_facing_spread_inner(book, out_path, geometry, options, Some(figure))
    }

    fn export_facing_spread_inner(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
        options: &PdfFacingProofOptions, figure: Option<&crate::MetFigureEdition<'_>>,
    ) -> Result<PdfFacingProofReport, ExportError> {
        options.validate()?;
        if book.chapters.is_empty() || book.chapters.len() > 256 || book.total_blocks() > 32_000 {
            return Err(ExportError::Layout("Facing proof requires a bounded nonempty manuscript".into()));
        }
        let page = interior_typst_page(book, geometry, options.running_furniture)?;
        let mut source = match figure {
            Some(figure) => self.archival_proof_source(book, geometry, &page, figure)?,
            None => crate::pdf_notes::render_interior_with_page(book, &self.tokens, &self.settings, &page),
        };
        let (output, parent) = fresh_interior_pdf(out_path)?;
        let program = which("typst").ok_or_else(|| ExportError::Layout(
            "Facing spread proof requires a local Typst executable on PATH (0.15 or later)".into()
        ))?;
        let scratch = PdfScratch::create_at(&parent)?;
        let command = || {
            let mut cmd = Command::new(&program);
            cmd.current_dir(&scratch.dir).stdin(Stdio::null());
            cmd
        };
        let version = typst_result(command().arg("--version").output()?, "version check")?;
        let supported = std::str::from_utf8(&version.stdout).ok()
            .and_then(|s| s.split_whitespace().nth(1))
            .and_then(|v| v.split_once('.'))
            .and_then(|(major, rest)| Some((major.parse::<u32>().ok()?, rest.split('.').next()?.parse::<u32>().ok()?)))
            .is_some_and(|(major, minor)| major > 0 || minor >= 15);
        if !supported {
            return Err(ExportError::Process("Facing spread proof requires local Typst 0.15 or later (PDF image import)".into()));
        }
        let input = scratch.dir.join("interior.typ");
        let original = scratch.dir.join("interior.pdf");
        let spread_source = scratch.dir.join("facing.typ");
        let rendered = scratch.dir.join("facing.pdf");
        if let Some(figure) = figure {
            std::fs::write(scratch.dir.join("archive.jpg"), figure.bytes)?;
        }
        if source.len() > 8 * 1024 * 1024 {
            return Err(ExportError::Layout("Facing proof Typst source exceeds 8 MiB".into()));
        }
        source.push_str("\n#context [#metadata(counter(page).final().first()) <abf-proof-pages>]\n");
        std::fs::write(&input, source)?;
        let count = typst_result(command().args(["eval", "query(<abf-proof-pages>).first().value", "--in"])
            .arg(&input).args(["--format", "json", "--root"]).arg(&scratch.dir).output()?, "page count")?;
        let source_page_count = count_pages(&count.stdout)?;
        let spec = PrintSpec {
            trim_width_mm: geometry.width_mm, trim_height_mm: geometry.height_mm, bleed_mm: options.bleed_mm,
            inner_margin_mm: geometry.inner_mm, outer_margin_mm: geometry.outer_mm, top_margin_mm: geometry.top_mm,
            bottom_margin_mm: geometry.bottom_mm, paper_caliper_mm: options.paper_caliper_mm, page_count: source_page_count,
        };
        let spread = spec.spread(options.spread_index).map_err(|e| ExportError::Layout(e.to_string()))?;
        let compile = |source: &Path, destination: &Path| {
            command().args(["compile", "--pdf-standard", "1.7", "--root"]).arg(&scratch.dir)
                .arg(source).arg(destination).output()
        };
        typst_result(compile(&input, &original)?, "interior render")?;
        if checked_pdf(&original)? > 64 * 1024 * 1024 {
            return Err(ExportError::Process("Facing proof's generated interior PDF exceeds 64 MiB".into()));
        }
        std::fs::write(&spread_source, proof_source(&spread))?;
        typst_result(compile(&spread_source, &rendered)?, "spread render")?;
        let bytes = checked_pdf(&rendered)?;
        // Never replace an existing user file even if one appears after the initial check.
        std::fs::hard_link(&rendered, &output)?;
        Ok(PdfFacingProofReport {
            pdf: PdfReport { path: output, engine: "typst", bytes }, spread, source_page_count
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_count_and_bounds_fail_closed() {
        assert_eq!(count_pages(b"3\n").unwrap(), 3);
        for invalid in [b"0".as_slice(), b"2049", b"3\n4", b"\"3\"", b"[]"] {
            assert!(count_pages(invalid).is_err());
        }
        let mut options = PdfFacingProofOptions { spread_index: 0, bleed_mm: 3.0, paper_caliper_mm: 0.10, running_furniture: false };
        assert!(options.validate().is_ok());
        options.bleed_mm = f64::NAN;
        assert!(options.validate().is_err());
    }

    #[test]
    fn genuine_pdf_page_selectors_skip_opening_blank_and_preserve_facing_order() {
        let spec = PrintSpec {
            trim_width_mm: 148.0, trim_height_mm: 210.0, bleed_mm: 3.0, inner_margin_mm: 22.0,
            outer_margin_mm: 12.0, top_margin_mm: 15.0, bottom_margin_mm: 15.0,
            page_count: 4, paper_caliper_mm: 0.1,
        };
        let start = proof_source(&spec.spread(0).unwrap());
        assert_eq!(start.matches("image(\"interior.pdf\"").count(), 1);
        assert!(start.contains("dx: 151.00mm, dy: 3.00mm, image(\"interior.pdf\", page: 1"));
        let middle = proof_source(&spec.spread(1).unwrap());
        assert!(middle.contains("dx: 3.00mm, dy: 3.00mm, image(\"interior.pdf\", page: 2"));
        assert!(middle.contains("dx: 151.00mm, dy: 3.00mm, image(\"interior.pdf\", page: 3"));
        assert!(middle.contains("width: 302.00mm, height: 216.00mm"));
    }
}

