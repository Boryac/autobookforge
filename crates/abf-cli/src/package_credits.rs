//! Explicit package attribution from a bounded local selection; assets are
//! neither executed, rendered, copied, nor fetched by this command.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use abf_assets::packages::{LocalPackageLibrary, PackageFileKey, RightsContext};
use abf_pipeline::{build_book_with_package_credits, BuildRequest};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_SELECTION: u64 = 128 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 已有的单文件书稿（TXT/Markdown/EPUB）。
    input: PathBuf,
    /// 本地选择清单 JSON，素材包目录相对于此清单。
    #[arg(long)]
    selection: PathBuf,
    /// 不得已存在的新输出根目录。
    #[arg(long)]
    out: PathBuf,
    /// 明确将本地出版物标为非商用；默认拒绝 NC 许可。
    #[arg(long)]
    noncommercial: bool,
}

pub(crate) fn load_selection(selection: &Path, pinned: bool) -> Result<(LocalPackageLibrary, Vec<PackageFileKey>)> {
    let choice = if pinned {
        checked_file(&abf_pipeline::batch_release::check_local_selection(selection)?)?
    } else { checked_file(selection)? };
    let data = if pinned {
        abf_pipeline::batch_release::read_review_round_file(&choice, MAX_SELECTION)?
    } else {
        let mut data = Vec::new();
        File::open(&choice)?.take(MAX_SELECTION + 1).read_to_end(&mut data)?;
        data
    };
    if data.len() as u64 > MAX_SELECTION {
        return Err("package selection exceeds 128 KiB".into());
    }
    let json: Value = serde_json::from_slice(&data)?;
    object(&json, &["schema_version", "packages"])?;
    if json["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version 1".into());
    }
    let packages = json["packages"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 16)
        .ok_or("select 1–16 local package roots")?;
    let scope = choice.parent().ok_or("missing selection directory")?;
    let mut library = LocalPackageLibrary::default();
    let mut roots = BTreeSet::new();
    let mut selected = BTreeSet::new();
    for package in packages {
        object(package, &["folder", "id", "version", "files"])?;
        let folder = relative_dir(scope, text(package, "folder")?)?;
        if !roots.insert(folder.clone()) {
            return Err("duplicate package folder".into());
        }
        let key = library.import_folder(&folder)?;
        if key.id != text(package, "id")? || key.version != text(package, "version")? {
            return Err("local package identity or version does not match selection".into());
        }
        let files = package["files"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= 64)
            .ok_or("each package selection needs 1–64 exact file IDs")?;
        for file in files {
            let file = file
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 128)
                .ok_or("invalid file ID")?;
            if !selected.insert(PackageFileKey {
                package: key.clone(),
                file: file.to_owned(),
            }) {
                return Err("duplicate selected file ID".into());
            }
            if selected.len() > 64 {
                return Err("select at most 64 files".into());
            }
        }
    }
    Ok((library, selected.into_iter().collect()))
}

pub(crate) fn run(args: Args) -> Result<()> {
    let (library, selected) = load_selection(&args.selection, false)?;
    let context = if args.noncommercial {
        RightsContext::NonCommercial
    } else {
        RightsContext::Commercial
    };
    library.credits(selected.iter().cloned(), context)?;
    let input = checked_file(&args.input)?;
    if fs::metadata(&input)?.len() > 128 * 1024 * 1024 {
        return Err("manuscript exceeds 128 MiB".into());
    }
    let ingested = abf_ingest::ingest(&input)?;
    let encoding = ingested
        .encoding
        .as_ref()
        .map(|value| value.label.to_string());
    let language = ingested
        .book
        .meta
        .language
        .clone()
        .unwrap_or_else(|| "zh-CN".into());
    let out = create_output(&args.out)?;
    let request = BuildRequest {
        book: ingested.book,
        language,
        out_dir: out.clone(),
        commercial: !args.noncommercial,
        allow_noncommercial: args.noncommercial,
        source_encoding: encoding,
        chapters_ingested: 1,
        ..BuildRequest::default()
    };
    let result = match build_book_with_package_credits(&request, &library, &selected) {
        Ok(result) => result,
        Err(error) => {
            // Removes only a newly created empty root, never any output files.
            let _ = fs::remove_dir(&out);
            return Err(error.into());
        }
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema_version":1,"epub":result.publication.epub,"rights_page":result.rights_page,
            "selected_files":selected.len(),"commercial_policy":!args.noncommercial,
            "package_payloads_embedded":false,
        }))?
    );
    Ok(())
}

fn checked_file(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&absolute)?.is_file() {
        return Err("expected a regular local input file".into());
    }
    Ok(absolute.canonicalize()?)
}

fn relative_dir(root: &Path, path: &str) -> Result<PathBuf> {
    if !safe_parts(path) {
        return Err(
            "package folder must be a portable relative path under the selection directory".into(),
        );
    }
    let joined = root.join(path);
    if !crate::batch::absolute_no_links(&joined)?.is_dir() {
        return Err("package root is not a local directory".into());
    }
    let path = joined.canonicalize()?;
    if !path.starts_with(root) {
        return Err("package root escapes selection directory".into());
    }
    Ok(path)
}

fn safe_parts(value: &str) -> bool {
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

fn create_output(path: &Path) -> Result<PathBuf> {
    let full = std::path::absolute(path)?;
    let base = full
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("missing output name")?;
    if !safe_parts(base) {
        return Err("invalid output name".into());
    }
    let parent = full.parent().ok_or("missing output parent")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("output parent must exist".into());
    }
    let full = parent.canonicalize()?.join(base);
    fs::create_dir(&full)?; // create-only; owns this output namespace after success.
    Ok(full)
}

fn object(value: &Value, fields: &[&str]) -> Result<()> {
    let map = value.as_object().ok_or("expected selection object")?;
    if map.len() != fields.len() || fields.iter().any(|field| !map.contains_key(*field)) {
        return Err(format!("expected selection fields: {}", fields.join(", ")).into());
    }
    Ok(())
}

fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|text| !text.trim().is_empty() && text.len() <= 1024)
        .ok_or_else(|| format!("invalid selection {name}").into())
}
