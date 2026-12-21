//! Ephemeral native authority for the most recent fresh Studio trial.
use std::{path::Path, sync::{Arc, Mutex}, time::{Duration, Instant}};

use abf_pipeline::batch_release::StudioTrialArtifact;
use serde::Serialize;
use crate::{BookAst, BuildOptions, BuildReportDto, build_from_ast};

const VALID_FOR: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Default)]
pub struct StudioTrialHost(Arc<Mutex<TrialState>>);

#[derive(Default)]
struct TrialState {
    generation: u32,
    retained: Option<(Instant, StudioTrialArtifact)>,
}

#[derive(Debug, Serialize)]
pub struct StudioTrialCopy {
    pub path: String,
    pub bytes: u64,
    pub blake3: String,
    pub publication_approved: bool,
}

impl StudioTrialHost {
    pub fn build(&self, ast: &BookAst, options: &BuildOptions) -> Result<BuildReportDto, String> {
        let generation = {
            let mut state = self.0.lock().map_err(|_| "Trial handoff is unavailable.")?;
            state.generation = state.generation.checked_add(1).ok_or("Restart Studio to renew trial handoff.")?;
            state.retained = None;
            state.generation
        };
        let mut result = build_from_ast(ast, options)?;
        if options.studio_sample.is_none() || !options.local_quality || result.cache_hit || result.local_quality.is_none() {
            return Ok(result);
        }
        let (Some(output), Some(epub)) = (&result.output_dir, &result.epub) else { return Ok(result); };
        // Unsupported filesystems cannot offer this optional, stricter handoff.
        let Ok(prepared) = StudioTrialArtifact::retain(Path::new(output), Path::new(epub)) else { return Ok(result); };
        let mut state = self.0.lock().map_err(|_| "Trial handoff is unavailable.")?;
        if state.generation == generation {
            state.retained = Some((Instant::now(), prepared));
            result.trial_copy_id = Some(generation);
        }
        Ok(result)
    }

    pub fn copy(&self, id: u32, destination: &Path) -> Result<StudioTrialCopy, String> {
        let mut state = self.0.lock().map_err(|_| "Trial handoff is unavailable.")?;
        let (_, artifact) = state.retained.as_ref()
            .filter(|(stamp, _)| stamp.elapsed() <= VALID_FOR && state.generation == id)
            .ok_or("This trial is no longer current. Build it again before copying.")?;
        let (path, verified) = artifact.copy_to(destination)
            .map_err(|error| format!("Trial copy did not finish; existing files were not overwritten: {error}"))?;
        state.retained = None;
        Ok(StudioTrialCopy { path: path.display().to_string(), bytes: verified.bytes,
            blake3: verified.blake3, publication_approved: false })
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::{Block, Book, BookMeta, Chapter, StudioSampleMode, StudioSampleOptions, book_to_ast};
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    #[test]
    fn recent_studio_trial_copies_only_exact_epub_and_never_reuses_a_path() {
        let root = std::env::temp_dir().join(format!("abf-studio-trial-copy-{}-{}",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let deliver = root.join("deliver");
        fs::create_dir(&deliver).unwrap();
        let mut book = Book::new(BookMeta { title: "Local trial handoff".into(), author: Some("Example Author".into()),
            language: Some("en".into()), ..Default::default() });
        let mut chapter = Chapter::new("opening", "Opening");
        chapter.push(Block::paragraph("This approved excerpt stays in the trial copy."));
        book.push(chapter);
        let mut later = Chapter::new("later", "Later chapter");
        later.push(Block::paragraph("Unreleased material never enters this trial."));
        book.push(later);
        let ast = book_to_ast(&book, "test", None, None);
        let mut options = BuildOptions { local_quality:true, emit_artwork:false,
            out_dir:root.join("render").display().to_string(),
            studio_sample:Some(StudioSampleOptions { mode:StudioSampleMode::Chapters, amount:"1".into(),
                purchase_url:None, public_synopsis:None }), ..Default::default() };
        let host = StudioTrialHost::default();
        let first = host.build(&ast,&options).unwrap();
        let first_id = first.trial_copy_id.expect("native fresh local trial must qualify");
        let second = host.build(&ast,&options).unwrap();
        let id = second.trial_copy_id.unwrap();
        let source = PathBuf::from(second.epub.unwrap());
        let original = fs::read(&source).unwrap();
        let same_name = deliver.join("taken.epub");
        fs::write(&same_name,b"keep").unwrap();
        assert!(host.copy(first_id, &deliver.join("stale.epub")).is_err());
        assert!(host.copy(id, &same_name).is_err());
        assert!(host.copy(id, Path::new("relative.epub")).is_err());
        assert!(host.copy(id, &source.parent().unwrap().join("inside.epub")).is_err());
        let mut tampered = original.clone();
        let last = tampered.len()-1;
        tampered[last] ^= 1;
        fs::write(&source,&tampered).unwrap();
        assert!(host.copy(id, &deliver.join("changed.epub")).is_err());
        assert_eq!(fs::read_dir(&deliver).unwrap().count(),1);
        fs::write(&source,&original).unwrap();

        let destination = deliver.join("reviewed.epub");
        let result = host.copy(id,&destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(),original);
        assert_eq!(fs::read(&source).unwrap(),original);
        assert_eq!(fs::read(&same_name).unwrap(),b"keep");
        assert_eq!(result.blake3,abf_ir::content_fingerprint(&original));
        assert!(!result.publication_approved);
        assert_eq!(fs::read_dir(&deliver).unwrap().count(),2);
        assert!(host.copy(id,&deliver.join("replay.epub")).is_err());
        eprintln!("P80 native trial copy: {} | source: {} | BLAKE3: {}", result.path, source.display(), result.blake3);
        options.local_quality=false;
        assert!(host.build(&ast,&options).unwrap().trial_copy_id.is_none());
    }
}
