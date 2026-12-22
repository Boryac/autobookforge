//! Bound explicit local speaker roles to SSML script hints; never synthesize audio.
use std::path::{Path, PathBuf};
use abf_export::{NarrationVoice, SsmlChapter};
use crate::authoring_io::{self as io, Result};

fn local(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_)))
    {
        return Err("SSML voice plan requires an ordinary local drive path".into());
    }
    Ok(path)
}

pub(crate) fn prepare(input: &Path, plan: &Path, out: &Path, language: Option<&str>)
    -> Result<(PathBuf, Vec<SsmlChapter>)>
{
    let input=io::input(&local(input)?)?;
    let plan=io::input(&local(plan)?)?;
    let out=local(out)?;
    let leaf=out.file_name().and_then(|n| n.to_str()).filter(|n| io::safe_part(n))
        .ok_or("SSML voices require a new local directory name")?;
    let parent=out.parent().ok_or("SSML voice output needs an existing local parent")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("SSML voice output needs an ordinary local parent".into());
    }
    let out=parent.canonicalize()?.join(leaf);
    match std::fs::symlink_metadata(&out) {
        Ok(_)=>return Err("SSML output already exists; refusing overwrite".into()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
        Err(e)=>return Err(e.into()),
    }
    if !input.extension().and_then(|e|e.to_str()).is_some_and(|e|
        ["txt","text","md","markdown"].iter().any(|kind|e.eq_ignore_ascii_case(kind)))
    {
        return Err("--voice-plan accepts explicitly selected local UTF-8 Markdown or TXT only".into());
    }
    let bytes=io::bounded(&input,1024*1024)?;
    let original=std::str::from_utf8(&bytes).map_err(|_|"SSML voice roles require original UTF-8 source")?;
    let text=original.strip_prefix('\u{feff}').unwrap_or(original);
    let chosen:abf_export::ssml::SsmlVoicePlan=serde_json::from_slice(&io::bounded(&plan,128*1024)?)
        .map_err(|_|"invalid SSML voice JSON: use schema_version, manuscript_blake3, speaker_cues and voices")?;
    if chosen.schema_version!=1 || chosen.speaker_cues!="speech_only"
        || !(1..=128).contains(&chosen.voices.len())
        || chosen.manuscript_blake3!=abf_ir::content_fingerprint(&bytes)
    {
        return Err("invalid or stale voice plan; use exact digest and explicitly set speaker_cues to speech_only".into());
    }
    let stem=input.file_stem().and_then(|n| n.to_str()).ok_or("invalid source filename")?;
    let (book,_)=abf_ingest::structure::reconstruct(text,stem);
    if book.chapters.is_empty() || book.chapters.len()>1024 || book.total_blocks()>20000 {
        return Err("voice manuscript contains unsupported structure or size".into());
    }
    let counts=abf_export::ssml::structured_speaker_counts(&book);
    let mut voices=Vec::with_capacity(chosen.voices.len());
    for (index,pick) in chosen.voices.into_iter().enumerate() {
        if pick.expected_occurrences==0 || counts.get(pick.speaker.as_str())!=Some(&pick.expected_occurrences) {
            return Err(format!("voice entry {index} does not match its expected structured dialogue count").into());
        }
        voices.push(NarrationVoice{speaker:pick.speaker,voice:pick.voice});
    }
    let scripts=abf_export::render_ssml_chapters_with_hints(&book,language,&[],&voices)
        .map_err(|_|"voice plan has invalid voice identifier, duplicate speaker, or ambiguous source structure")?;
    Ok((out,scripts))
}

