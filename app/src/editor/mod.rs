//! The screenshot editor (tools, gestures, text, crop, Inspector) in a window of its own.
//! `markup` keeps the session, `ui` draws the toolbar and Inspector, `window` shows the
//! document and routes input. This module: the view transform and key names.

pub mod beauty;
pub mod crop;
mod markup;
pub mod menu;
pub mod select;
pub mod textedit;
pub mod ui;
pub mod window;

pub use markup::*;
use snapix_core::orient::Orient;

/// Affine 2×3: x' = a·x + b·y + c, y' = d·x + e·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub m: [f32; 6],
}

impl Affine {
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let m = &self.m;
        (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
    }

    pub fn inverse(&self) -> Affine {
        let [a, b, c, d, e, f] = self.m;
        let det = a * e - b * d;
        let (ia, ib, id, ie) = (e / det, -b / det, -d / det, a / det);
        Affine {
            m: [ia, ib, -(ia * c + ib * f), id, ie, -(id * c + ie * f)],
        }
    }
}

/// Zoom limits (screen px per image px).
pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 32.0;

/// What the window shows: the document's region (its crop, or the whole image while cropping),
/// turned by its orientation, scaled and panned. Physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub scale: f32,
    /// Offset of the region's centre from the viewport centre.
    pub pan: (f32, f32),
    /// Follows the window size (fit) until the user zooms.
    pub fitted: bool,
    pub vp: (u32, u32),
    /// Height at the top kept clear when fitting: the toolbar and its tooltips.
    pub top: f32,
}

impl View {
    pub fn new(vp: (u32, u32)) -> View {
        View {
            scale: 1.0,
            pan: (0.0, 0.0),
            fitted: true,
            vp,
            top: 0.0,
        }
    }

    /// The scale that fits the region (oriented) in the viewport, never above 100 %.
    pub fn fit_scale(&self, orient: Orient, region: (f32, f32, f32, f32)) -> f32 {
        let (w, h) = if orient.swaps_axes() {
            (region.3, region.2)
        } else {
            (region.2, region.3)
        };
        let margin = 24.0;
        let sx = (self.vp.0 as f32 - margin).max(1.0) / w.max(1.0);
        let sy = (self.vp.1 as f32 - self.top - margin).max(1.0) / h.max(1.0);
        sx.min(sy).min(1.0)
    }

    pub fn fit(&mut self, orient: Orient, region: (f32, f32, f32, f32)) {
        self.scale = self.fit_scale(orient, region);
        // centred in the room below `top`
        self.pan = (0.0, self.top / 2.0);
        self.fitted = true;
    }

    /// Image → screen for `region` (x, y, w, h) shown with `orient`.
    pub fn screen_from_image(&self, orient: Orient, region: (f32, f32, f32, f32)) -> Affine {
        let m = orient.matrix();
        let (rx, ry, rw, rh) = region;
        let (cx, cy) = (rx + rw / 2.0, ry + rh / 2.0);
        let s = self.scale;
        let mut tx = self.vp.0 as f32 / 2.0 + self.pan.0 - s * (m[0][0] * cx + m[0][1] * cy);
        let mut ty = self.vp.1 as f32 / 2.0 + self.pan.1 - s * (m[1][0] * cx + m[1][1] * cy);
        // whole-number scales land on whole pixels: 100 % is pixel-exact
        if s.fract() == 0.0 {
            tx = tx.round();
            ty = ty.round();
        }
        Affine {
            m: [s * m[0][0], s * m[0][1], tx, s * m[1][0], s * m[1][1], ty],
        }
    }

    /// Zoom by `factor` keeping the screen point `at` over the same image point.
    pub fn zoom_at(&mut self, factor: f32, at: (f32, f32)) {
        let new = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let k = new / self.scale;
        // the point's offset from the region centre scales with the zoom
        let (cx, cy) = (self.vp.0 as f32 / 2.0 + self.pan.0, self.vp.1 as f32 / 2.0 + self.pan.1);
        self.pan.0 += (cx - at.0) * (k - 1.0);
        self.pan.1 += (cy - at.1) * (k - 1.0);
        self.scale = new;
        self.fitted = false;
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan.0 += dx;
        self.pan.1 += dy;
        self.fitted = false;
    }
}

/// Image → screen putting `region` (shown with `orient`) exactly on the content rectangle of a
/// Beautify preview drawn centred in the viewport: the editor works on the styled image as on
/// the plain one. `size` and `content` (x, y, w, h) are in preview = physical pixels. Also the
/// scale (screen px per image px).
pub fn view_on_preview(
    vp: (u32, u32),
    size: (f32, f32),
    content: (f32, f32, f32, f32),
    orient: Orient,
    region: (f32, f32, f32, f32),
) -> (Affine, f32) {
    let (w, _) = if orient.swaps_axes() {
        (region.3, region.2)
    } else {
        (region.2, region.3)
    };
    let (vw, vh) = (vp.0 as f32, vp.1 as f32);
    // the preview's top-left: centred, as it is drawn
    let (left, top) = ((vw - size.0) / 2.0, (vh - size.1) / 2.0);
    let (cx, cy) = (left + content.0 + content.2 / 2.0, top + content.1 + content.3 / 2.0);
    let v = View {
        scale: content.2 / w.max(1.0),
        pan: (cx - vw / 2.0, cy - vh / 2.0),
        fitted: false,
        vp,
        top: 0.0,
    };
    (v.screen_from_image(orient, region), v.scale)
}

/// A key press as a sequence ("Ctrl+Shift+Z", "Esc", "V").
pub fn key_sequence(event: &winit::event::KeyEvent, mods: winit::keyboard::ModifiersState) -> Option<String> {
    use winit::keyboard::{Key, NamedKey};
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    let mut shift = mods.shift_key();
    let name = match &event.logical_key {
        Key::Named(n) => match n {
            NamedKey::ArrowUp => "Up".into(),
            NamedKey::ArrowDown => "Down".into(),
            NamedKey::ArrowLeft => "Left".into(),
            NamedKey::ArrowRight => "Right".into(),
            NamedKey::Enter => "Enter".into(),
            NamedKey::Escape => "Esc".into(),
            NamedKey::Delete => "Del".into(),
            NamedKey::Backspace => "Backspace".into(),
            NamedKey::Tab => "Tab".into(),
            NamedKey::Space => "Space".into(),
            NamedKey::Control | NamedKey::Shift | NamedKey::Alt | NamedKey::Super => return None,
            other => format!("{other:?}"),
        },
        Key::Character(c) => {
            // with Ctrl held Windows may report control characters: use the unmodified key
            let c = if c.chars().all(|ch| ch.is_control()) {
                match event.key_without_modifiers() {
                    Key::Character(c) => c.to_string(),
                    _ => return None,
                }
            } else {
                c.to_string()
            };
            // a Shift that produced a symbol ("+" from Shift+=) is not part of the sequence
            if !c.chars().any(|ch| ch.is_alphabetic()) {
                shift = false;
            }
            c.to_uppercase()
        }
        _ => return None,
    };
    let mut s = String::new();
    if mods.control_key() {
        s.push_str("Ctrl+");
    }
    if mods.alt_key() {
        s.push_str("Alt+");
    }
    if shift {
        s.push_str("Shift+");
    }
    s.push_str(&name);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn fit_never_enlarges_and_centres() {
        let mut v = View::new((1000, 600));
        let o = Orient::IDENTITY;
        v.fit(o, (0.0, 0.0, 400.0, 300.0));
        assert_eq!(v.scale, 1.0, "small image: 100 %");
        let t = v.screen_from_image(o, (0.0, 0.0, 400.0, 300.0));
        assert!(near(t.apply(200.0, 150.0), (500.0, 300.0)), "centre to centre");
        v.fit(o, (0.0, 0.0, 2560.0, 1440.0));
        assert!(
            (v.scale - (976.0 / 2560.0)).abs() < 1e-6,
            "large: fits the tighter side (the width here), with the margin"
        );
    }

    #[test]
    fn fits_below_the_toolbar() {
        let mut v = View::new((1000, 600));
        v.top = 100.0;
        let (o, r) = (Orient::IDENTITY, (0.0, 0.0, 1000.0, 1000.0));
        v.fit(o, r);
        let t = v.screen_from_image(o, r);
        let ((_, top), (_, bottom)) = (t.apply(0.0, 0.0), t.apply(0.0, 1000.0));
        assert!(top >= 100.0 && bottom <= 600.0, "{top}..{bottom}");
        assert!((top - 100.0 - (600.0 - bottom)).abs() < 1e-3, "centred in what is left");
    }

    #[test]
    fn crop_and_orientation() {
        let mut v = View::new((800, 800));
        let region = (100.0, 50.0, 200.0, 100.0);
        // a quarter turn: the region's top-left corner goes to the top-right
        let o = Orient::IDENTITY.rotated(1);
        v.fit(o, region);
        let t = v.screen_from_image(o, region);
        let (x0, y0) = t.apply(100.0, 50.0);
        let (x1, y1) = t.apply(300.0, 150.0);
        assert!(x0 > x1 && y0 < y1, "turned clockwise: ({x0},{y0}) ({x1},{y1})");
        assert!(near(
            t.inverse().apply(t.apply(123.0, 77.0).0, t.apply(123.0, 77.0).1),
            (123.0, 77.0)
        ));
    }

    #[test]
    fn the_document_lands_on_the_preview_content() {
        // a 1000×500 crop at 40 % in a 600×400 preview (padding, shadow), centred in 1000×800
        let (o, region) = (Orient::IDENTITY, (100.0, 50.0, 1000.0, 500.0));
        let (t, s) = view_on_preview((1000, 800), (600.0, 400.0), (100.0, 100.0, 400.0, 200.0), o, region);
        assert!((s - 0.4).abs() < 1e-6);
        // the preview's top-left is (200, 200): content from (300, 300) to (700, 500)
        assert!(near(t.apply(100.0, 50.0), (300.0, 300.0)), "{:?}", t.apply(100.0, 50.0));
        assert!(near(t.apply(1100.0, 550.0), (700.0, 500.0)));
        // turned a quarter: the content is the turned canvas (500 wide), still filled exactly
        let o = Orient::IDENTITY.rotated(1);
        let (t, s) = view_on_preview(
            (1000, 800),
            (600.0, 400.0),
            (50.0, 0.0, 500.0, 400.0),
            o,
            (0.0, 0.0, 400.0, 500.0),
        );
        assert!((s - 1.0).abs() < 1e-6);
        let (a, b) = (t.apply(0.0, 0.0), t.apply(400.0, 500.0));
        let (l, r) = (a.0.min(b.0), a.0.max(b.0));
        let (top, bot) = (a.1.min(b.1), a.1.max(b.1));
        assert!(
            near((l, top), (250.0, 200.0)) && near((r, bot), (750.0, 600.0)),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let mut v = View::new((1000, 800));
        let (o, r) = (Orient::IDENTITY, (0.0, 0.0, 2000.0, 1600.0));
        v.fit(o, r);
        let at = (300.0, 200.0);
        let before = v.screen_from_image(o, r).inverse().apply(at.0, at.1);
        v.zoom_at(2.5, at);
        let after = v.screen_from_image(o, r).inverse().apply(at.0, at.1);
        assert!(near(before, after), "{before:?} {after:?}");
        assert!(!v.fitted);
        v.zoom_at(1e9, at);
        assert_eq!(v.scale, MAX_SCALE, "clamped");
    }
}
