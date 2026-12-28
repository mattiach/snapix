//! The look of the overlay: dark translucent "glass" panels with soft corners, one accent colour.

use egui::{Color32, CornerRadius, Stroke};

pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// Ring of the control that has the keyboard focus: seen on the accent too.
pub const FOCUS: Color32 = Color32::from_rgb(0x9C, 0xCE, 0xFF);
/// Top of the editor's floating bar (pt): its tooltips fit above it.
pub const BAR_TOP: f32 = 38.0;
/// Top of the panels, below the bar (pt).
pub const PANEL_TOP: f32 = 88.0;
/// The accent under white text and icons: 4.8:1 (ACCENT itself gives white only 3.6:1).
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x00, 0x6E, 0xE6);

/// The interface's fonts, from Windows: Segoe UI first (egui's own Ubuntu Light is too thin at
/// these sizes), its Semibold as the family of `strong`, and as fallbacks the fonts of the scripts
/// they lack (CJK, Thai): without them those UI languages and their names in Settings render as □.
/// The current language's font comes first so shared Han characters take its regional shapes.
pub fn add_system_fonts(ctx: &egui::Context, lang: &str) {
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    use std::sync::{Arc, OnceLock};
    const FONTS: [(&str, &str); 7] = [
        ("ui", "segoeui.ttf"),
        ("ui-strong", "seguisb.ttf"),
        ("ja", "YuGothM.ttc"),
        ("ko", "malgun.ttf"),
        ("zh-Hans", "msyh.ttc"),
        ("zh-Hant", "msjh.ttc"),
        ("th", "LeelawUI.ttf"),
    ];
    // memory-mapped once per process: only the glyph pages actually drawn are read
    static MAPS: OnceLock<Vec<(&str, Arc<memmap2::Mmap>)>> = OnceLock::new();
    let maps = MAPS.get_or_init(|| {
        let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
        FONTS
            .iter()
            .filter_map(|(code, file)| {
                let f = std::fs::File::open(dir.join(file)).ok()?;
                // SAFETY: a system font file, read-only; Windows does not truncate fonts in use.
                let map = unsafe { memmap2::Mmap::map(&f) }.ok()?;
                Some((*code, Arc::new(map)))
            })
            .collect()
    });
    let mut ordered: Vec<_> = maps.iter().collect();
    ordered.sort_by_key(|(code, _)| *code != lang);
    let strong = egui::FontFamily::Name(STRONG.into());
    for (code, map) in ordered {
        use FontPriority::{Highest, Lowest};
        use egui::FontFamily::{Monospace, Proportional};
        let families = match *code {
            "ui" => vec![(Proportional, Highest), (strong.clone(), Lowest)],
            "ui-strong" => vec![(strong.clone(), Highest)],
            _ => vec![(Proportional, Lowest), (Monospace, Lowest), (strong.clone(), Lowest)],
        };
        let families = families
            .into_iter()
            .map(|(family, priority)| InsertFontFamily { family, priority })
            .collect();
        ctx.add_font(FontInsert::new(code, FontData::from_blob(map.clone(), 0), families));
    }
    // egui panics on a family without fonts: `strong` uses it only where it was made
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(STRONG), !maps.is_empty()));
}

/// Font family of `strong`.
const STRONG: &str = "strong";

/// Emphasised text (titles, table headers): Semibold, where egui's own `strong` changes only the
/// colour.
pub fn strong(ctx: &egui::Context, text: impl Into<String>) -> egui::RichText {
    let text = egui::RichText::new(text).strong();
    if ctx.data(|d| d.get_temp(egui::Id::unique(STRONG)).unwrap_or(false)) {
        text.family(egui::FontFamily::Name(STRONG.into()))
    } else {
        text
    }
}

/// Text sizes of every surface: 14 pt like the rest of Windows, notes at 12 (egui's 9 is too small
/// to read).
fn text_sizes(s: &mut egui::Style) {
    use egui::TextStyle::{Body, Button, Heading, Monospace, Small};
    for (style, size) in [
        (Small, 12.0),
        (Body, 14.0),
        (Button, 14.0),
        (Monospace, 13.0),
        (Heading, 20.0),
    ] {
        if let Some(font) = s.text_styles.get_mut(&style) {
            font.size = size;
        }
    }
    s.interaction.tooltip_delay = 0.35;
}

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let (base, ink) = (Color32::from_rgb(30, 30, 34), Color32::from_rgb(235, 235, 245));
    let tint = |a: u8| Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), a);
    v.window_fill = base.gamma_multiply(0.95);
    v.panel_fill = base;
    v.window_stroke = Stroke::new(1.0, tint(34));
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.selection.bg_fill = ACCENT_FILL;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    // quieter than the text, still above 4.5:1
    v.weak_text_color = Some(tint(190));
    v.slider_trailing_fill = true;
    // a hand over buttons (selectable ones and menu items included): egui reads this only in
    // `Button`; checkboxes, sliders, combo boxes and our own widgets ask for it themselves
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    let r = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, tint(26));
    w.noninteractive.fg_stroke = Stroke::new(1.0, ink);
    w.noninteractive.corner_radius = r;
    for (state, bg) in [
        (&mut w.inactive, 22),
        (&mut w.hovered, 44),
        (&mut w.active, 70),
        (&mut w.open, 44),
    ] {
        state.bg_fill = tint(bg);
        state.weak_bg_fill = tint(bg);
        // the edge of controls and unticked boxes, which the fill alone barely shows
        state.bg_stroke = Stroke::new(1.0, tint(48));
        state.fg_stroke = Stroke::new(1.0, ink);
        state.corner_radius = r;
        state.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.menu_margin = egui::Margin::same(8);
        // rows as tall as their buttons: names line up with the controls beside them
        s.spacing.interact_size.y = 27.0;
        text_sizes(s);
    });
}

/// The frame of a floating bar.
pub fn bar(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style)
        .corner_radius(13.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
}

/// The frame of a modal dialog.
pub fn dialog(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style).inner_margin(20)
}

/// A filled accent button (the primary action of a panel).
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT_FILL)
}
