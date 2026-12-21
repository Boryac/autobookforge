//! 本地有声书分章 SSML 1.1 脚本。只导出文本，不连接语音服务或生成音频。

use abf_ir::{Block, BlockKind, Book};
use std::collections::{BTreeMap, BTreeSet};

/// 一章的语音脚本。章节 ID 只用于关联书稿，不直接作为输出文件名。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsmlChapter {
    pub chapter_id: String,
    pub title: String,
    pub document: String,
}

fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 Char production; replace prohibited characters without joining words.
            '\t' | '\n' | '\r' | '\u{0020}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}' => out.push(c),
            _ => out.push('\u{fffd}'),
        }
    }
    out
}

fn usable_language_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    (2..=8).contains(&primary.len())
        && primary.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| {
            (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// A declared synthesis hint. Backend support for a specific voice or IPA
/// alphabet is not inferred; this only emits standard SSML.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum PronunciationValue {
    Alias(String),
    Ipa(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PronunciationOverride {
    pub chapter_id: String,
    /// Zero-based block index in that exact chapter.
    pub block: usize,
    /// UTF-8 byte offsets in the original untrimmed block text.
    pub start_byte: usize,
    pub end_byte: usize,
    /// Required original text at this exact range; stale annotations fail closed.
    pub expected: String,
    pub pronunciation: PronunciationValue,
}

/// Strict author plan for exact plain-prose pronunciation overrides.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SsmlPronunciationPlan {
    pub schema_version: u8,
    pub manuscript_blake3: String,
    pub hints: Vec<PronunciationOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrationVoice {
    /// Exact prefix of a structured Dialogue block, e.g. 甲 in「甲：你好」.
    pub speaker: String,
    /// A downstream voice identifier; this does not create or retrieve a voice.
    pub voice: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SsmlHintError {
    #[error("too many SSML pronunciation or voice hints")]
    TooManyHints,
    #[error("missing or duplicate manuscript chapter ID: {0}")]
    AmbiguousChapter(String),
    #[error("unknown manuscript chapter ID: {0}")]
    UnknownChapter(String),
    #[error("invalid, stale or overlapping pronunciation range in {chapter_id} block {block}")]
    InvalidRange { chapter_id: String, block: usize },
    #[error("invalid pronunciation in {chapter_id} block {block}")]
    InvalidPronunciation { chapter_id: String, block: usize },
    #[error("invalid or duplicate speaker voice assignment: {0}")]
    InvalidVoice(String),
    #[error("speaker does not occur in structured dialogue: {0}")]
    UnknownSpeaker(String),
}

fn visible_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

fn trimmed_range(text: &str, from: usize) -> (usize, usize) {
    let rest = &text[from..];
    let leading = rest.trim_start();
    let start = from + rest.len() - leading.len();
    (start, start + leading.trim_end().len())
}

fn dialogue(text: &str) -> Option<(&str, usize, usize)> {
    let start = text.trim_start();
    let at = start.find([':', '：'])?;
    let speaker = start[..at].trim();
    let after_separator = start[at..].chars().next()?.len_utf8();
    let (from, to) = trimmed_range(text, text.len() - start.len() + at + after_separator);
    if visible_text(speaker, 32) && from < to { Some((speaker, from, to)) } else { None }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SsmlVoicePlan {
    pub schema_version: u8,
    pub manuscript_blake3: String,
    pub speaker_cues: String,
    pub voices: Vec<SelectedVoice>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectedVoice {
    pub speaker: String,
    pub voice: String,
    pub expected_occurrences: usize,
}

/// Count exact authored roles using the same structured cues as the SSML writer.
pub fn structured_speaker_counts(book: &Book) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for block in book.chapters.iter().flat_map(|chapter| &chapter.blocks) {
        if block.kind == BlockKind::Dialogue {
            if let Some((speaker, _, _)) = dialogue(&block.text) {
                *counts.entry(speaker).or_default() += 1;
            }
        }
    }
    counts
}

fn voice_name(voice: &str) -> bool {
    voice.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric) && voice.len() <= 64
        && voice.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn ipa(text: &str) -> bool {
    visible_text(text, 128) && text.chars().all(|c| matches!(
        c, 'a'..='z' | 'A'..='Z' | ' ' | '.' | '\u{00c0}'..='\u{036f}' | '\u{1d00}'..='\u{1dff}'
    ))
}

/// An optional deterministic edition with explicit text ranges and logical
/// speaker roles. No network requests, audio output or voice creation occur.
/// Verse and separators keep original SSML behaviour; aliases are not inferred.
pub fn render_ssml_chapters_with_hints(
    book: &Book,
    language: Option<&str>,
    pronunciations: &[PronunciationOverride],
    voices: &[NarrationVoice],
) -> Result<Vec<SsmlChapter>, SsmlHintError> {
    if pronunciations.is_empty() && voices.is_empty() { return Ok(render_ssml_chapters(book, language)); }
    if pronunciations.len() > 2048 || voices.len() > 128 { return Err(SsmlHintError::TooManyHints); }

    let mut chapters = BTreeMap::new();
    let mut known_speakers = BTreeSet::new();
    for (ci, ch) in book.chapters.iter().enumerate() {
        if ch.id.trim().is_empty() || chapters.insert(ch.id.as_str(), ci).is_some() {
            return Err(SsmlHintError::AmbiguousChapter(ch.id.clone()));
        }
        for block in &ch.blocks {
            if block.kind == BlockKind::Dialogue {
                if let Some((speaker, _, _)) = dialogue(&block.text) {
                    known_speakers.insert(speaker);
                }
            }
        }
    }
    let mut voices_by_speaker = BTreeMap::new();
    for role in voices {
        if !known_speakers.contains(role.speaker.as_str()) {
            return Err(SsmlHintError::UnknownSpeaker(role.speaker.clone()));
        }
        if !voice_name(&role.voice) || voices_by_speaker.insert(role.speaker.as_str(), role.voice.as_str()).is_some() {
            return Err(SsmlHintError::InvalidVoice(role.speaker.clone()));
        }
    }
    let selected_speech = |text: &str, kind| {
        let parsed = if kind == BlockKind::Dialogue { dialogue(text) } else { None };
        if let Some((name, start, end)) = parsed {
            if let Some(voice) = voices_by_speaker.get(name) {
                return (start, end, Some(*voice));
            }
        }
        let (start, end) = trimmed_range(text, 0);
        (start, end, None)
    };
    let mut by_block: BTreeMap<(usize, usize), Vec<&PronunciationOverride>> = BTreeMap::new();
    for p in pronunciations {
        let chapter = chapters.get(p.chapter_id.as_str()).copied()
            .ok_or_else(|| SsmlHintError::UnknownChapter(p.chapter_id.clone()))?;
        let invalid_range = || SsmlHintError::InvalidRange { chapter_id: p.chapter_id.clone(), block: p.block };
        let block = book.chapters[chapter].blocks.get(p.block).ok_or_else(&invalid_range)?;
        let (start, end, _) = selected_speech(&block.text, block.kind);
        if matches!(block.kind, BlockKind::Verse | BlockKind::Separator)
            || p.start_byte >= p.end_byte || p.start_byte < start || p.end_byte > end
            || !visible_text(&p.expected, 128)
            || block.text.get(p.start_byte..p.end_byte) != Some(p.expected.as_str())
        {
            return Err(invalid_range());
        }
        let valid = match &p.pronunciation {
            PronunciationValue::Alias(alias) => visible_text(alias, 256),
            PronunciationValue::Ipa(phonemes) => ipa(phonemes),
        };
        if !valid {
            return Err(SsmlHintError::InvalidPronunciation { chapter_id: p.chapter_id.clone(), block: p.block });
        }
        by_block.entry((chapter, p.block)).or_default().push(p);
    }
    for hits in by_block.values_mut() {
        hits.sort_by_key(|hint| hint.start_byte);
        for pair in hits.windows(2) {
            if pair[0].end_byte > pair[1].start_byte {
                return Err(SsmlHintError::InvalidRange { chapter_id: pair[1].chapter_id.clone(), block: pair[1].block });
            }
        }
    }

    Ok(render_chapters(book, language, |ci, bi, block| {
        let (mut cursor, end, voice) = selected_speech(&block.text, block.kind);
        let replacements = by_block.get(&(ci, bi));
        if voice.is_none() && replacements.is_none() { return None; }
        let mut out = String::new();
        if let Some(name) = voice {
            out.push_str(&format!("<voice name=\"{}\">", xml_text(name)));
        }
        for hint in replacements.into_iter().flatten() {
            out.push_str(&xml_text(&block.text[cursor..hint.start_byte]));
            let original = xml_text(&block.text[hint.start_byte..hint.end_byte]);
            match &hint.pronunciation {
                PronunciationValue::Alias(alias) => {
                    out.push_str(&format!("<sub alias=\"{}\">{original}</sub>", xml_text(alias)));
                }
                PronunciationValue::Ipa(phonemes) => {
                    out.push_str(&format!("<phoneme alphabet=\"ipa\" ph=\"{}\">{original}</phoneme>", xml_text(phonemes)));
                }
            }
            cursor = hint.end_byte;
        }
        out.push_str(&xml_text(&block.text[cursor..end]));
        if voice.is_some() { out.push_str("</voice>"); }
        Some(out)
    }))
}

/// Versioned local CLI import contract; rejects ambiguous and mixed hint modes.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SsmlPacingPlan {
    pub schema_version: u16,
    pub manuscript_blake3: String,
    pub hints: Vec<SsmlPacingPlanHint>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SsmlPacingPlanHint {
    pub chapter_id: String,
    pub block: usize,
    /// Exact normalized block text, before any punctuation or XML escaping.
    pub expected: String,
    pub rate_percent: Option<u16>,
    pub pause_after_ms: Option<u16>,
}


/// Author-selected rate and/or pause attached to a complete original speech block.
/// A changed block cannot silently inherit the annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrationPacing {
    pub chapter_id: String,
    pub block: usize,
    pub block_blake3: String,
    pub rate_percent: Option<u16>,
    pub pause_after_ms: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SsmlPacingError {
    #[error("SSML pacing edition exceeds book or annotation limits")]
    Limit,
    #[error("SSML pacing edition requires unique, nonempty chapter IDs")]
    ChapterIds,
    #[error("SSML pacing entry {0} has an unknown, stale, duplicate or non-speech target")]
    Target(usize),
    #[error("SSML pacing entry {0} requires a rate of 70–130% or a pause of 50–2000 ms")]
    Values(usize),
}

/// Render local SSML with explicit block-level pacing. The only added syntax is
/// W3C SSML 1.1 prosody rate (a multiplier) and break time (milliseconds).
/// This does not combine settings from the separate role/phoneme hints API or
/// imply measured wall-clock speech duration, voice availability or audio output.
pub fn render_ssml_chapters_with_pacing(
    book: &Book,
    language: Option<&str>,
    pacing: &[NarrationPacing],
) -> Result<Vec<SsmlChapter>, SsmlPacingError> {
    const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
    if book.chapters.len() > 1024 || pacing.len() > 1024
        || language.is_some_and(|tag| tag.len() > 127)
        || book.meta.language.as_deref().is_some_and(|tag| tag.len() > 127)
    {
        return Err(SsmlPacingError::Limit);
    }
    let mut remaining = MAX_INPUT_BYTES;
    let mut block_count = 0usize;
    let mut chapters = BTreeMap::new();
    for (ci, chapter) in book.chapters.iter().enumerate() {
        if chapter.id.len() > 128 || chapter.title.len() > 4096
            || chapter.blocks.len() > 65_536 - block_count
        {
            return Err(SsmlPacingError::Limit);
        }
        if chapter.id.trim().is_empty() || chapters.insert(chapter.id.as_str(), ci).is_some() {
            return Err(SsmlPacingError::ChapterIds);
        }
        remaining = remaining.checked_sub(chapter.title.len()).ok_or(SsmlPacingError::Limit)?;
        block_count += chapter.blocks.len();
        for block in &chapter.blocks {
            remaining = remaining.checked_sub(block.text.len()).ok_or(SsmlPacingError::Limit)?;
        }
    }

    let mut accepted = BTreeMap::new();
    for (i, p) in pacing.iter().enumerate() {
        if (p.rate_percent.is_none() && p.pause_after_ms.is_none())
            || p.rate_percent.is_some_and(|r| !(70..=130).contains(&r))
            || p.pause_after_ms.is_some_and(|ms| !(50..=2000).contains(&ms))
        {
            return Err(SsmlPacingError::Values(i));
        }
        let ci = chapters.get(p.chapter_id.as_str()).copied().ok_or(SsmlPacingError::Target(i))?;
        let block = book.chapters[ci].blocks.get(p.block).ok_or(SsmlPacingError::Target(i))?;
        if !matches!(block.kind, BlockKind::Paragraph | BlockKind::Quote | BlockKind::Dialogue)
            || block.text.trim().is_empty()
            || p.block_blake3.len() != 64
            || p.block_blake3 != abf_ir::content_fingerprint(block.text.as_bytes())
            || accepted.insert((ci, p.block), p).is_some()
        {
            return Err(SsmlPacingError::Target(i));
        }
    }

    Ok(render_chapters(book, language, |ci, bi, block| {
        let p = accepted.get(&(ci, bi))?;
        let text = xml_text(block.text.trim());
        let mut spoken = if let Some(rate) = p.rate_percent {
            format!("<prosody rate=\"{rate}%\">{text}</prosody>")
        } else {
            text
        };
        if let Some(pause) = p.pause_after_ms {
            spoken.push_str(&format!("<break time=\"{pause}ms\"/>"));
        }
        Some(spoken)
    }))
}


/// 按书稿顺序输出独立的 SSML 章节。显式语言无效时尝试书稿语言，否则使用 zh-CN。
/// 正文中的标记原样作为文本播读，不会被解释成 SSML 或外部资源。
pub fn render_ssml_chapters(book: &Book, language: Option<&str>) -> Vec<SsmlChapter> {
    render_chapters(book, language, |_, _, _| None)
}

fn render_chapters(
    book: &Book,
    language: Option<&str>,
    mut hinted: impl FnMut(usize, usize, &Block) -> Option<String>,
) -> Vec<SsmlChapter> {
    let language = [language, book.meta.language.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|tag| usable_language_tag(tag))
        .unwrap_or("zh-CN");
    book.chapters
        .iter()
        .enumerate()
        .map(|(ci, chapter)| {
            let mut document = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<speak version=\"1.1\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"{language}\">\n"
            );
            let mut first_spoken = true;
            for (bi, block) in chapter.blocks.iter().enumerate() {
                if block.kind == BlockKind::Separator {
                    document.push_str("  <break strength=\"strong\"/>\n");
                    continue;
                }
                let text = block.text.trim();
                if text.is_empty() {
                    continue;
                }
                if first_spoken {
                    if !matches!(block.kind, BlockKind::Heading { .. })
                        && !chapter.title.trim().is_empty()
                    {
                        document.push_str(&format!("  <p>{}</p>\n", xml_text(chapter.title.trim())));
                    }
                    first_spoken = false;
                }
                if block.kind == BlockKind::Verse {
                    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
                    let verse = lines.map(xml_text).collect::<Vec<_>>().join("<break strength=\"medium\"/>");
                    document.push_str(&format!("  <p>{verse}</p>\n"));
                } else {
                    let spoken = hinted(ci, bi, block).unwrap_or_else(|| xml_text(text));
                    document.push_str(&format!("  <p>{spoken}</p>\n"));
                }
            }
            if first_spoken && !chapter.title.trim().is_empty() {
                document.push_str(&format!("  <p>{}</p>\n", xml_text(chapter.title.trim())));
            }
            document.push_str("</speak>\n");
            SsmlChapter {
                chapter_id: chapter.id.clone(),
                title: chapter.title.clone(),
                document,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    #[test]
    fn chapter_scripts_are_ordered_standalone_and_escape_markup() {
        let mut book = Book::new(BookMeta {
            language: Some("ja-JP".into()),
            ..BookMeta::default()
        });
        let mut first = Chapter::new("first", "前言");
        first.push(Block::paragraph("A & <voice>\"读者\"</voice>\0"));
        first.push(Block::verse(["第一行", "第二行"]));
        let mut second = Chapter::new("second", "后记");
        second.push(Block::heading(1, "后记"));
        second.push(Block::paragraph("只出现在第二章"));
        book.push(first);
        book.push(second);

        let chapters = render_ssml_chapters(&book, Some("bad\"tag"));
        assert_eq!(chapters[0].chapter_id, "first");
        assert_eq!(chapters[1].chapter_id, "second");
        assert!(chapters[0].document.contains("xml:lang=\"ja-JP\""));
        assert!(chapters[0].document.contains("A &amp; &lt;voice&gt;&quot;读者&quot;&lt;/voice&gt;�"));
        assert!(chapters[0].document.contains("第一行<break strength=\"medium\"/>第二行"));
        assert!(!chapters[0].document.contains("只出现在第二章"));
        assert_eq!(chapters[1].document.matches("<p>后记</p>").count(), 1);
        assert_eq!(chapters, render_ssml_chapters(&book, None));
    }


    fn pacing_fixture() -> (Book, NarrationPacing) {
        let mut book = Book::new(BookMeta { language: Some("zh-CN".into()), ..Default::default() });
        let mut first = Chapter::new("chapter-one", "前言");
        first.push(Block::paragraph("  旅人讲述 & <场景>。  "));
        first.push(Block::verse(["诗行一", "诗行二"]));
        let pacing = NarrationPacing {
            chapter_id: first.id.clone(), block: 0,
            block_blake3: abf_ir::content_fingerprint(first.blocks[0].text.as_bytes()),
            rate_percent: Some(85), pause_after_ms: Some(350),
        };
        let mut second = Chapter::new("chapter-two", "后记");
        second.push(Block::paragraph("终章照常。"));
        book.push(first);
        book.push(second);
        (book, pacing)
    }

    #[test]
    fn authored_pacing_is_source_bound_escaped_and_ordered() {
        let (book, pace) = pacing_fixture();
        let before = book.clone();
        let tracks = render_ssml_chapters_with_pacing(&book, None, &[pace]).unwrap();
        assert_eq!(tracks[0].chapter_id, "chapter-one");
        assert!(tracks[0].document.contains("<prosody rate=\"85%\">旅人讲述 &amp; &lt;场景&gt;。</prosody><break time=\"350ms\"/>"));
        assert!(tracks[0].document.contains("诗行一<break strength=\"medium\"/>诗行二"));
        assert_eq!(tracks[1], render_ssml_chapters(&book, None)[1]);
        assert_eq!(book, before);
        assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[]).unwrap(), render_ssml_chapters(&book, None));
    }

    #[test]
    fn paced_edition_rejects_invalid_duplicate_or_stale_parameters() {
        let (mut book, pace) = pacing_fixture();
        for invalid in [
            NarrationPacing { rate_percent: Some(131), ..pace.clone() },
            NarrationPacing { pause_after_ms: Some(49), ..pace.clone() },
            NarrationPacing { rate_percent: None, pause_after_ms: None, ..pace.clone() },
        ] {
            assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[invalid]), Err(SsmlPacingError::Values(0)));
        }
        for invalid in [
            NarrationPacing { block: 1, ..pace.clone() },
            NarrationPacing { chapter_id: "missing".into(), ..pace.clone() },
        ] {
            assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[invalid]), Err(SsmlPacingError::Target(0)));
        }
        assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[pace.clone(), pace.clone()]), Err(SsmlPacingError::Target(1)));
        book.chapters[0].blocks[0].text.push_str("添加");
        assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[pace]), Err(SsmlPacingError::Target(0)));
        book.chapters[1].blocks[0].text = "x".repeat(4 * 1024 * 1024 + 1);
        assert_eq!(render_ssml_chapters_with_pacing(&book, None, &[]), Err(SsmlPacingError::Limit));
    }

    #[test]
    #[ignore = "writes a synthetic SSML proof only to explicit fresh ABF_PACING_TEST_PROOF"]
    fn real_ssml_pacing_artifact() {
        use std::io::Write;
        let (book, pace) = pacing_fixture();
        let scripts = render_ssml_chapters_with_pacing(&book, None, &[pace]).unwrap();
        let path = std::env::var_os("ABF_PACING_TEST_PROOF").expect("choose a fresh fixture path");
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(path).unwrap();
        out.write_all(scripts[0].document.as_bytes()).unwrap();
    }


    fn speaker_fixture() -> (Book, PronunciationOverride) {
        let mut book = Book::default();
        let mut one = Chapter::new("scene-a", "前场");
        let speech = "\u{3000}甲：去重庆。接着念 Chongqing。";
        let start = speech.find("重庆").unwrap();
        one.push(Block::dialogue(speech));
        one.push(Block::paragraph("旁白 & 原样"));
        book.push(one);
        let mut two = Chapter::new("scene-b", "后场");
        two.push(Block::dialogue("乙：你好。"));
        book.push(two);
        (book, PronunciationOverride {
            chapter_id: "scene-a".into(), block: 0, start_byte: start,
            end_byte: start + "重庆".len(), expected: "重庆".into(),
            pronunciation: PronunciationValue::Ipa("ʈʂʰʊŋ˧˥ tɕʰiŋ˥˩".into()),
        })
    }

    #[test]
    fn explicit_polyphone_and_voice_hints_keep_chapter_order_and_escape_alias() {
        let (book, ipa) = speaker_fixture();
        let speech = &book.chapters[0].blocks[0].text;
        let offset = speech.find("Chongqing").unwrap();
        let mut alias = ipa.clone();
        alias.start_byte = offset;
        alias.end_byte = offset + "Chongqing".len();
        alias.expected = "Chongqing".into();
        alias.pronunciation = PronunciationValue::Alias("重 & <庆>".into());
        let voices = [NarrationVoice { speaker: "甲".into(), voice: "voice-reader_1".into() }];
        let hints = [alias, ipa];
        let out = render_ssml_chapters_with_hints(&book, None, &hints, &voices).unwrap();
        assert_eq!((&out[0].chapter_id[..], &out[1].chapter_id[..]), ("scene-a", "scene-b"));
        assert!(out[0].document.contains(r#"<p><voice name="voice-reader_1">去<phoneme alphabet="ipa" ph="ʈʂʰʊŋ˧˥ tɕʰiŋ˥˩">重庆</phoneme>"#));
        assert!(out[0].document.contains(r#"<sub alias="重 &amp; &lt;庆&gt;">Chongqing</sub>。</voice></p>"#));
        let narration = out[0].document.find("旁白 &amp; 原样").unwrap();
        assert!(out[0].document.find("</voice>").unwrap() < narration);
        assert!(!out[0].document.contains("甲："));
        assert!(!out[1].document.contains("<voice name"));
        assert!(out[1].document.contains("乙：你好。"));
        let default = render_ssml_chapters(&book, None);
        assert!(default[0].document.contains("甲：去重庆。") && !default[0].document.contains("<phoneme"));
        assert_eq!(render_ssml_chapters_with_hints(&book, None, &[], &[]).unwrap(), default);
    }

    #[test]
    fn rejects_unknown_duplicate_stale_and_conflicting_hints() {
        let (mut book, valid) = speaker_fixture();
        let role = NarrationVoice { speaker: "甲".into(), voice: "safe".into() };
        let run = |book: &Book, hints: &[PronunciationOverride], voices: &[NarrationVoice]| {
            render_ssml_chapters_with_hints(book, None, hints, voices)
        };
        assert!(matches!(run(&book, &[valid.clone(), valid.clone()], &[]), Err(SsmlHintError::InvalidRange { .. })));
        assert!(matches!(run(&book, &[], &[role.clone(), role.clone()]), Err(SsmlHintError::InvalidVoice(_))));
        assert!(matches!(run(&book, &[], &[NarrationVoice { speaker: "丙".into(), voice: "safe".into() }]), Err(SsmlHintError::UnknownSpeaker(_))));
        assert!(matches!(run(&book, &[], &[NarrationVoice { voice: "x\"><audio".into(), ..role.clone() }]), Err(SsmlHintError::InvalidVoice(_))));
        assert!(matches!(run(&book, &[PronunciationOverride { start_byte: valid.start_byte + 1, ..valid.clone() }], &[]), Err(SsmlHintError::InvalidRange { .. })));
        assert!(matches!(run(&book, &[PronunciationOverride { chapter_id: "missing".into(), ..valid.clone() }], &[]), Err(SsmlHintError::UnknownChapter(_))));
        book.chapters[0].blocks[0].text = book.chapters[0].blocks[0].text.replace("重庆", "广东");
        assert!(matches!(run(&book, &[valid], &[]), Err(SsmlHintError::InvalidRange { .. })));
        book.chapters[1].id = "scene-a".into();
        assert!(matches!(run(&book, &[], &[role]), Err(SsmlHintError::AmbiguousChapter(_))));
    }

    #[test]
    fn explicit_language_and_empty_chapters_are_handled() {
        let mut book = Book::default();
        assert!(render_ssml_chapters(&book, None).is_empty());
        book.push(Chapter::new("blank", "仅标题"));
        let explicit = render_ssml_chapters(&book, Some("en-GB"));
        assert!(explicit[0].document.contains("xml:lang=\"en-GB\""));
        assert!(explicit[0].document.contains("<p>仅标题</p>"));
        assert!(render_ssml_chapters(&book, Some("非语言代码"))[0].document.contains("xml:lang=\"zh-CN\""));
    }
}
