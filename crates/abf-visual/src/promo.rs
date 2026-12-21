//! 宣发物料派生（PRD #21）：复用封面视觉变量（配色 / 字体气质 / 母题）确定性生成
//! 电商主图、详情页长图、社媒分享图、有声书方图与推广 Banner 五件套（SVG）。

use abf_ir::BookMeta;

use crate::stylesheet::VisualStyleSheet;
use crate::wrap_text;

/// 单件宣发物料。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromoItem {
    /// 物料标识（文件名词干）。
    pub id: &'static str,
    /// 名称（中文, English）。
    pub name: (&'static str, &'static str),
    pub width: u32,
    pub height: u32,
    /// SVG 文本。
    pub svg: String,
}

/// 宣发物料五件套。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromoKit {
    pub items: Vec<PromoItem>,
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn svg_doc(w: u32, h: u32, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"xMidYMid meet\">\n\
{body}</svg>\n"
    )
}

/// 背景母题装饰（确定性：同心圆 + 细线，颜色取 accent / foreground）。
fn motif(w: u32, h: u32, sheet: &VisualStyleSheet, variant: usize, use_shared_motif: bool) -> String {
    if use_shared_motif {
        if sheet.density == 0.0 { return String::new(); }
        let (width, height) = (f64::from(w), f64::from(h));
        let mut rng = crate::Rng::new(&format!("promo|{}|{w}|{h}|{variant}", sheet.name));
        let ornament = crate::chrome::motif_ornament(
            sheet, width * 0.78, height * 0.30, width.min(height) * 0.18, &mut rng,
        );
        return format!("<g opacity=\"{:.2}\">{ornament}</g>", 0.24 + 0.30 * sheet.density);
    }
    let ac = &sheet.palette.accent;
    let fg = &sheet.palette.foreground;
    let lw = (sheet.line_weight.max(0.5) * 2.0).round();
    match variant % 3 {
        0 => {
            // 同心圆环
            let cx = (w as f64 * 0.78) as i32;
            let cy = (h as f64 * 0.30) as i32;
            let mut s = String::new();
            for (i, r) in [h / 4, h / 6, h / 9].iter().enumerate() {
                let op = 0.55 - i as f64 * 0.12;
                s.push_str(&format!(
                    "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fill=\"none\" stroke=\"{ac}\" stroke-width=\"{lw}\" opacity=\"{op:.2}\"/>\n"
                ));
            }
            s.push_str(&format!(
                "<line x1=\"{x1}\" y1=\"{y}\" x2=\"{x2}\" y2=\"{y}\" stroke=\"{fg}\" stroke-width=\"1\" opacity=\"0.25\"/>\n",
                x1 = w / 12,
                x2 = w * 11 / 12,
                y = h * 11 / 12
            ));
            s
        }
        1 => {
            // 斜向山形 / 折线
            let base = h * 4 / 5;
            format!(
                "<path d=\"M0 {base} L{w1} {p1} L{w2} {base} L{w3} {p2} L{w} {base} L{w} {h} L0 {h} Z\" fill=\"{ac}\" opacity=\"0.18\"/>\n\
                 <path d=\"M0 {b2} L{w2} {p3} L{w} {b2}\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"1\" opacity=\"0.3\"/>\n",
                base = base,
                b2 = h * 7 / 8,
                w1 = w / 4,
                p1 = h / 2,
                w2 = w / 2,
                w3 = w * 3 / 4,
                p2 = h * 3 / 5,
                p3 = h * 5 / 8,
                w = w,
                h = h,
                ac = ac,
                fg = fg,
            )
        }
        _ => {
            // 竖条纹
            let mut s = String::new();
            let step = (w / 14).max(24) as i32;
            let mut x = step / 2;
            let mut k = 0;
            while x < w as i32 {
                let op = if k % 2 == 0 { 0.16 } else { 0.07 };
                s.push_str(&format!(
                    "<rect x=\"{x}\" y=\"0\" width=\"{bw}\" height=\"{h}\" fill=\"{ac}\" opacity=\"{op:.2}\"/>\n",
                    bw = step / 3
                ));
                x += step;
                k += 1;
            }
            s
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn centered_text_lines(
    lines: &[String],
    cx: u32,
    top: f64,
    font: f64,
    gap: f64,
    family: &str,
    fill: &str,
    weight: &str,
) -> String {
    let mut s = String::new();
    for (i, line) in lines.iter().enumerate() {
        let y = top + font + i as f64 * gap;
        s.push_str(&format!(
            "<text x=\"{cx}\" y=\"{y:.1}\" font-family=\"{family}\" font-size=\"{font:.1}\" font-weight=\"{weight}\" fill=\"{fill}\" text-anchor=\"middle\">{t}</text>\n",
            t = esc(line)
        ));
    }
    s
}

/// 生成宣发物料五件套（复用封面视觉变量：配色 / 字体气质 / 线宽）。
pub fn render_promo_kit(meta: &BookMeta, sheet: &VisualStyleSheet) -> PromoKit {
    render_promo_kit_with_shared_motif(meta, sheet, false)
}

pub(crate) fn render_promo_kit_with_shared_motif(
    meta: &BookMeta, sheet: &VisualStyleSheet, use_shared_motif: bool,
) -> PromoKit {
    let bg = &sheet.palette.background;
    let fg = &sheet.palette.foreground;
    let ac = &sheet.palette.accent;
    let title = if meta.title.trim().is_empty() { "未命名" } else { meta.title.trim() };
    let author = meta.author.as_deref().unwrap_or("").trim().to_string();
    let desc = meta.description.as_deref().unwrap_or("").trim().to_string();
    let display = &sheet.typography.display_family;
    let body = &sheet.typography.body_family;

    let mut items = Vec::new();

    // 1) 电商主图 800×800
    {
        let (w, h) = (800u32, 800u32);
        let lines = wrap_text(title, 6);
        let font = if lines.len() >= 3 { 78.0 } else { 96.0 };
        let gap = font * 1.25;
        let block = gap * lines.len() as f64;
        let top = (h as f64 * 0.5 - block / 2.0).max(120.0);
        let mut b = format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n");
        b.push_str(&motif(w, h, sheet, 0, use_shared_motif));
        b.push_str(&format!(
            "<rect x=\"56\" y=\"56\" width=\"176\" height=\"44\" rx=\"22\" fill=\"{ac}\"/>\n\
             <text x=\"144\" y=\"85\" font-family=\"{body}\" font-size=\"22\" font-weight=\"bold\" fill=\"{bg}\" text-anchor=\"middle\">新书上市 · NEW</text>\n"
        ));
        b.push_str(&centered_text_lines(&lines, w / 2, top, font, gap, display, fg, "bold"));
        b.push_str(&format!(
            "<line x1=\"280\" y1=\"{ly}\" x2=\"520\" y2=\"{ly}\" stroke=\"{ac}\" stroke-width=\"4\"/>\n",
            ly = top + block + 30.0
        ));
        if !author.is_empty() {
            b.push_str(&format!(
                "<text x=\"{cx}\" y=\"{y}\" font-family=\"{body}\" font-size=\"38\" fill=\"{ac}\" text-anchor=\"middle\">{t}</text>\n",
                cx = w / 2,
                y = top + block + 88.0,
                t = esc(&author)
            ));
        }
        items.push(PromoItem {
            id: "ecommerce-main",
            name: ("电商主图 1:1", "E-commerce Main 1:1"),
            width: w,
            height: h,
            svg: svg_doc(w, h, &b),
        });
    }

    // 2) 详情页长图 800×2000
    {
        let (w, h) = (800u32, 2000u32);
        let lines = wrap_text(title, 6);
        let font = 92.0;
        let gap = font * 1.25;
        let mut b = format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n");
        b.push_str(&motif(w, h, sheet, 1, use_shared_motif));
        b.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{w}\" height=\"760\" fill=\"{ac}\" opacity=\"0.10\"/>\n"
        ));
        b.push_str(&centered_text_lines(&lines, w / 2, 220.0, font, gap, display, fg, "bold"));
        if !author.is_empty() {
            b.push_str(&format!(
                "<text x=\"{cx}\" y=\"640\" font-family=\"{body}\" font-size=\"36\" fill=\"{ac}\" text-anchor=\"middle\">{t}</text>\n",
                cx = w / 2,
                t = esc(&author)
            ));
        }
        let blurb = if desc.is_empty() {
            format!("《{title}》现已出版。")
        } else {
            desc.clone()
        };
        let dlines = wrap_text(&blurb, 17);
        let mut y: f64 = 860.0;
        b.push_str(&format!(
            "<text x=\"80\" y=\"{y:.0}\" font-family=\"{body}\" font-size=\"28\" font-weight=\"bold\" fill=\"{ac}\">内容简介</text>\n"
        ));
        y += 56.0;
        for line in dlines.iter().take(14) {
            b.push_str(&format!(
                "<text x=\"80\" y=\"{y:.0}\" font-family=\"{body}\" font-size=\"30\" fill=\"{fg}\" opacity=\"0.9\">{t}</text>\n",
                t = esc(line)
            ));
            y += 52.0;
        }
        b.push_str(&format!(
            "<rect x=\"80\" y=\"{ry:.0}\" width=\"640\" height=\"2\" fill=\"{fg}\" opacity=\"0.2\"/>\n",
            ry = (y + 24.0).min(1740.0)
        ));
        b.push_str(&format!(
            "<rect x=\"80\" y=\"1820\" width=\"640\" height=\"96\" rx=\"48\" fill=\"{ac}\"/>\n\
             <text x=\"400\" y=\"1880\" font-family=\"{body}\" font-size=\"32\" font-weight=\"bold\" fill=\"{bg}\" text-anchor=\"middle\">立即阅读 · READ NOW</text>\n"
        ));
        items.push(PromoItem {
            id: "detail-long",
            name: ("详情页长图", "Detail Long Image"),
            width: w,
            height: h,
            svg: svg_doc(w, h, &b),
        });
    }

    // 3) 社媒分享图 1200×630
    {
        let (w, h) = (1200u32, 630u32);
        let lines = wrap_text(title, 8);
        let font = if lines.len() >= 2 { 78.0 } else { 96.0 };
        let gap = font * 1.22;
        let block = gap * lines.len() as f64;
        let top = (h as f64 * 0.45 - block / 2.0).max(80.0);
        let mut b = format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n");
        b.push_str(&motif(w, h, sheet, 2, use_shared_motif));
        b.push_str(&centered_text_lines(&lines, w / 2, top, font, gap, display, fg, "bold"));
        b.push_str(&format!(
            "<line x1=\"420\" y1=\"{ly}\" x2=\"780\" y2=\"{ly}\" stroke=\"{ac}\" stroke-width=\"4\"/>\n",
            ly = top + block + 24.0
        ));
        let sub = if author.is_empty() { "一本值得精读的书".to_string() } else { format!("{author} 著") };
        b.push_str(&format!(
            "<text x=\"600\" y=\"{y}\" font-family=\"{body}\" font-size=\"32\" fill=\"{ac}\" text-anchor=\"middle\">{t}</text>\n",
            y = top + block + 78.0,
            t = esc(&sub)
        ));
        items.push(PromoItem {
            id: "social-share",
            name: ("社媒分享图 1200×630", "Social Share 1200×630"),
            width: w,
            height: h,
            svg: svg_doc(w, h, &b),
        });
    }

    // 4) 有声书方图 1200×1200
    {
        let (w, h) = (1200u32, 1200u32);
        let lines = wrap_text(title, 7);
        let font = 112.0;
        let gap = font * 1.25;
        let block = gap * lines.len() as f64;
        let top = (h as f64 * 0.46 - block / 2.0).max(180.0);
        let mut b = format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n");
        b.push_str(&motif(w, h, sheet, 0, use_shared_motif));
        b.push_str(&format!(
            "<rect x=\"80\" y=\"80\" width=\"250\" height=\"56\" rx=\"28\" fill=\"{ac}\"/>\n\
             <text x=\"205\" y=\"118\" font-family=\"{body}\" font-size=\"28\" font-weight=\"bold\" fill=\"{bg}\" text-anchor=\"middle\">有声书 · AUDIO</text>\n"
        ));
        b.push_str(&centered_text_lines(&lines, w / 2, top, font, gap, display, fg, "bold"));
        // 声波条
        let bars: [u32; 9] = [40, 72, 110, 150, 180, 150, 110, 72, 40];
        let bx0 = 420i32;
        for (i, bh) in bars.iter().enumerate() {
            let x = bx0 + i as i32 * 44;
            let y = 1010 - (*bh as i32) / 2;
            b.push_str(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"18\" height=\"{bh}\" rx=\"9\" fill=\"{ac}\" opacity=\"0.85\"/>\n"
            ));
        }
        if !author.is_empty() {
            b.push_str(&format!(
                "<text x=\"{cx}\" y=\"1110\" font-family=\"{body}\" font-size=\"40\" fill=\"{fg}\" text-anchor=\"middle\" opacity=\"0.85\">{t}</text>\n",
                cx = w / 2,
                t = esc(&author)
            ));
        }
        items.push(PromoItem {
            id: "audiobook-square",
            name: ("有声书方图", "Audiobook Square"),
            width: w,
            height: h,
            svg: svg_doc(w, h, &b),
        });
    }

    // 5) 推广 Banner 1200×400
    {
        let (w, h) = (1200u32, 400u32);
        let lines = wrap_text(title, 10);
        let font = if lines.len() >= 2 { 62.0 } else { 76.0 };
        let gap = font * 1.2;
        let block = gap * lines.len() as f64;
        let top = (h as f64 * 0.5 - block / 2.0).max(40.0);
        let mut b = format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n");
        b.push_str(&motif(w, h, sheet, 1, use_shared_motif));
        b.push_str(&centered_text_lines(&lines, w / 2, top, font, gap, display, fg, "bold"));
        let sub = if author.is_empty() { "新书推荐".to_string() } else { format!("{author} 著 · 新书推荐") };
        b.push_str(&format!(
            "<text x=\"600\" y=\"{y}\" font-family=\"{body}\" font-size=\"26\" fill=\"{ac}\" text-anchor=\"middle\">{t}</text>\n",
            y = top + block + 46.0,
            t = esc(&sub)
        ));
        items.push(PromoItem {
            id: "banner",
            name: ("推广 Banner 1200×400", "Promo Banner 1200×400"),
            width: w,
            height: h,
            svg: svg_doc(w, h, &b),
        });
    }

    PromoKit { items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stylesheet::{style_sheet, ArtBrief};
    use abf_ir::BookMeta;

    fn sheet() -> VisualStyleSheet {
        style_sheet(&ArtBrief {
            title: "山海异闻录".into(),
            author: Some("青梧".into()),
            genre: Some("仙侠".into()),
            palette_index: 1,
        })
    }

    #[test]
    fn kit_contains_five_formats_with_expected_sizes() {
        let meta = BookMeta {
            title: "山海异闻录".into(),
            author: Some("青梧".into()),
            description: Some("少年背着行囊走进常年云雾不散的山海之间。".into()),
            ..Default::default()
        };
        let kit = render_promo_kit(&meta, &sheet());
        let ids: Vec<&str> = kit.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["ecommerce-main", "detail-long", "social-share", "audiobook-square", "banner"]);
        for item in &kit.items {
            assert!(item.svg.starts_with("<?xml"));
            assert!(item.svg.contains(&format!("width=\"{}\" height=\"{}\"", item.width, item.height)));
            assert!(item.svg.contains("山海异闻录"), "{} 应包含书名", item.id);
            assert!(item.svg.contains("青梧"), "{} 应包含作者", item.id);
            assert!(!item.svg.contains("<script"), "不应含脚本");
        }
    }

    #[test]
    fn long_title_wraps_and_escapes_xml() {
        let meta = BookMeta {
            title: "A <B> & C 的漫长冒险故事".into(),
            ..Default::default()
        };
        let kit = render_promo_kit(&meta, &sheet());
        let main = &kit.items[0].svg;
        assert!(main.contains("&lt;") && main.contains("&amp;"));
        assert!(main.matches("<text").count() >= 2, "长书名应换行");
    }
}
