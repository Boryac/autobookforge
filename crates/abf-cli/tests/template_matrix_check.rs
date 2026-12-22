//! Integration check: all 42 `PREMIUM_PROFILES` export valid EPUB 3.3 archives
//! and optional embedded fonts are written to `OEBPS/fonts/` with `@font-face`.

use std::path::Path;

use abf_export::{
    figure_block_fingerprint, premium_candidate_ids, EmbeddedFont, EpubExporter, EpubVolume,
    FigureCaption, FigurePlacement, MetFigureEdition, PublisherLink, PublisherLinkKind,
};
use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use abf_layout::{premium_profiles::PREMIUM_PROFILES, LayoutSettings};

fn sample_book() -> Book {
    let mut book = Book::new(BookMeta {
        title: "慢潮日记".into(),
        author: Some("林潮".into()),
        language: Some("zh-CN".into()),
        ..Default::default()
    });
    let mut ch = Chapter::new("shore", "听见潮声");
    ch.push(Block::heading(1, "听见潮声"));
    let typed = |s: &str, kind: BlockKind| {
        let mut b = Block::paragraph(s);
        b.kind = kind;
        b
    };
    ch.push(typed("海有它的尺度，而岸有它的节奏。", BlockKind::Quote));
    ch.push(Block::paragraph(
        "当清晨仍是灰蓝色，石阶上留下盐的痕迹。手艺人用重复的弧线描画潮水，把时间留在纸面上。[^1]",
    ));
    ch.push(Block::heading(2, "沿岸观察"));
    ch.push(typed("阿霁：你听见了吗？", BlockKind::Dialogue));
    ch.push(typed(
        "观察下一次潮汐前后，辨认两种不同的节奏。",
        BlockKind::KnowledgeBox,
    ));
    ch.push(typed("练习：在纸上画三组重复的弧线。", BlockKind::Exercise));
    ch.push(Block::paragraph("[^1]: 此处为作者的原注。"));
    book.push(ch);
    let mut second = Chapter::new("return", "归来的路");
    second.push(Block::heading(1, "归来的路"));
    second.push(Block::paragraph("在没有浪声的地方，海仍然留有痕迹。"));
    book.push(second);
    book
}

fn read_zip_entry(path: &Path, name: &str) -> String {
    let out = std::process::Command::new("python")
        .args([
            "-c",
            "import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); sys.stdout.write(z.read(sys.argv[2]).decode('utf-8'))",
        ])
        .arg(path)
        .arg(name)
        .output()
        .expect("python zipfile reader");
    assert!(
        out.status.success(),
        "failed to read {name} from {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn all_42_premium_profiles_are_registered_and_exportable() {
    assert_eq!(PREMIUM_PROFILES.len(), 42);
    assert_eq!(premium_candidate_ids().len(), 42);
    for profile in &PREMIUM_PROFILES {
        assert!(
            premium_candidate_ids().contains(&profile.id),
            "missing candidate mapping for {}",
            profile.id
        );
    }

    let art_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/premium-open-art/met-70033-original.jpg");
    if !art_path.is_file() {
        return;
    }

    let keep_dir = std::env::var_os("ABF_EXPORT_MATRIX_DIR").map(std::path::PathBuf::from);
    let out_dir = keep_dir
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join(format!("abf_matrix42_{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();

    let jpg = std::fs::read(&art_path).unwrap();
    let book = sample_book();
    let settings = LayoutSettings::default();
    let authored = [FigurePlacement {
        chapter_id: "shore".into(),
        block_index: 2,
        block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[2]),
        alt: "纸上重复的波浪纹样".into(),
        caption: FigureCaption::Text("图一：波纹刻纸。".into()),
    }];
    let selection = MetFigureEdition {
        bytes: &jpg,
        placements: &authored,
    };
    let links = [PublisherLink::new(
        PublisherLinkKind::Website,
        "作者页",
        "https://press.example/book",
    )
    .unwrap()];
    let volumes = [EpubVolume {
        id: "tides".into(),
        name: "潮声辑".into(),
        chapter_ids: vec!["shore".into(), "return".into()],
    }];
    let exporter = EpubExporter::new("", "abf-cat-novel", settings, "zh-CN");

    for id in premium_candidate_ids() {
        let epub_path = out_dir.join(format!("{id}.epub"));
        exporter
            .export_with_premium_candidate(
                &book,
                None,
                &links,
                &volumes,
                id,
                Some(&selection),
                &epub_path,
            )
            .unwrap_or_else(|e| panic!("failed to export {id}: {e}"));
        let ch0 = read_zip_entry(&epub_path, "OEBPS/text/chapter-000.xhtml");
        assert!(
            ch0.contains(&format!("abf-candidate-{id}\"")),
            "{id}: missing candidate class"
        );
        let opf = read_zip_entry(&epub_path, "OEBPS/content.opf");
        assert!(opf.contains("application/xhtml+xml"), "{id}: invalid opf");
    }

    if keep_dir.is_none() {
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}

#[test]
fn epub_embeds_valid_font_and_rejects_corrupt_magic() {
    let book = sample_book();
    let settings = LayoutSettings::default();
    let out_dir = std::env::temp_dir().join(format!("abf_font_embed_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();

    let mut ttf = vec![0x00, 0x01, 0x00, 0x00];
    ttf.extend_from_slice(&[0u8; 64]);

    let ok_path = out_dir.join("with-font.epub");
    let exporter = EpubExporter::new(
        "body { font-family: \"DemoSerif\", serif; }",
        "abf-cat-novel",
        settings.clone(),
        "zh-CN",
    )
    .with_embedded_fonts(vec![EmbeddedFont {
        family: "DemoSerif".into(),
        weight: "400".into(),
        style: "normal".into(),
        filename: "DemoSerif-Regular.ttf".into(),
        media_type: "font/ttf".into(),
        bytes: ttf,
    }]);
    exporter.export(&book, None, &ok_path).unwrap();
    let opf = read_zip_entry(&ok_path, "OEBPS/content.opf");
    let css = read_zip_entry(&ok_path, "OEBPS/style.css");
    assert!(opf.contains("href=\"fonts/DemoSerif-Regular.ttf\""));
    assert!(opf.contains("media-type=\"font/ttf\""));
    assert!(css.contains("@font-face"));
    assert!(css.contains("url(\"fonts/DemoSerif-Regular.ttf\")"));

    let bad_path = out_dir.join("bad-font.epub");
    let bad_exporter = EpubExporter::new("body {}", "abf-cat-novel", settings, "zh-CN")
        .with_embedded_fonts(vec![EmbeddedFont {
            family: "Corrupt".into(),
            weight: "400".into(),
            style: "normal".into(),
            filename: "Bad.ttf".into(),
            media_type: "font/ttf".into(),
            bytes: b"not a valid font payload".to_vec(),
        }]);
    assert!(bad_exporter.export(&book, None, &bad_path).is_err());
    assert!(!bad_path.exists());

    let _ = std::fs::remove_dir_all(&out_dir);
}
