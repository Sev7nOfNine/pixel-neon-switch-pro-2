//! Steady Frame's widgets, drawn the way Dear ImGui draws them there: square check boxes the
//! height of a frame, round radio buttons, sliders with a thin grab and their label on the right,
//! combos with their arrow box, small buttons, the LED.

use crate::theme::{body, c, ca, th, FRAME_H, PAD};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui};

fn galley(ui: &Ui, text: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), body(), color)
}

pub fn text_width(ui: &Ui, text: &str) -> f32 {
    galley(ui, text, Color32::WHITE).size().x
}

/// A block of the window: ImGui child with a border, rounding 3, padding 12, the theme's background.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = th();
    egui::Frame::new()
        .fill(c(t.bg))
        .stroke(Stroke::new(1.0, c(t.glow)))
        .corner_radius(3)
        .inner_margin(egui::Margin::same(PAD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .glowing(ui)
}

/// The same block with a fixed outer height (the live drawing, SETTINGS).
pub fn panel_h<R>(ui: &mut Ui, outer_h: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = th();
    egui::Frame::new()
        .fill(c(t.bg))
        .stroke(Stroke::new(1.0, c(t.glow)))
        .corner_radius(3)
        .inner_margin(egui::Margin::same(PAD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let h = (outer_h - PAD * 2.0 - 2.0).max(10.0);
            ui.set_height(h);
            ui.set_max_height(h);
            add(ui)
        })
        .glowing(ui)
}

/// The neon contour: two faint passes of the border colour around a block.
trait Glowing<R> {
    fn glowing(self, ui: &Ui) -> R;
}

impl<R> Glowing<R> for egui::InnerResponse<R> {
    fn glowing(self, ui: &Ui) -> R {
        let t = th();
        if !t.light {
            let r = self.response.rect;
            for (grow, a) in [(1.5f32, 70u8), (3.5, 28)] {
                ui.painter().rect_stroke(r.expand(grow), 3.0 + grow, Stroke::new(2.0_f32, ca(t.glow, a)), StrokeKind::Outside);
            }
        }
        self.inner
    }
}

fn frame_fill(resp: &Response) -> Color32 {
    let t = th();
    if resp.is_pointer_button_down_on() {
        c(t.panel_act)
    } else if resp.hovered() {
        c(t.panel_hi)
    } else {
        c(t.panel)
    }
}

fn button_fill(resp: &Response) -> Color32 {
    let t = th();
    if resp.is_pointer_button_down_on() {
        c(t.border)
    } else if resp.hovered() {
        c(t.panel_act)
    } else {
        c(t.panel_hi)
    }
}

/// ImGui's check mark (RenderCheckMark).
fn check_mark(ui: &Ui, rect: Rect, col: Color32) {
    let sz = rect.width();
    let thickness = (sz / 5.0).max(1.0);
    let sz = sz - thickness * 0.5;
    let pos = rect.min + vec2(thickness * 0.25, thickness * 0.25);
    let third = sz / 3.0;
    let bx = pos.x + third;
    let by = pos.y + sz - third * 0.5;
    ui.painter().line(
        vec![pos2(bx - third, by - third), pos2(bx, by), pos2(bx + third * 2.0, by - third * 2.0)],
        Stroke::new(thickness, col),
    );
}

pub fn checkbox(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let t = th();
    let g = galley(ui, label, c(t.text));
    let w = FRAME_H + if label.is_empty() { 0.0 } else { 6.0 + g.size().x };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, FRAME_H), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let bx = Rect::from_min_size(rect.min, vec2(FRAME_H, FRAME_H));
    let p = ui.painter();
    let fill = if *value && !resp.hovered() { c(t.panel_hi) } else { frame_fill(&resp) };
    p.rect_filled(bx, 2.0, fill);
    p.rect_stroke(bx, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
    if *value {
        let pad = (FRAME_H / 6.0).floor().max(1.0);
        check_mark(ui, bx.shrink(pad), c(t.check));
    }
    if !label.is_empty() {
        ui.painter().galley(pos2(bx.max.x + 6.0, rect.center().y - g.size().y / 2.0), g, c(t.text));
    }
    resp
}

pub fn radio(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let t = th();
    let g = galley(ui, label, c(t.text));
    let w = FRAME_H + if label.is_empty() { 0.0 } else { 6.0 + g.size().x };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, FRAME_H), Sense::click());
    let center = pos2(rect.min.x + FRAME_H / 2.0, rect.center().y);
    let radius = (FRAME_H - 1.0) * 0.5;
    let p = ui.painter();
    p.circle_filled(center, radius, frame_fill(&resp));
    p.circle_stroke(center, radius, Stroke::new(1.0, c(t.border)));
    if selected {
        let pad = (FRAME_H / 6.0).floor().max(1.0);
        p.circle_filled(center, radius - pad, c(t.check));
    }
    if !label.is_empty() {
        p.galley(pos2(rect.min.x + FRAME_H + 6.0, rect.center().y - g.size().y / 2.0), g, c(t.text));
    }
    resp
}

/// A row of radio buttons, 20 apart like SETTINGS.
pub fn radio_row<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for (v, label) in items {
            if radio(ui, *value == *v, label).clicked() && *value != *v {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

/// ImGui::SliderInt: a frame, a grab 8 wide, the value in the middle, the label on the right.
pub fn slider(ui: &mut Ui, value: &mut i32, min: i32, max: i32, step: i32, width: f32, label: &str, fmt: &dyn Fn(i32) -> String) -> Response {
    let t = th();
    let g = galley(ui, label, c(t.text));
    let w = width + if label.is_empty() { 0.0 } else { 6.0 + g.size().x };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, FRAME_H), Sense::click_and_drag());
    let fr = Rect::from_min_size(rect.min, vec2(width, FRAME_H));
    let grab_pad = 2.0;
    let grab_w = 8.0;
    let usable = fr.width() - grab_pad * 2.0 - grab_w;
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let tt = ((pos.x - fr.min.x - grab_pad - grab_w / 2.0) / usable).clamp(0.0, 1.0);
            let mut v = min as f32 + tt * (max - min) as f32;
            let s = step.max(1) as f32;
            v = (v / s).round() * s;
            let v = (v as i32).clamp(min, max);
            if v != *value {
                *value = v;
                resp.mark_changed();
            }
        }
    }
    let p = ui.painter();
    p.rect_filled(fr, 2.0, frame_fill(&resp));
    p.rect_stroke(fr, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
    let tt = if max > min { (*value - min) as f32 / (max - min) as f32 } else { 0.0 };
    let gx = fr.min.x + grab_pad + tt.clamp(0.0, 1.0) * usable;
    let grab = Rect::from_min_max(pos2(gx, fr.min.y + grab_pad), pos2(gx + grab_w, fr.max.y - grab_pad));
    p.rect_filled(grab, 2.0, if resp.dragged() { c(t.accent) } else { ca(t.accent, 217) });
    p.text(fr.center(), Align2::CENTER_CENTER, fmt(*value), body(), c(t.text));
    if !label.is_empty() {
        p.galley(pos2(fr.max.x + 6.0, rect.center().y - g.size().y / 2.0), g, c(t.text));
    }
    resp
}

/// ImGui::Button: height of a frame, padding 8, border 1.
pub fn button(ui: &mut Ui, label: &str) -> Response {
    button_sized(ui, label, FRAME_H, None)
}

/// ImGui::SmallButton: no vertical padding.
pub fn small_button(ui: &mut Ui, label: &str) -> Response {
    button_sized(ui, label, 18.0, None)
}

pub fn button_sized(ui: &mut Ui, label: &str, h: f32, width: Option<f32>) -> Response {
    let t = th();
    let g = galley(ui, label, c(t.text));
    let w = width.unwrap_or(g.size().x + 16.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, button_fill(&resp));
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
    p.galley(rect.center() - g.size() / 2.0, g, c(t.text));
    resp
}

/// ImGui::BeginCombo: the text in a frame, the arrow in a square button on the right.
/// Returns the chosen index when one is picked.
pub fn combo(ui: &mut Ui, id: impl std::hash::Hash, selected: &str, width: f32, items: &[String], current: Option<usize>) -> Option<usize> {
    let t = th();
    let id = ui.make_persistent_id(id);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, FRAME_H), Sense::click());
    let arrow = Rect::from_min_max(pos2(rect.max.x - FRAME_H, rect.min.y), rect.max);
    let p = ui.painter();
    p.rect_filled(rect, 2.0, frame_fill(&resp));
    p.rect_filled(arrow, 2.0, button_fill(&resp));
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
    // The text, cut with "…" when it doesn't fit.
    let room = rect.width() - FRAME_H - 10.0;
    let mut shown = selected.to_string();
    if text_width(ui, &shown) > room {
        while !shown.is_empty() && text_width(ui, &format!("{shown}…")) > room {
            shown.pop();
        }
        shown.push('…');
    }
    p.text(pos2(rect.min.x + 8.0, rect.center().y), Align2::LEFT_CENTER, shown, body(), c(t.text));
    let a = arrow.center();
    let r = FRAME_H * 0.18;
    p.add(egui::Shape::convex_polygon(
        vec![pos2(a.x - r * 1.2, a.y - r * 0.6), pos2(a.x + r * 1.2, a.y - r * 0.6), pos2(a.x, a.y + r * 0.8)],
        c(t.text),
        Stroke::NONE,
    ));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let mut chosen = None;
    egui::popup_below_widget(ui, id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(width - 14.0);
        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            for (i, it) in items.iter().enumerate() {
                if selectable(ui, current == Some(i), it).clicked() {
                    chosen = Some(i);
                }
            }
        });
    });
    chosen
}

pub fn selectable(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let t = th();
    let g = galley(ui, label, c(t.text));
    let w = ui.available_width().max(g.size().x + 8.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, g.size().y + 6.0), Sense::click());
    if selected || resp.hovered() {
        ui.painter().rect_filled(rect, 2.0, if resp.hovered() { c(t.panel_act) } else { c(t.panel_hi) });
    }
    ui.painter().galley(pos2(rect.min.x + 4.0, rect.center().y - g.size().y / 2.0), g, c(t.text));
    resp
}

/// The LED next to the version: a soft halo and a dot.
pub fn led(ui: &mut Ui, col: Color32) {
    let r = 4.0;
    let h = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, _) = ui.allocate_exact_size(vec2(2.0 * r + 2.0, h), Sense::hover());
    let p = pos2(rect.min.x + r + 1.0, rect.center().y);
    ui.painter().circle_filled(p, r + 2.5, col.gamma_multiply(0.2));
    ui.painter().circle_filled(p, r, col);
}

pub fn label(ui: &mut Ui, text: &str, rgb: u32) -> Response {
    ui.label(egui::RichText::new(text).color(c(rgb)).font(body()))
}

pub fn dim(ui: &mut Ui, text: &str) -> Response {
    label(ui, text, th().dim)
}

/// Text placed against the right edge of the row.
pub fn text_right(ui: &mut Ui, text: &str, rgb: u32) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(egui::RichText::new(text).color(c(rgb)).font(body()));
    });
}

/// The fold of GAMES: a small triangle and the title in the accent, no filled bar.
pub fn fold_header(ui: &mut Ui, open: &mut bool, title: &str) -> bool {
    let t = th();
    let g = galley(ui, title, c(t.accent));
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, g.size().y + 2.0), Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    let a = pos2(rect.min.x + 16.0, rect.center().y);
    let r = 4.0;
    let pts = if *open {
        vec![pos2(a.x - r, a.y - r * 0.6), pos2(a.x + r, a.y - r * 0.6), pos2(a.x, a.y + r * 0.7)]
    } else {
        vec![pos2(a.x - r * 0.6, a.y - r), pos2(a.x + r * 0.7, a.y), pos2(a.x - r * 0.6, a.y + r)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, c(t.accent), Stroke::NONE));
    ui.painter().galley(pos2(rect.min.x + 33.0, rect.center().y - g.size().y / 2.0), g, c(t.accent));
    resp.clicked()
}

/// A horizontal line in the border colour.
pub fn separator(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, c(th().border)));
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A tab: a small button, lit in the accent with a line under it when selected.
pub fn tab(ui: &mut Ui, label: &str, selected: bool, marked: bool) -> Response {
    let t = th();
    let g = galley(ui, label, c(if selected { t.accent } else if marked { t.text } else { t.dim }));
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0, FRAME_H), Sense::click());
    let p = ui.painter();
    let fill = if selected {
        c(t.panel_act)
    } else if resp.hovered() {
        c(t.panel_hi)
    } else {
        c(t.panel)
    };
    p.rect_filled(rect, 2.0, fill);
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, c(if selected { t.accent } else { t.border })), StrokeKind::Inside);
    if selected {
        p.hline(rect.x_range().shrink(3.0), rect.max.y - 2.0, Stroke::new(2.0, c(t.accent)));
    }
    if marked && !selected {
        p.circle_filled(pos2(rect.max.x - 5.0, rect.min.y + 5.0), 2.5, c(t.accent));
    }
    p.galley(rect.center() - g.size() / 2.0, g, c(t.text));
    resp
}

/// A section title inside a block, in the theme's section colour.
pub fn title(ui: &mut Ui, text: &str) {
    label(ui, text, th().section);
}

/// A title in the accent, like SETTINGS' section names.
pub fn accent_title(ui: &mut Ui, text: &str) {
    label(ui, text, th().accent);
}

/// The response curve editor: four points dragged on a small graph.
pub fn curve_editor(ui: &mut Ui, points: &mut [[i32; 2]; 4], size: egui::Vec2) -> bool {
    let t = th();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, c(t.graph));
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
    for i in 1..4 {
        let f = i as f32 / 4.0;
        p.hline(rect.x_range(), rect.max.y - rect.height() * f, Stroke::new(1.0, c(t.border_lt)));
        p.vline(rect.min.x + rect.width() * f, rect.y_range(), Stroke::new(1.0, c(t.border_lt)));
    }
    p.line_segment([rect.left_bottom(), rect.right_top()], Stroke::new(1.0, ca(t.dim, 90)));
    let to = |q: [i32; 2]| pos2(rect.min.x + rect.width() * q[0] as f32 / 100.0, rect.max.y - rect.height() * q[1] as f32 / 100.0);
    let mut pts = vec![rect.left_bottom()];
    pts.extend(points.iter().map(|q| to(*q)));
    p.add(egui::Shape::line(pts, Stroke::new(1.5, c(t.accent))));
    let mut changed = false;
    for i in 0..4 {
        let at = to(points[i]);
        let id = ui.id().with(("curve", i));
        let r = ui.interact(Rect::from_center_size(at, vec2(14.0, 14.0)), id, Sense::drag());
        if r.dragged() {
            if let Some(pp) = r.interact_pointer_pos() {
                let lo = if i == 0 { 0 } else { points[i - 1][0] + 1 };
                let hi = if i == 3 { 100 } else { points[i + 1][0] - 1 };
                let x = (((pp.x - rect.min.x) / rect.width()) * 100.0).round() as i32;
                let y = (((rect.max.y - pp.y) / rect.height()) * 100.0).round() as i32;
                points[i] = [x.clamp(lo, hi.max(lo)), y.clamp(0, 100)];
                changed = true;
            }
        }
        p.circle_filled(at, if r.hovered() || r.dragged() { 6.0 } else { 4.5 }, c(t.accent));
        p.circle_stroke(at, 6.0, Stroke::new(1.0, c(t.bg)));
    }
    changed
}
