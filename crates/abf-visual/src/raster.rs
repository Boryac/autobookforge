//! 位图精加工：Luminance-to-Alpha 抠图、边缘羽化、自适应融合、矢量化。
//!
//! 面向「公版扫描图 / AI 生图」等位图资产在进书前的统一精加工流水线，纯 Rust
//! 实现、零外部依赖、确定性可复现：
//!
//! 1. [`luminance_to_alpha`]：按亮度生成透明度蒙版（浅底 → 透明，深线 → 不透明）；
//! 2. [`feather_alpha`]：自适应边缘羽化（梯度越大羽化越强，避免生硬锯齿）；
//! 3. [`fuse_adaptive`]：按亮度自适应融合底图与细节层；
//! 4. [`trace_to_svg`] / [`Vectorizer`]：把蒙版矢量化成 `currentColor` 描边 SVG，
//!    便于随主题换色。外层可再接 vtracer（M3）实现更高质量曲线拟合，本阶段以
//!    内置边界描摹 [`BuiltinVectorizer`] 保证零依赖可用。

/// Luminance-to-Alpha 选项。
#[derive(Debug, Clone, Copy)]
pub struct AlphaOptions {
    /// 是否反转：`true` 时浅色背景透明、深色前景不透明（默认）。
    pub invert: bool,
    /// 低于该亮度视为全透明（0..=255）。
    pub floor: u8,
    /// 高于该亮度视为全不透明（0..=255）。
    pub ceil: u8,
    /// gamma 校正（>1 压暗，<1 提亮）。
    pub gamma: f32,
}

impl Default for AlphaOptions {
    fn default() -> Self {
        Self {
            invert: true,
            floor: 0,
            ceil: 255,
            gamma: 1.0,
        }
    }
}

/// 边缘羽化选项。
#[derive(Debug, Clone, Copy)]
pub struct FeatherOptions {
    /// 羽化半径（像素）。
    pub radius: u32,
    /// 羽化强度（0..=1，1 为完全采用模糊值）。
    pub strength: f32,
}

impl Default for FeatherOptions {
    fn default() -> Self {
        Self {
            radius: 2,
            strength: 0.85,
        }
    }
}

/// 自适应融合选项。
#[derive(Debug, Clone, Copy)]
pub struct FuseOptions {
    /// 亮度阈值（0..=255）：底图亮度高于该值的区域更多采用细节层。
    pub luma_threshold: u8,
    /// 细节层增益（1.0 为等比）。
    pub detail_gain: f32,
}

impl Default for FuseOptions {
    fn default() -> Self {
        Self {
            luma_threshold: 128,
            detail_gain: 1.0,
        }
    }
}

/// 矢量化选项。
#[derive(Debug, Clone, Copy)]
pub struct VectorizeOptions {
    /// 二值化阈值（alpha >= 阈值 视为前景）。
    pub threshold: u8,
    /// 坐标缩放（放大描摹粒度；1.0 保持原尺寸）。
    pub scale: f64,
    /// 描边宽度。
    pub stroke_width: f64,
}

impl Default for VectorizeOptions {
    fn default() -> Self {
        Self {
            threshold: 128,
            scale: 1.0,
            stroke_width: 1.0,
        }
    }
}

fn clamp_u8(v: f32) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

/// 按亮度生成透明蒙版：输出与原图等长的 `w*h` 个 alpha 字节。
///
/// `luma` 为逐像素灰度（0=黑，255=白）。`invert=true` 时亮度越低越不透明，
/// 适合「白纸黑字 / 黑底白线」的抠图；`false` 时亮度越高越不透明。
pub fn luminance_to_alpha(luma: &[u8], opts: &AlphaOptions) -> Vec<u8> {
    let (floor, ceil) = (
        opts.floor.min(opts.ceil) as f32,
        opts.ceil.max(opts.floor) as f32,
    );
    let span = (ceil - floor).max(1.0);
    let gamma = if opts.gamma > 0.0 { opts.gamma } else { 1.0 };
    luma
        .iter()
        .map(|&l| {
            let mut x = ((l as f32 - floor) / span).clamp(0.0, 1.0);
            x = x.powf(gamma);
            if opts.invert {
                x = 1.0 - x;
            }
            clamp_u8(x * 255.0)
        })
        .collect()
}

/// 可分离盒式模糊（边界钳制）。
fn box_blur(src: &[u8], w: usize, h: usize, radius: u32) -> Vec<u8> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius as usize;
    let mut tmp = vec![0u8; src.len()];
    // 水平。
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            let lo = x.saturating_sub(r);
            let hi = (x + r).min(w - 1);
            for xx in lo..=hi {
                sum += src[row + xx] as u32;
                cnt += 1;
            }
            tmp[row + x] = (sum / cnt.max(1)) as u8;
        }
    }
    // 垂直。
    let mut out = vec![0u8; src.len()];
    for y in 0..h {
        let lo = y.saturating_sub(r);
        let hi = (y + r).min(h - 1);
        for x in 0..w {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for yy in lo..=hi {
                sum += tmp[yy * w + x] as u32;
                cnt += 1;
            }
            out[y * w + x] = (sum / cnt.max(1)) as u8;
        }
    }
    out
}

/// 梯度幅值（简单中心差分，0..=255）用于自适应羽化权重。
fn gradient_magnitude(alpha: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut grad = vec![0u8; alpha.len()];
    if w < 2 || h < 2 {
        return grad;
    }
    for y in 0..h {
        for x in 0..w {
            let xl = x.saturating_sub(1);
            let xr = (x + 1).min(w - 1);
            let yt = y.saturating_sub(1);
            let yb = (y + 1).min(h - 1);
            let gx = alpha[y * w + xr] as i32 - alpha[y * w + xl] as i32;
            let gy = alpha[yb * w + x] as i32 - alpha[yt * w + x] as i32;
            let mag = ((gx * gx + gy * gy) as f32).sqrt().min(255.0);
            grad[y * w + x] = mag as u8;
        }
    }
    grad
}

/// 自适应边缘羽化：在梯度大的边缘处按 `strength` 混入模糊值，平坦区保持原值。
pub fn feather_alpha(alpha: &[u8], w: usize, h: usize, opts: &FeatherOptions) -> Vec<u8> {
    if opts.radius == 0 || alpha.len() != w * h {
        return alpha.to_vec();
    }
    let blurred = box_blur(alpha, w, h, opts.radius);
    let grad = gradient_magnitude(alpha, w, h);
    let strength = opts.strength.clamp(0.0, 1.0);
    let mut out = vec![0u8; alpha.len()];
    for i in 0..alpha.len() {
        // 边缘权重：梯度越大越羽化。
        let t = (grad[i] as f32 / 255.0) * strength;
        let a = alpha[i] as f32;
        let b = blurred[i] as f32;
        out[i] = clamp_u8(a * (1.0 - t) + b * t);
    }
    out
}

/// 按亮度自适应融合底图与细节层。`base`、`detail` 需等长且为 `w*h`。
pub fn fuse_adaptive(base: &[u8], detail: &[u8], w: usize, h: usize, opts: &FuseOptions) -> Vec<u8> {
    let n = base.len().min(detail.len());
    let mut out = vec![0u8; n];
    if n == 0 || w * h == 0 {
        return out;
    }
    let thr = opts.luma_threshold as f32;
    let gain = if opts.detail_gain > 0.0 { opts.detail_gain } else { 1.0 };
    for i in 0..n {
        let b = base[i] as f32;
        // 底图越亮（细节多）→ 越采用细节层；越暗 → 越保留底图。
        let t = if b >= thr {
            ((b - thr) / (255.0 - thr).max(1.0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (detail.get(i).copied().unwrap_or(base[i]) as f32) * gain;
        out[i] = clamp_u8(b * (1.0 - t) + d.min(255.0) * t);
    }
    out
}

/// 矢量化接口：把 alpha 蒙版转为 SVG 文本（`fill`/`stroke` 使用 `currentColor`）。
pub trait Vectorizer {
    /// 生成 SVG 字符串。
    fn vectorize(&self, alpha: &[u8], w: usize, h: usize, opts: &VectorizeOptions) -> String;
}

/// 内置边界描摹矢量化器（零依赖）：对前景/背景边界逐段描摹成 `currentColor` 描边路径。
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltinVectorizer;

impl Vectorizer for BuiltinVectorizer {
    fn vectorize(&self, alpha: &[u8], w: usize, h: usize, opts: &VectorizeOptions) -> String {
        let mut d = String::new();
        let inside = |x: usize, y: usize| -> bool { alpha[y * w + x] >= opts.threshold };
        let s = opts.scale;
        let pt = |x: f64, y: f64, d: &mut String| {
            d.push_str(&format!("{:.2} {:.2} ", x * s, y * s));
        };
        for y in 0..h {
            for x in 0..w {
                if !inside(x, y) {
                    continue;
                }
                let fx = x as f64;
                let fy = y as f64;
                // 每条暴露边画一段 M...L...：上。
                if y == 0 || !inside(x, y - 1) {
                    d.push_str("M ");
                    pt(fx, fy, &mut d);
                    d.push_str("L ");
                    pt(fx + 1.0, fy, &mut d);
                }
                // 下。
                if y + 1 >= h || !inside(x, y + 1) {
                    d.push_str("M ");
                    pt(fx, fy + 1.0, &mut d);
                    d.push_str("L ");
                    pt(fx + 1.0, fy + 1.0, &mut d);
                }
                // 左。
                if x == 0 || !inside(x - 1, y) {
                    d.push_str("M ");
                    pt(fx, fy, &mut d);
                    d.push_str("L ");
                    pt(fx, fy + 1.0, &mut d);
                }
                // 右。
                if x + 1 >= w || !inside(x + 1, y) {
                    d.push_str("M ");
                    pt(fx + 1.0, fy, &mut d);
                    d.push_str("L ");
                    pt(fx + 1.0, fy + 1.0, &mut d);
                }
            }
        }
        let vw = (w as f64 * s).max(1.0);
        let vh = (h as f64 * s).max(1.0);
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {vw:.2} {vh:.2}\" preserveAspectRatio=\"xMidYMid meet\">\n\
<path d=\"{d}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{sw:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n\
</svg>\n",
            w = vw,
            h = vh,
            d = d.trim_end(),
            sw = opts.stroke_width
        )
    }
}

/// 便捷：用内置矢量化器把蒙版转 SVG。
pub fn trace_to_svg(alpha: &[u8], w: usize, h: usize, opts: &VectorizeOptions) -> String {
    BuiltinVectorizer.vectorize(alpha, w, h, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luminance_invert_maps_black_opaque_white_transparent() {
        let luma = [0u8, 128, 255];
        let a = luminance_to_alpha(&luma, &AlphaOptions::default());
        assert_eq!(a[0], 255); // 黑 → 不透明
        assert_eq!(a[2], 0); // 白 → 透明
        assert!(a[1] > 100 && a[1] < 160);
    }

    #[test]
    fn luminance_no_invert_reverses() {
        let luma = [0u8, 255];
        let opts = AlphaOptions {
            invert: false,
            ..AlphaOptions::default()
        };
        let a = luminance_to_alpha(&luma, &opts);
        assert_eq!(a[0], 0);
        assert_eq!(a[1], 255);
    }

    #[test]
    fn feather_softens_step_edge() {
        // 4x3：左半黑右半白，形成竖向台阶。
        let (w, h) = (4, 3);
        let mut alpha = vec![0u8; w * h];
        for y in 0..h {
            for x in 2..w {
                alpha[y * w + x] = 255;
            }
        }
        let out = feather_alpha(&alpha, w, h, &FeatherOptions { radius: 1, strength: 1.0 });
        // 边缘像素应出现中间过渡值。
        assert!(out.iter().any(|&v| v > 0 && v < 255));
        assert_eq!(out.len(), alpha.len());
    }

    #[test]
    fn feather_noop_for_zero_radius() {
        let alpha = vec![10u8, 20, 30, 40];
        let out = feather_alpha(&alpha, 2, 2, &FeatherOptions { radius: 0, strength: 1.0 });
        assert_eq!(out, alpha);
    }

    #[test]
    fn fuse_bright_regions_take_detail() {
        let base = vec![0u8, 200];
        let detail = vec![255u8, 255];
        let out = fuse_adaptive(&base, &detail, 2, 1, &FuseOptions::default());
        assert_eq!(out[0], 0); // 暗区保留底图
        assert!(out[1] > base[1]); // 亮区向细节层靠拢
    }

    #[test]
    fn trace_produces_currentcolor_svg() {
        let w = 3;
        let h = 3;
        let mut alpha = vec![0u8; 9];
        alpha[4] = 255; // 中心一个前景像素
        let svg = trace_to_svg(&alpha, w, h, &VectorizeOptions::default());
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("stroke=\"currentColor\""));
        assert!(svg.contains("preserveAspectRatio=\"xMidYMid meet\""));
        assert!(svg.contains("<path"));
    }

    #[test]
    fn trace_empty_mask_has_no_paths() {
        let alpha = vec![0u8; 4];
        let svg = trace_to_svg(&alpha, 2, 2, &VectorizeOptions::default());
        assert!(svg.contains("<path d=\"\""));
    }
}
