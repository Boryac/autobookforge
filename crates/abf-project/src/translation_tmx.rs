//! Plain-text TMX 1.4 (1.4b conventions) from explicit, exact reviewed pairs.
use super::{language, TranslationError, TranslationMemory};
use serde::Deserialize;
use std::{collections::BTreeSet, fmt::Write};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TmxSelection {
    pub schema_version: u16,
    pub source_language: String,
    pub target_language: String,
    pub units: Vec<TmxUnit>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TmxUnit {
    pub paragraph_id: String,
    pub source_revision: u64,
    pub source_text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReviewedTmx {
    pub units: usize,
    pub xml: String,
}

fn xml_push(out: &mut String, text: &str) -> Result<(), TranslationError> {
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\r' => out.push_str("&#13;"),
            '\n' | '\t' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}' => out.push(c),
            _ => return Err(TranslationError::Invalid("TMX source or target contains a character forbidden by XML 1.0")),
        }
    }
    Ok(())
}

/// No implicit source excerpts and no draft or stale targets. The exact
/// caller-selected source is compared with the current registered digest.
pub fn export_reviewed_tmx(
    memory: &TranslationMemory, selection: &TmxSelection,
) -> Result<ReviewedTmx, TranslationError> {
    if selection.schema_version != 1 || selection.units.is_empty() || selection.units.len() > 256
        || selection.source_language.len() > 64 || selection.target_language.len() > 64 {
        return Err(TranslationError::Invalid("TMX selection version, size or language is invalid"));
    }
    let source_language = language(&selection.source_language)?;
    let target_language = language(&selection.target_language)?;
    if source_language == target_language {
        return Err(TranslationError::Invalid("TMX source and target languages must differ"));
    }

    let mut escaped = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n");
    writeln!(escaped,
        "  <header creationtool=\"AutoBookForge\" creationtoolversion=\"{}\" datatype=\"plaintext\" segtype=\"paragraph\" adminlang=\"en\" srclang=\"{source_language}\" o-tmf=\"AutoBookForge\"/>\n  <body>",
        env!("CARGO_PKG_VERSION")
    ).unwrap();
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    for unit in &selection.units {
        if unit.paragraph_id.is_empty() || unit.paragraph_id.len() > 256
            || unit.paragraph_id.chars().any(char::is_control) || !seen.insert(unit.paragraph_id.as_str())
            || unit.source_text.trim().is_empty() || unit.source_text.len() > 64 * 1024
        {
            return Err(TranslationError::Invalid("blank, duplicate or excessive TMX unit"));
        }
        let p = memory.paragraphs.get(&unit.paragraph_id)
            .ok_or_else(|| TranslationError::MissingParagraph(unit.paragraph_id.clone()))?;
        if p.source_revision != unit.source_revision || p.source_language != source_language
            || p.fingerprint != abf_ir::content_fingerprint(unit.source_text.as_bytes())
        {
            return Err(TranslationError::StaleRevision);
        }
        let target = p.translations.get(&target_language)
            .filter(|target| target.reviewed && target.source_revision == p.source_revision)
            .ok_or(TranslationError::Invalid("TMX requires an exact current reviewed target for every unit"))?;

        if target.text.len() > 64 * 1024 || total + unit.source_text.len() + target.text.len() > 2 * 1024 * 1024 {
            return Err(TranslationError::Invalid("TMX segment text exceeds export limit"));
        }
        total += unit.source_text.len() + target.text.len();
        escaped.push_str("    <tu tuid=\"");
        xml_push(&mut escaped, &unit.paragraph_id)?;
        writeln!(escaped, "\">\n      <prop type=\"x-abf-source-revision\">{}</prop>\n      <prop type=\"x-abf-source-blake3\">{}</prop>",
            p.source_revision, p.fingerprint).unwrap();
        write!(escaped, "      <tuv xml:lang=\"{source_language}\"><seg>").unwrap();
        xml_push(&mut escaped, &unit.source_text)?;
        writeln!(escaped, "</seg></tuv>").unwrap();
        write!(escaped, "      <tuv xml:lang=\"{target_language}\"><seg>").unwrap();
        xml_push(&mut escaped, &target.text)?;
        escaped.push_str("</seg></tuv>\n    </tu>\n");
    }
    escaped.push_str("  </body>\n</tmx>\n");
    Ok(ReviewedTmx { units: selection.units.len(), xml: escaped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_stale_revision_unreviewed_target_and_invalid_xml() {
        let mut m = TranslationMemory::default();
        m.set_source("p1", "en", 4, "Original").unwrap();
        m.set_draft("p1", "fr", 4, "Source\0").unwrap();
        let mut s = TmxSelection {
            schema_version: 1, source_language: "en".into(), target_language: "fr".into(),
            units: vec![TmxUnit { paragraph_id: "p1".into(), source_revision: 4, source_text: "Original".into() }],
        };
        assert!(export_reviewed_tmx(&m, &s).is_err());
        m.review("p1", "fr", 4, "Source\0").unwrap();
        assert!(export_reviewed_tmx(&m, &s).unwrap_err().to_string().contains("forbidden by XML"));
        m.set_draft("p1", "fr", 4, "Origine").unwrap();
        m.review("p1", "fr", 4, "Origine").unwrap();
        assert_eq!(export_reviewed_tmx(&m, &s).unwrap().units, 1);
        s.units[0].source_revision = 3;
        assert!(matches!(export_reviewed_tmx(&m, &s), Err(TranslationError::StaleRevision)));
    }
}
