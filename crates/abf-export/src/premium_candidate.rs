use crate::{escape_html, ExportError};
use abf_layout::premium_profiles::premium_profile;

pub const IDS: &[&str] = &[
    "folio-quiet",
    "epigraph-rail",
    "illustration-lead",
    "scholarly-reader",
    "ribbon-romance",
    "learning-objectives",
    "centered-gate",
    "exercise-workbook",
    "layered-outline",
    "ledger-letters",
    "procedure-card",
    "suspense-silence",
    "anthology-divider",
    "compact-reference",
    "biography-timeline",
    "lesson-sidebar",
    "interface-rail",
    "illustrated-serial",
    "editorial-spread",
    "margin-index",
    "wuxia-scroll",
    "vignette-sections",
    "evidence-plates",
    "diary-dateline",
    "casebrief",
    "article-abstract",
    "manuscript-frame",
    "specimen-catalog",
    "notebook-fragments",
    "clue-dossier",
    "monograph-handbook",
    "alternating-plate",
    "still-between",
    "portrait-essay",
    "inline-story",
    "crest-saga",
    "fullbleed-proof",
    "double-caption",
    "margin-annotation",
    "travel-itinerary",
    "gallery-cards",
    "photographic-essay",
];

/// Implemented preview mappings, not publication-approved catalog entries.
pub fn premium_candidate_ids() -> &'static [&'static str] {
    IDS
}

/// Reuse the exporter role/candidate availability gate without writing output.
pub fn validate_premium_candidate(profile_id: &str, has_figures: bool) -> Result<(), ExportError> {
    Candidate::new(profile_id, has_figures).map(|_| ())
}

pub(crate) struct Candidate {
    id: &'static str,
    pub(crate) system_message_panels: bool,
    pub(crate) compact_waves_credit: bool,
    pub(crate) hanging_verse_lines: bool,
    pub(crate) dialogue_reading_turns: std::collections::BTreeSet<(String, usize)>,
}

impl Candidate {
    pub(crate) fn new(profile_id: &str, has_figures: bool) -> Result<Self, ExportError> {
        let profile = premium_profile(profile_id)
            .filter(|profile| IDS.contains(&profile.id))
            .ok_or_else(|| {
                ExportError::Layout("profile has no implemented premium preview mapping".into())
            })?;
        if matches!(profile.id, "illustration-lead" | "illustrated-serial" | "editorial-spread" | "evidence-plates" | "specimen-catalog" | "alternating-plate" | "still-between" | "inline-story" | "fullbleed-proof" | "double-caption" | "travel-itinerary" | "gallery-cards" | "photographic-essay") && !has_figures {
            return Err(ExportError::Layout(format!(
                "{} requires an explicitly anchored verified illustration", profile.id
            )));
        }
        Ok(Self { id: profile.id, system_message_panels: false, compact_waves_credit: false, hanging_verse_lines: false, dialogue_reading_turns: Default::default() })
    }
    pub(crate) fn open_section_with_classical(&self, whole_book: bool, opening: Option<abf_layout::classical_plan::ClassicalOpening>) -> String {
        let role = opening.map(|role| format!(" {}", role.css_class())).unwrap_or_default();
        let semantic = if whole_book { " epub:type=\"chapter\"" } else { "" };
        format!(
            "<section class=\"abf-chapter abf-candidate abf-candidate-{}{role}\"{semantic}>\n",
            self.id
        )
    }
    pub(crate) fn opener(&self, heading: &str) -> String {
        format!("<header class=\"abf-candidate-opener\">{heading}</header>\n")
    }
    pub(crate) fn fallback_opener(&self, title: &str) -> String {
        self.opener(&format!(
            "<p class=\"abf-candidate-title\">{}</p>",
            escape_html(title)
        ))
    }
    /// Native notice styling never guesses from words, dialogue, language, or punctuation.
    pub(crate) fn is_system_message(&self, block: &abf_ir::Block) -> bool {
        self.system_message_panels
            && block.kind == abf_ir::BlockKind::Paragraph
            && block.text.strip_prefix("【系统】").is_some_and(|message| !message.trim().is_empty())
    }
    pub(crate) fn case_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        if self.id != "casebrief" { return None; }
        let has_payload = |prefix| block.text.strip_prefix(prefix).is_some_and(|s| !s.trim().is_empty());
        match block.kind {
            abf_ir::BlockKind::Exercise if has_payload("【习题】") || has_payload("【练习】") => Some(" abf-case-prompt"),
            abf_ir::BlockKind::Sidebar if has_payload("【旁注】评议：") => Some(" abf-case-critique"),
            _ => None,
        }
    }
    pub(crate) fn article_abstract_role(&self, block: &abf_ir::Block, is_opening: bool) -> Option<&'static str> {
        (self.id == "article-abstract" && is_opening && block.kind == abf_ir::BlockKind::Sidebar
            && block.text.strip_prefix("【旁注】摘要：").is_some_and(|s| !s.trim().is_empty()))
            .then_some(" abf-authored-abstract")
    }
    pub(crate) fn stage_manuscript_dialogue(&self, block: &abf_ir::Block, rendered: &str) -> Option<String> {
        if self.id != "manuscript-frame" || block.kind != abf_ir::BlockKind::Dialogue || block.translation.is_some() {
            return None;
        }
        let split = block.text.find([':', '：'])?;
        let author_label = &block.text[..split];
        let cue_end = split + block.text[split..].chars().next()?.len_utf8();
        if author_label.trim() != author_label || !(1..=16).contains(&author_label.chars().count())
            || !author_label.chars().all(|c| c.is_alphanumeric() || matches!(c, '·' | ' '))
            || block.text[cue_end..].trim().is_empty() { return None; }
        let cue = escape_html(&block.text[..cue_end]);
        // Only wrap the validated, already-rendered normal dialogue fragment.
        // This preserves note anchors, punctuation and all inline speech content.
        let speech = rendered.strip_prefix("<p class=\"abf-dialogue\">")?
            .strip_prefix(cue.as_str())?.strip_suffix("</p>")?;
        Some(format!("<p class=\"abf-dialogue abf-manuscript-dialogue\"><span class=\"abf-manuscript-cue\">{cue}</span><span class=\"abf-manuscript-speech\">{speech}</span></p>"))
    }
    pub(crate) fn specimen_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        (self.id == "specimen-catalog" && block.kind == abf_ir::BlockKind::Sidebar
            && block.text.strip_prefix("【旁注】编号：").is_some_and(|s| !s.trim().is_empty()))
            .then_some(" abf-specimen-label")
    }
    pub(crate) fn dossier_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        (self.id == "clue-dossier" && block.kind == abf_ir::BlockKind::Sidebar
            && block.text.strip_prefix("【旁注】线索：").is_some_and(|text| !text.trim().is_empty()))
            .then_some(" abf-dossier-clue")
    }
    pub(crate) fn handbook_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        (self.id == "monograph-handbook" && block.kind == abf_ir::BlockKind::KnowledgeBox
            && block.text.strip_prefix("【要点】").is_some_and(|text| !text.trim().is_empty()))
            .then_some(" abf-handbook-checkpoint")
    }
    pub(crate) fn portrait_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        (self.id == "portrait-essay" && block.kind == abf_ir::BlockKind::Dialogue
            && block.translation.is_none()
            && block.text.strip_prefix("自述：").is_some_and(|text| !text.trim().is_empty()))
            .then_some(" abf-portrait-voice")
    }
    pub(crate) fn crest_role(&self, block: &abf_ir::Block) -> Option<&'static str> {
        if self.id != "crest-saga" || block.kind != abf_ir::BlockKind::Verse || block.translation.is_some() {
            return None;
        }
        // These are layout bounds for already-typed source verse, not a verse classifier.
        // Keep inline markup, annotation syntax, and mixed scripts in the horizontal flow.
        let mut count = 0;
        for line in block.text.lines() {
            count += 1;
            let mut han = 0;
            let mut chars = 0;
            for ch in line.trim().chars() {
                chars += 1;
                match ch {
                    '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' => han += 1,
                    '，' | '。' | '、' | '；' | '！' | '？' => (),
                    _ => return None,
                }
            }
            if count > 6 || han < 4 || chars > 10 {
                return None;
            }
        }
        (3..=6).contains(&count).then_some(" abf-crest-verse")
    }
    pub(crate) fn wide_picture_stage(&self) -> bool {
        self.id == "fullbleed-proof"
    }
    pub(crate) fn caption_companion(&self) -> bool {
        self.id == "double-caption"
    }
    pub(crate) fn margin_pair(&self, body: &abf_ir::Block, note: &abf_ir::Block) -> bool {
        self.id == "margin-annotation"
            && body.kind == abf_ir::BlockKind::Paragraph
            && !body.text.trim().is_empty()
            && body.translation.is_none()
            && note.kind == abf_ir::BlockKind::Sidebar
            && note.translation.is_none()
            && note.text.strip_prefix("【旁注】校注：").is_some_and(|text| !text.trim().is_empty())
    }
    pub(crate) fn travel_itinerary(&self) -> bool {
        self.id == "travel-itinerary"
    }

    pub(crate) fn travel_signature(&self, chapter: &abf_ir::Chapter) -> bool {
        let [heading, signature, ..] = chapter.blocks.as_slice() else {
            return false;
        };
        self.travel_itinerary()
            && matches!(heading.kind, abf_ir::BlockKind::Heading { level: 1 })
            && !heading.text.trim().is_empty()
            && heading.span.is_some_and(|span| !span.is_empty())
            && signature.kind == abf_ir::BlockKind::Sidebar
            && signature.span.is_some_and(|span| !span.is_empty())
            && signature.translation.is_none()
            && signature.text.strip_prefix("【旁注】途程：").is_some_and(|text| !text.trim().is_empty())
    }
    pub(crate) fn gallery_index(&self) -> bool {
        self.id == "gallery-cards"
    }
    pub(crate) fn css(&self) -> &'static str {
        match self.id {
            "folio-quiet" => FOLIO,
            "epigraph-rail" => EPIGRAPH,
            "illustration-lead" => ILLUSTRATION,
            "scholarly-reader" => SCHOLARLY,
            "ribbon-romance" => ROMANCE,
            "learning-objectives" => LEARNING,
            "centered-gate" => CENTERED_GATE,
            "exercise-workbook" => EXERCISE_WORKBOOK,
            "layered-outline" => LAYERED_OUTLINE,
            "ledger-letters" => LEDGER_LETTERS,
            "procedure-card" => PROCEDURE_CARD,
            "suspense-silence" => SUSPENSE_SILENCE,
            "anthology-divider" => ANTHOLOGY_DIVIDER,
            "compact-reference" => COMPACT_REFERENCE,
            "biography-timeline" => BIOGRAPHY_TIMELINE,
            "lesson-sidebar" => LESSON_SIDEBAR,
            "interface-rail" => INTERFACE_RAIL,
            "illustrated-serial" => ILLUSTRATED_SERIAL,
            "editorial-spread" => EDITORIAL_COLUMNS,
            "margin-index" => MARGIN_INDEX,
            "wuxia-scroll" => WUXIA_JOURNEY,
            "vignette-sections" => VIGNETTE_SECTIONS,
            "evidence-plates" => EVIDENCE_PLATES,
            "diary-dateline" => DIARY_DATELINE,
            "casebrief" => CASE_BRIEF,
            "article-abstract" => ARTICLE_ABSTRACT,
            "manuscript-frame" => MANUSCRIPT_FRAME,
            "specimen-catalog" => SPECIMEN_CATALOG,
            "notebook-fragments" => NOTEBOOK_FRAGMENTS,
            "clue-dossier" => CLUE_DOSSIER,
            "monograph-handbook" => MONOGRAPH_HANDBOOK,
            "alternating-plate" => ALTERNATING_PLATES,
            "still-between" => SCENE_STILLS,
            "portrait-essay" => PORTRAIT_ESSAY,
            "inline-story" => INLINE_STORY,
            "crest-saga" => CREST_SAGA,
            "fullbleed-proof" => WIDE_PICTURE_PAGE,
            "double-caption" => CAPTION_COMPANION,
            "margin-annotation" => MARGIN_READER,
            "travel-itinerary" => TRAVEL_ITINERARY,
            "gallery-cards" => GALLERY_LEAVES,
            "photographic-essay" => PHOTOGRAPHIC_ESSAY,
            _ => unreachable!("validated candidate"),
        }
    }
}

pub(crate) const BASE: &str = r#"
.abf-chapter.abf-candidate { color:#20282b; background:#fff; width:auto; max-width:39em; margin:0 auto 3em; padding:0 .9em 1.8em; }
.abf-candidate .abf-candidate-opener { margin:1.5em 0 1.7em; padding:1.7em 0 .9em; }
.abf-candidate .abf-candidate-opener .abf-heading, .abf-candidate .abf-candidate-title { color:#20282b; margin:0; text-indent:0; font-size:2.04em; line-height:1.18; }
.abf-candidate > .abf-paragraph { text-align:left; }
.abf-candidate .abf-editorial-figure { margin:1.55em auto; max-width:24em; }
@media print { .abf-chapter.abf-candidate, .abf-candidate .abf-candidate-opener { background:white !important; color:#181818; } }
"#;

const FOLIO: &str = r#"
.abf-chapter.abf-candidate-folio-quiet { max-width:41em; line-height:1.72; }
.abf-candidate-folio-quiet .abf-candidate-opener { max-width:28em; border-bottom:1px solid #4b5557; }
.abf-candidate-folio-quiet .abf-candidate-opener .abf-heading, .abf-candidate-folio-quiet .abf-candidate-title { font-weight:normal; text-align:left; }
.abf-candidate-folio-quiet > .abf-paragraph { text-indent:2em; }
"#;

const EPIGRAPH: &str = r#"
.abf-chapter.abf-candidate-epigraph-rail { max-width:34em; line-height:1.78; }
.abf-candidate-epigraph-rail .abf-candidate-opener { border-left:.2em solid #49575b; padding:1.6em 0 1.6em 1.2em; }
.abf-candidate-epigraph-rail > .abf-quote:first-of-type { max-width:24em; margin:.7em 0 2.35em auto; padding:0 0 0 .9em; border-left:.07em solid #68777a; text-align:left; font-style:italic; }
.abf-candidate-epigraph-rail .abf-footnotes-title { border-top:1px solid #4b5557; padding-top:.4em; }
"#;

const ILLUSTRATION: &str = r#"
.abf-chapter.abf-candidate-illustration-lead { max-width:45em; }
.abf-candidate-illustration-lead .abf-candidate-opener { text-align:center; border-bottom:1px solid #4b5557; padding:1.3em .3em .7em; }
.abf-candidate-illustration-lead .abf-editorial-figure { width:auto; margin:1.5em auto 2.1em; max-width:33em; border:1px solid #818a8c; padding:.42em; box-sizing:border-box; }
.abf-candidate-illustration-lead .abf-editorial-figure img { width:100%; height:auto; }
.abf-candidate-illustration-lead .abf-editorial-figure figcaption { padding:.35em; text-align:left; line-height:1.45; }
@media screen and (min-width:43em) {
 .abf-candidate-illustration-lead .abf-editorial-figure { display:grid; grid-template-columns:minmax(0, 3fr) minmax(0, 1fr); gap:.8em; }
 .abf-candidate-illustration-lead .abf-editorial-figure figcaption { align-self:end; border-left:1px solid #818a8c; }
}
"#;

const SCHOLARLY: &str = r#"
.abf-chapter.abf-candidate-scholarly-reader { max-width:46em; line-height:1.64; }
.abf-candidate-scholarly-reader .abf-candidate-opener { border-top:.18em double #566064; border-bottom:1px solid #566064; padding:.75em 0; }
.abf-candidate-scholarly-reader > .abf-h2 { margin:1.6em 0 .5em; border-top:1px solid #828b8d; padding-top:.45em; font-size:1.26em; }
.abf-candidate-scholarly-reader .abf-footnote { border-top:1px solid #828b8d; border-left:none; padding:.4em .4em .4em 1.8em; margin:.3em 0; text-indent:-1.2em; font-size:.88em; }
.abf-candidate-scholarly-reader .abf-footnotes-title { margin-top:2em; }
"#;

const ROMANCE: &str = r#"
.abf-chapter.abf-candidate-ribbon-romance { max-width:34.5em; line-height:1.7; }
.abf-candidate-ribbon-romance .abf-candidate-opener { margin:1.2em auto 2em; width:86%; padding:1.1em .3em; border-top:1px solid #52606a; border-bottom:1px solid #52606a; text-align:center; }
.abf-candidate-ribbon-romance .abf-dialogue { box-sizing:border-box; display:table; max-width:88%; margin:.45em 0 .45em .9em; padding:.22em .62em; border:1px solid #607279; border-radius:.55em; text-align:left; }
@media screen and (max-width:26em) {
  .abf-candidate-ribbon-romance .abf-dialogue { display:block; max-width:100%; margin:.32em 0; padding:.18em .48em; line-height:1.52; }
}
"#;

const LEARNING: &str = r#"
.abf-chapter.abf-candidate-learning-objectives { max-width:42em; line-height:1.56; }
.abf-candidate-learning-objectives .abf-candidate-opener { padding:.75em .85em; border-left:.55em solid #657171; border-bottom:1px solid #657171; }
.abf-candidate-learning-objectives .abf-knowledge { border:1px solid #687879; padding:.7em .85em; margin:1.2em 0; line-height:1.55; }
.abf-candidate-learning-objectives .abf-exercise { border:1px dashed #687879; padding:.7em .85em; margin:1.3em 0; line-height:1.55; }
.abf-candidate-learning-objectives .abf-knowledge, .abf-candidate-learning-objectives .abf-exercise { word-wrap:break-word; overflow-wrap:anywhere; }
.abf-candidate-learning-objectives > .abf-h2 { margin:1.5em 0 .5em; padding-left:.45em; border-left:.12em solid #657171; }
"#;

// Both variants keep the authored chapter tree and provide reflowable fallback.
const CENTERED_GATE: &str = r#"
.abf-chapter.abf-candidate-centered-gate { max-width:30em; line-height:1.92; }
.abf-candidate-centered-gate .abf-candidate-opener { max-width:21em; margin:2.4em auto 2.1em; padding:1.8em .4em .9em; border-bottom:1px solid #4b5557; }
.abf-candidate-centered-gate .abf-candidate-opener .abf-heading,
.abf-candidate-centered-gate .abf-candidate-title { font-size:1.9em; text-align:center; font-weight:normal; letter-spacing:.03em; }
.abf-candidate-centered-gate > .abf-paragraph { margin:.65em 0 1em; text-indent:1.75em; }
.abf-candidate-centered-gate > .abf-verse { box-sizing:border-box; max-width:16em; margin:1.55em auto; margin-inline:auto; padding:.48em .5em .6em; border-top:1px solid #697175; border-bottom:1px solid #697175; text-align:center; text-indent:0; line-height:2.08; overflow-wrap:anywhere; }
.abf-candidate-centered-gate > .abf-h2 { margin:1.8em auto .45em; font-size:1.14em; text-align:center; }
@media screen and (max-width:23em) {
  .abf-candidate-centered-gate .abf-candidate-opener { margin-top:1.1em; padding-top:1em; }
  .abf-candidate-centered-gate > .abf-verse { max-width:92%; }
}
"#;

const EXERCISE_WORKBOOK: &str = r#"
.abf-chapter.abf-candidate-exercise-workbook { max-width:44em; line-height:1.57; }
.abf-candidate-exercise-workbook .abf-candidate-opener { margin:.75em 0 1.05em; padding:.65em 0 .5em; border-top:.18em solid #4b5557; border-bottom:1px solid #4b5557; }
.abf-candidate-exercise-workbook .abf-candidate-opener .abf-heading,
.abf-candidate-exercise-workbook .abf-candidate-title { font-size:1.82em; text-align:left; }
.abf-candidate-exercise-workbook > .abf-paragraph { max-width:34em; margin:.5em 0 .75em; text-indent:0; }
.abf-candidate-exercise-workbook > .abf-h2 { width:auto; margin:1.15em 0 .55em; padding:0 0 .32em; border-bottom:1px solid #687175; font-size:1.21em; }
.abf-candidate-exercise-workbook > .abf-knowledge,
.abf-candidate-exercise-workbook > .abf-exercise { box-sizing:border-box; display:block; width:auto; max-width:100%; overflow-wrap:anywhere; text-indent:0; }
.abf-candidate-exercise-workbook > .abf-knowledge { margin:.85em 0; padding:.36em .6em; border-block-start:1px solid #657075; border-block-end:1px solid #657075; }
.abf-candidate-exercise-workbook > .abf-exercise { margin:.7em 0 1.35em; padding:.65em .7em .75em; border:1px solid #657075; border-inline-start:.35em solid #4b5557; }
.abf-candidate-exercise-workbook > .abf-dialogue { margin:.3em 0 .45em; padding-inline-start:.55em; border-inline-start:1px solid #697175; text-indent:0; }
.abf-candidate-exercise-workbook .abf-footnote { margin:.5em 0; padding:.35em .5em; border-block-start:1px solid #697175; font-size:.9em; }
"#;

const LAYERED_OUTLINE: &str = r#"
.abf-chapter.abf-candidate-layered-outline { max-width:46em; line-height:1.65; }
.abf-candidate-layered-outline .abf-candidate-opener { box-sizing:border-box; width:auto; max-width:38em; margin:1.05em 0 1.6em; padding:.85em .9em; border:1px solid #667174; border-inline-start:.25em solid #465358; }
.abf-candidate-layered-outline .abf-candidate-opener .abf-heading,
.abf-candidate-layered-outline .abf-candidate-title { font-size:1.85em; text-align:left; }
.abf-candidate-layered-outline > .abf-paragraph { max-width:37em; margin:.6em 0 .82em; text-indent:0; }
.abf-candidate-layered-outline > .abf-h2 { margin:1.45em 0 .55em; padding:.37em .48em; border-block-end:1px solid #647074; border-inline-start:.15em solid #465358; font-size:1.26em; }
.abf-candidate-layered-outline > .abf-h3 { margin:1.1em .8em .48em; padding-inline-start:.57em; border-inline-start:1px solid #657075; font-size:1.03em; }
.abf-candidate-layered-outline .abf-footnotes-title { margin-top:1.75em; border-block-end:1px solid #657075; }
.abf-candidate-layered-outline .abf-footnote { box-sizing:border-box; margin:.32em 0; padding:.35em .55em; max-width:43em; border:1px solid #687175; font-size:.9em; overflow-wrap:anywhere; }
.abf-candidate-layered-outline .abf-footnote .abf-noteref,
.abf-candidate-layered-outline .abf-noteref { display:inline-block; min-width:1em; text-align:center; }
"#;

const LEDGER_LETTERS: &str = r#"
.abf-chapter.abf-candidate-ledger-letters { max-width:32em; line-height:1.86; }
.abf-candidate-ledger-letters .abf-candidate-opener { box-sizing:border-box; width:82%; max-width:26em; margin:2.6em 0 1.9em auto; padding:1.12em .2em .58em; border-block-end:3px double #4b5557; }
.abf-candidate-ledger-letters .abf-candidate-opener .abf-heading,
.abf-candidate-ledger-letters .abf-candidate-title { font-size:1.74em; text-align:right; font-weight:normal; }
.abf-candidate-ledger-letters > .abf-paragraph { margin:.75em 0 1.25em; text-indent:0; }
.abf-candidate-ledger-letters > .abf-dialogue { margin:.35em 0 .35em 1.35em; padding-inline-start:1.4em; text-indent:-1.4em; overflow-wrap:anywhere; }
.abf-candidate-ledger-letters > .abf-quote { margin:1em 0 1.35em 1.3em; padding:0 .4em 0 .7em; border-inline-start:1px solid #677175; }
.abf-candidate-ledger-letters .abf-footnote { margin:.55em 0 .55em 1.35em; padding:0; border:0; font-size:.92em; }
@media screen and (max-width:23em) {
 .abf-candidate-ledger-letters .abf-candidate-opener { margin-top:1.2em; }
 .abf-candidate-ledger-letters > .abf-dialogue { margin-inline-start:.38em; }
}
"#;

const PROCEDURE_CARD: &str = r#"
.abf-chapter.abf-candidate-procedure-card { max-width:43em; line-height:1.53; }
.abf-candidate-procedure-card .abf-candidate-opener { box-sizing:border-box; max-width:36em; margin:.65em auto 1.45em; padding:.65em .55em; border-block:1px solid #4b5557; }
.abf-candidate-procedure-card .abf-candidate-opener .abf-heading,
.abf-candidate-procedure-card .abf-candidate-title { font-size:1.68em; text-align:center; }
.abf-candidate-procedure-card > .abf-paragraph { margin:.48em 0 .74em; max-width:35em; text-indent:0; }
.abf-candidate-procedure-card > .abf-h2 { margin:1.25em 0 .45em; padding:.22em .48em; border-inline-start:.24em solid #4b5557; font-size:1.23em; }
.abf-candidate-procedure-card > .abf-knowledge,
.abf-candidate-procedure-card > .abf-exercise,
.abf-candidate-procedure-card > .abf-sidebar { box-sizing:border-box; max-width:28em; padding:.56em .68em; margin:.82em 0; border:1px solid #657075; overflow-wrap:anywhere; text-indent:0; }
.abf-candidate-procedure-card > .abf-sidebar { margin-inline-start:auto; border-inline-start:.22em solid #4b5557; }
@media screen and (max-width:27em) {
 .abf-candidate-procedure-card > .abf-knowledge,
 .abf-candidate-procedure-card > .abf-exercise,
 .abf-candidate-procedure-card > .abf-sidebar { width:100%; }
}
"#;

const SUSPENSE_SILENCE: &str = r#"
.abf-chapter.abf-candidate-suspense-silence { max-width:29em; line-height:1.89; }
.abf-candidate-suspense-silence .abf-candidate-opener { margin:2.35em 0 2.3em; padding:.95em 0 0; border-top:1px solid #4b5557; }
.abf-candidate-suspense-silence .abf-candidate-opener .abf-heading,
.abf-candidate-suspense-silence .abf-candidate-title { font-size:1.8em; text-align:left; font-weight:normal; }
.abf-candidate-suspense-silence > .abf-paragraph { margin:.45em 0 1.15em; text-indent:1.5em; }
.abf-candidate-suspense-silence > .abf-separator { margin:2.95em auto; padding:0; text-align:center; text-indent:0; break-after:avoid; }
.abf-candidate-suspense-silence > .abf-stage-direction { margin:1.4em auto; padding:0 .36em; max-width:21em; line-height:1.62; font-size:.94em; text-align:center; }
.abf-candidate-suspense-silence > .abf-h2 { margin:1.75em 0 .7em; padding:0; }
@media screen and (max-width:23em) {
 .abf-candidate-suspense-silence > .abf-separator { margin-block:2.3em; }
 .abf-candidate-suspense-silence .abf-candidate-opener { margin-top:1.4em; }
}
"#;

const ANTHOLOGY_DIVIDER: &str = r#"
.abf-chapter.abf-candidate-anthology-divider { max-width:41em; line-height:1.78; }
.abf-candidate-anthology-divider .abf-candidate-opener { box-sizing:border-box; width:67%; margin:1.75em auto 2.7em 0; padding:1.9em .6em .85em 0; border-bottom:2px solid #4b5557; }
.abf-candidate-anthology-divider .abf-candidate-opener .abf-heading,
.abf-candidate-anthology-divider .abf-candidate-title { font-size:2.15em; font-weight:normal; text-align:left; }
.abf-candidate-anthology-divider > .abf-paragraph { max-width:36em; margin:.7em 0 1.1em; text-indent:1.4em; }
.abf-candidate-anthology-divider > .abf-h2 { margin:1.9em 0 .48em; font-weight:normal; font-size:1.28em; }
.abf-candidate-anthology-divider > .abf-verse,
.abf-candidate-anthology-divider > .abf-quote { box-sizing:border-box; max-width:23em; margin:1.45em 0 1.7em auto; margin-inline-start:auto; text-align:left; padding:.25em .58em; border-inline-start:1px solid #697175; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-anthology-divider > .abf-verse { line-height:1.97; }
@media screen and (max-width:24em) {
 .abf-candidate-anthology-divider .abf-candidate-opener { width:88%; margin-top:1em; padding-top:1.05em; }
 .abf-candidate-anthology-divider > .abf-quote,
 .abf-candidate-anthology-divider > .abf-verse { max-width:83%; }
}
"#;

const COMPACT_REFERENCE: &str = r#"
.abf-chapter.abf-candidate-compact-reference { max-width:36em; line-height:1.4; }
.abf-candidate-compact-reference .abf-candidate-opener { box-sizing:border-box; margin:.6em 0 .82em; padding:.4em .48em; border:1px solid #647075; }
.abf-candidate-compact-reference .abf-candidate-opener .abf-heading,
.abf-candidate-compact-reference .abf-candidate-title { font-size:1.48em; text-align:left; }
.abf-candidate-compact-reference > .abf-paragraph { margin:.27em 0 .55em; text-indent:0; }
.abf-candidate-compact-reference > .abf-h2 { margin:.9em 0 .42em; padding:.23em 0; border-block-end:1px solid #647075; font-size:1.16em; }
.abf-candidate-compact-reference > .abf-h3 { margin:.55em 0 .36em; font-size:1.03em; }
.abf-candidate-compact-reference > .abf-sidebar { margin:.55em 0; padding:.38em .48em; border-block:1px solid #647075; overflow-wrap:anywhere; }
.abf-candidate-compact-reference .abf-footnotes-title { margin-top:1em; margin-bottom:.35em; }
.abf-candidate-compact-reference .abf-footnote { margin:.18em 0; padding:.21em 0 .29em; border:0; border-block-end:1px solid #899291; font-size:.92em; line-height:1.44; }
.abf-candidate-compact-reference .abf-footnote-num { display:inline-block; min-width:2.1em; font-weight:bold; }
"#;

// Dates and chronology remain exactly the supplied H2/H3 text and document order.
const BIOGRAPHY_TIMELINE: &str = r#"
.abf-chapter.abf-candidate-biography-timeline { max-width:35em; line-height:1.73; }
.abf-candidate-biography-timeline .abf-candidate-opener { box-sizing:border-box; margin:1.45em 0 1.75em; padding:1.05em .7em; border:0; border-inline-start:.2em solid #4b5557; }
.abf-candidate-biography-timeline .abf-candidate-opener .abf-heading,
.abf-candidate-biography-timeline .abf-candidate-title { font-size:2em; text-align:left; font-weight:normal; }
.abf-candidate-biography-timeline > .abf-h2 { clear:both; margin:1.6em 0 .55em; padding:.2em .62em .35em; border-inline-start:.2em solid #4b5557; border-block-end:1px solid #667174; font-size:1.21em; }
.abf-candidate-biography-timeline > .abf-h3 { margin:1em 0 .45em .92em; padding-inline-start:.46em; border-inline-start:1px solid #697175; font-size:1.05em; }
.abf-candidate-biography-timeline > .abf-paragraph { margin:.65em 0 .92em .92em; text-indent:0; }
.abf-candidate-biography-timeline > .abf-dialogue { margin:.55em 0 .4em 1.22em; padding-inline-start:.6em; border-inline-start:1px solid #697175; text-indent:0; }
.abf-candidate-biography-timeline .abf-footnote { margin:.25em 0 .4em .92em; padding:.1em .25em; border:0; font-size:.92em; }
"#;

// Body readings and the authored aside stay in source order. On smaller
// viewports, CSS-off, and print, the aside remains a full in-flow passage.
const LESSON_SIDEBAR: &str = r#"
.abf-chapter.abf-candidate-lesson-sidebar { max-width:47em; line-height:1.59; }
.abf-candidate-lesson-sidebar .abf-candidate-opener { box-sizing:border-box; max-width:40em; margin:.95em 0 1.25em; padding:.55em .26em .78em; border-bottom:1px solid #4b5557; }
.abf-candidate-lesson-sidebar .abf-candidate-opener .abf-heading,
.abf-candidate-lesson-sidebar .abf-candidate-title { font-size:1.7em; text-align:left; }
.abf-candidate-lesson-sidebar > .abf-paragraph { max-width:40em; margin:.5em 0 .78em; text-indent:0; }
.abf-candidate-lesson-sidebar > .abf-h2,
.abf-candidate-lesson-sidebar > .abf-h3,
.abf-candidate-lesson-sidebar .abf-footnotes-title { clear:both; }
.abf-candidate-lesson-sidebar > .abf-sidebar { box-sizing:border-box; max-width:100%; margin:.85em 0; padding:.55em .6em; border:1px solid #697175; text-indent:0; overflow-wrap:anywhere; }
@media screen and (min-width:42em) {
 .abf-candidate-lesson-sidebar > .abf-sidebar { clear:right; float:right; width:29%; max-width:16em; margin:.35em 0 .75em .82em; }
}
"#;

// The notice class is supplied only by the separate, explicit narrative system
// message option; this profile does not recognize or rewrite text on its own.
const INTERFACE_RAIL: &str = r#"
.abf-chapter.abf-candidate-interface-rail { max-width:38em; line-height:1.64; }
.abf-candidate-interface-rail .abf-candidate-opener { box-sizing:border-box; margin:1em 0 1.38em; padding:.75em .62em .68em; border:1px solid #536267; border-block-end:.23em solid #536267; }
.abf-candidate-interface-rail .abf-candidate-opener .abf-heading,
.abf-candidate-interface-rail .abf-candidate-title { font-size:1.72em; text-align:left; }
.abf-candidate-interface-rail > .abf-paragraph { max-width:32em; margin:.58em 0 .86em; text-indent:0; }
.abf-candidate-interface-rail > .abf-h2 { margin:1.2em 0 .52em; padding:.25em 0; border-block-end:1px solid #687579; font-size:1.19em; }
.abf-chapter.abf-candidate-interface-rail > .abf-narrative-system { inline-size:72%; max-width:27em; margin:1.25em 0 1.31em auto; margin-inline-start:auto; padding:.61em .76em; border:1px solid #687579; border-inline-start:.25em solid #536267; }
.abf-candidate-interface-rail .abf-footnote { margin:.42em 0; padding:.28em .35em; border-inline-start:1px solid #687579; font-size:.92em; }
@media screen and (max-width:25em) {
  .abf-chapter.abf-candidate-interface-rail > .abf-narrative-system { inline-size:100%; }
}
"#;

// Guard only the two wide illustrated reading styles. A shorter screen gives
// art a height budget while retaining intrinsic aspect ratio and allowing long
// captions to continue normally; no content is clipped and tall screens keep
// their full illustration measure.
macro_rules! with_bounded_wide_figure {
    ($rules:literal) => {
        concat!($rules, r#"
@media screen and (max-height:900px) {
  .abf-chapter.abf-candidate-illustrated-serial > .abf-editorial-figure img,
  .abf-chapter.abf-candidate-editorial-spread > .abf-editorial-figure img {
    display:block; width:auto; max-width:100%; height:auto; max-height:56vh;
    margin:0 auto; break-after:avoid;
  }
  .abf-chapter.abf-candidate-illustrated-serial > .abf-editorial-figure figcaption,
  .abf-chapter.abf-candidate-editorial-spread > .abf-editorial-figure figcaption { break-before:avoid; }
}
"#)
    };
}

// A plate has a wider measure than the prose, but the exact author
// anchor, source order, figure bytes, caption and credits are kept.
const ILLUSTRATED_SERIAL: &str = with_bounded_wide_figure!(r#"
.abf-chapter.abf-candidate-illustrated-serial { max-width:46em; line-height:1.58; }
.abf-candidate-illustrated-serial .abf-candidate-opener { box-sizing:border-box; max-width:28em; margin:.85em 0 1.15em; padding:.46em 0 .6em; border-block-end:1px solid #536267; }
.abf-candidate-illustrated-serial .abf-candidate-opener .abf-heading,
.abf-candidate-illustrated-serial .abf-candidate-title { font-size:1.68em; text-align:left; }
.abf-candidate-illustrated-serial > .abf-paragraph { max-width:27em; margin:.52em 0 .78em; text-indent:0; }
.abf-candidate-illustrated-serial > .abf-h2 { margin:1.3em 0 .46em; max-width:27em; padding:.18em 0; border-block-end:1px solid #687579; font-size:1.2em; }
.abf-candidate-illustrated-serial > .abf-dialogue { margin:.31em 0 .43em; max-width:25em; padding-inline-start:.53em; text-indent:0; border-inline-start:1px solid #687579; }
.abf-chapter.abf-candidate-illustrated-serial > .abf-editorial-figure { display:block; box-sizing:border-box; width:100%; max-width:42em; margin:1.35em auto 1.66em; padding:0; border:0; }
.abf-chapter.abf-candidate-illustrated-serial .abf-editorial-figure img { display:block; width:100%; max-width:100%; height:auto; margin:0 auto; }
.abf-chapter.abf-candidate-illustrated-serial .abf-editorial-figure figcaption { max-width:25em; margin:.45em auto .25em 0; padding:.32em 0; border-block-end:1px solid #687579; text-align:left; line-height:1.42; overflow-wrap:anywhere; }
.abf-candidate-illustrated-serial .abf-footnote { margin:.33em 0; padding:.25em .46em; max-width:27em; font-size:.91em; }
"#);

// Two reading columns are progressive EPUB presentation, never a paginated
// or fixed-layout spread. Keep the semantic source sequence without a grid or
// generated elements. Unsupported readers retain the complete linear flow.
const EDITORIAL_COLUMNS: &str = with_bounded_wide_figure!(r#"
.abf-chapter.abf-candidate-editorial-spread { box-sizing:border-box; max-width:49em; line-height:1.62; width:auto; }
.abf-candidate-editorial-spread .abf-candidate-opener { margin:1.1em 0 1.38em; padding:.65em 0 .56em; border-block:1px solid #687376; }
.abf-candidate-editorial-spread .abf-candidate-opener .abf-heading,
.abf-candidate-editorial-spread .abf-candidate-title { font-size:1.83em; text-align:left; }
.abf-candidate-editorial-spread > .abf-paragraph { margin:.55em 0 .88em; text-indent:0; }
.abf-candidate-editorial-spread > .abf-h2 { margin:1.25em 0 .55em; padding:.28em 0 0; border-block-start:1px solid #687376; font-size:1.19em; }
.abf-candidate-editorial-spread > .abf-editorial-figure { box-sizing:border-box; max-width:35em; padding:0; margin:1.3em auto 1.7em; }
.abf-candidate-editorial-spread .abf-editorial-figure figcaption { margin:.42em 0 0; padding:0 .12em; text-align:left; overflow-wrap:anywhere; }
.abf-candidate-editorial-spread > .abf-dialogue { margin:.4em 0; text-indent:0; }
.abf-candidate-editorial-spread .abf-footnote { margin:.35em 0; font-size:.92em; }
@supports (column-span:all) {
 @media screen and (min-width:46em) {
  .abf-chapter.abf-candidate-editorial-spread { column-count:2; column-gap:2.3em; column-rule:1px solid #687376; }
  .abf-candidate-editorial-spread > .abf-chapter-opener-art,
  .abf-candidate-editorial-spread > .abf-candidate-opener,
  .abf-candidate-editorial-spread > .abf-editorial-figure,
  .abf-candidate-editorial-spread > .abf-h2,
  .abf-candidate-editorial-spread > .abf-footnotes-title,
  .abf-candidate-editorial-spread > .abf-footnote { column-span:all; }
  .abf-candidate-editorial-spread > .abf-dialogue,
  .abf-candidate-editorial-spread > .abf-narrative-system { break-inside:avoid; }
 }
}

/* Avoid a trailing empty fragment from chapter-end padding under short
   wide columns. The actual chapter/body/notes order and section margins stay. */
@media screen and (min-width:46em) and (max-height:900px) {
  .abf-chapter.abf-candidate-editorial-spread { padding-block-end:0; }
}
"#);

const MARGIN_INDEX: &str = r#"
.abf-chapter.abf-candidate-margin-index { box-sizing:border-box; max-width:37em; line-height:1.73; }
.abf-candidate-margin-index .abf-candidate-opener { max-width:26em; margin:1.05em auto 1.62em; padding:.65em .38em .58em; border-block-end:1px solid #596468; }
.abf-candidate-margin-index .abf-candidate-opener .abf-heading,
.abf-candidate-margin-index .abf-candidate-title { font-size:1.81em; text-align:center; font-weight:normal; }
.abf-candidate-margin-index > .abf-paragraph { max-width:32em; margin:.58em 0 .82em; text-indent:0; }
.abf-candidate-margin-index > .abf-h2 { margin:1.35em 0 .49em; font-size:1.19em; }
.abf-candidate-margin-index > .abf-footnotes-title { clear:both; margin:1.7em 0 .55em; padding:.28em 0; border-block-end:1px solid #596468; }
.abf-candidate-margin-index > .abf-footnote { box-sizing:border-box; max-width:100%; margin:.38em 0; padding:.41em .52em; border:1px solid #687579; font-size:.91em; line-height:1.52; overflow-wrap:anywhere; }
.abf-candidate-margin-index .abf-footnote-num { font-weight:bold; }
@media screen and (min-width:43em) {
 .abf-candidate-margin-index > .abf-footnote { display:inline-block; width:calc(50% - .65em); vertical-align:top; margin-inline-end:.35em; }
}
"#;

// Native dialogue and stage classes come from authored typed blocks. Preserve
// literal speaker cues and original stanza line breaks; never infer a stage cue.
const WUXIA_JOURNEY: &str = r#"
.abf-chapter.abf-candidate-wuxia-scroll { max-width:34em; line-height:1.74; }
.abf-candidate-wuxia-scroll .abf-candidate-opener { box-sizing:border-box; margin:1em 0 1.65em; padding:.76em .65em .63em; border-block:1px solid #54616a; border-inline-start:.27em solid #54616a; }
.abf-candidate-wuxia-scroll .abf-candidate-opener .abf-heading,
.abf-candidate-wuxia-scroll .abf-candidate-title { font-size:1.98em; text-align:left; }
.abf-candidate-wuxia-scroll > .abf-paragraph { margin:.61em 0 .98em; text-indent:1.2em; }
.abf-candidate-wuxia-scroll > .abf-h2 { margin:1.34em 0 .6em; padding:.25em 0 0; border-block-end:1px solid #687579; font-size:1.23em; }
.abf-candidate-wuxia-scroll > .abf-stage-direction { box-sizing:border-box; max-width:100%; margin:.9em 0 .65em; padding:.37em .58em; border-block:1px solid #687579; text-align:left; text-indent:0; font-style:normal; line-height:1.52; overflow-wrap:anywhere; }
.abf-candidate-wuxia-scroll > .abf-dialogue { box-sizing:border-box; margin:.47em 0 0 .72em; padding:.17em .6em; border-inline-start:1px solid #687579; text-align:left; text-indent:0; line-height:1.55; overflow-wrap:anywhere; }
.abf-candidate-wuxia-scroll > .abf-dialogue + .abf-dialogue { margin-block-start:0; }
.abf-candidate-wuxia-scroll > .abf-verse { box-sizing:border-box; max-width:19em; margin:1.05em 0 1.35em 1.35em; padding:.24em .62em; border-inline-start:1px solid #687579; text-indent:0; line-height:1.94; overflow-wrap:anywhere; }
@media screen and (max-width:23em) {
 .abf-candidate-wuxia-scroll > .abf-verse { margin-inline-start:.55em; padding-inline:.31em; }
 .abf-candidate-wuxia-scroll > .abf-dialogue { margin-inline-start:.26em; }
}
"#;

// The visual lead is the actual first paragraph immediately after an H2.
// No text is moved, copied, or promoted in the EPUB heading structure.
const VIGNETTE_SECTIONS: &str = r#"
.abf-chapter.abf-candidate-vignette-sections { box-sizing:border-box; max-width:39em; line-height:1.76; }
.abf-candidate-vignette-sections .abf-candidate-opener { margin:.92em 0 1.54em; padding:.62em 0 .56em; max-width:23em; border-block-end:1px solid #657075; }
.abf-candidate-vignette-sections .abf-candidate-opener .abf-heading,
.abf-candidate-vignette-sections .abf-candidate-title { font-size:1.94em; text-align:left; font-weight:normal; }
.abf-candidate-vignette-sections > .abf-h2 { max-width:31em; margin:1.95em 0 .38em; padding:.26em .42em .22em; border-block-start:1px solid #657075; border-inline-start:.18em solid #657075; font-size:1.25em; break-after:avoid; }
.abf-candidate-vignette-sections > .abf-h3 { margin:1.1em 0 .41em 2.2em; font-size:1.06em; }
.abf-candidate-vignette-sections > .abf-paragraph { max-width:26em; margin:.49em 0 1em 2.2em; text-indent:0; }
.abf-candidate-vignette-sections > .abf-h2 + .abf-paragraph { max-width:34em; margin:.12em 0 .86em; font-size:1.1em; line-height:1.62; }
.abf-candidate-vignette-sections > .abf-sidebar { box-sizing:border-box; max-width:27em; margin:.65em 0 1.1em 2.2em; padding:.34em .52em; border-inline-start:1px solid #657075; overflow-wrap:anywhere; }
.abf-candidate-vignette-sections .abf-footnote { margin:.4em 0; max-width:32em; padding:.26em .35em; font-size:.93em; }
@media screen and (max-width:24em) {
 .abf-candidate-vignette-sections > .abf-paragraph,
 .abf-candidate-vignette-sections > .abf-h3,
 .abf-candidate-vignette-sections > .abf-sidebar { margin-inline-start:.65em; }
 .abf-candidate-vignette-sections > .abf-h2 + .abf-paragraph { margin-inline-start:0; }
}
"#;

// Evidence keeps its exact location and authored caption. Wide screen uses
// a readable caption rail; below that or without grid support, it stays linear.
const EVIDENCE_PLATES: &str = r#"
.abf-chapter.abf-candidate-evidence-plates { box-sizing:border-box; max-width:46em; line-height:1.65; }
.abf-candidate-evidence-plates .abf-candidate-opener { max-width:32em; margin:.7em 0 1.1em; padding:.58em 0 .6em; border-block-end:1px solid #59676b; }
.abf-candidate-evidence-plates .abf-candidate-opener .abf-heading,
.abf-candidate-evidence-plates .abf-candidate-title { font-size:1.82em; text-align:left; font-weight:normal; }
.abf-candidate-evidence-plates > .abf-paragraph { max-width:30em; margin:.52em 0 .81em; text-indent:0; }
.abf-candidate-evidence-plates > .abf-h2 { max-width:35em; margin:1.35em 0 .6em; border-block-end:1px solid #697478; font-size:1.2em; }
.abf-chapter.abf-candidate-evidence-plates > .abf-editorial-figure { box-sizing:border-box; width:100%; max-width:40em; margin:1.32em auto 1.6em; padding:.42em 0; border-block:1px solid #59676b; }
.abf-chapter.abf-candidate-evidence-plates .abf-editorial-figure img { display:block; width:auto; max-width:100%; height:auto; max-height:56vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-evidence-plates .abf-editorial-figure figcaption { min-width:0; margin:.42em 0 0; padding:.35em .45em; text-align:left; line-height:1.48; overflow-wrap:anywhere; break-before:avoid; }
.abf-candidate-evidence-plates .abf-footnote { max-width:34em; margin:.38em 0; padding:.25em .43em; border-inline-start:1px solid #697478; font-size:.91em; }
@supports (display:grid) {
 @media screen and (min-width:46em) and (min-height:741px) {
  .abf-chapter.abf-candidate-evidence-plates > .abf-editorial-figure { display:grid; grid-template-columns:minmax(0, 3fr) minmax(0, 2fr); gap:.85em; align-items:center; }
  .abf-chapter.abf-candidate-evidence-plates .abf-editorial-figure figcaption { margin:0; padding:.25em .5em .25em .75em; border-inline-start:1px solid #697478; }
 }
}
/* A short wide viewport lacks room to keep the entire art-and-caption group
   monolithic. Preserve the individual image/caption adjacency preference. */
@media screen and (min-width:46em) and (max-height:740px) {
 .abf-chapter.abf-candidate-evidence-plates > .abf-editorial-figure { page-break-inside:auto; break-inside:auto; }
}
"#;

// A dateline is an authored H2 styled as a compact reading pause. No date
// extraction, numbering, stamp, ordering, or metadata is inferred.
const DIARY_DATELINE: &str = r#"
.abf-chapter.abf-candidate-diary-dateline { box-sizing:border-box; max-width:33em; line-height:1.61; }
.abf-candidate-diary-dateline .abf-candidate-opener { max-width:26em; margin:.82em 0 1.2em; padding:.65em 0 .58em; border-block-end:1px solid #59676b; }
.abf-candidate-diary-dateline .abf-candidate-opener .abf-heading,
.abf-candidate-diary-dateline .abf-candidate-title { font-size:1.78em; text-align:left; font-weight:normal; }
.abf-candidate-diary-dateline > .abf-h2 { box-sizing:border-box; width:fit-content; max-width:100%; margin:1.24em 0 .45em auto; margin-inline-start:auto; padding:.17em .52em; border-block:1px solid #677477; font-size:1.11em; text-align:right; overflow-wrap:anywhere; break-after:avoid; }
.abf-candidate-diary-dateline > .abf-h2 + .abf-paragraph { margin-block-start:.12em; }
.abf-candidate-diary-dateline > .abf-paragraph { margin:.42em 0 .70em; text-indent:0; }
.abf-candidate-diary-dateline > .abf-h3 { margin:.92em 0 .47em; font-size:1.01em; }
.abf-candidate-diary-dateline > .abf-sidebar { box-sizing:border-box; max-width:27em; margin:.68em 0 .9em; padding:.35em .56em; border-inline-start:1px solid #677477; overflow-wrap:anywhere; }
.abf-candidate-diary-dateline .abf-footnote { max-width:29em; margin:.4em 0; font-size:.93em; }
"#;

// These are visual pairs of two independently authored public blocks.
// Answers are never labeled as prompts. This stylesheet does not filter,
// expose, move, or infer any text or override textbook audience rules.
const CASE_BRIEF: &str = r#"
.abf-chapter.abf-candidate-casebrief { box-sizing:border-box; max-width:44em; line-height:1.63; }
.abf-candidate-casebrief .abf-candidate-opener { max-width:32em; margin:.82em 0 1.24em; padding:.71em 0 .52em; border-block-end:1px solid #59676b; }
.abf-candidate-casebrief .abf-candidate-opener .abf-heading { font-size:1.85em; }
.abf-candidate-casebrief > .abf-paragraph { margin:.53em 0 .8em; text-indent:0; }
.abf-candidate-casebrief > .abf-case-prompt,.abf-candidate-casebrief > .abf-case-critique { box-sizing:border-box; width:100%; margin:.58em 0 .76em; padding:.46em .57em; border-block:1px solid #687579; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-casebrief > .abf-case-critique { border-inline-start:.16em solid #687579; }
@supports selector(:has(+ .abf-case-critique)) {
 @media screen and (min-width:44em) {
  .abf-candidate-casebrief > .abf-case-prompt:has(+ .abf-case-critique),
  .abf-candidate-casebrief > .abf-case-prompt + .abf-case-critique { display:inline-block; width:calc(50% - .6em); vertical-align:top; }
  .abf-candidate-casebrief > .abf-case-prompt:has(+ .abf-case-critique) { margin-inline-end:.52em; }
 }
}
"#;

// Illustrate only the author's explicit standalone opening abstract. The
// original role, wording and sequence remain available with CSS disabled.
const ARTICLE_ABSTRACT: &str = r#"
.abf-chapter.abf-candidate-article-abstract { box-sizing:border-box; max-width:43em; line-height:1.67; }
.abf-candidate-article-abstract .abf-candidate-opener { max-width:36em; margin:.82em 0 1.2em; padding:.59em 0 .6em; border-block-end:2px solid #596769; }
.abf-candidate-article-abstract .abf-candidate-opener .abf-heading { font-size:1.88em; font-weight:normal; }
.abf-candidate-article-abstract > .abf-authored-abstract { box-sizing:border-box; max-width:100%; margin:.65em 0 1.6em; padding:.65em .82em; border-block:1px solid #697478; font-size:1.05em; line-height:1.62; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-article-abstract > .abf-paragraph { max-width:29em; margin:.5em 0 .84em; text-indent:0; }
.abf-candidate-article-abstract > .abf-h2 { max-width:29em; margin:1.45em 0 .54em; padding:.29em 0; border-block-end:1px solid #697478; font-size:1.19em; break-after:avoid; }
.abf-candidate-article-abstract > .abf-h3 { margin:.95em 0 .46em; font-size:1.05em; }
.abf-candidate-article-abstract .abf-footnote { max-width:36em; margin:.45em 0; font-size:.92em; }
"#;

// A cue rail is display only: CSS-off sees the same literal prefix+speech
// sequence, and without a validated typed cue the paragraph is unchanged.
const MANUSCRIPT_FRAME: &str = r#"
.abf-chapter.abf-candidate-manuscript-frame { box-sizing:border-box; max-width:38em; line-height:1.62; }
.abf-candidate-manuscript-frame .abf-candidate-opener { margin:1em 0 1.36em; padding:.59em .62em .6em; border:1px solid #607074; }
.abf-candidate-manuscript-frame .abf-candidate-opener .abf-heading { font-size:1.79em; font-weight:normal; }
.abf-candidate-manuscript-frame > .abf-paragraph { max-width:35em; margin:.48em 0 .81em; text-indent:0; }
.abf-candidate-manuscript-frame > .abf-stage-direction { box-sizing:border-box; max-width:24em; margin:.8em auto .9em; padding:.34em .48em; border:1px solid #667276; text-indent:0; line-height:1.48; overflow-wrap:anywhere; }
.abf-candidate-manuscript-frame > .abf-manuscript-dialogue { margin:.37em 0; padding:0 0 .31em; border-block-end:1px solid #899291; text-indent:0; }
.abf-candidate-manuscript-frame .abf-manuscript-cue { font-weight:bold; overflow-wrap:anywhere; }
.abf-candidate-manuscript-frame .abf-manuscript-speech { min-width:0; overflow-wrap:anywhere; }
@supports (display:grid) {
 @media screen and (min-width:34em) {
  .abf-candidate-manuscript-frame > .abf-manuscript-dialogue { display:grid; grid-template-columns:7em minmax(0,1fr); column-gap:.62em; align-items:start; }
 }
}
"#;

// The caption remains inside and below the photograph. A separate source
// sidebar (if adjacent) may sit alongside it on taller, wider viewports.
const SPECIMEN_CATALOG: &str = r#"
.abf-chapter.abf-candidate-specimen-catalog { box-sizing:border-box; max-width:45em; line-height:1.62; }
.abf-candidate-specimen-catalog .abf-candidate-opener { max-width:31em; margin:.75em 0 1.14em; padding:.52em .55em; border:1px solid #697478; }
.abf-candidate-specimen-catalog .abf-candidate-opener .abf-heading { font-size:1.76em; }
.abf-candidate-specimen-catalog > .abf-paragraph { max-width:31em; margin:.52em 0 .81em; text-indent:0; }
.abf-candidate-specimen-catalog > .abf-h2 { max-width:31em; border-block-end:1px solid #697478; margin:1.32em 0 .58em; font-size:1.21em; }
.abf-chapter.abf-candidate-specimen-catalog > .abf-editorial-figure { box-sizing:border-box; display:block; width:100%; max-width:35em; margin:1.1em auto .88em; padding:.46em; border:1px solid #697478; page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-specimen-catalog .abf-editorial-figure img { display:block; width:auto; height:auto; max-width:100%; max-height:55vh; margin:0 auto; break-after:avoid; }
.abf-candidate-specimen-catalog .abf-editorial-figure figcaption { padding:.33em .28em; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
.abf-candidate-specimen-catalog > .abf-specimen-label { box-sizing:border-box; width:100%; max-width:32em; margin:.52em 0 1.02em; padding:.46em .6em; border-inline-start:.2em solid #697478; text-indent:0; overflow-wrap:anywhere; }
@supports selector(:has(+ .abf-specimen-label)) {
 @media screen and (min-width:46em) and (min-height:901px) {
  .abf-chapter.abf-candidate-specimen-catalog > .abf-editorial-figure:has(+ .abf-specimen-label) { display:inline-block; width:60%; margin:1.1em .72em 1.1em 0; vertical-align:top; }
  .abf-candidate-specimen-catalog > .abf-editorial-figure + .abf-specimen-label { display:inline-block; width:calc(40% - 1.4em); margin:1.1em 0; vertical-align:top; }
 }
}
"#;


// Authored notebook fragments: alternating typed note cards, explicit dividers,
// and restrained quote leaves. Logical margins preserve writing direction and source order.
const NOTEBOOK_FRAGMENTS: &str = r#"
.abf-chapter.abf-candidate-notebook-fragments { box-sizing:border-box; max-width:43em; line-height:1.73; }
.abf-candidate-notebook-fragments .abf-candidate-opener { max-width:19em; margin:1.5em auto 1.65em; padding:.65em .45em; border-block:1px solid #72797a; }
.abf-candidate-notebook-fragments .abf-candidate-opener .abf-heading,
.abf-candidate-notebook-fragments .abf-candidate-title { text-align:center; font-size:1.85em; font-weight:normal; }
.abf-candidate-notebook-fragments > .abf-h2 { max-width:32em; margin:1.15em auto .4em; font-size:1.2em; break-after:avoid; }
.abf-candidate-notebook-fragments > .abf-paragraph { max-width:32em; margin:.5em auto .85em; text-indent:0; }
.abf-candidate-notebook-fragments > .abf-separator { box-sizing:border-box; width:100%; max-width:32em; margin:1.32em auto 1.05em; padding:.25em .35em 0; border-block-start:1px solid #72797a; letter-spacing:normal; text-indent:0; break-after:avoid; }
.abf-candidate-notebook-fragments > .abf-quote { box-sizing:border-box; max-width:25em; margin:.78em 0 .98em; padding:.46em .68em; border-block:1px solid #72797a; font-style:normal; line-height:1.58; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-notebook-fragments > .abf-sidebar { box-sizing:border-box; max-width:21em; margin:.72em auto 1.12em; padding:.42em .56em; border:1px solid #72797a; font-size:.94em; text-indent:0; overflow-wrap:anywhere; }
@media screen and (min-width:34em) {
  .abf-candidate-notebook-fragments > aside.abf-sidebar { width:72%; margin-inline-start:0; margin-inline-end:auto; }
  .abf-candidate-notebook-fragments > aside.abf-sidebar:nth-of-type(even) { margin-inline-start:auto; margin-inline-end:0; }
}
"#;


// Only authored clue asides enter the dossier register; headings and source order stay intact.
const CLUE_DOSSIER: &str = r#"
.abf-chapter.abf-candidate-clue-dossier { box-sizing:border-box; max-width:38em; line-height:1.68; }
.abf-candidate-clue-dossier .abf-candidate-opener { margin:.9em 0 1.35em; padding:.75em .7em; border:1px solid #626c70; }
.abf-candidate-clue-dossier .abf-candidate-opener .abf-heading,
.abf-candidate-clue-dossier .abf-candidate-title { text-align:left; font-size:1.82em; font-weight:normal; }
.abf-candidate-clue-dossier > .abf-h2 { margin:1.45em 0 .5em; padding:.25em .36em; border-block-end:1px solid #626c70; font-size:1.2em; break-after:avoid; }
.abf-candidate-clue-dossier > .abf-h3:not(.abf-footnotes-title) { margin:1.15em 0 .35em; font-size:1.06em; }
.abf-candidate-clue-dossier > .abf-paragraph { max-width:32em; margin:.54em 0 .95em; text-indent:0; }
.abf-candidate-clue-dossier > .abf-dossier-clue { box-sizing:border-box; width:100%; margin:.78em 0 1.16em; padding:.58em .78em; border-block:1px solid #626c70; border-inline-start:.24em solid #626c70; line-height:1.52; font-weight:600; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-clue-dossier .abf-footnotes-title { margin:1.85em 0 .32em; padding:.35em .55em; border-block:1px solid #626c70; font-size:1em; text-indent:0; }
.abf-candidate-clue-dossier .abf-footnote { box-sizing:border-box; max-width:none; margin:0; padding:.4em .55em; border:0; border-block-end:1px solid #626c70; font-size:.92em; line-height:1.5; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-clue-dossier .abf-footnote-num { font-variant-numeric:tabular-nums; font-weight:bold; }
"#;


// Explicit reference checkpoints can share a desktop row with their preceding
// subheading. Other knowledge blocks, guides and exercises have independent flow.
const MONOGRAPH_HANDBOOK: &str = r#"
.abf-chapter.abf-candidate-monograph-handbook { box-sizing:border-box; max-width:37em; line-height:1.6; }
.abf-candidate-monograph-handbook .abf-candidate-opener { margin:.7em 0 1.35em; padding:.45em 0; border-block-end:1px solid #566468; }
.abf-candidate-monograph-handbook .abf-candidate-opener .abf-heading,
.abf-candidate-monograph-handbook .abf-candidate-title { font-size:1.72em; text-align:left; font-weight:normal; }
.abf-candidate-monograph-handbook > .abf-h2 { margin:1.42em 0 .62em; padding:.22em .52em; border-inline-start:.37em solid #566468; border-block-end:1px solid #566468; font-size:1.22em; break-after:avoid; }
.abf-candidate-monograph-handbook > .abf-h3 { margin:1em 0 .34em; font-size:1.09em; break-after:avoid; overflow-wrap:anywhere; }
.abf-candidate-monograph-handbook > .abf-paragraph { max-width:31em; margin:.48em 0 .79em; text-indent:0; }
.abf-candidate-monograph-handbook > .abf-handbook-checkpoint { box-sizing:border-box; margin:.3em 0 .94em; padding:.48em .64em; border:1px solid #566468; line-height:1.54; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-monograph-handbook > .abf-exercise { box-sizing:border-box; max-width:27em; margin:.82em 0 1.02em auto; padding:.56em .62em; border-block-start:1px dashed #566468; text-indent:0; overflow-wrap:anywhere; }
@supports selector(h3:has(+ div)) {
 @media screen and (min-width:40em) {
  .abf-candidate-monograph-handbook > .abf-h3:has(+ .abf-handbook-checkpoint) { box-sizing:border-box; display:inline-block; width:30%; margin:.75em .58em .6em 0; padding:.46em .25em; vertical-align:top; }
  .abf-candidate-monograph-handbook > .abf-h3 + .abf-handbook-checkpoint { display:inline-block; width:calc(70% - 1.05em); margin:.75em 0 .6em; vertical-align:top; }
 }
}
"#;


// Registered body figures retain their exact image/caption order. In a tall
// wide reader, two measures and opposite registers make comparison visible.
// A verified, single chapter opener offsets native figure parity; reset it without Level 4 CSS.
const ALTERNATING_PLATES: &str = r#"
.abf-chapter.abf-candidate-alternating-plate { box-sizing:border-box; max-width:45em; line-height:1.68; }
.abf-candidate-alternating-plate .abf-candidate-opener { max-width:32em; margin:.8em 0 1.2em; padding:.42em 0; border-block-end:1px solid #667276; }
.abf-candidate-alternating-plate .abf-candidate-opener .abf-heading,
.abf-candidate-alternating-plate .abf-candidate-title { font-size:1.82em; font-weight:normal; }
.abf-candidate-alternating-plate > .abf-paragraph { max-width:31em; margin:.52em 0 .88em; text-indent:0; }
.abf-chapter.abf-candidate-alternating-plate > figure.abf-editorial-figure { display:block; box-sizing:border-box; width:100%; max-width:35em; margin:1.1em auto; padding:.35em; border-block-start:1px solid #667276; page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-alternating-plate > figure.abf-editorial-figure img { display:block; width:auto; height:auto; max-width:100%; max-height:46vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-alternating-plate > figure.abf-editorial-figure figcaption { max-width:none; margin:.32em 0 0; padding:.3em .24em; border:0; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
@media screen and (min-width:46em) and (min-height:901px) {
 .abf-chapter.abf-candidate-alternating-plate > figure.abf-editorial-figure:nth-of-type(odd),
 .abf-chapter.abf-candidate-alternating-plate > figure.abf-chapter-opener-art ~ figure.abf-editorial-figure:nth-of-type(even) { width:52%; margin-inline-start:0; margin-inline-end:auto; }
 .abf-chapter.abf-candidate-alternating-plate > figure.abf-editorial-figure:nth-of-type(even),
 .abf-chapter.abf-candidate-alternating-plate > figure.abf-chapter-opener-art ~ figure.abf-editorial-figure:nth-of-type(odd) { width:72%; margin-inline-start:auto; margin-inline-end:0; }
}
"#;


// Only the approved scene-placement renderer emits abf-scene-plate.
// Illustrated boundaries receive a reading rest; normal separators are untouched.
const SCENE_STILLS: &str = r#"
.abf-chapter.abf-candidate-still-between { box-sizing:border-box; max-width:39em; line-height:1.7; }
.abf-candidate-still-between .abf-candidate-opener { max-width:32em; margin:.85em 0 1.28em; padding:.48em .56em; border-block-end:1px solid #637074; }
.abf-candidate-still-between .abf-candidate-opener .abf-heading,
.abf-candidate-still-between .abf-candidate-title { font-size:1.85em; font-weight:normal; }
.abf-chapter.abf-candidate-still-between > figure.abf-scene-plate { box-sizing:border-box; display:block; width:100%; max-width:29em; margin:.65em auto 1.35em; padding:.53em .55em; border-block:1px solid #637074; break-inside:auto; page-break-inside:auto; }
.abf-chapter.abf-candidate-still-between > figure.abf-scene-plate img { display:block; width:auto; height:auto; max-width:100%; max-height:42vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-still-between > figure.abf-scene-plate figcaption { max-width:none; margin:.45em 0 0; border:0; padding:.35em .18em .17em; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
.abf-candidate-still-between > figure.abf-scene-plate + .abf-paragraph { box-sizing:border-box; max-width:30em; margin:1.2em 0 .81em; padding-block-start:.45em; text-indent:0; }
@supports selector(p:has(+ figure)) {
 .abf-candidate-still-between > .abf-separator:has(+ figure.abf-scene-plate) { box-sizing:border-box; width:100%; max-width:29em; margin:1.35em auto .14em; letter-spacing:normal; text-align:left; text-indent:0; break-after:avoid; }
}
"#;


// Recollections stay an intact authored dialogue block, including the label
// and any inline note. Only the exact author-typed recollection receives a rail.
const PORTRAIT_ESSAY: &str = r#"
.abf-chapter.abf-candidate-portrait-essay { box-sizing:border-box; max-width:43em; line-height:1.76; }
.abf-candidate-portrait-essay .abf-candidate-opener { max-width:35em; margin:1em auto 1.3em; padding:.38em .42em .56em; border-block-end:1px solid #626e72; }
.abf-candidate-portrait-essay .abf-candidate-opener .abf-heading,
.abf-candidate-portrait-essay .abf-candidate-title { font-size:1.86em; text-align:left; font-weight:normal; }
.abf-candidate-portrait-essay > .abf-h2 { box-sizing:border-box; max-width:35em; margin:1.44em auto .48em; padding:.18em .42em; border-inline-start:.24em solid #626e72; font-size:1.22em; break-after:avoid; overflow-wrap:anywhere; }
.abf-candidate-portrait-essay > .abf-paragraph { max-width:35em; margin:.55em auto 1em; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-portrait-essay > .abf-dialogue { max-width:34em; margin:.34em auto; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-portrait-essay > .abf-portrait-voice { box-sizing:border-box; max-width:23em; margin:.75em auto .92em; padding:.48em .62em; border-block:1px solid #626e72; line-height:1.55; font-size:1.08em; text-indent:0; overflow-wrap:anywhere; }
@media screen and (min-width:36em) {
 .abf-candidate-portrait-essay > .abf-portrait-voice { width:68%; }
}
"#;


// A source-adjacent continuation uses available space beside the exact figure.
// The next sibling clears; narrow lines and enlarged type can always flow below.
const INLINE_STORY: &str = r#"
.abf-chapter.abf-candidate-inline-story { box-sizing:border-box; max-width:43em; line-height:1.73; }
.abf-candidate-inline-story .abf-candidate-opener { max-width:34em; margin:.9em 0 1.25em; padding:.45em 0; border-block-end:1px solid #627074; }
.abf-candidate-inline-story .abf-candidate-opener .abf-heading,
.abf-candidate-inline-story .abf-candidate-title { font-size:1.82em; font-weight:normal; }
.abf-candidate-inline-story > p.abf-paragraph { box-sizing:border-box; max-width:34em; margin:.5em 0 .88em; text-indent:0; overflow-wrap:anywhere; }
.abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure { box-sizing:border-box; display:block; width:100%; max-width:32em; margin:1.08em auto; padding:.43em; border-block:1px solid #627074; page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure img { display:block; width:auto; height:auto; max-width:100%; max-height:43vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure figcaption { max-width:none; margin:.32em 0 0; padding:.3em .22em; border:0; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
@supports (display:flow-root) and (width:min(100%,17em)) and selector(figure:has(+ p)) {
 @media screen and (min-width:46em) and (min-height:901px) {
  .abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure:has(+ p.abf-paragraph) { float:inline-start; width:44%; margin:.62em .88em .68em 0; }
  .abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure + p.abf-paragraph { display:flow-root; min-width:min(100%,17em); padding:.34em .18em .34em 0; }
  .abf-chapter.abf-candidate-inline-story > figure.abf-editorial-figure + p.abf-paragraph + * { clear:both; }
 }
}
"#;


// Short authored Han stanzas are column interludes, not vertical book pages.
// No text is injected or rearranged. Other verse stays in the ordinary reading direction.
const CREST_SAGA: &str = r#"
.abf-chapter.abf-candidate-crest-saga { box-sizing:border-box; max-width:41em; line-height:1.75; }
.abf-candidate-crest-saga .abf-candidate-opener { max-width:32em; margin:1em 0 1.24em; padding:.38em .46em .57em; border-block-end:1px solid #607074; }
.abf-candidate-crest-saga .abf-candidate-opener .abf-heading,
.abf-candidate-crest-saga .abf-candidate-title { font-size:1.89em; font-weight:normal; }
.abf-candidate-crest-saga > .abf-h2 { max-width:34em; margin:1.37em 0 .46em; font-size:1.26em; break-after:avoid; }
.abf-candidate-crest-saga > p.abf-paragraph { max-width:35em; margin:.54em 0 .84em; text-indent:1.6em; overflow-wrap:anywhere; }
.abf-candidate-crest-saga > p.abf-verse { box-sizing:border-box; max-width:31em; margin:1.03em auto 1.28em; padding:.45em .56em; text-indent:0; overflow-wrap:anywhere; }
@supports (writing-mode:vertical-rl) and (inline-size:max-content) {
 @media screen and (min-width:40em) and (min-height:741px) {
  .abf-candidate-crest-saga > p.abf-crest-verse:lang(zh) { writing-mode:vertical-rl; text-orientation:mixed; inline-size:max-content; block-size:max-content; max-width:none; padding:.5em .58em; border-block:1px solid #607074; line-height:1.67; }
 }
}
"#;


// A verified landscape opener gets a wide reading stage, not print bleed.
// Caption and narrative use one centered register; the decoded image is never cropped.
const WIDE_PICTURE_PAGE: &str = r#"
.abf-chapter.abf-candidate-fullbleed-proof { box-sizing:border-box; max-width:49em; line-height:1.71; }
.abf-candidate-fullbleed-proof .abf-candidate-opener,
.abf-candidate-fullbleed-proof > p.abf-paragraph,
.abf-candidate-fullbleed-proof .abf-footnotes-title,
.abf-candidate-fullbleed-proof .abf-footnote { box-sizing:border-box; width:100%; max-width:30rem; margin-inline:auto; }
.abf-candidate-fullbleed-proof .abf-candidate-opener { margin-block:1.18em .9em; padding:.35em 0 .5em; border-block-end:1px solid #667276; }
.abf-candidate-fullbleed-proof .abf-candidate-opener .abf-heading,
.abf-candidate-fullbleed-proof .abf-candidate-title { text-align:left; font-size:1.82em; font-weight:normal; }
.abf-candidate-fullbleed-proof > p.abf-paragraph { margin-block:.52em .94em; text-indent:0; overflow-wrap:anywhere; }
.abf-chapter.abf-candidate-fullbleed-proof > figure.abf-wide-opener-stage { box-sizing:border-box; display:block; width:100%; max-width:33em; margin:.7em auto 1.1em; padding:.42em 0; border-block:1px solid #667276; page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-fullbleed-proof > figure.abf-wide-opener-stage > img { display:block; width:auto; height:auto; max-width:100%; max-height:43vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-fullbleed-proof > figure.abf-wide-opener-stage > figcaption { box-sizing:border-box; width:100%; max-width:30rem; margin:.42em auto 0; padding:.32em .12em; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
@media screen and (min-width:46em) and (min-height:901px) {
 .abf-chapter.abf-candidate-fullbleed-proof > figure.abf-wide-opener-stage { max-width:none; }
 .abf-chapter.abf-candidate-fullbleed-proof > figure.abf-wide-opener-stage > img { max-height:57vh; }
}
"#;


// Author caption and verified credit remain inside the existing semantic
// figcaption, in that order. The normal flow is the fallback for all readers.
const CAPTION_COMPANION: &str = r#"
.abf-chapter.abf-candidate-double-caption { box-sizing:border-box; max-width:43em; line-height:1.67; }
.abf-candidate-double-caption .abf-candidate-opener { max-width:33em; margin:.85em 0 1.22em; padding:.44em 0 .57em; border-block-end:1px solid #626d70; }
.abf-candidate-double-caption .abf-candidate-opener .abf-heading,
.abf-candidate-double-caption .abf-candidate-title { text-align:left; font-size:1.83em; font-weight:normal; }
.abf-candidate-double-caption > p.abf-paragraph { max-width:34em; margin:.52em 0 .86em; text-indent:0; overflow-wrap:anywhere; }
.abf-chapter.abf-candidate-double-caption > figure.abf-editorial-figure { display:block; box-sizing:border-box; width:100%; max-width:35em; margin:1em auto 1.25em; padding:.37em .46em; border-block-start:1px solid #626d70; page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-double-caption > figure.abf-editorial-figure img { display:block; width:auto; height:auto; max-width:100%; max-height:45vh; margin:0 auto; break-after:avoid; }
.abf-chapter.abf-candidate-double-caption > figure.abf-editorial-figure figcaption { max-width:none; margin:.45em 0 0; padding:.3em .19em; border:0; text-align:left; overflow-wrap:anywhere; break-before:avoid; }
@supports (display:flex) and (flex-wrap:wrap) {
 @media screen and (min-width:46em) and (min-height:901px) {
  .abf-chapter.abf-candidate-double-caption > figure.abf-editorial-figure figcaption.abf-caption-companion { display:flex; flex-wrap:wrap; align-items:flex-start; gap:.5em .87em; }
  .abf-candidate-double-caption figcaption.abf-caption-companion > .abf-author-figure-caption { flex:2 1 15em; min-width:0; overflow-wrap:anywhere; }
  .abf-candidate-double-caption figcaption.abf-caption-companion > small { flex:1 1 13em; min-width:0; padding-inline-start:.42em; border-inline-start:1px solid #626d70; overflow-wrap:anywhere; }
  .abf-candidate-double-caption figcaption.abf-caption-companion > br { display:none; }
 }
}
"#;


// Author-paired source paragraphs and critical notes are never moved. The
// neutral wrapper limits the shelf to one pair; neighboring prose cannot wrap in.
const MARGIN_READER: &str = r#"
.abf-chapter.abf-candidate-margin-annotation { box-sizing:border-box; max-width:44em; line-height:1.74; }
.abf-candidate-margin-annotation .abf-candidate-opener { max-width:35em; margin:.86em 0 1.36em; padding:.48em .48em .55em; border-block-end:1px solid #647176; }
.abf-candidate-margin-annotation .abf-candidate-opener .abf-heading,
.abf-candidate-margin-annotation .abf-candidate-title { text-align:left; font-size:1.83em; font-weight:normal; }
.abf-candidate-margin-annotation > .abf-h2 { max-width:35em; margin:1.35em 0 .45em; font-size:1.23em; break-after:avoid; }
.abf-candidate-margin-annotation > p.abf-paragraph,
.abf-candidate-margin-annotation .abf-margin-pair > p.abf-paragraph { max-width:35em; margin:.55em 0 .89em; overflow-wrap:anywhere; text-indent:0; }
.abf-candidate-margin-annotation .abf-margin-pair { margin:.62em 0 1em; }
.abf-candidate-margin-annotation .abf-margin-pair > aside.abf-sidebar { box-sizing:border-box; margin:.36em 0 .62em; padding:.39em .55em; border-inline-start:.2em solid #647176; text-indent:0; overflow-wrap:anywhere; }
@supports (display:flex) and (flex-wrap:wrap) {
 @media screen and (min-width:46em) and (min-height:901px) {
  .abf-candidate-margin-annotation .abf-margin-pair { display:flex; flex-wrap:wrap; align-items:flex-start; gap:.5em .95em; }
  .abf-candidate-margin-annotation .abf-margin-pair > p.abf-paragraph { flex:3 1 23em; min-width:0; }
  .abf-candidate-margin-annotation .abf-margin-pair > aside.abf-sidebar { flex:1 1 12em; min-width:0; }
 }
}
"#;


// A stop signature is live author text. Native chapter links preserve source order.
const TRAVEL_ITINERARY: &str = r#"
.abf-chapter.abf-candidate-travel-itinerary { box-sizing:border-box; max-width:43em; line-height:1.68; }
.abf-candidate-travel-itinerary .abf-candidate-opener { max-width:34em; margin:.78em 0 .66em; padding:.46em .44em .63em; border-block-end:1px solid #637278; }
.abf-candidate-travel-itinerary .abf-candidate-opener .abf-heading,
.abf-candidate-travel-itinerary .abf-candidate-title { text-align:left; font-size:1.84em; font-weight:normal; }
.abf-candidate-travel-itinerary > aside.abf-travel-signature { box-sizing:border-box; max-width:30em; margin:.37em 0 1.1em; padding:.44em .57em; border-inline-start:.22em solid #637278; line-height:1.51; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-travel-itinerary > p.abf-paragraph { max-width:34em; margin:.52em 0 .84em; text-indent:0; overflow-wrap:anywhere; }
.abf-candidate-travel-itinerary .abf-travel-neighbors { box-sizing:border-box; max-width:34em; margin:1.46em 0 .75em; padding:.35em 0; border-block:1px solid #637278; }
.abf-candidate-travel-itinerary .abf-travel-neighbors ul { margin:.28em 0 .36em; padding-inline-start:1.35em; }
.abf-candidate-travel-itinerary .abf-travel-neighbors li { margin:.24em 0; overflow-wrap:anywhere; }
.abf-candidate-travel-itinerary .abf-travel-neighbors a { color:#254149; text-decoration:underline; }
.abf-candidate-travel-itinerary .abf-travel-neighbors a:focus { outline:2px solid #254149; outline-offset:2px; }
"#;


// An actual plate index is separate from the official TOC and works without CSS.
const GALLERY_LEAVES: &str = r#"
.abf-chapter.abf-candidate-gallery-cards { box-sizing:border-box; max-width:43em; line-height:1.69; }
.abf-candidate-gallery-cards .abf-candidate-opener { max-width:35em; margin:.86em 0 1.12em; padding:.43em .4em; border-block-end:1px solid #627175; }
.abf-candidate-gallery-cards .abf-candidate-opener .abf-heading,
.abf-candidate-gallery-cards .abf-candidate-title { font-size:1.86em; text-align:left; font-weight:normal; }
.abf-candidate-gallery-cards .abf-gallery-index { box-sizing:border-box; max-width:35em; margin:.68em 0 1.28em; padding:.49em .6em; border-block:1px solid #627175; }
.abf-candidate-gallery-cards .abf-gallery-index h2 { margin:.25em 0 .46em; font-size:1.23em; }
.abf-candidate-gallery-cards .abf-gallery-index ol { margin:.32em 0 .47em; padding-inline-start:1.3em; }
.abf-candidate-gallery-cards .abf-gallery-index li { margin:.28em 0; overflow-wrap:anywhere; }
.abf-candidate-gallery-cards .abf-gallery-index a,
.abf-candidate-gallery-cards .abf-gallery-return a { color:#294149; text-decoration:underline; }
.abf-candidate-gallery-cards .abf-gallery-index:focus,
.abf-candidate-gallery-cards .abf-gallery-index a:focus,
.abf-candidate-gallery-cards .abf-gallery-return a:focus,
.abf-candidate-gallery-cards figure[id^="abf-gallery-"]:focus { outline:2px solid #294149; outline-offset:2px; }
.abf-candidate-gallery-cards .abf-gallery-return { max-width:35em; margin:.3em auto 1em; text-indent:0; overflow-wrap:anywhere; }
.abf-chapter.abf-candidate-gallery-cards > figure[id^="abf-gallery-"] { page-break-inside:auto; break-inside:auto; }
.abf-chapter.abf-candidate-gallery-cards > figure[id^="abf-gallery-"] > img { width:auto; height:auto; max-width:100%; max-height:45vh; margin-inline:auto; }
"#;

const PHOTOGRAPHIC_ESSAY: &str = r#"
.abf-chapter.abf-candidate-photographic-essay { box-sizing:border-box; max-width:36em; line-height:1.88; }
.abf-candidate-photographic-essay .abf-candidate-opener { max-width:30em; margin:1.4em auto 1.6em; padding:.85em 0 .7em; border-top:2px solid #2b3438; border-bottom:1px solid #7a868b; text-align:left; }
.abf-candidate-photographic-essay .abf-candidate-opener .abf-heading { font-size:1.45em; font-weight:normal; letter-spacing:.04em; margin:0; }
.abf-candidate-photographic-essay > .abf-paragraph { max-width:26em; margin:.7em auto; text-indent:0; }
.abf-candidate-photographic-essay > .abf-h2 { max-width:26em; margin:1.6em auto .45em; font-size:1.06em; border-bottom:1px solid #8a9498; padding-bottom:.2em; }
.abf-chapter.abf-candidate-photographic-essay > .abf-editorial-figure { box-sizing:border-box; max-width:100%; margin:1.25em auto; padding:.4em; border:1px solid #c9d0d3; background:#fafbfb; page-break-inside:avoid; break-inside:avoid; }
.abf-chapter.abf-candidate-photographic-essay .abf-editorial-figure img { display:block; max-width:100%; height:auto; margin-inline:auto; }
.abf-candidate-photographic-essay .abf-editorial-figure figcaption { margin-top:.45em; padding:.2em .3em 0; font-size:.88em; color:#3d484d; line-height:1.5; }
.abf-candidate-photographic-essay > .abf-sidebar { max-width:26em; margin:1em auto; padding:.55em .8em; border-left:3px solid #49575d; background:#f6f7f8; }
.abf-candidate-photographic-essay .abf-footnotes { max-width:26em; margin:1.8em auto 0; border-top:1px solid #7a868b; padding-top:.7em; font-size:.9em; }
@media screen and (max-width:26em) {
  .abf-chapter.abf-candidate-photographic-essay { padding-inline:.55em; }
  .abf-chapter.abf-candidate-photographic-essay > .abf-editorial-figure { padding:.2em; }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_pair_needs_one_native_paragraph_then_an_exact_author_critical_note() {
        let c = Candidate::new("margin-annotation", false).unwrap();
        let p = abf_ir::Block::paragraph("正文里的校勘对象。");
        let side = abf_ir::Block::sidebar("【旁注】校注：手稿原句保留。");
        assert!(c.margin_pair(&p, &side));
        for note in [
            abf_ir::Block::paragraph("【旁注】校注：这仍然是正文"),
            abf_ir::Block::sidebar("【旁注】只是普通说明。"),
            abf_ir::Block::sidebar("【旁注】校注： "),
            side.clone().with_translation("author translation"),
        ] {
            assert!(!c.margin_pair(&p, &note));
        }
        assert!(!c.margin_pair(&abf_ir::Block::heading(2, "新段落"), &side));
        assert!(!Candidate::new("lesson-sidebar", false).unwrap().margin_pair(&p, &side));
    }

    #[test]
    fn crest_verse_is_bounded_typed_and_stays_horizontal_for_other_text() {
        let c = Candidate::new("crest-saga", false).unwrap();
        let bounded = ["灯入旧关门，", "石桥留水痕。", "潮生人未渡，", "夜半系舟绳。"];
        assert_eq!(c.crest_role(&abf_ir::Block::verse(bounded)), Some(" abf-crest-verse"));
        let at_limit = "未到秋深谁先问起渡船";
        assert_eq!(at_limit.chars().count(), 10);
        assert_eq!(
            c.crest_role(&abf_ir::Block::verse([at_limit, bounded[1], bounded[2]])),
            Some(" abf-crest-verse"),
        );
        let past_limit = "未到秋深谁先问起渡船。";
        assert_eq!(past_limit.chars().count(), 11);
        for block in [
            abf_ir::Block::paragraph(bounded.join("\n")),
            abf_ir::Block::verse([past_limit, bounded[1], bounded[2]]),
            abf_ir::Block::verse(["Moon入旧关门，", "石桥留水痕。", "潮生人未渡，"]),
            abf_ir::Block::verse(bounded).with_translation("first line in translation"),
            abf_ir::Block::verse(["灯入旧关门，[^1]", "石桥留水痕。", "潮生人未渡，"]),
            abf_ir::Block::verse(["灯入旧关门，", "石桥留水痕。"]),
        ] {
            assert_eq!(c.crest_role(&block), None, "{block:?}");
        }
    }

    #[test]
    fn portrait_voice_follows_only_exact_nonblank_authored_dialogue() {
        let c = Candidate::new("portrait-essay", false).unwrap();
        assert_eq!(c.portrait_role(&abf_ir::Block::dialogue("自述：这张网我留到明早补")), Some(" abf-portrait-voice"));
        for block in [
            abf_ir::Block::paragraph("自述：正文里的文字"),
            abf_ir::Block::dialogue("记录：自述：只是转写提示"),
            abf_ir::Block::dialogue("自述： "),
            abf_ir::Block::dialogue("自述：原话").with_translation("translated"),
        ] {
            assert_eq!(c.portrait_role(&block), None);
        }
    }

    #[test]
    fn handbook_checkpoint_only_marks_an_explicit_typed_knowledge_point() {
        let c = Candidate::new("monograph-handbook", false).unwrap();
        assert_eq!(c.handbook_role(&abf_ir::Block::knowledge("【要点】先记录原位")), Some(" abf-handbook-checkpoint"));
        for block in [
            abf_ir::Block::paragraph("【要点】只在正文引用"),
            abf_ir::Block::knowledge("【知识点】普通说明"),
            abf_ir::Block::knowledge("【要点】 "),
            abf_ir::Block::exercise("【要点】不当作检查点"),
        ] {
            assert_eq!(c.handbook_role(&block), None);
        }
    }

    #[test]
    fn dossier_role_requires_a_typed_sidebar_and_exact_author_marker() {
        let c = Candidate::new("clue-dossier", false).unwrap();
        assert_eq!(c.dossier_role(&abf_ir::Block::sidebar("【旁注】线索：原信背面有一处印记")), Some(" abf-dossier-clue"));
        for block in [
            abf_ir::Block::paragraph("【旁注】线索：这只是原文"),
            abf_ir::Block::sidebar("【旁注】一般补充"),
            abf_ir::Block::sidebar("【旁注】线索： "),
            abf_ir::Block::sidebar("【旁注】记录保留了「线索：」字样"),
        ] {
            assert_eq!(c.dossier_role(&block), None);
        }
    }

    #[test]
    fn specimen_label_requires_exact_typed_author_marker_and_text() {
        let c=Candidate::new("specimen-catalog", true).unwrap();
        assert_eq!(c.specimen_role(&abf_ir::Block::sidebar("【旁注】编号：册内观察一")),Some(" abf-specimen-label"));
        for b in [abf_ir::Block::paragraph("【旁注】编号：只是举例"),abf_ir::Block::sidebar("【旁注】普通旁注"),abf_ir::Block::sidebar("【旁注】编号： ")]{ assert!(c.specimen_role(&b).is_none()); }
    }

    #[test]
    fn wuxia_verse_uses_narrow_padding_only_below_the_existing_breakpoint() {
        let css = Candidate::new("wuxia-scroll", false).unwrap().css();
        let (wide, narrow) = css.split_once("@media screen and (max-width:23em) {").unwrap();
        assert!(wide.contains("padding:.24em .62em; border-inline-start:1px solid #687579; text-indent:0; line-height:1.94"));
        assert!(narrow.contains(".abf-candidate-wuxia-scroll > .abf-verse { margin-inline-start:.55em; padding-inline:.31em; }"));
        assert_eq!(css.matches("padding-inline:.31em").count(), 1);
    }

    #[test]
    fn manuscript_cue_leaves_prose_translation_or_unsplit_speech_unchanged() {
        let c = Candidate::new("manuscript-frame", false).unwrap();
        for b in [abf_ir::Block::paragraph("Mei: prose"), abf_ir::Block::dialogue("No valid cue"), abf_ir::Block::dialogue("Mei: translated").with_translation("梅：翻译")]{
            assert!(c.stage_manuscript_dialogue(&b,"<p class=\"abf-dialogue\">Mei: prose</p>").is_none());
        }
    }

    #[test]
    fn case_roles_only_mark_explicit_public_prompt_and_public_critique() {
        let c = Candidate::new("casebrief", false).unwrap();
        assert_eq!(c.case_role(&abf_ir::Block::exercise("【习题】记录两处。")), Some(" abf-case-prompt"));
        assert_eq!(c.case_role(&abf_ir::Block::sidebar("【旁注】评议：原文足够。")), Some(" abf-case-critique"));
        for rejected in [abf_ir::Block::exercise("【答案】作者答案"),abf_ir::Block::exercise("【习题】 "),abf_ir::Block::sidebar("【旁注】一般补充"),abf_ir::Block::paragraph("【习题】只是引用")]{ assert_eq!(c.case_role(&rejected),None); }
    }

    #[test]
    fn only_opted_in_exact_authored_system_paragraphs_qualify() {
        let mut candidate = Candidate::new("folio-quiet", false).unwrap();
        let message = abf_ir::Block::paragraph("【系统】回执已送达。");
        assert!(!candidate.is_system_message(&message));
        candidate.system_message_panels = true;
        assert!(candidate.is_system_message(&message));
        for blocked in ["他写道：【系统】回执已送达。", "[SYSTEM] receipt", "【系统】  ", "【系统消息】你好", "「【系统】回执已送达。」", " 【系统】回执已送达。", "邮站员：收到。"] {
            assert!(!candidate.is_system_message(&abf_ir::Block::paragraph(blocked)), "{blocked}");
        }
        assert!(!candidate.is_system_message(&abf_ir::Block::dialogue("【系统】回执已送达。")));
    }
    use crate::{
        figure_block_fingerprint, EpubExporter, EpubVolume, FigureCaption, FigurePlacement,
        MetFigureEdition, PublisherLink, PublisherLinkKind,
    };
    use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
    use abf_layout::LayoutSettings;
    use std::{
        io::Read,
        path::Path,
    };

    #[test]
    fn accessibility_rules_scale_notes_and_wrap_authored_learning_roles() {
        let note = SCHOLARLY.lines().find(|line| line.contains(".abf-footnote {")).unwrap();
        assert!(note.contains("font-size:.88em") && !note.contains("font-size:13px"));
        let learning_overflow = LEARNING.lines().find(|line| line.contains("overflow-wrap:anywhere")).unwrap();
        assert!(learning_overflow.contains(".abf-candidate-learning-objectives .abf-knowledge"));
        assert!(learning_overflow.contains(".abf-candidate-learning-objectives .abf-exercise"));
        assert!(!learning_overflow.contains(".abf-paragraph"));
    }

    #[test]
    fn unknown_or_unimplemented_profiles_do_not_resolve() {
        assert!(Candidate::new("photographic-essay", true).is_ok());
        assert!(Candidate::new("photographic-essay", false).is_err());
        assert_eq!(premium_candidate_ids().len(), 42);
        assert!(Candidate::new("illustration-lead", false).is_err());
        assert!(Candidate::new("illustration-lead", true).is_ok());
        assert!(Candidate::new("illustrated-serial", false).is_err());
        let serial = Candidate::new("illustrated-serial", true).unwrap();
        assert!(serial.css().contains(".abf-candidate-illustrated-serial .abf-editorial-figure figcaption"));
        assert!(!serial.css().contains("grid-template-columns"));
        assert!(serial.css().contains("@media screen and (max-height:900px)"));
        assert!(serial.css().contains("max-height:56vh") && serial.css().contains("break-before:avoid"));
        assert!(Candidate::new("editorial-spread", false).is_err());
        let columns = Candidate::new("editorial-spread", true).unwrap().css();
        assert!(columns.contains("column-count:2") && columns.contains("column-span:all"));
        assert!(columns.contains("@supports (column-span:all)"));
        assert!(columns.contains("max-height:56vh") && columns.contains("break-before:avoid"));
        assert!(columns.contains("(min-width:46em) and (max-height:900px)"));
        assert!(columns.contains(".abf-chapter.abf-candidate-editorial-spread { padding-block-end:0; }"));
        assert!(Candidate::new("evidence-plates", false).is_err());
        let evidence = Candidate::new("evidence-plates", true).unwrap().css();
        assert!(evidence.contains("grid-template-columns:minmax(0, 3fr) minmax(0, 2fr)"));
        assert!(evidence.contains("max-height:56vh") && evidence.contains("@supports (display:grid)"));
        assert!(evidence.contains("(min-width:46em) and (min-height:741px)"));
        assert!(evidence.contains("(min-width:46em) and (max-height:740px)"));
        assert!(evidence.contains("page-break-inside:auto; break-inside:auto"));
        assert!(Candidate::new("specimen-catalog", false).is_err());
        let specimen = Candidate::new("specimen-catalog", true).unwrap().css();
        assert!(specimen.contains("(min-width:46em) and (min-height:901px)"));
        assert!(specimen.contains(".abf-editorial-figure:has(+ .abf-specimen-label)"));
        assert_eq!(premium_candidate_ids().len(), 42);
        assert!(Candidate::new("gallery-cards", false).is_err());
        assert!(Candidate::new("travel-itinerary", false).is_err());
        assert!(Candidate::new("double-caption", false).is_err());
        let captions = Candidate::new("double-caption", true).unwrap();
        assert!(captions.caption_companion());
        assert!(!Candidate::new("evidence-plates", true).unwrap().caption_companion());
        assert!(captions.css().contains("flex-wrap:wrap"));
        assert!(Candidate::new("fullbleed-proof", false).is_err());
        let stage = Candidate::new("fullbleed-proof", true).unwrap();
        assert!(stage.wide_picture_stage());
        assert!(!Candidate::new("illustration-lead", true).unwrap().wide_picture_stage());
        assert!(stage.css().contains("figure.abf-wide-opener-stage > figcaption"));
        assert!(stage.css().contains("(min-width:46em) and (min-height:901px)"));
        assert!(Candidate::new("inline-story", false).is_err());
        let inline = Candidate::new("inline-story", true).unwrap().css();
        assert!(inline.contains("figure.abf-editorial-figure:has(+ p.abf-paragraph)"));
        assert!(inline.contains("min-width:min(100%,17em)") && inline.contains("min-height:901px"));
        assert!(inline.contains("p.abf-paragraph + * { clear:both; }"));
        assert!(Candidate::new("still-between", false).is_err());
        let still = Candidate::new("still-between", true).unwrap().css();
        assert!(still.contains(".abf-separator:has(+ figure.abf-scene-plate)"));
        assert!(still.contains("figure.abf-scene-plate + .abf-paragraph"));
        assert!(still.contains("max-height:42vh"));
        assert!(Candidate::new("alternating-plate", false).is_err());
        let plates = Candidate::new("alternating-plate", true).unwrap().css();
        assert!(plates.contains("figure.abf-editorial-figure:nth-of-type(odd)"));
        assert!(plates.contains("figure.abf-editorial-figure:nth-of-type(even)"));
        assert!(plates.contains("figure.abf-chapter-opener-art ~ figure.abf-editorial-figure:nth-of-type(even)"));
        assert!(plates.contains("width:52%") && plates.contains("width:72%"));
        assert!(plates.contains("min-height:901px") && plates.contains("max-height:46vh"));
        assert!(Candidate::new("not-a-profile", false).is_err());
        let notebook = Candidate::new("notebook-fragments", false).unwrap().css();
        assert!(notebook.contains("aside.abf-sidebar:nth-of-type(even)"));
        let manuscript = Candidate::new("manuscript-frame", false).unwrap().css();
        assert!(manuscript.contains(".abf-candidate-manuscript-frame .abf-manuscript-cue { font-weight:bold; overflow-wrap:anywhere; }"));
    }

    #[test]
    fn mapped_geometries_preserve_the_same_authored_roles_and_links() {
        fn member(path: &Path, file: &str) -> String {
            let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            let mut text = String::new();
            zip.by_name(file).unwrap().read_to_string(&mut text).unwrap();
            text
        }
        let mut book = Book::new(BookMeta { title: "Field Notes".into(), ..Default::default() });
        let mut chapter = Chapter::new("study", "The tide at noon");
        chapter.push(Block::heading(1, "The tide at noon"));
        chapter.push(Block::sidebar("【旁注】摘要：作者写的开篇。"));
        chapter.push(Block::paragraph("The margin cites 【旁注】摘要： without creating a role."));
        chapter.push(Block::sidebar("【旁注】摘要：后置字样不获开篇角色。"));
        chapter.push(Block::paragraph("A ruled notebook records the midday rise.[^1]"));
        let mut quote = Block::paragraph("The record preserves the gaps.");
        quote.kind = BlockKind::Quote;
        chapter.push(quote);
        chapter.push(Block::paragraph("【系统】仅文本模式。"));
        chapter.push(Block::verse(["Water touches granite,", "Then returns to the sea."]));
        chapter.push(Block::heading(2, "Observe and compare"));
        chapter.push(Block::paragraph("First read the authored lead."));
        chapter.push(Block::heading(3, "Record the interval"));
        let mut separator = Block::paragraph("◇");
        separator.kind = BlockKind::Separator;
        chapter.push(separator);
        for (kind, text) in [(BlockKind::KnowledgeBox, "Mark the water line."),
                             (BlockKind::Exercise, "Measure the second interval."),
                             (BlockKind::Dialogue, "Mei: Why did it change?"),
                             (BlockKind::Sidebar, "Use only the observation column."),
                             (BlockKind::StageDirection, "The lamps go out.")] {
            let mut block = Block::paragraph(text);
            block.kind = kind;
            chapter.push(block);
        }
        chapter.push(Block::paragraph("[^1]: The marks are measurements, not forecasts."));
        book.push(chapter);
        let exp = EpubExporter::new("body{margin:0;font:16px serif}", "abf", LayoutSettings::default(), "en");
        let tmp = std::env::temp_dir().join(format!("abf-p36-profiles-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&tmp).unwrap();
        let mut fallback = None;
        for (id, geometry) in [
            ("centered-gate", ["max-width:30em", "text-align:center", ".abf-verse", "margin-inline:auto"]),
            ("exercise-workbook", ["max-width:44em", "text-align:left", ".abf-exercise", "border-inline-start:.35em"]),
            ("layered-outline", ["max-width:46em", "border-inline-start:.25em", ".abf-h3", "display:inline-block"]),
            ("ledger-letters", ["max-width:32em", "border-block-end:3px double", ".abf-dialogue", "text-indent:-1.4em"]),
            ("procedure-card", ["max-width:43em", ".abf-sidebar", "max-width:28em", "margin-inline-start:auto"]),
            ("suspense-silence", ["max-width:29em", ".abf-separator", "margin:2.95em auto", ".abf-stage-direction"]),
            ("anthology-divider", ["max-width:41em", "width:67%", ".abf-quote", "margin-inline-start:auto"]),
            ("compact-reference", ["max-width:36em", "line-height:1.4", ".abf-footnote-num", "min-width:2.1em"]),
            ("biography-timeline", ["max-width:35em", "border-inline-start:.2em", ".abf-h2", "clear:both"]),
            ("lesson-sidebar", ["max-width:47em", "float:right", ".abf-sidebar", "min-width:42em"]),
            ("interface-rail", ["max-width:38em", ".abf-narrative-system", "inline-size:72%", "margin-inline-start:auto"]),
            ("margin-index", ["max-width:37em", "display:inline-block", "width:calc(50% - .65em)", "vertical-align:top"]),
            ("wuxia-scroll", ["max-width:34em", ".abf-stage-direction", ".abf-dialogue + .abf-dialogue", "border-block:1px"]),
            ("vignette-sections", ["max-width:39em", ".abf-h2 + .abf-paragraph", "max-width:34em", "break-after:avoid"]),
            ("diary-dateline", ["max-width:33em", ".abf-h2", "width:fit-content", "margin-inline-start:auto"]),
            ("casebrief", ["@supports selector(:has(+ .abf-case-critique))", ".abf-case-prompt:has(+ .abf-case-critique)", "vertical-align:top", "min-width:44em"]),
            ("article-abstract", ["max-width:43em", ".abf-authored-abstract", "max-width:29em", "text-indent:0"]),
            ("manuscript-frame", [".abf-manuscript-cue", ".abf-manuscript-speech", "grid-template-columns:7em", ".abf-stage-direction"]),
        ] {
            let out = tmp.join(format!("{id}.epub"));
            exp.export_with_premium_candidate(&book, None, &[], &[], id, None, &out).unwrap();
            let chapter = member(&out, "OEBPS/text/chapter-000.xhtml");
            assert!(chapter.contains("class=\"abf-candidate-opener\"") &&
                chapter.contains("<p class=\"abf-verse\">Water touches granite,<br/>Then returns to the sea.</p>") &&
                chapter.contains("abf-knowledge") && chapter.contains("abf-exercise") &&
                chapter.contains("<h2 class=\"abf-heading abf-h2\">Observe and compare</h2>\n<p class=\"abf-paragraph\">First read the authored lead.</p>") &&
                chapter.contains("<h3 class=\"abf-heading abf-h3\">Record the interval</h3>") &&
                chapter.contains("<blockquote class=\"abf-quote\">The record preserves the gaps.</blockquote>") &&
                chapter.contains("abf-separator") && chapter.contains("abf-sidebar") && chapter.contains("abf-stage-direction") &&
                chapter.contains("href=\"#fn-ch0-1\"") && chapter.contains("href=\"#ref-ch0-1\""));
            assert!(chapter.contains("【系统】仅文本模式。") && !chapter.contains(" abf-narrative-system"));
            assert_eq!(chapter.matches(" abf-authored-abstract").count(), usize::from(id == "article-abstract"));
            if id == "article-abstract" {
                assert!(chapter.contains("abf-sidebar abf-authored-abstract\">【旁注】摘要：作者写的开篇。"));
            }
            let mut normalized = chapter.replace(&format!(" abf-candidate-{id}"), "").replace(" abf-authored-abstract", "");
            if id == "manuscript-frame" {
                assert!(chapter.contains("abf-manuscript-cue\">Mei:</span><span class=\"abf-manuscript-speech\"> Why did it change?</span>"));
                normalized = normalized.replace(" abf-manuscript-dialogue", "")
                    .replace("<span class=\"abf-manuscript-cue\">Mei:</span><span class=\"abf-manuscript-speech\"> Why did it change?</span>", "Mei: Why did it change?");
            }
            if let Some(base) = &fallback { assert_eq!(&normalized, base); }
            else { fallback = Some(normalized); }
            let css = member(&out, "OEBPS/style.css");
            for property in geometry { assert!(css.contains(property), "{id}: {property}"); }
            assert!(!css.contains("url(") && !css.contains("@import"));
            std::fs::remove_file(out).unwrap();
        }
        std::fs::remove_dir(tmp).unwrap();
    }

    #[test]
    #[ignore = "requires the locally verified Met original; no downloads"]
    fn mapped_actual_candidates_keep_content_links_and_accessibility() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let jpg =
            std::fs::read(root.join("assets/premium-open-art/met-70033-original.jpg")).unwrap();
        let mut book = Book::new(BookMeta {
            title: "慢潮日记".into(),
            ..Default::default()
        });
        let mut ch = Chapter::new("shore", "听见潮声");
        ch.push(Block::heading(1, "听见潮声"));
        fn typed(s: &str, kind: BlockKind) -> Block {
            let mut b = Block::paragraph(s);
            b.kind = kind;
            b
        }
        ch.push(typed("海有它的尺度，而岸有它的节奏。", BlockKind::Quote));
        ch.push(Block::paragraph("当清晨仍是灰蓝色，石阶上留下盐的痕迹。手艺人用重复的弧线描画潮水，把时间留在纸面上。[^1]"));
        ch.push(Block::heading(2, "沿岸观察"));
        ch.push(typed("阿霁：你听见了吗？", BlockKind::Dialogue));
        ch.push(typed(
            "观察下一次潮汐前后，辨认两种不同的节奏。",
            BlockKind::KnowledgeBox,
        ));
        ch.push(typed("练习：在纸上画三组重复的弧线。", BlockKind::Exercise));
        ch.push(Block::paragraph("[^1]: 此处为作者的原注。"));
        book.push(ch);
        let mut second = Chapter::new("return", "归来的路");
        second.push(Block::heading(1, "归来的路"));
        second.push(Block::paragraph("在没有浪声的地方，海仍然留有痕迹。"));
        book.push(second);
        let authored = [FigurePlacement {
            chapter_id: "shore".into(),
            block_index: 2,
            block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[2]),
            alt: "纸上重复的波浪纹样".into(),
            caption: FigureCaption::Text("图一：波纹刻纸。".into()),
        }];
        let selection = MetFigureEdition {
            bytes: &jpg,
            placements: &authored,
        };
        let link = [PublisherLink::new(
            PublisherLinkKind::Website,
            "作者页",
            "https://press.example/show?x=1&y=2",
        )
        .unwrap()];
        let group = [EpubVolume {
            id: "tides".into(),
            name: "潮声辑".into(),
            chapter_ids: vec!["shore".into(), "return".into()],
        }];
        let ex = EpubExporter::new(
            "body{margin:0;font:16px serif;color:#20282b}p,blockquote{margin:0 0 .8em}",
            "abf",
            LayoutSettings::default(),
            "zh",
        );
        let read = |path: &Path, file: &str| -> String {
            let mut ar = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            let mut s = String::new();
            ar.by_name(file).unwrap().read_to_string(&mut s).unwrap();
            s
        };
        let tmp = std::env::temp_dir().join(format!("abf-candidate-{}", std::process::id()));
        let bad = tmp.with_extension("bad.epub");
        assert!(ex
            .export_with_premium_candidate(
                &book,
                None,
                &link,
                &group,
                "illustration-lead",
                None,
                &bad
            )
            .is_err());
        assert!(!bad.exists());
        let mut canonical = None;
        for id in premium_candidate_ids() {
            let path = tmp.with_extension(format!("{id}.epub"));
            ex.export_with_premium_candidate(
                &book,
                None,
                &link,
                &group,
                id,
                Some(&selection),
                &path,
            )
            .unwrap();
            let c = read(&path, "OEBPS/text/chapter-000.xhtml");
            assert!(
                c.contains(&format!("abf-candidate-{id}\""))
                    && c.contains("<header class=\"abf-candidate-opener\">")
            );
            let order = [
                "听见潮声</h1>",
                "海有它的尺度",
                "当清晨仍是灰蓝色",
                "图一：波纹刻纸",
                "沿岸观察",
                "阿霁：",
                "观察下一次潮汐",
                "练习：",
                "此处为作者的原注",
            ];
            for p in order.windows(2) {
                assert!(c.find(p[0]).unwrap() < c.find(p[1]).unwrap(), "{id}: {p:?}");
            }
            assert!(
                c.contains("alt=\"纸上重复的波浪纹样\" width=\"240\"")
                    && c.contains("href=\"#fn-ch0-1\"")
                    && c.contains("href=\"#ref-ch0-1\"")
            );
            let opf = read(&path, "OEBPS/content.opf");
            if let Some(expected) = &canonical {
                assert_eq!(&opf, expected);
            } else {
                canonical = Some(opf);
            }
            assert!(read(&path, "OEBPS/nav.xhtml").contains("潮声辑"));
            assert!(read(&path, "OEBPS/text/publisher-links.xhtml").contains("x=1&amp;y=2"));
            std::fs::remove_file(path).unwrap();
        }
    }
}
