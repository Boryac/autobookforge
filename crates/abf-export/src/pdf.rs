//! PDF 导出：生成 Typst 源，并优先用 `typst` 编译；
//! 若系统无 typst，则回退到 Chrome / Edge headless `--print-to-pdf` 渲染同一份
//! Reflowable HTML（保证 CJK 与排印约束的视觉一致）。

use std::path::{Path, PathBuf};
use std::process::Command;

use abf_ir::{BlockKind, Book};
use abf_layout::{DesignTokens, LayoutSettings};

use crate::html::render_print_html_with;
use crate::ExportError;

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

/// 探测 PDF 引擎：优先 typst，其次 Chrome / Edge。
pub fn detect_engine() -> Option<EngineProbe> {
    if let Some(p) = which("typst") {
        return Some(EngineProbe {
            engine: PdfEngine::Typst,
            program: p,
        });
    }
    let chrome_paths = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    for p in chrome_paths {
        if Path::new(p).is_file() {
            return Some(EngineProbe {
                engine: PdfEngine::Chrome,
                program: p.to_string(),
            });
        }
    }
    let edge_paths = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    for p in edge_paths {
        if Path::new(p).is_file() {
            return Some(EngineProbe {
                engine: PdfEngine::Edge,
                program: p.to_string(),
            });
        }
    }
    None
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

        let work = std::env::temp_dir().join(format!("abf_pdf_{}", std::process::id()));
        std::fs::create_dir_all(&work)?;

        let result = match probe.engine {
            PdfEngine::Typst => {
                let src = work.join("book.typ");
                std::fs::write(&src, render_typst(book, &self.tokens, &self.settings))?;
                Command::new(&probe.program)
                    .arg("compile")
                    .arg(&src)
                    .arg(out_path)
                    .output()
            }
            PdfEngine::Chrome | PdfEngine::Edge => {
                let html_path = work.join("book.html");
                let html = render_print_html_with(
                    book,
                    &self.css,
                    &self.settings,
                    &self.body_class,
                    &self.language,
                    self.title_page,
                );
                std::fs::write(&html_path, html)?;
                let url = format!(
                    "file:///{}",
                    html_path.display().to_string().replace('\\', "/")
                );
                let out_arg = format!("--print-to-pdf={}", out_path.display());
                Command::new(&probe.program)
                    .arg("--headless=new")
                    .arg("--disable-gpu")
                    .arg("--no-pdf-header-footer")
                    .arg(out_arg)
                    .arg(url)
                    .output()
            }
        };

        let output = result.map_err(|e| ExportError::Process(format!("启动引擎失败: {e}")))?;
        let _ = std::fs::remove_dir_all(&work);

        if !output.status.success() {
            return Err(ExportError::Process(format!(
                "{} 退出码 {:?}: {}",
                probe.engine.name(),
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let bytes = std::fs::metadata(out_path)?.len();
        if bytes == 0 {
            return Err(ExportError::Process("生成的 PDF 为空".to_string()));
        }
        Ok(PdfReport {
            path: out_path.to_path_buf(),
            engine: probe.engine.name(),
            bytes,
        })
    }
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

    #[test]
    fn detect_engine_does_not_panic() {
        // 仅确保探测逻辑可运行（是否有引擎取决于环境）。
        let _ = detect_engine();
    }

    #[test]
    #[ignore = "需要外部 typst/chrome/edge；仅在具备渲染环境时运行"]
    fn real_pdf_export() {
        let t = DesignTokens::default_simple();
        let exp = PdfExporter::new(t, "p{orphans:2;}", "abf-cjk", LayoutSettings::default(), "zh-CN");
        let mut p = std::env::temp_dir();
        p.push(format!("abf_real_{}.pdf", std::process::id()));
        let r = exp.export(&book(), &p).expect("应生成 PDF");
        assert!(r.bytes > 0);
        let _ = std::fs::remove_file(&p);
    }
}
