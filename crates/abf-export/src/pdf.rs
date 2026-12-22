//! PDF 导出：生成 Typst 源，并优先用 `typst` 编译；
//! 若系统无 typst，则回退到 Chrome / Edge headless `--print-to-pdf` 渲染同一份
//! Reflowable HTML（保证 CJK 与排印约束的视觉一致）。

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use abf_ir::{BlockKind, Book};
use abf_layout::{DesignTokens, LayoutSettings};

use crate::html::{render_print_html_with, AnnotationPlacement};
use crate::ExportError;

#[path = "pdf_facing.rs"]
mod facing;
pub use facing::{PdfFacingProofOptions, PdfFacingProofReport};
#[path = "pdf_archival.rs"]
mod archival;
pub use archival::PdfArchivalProofReport;

/// 可用的 PDF 引擎。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfEngine {
    Typst,
    Chrome,
    Edge,
}

impl PdfEngine {
    /// 引擎名。
    pub fn name(&self) -> &'static str {
        match self {
            PdfEngine::Typst => "typst",
            PdfEngine::Chrome => "chrome",
            PdfEngine::Edge => "edge",
        }
    }
}

/// 探测到的引擎与可执行文件路径。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineProbe {
    pub engine: PdfEngine,
    pub program: String,
}

fn which(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let sep = if cfg!(windows) { ';' } else { ':' };
    for dir in path.to_string_lossy().split(sep) {
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(name);
        if candidate.is_file() {
            return Some(candidate.display().to_string());
        }
        if cfg!(windows) {
            let exe = Path::new(dir).join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe.display().to_string());
            }
        }
    }
    None
}

/// Reports only a discovered Typst path; does not run or verify the program.
pub fn typst_on_path() -> bool { which("typst").is_some() }

/// 探测 PDF 引擎：优先 typst，其次 Chrome / Edge。
pub fn detect_engine() -> Option<EngineProbe> {
    if let Some(p) = which("typst") {
        return Some(EngineProbe {
            engine: PdfEngine::Typst,
            program: p,
        });
    }
    detect_browser_engine()
}

fn detect_browser_engine() -> Option<EngineProbe> {
    browser_candidates().next()
}

fn browser_candidates() -> impl Iterator<Item = EngineProbe> {
    [
        (PdfEngine::Chrome, r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        (PdfEngine::Chrome, r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        (PdfEngine::Edge, r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        (PdfEngine::Edge, r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
    ].into_iter().filter(|(_, p)| Path::new(p).is_file())
     .map(|(engine, program)| EngineProbe { engine, program: program.to_string() })
}

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

struct PdfScratch {
    root: PathBuf,
    dir: PathBuf,
    canonical_dir: PathBuf,
}

impl PdfScratch {
    fn create() -> std::io::Result<Self> {
        Self::create_at(&std::env::temp_dir())
    }

    fn create_at(parent: &Path) -> std::io::Result<Self> {
        let dir = std::path::absolute(parent)?;
        let root = dir.canonicalize()?;
        for _ in 0..64 {
            let serial = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
            let work = dir.join(format!("abf_pdf_{}_{}", std::process::id(), serial));
            match std::fs::create_dir(&work) {
                Ok(()) => {
                    let canonical_dir = work.canonicalize()?;
                    if canonical_dir.parent() != Some(root.as_path()) {
                        return Err(std::io::Error::other("PDF scratch directory escaped temp root"));
                    }
                    return Ok(Self { root, dir: work, canonical_dir });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "PDF scratch namespace busy"))
    }
}

impl Drop for PdfScratch {
    fn drop(&mut self) {
        // Delete only the unique directory created above, never a replaced
        // junction or an unknown sibling of the application scratch folder.
        if self.canonical_dir.parent() == Some(self.root.as_path())
            && self.dir.canonicalize().ok().as_ref() == Some(&self.canonical_dir)
        {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn local_file_url(path: &Path) -> Result<String, ExportError> {
    let source = path.to_str().ok_or_else(|| ExportError::Process("临时文件路径无法用于浏览器".into()))?;
    let path = source.replace('\\', "/");
    if !Path::new(source).is_absolute() || path.starts_with("//") {
        return Err(ExportError::Process("浏览器打印所用临时目录必须位于本机".into()));
    }
    let mut url = if path.starts_with('/') { "file://".to_owned() } else { "file:///".to_owned() };
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            url.push(b as char);
        } else {
            write!(url, "%{b:02X}").expect("writing to String cannot fail");
        }
    }
    Ok(url)
}

fn browser_command(probe: &EngineProbe, profile: &Path, rendered: &Path, url: &str) -> Command {
    let mut profile_arg = OsString::from("--user-data-dir=");
    profile_arg.push(profile.as_os_str());
    let mut output_arg = OsString::from("--print-to-pdf=");
    output_arg.push(rendered.as_os_str());
    let mut chrome = Command::new(&probe.program);
    chrome.args([
        "--headless=new",
        "--disable-gpu",
        "--enable-logging=stderr",
        "--no-pdf-header-footer",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-crash-reporter",
        "--disable-sync",
        "--disable-extensions",
        "--host-resolver-rules=MAP * ~NOTFOUND",
        "--proxy-server=http://127.0.0.1:9",
        "--proxy-bypass-list=<-loopback>",
    ]).arg(profile_arg).arg(output_arg).arg(url);
    chrome
}

fn run_browser(mut chrome: Command, work: &Path, timeout: Duration) -> std::io::Result<std::process::Output> {
    // Some Chromium crash/reporter children inherit open console pipes on
    // Windows. Redirect to files in our scratch directory instead of waiting
    // for inherited pipe handles to be closed.
    let stdout_path = work.join("browser.stdout");
    let stderr_path = work.join("browser.stderr");
    chrome.stdin(Stdio::null())
        .stdout(Stdio::from(std::fs::File::create_new(&stdout_path)?))
        .stderr(Stdio::from(std::fs::File::create_new(&stderr_path)?));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: this is a background-only renderer.
        chrome.creation_flags(0x0800_0000);
    }
    let mut child = chrome.spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? { break status; }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "浏览器 PDF 渲染超时"));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = Vec::new();
    std::fs::File::open(stderr_path)?.take(16 * 1024).read_to_end(&mut stderr)?;
    Ok(std::process::Output { status, stdout: Vec::new(), stderr })
}

fn checked_pdf(path: &Path) -> Result<u64, ExportError> {
    let mut file = std::fs::File::open(path)?;
    let bytes = file.metadata()?.len();
    let mut header = [0; 5];
    if bytes < 10 || file.read_exact(&mut header).is_err() || &header != b"%PDF-" {
        return Err(ExportError::Process("引擎未生成可识别的 PDF 文件".into()));
    }
    let tail_size = bytes.min(1024) as usize;
    let mut tail = vec![0; tail_size];
    file.seek(SeekFrom::End(-(tail_size as i64)))?;
    file.read_exact(&mut tail)?;
    if !tail.windows(5).any(|token| token == b"%%EOF") {
        return Err(ExportError::Process("生成的 PDF 文件缺少结束标记".into()));
    }
    Ok(bytes)
}

fn escape_typst(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '#' | '$' | '*' | '_' | '`' | '@' | '<' | '>' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// 生成 Typst 源。
pub fn render_typst(book: &Book, tokens: &DesignTokens, _settings: &LayoutSettings) -> String {
    let font = tokens
        .font_serif
        .split(',')
        .next()
        .unwrap_or("Noto Serif SC")
        .trim()
        .trim_matches('\'')
        .to_string();

    let mut out = String::new();
    out.push_str(&format!(
        "#set page(width: 14.8cm, height: 21cm, margin: (x: 2cm, y: 2cm))\n\
#set text(font: (\"{font}\",), size: {size}pt, lang: \"zh\")\n\
#set par(justify: true, leading: {leading}em)\n\
#set heading(numbering: none)\n\n",
        font = font,
        size = tokens.base_font_size,
        leading = tokens.line_height
    ));
    out.push_str(&format!(
        "#align(center, text(size: {h1}pt, weight: \"bold\")[{}])\n#v(1em)\n\n",
        escape_typst(&book.meta.title),
        h1 = tokens.size_h1
    ));

    for ch in &book.chapters {
        out.push_str("#pagebreak()\n");
        for block in &ch.blocks {
            match block.kind {
                BlockKind::Heading { level } => {
                    let marks = "=".repeat(level.clamp(1, 6) as usize);
                    out.push_str(&format!("{marks} {}\n\n", escape_typst(&block.text)));
                }
                BlockKind::Quote => {
                    out.push_str(&format!(
                        "#quote(block: true)[{}]\n\n",
                        escape_typst(&block.text)
                    ));
                }
                BlockKind::Separator => {
                    out.push_str("#align(center)[* * *]\n\n");
                }
                BlockKind::Verse => {
                    // 行尾反斜杠为 Typst 的强制换行，诗行各占一行且同属一段。
                    let mut lines = block
                        .text
                        .lines()
                        .map(|l| escape_typst(l.trim()))
                        .collect::<Vec<_>>()
                        .join("\\\n");
                    lines.push_str("\n\n");
                    out.push_str(&lines);
                }
                BlockKind::Dialogue => {
                    out.push_str(&format!("#pad(left: 1.5em)[{}]\n\n", escape_typst(&block.text)));
                }
                BlockKind::StageDirection => {
                    out.push_str(&format!(
                        "#align(center)[#emph[{}]]\n\n",
                        escape_typst(&block.text)
                    ));
                }
                BlockKind::Exercise | BlockKind::KnowledgeBox | BlockKind::Sidebar => {
                    out.push_str(&format!("#quote(block: true)[{}]\n\n", escape_typst(&block.text)));
                }
                BlockKind::Paragraph => {
                    out.push_str(&escape_typst(&block.text));
                    out.push_str("\n\n");
                    if let Some(tr) = &block.translation {
                        out.push_str(&format!("#em[{}]\n\n", escape_typst(tr)));
                    }
                }
            }
        }
    }
    out
}

/// PDF 导出器。
#[derive(Debug, Clone)]
pub struct PdfInteriorGeometry {
    pub width_mm: f64,
    pub height_mm: f64,
    pub inner_mm: f64,
    pub outer_mm: f64,
    pub top_mm: f64,
    pub bottom_mm: f64,
}

impl PdfInteriorGeometry {
    fn typst_page(&self) -> Result<String, ExportError> {
        let (w, h, i, o, t, b) = (self.width_mm, self.height_mm, self.inner_mm,
            self.outer_mm, self.top_mm, self.bottom_mm);
        if !(80.0..=400.0).contains(&w) || !(80.0..=400.0).contains(&h)
            || [i, o, t, b].iter().any(|v| !(5.0..=75.0).contains(v))
            || [w, h, i, o, t, b].iter().any(|v| (v * 100.0 - (v * 100.0).round()).abs() > 1e-8)
            || w - i - o < 40.0 - 1e-8 || h - t - b < 50.0 - 1e-8
        {
            return Err(ExportError::Layout("Invalid interior proof geometry: use 80–400 mm dimensions, 5–75 mm margins, at most two decimals and a 40 × 50 mm minimum content area".into()));
        }
        Ok(format!("#set page(width: {w:.2}mm, height: {h:.2}mm, binding: left, margin: (inside: {i:.2}mm, outside: {o:.2}mm, top: {t:.2}mm, bottom: {b:.2}mm))"))
    }
}

/// Existing PDF renderer. Explicit interior proof geometry is opt-in.
#[derive(Debug, Clone)]
pub struct PdfExporter {
    pub tokens: DesignTokens,
    pub css: String,
    pub body_class: String,
    pub settings: LayoutSettings,
    pub language: String,
    /// 是否在正文前生成扉页（Typst 路径始终输出书名标题，无需额外扉页）。
    pub title_page: bool,
}

/// PDF 导出报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfReport {
    pub path: PathBuf,
    pub engine: &'static str,
    pub bytes: u64,
}

impl PdfExporter {
    /// 构造导出器。
    pub fn new(
        tokens: DesignTokens,
        css: impl Into<String>,
        body_class: impl Into<String>,
        settings: LayoutSettings,
        language: impl Into<String>,
    ) -> Self {
        Self {
            tokens,
            css: css.into(),
            body_class: body_class.into(),
            settings,
            language: language.into(),
            title_page: false,
        }
    }

    /// 开启扉页（HTML 打印路径生效）。
    pub fn with_title_page(mut self, on: bool) -> Self {
        self.title_page = on;
        self
    }

    /// 导出 PDF。
    pub fn export(&self, book: &Book, out_path: &Path) -> Result<PdfReport, ExportError> {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let probe = detect_engine().ok_or(ExportError::NoPdfEngine)?;

        self.export_with_probe(book, out_path, &probe)
    }

    fn export_with_probe(&self, book: &Book, out_path: &Path, probe: &EngineProbe) -> Result<PdfReport, ExportError> {
        self.export_rendered(book, out_path, probe, None)
    }

    /// Endnotes require Typst. An unavailable renderer is reported rather than
    /// falling back to ordinary chapter notes or creating the requested PDF.
    pub fn export_with_annotations(
        &self,
        book: &Book,
        out_path: &Path,
        placement: AnnotationPlacement,
    ) -> Result<PdfReport, ExportError> {
        if placement == AnnotationPlacement::ChapterNotes {
            return self.export(book, out_path);
        }
        let program = which("typst").ok_or_else(|| ExportError::Layout(
            "PDF book endnotes require a local Typst executable on PATH".into()
        ))?;
        if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let probe = EngineProbe { engine: PdfEngine::Typst, program };
        let source = crate::pdf_notes::render(book, &self.tokens, &self.settings);
        self.export_rendered(book, out_path, &probe, Some(&source))
    }

    /// Render one left-bound, mirrored-margin interior proof with local Typst.
    /// Includes book endnotes when available. Requires an existing destination
    /// directory and a new .pdf filename; no artwork, bleed or printer approval.
    pub fn export_interior_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        self.export_interior_proof_impl(book, out_path, geometry, false, None, false, false, false, false)
    }

    /// Add an escaped live book-title running head and current physical PDF
    /// folio on the outer edge of each page except the title page.
    pub fn export_interior_proof_with_running_furniture(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        self.export_interior_proof_impl(book, out_path, geometry, true, None, false, false, false, false)
    }

    /// Experimental digital TrimBox proof for individual horizontal interior pages.
    /// The outer media is expanded by the same inset on each edge; body geometry
    /// is unchanged relative to trim. This does not emit an explicit BleedBox,
    /// assess artwork beyond trim, or establish printer readiness.
    pub fn export_digital_trim_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry, trim_inset_mm: f64,
    ) -> Result<PdfReport, ExportError> {
        // No facing, archival plate or running-furniture modes enter this API.
        if self.settings.vertical {
            return Err(ExportError::Layout("Digital trim proof requires a horizontal interior".into()));
        }
        self.export_interior_proof_impl(book, out_path, geometry, false, Some(trim_inset_mm), false, false, false, false)
    }

    /// Digital single-page interior review with explicit reciprocal endnote links.
    /// Does not alter normal, archival, trim or facing proofs.
    pub fn export_digital_note_return_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        if self.settings.vertical {
            return Err(ExportError::Layout("Digital note return proof requires a horizontal interior".into()));
        }
        self.export_interior_proof_impl(book, out_path, geometry, false, None, true, false, false, false)
    }

    /// Fresh review-only, deliberately untagged PDF from the authored book.
    /// Never opens or removes tags from an existing production PDF.
    pub fn export_digital_review_source(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        if self.settings.vertical || !out_path.file_name().and_then(|name| name.to_str())
            .is_some_and(|name| name.len() > ".review-source.pdf".len()
                && name.to_ascii_lowercase().ends_with(".review-source.pdf"))
        {
            return Err(ExportError::Layout("Digital review source requires horizontal pages and a new *.review-source.pdf filename".into()));
        }
        self.export_interior_proof_impl(book, out_path, geometry, false, None, false, true, false, false)
    }

    /// Opt-in horizontal digital proof distinguishing authored dialogue with a
    /// monochrome vector rule. Leaves ordinary, facing and archival outputs unchanged.
    pub fn export_editorial_dialogue_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        if self.settings.vertical {
            return Err(ExportError::Layout("Editorial dialogue proof requires horizontal pages".into()));
        }
        self.export_interior_proof_impl(book, out_path, geometry, false, None, false, false, true, false)
    }

    /// Digital horizontal, one-up A5 proof only. Keep small typed verse blocks
    /// together when Typst measures them to fit the bounded text area.
    pub fn export_verse_keep_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        if self.settings.vertical || geometry.width_mm != 148.0 || geometry.height_mm != 210.0 {
            return Err(ExportError::Layout("Verse keep proof requires horizontal A5 (148 × 210 mm)".into()));
        }
        self.export_interior_proof_impl(book, out_path, geometry, false, None, false, false, false, true)
    }

    /// A digital-only A5 proof. First ask the local pinned-version engine for
    /// the actual page of each explicit visible term; only then compose the
    /// linked index. Never overwrite or publish a partially measured PDF.
    pub fn export_scholarly_index_proof(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry,
    ) -> Result<PdfReport, ExportError> {
        let zh = self.language.split('-').next().is_some_and(|tag| tag.eq_ignore_ascii_case("zh"));
        let en = self.language.split('-').next().is_some_and(|tag| tag.eq_ignore_ascii_case("en"));
        if self.settings.vertical || geometry.width_mm != 148.0 || geometry.height_mm != 210.0
            || geometry.width_mm - geometry.inner_mm - geometry.outer_mm < 80.0
            || self.tokens.base_font_size > 16 || !(zh || en)
        {
            return Err(ExportError::Layout("Scholarly page index requires horizontal A5, a text width of at least 80 mm, 16pt maximum, and zh or en".into()));
        }
        let page = interior_typst_page(book, geometry, false)?;
        let (absolute, parent) = fresh_interior_pdf(out_path)?;
        let index = crate::pdf_scholarly::PreparedIndex::new(book, &self.settings)?;
        let source = crate::pdf_notes::render_scholarly_index_body(book, &self.tokens, &self.settings, &page, &index);
        let program = which("typst").ok_or_else(|| ExportError::Layout("Scholarly page index requires local Typst 0.15.1".into()))?;
        let version = Command::new(&program).arg("--version").output()?;
        if !version.status.success() || !String::from_utf8_lossy(&version.stdout)
            .split_whitespace().take(2).eq(["typst", "0.15.1"])
        {
            return Err(ExportError::Layout("Scholarly page index requires local Typst 0.15.1".into()));
        }
        let scratch = PdfScratch::create_at(&parent)?;
        let query_file = scratch.dir.join("physical-index.typ");
        std::fs::write(&query_file, index.query_source(&source))?;
        let measured = Command::new(&program).arg("query").arg(&query_file)
            .args(["<abf-physical-index-query>", "--field", "value", "--one"]).output()?;
        if !measured.status.success() {
            return Err(ExportError::Process("Typed scholarly page-location query failed; no proof was published".into()));
        }
        let indexed = index.append_measured_pages(source, &measured.stdout, zh)?;
        let probe = EngineProbe { engine: PdfEngine::Typst, program };
        self.export_rendered_in(book, &absolute, &probe, Some(&indexed), scratch, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn export_interior_proof_impl(
        &self, book: &Book, out_path: &Path, geometry: &PdfInteriorGeometry, running: bool,
        trim_inset: Option<f64>, note_returns: bool, review_source: bool, editorial_dialogue: bool, verse_keep: bool,
    ) -> Result<PdfReport, ExportError> {
        let mut page = interior_typst_page(book, geometry, running)?;
        if let Some(inset) = trim_inset {
            page.push_str(&digital_trim_directive(inset)?);
        }
        let (absolute, parent) = fresh_interior_pdf(out_path)?;
        let program = which("typst").ok_or_else(|| ExportError::Layout(
            "Interior proof requires a local Typst executable on PATH".into()
        ))?;
        if trim_inset.is_some() || note_returns || review_source || editorial_dialogue || verse_keep {
            let version = Command::new(&program).arg("--version").output()?;
            let text = String::from_utf8_lossy(&version.stdout);
            if !version.status.success() || !text.split_whitespace().take(2).eq(["typst", "0.15.1"]) {
                let kind = if verse_keep { "Verse keep proof" }
                    else if editorial_dialogue { "Editorial dialogue proof" }
                    else if review_source { "Digital review source" }
                    else if note_returns { "Digital note return proof" } else { "Digital trim proof" };
                return Err(ExportError::Layout(format!("{kind} currently requires the verified Typst 0.15.1 engine")));
            }
        }
        let source = if verse_keep {
            crate::pdf_notes::render_verse_keep_interior(book, &self.tokens, &self.settings, &page,
                crate::pdf_notes::VerseKeepBox {
                    width_mm: geometry.width_mm - geometry.inner_mm - geometry.outer_mm,
                    height_cap_mm: ((geometry.height_mm - geometry.top_mm - geometry.bottom_mm) / 2.0).min(75.0),
                },
            )
        } else if editorial_dialogue {
            crate::pdf_notes::render_editorial_dialogue_interior(book, &self.tokens, &self.settings, &page)?
        } else if note_returns {
            crate::pdf_notes::render_interior_with_note_returns(book, &self.tokens, &self.settings, &page)?
        } else {
            crate::pdf_notes::render_interior_with_page(book, &self.tokens, &self.settings, &page)
        };
        let probe = EngineProbe { engine: PdfEngine::Typst, program };
        let scratch = PdfScratch::create_at(&parent)?;
        self.export_rendered_in_with_tag_policy(book, &absolute, &probe, Some(&source), scratch, true, review_source)
    }

    fn export_rendered(
        &self,
        book: &Book,
        out_path: &Path,
        probe: &EngineProbe,
        typst_source: Option<&str>,
    ) -> Result<PdfReport, ExportError> {
        self.export_rendered_in(book, out_path, probe, typst_source, PdfScratch::create()?, false)
    }

    fn export_rendered_in(
        &self, book: &Book, out_path: &Path, probe: &EngineProbe,
        typst_source: Option<&str>, scratch: PdfScratch, create_only: bool,
    ) -> Result<PdfReport, ExportError> {
        self.export_rendered_in_with_tag_policy(book, out_path, probe, typst_source, scratch, create_only, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn export_rendered_in_with_tag_policy(
        &self, book: &Book, out_path: &Path, probe: &EngineProbe,
        typst_source: Option<&str>, scratch: PdfScratch, create_only: bool, review_source: bool,
    ) -> Result<PdfReport, ExportError> {
        let rendered = scratch.dir.join("rendered.pdf");
        let result = match probe.engine {
            PdfEngine::Typst => {
                let src = scratch.dir.join("book.typ");
                match typst_source {
                    Some(source) => std::fs::write(&src, source)?,
                    None => std::fs::write(&src, render_typst(book, &self.tokens, &self.settings))?,
                }
                let mut command = Command::new(&probe.program);
                command.arg("compile");
                if review_source { command.arg("--no-pdf-tags"); }
                command.arg(&src).arg(&rendered).output()
            }
            PdfEngine::Chrome | PdfEngine::Edge => {
                let html_path = scratch.dir.join("book.html");
                let profile = scratch.dir.join("browser-profile");
                std::fs::create_dir(&profile)?;
                let css = self.css.replace('<', "\\3c ");
                let html = render_print_html_with(
                    book, &css, &self.settings, &self.body_class, &self.language, self.title_page,
                ).replacen("<head>", "<head>\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'\">", 1);
                std::fs::write(&html_path, html)?;
                let url = local_file_url(&html_path)?;
                run_browser(browser_command(probe, &profile, &rendered, &url), &scratch.dir, Duration::from_secs(60))
            }
        };

        let output = result.map_err(|e| ExportError::Process(format!("启动引擎失败: {e}")))?;
        if !output.status.success() {
            return Err(ExportError::Process(format!(
                "{} 退出码 {:?}: {}",
                probe.engine.name(),
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let bytes = checked_pdf(&rendered)?;
        if create_only {
            // Same-directory staging, with an atomic no-replace link. Do not
            // fall back to a copy on filesystems without regular hard links.
            std::fs::hard_link(&rendered, out_path)?;
        } else {
            std::fs::copy(&rendered, out_path)?;
        }
        Ok(PdfReport { path: out_path.to_path_buf(), engine: probe.engine.name(), bytes })
    }
}

fn interior_typst_page(book: &Book, geometry: &PdfInteriorGeometry, running: bool) -> Result<String, ExportError> {
    let mut page = geometry.typst_page()?;
    if running {
        if geometry.top_mm < 12.0 || geometry.bottom_mm < 12.0 {
            return Err(ExportError::Layout("Running heads and folios require top and bottom margins of at least 12 mm".into()));
        }
        let source_title = book.meta.title.trim();
        if source_title.is_empty() || source_title.chars().count() > 36
            || source_title.chars().any(|ch| ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        {
            return Err(ExportError::Layout("Running heads require a plain book title of 1–36 characters".into()));
        }
        // Reserve a full-width glyph allowance at 8 pt, including spacing.
        let required_width = (source_title.chars().count() as f64 * 3.4 + 3.0).max(85.0);
        if geometry.width_mm - geometry.inner_mm - geometry.outer_mm < required_width {
            return Err(ExportError::Layout("The live title is too long for the running-head width".into()));
        }
        page.push_str(&crate::pdf_notes::running_furniture(source_title));
    }
    Ok(page)
}

fn digital_trim_directive(inset: f64) -> Result<String, ExportError> {
    if !(1.0..=12.0).contains(&inset) || (inset * 100.0 - (inset * 100.0).round()).abs() > 1e-8 {
        return Err(ExportError::Layout("Digital trim inset must be 1–12 mm with at most two decimals".into()));
    }
    // Typst's page rule folds omitted fields over the previous page rule.
    Ok(format!("\n#set page(bleed: {inset:.2}mm)"))
}

fn fresh_interior_pdf(out_path: &Path) -> Result<(PathBuf, PathBuf), ExportError> {
    let absolute = std::path::absolute(out_path)?;
    if !absolute.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("pdf")) {
        return Err(ExportError::Layout("Interior proof needs a new .pdf filename".into()));
    }
    match std::fs::symlink_metadata(&absolute) {
        Ok(_) => return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "Interior proof destination already exists").into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let parent = absolute.parent().filter(|p| p.is_dir())
        .ok_or_else(|| ExportError::Layout("Interior proof needs an existing destination directory".into()))?;
    let parent = parent.to_path_buf();
    Ok((absolute, parent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn book() -> Book {
        let mut b = Book::new(BookMeta {
            title: "测试 #书".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![Block::heading(2, "第一章"), Block::paragraph("正文 $x$ 内容。")];
        b.push(ch);
        b
    }

    #[test]
    fn typst_source_escapes_and_has_setup() {
        let t = DesignTokens::default_simple();
        let src = render_typst(&book(), &t, &LayoutSettings::default());
        assert!(src.contains("#set page("));
        assert!(src.contains("#set par(justify: true"));
        // 标题中的 # 与正文中的 $ 被转义
        assert!(src.contains("\\#"));
        assert!(src.contains("\\$"));
        assert!(src.contains("== 第一章"));
    }

    fn interior_geometry() -> PdfInteriorGeometry {
        PdfInteriorGeometry {
            width_mm: 160.0, height_mm: 240.0,
            inner_mm: 32.0, outer_mm: 14.0, top_mm: 21.0, bottom_mm: 27.0,
        }
    }

    fn interior_exporter() -> PdfExporter {
        PdfExporter::new(DesignTokens::default_simple(), "", "abf", LayoutSettings::default(), "en-US")
    }

    #[test]
    fn interior_geometry_validates_before_touching_any_output() {
        let scratch = PdfScratch::create().unwrap();
        let dst = scratch.dir.join("new.pdf");
        for invalid in [
            PdfInteriorGeometry { width_mm: f64::NAN, ..interior_geometry() },
            PdfInteriorGeometry { top_mm: f64::INFINITY, ..interior_geometry() },
            PdfInteriorGeometry { width_mm: 80.0, inner_mm: 70.0, ..interior_geometry() },
            PdfInteriorGeometry { top_mm: 21.005, ..interior_geometry() },
        ] {
            assert!(matches!(interior_exporter().export_interior_proof(&book(), &dst, &invalid),
                Err(ExportError::Layout(_))));
            assert!(!dst.exists());
        }
        std::fs::write(&dst, b"existing").unwrap();
        assert!(interior_exporter().export_interior_proof(&book(), &dst, &interior_geometry()).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"existing");
        assert_eq!(std::fs::read_dir(&scratch.dir).unwrap().count(), 1);
        let bad = PdfInteriorGeometry { top_mm: 8.0, ..interior_geometry() };
        let nowhere = scratch.dir.join("running.pdf");
        assert!(matches!(interior_exporter().export_interior_proof_with_running_furniture(&book(), &nowhere, &bad),
            Err(ExportError::Layout(_))));
        assert!(!nowhere.exists());
    }

    #[test]
    #[ignore = "opt-in local Typst fixture; no external installation; requires ABF_INTERIOR_PROOF_TEST_OUT"]
    fn real_typst_interior_geometry_proof() {
        let out = std::path::PathBuf::from(std::env::var_os("ABF_INTERIOR_PROOF_TEST_OUT").expect("explicit fresh result"));
        let mut fixture = Book::new(BookMeta { title: "Interior geometry proof".into(), ..BookMeta::default() });
        let mut chapter = Chapter::new("ch-a", "ALPHA-CHAPTER");
        chapter.push(Block::paragraph("ALPHA-GUTTER begins here.[^1]"));
        chapter.push(Block::paragraph("[^1]: GAMMA-NOTE ends the proof."));
        fixture.push(chapter);
        let mut chapter = Chapter::new("ch-b", "BETA-CHAPTER");
        chapter.push(Block::paragraph("BETA-GUTTER begins here."));
        fixture.push(chapter);
        let report = if std::env::var_os("ABF_INTERIOR_PROOF_TEST_RUNNING").is_some() {
            fixture.meta.title = "Interior # Proof".into();
            let report = interior_exporter().export_interior_proof_with_running_furniture(&fixture, &out, &interior_geometry()).unwrap();
            assert!(interior_exporter().export_interior_proof_with_running_furniture(&fixture, &out, &interior_geometry()).is_err());
            report
        } else {
            interior_exporter().export_interior_proof(&fixture, &out, &interior_geometry()).unwrap()
        };
        assert_eq!(report.engine, "typst");
        assert!(report.bytes > 1024);
        let before = std::fs::read(&out).unwrap();
        assert!(interior_exporter().export_interior_proof(&fixture, &out, &interior_geometry()).is_err());
        assert_eq!(std::fs::read(&out).unwrap(), before);
    }

    #[test]
    fn digital_trim_proof_rejects_bad_insets_before_output() {
        let exporter = interior_exporter();
        let scratch = PdfScratch::create().unwrap();
        let proof = scratch.dir.join("bad-trim.pdf");
        for inset in [f64::NAN, f64::INFINITY, -1.0, 0.0, 0.99, 12.01, 2.001] {
            assert!(exporter.export_digital_trim_proof(&book(), &proof, &interior_geometry(), inset).is_err());
            assert!(!proof.exists());
        }
        assert_eq!(digital_trim_directive(3.0).unwrap(), "\n#set page(bleed: 3.00mm)");
        assert!(digital_trim_directive(12.0).is_ok());
        assert!(digital_trim_directive(1.0).is_ok());
        let mut vertical = interior_exporter();
        vertical.settings.vertical = true;
        assert!(vertical.export_digital_trim_proof(&book(), &proof, &interior_geometry(), 3.0).is_err());
        assert!(!proof.exists());
    }

    #[test]
    #[ignore = "requires approved local Typst 0.15.1 on PATH"]
    fn digital_trim_proof_exports_create_only_pair() {
        let scratch = PdfScratch::create().unwrap();
        let output = std::env::var_os("ABF_DIGITAL_TRIM_PROOF_DIR").map(PathBuf::from)
            .unwrap_or_else(|| scratch.dir.clone());
        let baseline = output.join("interior-control.pdf");
        let trim = output.join("interior-digital-trim.pdf");
        assert!(!baseline.exists() && !trim.exists());
        let exporter = interior_exporter();
        let mut source = Book::new(BookMeta { title: "Digital trim proof".into(), ..Default::default() });
        let mut a = Chapter::new("ch-a", "Chapter One");
        a.push(Block::paragraph("A marked line keeps its original text.[^1]"));
        a.push(Block::paragraph("[^1]: NOTE-ONE preserves its exact target."));
        source.push(a);
        let mut b = Chapter::new("ch-b", "Chapter Two");
        b.push(Block::paragraph("An independent second chapter stays on its own page."));
        source.push(b);
        let geom = PdfInteriorGeometry { width_mm: 148.0, height_mm: 210.0, inner_mm: 24.0,
            outer_mm: 16.0, top_mm: 18.0, bottom_mm: 18.0 };
        exporter.export_interior_proof(&source, &baseline, &geom).unwrap();
        exporter.export_digital_trim_proof(&source, &trim, &geom, 3.0).unwrap();
        let original = std::fs::read(&trim).unwrap();
        assert!(original.starts_with(b"%PDF-"));
        assert_ne!(original, std::fs::read(&baseline).unwrap());
        assert!(exporter.export_digital_trim_proof(&source, &trim, &geom, 3.0).is_err());
        assert_eq!(original, std::fs::read(&trim).unwrap());
    }

    #[test]
    fn detect_engine_does_not_panic() {
        // 仅确保探测逻辑可运行（是否有引擎取决于环境）。
        let _ = detect_engine();
    }

    #[test]
    fn browser_arguments_are_isolated_and_file_urls_escape_spaces() {
        let probe = EngineProbe { engine: PdfEngine::Chrome, program: "chrome".into() };
        let root = std::env::temp_dir();
        let profile = root.join("new browser profile");
        let out = root.join("rendered.pdf");
        let html = root.join("book #一.html");
        let url = local_file_url(&html).unwrap();
        assert!(url.starts_with("file:///") && url.contains("book%20%23%E4%B8%80.html"));
        let command = browser_command(&probe, &profile, &out, &url);
        let args: Vec<_> = command.get_args().map(|x| x.to_string_lossy()).collect();
        assert!(args.iter().any(|x| x.starts_with("--user-data-dir=") && x.ends_with("new browser profile")));
        assert!(args.iter().any(|x| *x == "--disable-background-networking"));
        assert!(args.iter().any(|x| *x == "--host-resolver-rules=MAP * ~NOTFOUND"));
        assert!(args.iter().all(|x| *x != "--no-sandbox"));
    }

    #[test]
    #[ignore = "需要已安装的 Chrome 或 Edge；仅在具备渲染环境时运行"]
    fn real_pdf_export() {
        let probes: Vec<_> = browser_candidates().collect();
        assert!(!probes.is_empty(), "应检测到已安装的 Chrome 或 Edge");
        let scratch = PdfScratch::create().unwrap();
        let p = scratch.dir.join("synthetic proof.pdf");
        let t = DesignTokens::default_simple();
        let exp = PdfExporter::new(
            t, "@page { size: 148mm 210mm; margin: 18mm; } .abf-chapter { break-before: page; }",
            "abf-cjk", LayoutSettings::default(), "zh-CN",
        ).with_title_page(true);
        let mut failures = Vec::new();
        let r = probes.iter().find_map(|probe| match exp.export_with_probe(&book(), &p, probe) {
            Ok(result) => Some(result),
            Err(error) => { failures.push(format!("{}: {error}", probe.engine.name())); None }
        }).unwrap_or_else(|| panic!("应由隔离浏览器生成 PDF：{}", failures.join("; ")));
        assert_eq!(r.path, p);
        assert!(matches!(r.engine, "chrome" | "edge"));
        let pdf = std::fs::read(&p).unwrap();
        assert_eq!(r.bytes, pdf.len() as u64);
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.windows(b"/MediaBox".len()).any(|t| t == b"/MediaBox"));
        assert!(pdf.windows(b"/Type /Page".len()).any(|t| t == b"/Type /Page"));
        assert!(pdf.windows(b"%%EOF".len()).any(|t| t == b"%%EOF"));
        assert!(pdf.len() > 1024);
        // The proof output directory belongs to this fixture; Drop cleans it.
    }
}
