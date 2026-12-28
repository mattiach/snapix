//! Editor interface in egui (egui draws only the UI — toolbar, Inspector,
//! handles, selection and crop frames — never document content): a floating toolbar centred at the
//! top and a compact Inspector for the selection or the next shape.

use super::Affine;
use super::select::{Handle, SelKind};
use super::{Markup, Out, Tool, crop};
use crate::i18n::{t, tf};
use egui::{Color32, Pos2, Stroke};
use snapix_core::edit::*;

use crate::style::{ACCENT, BAR_TOP, PANEL_TOP};
use crate::ui::tip::tip;

/// Image point → egui position (screen px / pixels per point).
fn to_pos(t: &Affine, ppp: f32, p: PointF) -> Pos2 {
    let (x, y) = t.apply(p.x, p.y);
    Pos2::new(x / ppp, y / ppp)
}

/// Draw the UI; Some(out) when Done, Save or Export was pressed.
pub fn show(ctx: &egui::Context, m: &mut Markup, t: &Affine, ppp: f32, scale: f32, beauty: &mut bool) -> Option<Out> {
    // Beautify keeps editing on the styled image; cropping shows the whole image: the Edit view
    if *beauty && m.tool == Tool::Crop {
        *beauty = false;
    }
    paint_frames(ctx, m, t, ppp, scale);
    let mut out = None;
    toolbar(ctx, m, &mut out, beauty);
    inspector(ctx, m);
    // an Inspector change is one history entry until its control is let go
    if m.inspector_gesture && !ctx.egui_is_using_pointer() && !egui::Popup::is_any_open(ctx) {
        m.history.end_gesture();
        m.inspector_gesture = false;
    }
    out
}

fn toolbar(ctx: &egui::Context, m: &mut Markup, out: &mut Option<Out>, beauty: &mut bool) {
    use crate::ui::icons::{self, Icon};
    let id = egui::Id::unique("markup toolbar");
    // moved only by its grip; the offset is kept for the window's life
    let offset = ctx.data(|d| d.get_temp::<egui::Vec2>(id)).unwrap_or_default();
    egui::Area::new(id)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, BAR_TOP) + offset)
        .movable(false)
        .show(ctx, |ui| {
            crate::style::bar(ui.style()).show(ui, |ui| {
                // one row: it fits the editor's minimum width (Copy text is in the File menu)
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                ui.horizontal(|ui| {
                    grip(ui, id, offset);
                    // Edit / Beautify: the two views of the editor
                    if ui
                        .selectable_label(!*beauty, t("editor-mode-edit"))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *beauty = false;
                    }
                    let mode = ui
                        .selectable_label(*beauty, t("editor-mode-beauty"))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if tip(mode, t("beauty-tip"), "").clicked() {
                        enter_beauty(m, beauty);
                    }
                    ui.separator();
                    // what the tools do, in groups: choose, draw, work on the image itself
                    let groups: [&[(Tool, Icon, &str, &str)]; 3] = [
                        &[
                            (Tool::Select, Icon::Select, "markup-tool-select", "V"),
                            (Tool::Crop, Icon::Crop, "markup-tool-crop", "C"),
                        ],
                        &[
                            (Tool::Draw(ShapeKind::Rect), Icon::Rect, "markup-tool-rect", "R"),
                            (
                                Tool::Draw(ShapeKind::Ellipse),
                                Icon::Ellipse,
                                "markup-tool-ellipse",
                                "E",
                            ),
                            (Tool::Draw(ShapeKind::Line), Icon::Line, "markup-tool-line", "L"),
                            (Tool::Draw(ShapeKind::Arrow), Icon::Arrow, "markup-tool-arrow", "A"),
                            (Tool::Draw(ShapeKind::Pen), Icon::Pen, "markup-tool-pen", "P"),
                            (Tool::Text, Icon::Text, "markup-tool-text", "T"),
                            (
                                Tool::Draw(ShapeKind::Counter),
                                Icon::Counter,
                                "markup-tool-counter",
                                "N",
                            ),
                            (Tool::Draw(ShapeKind::Loupe), Icon::Loupe, "markup-tool-loupe", ""),
                            (
                                Tool::Draw(ShapeKind::Spotlight),
                                Icon::Spotlight,
                                "markup-tool-spotlight",
                                "",
                            ),
                        ],
                        &[
                            (Tool::Redact, Icon::Blur, "markup-tool-redact", "B"),
                            (Tool::Adjust, Icon::Adjust, "markup-tool-adjust", ""),
                        ],
                    ];
                    for (i, group) in groups.into_iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        for &(tool, icon, id, key) in group {
                            if icons::button(ui, icon, m.tool == tool, t(id), key).clicked() {
                                m.set_tool(tool);
                            }
                        }
                    }
                    if icons::button(ui, Icon::Image, false, t("markup-insert-image"), "").clicked() {
                        *out = Some(m.button("insert-image"));
                    }
                    // rotate and flip are in the View menu: the bar stays one row in every language
                    ui.separator();
                    for (icon, id, key, can) in [
                        (Icon::Undo, "markup-undo", "Ctrl+Z", m.history.can_undo()),
                        (Icon::Redo, "markup-redo", "Ctrl+Y", m.history.can_redo()),
                    ] {
                        let r = ui.add_enabled_ui(can, |ui| icons::button(ui, icon, false, t(id), key));
                        if r.inner.clicked() {
                            if icon == Icon::Undo { m.undo() } else { m.redo() }
                        }
                    }
                    ui.separator();
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if icons::button(ui, Icon::Copy, false, t("markup-copy"), "Ctrl+C").clicked() {
                        *out = Some(m.button("copy"));
                    }
                    // the main action: saving (closing is the window's own button)
                    let export = ui.add(crate::style::primary(t("markup-export")));
                    if tip(export, t("markup-export"), "Ctrl+S").clicked() {
                        *out = Some(m.button("export"));
                    }
                });
            });
        });
}

/// Switch to the Beautify view (toolbar and View menu): the gesture in progress is confirmed, and
/// cropping, which shows the whole image, gives way to Select.
pub(crate) fn enter_beauty(m: &mut Markup, beauty: &mut bool) {
    m.confirm();
    if m.tool == Tool::Crop {
        m.set_tool(Tool::Select);
    }
    *beauty = true;
}

/// The handle at the left end of the toolbar: dragging it moves the bar, kept on screen.
fn grip(ui: &mut egui::Ui, id: egui::Id, offset: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 28.0), egui::Sense::drag());
    let resp = tip(resp, t("markup-move-bar"), "");
    let color = ui.style().interact(&resp).fg_stroke.color;
    crate::ui::icons::paint(
        ui.painter(),
        rect.shrink2(egui::vec2(3.0, 8.0)),
        crate::ui::icons::Icon::Grip,
        color,
    );
    drag_moves(ui, &resp, id, offset);
}

/// Where a floating element moved by `drag_moves` is: its offset from where it starts.
pub(crate) fn drag_offset(ctx: &egui::Context, id: egui::Id) -> egui::Vec2 {
    ctx.data(|d| d.get_temp::<egui::Vec2>(id)).unwrap_or_default()
}

/// The header of a floating panel (`id` = the panel's window id): a grip and the title. The
/// panel is dragged from here only, with the grab cursors; elsewhere it stays put.
pub(crate) fn panel_header(ui: &mut egui::Ui, id: egui::Id, title: &str) {
    let offset = drag_offset(ui.ctx(), id);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::drag());
    let color = ui.style().interact(&resp).fg_stroke.color;
    let grip = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 5.0), egui::vec2(8.0, 14.0));
    crate::ui::icons::paint(ui.painter(), grip, crate::ui::icons::Icon::Grip, color);
    let title = crate::style::strong(ui.ctx(), title).size(15.0);
    let galley = egui::WidgetText::from(title).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - 18.0,
        egui::TextStyle::Body,
    );
    let at = egui::Align2::LEFT_CENTER.anchor_size(rect.left_center() + egui::vec2(18.0, 0.0), galley.size());
    ui.painter().galley(at.min, galley, color);
    drag_moves(ui, &resp, id, offset);
    ui.separator();
}

/// Drags of `resp` move the floating element `id` (its offset kept for the window's life, never
/// off screen): Grab over it, Grabbing while dragging.
fn drag_moves(ui: &egui::Ui, resp: &egui::Response, id: egui::Id, offset: egui::Vec2) {
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let screen = ui.ctx().content_rect();
        let bar = ui.ctx().memory(|m| m.area_rect(id)).unwrap_or(screen);
        let d = resp.drag_delta();
        let dx = d.x.clamp(screen.left() - bar.left(), screen.right() - bar.right());
        let dy = d.y.clamp(screen.top() - bar.top(), screen.bottom() - bar.bottom());
        ui.ctx().data_mut(|m| m.insert_temp(id, offset + egui::vec2(dx, dy)));
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

fn start_gesture(m: &mut Markup) {
    m.pause_text();
    if !m.inspector_gesture {
        m.history.begin_gesture();
        m.inspector_gesture = true;
    }
}

fn inspector(ctx: &egui::Context, m: &mut Markup) {
    let id = egui::Id::unique("markup inspector");
    egui::Window::new(t("markup-inspector"))
        .id(id)
        // starts at the top right; dragged off the shapes by its header only
        .anchor(
            egui::Align2::RIGHT_TOP,
            egui::vec2(-12.0, PANEL_TOP) + drag_offset(ctx, id),
        )
        .movable(false)
        .resizable(false)
        .title_bar(false)
        .show(ctx, |ui| {
            ui.set_width(PANEL_WIDTH);
            panel_header(ui, id, &heading(m));
            if m.tool == Tool::Crop {
                crop_panel(ui, m);
                return;
            }
            if m.tool == Tool::Adjust {
                adjust_panel(ui, m);
                return;
            }
            let doc = m.doc().clone();
            match m.sel.kind(&doc) {
                SelKind::Shapes => {
                    let first = m.sel.ids.iter().find_map(|id| match doc.find(*id) {
                        Some(ObjRef::Shape(i)) => Some(doc.shapes[i].clone()),
                        _ => None,
                    });
                    if let Some(s) = first {
                        let mixed = m.sel.ids.iter().any(|id| match doc.find(*id) {
                            Some(ObjRef::Shape(i)) => doc.shapes[i].style != s.style,
                            _ => false,
                        });
                        if mixed {
                            ui.label(egui::RichText::new(t("markup-mixed")).weak());
                        }
                        style_editor(ui, m, &s.style, Some(&s.geom));
                        selection_buttons(ui, m);
                    }
                }
                SelKind::Redactions => {
                    let first = m.sel.ids.iter().find_map(|id| match doc.find(*id) {
                        Some(ObjRef::Redaction(i)) => Some(doc.redactions[i].clone()),
                        _ => None,
                    });
                    if let Some(r) = first {
                        redaction_editor(ui, m, &r.kind, matches!(r.area, Area::Ellipse { .. }));
                    }
                    selection_buttons(ui, m);
                }
                SelKind::Mixed => {
                    selection_buttons(ui, m);
                }
                SelKind::Nothing => match m.tool {
                    Tool::Redact => {
                        let (k, e) = (m.redact_kind.clone(), m.redact_ellipse);
                        redaction_editor(ui, m, &k, e);
                    }
                    Tool::Text => {
                        let st = m.style_for(ShapeKind::Text);
                        style_editor(ui, m, &st, None);
                        let (f, a) = m.text_font.clone();
                        font_editor(ui, m, &f, a);
                    }
                    Tool::Draw(kind) => {
                        let st = m.style_for(kind);
                        style_editor(ui, m, &st, None);
                    }
                    _ => {
                        ui.label(egui::RichText::new(t("markup-hint")).weak());
                    }
                },
            }
        });
}

/// Width of the Inspector's content (pt).
const PANEL_WIDTH: f32 = 264.0;

/// The panel's heading: what is selected, else the tool in use.
fn heading(m: &Markup) -> String {
    match m.tool {
        Tool::Crop => return t("markup-tool-crop"),
        Tool::Adjust => return t("markup-tool-adjust"),
        _ => {}
    }
    let doc = m.doc();
    if let [id] = m.sel.ids[..] {
        return t(match doc.find(id) {
            Some(ObjRef::Shape(i)) => kind_id(doc.shapes[i].geom.kind()),
            _ => "markup-kind-redaction",
        });
    }
    match (m.sel.ids.len(), m.tool) {
        (n @ 1.., _) => tf("markup-n-selected", &[("n", &n.to_string())]),
        (_, Tool::Redact) => t("markup-tool-redact"),
        (_, Tool::Text) => t("markup-tool-text"),
        (_, Tool::Draw(kind)) => t(kind_id(kind)),
        _ => t("markup-inspector"),
    }
}

/// Message id of a shape kind's name.
fn kind_id(k: ShapeKind) -> &'static str {
    match k {
        ShapeKind::Rect => "markup-kind-rect",
        ShapeKind::Ellipse => "markup-kind-ellipse",
        ShapeKind::Line => "markup-kind-line",
        ShapeKind::Arrow => "markup-kind-arrow",
        ShapeKind::Pen => "markup-kind-pen",
        ShapeKind::Highlight => "markup-kind-highlight",
        ShapeKind::Text => "markup-kind-text",
        ShapeKind::Loupe => "markup-kind-loupe",
        ShapeKind::Counter => "markup-kind-counter",
        ShapeKind::Spotlight => "markup-kind-spotlight",
        ShapeKind::Image => "markup-kind-image",
    }
}

/// The panel's footer: Delete and Duplicate on the left, Confirm (while the element just inserted
/// is being adjusted) on the right.
fn selection_buttons(ui: &mut egui::Ui, m: &mut Markup) {
    let confirming = m.adjusting() || m.editing.is_some();
    ui.add_space(4.0);
    if confirming {
        note(ui, "markup-confirm-hint");
    }
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button(t("markup-delete")).clicked() {
            m.delete_selection();
        }
        if ui.button(t("markup-duplicate")).clicked() {
            m.duplicate();
        }
        if confirming {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let key = if m.editing.is_some() { "Ctrl+Enter" } else { "Enter" };
                let confirm = ui.add(crate::style::primary(t("markup-confirm")));
                if tip(confirm, t("markup-confirm"), key).clicked() {
                    m.confirm();
                }
            });
        }
    });
}

/// A colour of the style: its swatch and, when it can be left out, the box that turns it on.
fn colour_row(ui: &mut egui::Ui, name: String, colour: &mut Option<Color>, default: Color, optional: bool) {
    control_row(ui, name, |ui, label| {
        let mut on = colour.is_some();
        if optional {
            let on_box = ui
                .checkbox(&mut on, "")
                .labelled_by(label)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if on_box.changed() {
                *colour = on.then_some(default);
            }
        }
        // left of the box, which stays put when the colour comes and goes
        if let Some(c) = colour {
            let mut rgb = [c.r, c.g, c.b];
            let swatch = crate::ui::color::edit_button(ui, &mut rgb).labelled_by(label);
            if swatch.changed() {
                *colour = Some(Color::rgb(rgb[0], rgb[1], rgb[2]));
            }
        }
    });
}

/// Style controls; `geom` = the selected shape's geometry (its kind's extra controls).
fn style_editor(ui: &mut egui::Ui, m: &mut Markup, st: &Style, geom: Option<&Geom>) {
    let kind = geom.map(|g| g.kind()).or(match m.tool {
        Tool::Draw(k) => Some(k),
        Tool::Text => Some(ShapeKind::Text),
        _ => None,
    });
    let is_text = kind == Some(ShapeKind::Text);
    // an image: its opacity only
    let is_image = kind == Some(ShapeKind::Image);
    // a counter: the disc's colour (always there) and the number's
    let is_counter = kind == Some(ShapeKind::Counter);
    // a spotlight: the colour the rest is dimmed with, and how much (no outline, no width)
    let is_spot = kind == Some(ShapeKind::Spotlight);
    // lines and loupes: an outline only
    let line_like = matches!(
        kind,
        Some(ShapeKind::Line | ShapeKind::Arrow | ShapeKind::Pen | ShapeKind::Highlight | ShapeKind::Loupe)
    );
    let mut next = st.clone();
    if !is_image && !is_spot {
        let name = t(if is_text {
            "markup-text-colour"
        } else if is_counter {
            "markup-counter-disc"
        } else {
            "markup-stroke"
        });
        let default = st.stroke.unwrap_or(Color::rgb(0xE5, 0x39, 0x35));
        colour_row(
            ui,
            name,
            &mut next.stroke,
            default,
            !line_like && !is_text && !is_counter,
        );
    }
    if !line_like && !is_image {
        let name = t(if is_text {
            "markup-text-background"
        } else if is_counter {
            "markup-counter-number"
        } else if is_spot {
            "markup-spotlight-colour"
        } else {
            "markup-fill"
        });
        let default = st.fill.unwrap_or(Color::rgb(255, 255, 255));
        // a spotlight without its colour would do nothing
        colour_row(ui, name, &mut next.fill, default, !is_spot);
    }
    if !is_text && !is_image && !is_counter && !is_spot {
        value_row(ui, t("markup-width"), &mut next.width, Scale::whole(1.0..=40.0, " px"));
    }
    let mut pct = (next.opacity * 100.0).round();
    let opacity = value_row(ui, t("markup-opacity"), &mut pct, Scale::whole(0.0..=100.0, " %"));
    if opacity.0.changed() {
        next.opacity = pct / 100.0;
    }
    if matches!(kind, Some(ShapeKind::Rect | ShapeKind::Ellipse))
        && next.fill.is_some_and(|c| c.a == 255)
        && next.opacity >= 1.0
    {
        note(ui, "markup-fill-not-redaction");
    }
    if next != *st {
        start_gesture(m);
        let n = next.clone();
        m.set_style(&move |s: &mut Style| *s = n.clone());
    }
    // per-kind geometry options
    match geom {
        Some(Geom::Rect { corner_radius, .. }) => {
            let mut r = *corner_radius;
            if value_row(ui, t("markup-corners"), &mut r, Scale::whole(0.0..=100.0, " px"))
                .0
                .changed()
            {
                start_gesture(m);
                m.set_geom(&move |g| match g {
                    Geom::Rect { rect, rotation, .. } => Some(Geom::Rect {
                        rect: *rect,
                        rotation: *rotation,
                        corner_radius: r,
                    }),
                    _ => None,
                });
            }
        }
        Some(Geom::Arrow { heads, bend, .. }) => {
            let (mut both, mut curve) = (*heads == ArrowHeads::Both, (*bend * 100.0).round());
            let curve_row = value_row(
                ui,
                t("markup-arrow-curve"),
                &mut curve,
                Scale::whole(-50.0..=50.0, " %"),
            );
            let held = curve_row.0.dragged();
            ui.checkbox(&mut both, t("markup-arrow-both"))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (h, k) = (if both { ArrowHeads::Both } else { ArrowHeads::End }, curve / 100.0);
            if h != *heads || k != *bend {
                if held {
                    start_gesture(m);
                }
                m.set_geom(&move |g| match g {
                    Geom::Arrow { a, b, .. } => Some(Geom::Arrow {
                        a: *a,
                        b: *b,
                        heads: h,
                        bend: k,
                    }),
                    _ => None,
                });
            }
        }
        Some(Geom::Text { font, align, .. }) => font_editor(ui, m, font, *align),
        Some(Geom::Spotlight { ellipse, .. }) => {
            let mut e = *ellipse;
            if ui
                .checkbox(&mut e, t("markup-spotlight-ellipse"))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .changed()
            {
                m.set_geom(&move |g| match g {
                    Geom::Spotlight { rect, rotation, .. } => Some(Geom::Spotlight {
                        rect: *rect,
                        rotation: *rotation,
                        ellipse: e,
                    }),
                    _ => None,
                });
            }
        }
        // the number can be changed (after deleting one, to close the gap)
        Some(Geom::Counter { n, .. }) => {
            let mut v = *n;
            control_row(ui, t("markup-counter-value"), |ui, label| {
                let r = ui.add(egui::DragValue::new(&mut v).range(1..=999)).labelled_by(label);
                if r.changed() {
                    // dragging the value: one undo step for the whole drag
                    if r.dragged() {
                        start_gesture(m);
                    }
                    m.set_geom(&move |g| match g {
                        Geom::Counter { center, radius, .. } => Some(Geom::Counter {
                            center: *center,
                            radius: *radius,
                            n: v,
                        }),
                        _ => None,
                    });
                }
            });
        }
        Some(Geom::Loupe { zoom, .. }) => {
            let mut z = *zoom;
            let scale = Scale {
                step: 0.1,
                decimals: 1,
                ..Scale::whole(2.0..=4.0, "×")
            };
            let (r, _) = value_row(ui, t("markup-loupe-zoom"), &mut z, scale);
            if r.changed() {
                if r.dragged() {
                    start_gesture(m);
                }
                m.set_geom(&move |g| match g {
                    Geom::Loupe { center, radius, .. } => Some(Geom::Loupe {
                        center: *center,
                        radius: *radius,
                        zoom: z,
                    }),
                    _ => None,
                });
            }
        }
        _ => {}
    }
}

/// What a `value_row` slider moves over.
pub(super) struct Scale<'a, N> {
    pub(super) range: std::ops::RangeInclusive<N>,
    pub(super) unit: &'a str,
    pub(super) step: f64,
    pub(super) decimals: usize,
    pub(super) logarithmic: bool,
}

impl<'a, N> Scale<'a, N> {
    /// Whole numbers.
    pub(super) fn whole(range: std::ops::RangeInclusive<N>, unit: &'a str) -> Self {
        Scale {
            range,
            unit,
            step: 1.0,
            decimals: 0,
            logarithmic: false,
        }
    }
}

/// A named value: name and number (dragged or typed) on one line, the slider under them as wide as
/// the panel, so long names in any language never squeeze it. Also true when the slider was
/// double-clicked.
pub(super) fn value_row<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    name: String,
    value: &mut N,
    scale: Scale<N>,
) -> (egui::Response, bool) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let number = ui
            .horizontal(|ui| {
                ui.label(name.as_str());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(scale.range.clone())
                            .suffix(scale.unit)
                            .clamp_existing_to_range(false)
                            .speed(scale.step * 0.25)
                            .fixed_decimals(scale.decimals),
                    )
                })
                .inner
            })
            .inner;
        ui.spacing_mut().slider_width = ui.available_width();
        ui.spacing_mut().interact_size.y = 18.0;
        // filled from the start only where the start is zero: neutral must not look half full
        let from_zero = scale.range.start().to_f64() >= 0.0;
        let slider = ui
            .add(
                egui::Slider::new(value, scale.range)
                    .show_value(false)
                    // showing a value must not round it: that would be an edit of the document
                    .clamping(egui::SliderClamping::Edits)
                    .trailing_fill(from_zero)
                    .step_by(scale.step)
                    .logarithmic(scale.logarithmic),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        slider.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value.to_f64(), name.as_str()));
        // the slider senses drags only
        let reset = slider.hovered() && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        (slider | number, reset)
    })
    .inner
}

/// A row of the panel: its name, then its controls against the right edge.
pub(super) fn control_row(ui: &mut egui::Ui, name: String, add: impl FnOnce(&mut egui::Ui, egui::Id)) {
    ui.horizontal(|ui| {
        let label = ui.label(name).id;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui, label));
    });
}

fn note(ui: &mut egui::Ui, id: &str) {
    ui.add(egui::Label::new(egui::RichText::new(t(id)).small().weak()).wrap());
}

fn same_mode(a: &RedactKind, b: &RedactKind) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// A few exclusive choices as equal segments across the panel; true when another one was picked.
/// Names too long for a segment get a line each.
fn choice(ui: &mut egui::Ui, value: &mut usize, names: &[String]) -> bool {
    let before = *value;
    let gap = 4.0;
    let n = names.len() as f32;
    let segment = (ui.available_width() - gap * (n - 1.0)) / n;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest = names
        .iter()
        .map(|s| ui.fonts_mut(|f| f.layout_no_wrap(s.clone(), font.clone(), Color32::WHITE).size().x))
        .fold(0.0, f32::max);
    let fits = widest + 2.0 * ui.spacing().button_padding.x <= segment;
    let size = egui::vec2(if fits { segment } else { ui.available_width() }, 26.0);
    let draw = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        for (i, name) in names.iter().enumerate() {
            let button = egui::Button::selectable(*value == i, name.as_str())
                .frame_when_inactive(true)
                .min_size(size);
            if ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *value = i;
            }
        }
    };
    if fits {
        ui.horizontal(draw);
    } else {
        ui.vertical(draw);
    }
    *value != before
}

/// Mode, intensity/colour and shape of redactions, with the protection text of the mode.
fn redaction_editor(ui: &mut egui::Ui, m: &mut Markup, kind: &RedactKind, ellipse: bool) {
    let (mut k, mut e) = (kind.clone(), ellipse);
    let mut held = false;
    // the three modes side by side: what each protects is said below
    ui.label(t("markup-redact-mode"));
    let modes = [
        ("markup-redact-solid", RedactKind::Solid { color: [0, 0, 0] }),
        ("markup-redact-blur", RedactKind::Blur { radius: 20.0 }),
        ("markup-redact-pixelate", RedactKind::Pixelate { block: 16 }),
    ];
    let mut mode = modes.iter().position(|(_, d)| same_mode(d, &k)).unwrap_or(0);
    if choice(ui, &mut mode, &modes.each_ref().map(|(id, _)| t(id))) {
        k = modes[mode].1.clone();
    }
    match &mut k {
        RedactKind::Blur { radius } => {
            let r = value_row(ui, t("markup-redact-radius"), radius, Scale::whole(1.0..=100.0, " px"));
            held = r.0.dragged();
        }
        RedactKind::Pixelate { block } => {
            let r = value_row(ui, t("markup-redact-block"), block, Scale::whole(2..=100, " px"));
            held = r.0.dragged();
        }
        RedactKind::Solid { color } => control_row(ui, t("markup-redact-colour"), |ui, label| {
            crate::ui::color::edit_button(ui, color).labelled_by(label);
        }),
    }
    ui.label(t("markup-redact-shape"));
    let mut shape = usize::from(e);
    if choice(ui, &mut shape, &[t("markup-kind-rect"), t("markup-kind-ellipse")]) {
        e = shape == 1;
    }
    ui.add_space(2.0);
    note(
        ui,
        match k {
            RedactKind::Solid { .. } => "markup-protect-solid",
            RedactKind::Blur { .. } => "markup-protect-blur",
            RedactKind::Pixelate { .. } => "markup-protect-pixelate",
        },
    );
    if k != *kind || e != ellipse {
        if held {
            start_gesture(m);
        }
        m.set_redaction(&move |kk, ee| {
            *kk = k.clone();
            *ee = e;
        });
    }
}

/// Font family, size, bold/italic and alignment of text boxes.
fn font_editor(ui: &mut egui::Ui, m: &mut Markup, font: &FontSpec, align: TextAlign) {
    let (mut f, mut a) = (font.clone(), align);
    let mut held = false;
    control_row(ui, t("markup-font"), |ui, label| {
        egui::ComboBox::from_id_salt("font family")
            .selected_text(&f.family)
            .width(150.0)
            .truncate()
            .height(300.0)
            .show_ui(ui, |ui| {
                for fam in snapix_core::edit::text::families() {
                    let sel = fam == f.family;
                    let item = ui.selectable_label(sel, &fam);
                    if item.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        f.family = fam;
                    }
                }
            })
            .response
            .labelled_by(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    });
    let sizes = Scale {
        logarithmic: true,
        ..Scale::whole(snapix_core::edit::text::TEXT_SIZES, " px")
    };
    held |= value_row(ui, t("markup-font-size"), &mut f.size, sizes).0.dragged();
    ui.horizontal(|ui| {
        use crate::ui::icons::{self, Icon};
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut bold = f.weight >= 600;
        let b = crate::style::strong(ui.ctx(), "B");
        if ui.toggle_value(&mut bold, b).changed() {
            f.weight = if bold { 700 } else { 400 };
        }
        ui.toggle_value(&mut f.italic, egui::RichText::new("I").italics());
        ui.separator();
        for (al, icon, id) in [
            (TextAlign::Left, Icon::AlignLeft, "markup-align-left"),
            (TextAlign::Center, Icon::AlignCenter, "markup-align-center"),
            (TextAlign::Right, Icon::AlignRight, "markup-align-right"),
        ] {
            if icons::button(ui, icon, a == al, t(id), "").clicked() {
                a = al;
            }
        }
    });
    if f != *font || a != align {
        if held {
            start_gesture(m);
        }
        m.set_text_font(&move |ff, aa| {
            *ff = f.clone();
            *aa = a;
        });
    }
}

/// The image adjustments: one slider per parameter (one history entry while it is held), Reset.
fn adjust_panel(ui: &mut egui::Ui, m: &mut Markup) {
    use snapix_core::edit::adjust::Param;
    let mut a = m.doc().adjust;
    for p in Param::ALL.iter().copied() {
        let name = t(match p {
            Param::Exposure => "markup-adjust-exposure",
            Param::Brightness => "markup-adjust-brightness",
            Param::Contrast => "markup-adjust-contrast",
            Param::Saturation => "markup-adjust-saturation",
            Param::Temperature => "markup-adjust-temperature",
            Param::Hue => "markup-adjust-hue",
            Param::Sharpness => "markup-adjust-sharpness",
        });
        let (lo, hi) = p.range();
        let scale = match p {
            Param::Exposure => Scale {
                step: 0.05,
                decimals: 2,
                ..Scale::whole(lo..=hi, " EV")
            },
            Param::Hue => Scale::whole(lo..=hi, "°"),
            _ => Scale::whole(lo..=hi, ""),
        };
        let mut v = a.get(p);
        // a double click on the slider puts this parameter back to neutral
        let (_, reset) = value_row(ui, name, &mut v, scale);
        if reset {
            v = 0.0;
        }
        if v != a.get(p) {
            a.set(p, v);
        }
    }
    if a != m.doc().adjust {
        start_gesture(m);
        m.set_adjust(a);
    }
    ui.add_space(4.0);
    if ui
        .add_enabled(
            !m.doc().adjust.is_neutral(),
            egui::Button::new(t("markup-adjust-reset")),
        )
        .clicked()
    {
        m.button("adjust-reset");
    }
    note(ui, "markup-adjust-note");
}

fn crop_panel(ui: &mut egui::Ui, m: &mut Markup) {
    let doc = m.doc().clone();
    let Some(c) = &mut m.crop else { return };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("crop aspect")
            .selected_text(t(c.preset))
            .height(f32::INFINITY)
            .show_ui(ui, |ui| {
                let mut list = |ui: &mut egui::Ui, presets: &[(&'static str, crop::Aspect)]| {
                    for (id, _) in presets {
                        if ui
                            .selectable_label(c.preset == *id, t(id))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            c.pick(&doc, id);
                        }
                    }
                };
                list(ui, crop::PRESETS);
                ui.separator();
                ui.label(egui::RichText::new(t("markup-crop-social")).small().weak());
                list(ui, crop::SOCIAL);
                ui.separator();
                if ui
                    .selectable_label(c.preset == crop::CUSTOM, t(crop::CUSTOM))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    let (w, h) = match c.aspect {
                        crop::Aspect::Ratio(w, h) => (w, h),
                        _ => (3, 2),
                    };
                    c.set_custom(&doc, w, h);
                }
            })
            .response
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if tip(ui.button(t("markup-crop-swap")), t("markup-crop-swap"), "X").clicked() {
            c.invert(&doc);
        }
    });
    if c.preset == crop::CUSTOM
        && let crop::Aspect::Ratio(mut w, mut h) = c.aspect
    {
        ui.horizontal(|ui| {
            let range = 1..=crop::CUSTOM_MAX;
            let a = ui.add(egui::DragValue::new(&mut w).range(range.clone()));
            ui.label(":");
            let b = ui.add(egui::DragValue::new(&mut h).range(range));
            if a.changed() || b.changed() {
                c.set_custom(&doc, w, h);
            }
        });
    }
    let shown = doc.orient.apply_size(c.rect.w.round() as u32, c.rect.h.round() as u32);
    ui.label(tf(
        "markup-crop-size",
        &[("w", &shown.0.to_string()), ("h", &shown.1.to_string())],
    ));
    ui.horizontal_wrapped(|ui| {
        let apply = ui.add(crate::style::primary(t("markup-crop-apply")));
        if tip(apply, t("markup-crop-apply"), "Enter").clicked() {
            m.button("crop-apply");
        }
        if ui.button(t("markup-crop-reset")).clicked() {
            m.button("crop-reset");
        }
        if tip(ui.button(t("button-cancel")), t("button-cancel"), "Esc").clicked() {
            m.button("crop-cancel");
        }
    });
}

/// Selection frames, handles, rubber band, crop frame — painted under the egui windows.
fn paint_frames(ctx: &egui::Context, m: &Markup, tr: &Affine, ppp: f32, scale: f32) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let pos = |p: PointF| to_pos(tr, ppp, p);
    let doc = m.doc();
    let thin = Stroke::new(1.5, ACCENT);
    if let Some(c) = &m.crop {
        let r = c.rect;
        let corners = [
            PointF { x: r.x, y: r.y },
            PointF { x: r.x + r.w, y: r.y },
            PointF {
                x: r.x + r.w,
                y: r.y + r.h,
            },
            PointF { x: r.x, y: r.y + r.h },
        ]
        .map(pos);
        let (img_w, img_h) = (doc.image_size.w as f32, doc.image_size.h as f32);
        let all = egui::Rect::from_two_pos(pos(PointF { x: 0.0, y: 0.0 }), pos(PointF { x: img_w, y: img_h }));
        let inner = egui::Rect::from_two_pos(corners[0], corners[2]);
        let dim = Color32::from_black_alpha(150);
        // the outside darkened: four bands around the draft
        for band in [
            egui::Rect::from_min_max(all.min, egui::pos2(all.max.x, inner.min.y)),
            egui::Rect::from_min_max(egui::pos2(all.min.x, inner.max.y), all.max),
            egui::Rect::from_min_max(egui::pos2(all.min.x, inner.min.y), egui::pos2(inner.min.x, inner.max.y)),
            egui::Rect::from_min_max(egui::pos2(inner.max.x, inner.min.y), egui::pos2(all.max.x, inner.max.y)),
        ] {
            painter.rect_filled(band, 0.0, dim);
        }
        painter.rect_stroke(inner, 0.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Middle);
        if c.drag.is_some() {
            // rule of thirds while dragging
            for i in 1..3 {
                let f = i as f32 / 3.0;
                let x = inner.min.x + inner.width() * f;
                let y = inner.min.y + inner.height() * f;
                let s = Stroke::new(1.0, Color32::from_white_alpha(140));
                painter.line_segment([egui::pos2(x, inner.min.y), egui::pos2(x, inner.max.y)], s);
                painter.line_segment([egui::pos2(inner.min.x, y), egui::pos2(inner.max.x, y)], s);
            }
        }
        for (h, p) in super::select::frame_handles(&r, 0.0, 0.0) {
            if h != Handle::Rotate {
                handle_box(&painter, pos(p));
            }
        }
        return;
    }
    // redactions: a dashed outline (their look is not a border)
    let dashed = |pts: Vec<Pos2>| {
        let mut closed = pts.clone();
        closed.push(pts[0]);
        painter.extend(egui::Shape::dashed_line(&closed, thin, 5.0, 4.0));
    };
    if let Some(r) = &m.pending_red {
        let (Area::Rect { rect, rotation } | Area::Ellipse { rect, rotation }) = &r.area;
        let hs = super::select::frame_handles(rect, *rotation, 0.0);
        dashed(hs[..4].iter().map(|(_, p)| pos(*p)).collect());
    }
    if let Some(e) = &m.editing {
        paint_caret(&painter, m, e, &pos);
    }
    for id in &m.sel.ids {
        if let Some((rect, rot)) = super::select::frame(doc, *id) {
            let hs = super::select::frame_handles(&rect, rot, 0.0);
            let pts: Vec<Pos2> = hs[..4].iter().map(|(_, p)| pos(*p)).collect();
            if matches!(doc.find(*id), Some(ObjRef::Redaction(_))) {
                dashed(pts);
            } else {
                painter.add(egui::Shape::closed_line(pts, thin));
            }
        } else if let Some(b) = super::select::object_bounds(doc, *id) {
            let r = egui::Rect::from_two_pos(
                pos(PointF { x: b.x, y: b.y }),
                pos(PointF {
                    x: b.x + b.w,
                    y: b.y + b.h,
                }),
            );
            painter.rect_stroke(r, 0.0, thin, egui::StrokeKind::Outside);
        }
    }
    let handles = m.handles(scale);
    if let Some((_, top)) = handles.iter().find(|(h, _)| *h == Handle::Edge(0))
        && let Some((_, rot)) = handles.iter().find(|(h, _)| *h == Handle::Rotate)
    {
        painter.line_segment([pos(*top), pos(*rot)], thin);
    }
    for (h, p) in handles {
        if h == Handle::Rotate {
            painter.circle(pos(p), 5.0, Color32::WHITE, thin);
        } else {
            handle_box(&painter, pos(p));
        }
    }
    if let Some(b) = m.band() {
        let r = egui::Rect::from_two_pos(
            pos(PointF { x: b.x, y: b.y }),
            pos(PointF {
                x: b.x + b.w,
                y: b.y + b.h,
            }),
        );
        painter.rect(
            r,
            0.0,
            Color32::from_rgba_unmultiplied(0x2D, 0x8C, 0xFF, 30),
            thin,
            egui::StrokeKind::Middle,
        );
    }
}

/// Caret and selection of the edited text box (egui draws only these).
fn paint_caret(painter: &egui::Painter, m: &Markup, e: &super::textedit::TextEdit, pos: &dyn Fn(PointF) -> Pos2) {
    let doc = m.doc();
    let Some(ObjRef::Shape(i)) = doc.find(e.id) else { return };
    let Geom::Text {
        rect,
        rotation,
        text,
        font,
        align,
    } = &doc.shapes[i].geom
    else {
        return;
    };
    let l = snapix_core::edit::text::layout(text, font, rect.w, *align);
    // box coordinates (from its top-left, unrotated) → image space
    let c = rect.center();
    let (s, co) = rotation.sin_cos();
    let img = |x: f32, y: f32| {
        let (dx, dy) = (x - rect.w / 2.0, y - rect.h / 2.0);
        PointF {
            x: c.x + dx * co - dy * s,
            y: c.y + dx * s + dy * co,
        }
    };
    let quad =
        |x0: f32, y0: f32, x1: f32, y1: f32| [img(x0, y0), img(x1, y0), img(x1, y1), img(x0, y1)].map(pos).to_vec();
    if let Some((a, b)) = e.selection() {
        for (x0, top, x1, h) in super::textedit::selection_rects(&l, a, b) {
            painter.add(egui::Shape::convex_polygon(
                quad(x0, top, x1.max(x0 + 2.0), top + h),
                Color32::from_rgba_unmultiplied(0x2D, 0x8C, 0xFF, 70),
                Stroke::NONE,
            ));
        }
    }
    let (x, top, h) = super::textedit::caret(&l, e.cursor);
    painter.line_segment([pos(img(x, top)), pos(img(x, top + h))], Stroke::new(2.0, ACCENT));
    // the box being edited
    painter.add(egui::Shape::closed_line(
        quad(0.0, 0.0, rect.w, l.height),
        Stroke::new(1.0, ACCENT.gamma_multiply(0.6)),
    ));
}

fn handle_box(p: &egui::Painter, at: Pos2) {
    let r = egui::Rect::from_center_size(at, egui::vec2(8.0, 8.0));
    p.rect(
        r,
        1.0,
        Color32::WHITE,
        Stroke::new(1.5, ACCENT),
        egui::StrokeKind::Middle,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showing_a_value_never_changes_it() {
        let ctx = egui::Context::default();
        // between two steps, and outside the range (from an older project)
        for start in [4.5f32, 250.0] {
            let mut v = start;
            let mut changed = false;
            for _ in 0..3 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let (r, reset) = value_row(ui, "Width".into(), &mut v, Scale::whole(1.0..=40.0, " px"));
                    changed |= r.changed() || reset;
                });
                out.textures_delta.clear();
            }
            assert!(v == start && !changed, "{start} became {v}");
        }
    }
}
