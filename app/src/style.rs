//! The look of the overlay: dark translucent "glass" panels with soft corners, one accent colour.

use egui::{Color32, CornerRadius, Stroke};

pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);

/// Windows fonts for the scripts egui's built-in fonts lack (CJK, Thai), as fallbacks: without
/// them those UI languages and their names in Settings render as □. The current language's font
/// comes first so shared Han characters take its regional shapes.
pub fn add_system_fonts(ctx: &egui::Context, lang: &str) {
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    use std::sync::{Arc, OnceLock};
    const FONTS: [(&str, &str); 5] = [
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
    for (code, map) in ordered {
        let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace]
            .into_iter()
            .map(|family| InsertFontFamily {
                family,
                priority: FontPriority::Lowest,
            })
            .collect();
        ctx.add_font(FontInsert::new(code, FontData::from_blob(map.clone(), 0), families));
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let (base, ink) = (Color32::from_rgb(30, 30, 34), Color32::from_rgb(235, 235, 245));
    let tint = |a: u8| Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), a);
    v.window_fill = base.gamma_multiply(0.86);
    v.panel_fill = base;
    v.window_stroke = Stroke::new(1.0, tint(34));
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.override_text_color = Some(ink);
    // a hand over buttons (selectable ones and menu items included): egui reads this only in
    // `Button`; checkboxes, sliders, combo boxes and our own widgets ask for it themselves
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    let r = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke = Stroke::new(1.0, tint(200));
    w.noninteractive.corner_radius = r;
    for (state, bg) in [
        (&mut w.inactive, 22),
        (&mut w.hovered, 44),
        (&mut w.active, 70),
        (&mut w.open, 44),
    ] {
        state.bg_fill = tint(bg);
        state.weak_bg_fill = tint(bg);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, ink);
        state.corner_radius = r;
        state.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
    });
}

/// The frame of a floating bar.
pub fn bar(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style)
        .corner_radius(13.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
}

/// A filled accent button (the primary action of a panel).
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT)
}
