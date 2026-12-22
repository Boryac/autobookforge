//! Versioned offline design candidates. This catalog is not visual acceptance evidence.
//! Every axis describes a renderer contract, not an editable CSS string or invented copy.

use serde::{Deserialize, Serialize};

pub const PREMIUM_PROFILE_SCHEMA: u16 = 1;

macro_rules! axis {
    ($(#[$meta:meta])* $name:ident { $($(#[$doc:meta])* $item:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$doc])* $item),+ }
    };
}

axis!(PremiumFamily { Literary, Genre, IllustratedNarrative, EssayMemoir, TeachingPractice, ScholarReference, MagazineAtlas });
axis!(
    /// Spatial chapter head treatment. Uses real title/ordinal only if they exist.
    ChapterOpener {
        /// Quiet compact title aligned to a stable baseline/folio rail.
        QuietFolio,
        /// Vertically roomy centered heading in its own opener area.
        CenteredGate,
        /// Narrow eyebrow/ordinal rail next to the source title on wide layouts.
        EyebrowRail,
        /// Bounded large heading panel followed by normal body flow.
        TextPanel,
        /// Source heading and available lead image share a broad, non-reordering opener.
        SplitLead,
        /// Large left alignment and stepped heading rule with tight initial rhythm.
        SectionRule,
        /// Lead title and existing caption use aligned stacked bands; no generated caption.
        CaptionDeck
    });
axis!(
    /// CJK text block dimensions and rhythm, independent of palette/typography branding.
    BodyMeasure { ScholarlyWide, BookStandard, NarrowLyric, DigestCompact, AnnotationRail, MagazineFlow, IllustrationWide });
axis!(ParagraphRhythm { Indented, Spaced, Compact, VerseRespecting });
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BodyMeasureSpec {
    /// Nominal ideographic character measure; renderers clamp to available inline size.
    pub measure_ic: u8,
    pub leading: f32,
    pub rhythm: ParagraphRhythm,
    /// Wide layouts may reserve space; not a requirement to move manuscript text.
    pub wide_margin_ic: u8,
}
impl BodyMeasure {
    pub const fn spec(self) -> BodyMeasureSpec {
        use ParagraphRhythm::*;
        let (measure_ic, leading, rhythm, wide_margin_ic) = match self {
            Self::ScholarlyWide => (38, 1.66, Indented, 2),
            Self::BookStandard => (34, 1.74, Indented, 1),
            Self::NarrowLyric => (24, 2.02, VerseRespecting, 0),
            Self::DigestCompact => (28, 1.53, Compact, 0),
            Self::AnnotationRail => (31, 1.76, Spaced, 7),
            Self::MagazineFlow => (36, 1.63, Spaced, 3),
            Self::IllustrationWide => (42, 1.83, Spaced, 1),
        };
        BodyMeasureSpec { measure_ic, leading, rhythm, wide_margin_ic }
    }
}
axis!(
    /// Styles the existing heading/block hierarchy without inventing sections, levels or claims.
    HeadingHierarchy { RunningSection, DeepOutline, SectionBadge, LedgerRules, ExerciseCards, EssayMinimal, CaptionStack });
axis!(
    /// Geometry only: use already authorized local figures and authored captions in original order.
    FigurePlacement {
        /// A genuine opening figure can share the lead; never promote/reorder any later figure.
        ChapterLead,
        /// Every figure remains at its author source anchor, without special alignment.
        AnchoredInFlow,
        /// Existing captions move beside plates only when safe; narrow view stacks in source order.
        CaptionRail,
        /// Fit an existing plate to the available page measure, not beyond the viewport.
        FullMeasure,
        /// Figures sit inset from surrounding prose with captions following.
        InsetFigure,
        /// Alternate visual alignment only; source order and labels remain unmodified.
        AlternatingEdges,
        /// Only contiguous existing figures can be visually arranged as adjacent cards.
        AdjacentCards
    });
axis!(
    /// Presentation of explicitly typed dialogue only; no synthetic speaker, dialogue, or split.
    DialogueTreatment { PlainIndent, HangingCue, BorderedTranscript, InsetCards, SceneSpacing, ScriptPair, CompactExchange });
axis!(
    /// Present existing notes at the effective requested placement; does not override that placement.
    NoteTreatment { FlowList, ChapterLedger, MarginPair, ReferenceGrid, NumberedBox, RuleSeparated, CompactReferences });
axis!(
    /// Narrow or CSS-limited reflow promises only logical semantic order.
    ReaderFallback { SemanticFlow, InlineNotes, StackedCaptions });
axis!(
    /// Existing PDF renderer is not evidence that premium art treatments print as designed.
    PrintFallback { StandardPrint });
axis!(
    /// Recommendation only, never a validation or conversion of author manuscript kind.
    ContentFit { LiteraryProse, GenreProse, IllustratedProse, EssaysAndMemoir, TeachingAndPractice, ResearchAndReference, IllustratedPeriodical });
axis!(
    /// Candidate stays unverified until renderer, fallback and manual QA evidence exist.
    PremiumProfileStatus { Candidate });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct PremiumLayoutSignature {
    pub opener: ChapterOpener,
    pub body: BodyMeasure,
    pub hierarchy: HeadingHierarchy,
    pub figures: FigurePlacement,
    pub dialogue: DialogueTreatment,
    pub notes: NoteTreatment,
}
impl PremiumLayoutSignature {
    /// Catalog-only distance. Compare real artifact geometry before making a visual claim.
    pub fn axis_distance(self, other: Self) -> usize {
        [self.opener != other.opener, self.body != other.body, self.hierarchy != other.hierarchy,
            self.figures != other.figures, self.dialogue != other.dialogue, self.notes != other.notes]
            .into_iter().filter(|different| *different).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PremiumProfile {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub family: PremiumFamily,
    pub layout: PremiumLayoutSignature,
    pub content_fit: ContentFit,
    pub prefers_assets: bool,
    pub reflow_fallback: ReaderFallback,
    pub print_fallback: PrintFallback,
    pub status: PremiumProfileStatus,
    /// Catalog guidance only: these strings must never be inserted into manuscript or publication.
    pub best_for_zh: &'static str,
    pub best_for_en: &'static str,
}

impl PremiumFamily {
    pub const fn content_fit(self) -> ContentFit {
        match self {
            Self::Literary => ContentFit::LiteraryProse,
            Self::Genre => ContentFit::GenreProse,
            Self::IllustratedNarrative => ContentFit::IllustratedProse,
            Self::EssayMemoir => ContentFit::EssaysAndMemoir,
            Self::TeachingPractice => ContentFit::TeachingAndPractice,
            Self::ScholarReference => ContentFit::ResearchAndReference,
            Self::MagazineAtlas => ContentFit::IllustratedPeriodical,
        }
    }
}

macro_rules! row {
    ($id:literal,$zh:literal,$en:literal,$family:ident,$opener:ident,$body:ident,$hierarchy:ident,$figures:ident,$dialogue:ident,$notes:ident,$assets:literal,$fallback:ident,$use_zh:literal,$use_en:literal) => {
        PremiumProfile {
            id: $id, name_zh: $zh, name_en: $en, family: PremiumFamily::$family,
            layout: PremiumLayoutSignature {
                opener: ChapterOpener::$opener, body: BodyMeasure::$body, hierarchy: HeadingHierarchy::$hierarchy,
                figures: FigurePlacement::$figures, dialogue: DialogueTreatment::$dialogue, notes: NoteTreatment::$notes,
            },
            content_fit: PremiumFamily::$family.content_fit(), prefers_assets: $assets,
            reflow_fallback: ReaderFallback::$fallback, print_fallback: PrintFallback::StandardPrint,
            status: PremiumProfileStatus::Candidate, best_for_zh: $use_zh, best_for_en: $use_en,
        }
    }
}

pub static PREMIUM_PROFILES: [PremiumProfile; 42] = [
    // Literary: deliberately authored design candidates. Visual evidence is external.
    row!("folio-quiet", "静页书卷", "Quiet Folio", Literary, QuietFolio, ScholarlyWide, RunningSection, ChapterLead, PlainIndent, FlowList, false, SemanticFlow,
        "严肃文学、强调正文的长篇", "Literary fiction and prose-led novels"),
    row!("centered-gate", "留白章页", "Centered Gate", Literary, CenteredGate, NarrowLyric, LedgerRules, InsetFigure, ScriptPair, CompactReferences, false, SemanticFlow,
        "短篇和以章节间隔组织的小说", "Short stories and books with deliberate chapter pauses"),
    row!("epigraph-rail", "题记边栏", "Epigraph Rail", Literary, EyebrowRail, AnnotationRail, CaptionStack, AnchoredInFlow, InsetCards, RuleSeparated, false, InlineNotes,
        "有原稿题记或书摘的文学作品", "Works with authored epigraphs or excerpts"),
    row!("margin-annotation", "边注读本", "Margin Reader", Literary, TextPanel, IllustrationWide, SectionBadge, AlternatingEdges, HangingCue, NumberedBox, false, SemanticFlow,
        "有实注而非花边的经典导读", "Classics with real reader notes"),
    row!("anthology-divider", "选集分隔", "Anthology Divider", Literary, SplitLead, BookStandard, EssayMinimal, CaptionRail, CompactExchange, ReferenceGrid, false, SemanticFlow,
        "不同章节声音的选集", "Anthologies with distinct chapter voices"),
    row!("manuscript-frame", "素纸文稿", "Manuscript Frame", Literary, SectionRule, DigestCompact, DeepOutline, AdjacentCards, SceneSpacing, MarginPair, false, InlineNotes,
        "文学随笔和编辑选本", "Literary essays and editorial selections"),

    // Genre: deliberately authored design candidates. Visual evidence is external.
    row!("clue-dossier", "线索档页", "Clue Dossier", Genre, CenteredGate, BookStandard, DeepOutline, AnchoredInFlow, HangingCue, ChapterLedger, false, SemanticFlow,
        "推理和档案叙事", "Detective stories and documentary fiction"),
    row!("crest-saga", "长卷史诗", "Crest Saga", Genre, EyebrowRail, DigestCompact, ExerciseCards, AlternatingEdges, CompactExchange, FlowList, false, SemanticFlow,
        "章回或卷系叙事", "Sagas arranged in long chapters"),
    row!("interface-rail", "界面脊线", "Interface Rail", Genre, TextPanel, MagazineFlow, RunningSection, CaptionRail, SceneSpacing, CompactReferences, false, SemanticFlow,
        "有明示系统标签的科幻", "Science fiction with explicit system blocks"),
    row!("ribbon-romance", "暖场连载", "Ribbon Romance", Genre, SplitLead, ScholarlyWide, LedgerRules, AdjacentCards, BorderedTranscript, RuleSeparated, false, SemanticFlow,
        "轻阅读与多段对话", "Light fiction and dialogue-led books"),
    row!("suspense-silence", "悬念停顿", "Suspense Pause", Genre, SectionRule, NarrowLyric, CaptionStack, FullMeasure, PlainIndent, NumberedBox, false, SemanticFlow,
        "强调节奏停顿的心理叙事", "Suspense built around pacing and quiet"),
    row!("wuxia-scroll", "行旅章回", "Wuxia Journey", Genre, CaptionDeck, AnnotationRail, SectionBadge, ChapterLead, ScriptPair, ReferenceGrid, false, InlineNotes,
        "侠义章回、混合文言段落", "Serial martial fiction and mixed literary prose"),

    // IllustratedNarrative: deliberately authored design candidates. Visual evidence is external.
    row!("illustration-lead", "开章图叙", "Illustrated Lead", IllustratedNarrative, EyebrowRail, NarrowLyric, SectionBadge, CaptionRail, BorderedTranscript, MarginPair, true, StackedCaptions,
        "有真实章首插图的图文故事", "Illustrated stories with authored opening figures"),
    row!("still-between", "场景图帧", "Scene Stills", IllustratedNarrative, TextPanel, AnnotationRail, EssayMinimal, AdjacentCards, PlainIndent, ChapterLedger, true, StackedCaptions,
        "图片记录场景的叙事", "Stories punctuated by authored scene images"),
    row!("alternating-plate", "交错图版", "Alternating Plates", IllustratedNarrative, SplitLead, IllustrationWide, DeepOutline, FullMeasure, ScriptPair, FlowList, true, StackedCaptions,
        "连续图版且有题注的小说或纪实", "Fiction or nonfiction with captioned plates"),
    row!("inline-story", "随文图记", "Inline Story", IllustratedNarrative, SectionRule, BookStandard, ExerciseCards, ChapterLead, InsetCards, CompactReferences, true, StackedCaptions,
        "插图顺序不可挪动的叙事", "Narrative illustration with fixed source order"),
    row!("double-caption", "并行题注", "Caption Companion", IllustratedNarrative, CaptionDeck, DigestCompact, RunningSection, InsetFigure, HangingCue, RuleSeparated, true, StackedCaptions,
        "图文关系或双语题注需要提示的稿件", "Narratives with captions or bilingual captions"),
    row!("illustrated-serial", "图文分回", "Illustrated Serial", IllustratedNarrative, QuietFolio, MagazineFlow, LedgerRules, AnchoredInFlow, CompactExchange, NumberedBox, true, StackedCaptions,
        "有短章和固定插图位置的作品", "Short-chapter illustrated series"),

    // EssayMemoir: deliberately authored design candidates. Visual evidence is external.
    row!("diary-dateline", "日记日签", "Diary Entries", EssayMemoir, TextPanel, DigestCompact, LedgerRules, FullMeasure, InsetCards, ReferenceGrid, false, SemanticFlow,
        "标题已含日期或场记的手记", "Diaries with authored dates or setting labels"),
    row!("ledger-letters", "书信清单", "Ledger Letters", EssayMemoir, SplitLead, MagazineFlow, CaptionStack, ChapterLead, HangingCue, MarginPair, false, InlineNotes,
        "书信、札记和往来节录", "Letters and correspondence extracts"),
    row!("portrait-essay", "肖像散章", "Portrait Essays", EssayMemoir, SectionRule, ScholarlyWide, SectionBadge, InsetFigure, CompactExchange, ChapterLedger, false, SemanticFlow,
        "人物侧写和散章", "Portraiture and biographical essays"),
    row!("vignette-sections", "小品分节", "Vignette Sections", EssayMemoir, CaptionDeck, NarrowLyric, EssayMinimal, AnchoredInFlow, SceneSpacing, FlowList, false, SemanticFlow,
        "短场景或章内文字模块", "Vignettes and short chapter sections"),
    row!("biography-timeline", "传记纪时", "Biographical Sequence", EssayMemoir, QuietFolio, AnnotationRail, DeepOutline, AlternatingEdges, BorderedTranscript, CompactReferences, false, InlineNotes,
        "有明确原稿次序的传记", "Biography with an authored sequence"),
    row!("notebook-fragments", "笔记残页", "Notebook Fragments", EssayMemoir, CenteredGate, IllustrationWide, ExerciseCards, CaptionRail, PlainIndent, RuleSeparated, false, SemanticFlow,
        "片段、小标题与注记", "Fragments, short headings and notes"),

    // TeachingPractice: deliberately authored design candidates. Visual evidence is external.
    row!("learning-objectives", "课程开篇", "Lesson Opening", TeachingPractice, SplitLead, AnnotationRail, ExerciseCards, InsetFigure, SceneSpacing, NumberedBox, false, InlineNotes,
        "有明确知识栏的课程稿", "Lesson texts with explicit learning boxes"),
    row!("exercise-workbook", "习题工作册", "Exercise Workbook", TeachingPractice, SectionRule, IllustrationWide, RunningSection, AnchoredInFlow, BorderedTranscript, ReferenceGrid, false, SemanticFlow,
        "正文与习题清晰分块的教材", "Workbooks with structured exercises"),
    row!("casebrief", "案例简报", "Case Brief", TeachingPractice, CaptionDeck, BookStandard, LedgerRules, AlternatingEdges, PlainIndent, MarginPair, false, InlineNotes,
        "案例、对话和说明混合", "Case studies mixing narrative and dialogue"),
    row!("monograph-handbook", "实务手册", "Practice Handbook", TeachingPractice, QuietFolio, DigestCompact, CaptionStack, CaptionRail, ScriptPair, ChapterLedger, false, SemanticFlow,
        "面向查阅的实操手册", "Practical handbooks for repeated lookup"),
    row!("procedure-card", "流程分卡", "Procedure Cards", TeachingPractice, CenteredGate, MagazineFlow, SectionBadge, AdjacentCards, InsetCards, FlowList, false, SemanticFlow,
        "已有编号步骤与正文说明", "Procedural texts with authored steps"),
    row!("lesson-sidebar", "讲义侧注", "Lesson Sidebar", TeachingPractice, EyebrowRail, ScholarlyWide, EssayMinimal, FullMeasure, HangingCue, CompactReferences, false, SemanticFlow,
        "主讲解旁有已有辅助栏", "Lecture notes with genuine supporting blocks"),

    // ScholarReference: deliberately authored design candidates. Visual evidence is external.
    row!("article-abstract", "论文摘要", "Article Abstract", ScholarReference, SectionRule, MagazineFlow, EssayMinimal, AlternatingEdges, ScriptPair, RuleSeparated, false, SemanticFlow,
        "已含摘要或分段论证的学术稿", "Articles with authored abstracts or arguments"),
    row!("layered-outline", "分级论纲", "Layered Outline", ScholarReference, CaptionDeck, ScholarlyWide, DeepOutline, CaptionRail, InsetCards, NumberedBox, false, SemanticFlow,
        "多层标题的专著", "Monographs with deep heading hierarchies"),
    row!("evidence-plates", "证据图版", "Evidence Plates", ScholarReference, QuietFolio, NarrowLyric, ExerciseCards, AdjacentCards, HangingCue, ReferenceGrid, false, SemanticFlow,
        "有图表题注和引证的学术稿", "Studies containing captioned figures and citations"),
    row!("margin-index", "注释检索", "Note Reference", ScholarReference, CenteredGate, AnnotationRail, RunningSection, FullMeasure, CompactExchange, MarginPair, false, InlineNotes,
        "真实注释或书末索引的长书", "Long texts with real notes or an author index"),
    row!("scholarly-reader", "学者读本", "Scholarly Reader", ScholarReference, EyebrowRail, IllustrationWide, LedgerRules, ChapterLead, SceneSpacing, ChapterLedger, false, SemanticFlow,
        "连续长论述且附有注释", "Long-form scholarship with references"),
    row!("compact-reference", "紧凑参考", "Compact Reference", ScholarReference, TextPanel, BookStandard, CaptionStack, InsetFigure, BorderedTranscript, FlowList, false, SemanticFlow,
        "术语条目、短标题及有序注释", "Reference works with terms, short heads and notes"),

    // MagazineAtlas: deliberately authored design candidates. Visual evidence is external.
    row!("fullbleed-proof", "宽幅图页", "Wide Picture Page", MagazineAtlas, CaptionDeck, IllustrationWide, CaptionStack, AdjacentCards, CompactExchange, CompactReferences, true, StackedCaptions,
        "全幅视觉原稿；回流版按可用宽度", "Full-width artwork; reflow uses available page width"),
    row!("editorial-spread", "杂志分栏", "Editorial Columns", MagazineAtlas, QuietFolio, BookStandard, SectionBadge, FullMeasure, SceneSpacing, RuleSeparated, true, StackedCaptions,
        "长文和有题注插图；窄屏回到顺序单栏", "Magazine stories with figures; narrow view stacks in order"),
    row!("gallery-cards", "展页卡册", "Gallery Leaves", MagazineAtlas, CenteredGate, DigestCompact, EssayMinimal, ChapterLead, BorderedTranscript, NumberedBox, true, StackedCaptions,
        "已有相邻图版和逐图题注", "Adjacent plates with individual captions"),
    row!("travel-itinerary", "行记途程", "Travel Notebook", MagazineAtlas, EyebrowRail, MagazineFlow, DeepOutline, InsetFigure, PlainIndent, ReferenceGrid, true, StackedCaptions,
        "按原稿路径组织的图记", "Travel writing arranged in the authored sequence"),
    row!("specimen-catalog", "标本图录", "Specimen Catalog", MagazineAtlas, TextPanel, ScholarlyWide, ExerciseCards, AnchoredInFlow, ScriptPair, MarginPair, true, StackedCaptions,
        "图文短条目与编号说明", "Short illustrated descriptions and labels"),
    row!("photographic-essay", "摄影叙事", "Photographic Essay", MagazineAtlas, SplitLead, NarrowLyric, RunningSection, AlternatingEdges, InsetCards, ChapterLedger, true, StackedCaptions,
        "图片与短正文组成的作品", "Photo essays with short accompanying prose"),
];

/// Lookup accepts only stable exact IDs; it never resolves an unknown design silently.
pub fn premium_profile(id: &str) -> Option<&'static PremiumProfile> {
    PREMIUM_PROFILES.iter().find(|profile| profile.id == id)
}

impl PremiumProfile {
    /// Recommended 35-font catalog IDs: `(body, heading, optional_accent_or_mono)`.
    /// Falls back cleanly to system fonts when a family is not yet staged locally.
    pub fn recommended_font_ids(&self) -> (&'static str, &'static str, Option<&'static str>) {
        match self.family {
            PremiumFamily::Literary => ("noto-serif-cjk-sc", "source-serif-4", Some("eb-garamond")),
            PremiumFamily::Genre => match self.id {
                "wuxia-scroll" | "crest-saga" => ("noto-serif-cjk-sc", "ma-shan-zheng", Some("zhuque-fangsong")),
                "ribbon-romance" => ("lxgw-wenkai", "noto-serif-cjk-sc", Some("smiley-sans")),
                "interface-rail" => ("noto-sans-cjk-sc", "inter", Some("jetbrains-mono")),
                _ => ("noto-serif-cjk-sc", "smiley-sans", Some("lxgw-marker-gothic")),
            },
            PremiumFamily::IllustratedNarrative => ("lxgw-wenkai", "noto-serif-cjk-sc", Some("newsreader")),
            PremiumFamily::EssayMemoir => ("lxgw-wenkai", "source-serif-4", Some("libre-baskerville")),
            PremiumFamily::TeachingPractice => ("noto-sans-cjk-sc", "inter", Some("fira-code")),
            PremiumFamily::ScholarReference => ("noto-serif-cjk-sc", "source-serif-4", Some("eb-garamond")),
            PremiumFamily::MagazineAtlas => ("noto-sans-cjk-sc", "newsreader", Some("cinzel")),
        }
    }
}

/// Optional recommendation boundary. An external recommender may choose a profile,
/// but cannot supply CSS, copy, assets, routing, or implicit permission to export.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PremiumProfileChoice {
    pub schema_version: u16,
    pub profile_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PremiumProfileChoiceError {
    #[error("unsupported premium profile choice version")]
    Version,
    #[error("unknown premium profile")]
    Unknown,
}

impl PremiumProfileChoice {
    pub fn resolve(&self) -> Result<&'static PremiumProfile, PremiumProfileChoiceError> {
        if self.schema_version != PREMIUM_PROFILE_SCHEMA { return Err(PremiumProfileChoiceError::Version); }
        premium_profile(&self.profile_id).ok_or(PremiumProfileChoiceError::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_catalog_has_42_reviewable_profiles_but_no_accepted_claim() {
        let mut ids = std::collections::BTreeSet::new();
        for (index, profile) in PREMIUM_PROFILES.iter().enumerate() {
            assert!(ids.insert(profile.id) && profile.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert!(!profile.name_zh.trim().is_empty() && !profile.name_en.trim().is_empty());
            assert_eq!(profile.status, PremiumProfileStatus::Candidate);
            assert_eq!(profile.print_fallback, PrintFallback::StandardPrint);
            assert_eq!(premium_profile(profile.id), Some(profile));
            for other in &PREMIUM_PROFILES[index + 1..] {
                assert!(profile.layout.axis_distance(other.layout) >= 3, "{} vs {}", profile.id, other.id);
                assert!(profile.layout.body != other.layout.body || profile.layout.dialogue != other.layout.dialogue
                    || profile.layout.notes != other.layout.notes, "{} vs {}", profile.id, other.id);
            }
        }
        assert_eq!(ids.len(), 42);
        for family in [
            PremiumFamily::Literary, PremiumFamily::Genre, PremiumFamily::IllustratedNarrative,
            PremiumFamily::EssayMemoir, PremiumFamily::TeachingPractice,
            PremiumFamily::ScholarReference, PremiumFamily::MagazineAtlas,
        ] {
            assert_eq!(PREMIUM_PROFILES.iter().filter(|row| row.family == family).count(), 6);
        }
        assert_eq!(PremiumProfileChoice { schema_version: 1, profile_id: "folio-quiet".into() }.resolve().unwrap().id, "folio-quiet");
        assert_eq!(PremiumProfileChoice { schema_version: 2, profile_id: "folio-quiet".into() }.resolve(),
            Err(PremiumProfileChoiceError::Version));
        assert_eq!(PremiumProfileChoice { schema_version: 1, profile_id: "unknown".into() }.resolve(),
            Err(PremiumProfileChoiceError::Unknown));
    }

    #[test]
    fn candidate_profile_lookup_is_separate_from_legacy_and_new_fields_are_rejected() {
        use crate::{resolve_bundle, Category, TemplateDef};
        use serde::de::value::{Error, MapDeserializer};
        assert_eq!(TemplateDef::all().len(), 40);
        for legacy in TemplateDef::all() {
            assert_eq!(resolve_bundle(Some(legacy.id), Category::Novel), legacy.bundle());
        }
        for profile in &PREMIUM_PROFILES {
            assert!(TemplateDef::parse(profile.id).is_none());
            assert_eq!(resolve_bundle(Some(profile.id), Category::Novel), Category::Novel.bundle());
        }
        assert_eq!(resolve_bundle(None, Category::Poetry), Category::Poetry.bundle());
        for injected in ["raw_css", "assets", "copy", "approved", "effect", "format", "render"] {
            let input = [(injected, "#untrusted")].into_iter();
            let error = PremiumProfileChoice::deserialize(MapDeserializer::<_, Error>::new(input)).unwrap_err();
            assert!(error.to_string().contains("unknown field"), "unexpected field handling: {error}");
        }
    }

    #[test]
    fn recommended_fonts_exist_in_catalog() {
        let catalog = include_str!("../../../tools/font-registry/catalog.json");
        let has_id = |id: &str| catalog.contains(&format!("\"id\": \"{id}\""));
        for p in &PREMIUM_PROFILES {
            let (body, heading, extra) = p.recommended_font_ids();
            assert!(has_id(body), "{}: unknown body font {body}", p.id);
            assert!(has_id(heading), "{}: unknown heading font {heading}", p.id);
            if let Some(ex) = extra {
                assert!(has_id(ex), "{}: unknown extra font {ex}", p.id);
            }
        }
    }
}

