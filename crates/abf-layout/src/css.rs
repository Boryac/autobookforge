//! Safe CSS Subset 白名单与确定性样式编译器。

use crate::tokens::DesignTokens;
use crate::{Category, CssError, LayoutSettings, TemplateBundle};

/// 允许的 CSS 属性白名单（刻意收敛，避免任意样式注入）。
pub const SAFE_PROPERTIES: &[&str] = &[
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "font-variant",
    "line-height",
    "color",
    "background",
    "background-color",
    "text-align",
    "text-indent",
    "text-justify",
    "text-autospace",
    "text-orientation",
    "text-decoration",
    "letter-spacing",
    "word-spacing",
    "word-break",
    "line-break",
    "hyphens",
    "white-space",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "border-left",
    "border-top",
    "border-color",
    "orphans",
    "widows",
    "break-inside",
    "break-before",
    "break-after",
    "page-break-inside",
    "page-break-before",
    "page-break-after",
    "max-width",
    "min-width",
    "width",
    "height",
    "max-height",
    "display",
    "vertical-align",
    "writing-mode",
    "ruby-position",
    "ruby-align",
    "quotes",
    "list-style",
    "list-style-type",
    "columns",
    "column-count",
];

/// 判断属性是否在白名单内（CSS 自定义属性 `--*` 一律允许）。
pub fn is_safe_property(prop: &str) -> bool {
    let p = prop.trim();
    if p.starts_with("--") {
        return true;
    }
    SAFE_PROPERTIES.contains(&p)
}

/// 判断属性值是否安全（拒绝脚本与外部 url 注入）。
pub fn is_safe_value(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    !(v.contains("expression(") || v.contains("javascript:") || v.contains("url(http"))
}

/// 粗略校验一段 CSS 文本：逐行检查声明（以 `;` 结尾的行）。
pub fn validate_css(css: &str) -> Result<(), Vec<CssError>> {
    let mut errors = Vec::new();
    for line in css.lines() {
        let trimmed = line.trim();
        if !trimmed.ends_with(';') {
            continue; // 选择器 / 花括号 / 注释 / at-rule 行
        }
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        let prop = &trimmed[..colon];
        let value = &trimmed[colon + 1..trimmed.len() - 1];
        if !is_safe_property(prop) {
            errors.push(CssError::UnsafeProperty(prop.trim().to_string()));
        }
        if !is_safe_value(value) {
            errors.push(CssError::UnsafeValue(prop.trim().to_string()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// 编译后的样式产物。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledStyles {
    /// 完整 CSS 文本。
    pub css: String,
    /// 应施加在 `<body>` 上的文档级 class（CJK / 竖排 / 双语）。
    pub body_class: String,
    /// 生成的特殊块 class 清单。
    pub class_names: Vec<String>,
}

/// 确定性样式编译器。
#[derive(Debug, Clone, Copy, Default)]
pub struct StyleCompiler;

impl StyleCompiler {
    /// 依据令牌与布局设置编译 CSS（默认品类）。
    pub fn compile(
        &self,
        tokens: &DesignTokens,
        settings: &LayoutSettings,
    ) -> Result<CompiledStyles, Vec<CssError>> {
        self.compile_with(tokens, settings, &Category::Novel.bundle())
    }

    /// 依据令牌、布局设置与品类模板包编译 CSS：品类专属样式追加在基础样式之后，
    /// 默认品类（Novel）不改变任何产物。
    pub fn compile_with(
        &self,
        tokens: &DesignTokens,
        settings: &LayoutSettings,
        bundle: &TemplateBundle,
    ) -> Result<CompiledStyles, Vec<CssError>> {
        let vars = tokens.css_variables();

        let mut css = String::new();
        css.push_str(":root {\n  ");
        css.push_str(&vars);
        css.push_str("\n}\n");

        // 基础与排印约束（Reflowable，不硬控分页）。
        css.push_str(
            "html {\n  font-size: var(--abf-base-size);\n}\n\
body {\n  margin: 0;\n  color: var(--abf-color-text);\n  background-color: var(--abf-color-bg);\n  font-family: var(--abf-font-serif);\n  line-height: var(--abf-line-height);\n  text-align: justify;\n}\n\
p {\n  margin: 0 0 var(--abf-para-space) 0;\n  text-indent: var(--abf-indent);\n  line-break: strict;\n  word-break: normal;\n  text-justify: inter-ideograph;\n  hyphens: auto;\n  orphans: 2;\n  widows: 2;\n  break-inside: auto;\n}\n\
h1 {\n  font-size: var(--abf-size-h1);\n  font-weight: bold;\n  line-height: 1.3;\n  margin: 1.2em 0 0.6em 0;\n  text-align: center;\n  break-after: avoid;\n}\n\
h2 {\n  font-size: var(--abf-size-h2);\n  font-weight: bold;\n  line-height: 1.35;\n  margin: 1em 0 0.5em 0;\n  break-after: avoid;\n}\n\
h3, h4, h5, h6 {\n  font-size: var(--abf-size-large);\n  font-weight: bold;\n  margin: 0.8em 0 0.4em 0;\n  break-after: avoid;\n}\n\
blockquote, .abf-quote {\n  margin: 0.8em 2em 0.8em 2em;\n  color: var(--abf-color-muted);\n  font-style: italic;\n}\n\
.abf-separator {\n  margin: 1em 0 1em 0;\n  text-align: center;\n  color: var(--abf-color-muted);\n  letter-spacing: 0.5em;\n}\n\
.abf-verse {\n  margin: 0.4em 0 0.8em 0;\n  text-indent: 0;\n  line-height: 1.7;\n  break-inside: avoid;\n}\n\
img {\n  max-width: 100%;\n  height: auto;\n}\n\
.abf-ruby rt {\n  font-size: 0.5em;\n  line-height: 1;\n  ruby-position: over;\n}\n\
.abf-bilingual .abf-translation {\n  display: block;\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-small);\n  margin-top: 0.2em;\n}\n\
.abf-special {\n  margin: 0.6em 0 0.6em 0;\n  padding-left: 0.8em;\n  border-left: 3px solid var(--abf-color-accent);\n  color: var(--abf-color-muted);\n}\n\
.abf-vertical {\n  writing-mode: vertical-rl;\n  text-orientation: upright;\n}\
\na.abf-noteref {\n  text-decoration: none;\n  vertical-align: super;\n  font-size: 0.75em;\n  color: var(--abf-color-accent);\n  margin: 0 0.1em 0 0.1em;\n}\
\naside.abf-footnote {\n  margin-top: 0.6em;\n  margin-bottom: 0.6em;\n  padding-left: 0.8em;\n  border-left: 2px solid var(--abf-color-accent);\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-small);\n}\
\naside.abf-footnote .abf-footnote-back {\n  text-decoration: none;\n  color: var(--abf-color-accent);\n}\
\n.abf-footnotes-title {\n  margin-top: 1.6em;\n  font-size: var(--abf-size-large);\n  font-weight: bold;\n  break-before: page;\n}\
\nsection.abf-colophon {\n  margin-top: 6em;\n  text-align: center;\n}\
\n.abf-colophon-title {\n  font-size: var(--abf-size-h2);\n  font-weight: bold;\n}\
\n.abf-colophon-subtitle {\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-large);\n  text-indent: 0;\n}\
\n.abf-colophon-author {\n  text-indent: 0;\n}\
\n.abf-colophon-row {\n  text-indent: 0;\n  font-size: var(--abf-size-small);\n  margin-top: 0.4em;\n  margin-bottom: 0.4em;\n}\
\n.abf-colophon-label {\n  color: var(--abf-color-muted);\n  margin-right: 0.6em;\n}\
\n.abf-colophon-rights {\n  text-indent: 0;\n  font-size: var(--abf-size-small);\n  color: var(--abf-color-muted);\n  margin-top: 1.6em;\n}\
\n.abf-colophon-brand {\n  text-indent: 0;\n  font-size: var(--abf-size-small);\n  color: var(--abf-color-accent);\n  margin-top: 3em;\n}\n\
\n.abf-title-page {\n  margin-top: 30%;\n  text-align: center;\n  break-after: page;\n}\n\
\n.abf-title-page-author {\n  text-indent: 0;\n  color: var(--abf-color-muted);\n  margin-top: 1.2em;\n}\n\
\n.abf-title-page-subtitle {\n  text-indent: 0;\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-large);\n  margin-top: 0.4em;\n}\n",
        );

        // 语义块：剧本对白 / 舞台指示 / 教材组件 / 侧边注。
        css.push_str(
            ".abf-dialogue {\n  margin: 0.35em 0 0.35em 0;\n  text-indent: 0;\n}\n\
             .abf-stage-direction {\n  margin: 0.4em 0 0.4em 0;\n  text-indent: 0;\n  text-align: center;\n  color: var(--abf-color-muted);\n  font-style: italic;\n}\n\
             .abf-exercise {\n  margin: 0.8em 0 0.8em 0;\n  padding: 0.5em 0.8em 0.5em 0.8em;\n  border-left: 3px solid var(--abf-color-accent);\n  text-indent: 0;\n  break-inside: avoid;\n}\n\
             .abf-knowledge {\n  margin: 0.8em 0 0.8em 0;\n  padding: 0.5em 0.8em 0.5em 0.8em;\n  border-left: 3px solid var(--abf-color-accent);\n  text-indent: 0;\n  break-inside: avoid;\n}\n\
             .abf-sidebar {\n  margin: 0.6em 0 0.6em 1.2em;\n  padding-left: 0.6em;\n  border-left: 2px solid var(--abf-color-muted);\n  color: var(--abf-color-muted);\n  font-size: var(--abf-size-small);\n  text-indent: 0;\n}\n",
        );

        // 品类专属块样式（作用域为 body.abf-cat-<id>）。
        if !bundle.css.is_empty() {
            css.push('\n');
            css.push_str(bundle.css);
        }

        // CJK 版面增强。
        css.push_str(
            ".abf-cjk p {\n  text-autospace: ideograph-alpha ideograph-numeric;\n}\n",
        );

        // 打印约束（Reflowable 的软约束，交由阅读器分页）。
        css.push_str(
            "@media print {\n  body {\n    margin: 0;\n  }\n  h1, h2, h3 {\n    break-after: avoid;\n  }\n  p {\n    orphans: 2;\n    widows: 2;\n  }\n}\n",
        );

        validate_css(&css)?;

        let mut classes = vec![
            "abf-quote".to_string(),
            "abf-separator".to_string(),
            "abf-verse".to_string(),
            "abf-dialogue".to_string(),
            "abf-stage-direction".to_string(),
            "abf-exercise".to_string(),
            "abf-knowledge".to_string(),
            "abf-sidebar".to_string(),
            "abf-ruby".to_string(),
            "abf-bilingual".to_string(),
            "abf-translation".to_string(),
            "abf-special".to_string(),
            "abf-vertical".to_string(),
            "abf-noteref".to_string(),
            "abf-footnote".to_string(),
            "abf-footnotes-title".to_string(),
            "abf-colophon".to_string(),
            "abf-title-page".to_string(),
        ];

        let mut body_classes = vec!["abf-cjk".to_string()];
        if bundle.category != Category::Novel {
            body_classes.push(bundle.category.body_class());
        }
        if bundle.id != bundle.category.id() {
            let tpl_class = format!("abf-tpl-{}", bundle.id);
            body_classes.push(tpl_class.clone());
            classes.push(tpl_class);
        }
        if settings.vertical {
            body_classes.push("abf-vertical".to_string());
            classes.push("abf-vertical".to_string());
        }
        if settings.enable_bilingual {
            body_classes.push("abf-bilingual".to_string());
        }

        Ok(CompiledStyles {
            css,
            body_class: body_classes.join(" "),
            class_names: classes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_accepts_known_and_custom() {
        assert!(is_safe_property("orphans"));
        assert!(is_safe_property("--abf-base-size"));
        assert!(!is_safe_property("behavior"));
        assert!(!is_safe_property("position"));
    }

    #[test]
    fn value_rejects_script() {
        assert!(!is_safe_value("expression(alert(1))"));
        assert!(!is_safe_value("url(http://evil)"));
        assert!(is_safe_value("var(--abf-color-text)"));
    }

    #[test]
    fn compiled_css_has_typographic_constraints() {
        let t = DesignTokens::default_simple();
        let s = LayoutSettings::default();
        let out = StyleCompiler.compile(&t, &s).expect("应编译通过");
        assert!(out.css.contains("orphans: 2;"));
        assert!(out.css.contains("widows: 2;"));
        assert!(out.css.contains("break-inside"));
        assert!(out.css.contains("line-break: strict;"));
        assert!(out.body_class.contains("abf-cjk"));
    }

    #[test]
    fn vertical_adds_body_class() {
        let t = DesignTokens::default_simple();
        let s = LayoutSettings {
            vertical: true,
            enable_ruby: true,
            enable_bilingual: true,
        };
        let out = StyleCompiler.compile(&t, &s).unwrap();
        assert!(out.body_class.contains("abf-vertical"));
        assert!(out.body_class.contains("abf-bilingual"));
    }

    #[test]
    fn all_generated_declarations_are_safe() {
        let t = DesignTokens::from_preset("classic");
        let s = LayoutSettings::default();
        let out = StyleCompiler.compile(&t, &s).unwrap();
        assert!(validate_css(&out.css).is_ok());
    }
}
