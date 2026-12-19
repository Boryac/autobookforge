//! 品类模板包（TemplateBundle）：把「品类」声明式地映射为令牌覆盖、扉页开关与
//! 品类专属块样式。纯数据、无 IO；由 [`crate::StyleCompiler`] 在预设令牌之上叠加。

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

    /// 该品类的模板包。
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
            category: self,
            tokens,
            title_page,
            css,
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
}

impl TokenOverrides {
    /// 不做任何覆盖。
    pub const NONE: Self = Self {
        font_scale: 1.0,
        line_height: None,
        paragraph_indent_em: None,
        paragraph_spacing_em: None,
    };
}

/// 品类模板包。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemplateBundle {
    pub category: Category,
    /// 叠加在预设令牌上的覆盖。
    pub tokens: TokenOverrides,
    /// 是否在正文前生成扉页。
    pub title_page: bool,
    /// 品类专属块样式（Safe CSS Subset；作用域为 `body.abf-cat-<id>`）。
    pub css: &'static str,
}

impl DesignTokens {
    /// 叠加品类模板的令牌覆盖。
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
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
