//! Internal reconciliation of existing identifier records; never assigns ISBNs.
use super::{normalize_isbn13, CatalogError, DistributionCatalog, PublicationFormat};
use crate::editions::{EditionKind, EditionLineage};
use serde::Serialize;

pub const IDENTIFIER_SNAPSHOT_LIMIT: usize = 1024 * 1024;

impl DistributionCatalog {
    pub fn from_identifier_snapshot(bytes: &[u8]) -> Result<Self, CatalogError> {
        if bytes.len() > IDENTIFIER_SNAPSHOT_LIMIT {
            return Err(CatalogError::Invalid("identifier catalog snapshot exceeds 1 MiB"));
        }
        let catalog: Self = serde_json::from_slice(bytes)?;
        catalog.validate()?;
        Ok(catalog)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EnteredIsbnFormat { Isbn10, Isbn13 }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IsbnRecordComparison {
    MatchesSelectedSku,
    DifferentFromSelectedSku,
    SelectedSkuHasNoIsbn,
    RecordedUnderOtherSku { sku: String, edition_id: String, format: PublicationFormat },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CandidateIsbnCheck {
    NotSupplied,
    InvalidFormatOrChecksum,
    Checked { entered_as: EnteredIsbnFormat, equivalent_isbn13: String, comparison: IsbnRecordComparison },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EditionIdentifierLink {
    NotChecked,
    MissingFromSelectedLineage,
    Linked { kind: EditionKind, parent: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdentifierReport {
    pub sku: String,
    pub edition_id: String,
    pub format: PublicationFormat,
    pub recorded_isbn13: Option<String>,
    pub candidate: CandidateIsbnCheck,
    pub edition_link: EditionIdentifierLink,
    pub publication_approved: bool,
    pub scope: &'static str,
}

fn normalize_entered(input: &str) -> Option<(EnteredIsbnFormat, String)> {
    if input.len() > 48 || !input.is_ascii() { return None; }
    let compact: Vec<_> = input.bytes().filter(|b| !matches!(b, b'-' | b' ')).collect();
    if compact.len() != 10 {
        return normalize_isbn13(input).ok().map(|isbn| (EnteredIsbnFormat::Isbn13, isbn));
    }
    let digits = &compact[..9];
    if !digits.iter().all(u8::is_ascii_digit) { return None; }
    let final_digit = match compact[9] {
        b'X' | b'x' => 10,
        b'0'..=b'9' => u32::from(compact[9] - b'0'),
        _ => return None,
    };
    let isbn10_sum = digits.iter().enumerate().map(|(i, b)| (10 - i as u32) * u32::from(b - b'0')).sum::<u32>();
    if (isbn10_sum + final_digit) % 11 != 0 { return None; }
    let base = format!("978{}", std::str::from_utf8(digits).ok()?);
    let sum = base.bytes().enumerate().map(|(i, b)| u32::from(b - b'0') * if i % 2 == 0 { 1 } else { 3 }).sum::<u32>();
    let equivalent = format!("{base}{}", (10 - sum % 10) % 10);
    normalize_isbn13(&equivalent).ok().map(|isbn| (EnteredIsbnFormat::Isbn10, isbn))
}

pub fn check_edition_identifiers(
    catalog: &DistributionCatalog, sku: &str, lineage: Option<&EditionLineage>, supplied: Option<&str>,
) -> Result<IdentifierReport, CatalogError> {
    let p = catalog.product(sku).ok_or(CatalogError::Invalid("unknown SKU in selected local catalog"))?;
    let candidate = match supplied {
        None => CandidateIsbnCheck::NotSupplied,
        Some(input) => match normalize_entered(input) {
            None => CandidateIsbnCheck::InvalidFormatOrChecksum,
            Some((entered_as, equivalent_isbn13)) => {
                let comparison = if p.isbn.as_ref() == Some(&equivalent_isbn13) {
                    IsbnRecordComparison::MatchesSelectedSku
                } else if let Some(other) = catalog.products().find(|p| p.isbn.as_ref() == Some(&equivalent_isbn13)) {
                    IsbnRecordComparison::RecordedUnderOtherSku {
                        sku: other.sku.clone(), edition_id: other.edition_id.clone(), format: other.format,
                    }
                } else if p.isbn.is_none() {
                    IsbnRecordComparison::SelectedSkuHasNoIsbn
                } else {
                    IsbnRecordComparison::DifferentFromSelectedSku
                };
                CandidateIsbnCheck::Checked { entered_as, equivalent_isbn13, comparison }
            }
        },
    };
    let edition_link = match lineage {
        None => EditionIdentifierLink::NotChecked,
        Some(s) => s.get(&p.edition_id).map_or(EditionIdentifierLink::MissingFromSelectedLineage, |e|
            EditionIdentifierLink::Linked { kind: e.kind, parent: e.parent.clone() }),
    };
    Ok(IdentifierReport {
        sku: p.sku.clone(), edition_id: p.edition_id.clone(), format: p.format, recorded_isbn13: p.isbn.clone(),
        candidate, edition_link, publication_approved: false,
        scope: "Local syntax, checksum and catalog/lineage comparison only; no range, registry, ownership or distribution approval.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_x_and_current_isbn_are_checked_without_assignments() {
        assert_eq!(normalize_entered("0-8044-2957-X"), Some((EnteredIsbnFormat::Isbn10,"9780804429573".into())));
        assert_eq!(normalize_entered("978-0-306-40615-7"), Some((EnteredIsbnFormat::Isbn13,"9780306406157".into())));
        for bad in ["0-8044-2957-0", "9780306406158", "9790123456785", "x804429570", "９７８０３０６４０６１５７"] {
            assert!(normalize_entered(bad).is_none());
        }
    }
}
