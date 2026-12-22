//! 品类模板包（Category）与精排模板矩阵（TemplateBundle）。
//!
//! - [`Category`]：5 个内容品类（novel / textbook / poetry / academic / children），
//!   作为向后兼容的默认模板包；
//! - [`TemplateDef`]：PRD §4 的 40 套内置精排模板，分 4 个家族（严肃文学与经典 /
//!   历史、人文与学术 / 类型小说与轻阅读 / 实用、教材与技术），以声明式数据描述
//!   令牌覆盖（字号比例、行距、缩进、字体、配色）、扉页与竖排默认值、专属块样式。
//!
//! 全部为纯数据、无 IO；由 [`crate::StyleCompiler`] 在预设令牌之上叠加。

use serde::{Deserialize, Serialize};

use crate::tokens::DesignTokens;

/// 内置品类。默认 `Novel` 不叠加任何覆盖，保持既有产物不变。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// 小说 / 一般读物。
    #[default]
    Novel,
    /// 教材 / 讲义。
    Textbook,
    /// 诗集。
    Poetry,
    /// 学术 / 论文。
    Academic,
    /// 童书 / 绘本文字书。
    Children,
}

impl Category {
    /// 全部内置品类（顺序即展示顺序）。
    pub const ALL: [Category; 5] = [
        Category::Novel,
        Category::Textbook,
        Category::Poetry,
        Category::Academic,
        Category::Children,
    ];

    /// 配置文件中的标识（`[style] category`）。
    pub fn id(self) -> &'static str {
        match self {
            Category::Novel => "novel",
            Category::Textbook => "textbook",
            Category::Poetry => "poetry",
            Category::Academic => "academic",
            Category::Children => "children",
        }
    }

    /// 由标识解析；大小写不敏感。
    pub fn parse(s: &str) -> Option<Category> {
        let s = s.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|c| c.id() == s)
    }

    /// 文档级 class（加在 `<body>` 上，用于品类专属样式）。
    pub fn body_class(self) -> String {
        format!("abf-cat-{}", self.id())
    }

    /// 名称（中文, English）。
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Category::Novel => ("小说", "Novel"),
            Category::Textbook => ("教材", "Textbook"),
            Category::Poetry => ("诗集", "Poetry"),
            Category::Academic => ("学术", "Academic"),
            Category::Children => ("童书", "Children"),
        }
    }

    /// 一句话版式说明（中文, English）。
    pub fn blurb(self) -> (&'static str, &'static str) {
        match self {
            Category::Novel => ("沿用排版预设，首行缩进成段", "Keeps the preset; indented paragraphs"),
            Category::Textbook => ("段间留白不缩进，章标题左侧色条", "Flush paragraphs with spacing; accent-bar headings"),
            Category::Poetry => ("诗行居中按行排布，疏朗行距，附扉页", "Centered verse lines, airy leading, with a title page"),
            Category::Academic => ("标题左对齐，紧凑行距", "Left-aligned headings, compact leading"),
            Category::Children => ("大字号、宽行距，附扉页", "Large type and wide leading, with a title page"),
        }
    }

    /// 该品类的默认模板包。
    pub fn bundle(self) -> TemplateBundle {
        let (tokens, title_page, css) = match self {
            Category::Novel => (TokenOverrides::NONE, false, ""),
            Category::Textbook => (
                TokenOverrides {
                    line_height: Some(1.7),
                    paragraph_indent_em: Some(0.0),
                    paragraph_spacing_em: Some(0.8),
                    ..TokenOverrides::NONE
                },
                false,
                ".abf-cat-textbook h1, .abf-cat-textbook h2 {\n  text-align: left;\n}\n\
                 \n.abf-cat-textbook h2 {\n  border-left: 4px solid var(--abf-color-accent);\n  padding-left: 0.5em;\n}\n\
                 \n.abf-cat-textbook p {\n  text-indent: 0;\n}\n",
            ),
            Category::Poetry => (
                TokenOverrides {
                    font_scale: 1.05,
                    line_height: Some(2.0),
                    paragraph_indent_em: Some(0.0),
                    paragraph_spacing_em: Some(0.6),
                    ..TokenOverrides::NONE
                },
                true,
                ".abf-cat-poetry p {\n  text-indent: 0;\n}\n\
                 \n.abf-cat-poetry .abf-verse {\n  text-align: center;\n  margin: 1em 0 1.2em 0;\n  line-height: 2;\n}\n\
                 \n.abf-cat-poetry .abf-verse + .abf-verse {\n  margin-top: 0;\n}\n",
            ),
            Category::Academic => (
                TokenOverrides {
                    font_scale: 0.94,
                    line_height: Some(1.6),
                    paragraph_spacing_em: Some(0.3),
                    ..TokenOverrides::NONE
                },
                false,
                ".abf-cat-academic h1, .abf-cat-academic h2 {\n  text-align: left;\n}\n\
                 \n.abf-cat-academic h2 {\n  font-size: var(--abf-size-large);\n}\n",
            ),
            Category::Children => (
                TokenOverrides {
                    font_scale: 1.25,
                    line_height: Some(2.1),
                    paragraph_spacing_em: Some(0.6),
                    ..TokenOverrides::NONE
                },
                true,
                ".abf-cat-children p {\n  letter-spacing: 0.04em;\n}\n\
                 \n.abf-cat-children .abf-verse {\n  text-align: center;\n  margin: 1em 0 1.2em 0;\n}\n",
            ),
        };
        TemplateBundle {
            id: self.id(),
            category: self,
            tokens,
            title_page,
            vertical: false,
            css,
        }
    }
}

/// 模板家族（PRD §4 四大类）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateFamily {
    /// 严肃文学与经典。
    Classic,
    /// 历史、人文与学术。
    Academic,
    /// 类型小说与轻阅读。
    Genre,
    /// 实用、教材与技术。
    Practical,
}

impl TemplateFamily {
    /// 全部家族（顺序即展示顺序）。
    pub const ALL: [TemplateFamily; 4] = [
        TemplateFamily::Classic,
        TemplateFamily::Academic,
        TemplateFamily::Genre,
        TemplateFamily::Practical,
    ];

    /// 标识。
    pub fn id(self) -> &'static str {
        match self {
            TemplateFamily::Classic => "classic",
            TemplateFamily::Academic => "academic",
            TemplateFamily::Genre => "genre",
            TemplateFamily::Practical => "practical",
        }
    }

    /// 由标识解析；大小写不敏感。
    pub fn parse(s: &str) -> Option<TemplateFamily> {
        let s = s.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.id() == s)
    }

    /// 名称（中文, English）。
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            TemplateFamily::Classic => ("严肃文学与经典", "Literary Classics"),
            TemplateFamily::Academic => ("历史、人文与学术", "History & Academia"),
            TemplateFamily::Genre => ("类型小说与轻阅读", "Genre & Light Reading"),
            TemplateFamily::Practical => ("实用、教材与技术", "Practical & Technical"),
        }
    }
}

/// 相对预设令牌的覆盖；`None` / `1.0` 表示沿用预设与用户设置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenOverrides {
    /// 字号比例，作用于基准字号与各级字号（在用户设定的基准字号之上缩放）。
    pub font_scale: f32,
    pub line_height: Option<f32>,
    pub paragraph_indent_em: Option<f32>,
    pub paragraph_spacing_em: Option<f32>,
    /// 正文字体（CSS font-family 列表）。
    pub font_serif: Option<&'static str>,
    /// 无衬线字体（CSS font-family 列表）。
    pub font_sans: Option<&'static str>,
    pub color_text: Option<&'static str>,
    pub color_muted: Option<&'static str>,
    pub color_bg: Option<&'static str>,
    pub color_accent: Option<&'static str>,
}

impl TokenOverrides {
    /// 不做任何覆盖。
    pub const NONE: Self = Self {
        font_scale: 1.0,
        line_height: None,
        paragraph_indent_em: None,
        paragraph_spacing_em: None,
        font_serif: None,
        font_sans: None,
        color_text: None,
        color_muted: None,
        color_bg: None,
        color_accent: None,
    };
}

/// 模板包：编译期叠加到预设令牌与基础样式之上。
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateBundle {
    /// 模板标识（品类默认包为品类 id；精排模板为模板 id）。
    pub id: &'static str,
    /// 所属品类（决定 `abf-cat-*` class 与默认行为）。
    pub category: Category,
    /// 叠加在预设令牌上的覆盖。
    pub tokens: TokenOverrides,
    /// 是否在正文前生成扉页。
    pub title_page: bool,
    /// 是否默认竖排（vertical-rl）。
    pub vertical: bool,
    /// 模板专属块样式（Safe CSS Subset；作用域为 `body.abf-tpl-<id>`）。
    pub css: &'static str,
}

impl DesignTokens {
    /// 叠加模板令牌覆盖。
    pub fn with_overrides(mut self, o: &TokenOverrides) -> Self {
        if o.font_scale != 1.0 {
            let scale = |v: u16| ((f32::from(v) * o.font_scale).round() as u16).max(8);
            self.base_font_size = scale(self.base_font_size);
            self.size_small = scale(self.size_small);
            self.size_large = scale(self.size_large);
            self.size_h1 = scale(self.size_h1);
            self.size_h2 = scale(self.size_h2);
        }
        if let Some(v) = o.line_height {
            self.line_height = v;
        }
        if let Some(v) = o.paragraph_indent_em {
            self.paragraph_indent_em = v;
        }
        if let Some(v) = o.paragraph_spacing_em {
            self.paragraph_spacing_em = v;
        }
        if let Some(v) = o.font_serif {
            self.font_serif = v.to_string();
        }
        if let Some(v) = o.font_sans {
            self.font_sans = v.to_string();
        }
        if let Some(v) = o.color_text {
            self.color_text = v.to_string();
        }
        if let Some(v) = o.color_muted {
            self.color_muted = v.to_string();
        }
        if let Some(v) = o.color_bg {
            self.color_bg = v.to_string();
        }
        if let Some(v) = o.color_accent {
            self.color_accent = v.to_string();
        }
        self
    }
}

/// 内置精排模板（声明式数据）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemplateDef {
    /// 模板标识（`[style] template`）。
    pub id: &'static str,
    /// 所属家族。
    pub family: TemplateFamily,
    /// 所属品类（决定默认 class 与类别行为）。
    pub category: Category,
    /// 名称（中文, English）。
    pub name: (&'static str, &'static str),
    /// 版式说明（中文, English）。
    pub blurb: (&'static str, &'static str),
    /// 令牌覆盖。
    pub tokens: TokenOverrides,
    /// 是否生成扉页。
    pub title_page: bool,
    /// 是否默认竖排。
    pub vertical: bool,
    /// 模板专属块样式（作用域 `body.abf-tpl-<id>`）。
    pub css: &'static str,
}

const SERIF_SONG: &str = "'Source Han Serif SC','Noto Serif SC',serif";
const SERIF_KAITI: &str = "'LXGW WenKai','Kaiti SC','KaiTi','Noto Serif SC',serif";
const SERIF_GARAMOND: &str = "'EB Garamond','Source Han Serif SC','Noto Serif SC',serif";
const SANS_HEI: &str = "'Source Han Sans SC','Noto Sans SC',sans-serif";
const SANS_INTER: &str = "'Inter','Source Han Sans SC','Noto Sans SC',sans-serif";

impl TemplateDef {
    /// 全部内置模板（40 套，按家族分组顺序）。
    pub fn all() -> &'static [TemplateDef] {
        &TEMPLATES
    }

    /// 按家族筛选。
    pub fn by_family(family: TemplateFamily) -> impl Iterator<Item = &'static TemplateDef> {
        TEMPLATES.iter().filter(move |t| t.family == family)
    }

    /// 由标识解析模板；大小写不敏感。
    pub fn parse(s: &str) -> Option<&'static TemplateDef> {
        let s = s.trim().to_ascii_lowercase();
        TEMPLATES.iter().find(|t| t.id == s)
    }

    /// 该模板的模板包。
    pub fn bundle(&self) -> TemplateBundle {
        TemplateBundle {
            id: self.id,
            category: self.category,
            tokens: self.tokens,
            title_page: self.title_page,
            vertical: self.vertical,
            css: self.css,
        }
    }

    /// 推荐的 35 字族目录 ID：`(正文, 标题, 可选等宽/装饰)`。
    /// 导出时若本地已暂存对应字族，可一键启用 `@font-face` 嵌入，否则回退系统字体栈。
    pub fn recommended_font_ids(&self) -> (&'static str, &'static str, Option<&'static str>) {
        if let Some(id) = self.tokens.font_serif.or(self.tokens.font_sans) {
            if id.contains("LXGW WenKai") {
                return ("lxgw-wenkai", "noto-serif-cjk-sc", None);
            }
            if id.contains("EB Garamond") {
                return ("eb-garamond", "cinzel", None);
            }
            if id.contains("Inter") {
                return ("inter", "noto-sans-cjk-sc", Some("jetbrains-mono"));
            }
            if id.contains("Source Han Sans") || id.contains("Noto Sans") {
                return ("noto-sans-cjk-sc", "smiley-sans", Some("jetbrains-mono"));
            }
        }
        match self.family {
            TemplateFamily::Classic => {
                if self.vertical {
                    ("noto-serif-cjk-tc", "noto-serif-cjk-tc", Some("ma-shan-zheng"))
                } else {
                    ("noto-serif-cjk-sc", "source-serif-4", Some("eb-garamond"))
                }
            }
            TemplateFamily::Academic => {
                if self.vertical {
                    ("noto-serif-cjk-tc", "zhuque-fangsong", None)
                } else {
                    ("noto-serif-cjk-sc", "source-serif-4", Some("newsreader"))
                }
            }
            TemplateFamily::Genre => match self.category {
                Category::Poetry => ("lxgw-wenkai", "ma-shan-zheng", None),
                _ => ("noto-serif-cjk-sc", "smiley-sans", Some("lxgw-marker-gothic")),
            },
            TemplateFamily::Practical => ("noto-sans-cjk-sc", "inter", Some("jetbrains-mono")),
        }
    }
}

/// 解析 `[style] template`（或 BuildOptions.template）：空值回落品类默认包。
pub fn resolve_bundle(template: Option<&str>, category: Category) -> TemplateBundle {
    template
        .and_then(TemplateDef::parse)
        .map(TemplateDef::bundle)
        .unwrap_or_else(|| category.bundle())
}

/// 40 套内置精排模板（PRD v2.0 §4 模板矩阵）。
pub static TEMPLATES: [TemplateDef; 40] = [
    // ============================================================
    // 一、严肃文学与经典（10 套）
    // ============================================================
    TemplateDef {
        id: "penguin-minimal",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("企鹅平装极简", "Penguin Paperback Minimal"),
        blurb: ("暖白底、橙红点缀、克制标题", "Warm paper, orange accent, restrained headings"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#1f1f1f"),
            color_muted: Some("#6b6b6b"),
            color_bg: Some("#FBF8F3"),
            color_accent: Some("#E8622C"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(1.5),
            paragraph_spacing_em: Some(0.5),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-penguin-minimal h1 {\n  font-weight: normal;\n  letter-spacing: 0.12em;\n}\n\
              \n.abf-tpl-penguin-minimal h2 {\n  text-align: left;\n  font-weight: normal;\n  letter-spacing: 0.06em;\n}\n",
    },
    TemplateDef {
        id: "iwanami-vertical",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("岩波新书竖排", "Iwanami Shinsho Vertical"),
        blurb: ("竖排右起、紧凑行距、蓝色点缀", "Vertical-RL, tight leading, blue accent"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_accent: Some("#1F4E79"),
            color_bg: Some("#FFFFFF"),
            line_height: Some(1.8),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: true,
        css: ".abf-tpl-iwanami-vertical h1 {\n  letter-spacing: 0.08em;\n}\n",
    },
    TemplateDef {
        id: "classic-thread",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("古典线装", "Thread-bound Classic"),
        blurb: ("米黄纸色、楷体正文、线装题签", "Rice-paper tone, kai body, thread-bound title"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_KAITI),
            color_text: Some("#3b3226"),
            color_muted: Some("#776b59"),
            color_bg: Some("#F6F0E4"),
            color_accent: Some("#8C5A3C"),
            line_height: Some(1.95),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.2),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-classic-thread h1 {\n  border-top: 1px solid var(--abf-color-muted);\n  padding-top: 0.5em;\n  letter-spacing: 0.2em;\n}\n\
              \n.abf-tpl-classic-thread h2 {\n  letter-spacing: 0.12em;\n}\n",
    },
    TemplateDef {
        id: "modern-essay",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("现代散文留白", "Modern Essay Whitespace"),
        blurb: ("无衬线正文、宽行距、大留白", "Sans body, wide leading, generous whitespace"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#222222"),
            color_muted: Some("#757575"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#5B6770"),
            line_height: Some(2.0),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.9),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-modern-essay h1 {\n  font-weight: normal;\n  text-align: left;\n  letter-spacing: 0.04em;\n}\n\
              \n.abf-tpl-modern-essay h2 {\n  text-align: left;\n  font-weight: normal;\n}\n",
    },
    TemplateDef {
        id: "bilingual-translation",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("译作双语对照", "Bilingual Translation"),
        blurb: ("原文与译文分段对照、靛蓝点缀", "Source and translation paired, indigo accent"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#22252b"),
            color_muted: Some("#6b7280"),
            color_bg: Some("#FCFCFD"),
            color_accent: Some("#3B5B8C"),
            line_height: Some(1.8),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-bilingual-translation .abf-translation {\n  border-left: 2px solid var(--abf-color-accent);\n  padding-left: 0.6em;\n}\n",
    },
    TemplateDef {
        id: "short-story",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("短篇小说集", "Short Story Collection"),
        blurb: ("篇名居左、暗红点缀、篇篇起新页", "Left story titles, wine accent, each story starts a page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2b2320"),
            color_muted: Some("#7f7067"),
            color_bg: Some("#FCFAF7"),
            color_accent: Some("#8C3B3B"),
            line_height: Some(1.8),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.3),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-short-story h2 {\n  text-align: left;\n  break-before: page;\n}\n\
              \n.abf-tpl-short-story .abf-separator {\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "poetry-special",
        family: TemplateFamily::Classic,
        category: Category::Poetry,
        name: ("诗歌专排", "Poetry Special"),
        blurb: ("诗行居中按行排布、疏朗行距、附扉页", "Centered verse lines, airy leading, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#2f2a24"),
            color_muted: Some("#787165"),
            color_bg: Some("#FBF8F1"),
            color_accent: Some("#7A5C3E"),
            font_scale: 1.05,
            line_height: Some(2.0),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-poetry-special p {\n  text-indent: 0;\n}\n\
              \n.abf-tpl-poetry-special .abf-verse {\n  text-align: center;\n  margin: 1em 0 1.2em 0;\n  line-height: 2;\n}\n\
              \n.abf-tpl-poetry-special .abf-verse + .abf-verse {\n  margin-top: 0;\n}\n",
    },
    TemplateDef {
        id: "script-dialogue",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("剧本/对话体", "Script & Dialogue"),
        blurb: ("角色台词缩进、舞台指示灰色居中", "Indented dialogue, muted centered stage directions"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1f2328"),
            color_muted: Some("#6e7781"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#333333"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-script-dialogue .abf-dialogue {\n  margin-left: 2em;\n  text-indent: 0;\n}\n\
              \n.abf-tpl-script-dialogue .abf-stage-direction {\n  text-align: center;\n  color: var(--abf-color-muted);\n  font-style: italic;\n}\n",
    },
    TemplateDef {
        id: "masters-anthology",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("名家选集", "Masters Anthology"),
        blurb: ("古雅纸色、宽边距、选集题签", "Antique paper, generous margins, anthology title"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#33291e"),
            color_muted: Some("#7d6e59"),
            color_bg: Some("#FBF6EC"),
            color_accent: Some("#6B4F2A"),
            line_height: Some(1.9),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.3),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-masters-anthology h1 {\n  letter-spacing: 0.16em;\n}\n\
              \n.abf-tpl-masters-anthology blockquote, .abf-tpl-masters-anthology .abf-quote {\n  color: var(--abf-color-muted);\n}\n",
    },
    TemplateDef {
        id: "minimal-sketch",
        family: TemplateFamily::Classic,
        category: Category::Novel,
        name: ("极简白描", "Minimal Line"),
        blurb: ("纯白底、无衬线、细线分隔", "Pure white, sans body, hairline separators"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_INTER),
            color_text: Some("#111113"),
            color_muted: Some("#75757c"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#111113"),
            line_height: Some(1.75),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.9),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-minimal-sketch h1 {\n  font-weight: normal;\n  letter-spacing: 0.1em;\n}\n\
              \n.abf-tpl-minimal-sketch .abf-separator {\n  letter-spacing: 0.8em;\n}\n",
    },
    // ============================================================
    // 二、历史、人文与学术（10 套）
    // ============================================================
    TemplateDef {
        id: "historical-notes",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("史部考据（重注脚）", "Historical Scholarship"),
        blurb: ("小字号、紧凑行距、脚注突出", "Compact type, tight leading, prominent footnotes"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#33291e"),
            color_muted: Some("#7d6e58"),
            color_bg: Some("#FAF6EE"),
            color_accent: Some("#4B3B2A"),
            font_scale: 0.98,
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.2),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-historical-notes aside.abf-footnote {\n  border-left: 2px solid var(--abf-color-accent);\n}\n\
              \n.abf-tpl-historical-notes h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "social-science",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("社科专著", "Social Science Monograph"),
        blurb: ("段间留白不缩进、沉稳蓝灰、附扉页", "Flush paragraphs, calm blue-grey, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#1f2933"),
            color_muted: Some("#6b7280"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#243B53"),
            line_height: Some(1.75),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.5),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-social-science h1, .abf-tpl-social-science h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "philosophy",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("哲学思辨", "Philosophy"),
        blurb: ("宽行距、冷灰底、引文沉静", "Wide leading, cool grey paper, quiet quotes"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#26262b"),
            color_muted: Some("#73737c"),
            color_bg: Some("#FCFCFA"),
            color_accent: Some("#3F3F46"),
            line_height: Some(1.9),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.7),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-philosophy h1, .abf-tpl-philosophy h2 {\n  text-align: left;\n  font-weight: normal;\n}\n",
    },
    TemplateDef {
        id: "letters-diary",
        family: TemplateFamily::Academic,
        category: Category::Novel,
        name: ("书信/日记体", "Letters & Diary"),
        blurb: ("楷体手写感、暖纸底、日期居左", "Kai handwriting feel, warm paper, left dates"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_KAITI),
            color_text: Some("#3a2f26"),
            color_muted: Some("#7c6f5f"),
            color_bg: Some("#FBF7F1"),
            color_accent: Some("#7C5E4C"),
            line_height: Some(1.95),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-letters-diary h2 {\n  text-align: left;\n  font-weight: normal;\n}\n",
    },
    TemplateDef {
        id: "chronology",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("年表/纪事", "Chronicle & Chronology"),
        blurb: ("小字号、紧凑行距、条目左对齐", "Small type, tight leading, left-aligned entries"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1f2a2b"),
            color_muted: Some("#677576"),
            color_bg: Some("#F9FAFA"),
            color_accent: Some("#2F5D62"),
            font_scale: 0.95,
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-chronology h2 {\n  text-align: left;\n  border-left: 3px solid var(--abf-color-accent);\n  padding-left: 0.5em;\n}\n",
    },
    TemplateDef {
        id: "ancient-collation",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("古籍点校（竖排）", "Ancient Collation Vertical"),
        blurb: ("竖排右起、米黄纸色、楷体正文", "Vertical-RL, rice paper, kai body"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_KAITI),
            color_text: Some("#3b3226"),
            color_muted: Some("#786c5a"),
            color_bg: Some("#F7F1E3"),
            color_accent: Some("#5C3D2E"),
            line_height: Some(1.9),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.2),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: true,
        css: ".abf-tpl-ancient-collation h1 {\n  letter-spacing: 0.2em;\n}\n",
    },
    TemplateDef {
        id: "bilingual-academic",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("双语学术", "Bilingual Academic"),
        blurb: ("紧凑双语对照、深蓝点缀", "Compact bilingual pairing, navy accent"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#1f2933"),
            color_muted: Some("#64748b"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#1E3A5F"),
            font_scale: 0.95,
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-bilingual-academic .abf-translation {\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-small);\n}\n\
              \n.abf-tpl-bilingual-academic h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "biography",
        family: TemplateFamily::Academic,
        category: Category::Novel,
        name: ("人物传记", "Biography"),
        blurb: ("暖棕点缀、章节左对齐、附扉页", "Warm brown accent, left chapter heads, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2d2722"),
            color_muted: Some("#7b7064"),
            color_bg: Some("#FBF9F4"),
            color_accent: Some("#5A4632"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.3),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-biography h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "gazetteer",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("方志档案", "Gazetteer & Archive"),
        blurb: ("档案纸色、小字号、条目缩进", "Archive paper, small type, indented entries"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2a2f27"),
            color_muted: Some("#6d7366"),
            color_bg: Some("#F9F7F0"),
            color_accent: Some("#3E4E3A"),
            font_scale: 0.95,
            line_height: Some(1.7),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.25),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-gazetteer h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "proceedings",
        family: TemplateFamily::Academic,
        category: Category::Academic,
        name: ("论文集", "Proceedings"),
        blurb: ("篇首起新页、左对齐标题、附扉页", "Each paper starts a page, left titles, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#1f2430"),
            color_muted: Some("#6b7280"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#33415C"),
            font_scale: 0.95,
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.45),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-proceedings h1, .abf-tpl-proceedings h2 {\n  text-align: left;\n}\n\
              \n.abf-tpl-proceedings h2 {\n  break-before: page;\n}\n",
    },
    // ============================================================
    // 三、类型小说与轻阅读（12 套）
    // ============================================================
    TemplateDef {
        id: "suspense-cold",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("悬疑冷峻", "Suspense Noir"),
        blurb: ("冷灰蓝、紧凑行距、低饱和", "Cold slate blue, tight leading, low saturation"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1d1f2b"),
            color_muted: Some("#6b7280"),
            color_bg: Some("#FAFAFB"),
            color_accent: Some("#2B2D42"),
            line_height: Some(1.75),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-suspense-cold h1 {\n  letter-spacing: 0.18em;\n  font-weight: normal;\n}\n\
              \n.abf-tpl-suspense-cold h2 {\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "historical-saga",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("历史演义（章回）", "Historical Saga"),
        blurb: ("章回装饰线、暗红点缀、古雅纸色", "Chapter-rule ornaments, wine accent, antique paper"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2f261e"),
            color_muted: Some("#7d6d58"),
            color_bg: Some("#FBF4E8"),
            color_accent: Some("#7B2D26"),
            line_height: Some(1.9),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.3),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-historical-saga h2 {\n  border-top: 1px solid var(--abf-color-accent);\n  padding-top: 0.4em;\n  letter-spacing: 0.12em;\n}\n\
              \n.abf-tpl-historical-saga .abf-separator {\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "wuxia",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("武侠江湖", "Wuxia"),
        blurb: ("楷体正文、朱褐点缀、疏朗段距", "Kai body, vermilion-brown accent, airy paragraphs"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_KAITI),
            color_text: Some("#33261f"),
            color_muted: Some("#826c5f"),
            color_bg: Some("#FBF6EC"),
            color_accent: Some("#8B3A2F"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-wuxia h1 {\n  letter-spacing: 0.16em;\n}\n\
              \n.abf-tpl-wuxia h2 {\n  letter-spacing: 0.08em;\n}\n",
    },
    TemplateDef {
        id: "xuanhuan",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("东方玄幻", "Eastern Fantasy"),
        blurb: ("紫墨点缀、宋体正文、章首醒目", "Violet ink accent, Song body, bold chapter heads"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2a2433"),
            color_muted: Some("#756d84"),
            color_bg: Some("#F8F6FC"),
            color_accent: Some("#6D4C9F"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-xuanhuan h1 {\n  letter-spacing: 0.14em;\n}\n\
              \n.abf-tpl-xuanhuan h2 {\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "hard-scifi",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("硬科幻", "Hard Sci-Fi"),
        blurb: ("青蓝点缀、无衬线、精确克制", "Teal accent, sans body, precise and restrained"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_INTER),
            color_text: Some("#1b2426"),
            color_muted: Some("#657579"),
            color_bg: Some("#F7FAFA"),
            color_accent: Some("#0F766E"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-hard-scifi h1 {\n  letter-spacing: 0.1em;\n  font-weight: normal;\n}\n\
              \n.abf-tpl-hard-scifi h2 {\n  text-align: left;\n  letter-spacing: 0.06em;\n}\n",
    },
    TemplateDef {
        id: "cyberpunk",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("赛博朋克", "Cyberpunk"),
        blurb: ("暗底霓虹、高对比、冷色点缀", "Dark ground, neon accent, high contrast"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_INTER),
            color_text: Some("#E5E7EB"),
            color_muted: Some("#9CA3AF"),
            color_bg: Some("#0F0F17"),
            color_accent: Some("#22D3EE"),
            line_height: Some(1.65),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.45),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-cyberpunk h1 {\n  color: var(--abf-color-accent);\n  letter-spacing: 0.2em;\n}\n\
              \n.abf-tpl-cyberpunk h2 {\n  color: var(--abf-color-accent);\n  text-align: left;\n}\n",
    },
    TemplateDef {
        id: "light-novel",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("轻小说", "Light Novel"),
        blurb: ("段间留白、粉色点缀、附扉页", "Flush paragraphs, pink accent, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#2b2730"),
            color_muted: Some("#797381"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#EC4899"),
            line_height: Some(1.75),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-light-novel h2 {\n  text-align: left;\n  border-left: 4px solid var(--abf-color-accent);\n  padding-left: 0.5em;\n}\n",
    },
    TemplateDef {
        id: "urban-romance",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("都市言情", "Urban Romance"),
        blurb: ("玫瑰点缀、宋体正文、柔和纸色", "Rose accent, Song body, soft paper"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#2f2529"),
            color_muted: Some("#7f6e76"),
            color_bg: Some("#FFF9FA"),
            color_accent: Some("#C2416B"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-urban-romance h2 {\n  text-align: left;\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "system-panel",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("无限流/系统面板", "System Panel"),
        blurb: ("绿色点缀、面板式引文、段间留白", "Green accent, panel-style boxes, flush paragraphs"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1c2620"),
            color_muted: Some("#66776b"),
            color_bg: Some("#F7FBF7"),
            color_accent: Some("#16A34A"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.5),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-system-panel blockquote, .abf-tpl-system-panel .abf-quote {\n  border-left: 3px solid var(--abf-color-accent);\n  padding-left: 0.7em;\n  font-style: normal;\n}\n",
    },
    TemplateDef {
        id: "horror",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("灵异恐怖", "Horror Dark"),
        blurb: ("暗黑底、暗红点缀、压抑行距", "Dark ground, blood-red accent, claustrophobic leading"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_SONG),
            color_text: Some("#D6D3D1"),
            color_muted: Some("#8a857f"),
            color_bg: Some("#141412"),
            color_accent: Some("#B91C1C"),
            line_height: Some(1.8),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-horror h1 {\n  letter-spacing: 0.22em;\n}\n\
              \n.abf-tpl-horror h2 {\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "campus-youth",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("校园青春", "Campus Youth"),
        blurb: ("亮蓝点缀、无衬线、清爽行距", "Bright blue accent, sans body, fresh leading"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1f2a3a"),
            color_muted: Some("#667488"),
            color_bg: Some("#F8FAFF"),
            color_accent: Some("#2563EB"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.4),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-campus-youth h2 {\n  text-align: left;\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "epic-fantasy",
        family: TemplateFamily::Genre,
        category: Category::Novel,
        name: ("奇幻史诗", "Epic Fantasy"),
        blurb: ("琥珀点缀、宋体、卷首题签", "Amber accent, Song body, volume title"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#2e2619"),
            color_muted: Some("#7e6f57"),
            color_bg: Some("#FBF7EE"),
            color_accent: Some("#B45309"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(2.0),
            paragraph_spacing_em: Some(0.35),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-epic-fantasy h1 {\n  letter-spacing: 0.18em;\n}\n\
              \n.abf-tpl-epic-fantasy h2 {\n  letter-spacing: 0.08em;\n}\n",
    },
    // ============================================================
    // 四、实用、教材与技术（8 套）
    // ============================================================
    TemplateDef {
        id: "oreilly-tech",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("O'Reilly 技术书", "O'Reilly Tech"),
        blurb: ("红色点缀、无衬线、段间留白", "Red accent, sans body, flush paragraphs"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1f1f1f"),
            color_muted: Some("#6b6b6b"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#B91C1C"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-oreilly-tech h1 {\n  text-align: left;\n  letter-spacing: 0.02em;\n}\n\
              \n.abf-tpl-oreilly-tech h2 {\n  text-align: left;\n  border-top: 2px solid var(--abf-color-accent);\n  padding-top: 0.35em;\n}\n\
              \n.abf-tpl-oreilly-tech blockquote, .abf-tpl-oreilly-tech .abf-quote {\n  border-left: 3px solid var(--abf-color-accent);\n  padding-left: 0.6em;\n  font-style: normal;\n}\n",
    },
    TemplateDef {
        id: "programming-tutorial",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("编程教程（代码双模式）", "Programming Tutorial"),
        blurb: ("等宽代码、蓝色点缀、步骤清晰", "Monospace code, blue accent, clear steps"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1e242c"),
            color_muted: Some("#64748b"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#2563EB"),
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.5),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-programming-tutorial h2 {\n  text-align: left;\n}\n\
              \n.abf-tpl-programming-tutorial blockquote, .abf-tpl-programming-tutorial .abf-quote {\n  font-family: 'JetBrains Mono', monospace;\n  font-size: var(--abf-size-small);\n  font-style: normal;\n}\n",
    },
    TemplateDef {
        id: "textbook-exercises",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("教材/教辅（双色+习题框）", "Textbook & Workbook"),
        blurb: ("双色套印、章标题色条、习题/知识点框", "Two-color print, accent-bar heads, exercise boxes"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1f2933"),
            color_muted: Some("#64748b"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#1D4ED8"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.8),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-textbook-exercises h1, .abf-tpl-textbook-exercises h2 {\n  text-align: left;\n}\n\
              \n.abf-tpl-textbook-exercises h2 {\n  border-left: 4px solid var(--abf-color-accent);\n  padding-left: 0.5em;\n}\n\
              \n.abf-tpl-textbook-exercises .abf-exercise {\n  border-left: 3px solid var(--abf-color-accent);\n  background-color: #EFF6FF;\n  padding: 0.6em 0.8em;\n  margin: 0.8em 0;\n}\n\
              \n.abf-tpl-textbook-exercises .abf-knowledge {\n  border-left: 3px solid var(--abf-color-accent);\n  padding: 0.5em 0.8em;\n  margin: 0.8em 0;\n  color: var(--abf-color-text);\n}\n",
    },
    TemplateDef {
        id: "children-picture",
        family: TemplateFamily::Practical,
        category: Category::Children,
        name: ("童书/绘本（拼音注音）", "Children's Picture Book"),
        blurb: ("大字号、宽行距、字距舒展、附扉页", "Large type, wide leading, loose tracking, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_KAITI),
            color_text: Some("#2b2a33"),
            color_muted: Some("#747289"),
            color_bg: Some("#FFFDF7"),
            color_accent: Some("#F59E0B"),
            font_scale: 1.25,
            line_height: Some(2.1),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-children-picture p {\n  letter-spacing: 0.04em;\n}\n\
              \n.abf-tpl-children-picture .abf-verse {\n  text-align: center;\n  margin: 1em 0 1.2em 0;\n}\n",
    },
    TemplateDef {
        id: "business-finance",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("商业财经", "Business & Finance"),
        blurb: ("藏蓝点缀、无衬线、要点清晰", "Navy accent, sans body, clear key points"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_INTER),
            color_text: Some("#1f2933"),
            color_muted: Some("#6b7280"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#1F4E79"),
            line_height: Some(1.7),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.8),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-business-finance h1, .abf-tpl-business-finance h2 {\n  text-align: left;\n}\n\
              \n.abf-tpl-business-finance .abf-knowledge {\n  border-left: 3px solid var(--abf-color-accent);\n  padding-left: 0.7em;\n}\n",
    },
    TemplateDef {
        id: "magazine-columns",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("杂志/专栏合集（多栏网格）", "Magazine Columns"),
        blurb: ("双栏流式、紫罗兰点缀、小字号", "Two-column flow, violet accent, small type"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#22222a"),
            color_muted: Some("#747487"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#7C3AED"),
            font_scale: 0.95,
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.5),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-magazine-columns .abf-chapter {\n  column-count: 2;\n  columns: 2;\n}\n\
              \n.abf-tpl-magazine-columns h2 {\n  text-align: left;\n  color: var(--abf-color-accent);\n}\n",
    },
    TemplateDef {
        id: "manual-guide",
        family: TemplateFamily::Practical,
        category: Category::Textbook,
        name: ("操作手册/指南", "Manual & Guide"),
        blurb: ("步骤编号、青绿点缀、紧凑清晰", "Numbered steps, teal accent, crisp and compact"),
        tokens: TokenOverrides {
            font_serif: Some(SANS_HEI),
            color_text: Some("#1c2a2a"),
            color_muted: Some("#647878"),
            color_bg: Some("#FFFFFF"),
            color_accent: Some("#0F766E"),
            line_height: Some(1.65),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.6),
            ..TokenOverrides::NONE
        },
        title_page: false,
        vertical: false,
        css: ".abf-tpl-manual-guide h2 {\n  text-align: left;\n  border-left: 4px solid var(--abf-color-accent);\n  padding-left: 0.5em;\n}\n\
              \n.abf-tpl-manual-guide .abf-exercise {\n  border-left: 3px solid var(--abf-color-accent);\n  padding-left: 0.7em;\n}\n",
    },
    TemplateDef {
        id: "travel-album",
        family: TemplateFamily::Practical,
        category: Category::Novel,
        name: ("旅行游记/画册", "Travel & Album"),
        blurb: ("湖蓝点缀、疏朗段距、附扉页", "Lake-blue accent, airy paragraphs, title page"),
        tokens: TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_text: Some("#1f2b2e"),
            color_muted: Some("#647578"),
            color_bg: Some("#F7FAF9"),
            color_accent: Some("#0E7490"),
            line_height: Some(1.85),
            paragraph_indent_em: Some(0.0),
            paragraph_spacing_em: Some(0.7),
            ..TokenOverrides::NONE
        },
        title_page: true,
        vertical: false,
        css: ".abf-tpl-travel-album h1 {\n  letter-spacing: 0.14em;\n  font-weight: normal;\n}\n\
              \n.abf-tpl-travel-album h2 {\n  text-align: left;\n  color: var(--abf-color-accent);\n}\n",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_default_text_tokens_clear_contrast_on_their_own_background() {
        fn luminance(hex: &str) -> f64 {
            let hex = hex.strip_prefix('#').expect("six-digit hex color");
            assert_eq!(hex.len(), 6);
            let channel = |offset| {
                let s = f64::from(u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap()) / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
        }
        for template in TemplateDef::all() {
            let tokens = DesignTokens::default_simple().with_overrides(&template.tokens);
            let bg = luminance(&tokens.color_bg);
            for (name, fg_hex) in [("main", &tokens.color_text), ("muted", &tokens.color_muted)] {
                let fg = luminance(fg_hex);
                let ratio = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
                assert!(ratio >= 4.5, "{} {name}: {ratio:.3}:1", template.id);
            }
        }
    }

    #[test]
    fn parse_is_case_insensitive_and_rejects_unknown() {
        assert_eq!(Category::parse("Poetry"), Some(Category::Poetry));
        assert_eq!(Category::parse(" children "), Some(Category::Children));
        assert_eq!(Category::parse("comic"), None);
        assert_eq!(Category::default(), Category::Novel);
        for c in Category::ALL {
            assert_eq!(Category::parse(c.id()), Some(c));
        }
    }

    #[test]
    fn novel_bundle_is_a_no_op() {
        let b = Category::Novel.bundle();
        assert_eq!(b.tokens, TokenOverrides::NONE);
        assert!(!b.title_page);
        assert!(b.css.is_empty());
        assert_eq!(b.id, "novel");
        assert!(!b.vertical);
    }

    #[test]
    fn overrides_respect_user_base_size() {
        let base = DesignTokens::from_preset("simple").with_overrides(&Category::Children.bundle().tokens);
        // simple 预设 16px × 1.25 = 20px
        assert_eq!(base.base_font_size, 20);
        assert_eq!(base.line_height, 2.1);
        let scaled = DesignTokens::from_preset("simple")
            .with_overrides(&TokenOverrides {
                font_scale: 1.25,
                ..TokenOverrides::NONE
            });
        assert_eq!(scaled.base_font_size, 20);
    }

    #[test]
    fn overrides_apply_fonts_and_colors() {
        let t = DesignTokens::default_simple().with_overrides(&TokenOverrides {
            font_serif: Some(SERIF_GARAMOND),
            color_bg: Some("#0F0F17"),
            color_accent: Some("#22D3EE"),
            ..TokenOverrides::NONE
        });
        assert_eq!(t.font_serif, SERIF_GARAMOND);
        assert_eq!(t.color_bg, "#0F0F17");
        assert_eq!(t.color_accent, "#22D3EE");
    }

    #[test]
    fn category_css_stays_in_safe_subset() {
        let s = crate::LayoutSettings::default();
        for c in Category::ALL {
            let tokens = DesignTokens::default_simple().with_overrides(&c.bundle().tokens);
            let out = crate::StyleCompiler
                .compile_with(&tokens, &s, &c.bundle())
                .expect("品类样式应编译通过");
            if c == Category::Novel {
                assert!(!out.body_class.contains("abf-cat-"), "默认品类不添加 class");
            } else {
                assert!(out.body_class.contains(&c.body_class()));
            }
        }
    }

    #[test]
    fn template_matrix_has_40_unique_ids_in_four_families() {
        assert_eq!(TEMPLATES.len(), 40);
        let mut ids: Vec<&str> = TEMPLATES.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 40, "模板 id 必须唯一");
        let counts: Vec<usize> = TemplateFamily::ALL
            .iter()
            .map(|f| TemplateDef::by_family(*f).count())
            .collect();
        assert_eq!(counts, vec![10, 10, 12, 8], "四大家族模板数应与 PRD §4 一致");
        for t in &TEMPLATES {
            assert_eq!(TemplateDef::parse(&t.id.to_uppercase()).map(|x| x.id), Some(t.id));
            assert!(!t.name.0.is_empty() && !t.name.1.is_empty());
            assert!(!t.blurb.0.is_empty() && !t.blurb.1.is_empty());
        }
        assert!(TemplateDef::parse("no-such-template").is_none());
        assert_eq!(TemplateFamily::parse("Genre"), Some(TemplateFamily::Genre));
    }

    #[test]
    fn every_template_compiles_in_safe_subset() {
        let s = crate::LayoutSettings::default();
        for t in &TEMPLATES {
            let bundle = t.bundle();
            let tokens = DesignTokens::default_simple().with_overrides(&bundle.tokens);
            let out = crate::StyleCompiler
                .compile_with(&tokens, &s, &bundle)
                .unwrap_or_else(|e| panic!("模板 {} 样式编译失败: {e:?}", t.id));
            assert!(
                out.body_class.contains(&format!("abf-tpl-{}", t.id)),
                "模板 {} 应带 abf-tpl class",
                t.id
            );
            assert!(
                out.css.contains(&format!(".abf-tpl-{}", t.id)),
                "模板 {} 的专属样式应进入编译产物",
                t.id
            );
            // 每个模板的令牌覆盖必须真正产生差异（颜色或字体或行距/字号）。
            let differs = bundle.tokens != TokenOverrides::NONE;
            assert!(differs, "模板 {} 不应是空覆盖", t.id);
        }
    }

    #[test]
    fn resolve_bundle_prefers_template_then_category() {
        let b = resolve_bundle(Some("poetry-special"), Category::Novel);
        assert_eq!(b.id, "poetry-special");
        assert_eq!(b.category, Category::Poetry);
        assert!(b.title_page);
        let fallback = resolve_bundle(Some("missing"), Category::Academic);
        assert_eq!(fallback.id, "academic");
        let cat = resolve_bundle(None, Category::Children);
        assert_eq!(cat.id, "children");
        assert!(cat.title_page);
    }

    #[test]
    fn vertical_templates_flag_vertical() {
        let v: Vec<&str> = TEMPLATES.iter().filter(|t| t.vertical).map(|t| t.id).collect();
        assert!(v.contains(&"iwanami-vertical"));
        assert!(v.contains(&"ancient-collation"));
    }

    #[test]
    fn recommended_fonts_exist_in_catalog() {
        let catalog = include_str!("../../../tools/font-registry/catalog.json");
        let has_id = |id: &str| catalog.contains(&format!("\"id\": \"{id}\""));
        for t in &TEMPLATES {
            let (body, heading, extra) = t.recommended_font_ids();
            assert!(has_id(body), "{}: unknown body font {body}", t.id);
            assert!(has_id(heading), "{}: unknown heading font {heading}", t.id);
            if let Some(ex) = extra {
                assert!(has_id(ex), "{}: unknown extra font {ex}", t.id);
            }
        }
    }
}
