//! 颜色对比度计算（WCAG 2.1 SC 1.4.3）：相对亮度与对比度比。

/// 解析 `#rgb` / `#rrggbb` 为 RGB 三元组。
pub fn parse_hex(color: &str) -> Option<(u8, u8, u8)> {
    let s = color.trim().trim_start_matches('#');
    match s.len() {
        3 => {
            let r = u8::from_str_radix(&s[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&s[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&s[2..3].repeat(2), 16).ok()?;
            Some((r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

fn channel_linear(c: u8) -> f64 {
    let cs = c as f64 / 255.0;
    if cs <= 0.039_28 {
        cs / 12.92
    } else {
        ((cs + 0.055) / 1.055).powf(2.4)
    }
}

/// 相对亮度（WCAG 定义）。
pub fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    let (r, g, b) = rgb;
    0.2126 * channel_linear(r) + 0.7152 * channel_linear(g) + 0.0722 * channel_linear(b)
}

/// 两色对比度比（1.0 ~ 21.0）；无法解析返回 `None`。
pub fn contrast_ratio(fg: &str, bg: &str) -> Option<f64> {
    let a = relative_luminance(parse_hex(fg)?);
    let b = relative_luminance(parse_hex(bg)?);
    let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
    Some((hi + 0.05) / (lo + 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_and_long_hex() {
        assert_eq!(parse_hex("#000"), Some((0, 0, 0)));
        assert_eq!(parse_hex("#ffffff"), Some((255, 255, 255)));
        assert_eq!(parse_hex("zzz"), None);
    }

    #[test]
    fn black_on_white_is_max() {
        let r = contrast_ratio("#000000", "#ffffff").unwrap();
        assert!((r - 21.0).abs() < 0.01, "ratio={r}");
    }

    #[test]
    fn dark_gray_on_white_passes_aa() {
        // #222 on #fff ≈ 15.9:1，远超 4.5。
        let r = contrast_ratio("#222222", "#ffffff").unwrap();
        assert!(r > 4.5, "ratio={r}");
    }

    #[test]
    fn mid_gray_fails_aa() {
        // #888 on #fff ≈ 3.5:1，低于 4.5。
        let r = contrast_ratio("#888888", "#ffffff").unwrap();
        assert!(r < 4.5, "ratio={r}");
    }
}
