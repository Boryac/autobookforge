//! Create a local reviewed bilingual EPUB without modifying the source or memory.
use super::{exchange_input, load, output_name_with_extension, read_exchange_file, Result};
use abf_export::epub::BilingualDirection;
use abf_export::EpubExporter;
use abf_ir::Book;
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
use abf_project::translation::{project_reviewed_bilingual, BilingualSelection};
use serde_json::json;
use std::fs;
use std::path::{Path,PathBuf};
use std::sync::atomic::{AtomicU64,Ordering};

pub(super) fn run(project: &Path, input: &Path, selection: &Path, out: &str, target_direction: Option<&str>) -> Result<()> {
    let direction=match target_direction {
        Some("ltr")=>Some(BilingualDirection::LeftToRight),
        Some("rtl")=>Some(BilingualDirection::RightToLeft),
        None=>None,
        Some(_)=>return Err("target direction must be ltr or rtl".into()),
    };
    let out=output_name_with_extension(project,out,"epub")?;
    match fs::symlink_metadata(&out) {
        Ok(_)=>return Err("bilingual EPUB output already exists".into()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
        Err(e)=>return Err(e.into()),
    }
    let source:Book=serde_json::from_slice(&read_exchange_file(&exchange_input(input)?)?)?;
    let selection:BilingualSelection=serde_json::from_slice(&read_exchange_file(&exchange_input(selection)?)?)?;
    let mut derived=project_reviewed_bilingual(&source,&load(project)?,&selection)?;
    // The local bilingual review copy is not the source edition identified by ISBN.
    derived.meta.isbn=None;
    let language=derived.meta.language.as_deref().ok_or("missing declared source language")?;
    let settings=LayoutSettings {enable_bilingual:true,..LayoutSettings::default()};
    let style=StyleCompiler.compile(&DesignTokens::default_simple(),&settings)
        .map_err(|_| "failed to compile bilingual EPUB default styles")?;
    let stage=Stage::new(project)?;
    let file=stage.file();
    let exporter=EpubExporter::new(style.css,style.body_class,settings,language);
    if let Some(direction)=direction {
        exporter.export_with_bilingual_span_locale(&derived,&selection.target_language,direction,&file)?;
    } else {
        exporter.export(&derived,None,&file)?;
    }
    let contents=fs::OpenOptions::new().read(true).write(true).open(&file)?;
    if contents.metadata()?.len()>32*1024*1024 {
        return Err("local bilingual EPUB exceeds 32 MiB".into());
    }
    contents.sync_all()?;
    drop(contents);
    fs::hard_link(&file,&out)?;
    println!("{}",json!({
        "output":out,"selected_paragraphs":selection.units.len(),"source_language":language,
        "target_language":selection.target_language,"per_span_language_metadata":direction.is_some(),"target_direction":target_direction,"publication_approved":false
    }));
    Ok(())
}
struct Stage(PathBuf);
impl Stage {
    fn new(parent: &Path) -> Result<Self> {
        static NEXT:AtomicU64=AtomicU64::new(0);
        for _ in 0..32 {
            let p=parent.join(format!(".abf-bilingual-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
            match fs::create_dir(&p) {
                Ok(())=>return Ok(Self(p)),
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
                Err(e)=>return Err(e.into()),
            }
        }
        Err("unable to reserve bilingual staging directory".into())
    }
    fn file(&self)->PathBuf {self.0.join("review.epub")}
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _=fs::remove_file(self.file());
        let _=fs::remove_dir(&self.0);
    }
}

