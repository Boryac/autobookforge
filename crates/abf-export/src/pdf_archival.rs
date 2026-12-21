//! Local one-plate interior proof with the exact reviewed archival JPEG.

use super::*;
use crate::{FigureCaption, MetFigureEdition};

/// Visually verified portrait source is bounded here, not a generic raster selector.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfArchivalProofReport {
    pub pdf: PdfReport,
    pub source_width_px: u32,
    pub source_height_px: u32,
    pub image_height_mm: f64,
    pub effective_dpi: f64,
}

impl PdfExporter {
    /// Place one explicitly selected, source-anchored Min Zhen archive figure.
    /// Does not use additional artwork, font downloads, fallback to a browser, or modify source.
    pub fn export_archival_interior_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
        figure: &MetFigureEdition<'_>, running_furniture: bool,
    ) -> Result<PdfArchivalProofReport, ExportError> {
        let page = interior_typst_page(book, geometry, running_furniture)?;
        let source = self.archival_proof_source(book, geometry, &page, figure)?;
        let (output, parent) = fresh_interior_pdf(out_path)?;
        let program = which("typst").ok_or_else(|| ExportError::Layout(
            "Archival interior proof requires a local Typst executable on PATH".into()
        ))?;
        let scratch = PdfScratch::create_at(&parent)?;
        std::fs::write(scratch.dir.join("archive.jpg"), figure.bytes)?;
        let probe = EngineProbe { engine: PdfEngine::Typst, program };
        let pdf = self.export_rendered_in(book, &output, &probe, Some(&source), scratch, true)?;
        let source_height_px = 3400;
        let image_height_mm = crate::pdf_notes::ARCHIVAL_PROOF_HEIGHT_MM;
        Ok(PdfArchivalProofReport {
            pdf, source_width_px: 2183, source_height_px, image_height_mm,
            effective_dpi: f64::from(source_height_px) * 25.4 / image_height_mm,
        })
    }
    /// Reuse exactly the same verified archival interior projection for a visual spread.
    /// The enclosing exporter writes only the already confirmed JPEG to its own scratch.
    pub(super) fn archival_proof_source(
        &self, book: &Book, geometry: &PdfInteriorGeometry, page: &str,
        figure: &MetFigureEdition<'_>,
    ) -> Result<String, ExportError> {
        if geometry.width_mm - geometry.inner_mm - geometry.outer_mm < 85.0
            || geometry.height_mm - geometry.top_mm - geometry.bottom_mm < 145.0
        {
            return Err(ExportError::Layout("Archival interior proof requires a content box of at least 85 × 145 mm".into()));
        }
        if figure.placements.len() != 1 {
            return Err(ExportError::Layout("Archival interior proof requires one explicit plate placement".into()));
        }
        let prepared = crate::editorial_figures::PreparedFigures::new_whole_book(book, &self.settings, figure)?;
        let Some((chapter, block, placement)) = prepared.single_archival_placement() else {
            return Err(ExportError::Layout("Archival interior proof requires the exact Min Zhen museum print JPEG, not screen art or another asset".into()));
        };
        let FigureCaption::Text(caption) = &placement.caption else {
            return Err(ExportError::Layout("Archival interior proof requires a visible author caption".into()));
        };
        if caption.chars().count() > 140 || placement.alt.chars().count() > 240 {
            return Err(ExportError::Layout("Archival interior proof caption is limited to 140 characters and alt to 240".into()));
        }
        let source = crate::pdf_notes::render_archival_interior_with_page(
            book, &self.tokens, &self.settings, page,
            &crate::pdf_notes::ArchivalProofPlate { chapter, block, caption, alt: &placement.alt, credit: prepared.asset.into() },
        );
        Ok(source)
    }
}

/// Independent source-level checks use no external process.
#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter, Block, Span};

    #[test]
    fn archival_proof_never_uses_arbitrary_images_or_implicit_geometry() {
        let mut book = Book::new(BookMeta { title: "Archive test".into(), ..Default::default() });
        let anchored = Block::paragraph("Selected visible paragraph").with_span(Span::new(1, 27));
        let mut c = Chapter::new("only", "Chapter");
        c.push(Block::heading(1, "Chapter").with_span(Span::new(0, 1)));
        c.push(anchored.clone());
        book.push(c);
        let geometry = PdfInteriorGeometry {
            width_mm:148.0, height_mm:210.0, inner_mm:22.0, outer_mm:12.0, top_mm:15.0,bottom_mm:15.0,
        };
        let placement = crate::FigurePlacement {
            chapter_id:"only".into(), block_index:1, block_fingerprint:crate::figure_block_fingerprint(&anchored),
            alt:"Portrait archive".into(), caption:FigureCaption::Omitted,
        };
        let plates = [placement];
        let selected = MetFigureEdition { bytes:&[], placements:&plates };
        let exporter = PdfExporter::new(DesignTokens::default_simple(), "", "abf", LayoutSettings::default(), "en");
        let dummy = Path::new("file-never-created.pdf");
        let bad = PdfInteriorGeometry { inner_mm:54.0, ..geometry };
        let err = exporter.export_archival_interior_proof(&book, dummy, &bad, &selected, false).unwrap_err();
        assert!(err.to_string().contains("content box"));
        let malformed = MetFigureEdition { bytes:b"\xff\xd8\xff", placements:&plates };
        let err = exporter.export_archival_interior_proof(&book, dummy, &geometry, &malformed, false).unwrap_err();
        assert!(err.to_string().contains("exact locally verified JPEG"));
    }
}

