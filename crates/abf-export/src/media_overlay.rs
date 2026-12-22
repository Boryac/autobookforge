//! Explicit local EPUB Media Overlays (W3C EPUB 3.3). No speech synthesis or
//! external audio URLs. The supported audio subset is complete MPEG Layer III frames.

use crate::{ExportError, RenderedDoc};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Caller-supplied, authorized MP3 and its measured playable duration.
/// The declared duration is also bounded by the duration of its MPEG frames.
#[derive(Debug, Clone, Copy)]
pub struct NarrationTrack<'a> {
    pub mp3: &'a [u8],
    pub duration_ms: u64,
}

/// One non-overlapping reading-order interval for an original Book block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NarrationClip {
    pub chapter: usize,
    pub block: usize,
    pub track: usize,
    pub begin_ms: u64,
    pub end_ms: u64,
}

pub(crate) fn block_anchor(chapter: usize, block: usize) -> String {
    format!("abf-media-c{chapter}-b{block}")
}

fn metadata_error(message: impl Into<String>) -> ExportError { ExportError::Layout(message.into()) }

/// Recognize the bounded subset of complete MPEG-1/2/2.5 Layer III frames. It
/// does not decode speech; encoder delay/padding is accounted for by the
/// caller's separately measured playable duration.
fn frame_duration_ms(mut data: &[u8]) -> Option<u64> {
    if data.starts_with(b"ID3") {
        let header = data.get(..10)?;
        if !matches!(header[3], 2..=4) || !header[6..10].iter().all(|b| *b < 128) { return None; }
        let size = header[6..10].iter().fold(0usize, |sum, b| (sum << 7) | *b as usize);
        let footer = if header[3] == 4 && header[5] & 0x10 != 0 { 10 } else { 0 };
        data = data.get(size + 10 + footer..)?;
    }
    if data.len() >= 128 && data[data.len()-128..].starts_with(b"TAG") {
        data = &data[..data.len()-128];
    }
    let mut nanos = 0u64;
    while !data.is_empty() {
        let h = data.get(..4)?;
        if h[0] != 0xff || h[1] & 0xe0 != 0xe0 || (h[1] >> 1) & 3 != 1 { return None; }
        let version = (h[1] >> 3) & 3;
        let rate_div = match version { 3 => 1, 2 => 2, 0 => 4, _ => return None };
        let rate = [44100u64, 48000, 32000].get(((h[2] >> 2) & 3) as usize)? / rate_div;
        let bitrate = (h[2] >> 4) as usize;
        if !(1..=14).contains(&bitrate) { return None; }
        let bitrate = if version == 3 {
            [0u64, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bitrate]
        } else {
            [0u64, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bitrate]
        };
        let coefficient = if version == 3 { 144 } else { 72 };
        let frame_bytes = coefficient * bitrate * 1000 / rate + u64::from((h[2] >> 1) & 1);
        if frame_bytes < 4 { return None; }
        data = data.get(frame_bytes as usize..)?;
        nanos = nanos.checked_add(if version == 3 { 1152 } else { 576 } * 1_000_000_000 / rate)?;
    }
    (nanos > 0).then_some(nanos / 1_000_000)
}

fn clock(ms: u64) -> String {
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub(crate) struct OverlayDocument {
    chapter: usize,
    duration: u64,
    pub path: String,
    pub content: String,
}

pub(crate) struct PreparedOverlay<'a> {
    pub smil: Vec<OverlayDocument>,
    pub audio: Vec<(String, &'a [u8])>,
}

fn audio_path(track: usize) -> String { format!("audio/track-{track:03}.mp3") }

impl<'a> PreparedOverlay<'a> {
    pub fn compile(
        docs: &[RenderedDoc],
        tracks: &[NarrationTrack<'a>],
        clips: &[NarrationClip],
    ) -> Result<Self, ExportError> {
        if tracks.is_empty() || tracks.len() > 256 || clips.is_empty() || clips.len() > 10_000 {
            return Err(metadata_error("需要 1–256 条音轨和 1–10000 条同步片段"));
        }
        let mut bytes = 0usize;
        let mut audio = Vec::new();
        for (i, track) in tracks.iter().enumerate() {
            bytes += track.mp3.len().min(128 * 1024 * 1024);
            if bytes > 128 * 1024 * 1024 || track.mp3.len() > 32 * 1024 * 1024
                || track.duration_ms == 0 || frame_duration_ms(track.mp3).map_or(true, |bound| track.duration_ms > bound)
            {
                return Err(metadata_error(format!("音轨 {i} 的 MP3 格式、大小或时长无效")));
            }
            audio.push((audio_path(i), track.mp3));
        }

        let mut last = None;
        let mut previous_end = vec![None; tracks.len()];
        let mut groups: BTreeMap<usize, Vec<&NarrationClip>> = BTreeMap::new();
        for clip in clips {
            let position = (clip.chapter, clip.block);
            let Some(doc) = docs.get(clip.chapter) else { return Err(metadata_error("同步片段章节不存在")); };
            let Some(track) = tracks.get(clip.track) else { return Err(metadata_error("同步片段音轨不存在")); };
            if last.is_some_and(|prev| prev >= position) {
                return Err(metadata_error("同步片段必须严格遵循正文顺序，且每块只能同步一次"));
            }
            if !doc.content.contains(&format!("id=\"{}\"", block_anchor(clip.chapter, clip.block))) {
                return Err(metadata_error(format!("同步片段目标不是可见正文块：{}:{}", clip.chapter, clip.block)));
            }
            if clip.begin_ms >= clip.end_ms || clip.end_ms > track.duration_ms
                || previous_end[clip.track].is_some_and(|end| clip.begin_ms < end)
            {
                return Err(metadata_error("同步片段区间无效、超出音轨或者重叠"));
            }
            last = Some(position);
            previous_end[clip.track] = Some(clip.end_ms);
            groups.entry(clip.chapter).or_default().push(clip);
        }
        if previous_end.into_iter().any(|item| item.is_none()) {
            return Err(metadata_error("未引用的音轨不会写入：请只传入同步片段用到的轨道"));
        }

        let smil = groups.into_iter().map(|(chapter, entries)| {
            let chapter_path = &docs[chapter].path;
            let path = format!("overlay/chapter-{chapter:03}.smil");
            let mut content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><smil xmlns="http://www.w3.org/ns/SMIL" xmlns:epub="http://www.idpf.org/2007/ops" version="3.0"><body><seq epub:textref="../{chapter_path}" epub:type="chapter">"#);
            let mut duration = 0;
            for (i, clip) in entries.iter().enumerate() {
                let anchor = block_anchor(clip.chapter, clip.block);
                let audio_path = audio_path(clip.track);
                let (begin, end) = (clock(clip.begin_ms), clock(clip.end_ms));
                duration += clip.end_ms - clip.begin_ms;
                writeln!(content, r#"<par id="par-{i}"><text src="../{chapter_path}#{anchor}"/><audio src="../{audio_path}" clipBegin="{begin}" clipEnd="{end}"/></par>"#).unwrap();
            }
            content.push_str("</seq></body></smil>\n");
            OverlayDocument { chapter, duration, path, content }
        }).collect();
        Ok(Self { smil, audio })
    }

    pub fn item_attribute(&self, path: &str) -> String {
        let Some(chapter) = path.strip_prefix("text/chapter-").and_then(|p| p.strip_suffix(".xhtml")).and_then(|p| p.parse::<usize>().ok()) else { return String::new(); };
        if self.smil.iter().any(|doc| doc.chapter == chapter) {
            format!(" media-overlay=\"mo-{chapter}\"")
        } else { String::new() }
    }

    pub fn manifest(&self) -> String {
        let mut out = String::new();
        for smil in &self.smil {
            writeln!(out, "    <item id=\"mo-{}\" href=\"{}\" media-type=\"application/smil+xml\"/>", smil.chapter, smil.path).unwrap();
        }
        for (i, (name, _)) in self.audio.iter().enumerate() {
            writeln!(out, "    <item id=\"audio-{i}\" href=\"{name}\" media-type=\"audio/mpeg\"/>").unwrap();
        }
        out
    }

    pub fn metadata(&self) -> String {
        let duration = self.smil.iter().map(|d| d.duration).sum();
        let mut out = format!("    <meta property=\"media:duration\">{}</meta>\n", clock(duration));
        for smil in &self.smil {
            writeln!(out, "    <meta property=\"media:duration\" refines=\"#mo-{}\">{}</meta>", smil.chapter, clock(smil.duration)).unwrap();
        }
        out
    }
}


/// A standalone, manuscript-derived text track for one supplied MP3.
/// It is not a transcription, a caption-quality certification, or audio data.
#[derive(Debug, PartialEq, Eq)]
pub struct NarrationTranscript {
    pub cues: usize,
    pub audio_blake3: String,
    pub webvtt: String,
}

fn vtt_clock(ms: u64) -> String {
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn render_narration_webvtt(
    book: &abf_ir::Book, tracks: &[NarrationTrack<'_>], clips: &[NarrationClip], selected: usize,
) -> Result<NarrationTranscript, ExportError> {
    let selected_track = tracks.get(selected).ok_or_else(|| metadata_error("requested text-track index is absent"))?;
    // Bound work before rendering visible-target anchors, even for direct library use.
    let mut remaining: usize = 4 * 1024 * 1024;
    let mut blocks = 0usize;
    if book.chapters.len() > 1024 || tracks.len() > 256 || clips.len() > 10_000 {
        return Err(metadata_error("narration text-track input exceeds limits"));
    }
    for chapter in &book.chapters {
        remaining = remaining.checked_sub(chapter.title.len()).ok_or_else(|| metadata_error("manuscript exceeds text-track limit"))?;
        if chapter.blocks.len() > 65_536 - blocks {
            return Err(metadata_error("manuscript exceeds text-track block limit"));
        }
        blocks += chapter.blocks.len();
        for block in &chapter.blocks {
            remaining = remaining.checked_sub(block.text.len()).ok_or_else(|| metadata_error("manuscript exceeds text-track limit"))?;
        }
    }
    let docs = crate::html::render_chapters_with_media_anchors(
        book, &abf_layout::LayoutSettings::default(), "abf", "und",
    );
    // Exactly the same ordered visible-target and MP3-frame checks as the native EPUB overlay.
    PreparedOverlay::compile(&docs, tracks, clips)?;
    let mut webvtt = String::from("WEBVTT\n\n");
    let mut cues = 0;
    let mut cue_bytes = 0usize;
    for clip in clips.iter().filter(|c| c.track == selected) {
        let text = &book.chapters.get(clip.chapter).and_then(|chapter| chapter.blocks.get(clip.block))
            .ok_or_else(|| metadata_error("text-track target block is missing"))?.text;
        if text.len() > 8192 || text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
            return Err(metadata_error("narration cue is too long or contains control characters"));
        }
        let literal = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if literal.is_empty() {
            return Err(metadata_error("narration cue has no printable text"));
        }
        let literal = literal.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        cue_bytes += literal.len();
        if cue_bytes > 4 * 1024 * 1024 {
            return Err(metadata_error("narration cue payloads exceed 4 MiB"));
        }
        writeln!(webvtt, "{}\n{} --> {}\n{}\n",
            block_anchor(clip.chapter, clip.block), vtt_clock(clip.begin_ms), vtt_clock(clip.end_ms), literal,
        ).unwrap();
        cues += 1;
    }
    Ok(NarrationTranscript { cues, audio_blake3: abf_ir::content_fingerprint(selected_track.mp3), webvtt })
}
