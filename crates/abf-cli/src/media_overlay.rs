//! Local supplied narration and timings only: no synthesis or network fetch.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use abf_export::{EpubExporter, NarrationClip, NarrationTrack};
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_TIMING: u64 = 1024 * 1024;
const MAX_TRACK: u64 = 32 * 1024 * 1024;
const MAX_TOTAL_AUDIO: u64 = 128 * 1024 * 1024;

#[derive(clap::Subcommand)]
pub(crate) enum Action {
    /// 只读列出供时间清单使用的零起始章和内容块编号。
    Map { input: PathBuf },
    /// 从明确选择的 MP3 时间轴和原文生成一条本地 WebVTT 文稿轨。
    Transcript {
        input: PathBuf,
        #[arg(long)]
        timing: PathBuf,
        #[arg(long)]
        track: usize,
        #[arg(long)]
        source_blake3: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// 用本地 MP3 和时间清单创建新的 Media Overlays EPUB。
    Build {
        input: PathBuf,
        #[arg(long)]
        timing: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        language: Option<String>,
    },
}

pub(crate) fn run(args: Action) -> Result<()> {
    let input = match &args {
        Action::Map { input } | Action::Build { input, .. } => checked_input(input)?,
        Action::Transcript { input, timing, track, source_blake3, out } =>
            return transcript(input, timing, *track, source_blake3, out),
    };
    if fs::metadata(&input)?.len() > 128 * 1024 * 1024 {
        return Err("manuscript exceeds 128 MiB".into());
    }
    let book = abf_ingest::ingest(&input)?.book;
    match args {
        Action::Transcript { .. } => unreachable!("transcript handled before legacy ingestion"),
        Action::Map { .. } => {
            let chapters: Vec<_> =
                book.chapters
                    .iter()
                    .enumerate()
                    .map(|(i, chapter)| {
                        let blocks: Vec<_> = chapter.blocks.iter().enumerate().map(|(j, block)| {
                    let preview: String = block.text.chars().take(100).collect();
                    json!({"block":j,"kind":format!("{:?}", block.kind),"preview":preview})
                }).collect();
                        json!({"chapter":i,"title":chapter.title,"blocks":blocks})
                    })
                    .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"schema_version":1,"base_index":0,"chapters":chapters})
                )?
            );
        }
        Action::Build {
            timing,
            out,
            language,
            ..
        } => {
            let destination = new_output(&out)?;
            let timing = checked_input(&timing)?;
            let (audio, clips) = load_timing(&timing)?;
            let tracks = as_tracks(&audio);
            let language = language
                .as_deref()
                .or(book.meta.language.as_deref())
                .unwrap_or("zh-CN");
            if language.is_empty()
                || language.len() > 64
                || !language
                    .split('-')
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()))
            {
                return Err("invalid language tag".into());
            }
            let settings = LayoutSettings::default();
            let style = StyleCompiler
                .compile(&DesignTokens::default_simple(), &settings)
                .map_err(|errors| format!("cannot compile default styles: {errors:?}"))?;
            let exporter = EpubExporter::new(style.css, style.body_class, settings, language);
            let parent = destination.parent().ok_or("missing output parent")?;
            let stage = Stage::new(parent)?;
            exporter.export_with_media_overlays(&book, None, &tracks, &clips, &stage.artifact())?;
            // Same-directory hard-link creation is atomic and never replaces an
            // existing destination. Do not downgrade to overwrite on failure.
            fs::hard_link(stage.artifact(), &destination)?;
            println!(
                "{}",
                json!({"schema_version":1,"epub":destination,"tracks":tracks.len(),"clips":clips.len()})
            );
        }
    }
    Ok(())
}

fn load_timing(timing: &Path) -> Result<(Vec<(Vec<u8>, u64)>, Vec<NarrationClip>)> {
    let raw: Value = serde_json::from_slice(&read(timing, MAX_TIMING)?)?;
    object(&raw, &["schema_version", "tracks", "clips"])?;
    if raw["schema_version"].as_u64() != Some(1) {
        return Err("unsupported timing schema_version".into());
    }
    let track_docs = array(&raw["tracks"], 256)?;
    let clip_docs = array(&raw["clips"], 10_000)?;
    let root = timing.parent().ok_or("missing timing directory")?;
    let mut paths = BTreeSet::new();
    let mut audio = Vec::new();
    let mut total = 0u64;
    for declared in track_docs {
        object(declared, &["path", "duration_ms"])?;
        let path = relative_mp3(
            root,
            declared["path"].as_str().ok_or("track path must be text")?,
        )?;
        if !paths.insert(path.clone()) {
            return Err("duplicate MP3 path".into());
        }
        let remaining = MAX_TOTAL_AUDIO.saturating_sub(total);
        let bytes = read(&path, MAX_TRACK.min(remaining))?;
        total += bytes.len() as u64;
        audio.push((bytes, whole(declared, "duration_ms")?));
    }
    let mut clips = Vec::new();
    for declared in clip_docs {
        object(
            declared,
            &["chapter", "block", "track", "begin_ms", "end_ms"],
        )?;
        clips.push(NarrationClip {
            chapter: whole(declared, "chapter")?.try_into()?,
            block: whole(declared, "block")?.try_into()?,
            track: whole(declared, "track")?.try_into()?,
            begin_ms: whole(declared, "begin_ms")?,
            end_ms: whole(declared, "end_ms")?,
        });
    }
    Ok((audio, clips))
}

fn local_absolute(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(absolute.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("WebVTT requires ordinary local drive paths".into());
    }
    Ok(absolute)
}

fn transcript(input: &Path, timing: &Path, track: usize, expected: &str, out: &Path) -> Result<()> {
    let destination = crate::authoring_io::out(&local_absolute(out)?, "vtt")?;
    local_absolute(&destination)?;
    let input = checked_input(&local_absolute(input)?).map_err(|_| "could not open a regular local manuscript")?;
    local_absolute(&input)?;
    if !input.extension().and_then(|ext| ext.to_str()).is_some_and(|ext|
        ["txt", "text", "md", "markdown"].iter().any(|ext2| ext.eq_ignore_ascii_case(ext2))
    ) {
        return Err("WebVTT source must be Markdown or TXT".into());
    }
    let bytes = read(&input, 4 * 1024 * 1024)?;
    let actual = abf_ir::content_fingerprint(&bytes);
    if expected.len() != 64 || expected != actual {
        return Err("stale manuscript fingerprint; verify the exact source selected for these timings".into());
    }
    let (text, _) = abf_ingest::decode(&bytes);
    let name = input.file_stem().and_then(|s| s.to_str()).ok_or("invalid manuscript filename")?;
    let (book, _) = abf_ingest::structure::reconstruct(&text, name);
    let timing = checked_input(&local_absolute(timing)?).map_err(|_| "could not open a regular local timing manifest")?;
    local_absolute(&timing)?;
    let (audio, clips) = load_timing(&timing)?;
    let tracks = as_tracks(&audio);
    let artifact = abf_export::media_overlay::render_narration_webvtt(&book, &tracks, &clips, track)?;
    let parent = destination.parent().ok_or("missing WebVTT output parent")?;
    let stage = Stage::new(parent)?;
    let file = stage.0.join("staged.vtt");
    {
        use std::io::Write;
        let mut out = File::options().write(true).create_new(true).open(&file)?;
        out.write_all(artifact.webvtt.as_bytes())?;
        out.sync_all()?;
    }
    fs::hard_link(file, &destination)?;
    println!("{}", json!({
        "schema_version":1, "format":"webvtt", "track":track, "cues":artifact.cues,
        "source_blake3":actual, "audio_blake3":artifact.audio_blake3,
        "scope":"Manuscript text at supplied times; not transcription or accessibility certification."
    }));
    Ok(())
}

fn as_tracks(audio: &[(Vec<u8>, u64)]) -> Vec<NarrationTrack<'_>> {
    audio.iter().map(|(bytes, duration)| NarrationTrack { mp3: bytes, duration_ms: *duration }).collect()
}


fn checked_input(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&absolute)?.is_file() {
        return Err("expected a regular local input file".into());
    }
    Ok(absolute.canonicalize()?)
}

fn relative_mp3(root: &Path, value: &str) -> Result<PathBuf> {
    if !portable_relative(value)
        || !value
            .rsplit('.')
            .next()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
    {
        return Err("MP3 paths must be relative to the timing manifest and end in .mp3".into());
    }
    let path = checked_input(&root.join(value))?;
    if !path.starts_with(root) {
        return Err("MP3 path escapes timing directory".into());
    }
    Ok(path)
}

fn portable_relative(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 1024
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part.trim() == part
                && !part.ends_with('.')
                && !part
                    .chars()
                    .any(|c| c.is_control() || "\\:<>?*|\"".contains(c))
        })
}

fn new_output(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let filename = absolute
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid EPUB filename")?;
    if !portable_relative(filename)
        || !matches!(
            Path::new(filename)
                .components()
                .collect::<Vec<_>>()
                .as_slice(),
            [Component::Normal(_)]
        )
        || !Path::new(filename)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
    {
        return Err("output must be a new .epub filename".into());
    }
    let parent = absolute.parent().ok_or("missing output parent")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("output parent must already exist".into());
    }
    let path = parent.canonicalize()?.join(filename);
    match fs::symlink_metadata(&path) {
        Ok(_) => Err("output already exists; refusing overwrite".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(path),
        Err(error) => Err(error.into()),
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut buffer = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut buffer)?;
    if buffer.len() as u64 > limit {
        return Err("timing or MP3 size limit exceeded".into());
    }
    Ok(buffer)
}

fn object(value: &Value, names: &[&str]) -> Result<()> {
    let object = value.as_object().ok_or("expected timing object")?;
    if object.len() != names.len() || names.iter().any(|name| !object.contains_key(*name)) {
        return Err(format!("expected timing fields: {}", names.join(", ")).into());
    }
    Ok(())
}

fn whole(value: &Value, key: &str) -> Result<u64> {
    value[key]
        .as_u64()
        .ok_or_else(|| format!("{key} must be an unsigned integer").into())
}

fn array(value: &Value, cap: usize) -> Result<&[Value]> {
    let array = value.as_array().ok_or("expected timing array")?;
    if array.is_empty() || array.len() > cap {
        return Err("timing count outside bounds".into());
    }
    Ok(array)
}

struct Stage(PathBuf);

impl Stage {
    fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            ".abf-overlay-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let directory = parent.join(name);
        fs::create_dir(&directory)?;
        Ok(Self(directory))
    }

    fn artifact(&self) -> PathBuf {
        self.0.join("staged.epub")
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.artifact());
        let _ = fs::remove_file(self.0.join("staged.vtt"));
        let _ = fs::remove_dir(&self.0);
    }
}
