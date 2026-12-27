//! Briques de rendu : texte (ab_glyph), formes arrondies, ombres, blit d'icônes.
//! Tout est dessiné dans des Pixmap tiny-skia (RGBA prémultiplié).

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, LineJoin, Paint, Path, PathBuilder, Pixmap,
    Point, Rect, SpreadMode, Stroke, Transform,
};

use crate::config::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

/// Applique un facteur d'opacité à une couleur [r,g,b,a].
pub fn with_alpha(c: [u8; 4], opacity: f32) -> Color {
    let a = (c[3] as f32 * opacity.clamp(0.0, 1.5)).round().clamp(0.0, 255.0) as u8;
    rgba(c[0], c[1], c[2], a)
}

pub fn round_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.01 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn fill_round_rect(dst: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, paint: &Paint) {
    if let Some(path) = round_rect_path(x, y, w, h, r) {
        dst.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn clamp_corner_radii(w: f32, h: f32, r: [f32; 4]) -> [f32; 4] {
    if !(w > 0.0 && h > 0.0) {
        return [0.0; 4];
    }
    let m = (w.min(h) * 0.5).max(0.0);
    let mut out = r.map(|v| v.clamp(0.0, m));
    // Réduit proportionnellement si deux coins voisins se chevauchent sur un côté.
    let fit = |a: f32, b: f32, len: f32| {
        if a + b > len && a + b > 0.0 {
            len / (a + b)
        } else {
            1.0
        }
    };
    let k = fit(out[0], out[1], w)
        .min(fit(out[3], out[2], w))
        .min(fit(out[0], out[3], h))
        .min(fit(out[1], out[2], h));
    if k < 1.0 {
        for v in &mut out {
            *v *= k;
        }
    }
    out
}

/// Chemin rectangulaire aux 4 coins arrondis indépendamment (ordre : haut gauche,
/// haut droit, bas droit, bas gauche).
pub fn round_rect_path_corners(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> Option<Path> {
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let r = clamp_corner_radii(w, h, radii);
    if r.iter().all(|v| *v <= 0.01) {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let [tl, tr, br, bl] = r;
    let k = 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);
    pb.line_to(x + w - tr, y);
    if tr > 0.0 {
        pb.cubic_to(x + w - tr + k * tr, y, x + w, y + tr - k * tr, x + w, y + tr);
    }
    pb.line_to(x + w, y + h - br);
    if br > 0.0 {
        pb.cubic_to(x + w, y + h - br + k * br, x + w - br + k * br, y + h, x + w - br, y + h);
    }
    pb.line_to(x + bl, y + h);
    if bl > 0.0 {
        pb.cubic_to(x + bl - k * bl, y + h, x, y + h - bl + k * bl, x, y + h - bl);
    }
    pb.line_to(x, y + tl);
    if tl > 0.0 {
        pb.cubic_to(x, y + tl - k * tl, x + tl - k * tl, y, x + tl, y);
    }
    pb.close();
    pb.finish()
}

pub fn fill_round_rect_corners(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radii: [f32; 4],
    paint: &Paint,
) {
    if let Some(path) = round_rect_path_corners(x, y, w, h, radii) {
        dst.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub fn stroke_round_rect_corners(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radii: [f32; 4],
    color: Color,
    width: f32,
) {
    if let Some(path) = round_rect_path_corners(x, y, w, h, radii) {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(color);
        let stroke = Stroke {
            width,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        dst.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub fn fill_round_rect_color(dst: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color(color);
    fill_round_rect(dst, x, y, w, h, r, &paint);
}

pub fn stroke_round_rect(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Color,
    width: f32,
) {
    if let Some(path) = round_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(color);
        let stroke = Stroke {
            width,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        dst.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Dégradé linéaire vertical.
pub fn vgradient(x: f32, y0: f32, y1: f32, c0: Color, c1: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.anti_alias = true;
    if let Some(sh) = LinearGradient::new(
        Point::from_xy(x, y0),
        Point::from_xy(x, y1),
        vec![GradientStop::new(0.0, c0), GradientStop::new(1.0, c1)],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = sh;
    }
    paint
}

/// Dégradé linéaire quelconque.
pub fn lgradient(x0: f32, y0: f32, x1: f32, y1: f32, c0: Color, c1: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.anti_alias = true;
    if let Some(sh) = LinearGradient::new(
        Point::from_xy(x0, y0),
        Point::from_xy(x1, y1),
        vec![GradientStop::new(0.0, c0), GradientStop::new(1.0, c1)],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = sh;
    }
    paint
}

/// Ombre douce par empilement de rectangles arrondis translucides.
pub fn soft_shadow(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    base_alpha: f32,
    layers: i32,
    spread: f32,
) {
    if layers <= 0 || base_alpha <= 0.0 {
        return;
    }
    let n = layers as f32;
    for i in (0..layers).rev() {
        let fi = i as f32;
        let e = spread * (fi + 1.0);
        let a = base_alpha * (1.0 - fi / n).powf(1.6) / 1.8;
        let yoff = spread * 0.35 * (fi + 1.0) * 0.3;
        if let Some(path) = round_rect_path(
            x - e,
            y - e + yoff,
            w + 2.0 * e,
            h + 2.0 * e,
            radius + e,
        ) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(rgba(0, 0, 0, (a.clamp(0.0, 1.0) * 255.0) as u8));
            dst.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// Ombre douce à coins arrondis indépendamment (même principe que `soft_shadow`).
pub fn soft_shadow_corners(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radii: [f32; 4],
    base_alpha: f32,
    layers: i32,
    spread: f32,
) {
    if layers <= 0 || base_alpha <= 0.0 {
        return;
    }
    let n = layers as f32;
    for i in (0..layers).rev() {
        let fi = i as f32;
        let e = spread * (fi + 1.0);
        let a = base_alpha * (1.0 - fi / n).powf(1.6) / 1.8;
        let yoff = spread * 0.35 * (fi + 1.0) * 0.3;
        let r = radii.map(|v| v + e);
        if let Some(path) = round_rect_path_corners(x - e, y - e + yoff, w + 2.0 * e, h + 2.0 * e, r) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(rgba(0, 0, 0, (a.clamp(0.0, 1.0) * 255.0) as u8));
            dst.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// Pixel source (RGBA prémultiplié) avec échantillonnage bilinéaire; zéro hors bornes.
#[inline]
fn sample_bilinear(data: &[u8], w: i32, h: i32, u: f32, v: f32) -> [f32; 4] {
    if u < -1.0 || v < -1.0 || u > w as f32 || v > h as f32 {
        return [0.0; 4];
    }
    let u0 = u.floor() as i32;
    let v0 = v.floor() as i32;
    let fu = u - u0 as f32;
    let fv = v - v0 as f32;
    let get = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= w || y >= h {
            [0.0; 4]
        } else {
            let i = ((y * w + x) * 4) as usize;
            [
                data[i] as f32,
                data[i + 1] as f32,
                data[i + 2] as f32,
                data[i + 3] as f32,
            ]
        }
    };
    let p00 = get(u0, v0);
    let p10 = get(u0 + 1, v0);
    let p01 = get(u0, v0 + 1);
    let p11 = get(u0 + 1, v0 + 1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * fu;
        let bot = p01[c] + (p11[c] - p01[c]) * fu;
        out[c] = top + (bot - top) * fv;
    }
    out
}

#[inline]
fn blend_pixel(dst: &mut [u8], i: usize, src: [f32; 4]) {
    let sa = src[3] / 255.0;
    if sa <= 0.0 {
        return;
    }
    let inv = 1.0 - sa;
    for c in 0..4 {
        let d = dst[i + c] as f32;
        dst[i + c] = (src[c] + d * inv).clamp(0.0, 255.0) as u8;
    }
}

/// Dessine une image (prémultipliée) redimensionnée dans un rectangle, avec coins arrondis.
#[allow(clippy::too_many_arguments)]
pub fn blit_scaled(
    dst: &mut Pixmap,
    src: &Pixmap,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
    opacity: f32,
    corner_radius: f32,
) {
    if dw <= 0.0 || dh <= 0.0 || opacity <= 0.0 {
        return;
    }
    let opacity = opacity.clamp(0.0, 1.0);
    let (dw_i, dh_i) = (dst.width() as i32, dst.height() as i32);
    let x0 = (dx.floor() as i32).max(0);
    let y0 = (dy.floor() as i32).max(0);
    let x1 = ((dx + dw).ceil() as i32).min(dw_i);
    let y1 = ((dy + dh).ceil() as i32).min(dh_i);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    if sw <= 0 || sh <= 0 {
        return;
    }
    let sdata = src.data();
    let hw = dw * 0.5;
    let hh = dh * 0.5;
    let r = corner_radius.min(hw).min(hh).max(0.0);
    let cx = dx + hw;
    let cy = dy + hh;
    let (dwi, dhi) = (dst.width() as i32, dst.height() as i32);
    let _ = (dwi, dhi);
    let ddata = dst.data_mut();

    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        // couverture du coin arrondi (SDF)
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let mut cov = 1.0f32;
            if r > 0.01 {
                let qx = (fx - cx).abs() - (hw - r);
                let qy = (fy - cy).abs() - (hh - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let sd = outside + qx.max(qy).min(0.0) - r;
                cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
            }
            let u = ((fx - dx) / dw) * sw as f32 - 0.5;
            let v = ((fy - dy) / dh) * sh as f32 - 0.5;
            let s = sample_bilinear(sdata, sw, sh, u, v);
            let k = opacity * cov;
            if s[3] <= 0.0 && k <= 0.0 {
                continue;
            }
            let s = [s[0] * k, s[1] * k, s[2] * k, s[3] * k];
            let i = ((py * dw_i + px) * 4) as usize;
            blend_pixel(ddata, i, s);
        }
    }
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

fn luma_rgb(c: [u8; 3]) -> f32 {
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
}

fn custom_bg_rgb(custom_bg: &str) -> [u8; 3] {
    crate::config::parse_hex_color(custom_bg).unwrap_or([43, 47, 58])
}

/// Trame d'un dégradé horizontal fin pour les tuiles de thème.
pub fn theme_swatch_colors(
    theme: Theme,
    custom_bg: &str,
    custom_bg2: &str,
    gradient: bool,
) -> ([u8; 4], [u8; 4]) {
    match theme {
        Theme::Dark => ([20, 20, 20, 255], [20, 20, 20, 255]),
        Theme::Light => ([255, 255, 255, 255], [255, 255, 255, 255]),
        Theme::Custom => {
            let bg = custom_bg_rgb(custom_bg);
            if gradient {
                let bg2 = custom_bg_rgb(custom_bg2);
                (
                    [bg[0], bg[1], bg[2], 255],
                    [bg2[0], bg2[1], bg2[2], 255],
                )
            } else {
                let top = mix_rgb(bg, [255, 255, 255], 0.14);
                let bottom = mix_rgb(bg, [0, 0, 0], 0.22);
                (
                    [top[0], top[1], top[2], 255],
                    [bottom[0], bottom[1], bottom[2], 255],
                )
            }
        }
    }
}

/// Le fond du thème est-il clair (texte foncé dans les menus thémés) ?
pub fn theme_is_light(theme: Theme, custom_bg: &str, custom_bg2: &str, gradient: bool) -> bool {
    match theme {
        Theme::Dark => false,
        Theme::Light => true,
        Theme::Custom => {
            let a = custom_bg_rgb(custom_bg);
            if gradient {
                let b = custom_bg_rgb(custom_bg2);
                (luma_rgb(a) + luma_rgb(b)) * 0.5 > 150.0
            } else {
                luma_rgb(a) > 150.0
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub dock_top: [u8; 4],
    pub dock_bottom: [u8; 4],
    pub border: [u8; 4],
    pub dot: [u8; 4],
    pub dot_active: [u8; 4],
}

pub fn palette(
    theme: Theme,
    custom_bg: &str,
    custom_bg2: &str,
    gradient: bool,
) -> ThemePalette {
    match theme {
        Theme::Custom => {
            let c1 = custom_bg_rgb(custom_bg);
            let (top, bottom, bg_luma) = if gradient {
                let c2 = custom_bg_rgb(custom_bg2);
                (c1, c2, (luma_rgb(c1) + luma_rgb(c2)) * 0.5)
            } else {
                (
                    mix_rgb(c1, [255, 255, 255], 0.10),
                    mix_rgb(c1, [0, 0, 0], 0.18),
                    luma_rgb(c1),
                )
            };
            let dark = bg_luma < 140.0;
            let border: [u8; 4] = if dark {
                [255, 255, 255, 64]
            } else {
                [0, 0, 0, 66]
            };
            let dot: [u8; 4] = if dark {
                [255, 255, 255, 120]
            } else {
                [20, 26, 38, 130]
            };
            let dot_active: [u8; 4] = if dark {
                [140, 205, 255, 255]
            } else {
                [45, 110, 235, 255]
            };
            ThemePalette {
                dock_top: [top[0], top[1], top[2], 236],
                dock_bottom: [bottom[0], bottom[1], bottom[2], 236],
                border,
                dot,
                dot_active,
            }
        }
        Theme::Dark => ThemePalette {
            // Sombre : fond #141414.
            dock_top: [20, 20, 20, 255],
            dock_bottom: [20, 20, 20, 255],
            border: [255, 255, 255, 34],
            dot: [255, 255, 255, 120],
            dot_active: [95, 170, 255, 255],
        },
        Theme::Light => ThemePalette {
            // Clair : fond #FFFFFF.
            dock_top: [255, 255, 255, 255],
            dock_bottom: [255, 255, 255, 255],
            border: [0, 0, 0, 34],
            dot: [36, 44, 62, 120],
            dot_active: [58, 118, 235, 255],
        },
    }
}

pub struct Renderer {
    regular: Option<FontVec>,
    bold: Option<FontVec>,
}

impl Renderer {
    pub fn new() -> Self {
        let reg = load_first(&[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"]);
        let bold = load_first(&[
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ]);
        if reg.is_none() {
            crate::util::log("aucune police système trouvée (Segoe UI / Arial)");
        }
        Self {
            regular: reg,
            bold: bold.or_else(|| None),
        }
    }

    fn font(&self, bold: bool) -> Option<&FontVec> {
        if bold {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref()
        }
    }

    pub fn line_metrics(&self, bold: bool, size: f32) -> (f32, f32) {
        match self.font(bold) {
            Some(f) => {
                let s = f.as_scaled(PxScale::from(size.max(1.0)));
                (s.ascent(), s.descent())
            }
            None => (size * 0.8, -size * 0.2),
        }
    }

    pub fn text_width(&self, bold: bool, size: f32, text: &str) -> f32 {
        let Some(f) = self.font(bold) else {
            return 0.0;
        };
        let s = f.as_scaled(PxScale::from(size.max(1.0)));
        let mut x = 0.0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in text.chars() {
            let id = s.glyph_id(ch);
            if let Some(p) = prev {
                x += s.kern(p, id);
            }
            x += s.h_advance(id);
            prev = Some(id);
        }
        x
    }

    /// Dessine du texte sur la ligne de base `baseline`. Retourne la largeur du texte.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &self,
        dst: &mut Pixmap,
        bold: bool,
        size: f32,
        color: Color,
        x: f32,
        baseline: f32,
        align: Align,
        text: &str,
        opacity: f32,
    ) -> f32 {
        let Some(f) = self.font(bold) else {
            return 0.0;
        };
        if opacity <= 0.0 || text.is_empty() {
            return 0.0;
        }
        let s = f.as_scaled(PxScale::from(size.max(1.0)));
        let width = self.text_width(bold, size, text);
        let mut pen = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let cr = color.red();
        let cg = color.green();
        let cb = color.blue();
        let ca = color.alpha() * opacity.clamp(0.0, 1.0);
        let dw = dst.width() as i32;
        let dh = dst.height() as i32;
        let data = dst.data_mut();

        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in text.chars() {
            let id = s.glyph_id(ch);
            if let Some(p) = prev {
                pen += s.kern(p, id);
            }
            let glyph = id.with_scale_and_position(PxScale::from(size.max(1.0)), ab_glyph::point(pen, baseline));
            if let Some(og) = s.outline_glyph(glyph) {
                let bounds = og.px_bounds();
                og.draw(|gx, gy, cov| {
                    let a = cov * ca;
                    if a <= 0.0 {
                        return;
                    }
                    let px = bounds.min.x + gx as f32;
                    let py = bounds.min.y + gy as f32;
                    let ix = px.round() as i32;
                    let iy = py.round() as i32;
                    if ix < 0 || iy < 0 || ix >= dw || iy >= dh {
                        return;
                    }
                    let i = ((iy * dw + ix) * 4) as usize;
                    let src = [cr * a * 255.0, cg * a * 255.0, cb * a * 255.0, a * 255.0];
                    blend_pixel(data, i, src);
                });
            }
            pen += s.h_advance(id);
            prev = Some(id);
        }
        width
    }

    /// Icône de secours : tuile arrondie dégradée avec l'initiale du nom.
    pub fn letter_icon(&self, label: &str, size: u32) -> Pixmap {
        let size = size.max(32);
        let mut pix = Pixmap::new(size, size).unwrap();
        let s = size as f32;
        // fond
        let mut paint = lgradient(
            0.0,
            0.0,
            s,
            s,
            rgba(64, 132, 244, 255),
            rgba(118, 76, 230, 255),
        );
        fill_round_rect(&mut pix, 0.0, 0.0, s, s, s * 0.24, &paint);
        // reflet
        paint = vgradient(0.0, 0.0, s * 0.55, rgba(255, 255, 255, 58), rgba(255, 255, 255, 0));
        fill_round_rect(&mut pix, s * 0.06, s * 0.04, s * 0.88, s * 0.5, s * 0.18, &paint);
        // initiale
        let ch = label
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "?".to_string());
        let fs = s * 0.52;
        let (asc, desc) = self.line_metrics(true, fs);
        let baseline = s * 0.5 + (asc + desc) * 0.5;
        self.draw_text(
            &mut pix,
            true,
            fs,
            rgba(255, 255, 255, 245),
            s * 0.5,
            baseline,
            Align::Center,
            &ch,
            1.0,
        );
        pix
    }
}

fn load_first(paths: &[&str]) -> Option<FontVec> {
    for p in paths {
        if let Ok(data) = std::fs::read(p) {
            if let Ok(f) = FontVec::try_from_vec(data) {
                return Some(f);
            }
        }
    }
    None
}

