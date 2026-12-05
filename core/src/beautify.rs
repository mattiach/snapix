//! Beautify: the finished screenshot placed on a background, with padding, rounded
//! corners, a soft shadow, an optional border and window frame, on a canvas of a chosen aspect.
//! A render pass after the document (`export::flatten`): it never touches the editing model.
//! Sizes are in pixels of the content at 100 %; `scale` draws a smaller preview with the same look.

use serde::{Deserialize, Serialize};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, Rect,
    SpreadMode, Stroke, Transform,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Background {
    /// Transparent (PNG keeps it; JPEG flattens it on white).
    None,
    Solid {
        color: [u8; 3],
    },
    /// From `from` to `to` along `angle` degrees (0 = left to right, 90 = top to bottom).
    Gradient {
        from: [u8; 3],
        to: [u8; 3],
        angle: f32,
    },
    /// The Windows wallpaper, cover-fitted and blurred (the app supplies its pixels).
    Wallpaper {
        blur: f32,
    },
    /// An image file, cover-fitted and blurred (the app supplies its pixels).
    Image {
        path: String,
        blur: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Aspect {
    /// Also what 9:16 "story" (removed) reads as: a saved style or preset that used it still loads.
    #[serde(alias = "story")]
    Free,
    /// 16:9 (presentations, YouTube thumbnails).
    Wide,
    /// 4:3.
    Classic,
    /// 1:1.
    Square,
    /// 4:5 (Instagram portrait).
    Portrait,
    /// 2:1 (X / Twitter cards).
    Banner,
}

impl Aspect {
    pub const ALL: &'static [Aspect] = &[
        Aspect::Free,
        Aspect::Wide,
        Aspect::Classic,
        Aspect::Square,
        Aspect::Portrait,
        Aspect::Banner,
    ];

    /// Width / height; None = free.
    pub fn ratio(self) -> Option<f32> {
        Some(match self {
            Aspect::Free => return None,
            Aspect::Wide => 16.0 / 9.0,
            Aspect::Classic => 4.0 / 3.0,
            Aspect::Square => 1.0,
            Aspect::Portrait => 4.0 / 5.0,
            Aspect::Banner => 2.0,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowFrame {
    None,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub background: Background,
    pub padding: f32,
    pub radius: f32,
    /// Shadow blur; 0 = no shadow.
    pub shadow: f32,
    pub shadow_opacity: f32,
    /// Downward offset of the shadow.
    pub shadow_offset: f32,
    /// Border width; 0 = none.
    pub border: f32,
    pub border_color: [u8; 4],
    pub aspect: Aspect,
    pub frame: WindowFrame,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            background: Background::Gradient {
                from: [124, 77, 255],
                to: [0, 176, 255],
                angle: 45.0,
            },
            padding: 64.0,
            radius: 12.0,
            shadow: 40.0,
            shadow_opacity: 0.45,
            shadow_offset: 14.0,
            border: 0.0,
            border_color: [255, 255, 255, 90],
            aspect: Aspect::Free,
            frame: WindowFrame::None,
        }
    }
}

/// Height of the fake title bar at 100 %.
pub const BAR: f32 = 36.0;
/// Largest canvas side (a 4K capture with big padding and a 9:16 aspect stays well under it).
pub const MAX_SIDE: u32 = 16384;

impl Style {
    /// Values kept in their ranges (a hand-edited file can hold anything).
    pub fn clamped(&self) -> Style {
        let mut s = self.clone();
        let fin = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        s.padding = fin(s.padding, 0.0, 2000.0);
        s.radius = fin(s.radius, 0.0, 500.0);
        s.shadow = fin(s.shadow, 0.0, 400.0);
        s.shadow_opacity = fin(s.shadow_opacity, 0.0, 1.0);
        s.shadow_offset = fin(s.shadow_offset, -400.0, 400.0);
        s.border = fin(s.border, 0.0, 100.0);
        match &mut s.background {
            Background::Wallpaper { blur } | Background::Image { blur, .. } => *blur = fin(*blur, 0.0, 200.0),
            Background::Gradient { angle, .. } => *angle = fin(*angle, -360.0, 360.0),
            _ => {}
        }
        s
    }
}

impl Style {
    /// Every size multiplied by `k` (a preview rendered from content already scaled by `k`).
    pub fn scaled(&self, k: f32) -> Style {
        let mut s = self.clamped();
        s.padding *= k;
        s.radius *= k;
        s.shadow *= k;
        s.shadow_offset *= k;
        s.border *= k;
        if let Background::Wallpaper { blur } | Background::Image { blur, .. } = &mut s.background {
            *blur *= k;
        }
        s
    }
}

/// Where things go on the canvas, for content `w`×`h` drawn at `scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub canvas: (u32, u32),
    /// The "window": content plus title bar.
    pub window: (f32, f32, f32, f32),
    /// The content inside it.
    pub content: (f32, f32, f32, f32),
}

pub fn layout(w: u32, h: u32, style: &Style, scale: f32) -> Layout {
    let s = style.clamped();
    let (cw, ch) = (w as f32 * scale, h as f32 * scale);
    let bar = if s.frame == WindowFrame::None { 0.0 } else { BAR * scale };
    let (ww, wh) = (cw, ch + bar);
    let pad = s.padding * scale;
    let (mut cvw, mut cvh) = (ww + 2.0 * pad, wh + 2.0 * pad);
    if let Some(r) = s.aspect.ratio() {
        if cvw / cvh < r {
            cvw = cvh * r;
        } else {
            cvh = cvw / r;
        }
    }
    let (cvw, cvh) = (
        (cvw.round() as u32).clamp(1, MAX_SIDE),
        (cvh.round() as u32).clamp(1, MAX_SIDE),
    );
    // centred, on whole pixels so the content stays pixel-exact at 100 %
    let wx = ((cvw as f32 - ww) / 2.0).round();
    let wy = ((cvh as f32 - wh) / 2.0).round();
    Layout {
        canvas: (cvw, cvh),
        window: (wx, wy, ww, wh),
        content: (wx, wy + bar, cw, ch),
    }
}

/// A rounded rectangle (cubic corners).
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r == 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let k = r * (1.0 - 0.552_284_8);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

/// Three box-blur passes (≈ Gaussian, σ ≈ radius / 2) on interleaved `ch`-channel data, in place.
pub fn box_blur(buf: &mut [u8], w: usize, h: usize, ch: usize, radius: f32) {
    let r = (radius / 2.0).round() as usize;
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    for _ in 0..3 {
        pass(buf, &mut tmp, w, h, ch, r, true);
        pass(&tmp, buf, w, h, ch, r, false);
    }
}

/// One running-sum pass, edges clamped; `horizontal` from `src` rows into `dst`.
fn pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, ch: usize, r: usize, horizontal: bool) {
    let (n, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| {
        if horizontal {
            (line * w + i) * ch
        } else {
            (i * w + line) * ch
        }
    };
    let div = (2 * r + 1) as u32;
    let mut sum = vec![0u32; ch];
    for line in 0..lines {
        sum.iter_mut().for_each(|s| *s = 0);
        for k in 0..=2 * r {
            let i = (k as isize - r as isize).clamp(0, n as isize - 1) as usize;
            for c in 0..ch {
                sum[c] += src[at(line, i) + c] as u32;
            }
        }
        for i in 0..n {
            for c in 0..ch {
                dst[at(line, i) + c] = ((sum[c] + div / 2) / div) as u8;
            }
            let out = (i as isize - r as isize).clamp(0, n as isize - 1) as usize;
            let inn = (i + r + 1).min(n - 1);
            for c in 0..ch {
                sum[c] = sum[c] + src[at(line, inn) + c] as u32 - src[at(line, out) + c] as u32;
            }
        }
    }
}

fn premultiplied(rgba: &[u8], w: u32, h: u32) -> Option<Pixmap> {
    let mut v = rgba.to_vec();
    crate::edit::render::premultiply(&mut v);
    Pixmap::from_vec(v, tiny_skia::IntSize::from_wh(w, h)?)
}

/// Cover-fit `img` (straight RGBA) to `w`×`h`, blurred: the background picture.
fn cover(img: &(u32, u32, Vec<u8>), w: u32, h: u32, blur: f32) -> Option<Pixmap> {
    let (iw, ih) = (img.0 as f32, img.1 as f32);
    let s = (w as f32 / iw).max(h as f32 / ih);
    let (sw, sh) = (((iw * s).round() as u32).max(w), ((ih * s).round() as u32).max(h));
    let resized = crate::resample::resize(&crate::pixels::Pixels::Rgba8(img.2.clone()), (img.0, img.1), (sw, sh));
    let rgba = crate::pixels::rgba8(resized);
    let (ox, oy) = (((sw - w) / 2) as usize, ((sh - h) / 2) as usize);
    let mut v = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let s = ((oy + y) * sw as usize + ox) * 4;
        v[y * w as usize * 4..(y + 1) * w as usize * 4].copy_from_slice(&rgba[s..s + w as usize * 4]);
    }
    crate::edit::render::premultiply(&mut v);
    box_blur(&mut v, w as usize, h as usize, 4, blur);
    Pixmap::from_vec(v, tiny_skia::IntSize::from_wh(w, h)?)
}

fn color(c: [u8; 3]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], 255)
}

/// Draw `content` (straight RGBA, `w`×`h`) with `style` at `scale`. `picture` = the background
/// image's pixels for Wallpaper/Image backgrounds (straight RGBA); without it they draw nothing.
/// Returns straight RGBA of `layout(..).canvas`.
pub fn render(
    content: &[u8],
    w: u32,
    h: u32,
    style: &Style,
    scale: f32,
    picture: Option<&(u32, u32, Vec<u8>)>,
) -> Option<(u32, u32, Vec<u8>)> {
    let s = style.clamped();
    let l = layout(w, h, &s, scale);
    let (cvw, cvh) = l.canvas;
    let mut pm = Pixmap::new(cvw, cvh)?;
    let full = Rect::from_xywh(0.0, 0.0, cvw as f32, cvh as f32)?;
    // 1. background
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    match &s.background {
        Background::None => {}
        Background::Solid { color: c } => pm.fill(color(*c)),
        Background::Gradient { from, to, angle } => {
            let (cx, cy) = (cvw as f32 / 2.0, cvh as f32 / 2.0);
            let (sn, cs) = angle.to_radians().sin_cos();
            // the gradient line spans the canvas' projection on its direction
            let half = (cvw as f32 * cs.abs() + cvh as f32 * sn.abs()) / 2.0;
            paint.shader = LinearGradient::new(
                Point::from_xy(cx - cs * half, cy - sn * half),
                Point::from_xy(cx + cs * half, cy + sn * half),
                vec![GradientStop::new(0.0, color(*from)), GradientStop::new(1.0, color(*to))],
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            pm.fill_rect(full, &paint, Transform::identity(), None);
        }
        Background::Wallpaper { blur } | Background::Image { blur, .. } => {
            if let Some(img) = picture.filter(|p| p.0 > 0 && p.1 > 0)
                && let Some(bg) = cover(img, cvw, cvh, blur * scale)
            {
                pm.draw_pixmap(0, 0, bg.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }
        }
    }
    let (wx, wy, ww, wh) = l.window;
    let r = s.radius * scale;
    let window = rounded(wx, wy, ww, wh, r)?;
    // 2. shadow: the window's shape, blurred, below it
    if s.shadow > 0.0 && s.shadow_opacity > 0.0 {
        let mut m = Mask::new(cvw, cvh)?;
        m.fill_path(
            &window,
            FillRule::Winding,
            true,
            Transform::from_translate(0.0, s.shadow_offset * scale),
        );
        let mut a = m.data().to_vec();
        box_blur(&mut a, cvw as usize, cvh as usize, 1, s.shadow * scale);
        let k = s.shadow_opacity;
        let mut sh: Vec<u8> = Vec::with_capacity(a.len() * 4);
        for v in a {
            sh.extend_from_slice(&[0, 0, 0, (v as f32 * k).round() as u8]);
        }
        let shadow = Pixmap::from_vec(sh, tiny_skia::IntSize::from_wh(cvw, cvh)?)?;
        pm.draw_pixmap(
            0,
            0,
            shadow.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    // 3. the window, clipped to its rounded shape: title bar, then the content
    let mut clip = Mask::new(cvw, cvh)?;
    clip.fill_path(&window, FillRule::Winding, true, Transform::identity());
    let (cx, cy, cw, ch) = l.content;
    if s.frame != WindowFrame::None {
        let (bar_c, dot_c) = match s.frame {
            WindowFrame::Dark => ([40, 40, 46], [96, 96, 104]),
            _ => ([236, 236, 240], [190, 190, 198]),
        };
        let mut p = Paint {
            anti_alias: true,
            ..Default::default()
        };
        p.set_color(color(bar_c));
        pm.fill_rect(
            Rect::from_xywh(wx, wy, ww, cy - wy)?,
            &p,
            Transform::identity(),
            Some(&clip),
        );
        p.set_color(color(dot_c));
        // only the dots that fit in the bar (a narrow capture has room for fewer)
        for i in (0..3).filter(|i| (24.0 + 20.0 * *i as f32) * scale <= ww - 6.0 * scale) {
            let dot = PathBuilder::from_circle(
                wx + (18.0 + 20.0 * i as f32) * scale,
                wy + BAR * scale / 2.0,
                6.0 * scale,
            );
            if let Some(dot) = dot {
                pm.fill_path(&dot, &p, FillRule::Winding, Transform::identity(), Some(&clip));
            }
        }
    }
    let content_pm = if scale == 1.0 {
        premultiplied(content, w, h)?
    } else {
        let (sw, sh) = ((cw.round() as u32).max(1), (ch.round() as u32).max(1));
        let small = crate::resample::resize(&crate::pixels::Pixels::Rgba8(content.to_vec()), (w, h), (sw, sh));
        premultiplied(&crate::pixels::rgba8(small), sw, sh)?
    };
    pm.draw_pixmap(
        cx as i32,
        cy as i32,
        content_pm.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&clip),
    );
    // 4. border, inside the window's edge
    if s.border > 0.0 && s.border_color[3] > 0 {
        let bw = s.border * scale;
        if let Some(edge) = rounded(wx + bw / 2.0, wy + bw / 2.0, ww - bw, wh - bw, (r - bw / 2.0).max(0.0)) {
            let mut p = Paint {
                anti_alias: true,
                ..Default::default()
            };
            let c = s.border_color;
            p.set_color(Color::from_rgba8(c[0], c[1], c[2], c[3]));
            pm.stroke_path(
                &edge,
                &p,
                &Stroke {
                    width: bw,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    let mut out = pm.take();
    crate::edit::render::unpremultiply(&mut out);
    Some((cvw, cvh, out))
}

/// HSL → sRGB (h in degrees, s and l in 0..1).
fn hsl(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// (hue degrees, saturation, lightness) of an sRGB colour.
fn to_hsl(p: &[u8]) -> (f32, f32, f32) {
    let [r, g, b] = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
    let h = if mx == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s, l)
}

/// Auto-style: a gradient from the screenshot's dominant hue (a blue if it has hardly any colour),
/// lighter behind dark screenshots and darker behind light ones; padding from its size.
pub fn auto(content: &[u8], w: u32, h: u32) -> Style {
    let n = (w as usize * h as usize).max(1);
    let step = (n / 20_000).max(1);
    let mut bins = [0f32; 36];
    let (mut light, mut count) = (0f32, 0f32);
    for p in content.chunks_exact(4).step_by(step) {
        if p[3] < 128 {
            continue;
        }
        let (hu, s, l) = to_hsl(p);
        light += l;
        count += 1.0;
        // colourful pixels vote for their hue; greys and near-black/white don't
        if s > 0.25 && (0.15..0.9).contains(&l) {
            bins[(hu / 10.0) as usize % 36] += s;
        }
    }
    let l = if count > 0.0 { light / count } else { 0.5 };
    let colourful: f32 = bins.iter().sum();
    let hue = if count > 0.0 && colourful / count > 0.03 {
        let (i, _) = bins
            .iter()
            .enumerate()
            .fold((0, 0.0), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
        i as f32 * 10.0 + 5.0
    } else {
        215.0
    };
    let bg = if l > 0.6 { 0.42 } else { 0.62 };
    Style {
        background: Background::Gradient {
            from: hsl(hue + 18.0, 0.62, bg),
            to: hsl(hue - 28.0, 0.7, bg - 0.12),
            angle: 45.0,
        },
        padding: (0.06 * w.max(h) as f32).round().clamp(24.0, 160.0),
        ..Style::default()
    }
}

/// Last style, whether Beautify is on, and the saved presets: `beautify.toml` in the data folder
/// (app-owned; `settings.toml` stays the user's file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    pub enabled: bool,
    pub last: Style,
    #[serde(rename = "preset")]
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(flatten)]
    pub style: Style,
}

impl Saved {
    /// Never fails: a broken file gives the defaults (with the reason).
    pub fn from_toml(text: &str) -> (Saved, Option<String>) {
        match toml::from_str::<Saved>(text) {
            Ok(mut s) => {
                s.last = s.last.clamped();
                for p in &mut s.presets {
                    p.style = p.style.clamped();
                    p.name = p.name.chars().take(12).collect();
                }
                s.presets.truncate(10);
                (s, None)
            }
            Err(e) => (Saved::default(), Some(e.to_string())),
        }
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Add or replace the preset called `name`.
    pub fn save_preset(&mut self, name: &str, style: &Style) {
        let name: String = name.trim().chars().take(12).collect();
        if name.is_empty() {
            return;
        }
        let p = Preset {
            name: name.clone(),
            style: style.clamped(),
        };
        match self.presets.iter_mut().find(|x| x.name == name) {
            Some(x) => *x = p,
            None => self.presets.push(p),
        }
    }

    /// Add presets read from a file: one with the same name is replaced. How many were added.
    pub fn import_presets(&mut self, list: Vec<Preset>) -> usize {
        let n = list.len();
        let mut count = 0;
        for p in list {
            if self.presets.iter().all(|saved| saved.name != p.name) && self.presets.len() >= 10 {
                break;
            }
            if p.name.trim().is_empty() {
                continue;
            }
            self.save_preset(&p.name, &p.style);
            count += 1;
        }
        count.min(n)
    }
}

/// The presets file (Export / Import in Beautify), JSON so it can be read and shared:
/// `{"format": "snapix-presets", "version": 1, "presets": [{"name": …, "background": …, …}]}`.
#[derive(Serialize, Deserialize)]
struct PresetsFile {
    format: String,
    version: u32,
    presets: Vec<Preset>,
}

const PRESETS_FORMAT: &str = "snapix-presets";

pub fn presets_to_json(presets: &[Preset]) -> String {
    let f = PresetsFile {
        format: PRESETS_FORMAT.into(),
        version: 1,
        presets: presets.to_vec(),
    };
    serde_json::to_string_pretty(&f).unwrap_or_default()
}

/// The presets of a file written by `presets_to_json` (values clamped to their ranges, names
/// trimmed, unnamed ones dropped). Another JSON file, or a newer version, is an error.
pub fn presets_from_json(text: &str) -> Result<Vec<Preset>, String> {
    let f: PresetsFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if f.format != PRESETS_FORMAT {
        return Err(format!("not a Snapix presets file ({:?})", f.format));
    }
    if f.version > 1 {
        return Err(format!("presets file version {} is newer than this Snapix", f.version));
    }
    Ok(f.presets
        .into_iter()
        .filter_map(|p| {
            let name: String = p.name.trim().chars().take(12).collect();
            (!name.is_empty()).then(|| Preset {
                name,
                style: p.style.clamped(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_aspect_reads_as_free_and_keeps_the_file() {
        // a beautify.toml from a version that still had the 9:16 "story" aspect
        let text = "enabled = true\n[last]\npadding = 290.0\naspect = \"story\"\n\n[[preset]]\nname = \"Mine\"\naspect = \"story\"\npadding = 12.0\n";
        let (s, err) = Saved::from_toml(text);
        assert_eq!(err, None, "the file is still read");
        assert_eq!(s.last.aspect, Aspect::Free);
        assert_eq!(s.last.padding, 290.0, "the rest of the style is kept");
        assert_eq!(
            (s.presets.len(), s.presets[0].style.aspect),
            (1, Aspect::Free),
            "the preset too"
        );
        assert!(
            !Aspect::ALL.iter().any(|a| a.ratio() == Some(9.0 / 16.0)),
            "9:16 is not offered"
        );
    }

    #[test]
    fn presets_export_and_import() {
        let mut a = Saved::default();
        a.save_preset("Blue", &Style::default());
        let warm = Style {
            background: Background::Solid { color: [240, 120, 40] },
            padding: 64.0,
            ..Style::default()
        };
        a.save_preset("Warm", &warm);
        let json = presets_to_json(&a.presets);
        assert!(json.contains("\"format\": \"snapix-presets\""), "{json}");
        let back = presets_from_json(&json).unwrap();
        assert_eq!(back, a.presets, "round trip");
        // importing replaces a preset of the same name, adds the others
        let mut b = Saved::default();
        b.save_preset("Warm", &Style::default());
        b.save_preset("Mine", &Style::default());
        assert_eq!(b.import_presets(back), 2);
        let names: Vec<&str> = b.presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Warm", "Mine", "Blue"]);
        assert_eq!(b.presets[0].style, warm.clamped(), "replaced by the imported one");
        // values out of range are clamped, unnamed presets dropped, a BOM is fine
        let odd = "\u{feff}{\"format\":\"snapix-presets\",\"version\":1,\"presets\":[{\"name\":\" X \",\"padding\":99999},{\"name\":\"  \"}]}";
        let p = presets_from_json(odd).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "X");
        assert_eq!(
            p[0].style,
            Style {
                padding: 99999.0,
                ..Style::default()
            }
            .clamped()
        );
        // not ours, newer, not JSON
        assert!(presets_from_json("{\"format\":\"other\",\"version\":1,\"presets\":[]}").is_err());
        assert!(presets_from_json("{\"format\":\"snapix-presets\",\"version\":2,\"presets\":[]}").is_err());
        assert!(presets_from_json("padding = 3").is_err());
    }

    fn checker(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                if (i % w / 4 + i / w / 4).is_multiple_of(2) {
                    [250, 250, 250, 255]
                } else {
                    [20, 120, 220, 255]
                }
            })
            .collect()
    }

    fn hash(img: &(u32, u32, Vec<u8>)) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in img.0.to_le_bytes().iter().chain(&img.1.to_le_bytes()).chain(&img.2) {
            h = (h ^ *b as u64).wrapping_mul(0x100_0000_01b3);
        }
        h
    }

    fn golden(name: &str, img: &(u32, u32, Vec<u8>), expected: u64) {
        if let Some(dir) = std::env::var_os("SNAPIX_GOLDEN_DIR") {
            let mut v = Vec::new();
            {
                let mut e = png::Encoder::new(&mut v, img.0, img.1);
                e.set_color(png::ColorType::Rgba);
                e.set_depth(png::BitDepth::Eight);
                e.write_header().unwrap().write_image_data(&img.2).unwrap();
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("beautify-{name}.png")), v).unwrap();
        }
        let got = hash(img);
        assert_eq!(
            got, expected,
            "golden {name}: hash {got:#018x} (SNAPIX_GOLDEN_DIR=<folder> to see it)"
        );
    }

    #[test]
    fn a_scaled_style_matches_a_scaled_render_in_size() {
        let s = Style {
            frame: WindowFrame::Dark,
            ..Style::default()
        };
        assert_eq!(
            layout(50, 30, &s.scaled(0.5), 1.0).canvas.0,
            layout(100, 60, &s, 0.5).canvas.0
        );
    }

    #[test]
    fn layout_padding_aspect_and_frame() {
        let mut s = Style {
            padding: 10.0,
            ..Style::default()
        };
        let l = layout(100, 50, &s, 1.0);
        assert_eq!(l.canvas, (120, 70));
        assert_eq!(l.content, (10.0, 10.0, 100.0, 50.0));
        s.aspect = Aspect::Square;
        let l = layout(100, 50, &s, 1.0);
        assert_eq!(l.canvas, (120, 120), "grown to square, never cropped");
        assert_eq!(l.content.1, 35.0, "centred vertically");
        s.aspect = Aspect::Portrait;
        assert_eq!(
            layout(100, 50, &s, 1.0).canvas,
            (120, 150),
            "a tall proportion grows the height"
        );
        s.aspect = Aspect::Free;
        s.frame = WindowFrame::Dark;
        let l = layout(100, 50, &s, 1.0);
        assert_eq!(l.canvas, (120, 70 + BAR as u32), "the title bar adds height");
        assert_eq!(l.content.1, 10.0 + BAR);
        // half-size preview: everything halves
        assert_eq!(layout(100, 50, &s, 0.5).canvas, (60, 53));
    }

    #[test]
    fn content_stays_pixel_exact_at_100_percent() {
        let (w, h) = (40, 24);
        let src = checker(w, h);
        let s = Style {
            radius: 0.0,
            shadow: 0.0,
            padding: 8.0,
            ..Style::default()
        };
        let (cw, _, out) = render(&src, w, h, &s, 1.0, None).unwrap();
        for y in 0..h {
            for x in 0..w {
                let a = ((y + 8) * cw + x + 8) as usize * 4;
                let b = (y * w + x) as usize * 4;
                assert_eq!(&out[a..a + 4], &src[b..b + 4], "({x},{y})");
            }
        }
    }

    #[test]
    fn transparent_background_and_rounded_corners() {
        let s = Style {
            background: Background::None,
            radius: 10.0,
            shadow: 0.0,
            padding: 4.0,
            ..Style::default()
        };
        let (cw, ch, out) = render(&checker(40, 30), 40, 30, &s, 1.0, None).unwrap();
        let px = |x: u32, y: u32| &out[((y * cw + x) * 4) as usize..((y * cw + x) * 4 + 4) as usize];
        assert_eq!(px(0, 0)[3], 0, "padding transparent");
        assert_eq!(px(4, 4)[3], 0, "the window's corner is cut");
        assert_eq!(px(24, 19)[3], 255, "the middle is opaque");
        assert_eq!((cw, ch), (48, 38));
    }

    #[test]
    fn shadow_darkens_below_the_window() {
        let s = Style {
            background: Background::Solid { color: [255, 255, 255] },
            shadow: 20.0,
            shadow_opacity: 0.8,
            shadow_offset: 10.0,
            padding: 40.0,
            ..Style::default()
        };
        let (cw, _, out) = render(&checker(40, 30), 40, 30, &s, 1.0, None).unwrap();
        let px = |x: u32, y: u32| out[((y * cw + x) * 4) as usize];
        assert!(px(60, 40 + 30 + 6) < 200, "just below the window: shaded");
        assert_eq!(px(2, 2), 255, "far corner: untouched background");
    }

    #[test]
    fn box_blur_keeps_flat_areas_and_spreads_edges() {
        let mut v = vec![0u8; 20];
        v[10] = 255;
        box_blur(&mut v, 20, 1, 1, 4.0);
        assert!(v[10] < 255 && v[8] > 0 && v[0] == 0, "{v:?}");
        let mut flat = vec![77u8; 64];
        box_blur(&mut flat, 8, 8, 1, 6.0);
        assert!(flat.iter().all(|b| *b == 77));
    }

    #[test]
    fn auto_style_follows_the_screenshot() {
        let solid = |c: [u8; 3]| (0..64 * 64).flat_map(|_| [c[0], c[1], c[2], 255]).collect::<Vec<u8>>();
        let hue_of = |s: &Style| match s.background {
            Background::Gradient { from, .. } => to_hsl(&[from[0], from[1], from[2]]),
            _ => panic!("gradient expected"),
        };
        // a red screenshot: a red-ish background
        let (h, _, _) = hue_of(&auto(&solid([200, 40, 30]), 64, 64));
        assert!(!(40.0..=340.0).contains(&h), "hue {h}");
        // a grey one: the default blue
        let (h, _, _) = hue_of(&auto(&solid([128, 128, 128]), 64, 64));
        assert!((190.0..=250.0).contains(&h), "hue {h}");
        // dark screenshot → lighter background than behind a light one
        let (_, _, dark_bg) = hue_of(&auto(&solid([20, 20, 30]), 64, 64));
        let (_, _, light_bg) = hue_of(&auto(&solid([240, 240, 245]), 64, 64));
        assert!(dark_bg > light_bg);
        assert_eq!(auto(&solid([1, 2, 3]), 3000, 100).padding, 160.0, "padding clamped");
        assert_eq!(auto(&solid([1, 2, 3]), 64, 64).padding, 24.0);
    }

    #[test]
    fn saved_presets_round_trip_and_bad_values_are_clamped() {
        let mut s = Saved {
            enabled: true,
            ..Saved::default()
        };
        s.save_preset(
            "Blog",
            &Style {
                padding: 32.0,
                frame: WindowFrame::Light,
                aspect: Aspect::Wide,
                ..Style::default()
            },
        );
        s.save_preset(
            "Plain",
            &Style {
                background: Background::Solid { color: [1, 2, 3] },
                ..Style::default()
            },
        );
        s.save_preset(
            "Blog",
            &Style {
                padding: 48.0,
                ..Style::default()
            },
        );
        assert_eq!(s.presets.len(), 2, "same name replaces");
        let (back, err) = Saved::from_toml(&s.to_toml());
        assert!(err.is_none(), "{err:?}");
        assert_eq!(back, s);
        let (b, err) = Saved::from_toml("enabled = true\n[last]\npadding = -5.0\nradius = 1e9\n");
        assert!(err.is_none());
        assert_eq!((b.last.padding, b.last.radius), (0.0, 500.0));
        let (b, err) = Saved::from_toml("this is not toml");
        assert!(err.is_some() && b == Saved::default());
    }

    #[test]
    fn golden_renders() {
        let src = checker(64, 40);
        let cases: Vec<(&str, Style, u64)> = vec![
            ("default", Style::default(), 0x212576e43970d6af),
            (
                "solid-border",
                Style {
                    background: Background::Solid { color: [30, 30, 36] },
                    border: 3.0,
                    radius: 16.0,
                    ..Style::default()
                },
                0x5a80ff7588ef5cc6,
            ),
            (
                "frame-dark-wide",
                Style {
                    frame: WindowFrame::Dark,
                    aspect: Aspect::Wide,
                    ..Style::default()
                },
                0x41bde2d29bc78fd8,
            ),
            (
                "frame-light-square-nobg",
                Style {
                    frame: WindowFrame::Light,
                    aspect: Aspect::Square,
                    background: Background::None,
                    ..Style::default()
                },
                0xc474d6907dc4c39a,
            ),
        ];
        let wrong: Vec<String> = cases
            .into_iter()
            .filter_map(|(name, s, h)| {
                let img = render(&src, 64, 40, &s, 1.0, None).unwrap();
                std::panic::catch_unwind(|| golden(name, &img, h))
                    .err()
                    .map(|_| name.to_string())
            })
            .collect();
        assert!(wrong.is_empty(), "goldens differ: {wrong:?}");
    }
}
