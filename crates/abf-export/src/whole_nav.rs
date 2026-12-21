
#[derive(Clone, Copy)]
pub(crate) enum WholeNavStyle {
    Classical, Narrative, Travel, Neutral,
}

impl WholeNavStyle {
    pub(crate) fn from_profile(profile_id: &str) -> Self {
        match profile_id {
            "folio-quiet" | "epigraph-rail" | "scholarly-reader" => Self::Classical,
            "illustration-lead" | "ribbon-romance" => Self::Narrative,
            "travel-itinerary" => Self::Travel,
            _ => Self::Neutral,
        }
    }

    pub(crate) fn body_attribute(self) -> &'static str {
        match self {
            Self::Classical => " class=\"abf-whole-nav abf-whole-nav-classical\"",
            Self::Narrative => " class=\"abf-whole-nav abf-whole-nav-narrative\"",
            Self::Neutral => " class=\"abf-whole-nav abf-whole-nav-neutral\"",
            Self::Travel => " class=\"abf-whole-nav abf-whole-nav-travel\"",
        }
    }
}

pub(crate) const STYLESHEET_LINK: &str = r#"<link rel="stylesheet" href="style.css"/>"#;

pub(crate) const CSS: &str = r#"
body.abf-whole-nav { margin:0; box-sizing:border-box; padding:1.25em .85em 2em; color:#29322d; background:#f7f4ec; text-align:left; line-height:1.55; font-family:var(--abf-font-serif,serif); }
.abf-whole-nav #toc { box-sizing:border-box; max-width:33em; margin:0 auto; }
.abf-whole-nav #toc h1 { color:inherit; font-size:1.62em; line-height:1.2; margin:.55em 0 1.15em; }
.abf-whole-nav #toc ol { margin:.45em 0; padding-inline-start:1.5em; }
.abf-whole-nav #toc li { margin:.33em 0; padding-inline-start:.1em; word-wrap:break-word; overflow-wrap:anywhere; }
.abf-whole-nav #toc li span { font-weight:bold; }
.abf-whole-nav #toc a { display:inline-block; box-sizing:border-box; max-width:100%; padding:.12em .13em; color:#414c45; text-decoration:underline; text-underline-offset:.14em; word-wrap:break-word; overflow-wrap:anywhere; }
.abf-whole-nav #toc a:visited { color:#553e58; }
.abf-whole-nav #toc a:focus { outline:2px solid #274953; outline-offset:2px; }
.abf-whole-nav #toc a:focus-visible { outline:2px solid #274953; outline-offset:2px; }

.abf-whole-nav-classical #toc h1 { text-align:center; font-weight:normal; letter-spacing:.08em; padding-bottom:.45em; border-bottom:1px solid #67736a; }
body.abf-whole-nav-narrative { color:#263a42; background:#f5f7f7; font-family:var(--abf-font-sans,sans-serif); }
.abf-whole-nav-narrative #toc { max-width:36em; }
.abf-whole-nav-narrative #toc h1 { padding:.16em 0 .18em .42em; border-left:.15em solid #516973; }
.abf-whole-nav-narrative #toc a { color:#284650; }
.abf-whole-nav-narrative #toc a:visited { color:#553e58; }
body.abf-whole-nav-travel { color:#263940; background:#f7f4ec; }
.abf-whole-nav-travel #toc { max-width:32em; }
.abf-whole-nav-travel #toc > ol { padding-inline-start:1.7em; }
.abf-whole-nav-travel #toc > ol > li { margin:0; min-width:0; padding:.32em .3em .37em .65em; border-inline-start:2px solid #687777; border-block-end:1px solid #e0dcd2; }
.abf-whole-nav-travel #toc > ol > li > a { display:block; color:#263940; }
.abf-whole-nav-travel #toc > ol > li > a:visited { color:#553e58; }
@media print {
  body.abf-whole-nav { background:white !important; color:#181818; }
  .abf-whole-nav #toc a, .abf-whole-nav #toc a:visited { color:#181818; }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn link_focus_and_visited_have_dark_text_and_visible_contrast() {
        for (fg, bg) in [
            ("#414c45", "#f7f4ec"), ("#284650", "#f5f7f7"),
            ("#553e58", "#f7f4ec"), ("#553e58", "#f5f7f7"),
            ("#274953", "#f7f4ec"), ("#274953", "#f5f7f7"),
        ] {
            assert!(crate::a11y::contrast_ratio(fg, bg).unwrap() >= 4.5);
        }
        assert!(!CSS.contains("position:sticky") && !CSS.contains("url("));
    }
}
