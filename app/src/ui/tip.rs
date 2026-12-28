//! Tooltips, above the control they name: the pointer's arrow hangs down and to the right of its
//! tip, so whatever is shown below a small button ends up under it.

use egui::{Color32, RectAlign, Response, Stroke, Tooltip, vec2};

/// From the control to the bubble: clears the edge of the floating bar the control is in.
const GAP: f32 = 9.0;
/// The same with no room above: below the pointer's arrow instead of under it.
const GAP_BELOW: f32 = 26.0;
/// Longer texts wrap, unless only one line fits above.
const WIDTH: f32 = 320.0;
const MARGIN: egui::Vec2 = vec2(10.0, 5.0);

const FILL: Color32 = Color32::from_rgb(12, 12, 14);
const EDGE: Color32 = Color32::from_rgb(84, 84, 92);
const INK: Color32 = Color32::from_rgb(245, 245, 250);
const KEY_FILL: Color32 = Color32::from_rgb(52, 52, 58);

/// Tooltip `text`, with the shortcut `key` (may be empty) set apart. It also names the control for
/// screen readers, and shows on a disabled one.
pub fn tip(resp: Response, text: impl Into<String>, key: &str) -> Response {
    let text = text.into();
    describe(&resp, &text, key);
    let mut tooltip = if resp.enabled() {
        Tooltip::for_enabled(&resp)
    } else {
        Tooltip::for_disabled(&resp)
    };
    if !tooltip.popup.is_open() {
        return resp;
    }
    let ctx = &resp.ctx;
    let screen = ctx.content_rect();
    let lay = |text: String, size: f32, width: f32| {
        let font = egui::FontId::proportional(size);
        ctx.fonts_mut(|f| f.layout(text, font, INK, width))
    };
    let keys = (!key.is_empty()).then(|| lay(key.to_owned(), 12.0, f32::INFINITY));
    let fits = |h: f32| resp.rect.top() - GAP - h - 2.0 * MARGIN.y - 2.0 >= screen.top();
    let mut label = lay(text.clone(), 13.0, WIDTH);
    if !fits(label.size().y) {
        let room = screen.width() - 2.0 * MARGIN.x - 16.0 - keys.as_ref().map_or(0.0, |k| k.size().x + 20.0);
        let line = lay(text, 13.0, room);
        if fits(line.size().y) {
            label = line;
        }
    }
    let above = fits(label.size().y);
    let (align, gap) = if above {
        (RectAlign::TOP, GAP)
    } else {
        (RectAlign::BOTTOM, GAP_BELOW)
    };
    tooltip.popup = tooltip
        .popup
        .align(align)
        .align_alternatives(&[])
        .gap(gap)
        .width(label.size().x + 80.0)
        .frame(
            egui::Frame::new()
                .fill(FILL)
                .stroke(Stroke::new(1.0, EDGE))
                .corner_radius(7.0)
                .inner_margin(egui::Margin::symmetric(MARGIN.x as i8, MARGIN.y as i8)),
        );
    tooltip.show(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.label(label);
            if let Some(k) = keys {
                let (rect, _) = ui.allocate_exact_size(k.size() + vec2(10.0, 0.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, KEY_FILL);
                ui.painter().galley(rect.min + vec2(5.0, 0.0), k, INK);
            }
        });
    });
    resp
}

/// What `on_hover_text` does for assistive technology: the description of the control, and its name
/// if it has none (an icon).
fn describe(resp: &Response, text: &str, key: &str) {
    if !resp.ctx.has_accesskit_node(resp.id) {
        return;
    }
    let full = if key.is_empty() {
        text.to_owned()
    } else {
        format!("{text} ({key})")
    };
    resp.ctx.accesskit_node_builder(resp.id, |node| {
        if node.label().is_none_or(str::is_empty) && node.labelled_by().is_empty() {
            node.set_label(full.clone());
        }
        if node.description().is_none() {
            node.set_description(full);
        }
    });
}

#[cfg(test)]
mod tests {
    use egui::{Event, RawInput, Rect, pos2, vec2};

    /// Where the tooltip of a 28×26 button at `at` is shown, with the pointer on its centre.
    fn bubble(at: egui::Pos2, text: &str) -> (Rect, Rect) {
        let ctx = egui::Context::default();
        let button = Rect::from_min_size(at, vec2(28.0, 26.0));
        let mut shown = None;
        for i in 0..20 {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                time: Some(i as f64 * 0.1),
                events: if i == 1 {
                    vec![Event::PointerMoved(button.center())]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let r = ui.allocate_rect(button, egui::Sense::click());
                let r = super::tip(r, text, "R");
                let id = egui::Tooltip::tooltip_id(r.id, 0);
                shown = ui.ctx().memory(|m| m.area_rect(id));
            });
            out.textures_delta.clear();
        }
        (button, shown.expect("the tooltip is shown"))
    }

    #[test]
    fn above_the_button_away_from_the_pointer() {
        let bar = 44.0; // a button of the floating bar
        let (b, t) = bubble(pos2(400.0, bar), "Rectangle");
        assert!(t.bottom() < b.top() && t.top() >= 0.0, "above: {t:?} over {b:?}");
        assert!((t.center().x - b.center().x).abs() < 1.0, "centred on it");
        // a long text takes one line rather than leaving the top
        let long = "Nothing to compare yet: adjust the image, add a redaction or a shape first";
        let (b, t) = bubble(pos2(400.0, bar), long);
        assert!(t.bottom() < b.top() && t.top() >= 0.0, "long, above: {t:?}");
        // at the edges it stays on screen
        let (b, t) = bubble(pos2(2.0, bar), "Drag to move the toolbar");
        assert!(t.left() >= 0.0 && t.bottom() < b.top(), "left edge: {t:?}");
        // no room above: below the pointer's arrow (19 pt tall), not under it
        let (b, t) = bubble(pos2(400.0, 4.0), "Rectangle");
        assert!(t.top() >= b.center().y + 19.0, "below the arrow: {t:?}");
    }
}
