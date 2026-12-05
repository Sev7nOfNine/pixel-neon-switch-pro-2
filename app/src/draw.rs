#![allow(dead_code)]
//! The neon drawings of the four controllers: the Pro Controller 2 from Steady Pad's outline,
//! the Joy-Con 2 and the GameCube controller drawn here from simple shapes. Pressed controls
//! light up, the sticks show where they are.

use crate::model::Btn;
use crate::pad_art;
use crate::proto::{self, Input};
use crate::theme::{c, ca, th};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};

const GLOW: [(f32, f32); 2] = [(3.0, 12.0), (1.5, 30.0)];
pub const CYAN: u32 = 0x5FD7FF;
pub const CORAL: u32 = 0xFF7A6A;
pub const GC_GREEN: u32 = 0x39E6A0;
pub const GC_YELLOW: u32 = 0xFFD35A;

fn glow_alpha(a: f32, glow: f32) -> u8 {
    (a * glow).clamp(0.0, 255.0) as u8
}

/// A line that glows like the themes' neon frame: wide faint passes under a sharp core.
pub fn neon_path(p: &Painter, pts: &[Pos2], closed: bool, rgb: u32, w: f32, glow: f32) {
    if pts.len() < 2 {
        return;
    }
    let n = if closed { pts.len() } else { pts.len() - 1 };
    if !th().light && glow > 0.0 {
        for (extra, a) in GLOW {
            let s = Stroke::new(w + extra, ca(rgb, glow_alpha(a, glow)));
            for i in 0..n {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
        }
    }
    let s = Stroke::new(w, c(rgb));
    if closed {
        p.add(egui::Shape::closed_line(pts.to_vec(), s));
    } else {
        p.add(egui::Shape::line(pts.to_vec(), s));
    }
}

pub fn neon_circle(p: &Painter, ctr: Pos2, r: f32, rgb: u32, w: f32, glow: f32) {
    let pts: Vec<Pos2> = (0..40).map(|i| {
        let a = i as f32 / 40.0 * std::f32::consts::TAU;
        pos2(ctr.x + a.cos() * r, ctr.y + a.sin() * r)
    }).collect();
    neon_path(p, &pts, true, rgb, w, glow);
}

pub fn poly_area(poly: &[(f32, f32)]) -> f32 {
    let n = poly.len();
    (0..n).map(|i| poly[i].0 * poly[(i + 1) % n].1 - poly[(i + 1) % n].0 * poly[i].1).sum::<f32>().abs() / 2.0
}

pub fn centroid(pts: &[Pos2]) -> Pos2 {
    let n = pts.len().max(1) as f32;
    pos2(pts.iter().map(|q| q.x).sum::<f32>() / n, pts.iter().map(|q| q.y).sum::<f32>() / n)
}

fn inside_poly(pts: &[Pos2], q: Pos2) -> bool {
    let mut inside = false;
    let mut j = pts.len().wrapping_sub(1);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y + 1e-6) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Fills any simple polygon by cutting ears (the zones are often concave).
pub fn fill_poly(p: &Painter, pts: &[Pos2], col: Color32) {
    if pts.len() < 3 {
        return;
    }
    let signed: f32 = (0..pts.len()).map(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        a.x * b.y - b.x * a.y
    }).sum();
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    if signed < 0.0 {
        idx.reverse();
    }
    let mut mesh = egui::epaint::Mesh::default();
    for q in pts {
        mesh.colored_vertex(*q, col);
    }
    let cross = |a: Pos2, b: Pos2, c2: Pos2| (b.x - a.x) * (c2.y - a.y) - (b.y - a.y) * (c2.x - a.x);
    let mut guard = 0;
    while idx.len() > 3 && guard < 20000 {
        guard += 1;
        let n = idx.len();
        let mut cut = false;
        for k in 0..n {
            let (ia, ib, ic) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c2) = (pts[ia], pts[ib], pts[ic]);
            if cross(a, b, c2) <= 0.0 {
                continue;
            }
            let tri = [a, b, c2];
            if idx.iter().any(|&m| m != ia && m != ib && m != ic && inside_poly(&tri, pts[m])) {
                continue;
            }
            mesh.add_triangle(ia as u32, ib as u32, ic as u32);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut {
            break;
        }
    }
    if idx.len() == 3 {
        mesh.add_triangle(idx[0] as u32, idx[1] as u32, idx[2] as u32);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// A closed Catmull-Rom curve through the points: smooth outlines from a few points.
fn smooth_closed(pts: &[Pos2], steps: usize) -> Vec<Pos2> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * steps);
    for i in 0..n {
        let (p0, p1, p2, p3) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, cc: f32, d: f32| 0.5 * (2.0 * b + (-a + cc) * t + (2.0 * a - 5.0 * b + 4.0 * cc - d) * t2 + (-a + 3.0 * b - 3.0 * cc + d) * t3);
            out.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y)));
        }
    }
    out
}

/// A rounded rectangle as points, each corner with its own radius (tl, tr, br, bl).
fn rounded(r: Rect, rad: [f32; 4]) -> Vec<Pos2> {
    let mut v = Vec::new();
    let corners = [
        (pos2(r.min.x + rad[0], r.min.y + rad[0]), rad[0], 180.0f32),
        (pos2(r.max.x - rad[1], r.min.y + rad[1]), rad[1], 270.0),
        (pos2(r.max.x - rad[2], r.max.y - rad[2]), rad[2], 0.0),
        (pos2(r.min.x + rad[3], r.max.y - rad[3]), rad[3], 90.0),
    ];
    for (ctr, rr, start) in corners {
        for k in 0..=10 {
            let a = (start + k as f32 * 9.0).to_radians();
            v.push(pos2(ctr.x + a.cos() * rr, ctr.y + a.sin() * rr));
        }
    }
    v
}

/// The colours of one drawing.
#[derive(Clone, Copy)]
pub struct Look {
    pub body: u32,
    pub lit: u32,
    /// Dimmed when no controller is there yet.
    pub ghost: bool,
}

impl Look {
    pub fn live() -> Look {
        Look { body: th().pad, lit: th().accent, ghost: false }
    }
    pub fn ghost() -> Look {
        Look { body: th().pad, lit: th().accent, ghost: true }
    }
    fn w(&self, base: f32) -> f32 {
        if self.ghost {
            base * 0.8
        } else {
            base
        }
    }
    fn g(&self, base: f32) -> f32 {
        if self.ghost {
            base * 0.35
        } else {
            base
        }
    }
}

fn pressed(inp: Option<&Input>, bit: u32) -> bool {
    inp.map(|i| i.buttons & bit != 0).unwrap_or(false)
}

/// A small round button: lit when pressed, its letter inside.
fn button(p: &Painter, ctr: Pos2, r: f32, on: bool, label: &str, rgb: u32, look: &Look) {
    if on {
        p.circle_filled(ctr, r, ca(look.lit, 150));
    }
    neon_circle(p, ctr, r, if on { look.lit } else { rgb }, look.w(1.0), look.g(0.5));
    if !label.is_empty() {
        p.text(ctr, Align2::CENTER_CENTER, label, FontId::proportional((r * 1.15).clamp(7.0, 18.0)), if on { c(th().bg) } else { c(rgb) });
    }
}

/// A stick: its gate, and the cap where the stick is.
fn stick(p: &Painter, ctr: Pos2, r: f32, v: Option<(f32, f32)>, on: bool, rgb: u32, look: &Look) {
    neon_circle(p, ctr, r, rgb, look.w(1.0), look.g(0.4));
    let (x, y) = v.unwrap_or((0.0, 0.0));
    let cap = pos2(ctr.x + x * r * 0.45, ctr.y - y * r * 0.45);
    if on {
        p.circle_filled(cap, r * 0.62, ca(look.lit, 150));
    }
    neon_circle(p, cap, r * 0.62, if on || v.map(|q| q.0.abs() + q.1.abs() > 0.05).unwrap_or(false) { look.lit } else { rgb }, look.w(1.2), look.g(0.6));
}

/// The Pro Controller 2, front or back, from Steady Pad's outline: pressed controls fill in the
/// accent, the chosen one glows thick in the accent, the one under the mouse is outlined.
/// Returns the control under `pointer`.
/// The drawing fitted in `area`: its scale and the map from reWASD's units to the screen.
fn fit(area: Rect, back: bool) -> (&'static pad_art::PadArt, f32, impl Fn(f32, f32) -> Pos2 + Copy) {
    let art = if back { &pad_art::SWITCH2_BACK } else { &pad_art::SWITCH2 };
    let (l, tp, r, bt) = art.bbox;
    let s = (area.width() / (r - l)).min(area.height() / (bt - tp));
    let mid = pos2((l + r) / 2.0, (tp + bt) / 2.0);
    let o = area.center();
    (art, s, move |x: f32, y: f32| pos2(o.x + (x - mid.x) * s, o.y + (y - mid.y) * s))
}

/// Where each control of the drawing sits on screen (the centre of its shape), for the labels
/// around the controller.
pub fn anchors(area: Rect, back: bool) -> Vec<(Btn, Pos2)> {
    let (art, _, at) = fit(area, back);
    art.controls
        .iter()
        .map(|(b, _, polys)| (*b, centroid(&polys[0].iter().map(|(x, y)| at(*x, *y)).collect::<Vec<_>>())))
        .collect()
}

/// `hl`: a control lit as if hovered, because the mouse is on its label.
pub fn pro2(p: &Painter, area: Rect, inp: Option<&Input>, look: &Look, back: bool, chosen: Option<Btn>, pointer: Option<Pos2>, hl: Option<Btn>) -> Option<Btn> {
    let (art, s, at) = fit(area, back);
    let screen = |poly: &[(f32, f32)]| -> Vec<Pos2> { poly.iter().map(|(x, y)| at(*x, *y)).collect() };
    let small = s < 0.55;
    for poly in art.body {
        neon_path(p, &screen(poly), false, look.body, look.w(if small { 1.0 } else { 1.4 }), look.g(0.8));
    }
    for shape in art.decor {
        for poly in shape.iter() {
            let pts = screen(poly);
            let size = Rect::from_points(&pts).size().max_elem();
            neon_path(p, &pts, false, look.body, look.w(0.7), if size < 16.0 { 0.0 } else { look.g(0.25) });
        }
    }
    let lit: Vec<Btn> = inp.map(|i| (0..32).filter_map(|b| if i.buttons & (1 << b) != 0 { proto::art_btn_for(1 << b) } else { None }).collect()).unwrap_or_default();
    let hovered: Option<Btn> = pointer.and_then(|pp| {
        art.controls
            .iter()
            .filter(|(b, _, polys)| !matches!(b, Btn::LsUp | Btn::LsDown | Btn::LsLeft | Btn::LsRight | Btn::RsUp | Btn::RsDown | Btn::RsLeft | Btn::RsRight) && polys.iter().any(|q| inside_poly(&screen(q), pp)))
            .min_by(|a, b| poly_area(a.2[0]).partial_cmp(&poly_area(b.2[0])).unwrap())
            .map(|x| x.0)
    });
    let mut order: Vec<&(Btn, u8, &[pad_art::Poly])> = art.controls.iter().collect();
    order.sort_by(|a, b| poly_area(b.2[0]).partial_cmp(&poly_area(a.2[0])).unwrap());
    let pink = th().press;
    for (btn, kind, polys) in order {
        if matches!(btn, Btn::LsUp | Btn::LsDown | Btn::LsLeft | Btn::LsRight | Btn::RsUp | Btn::RsDown | Btn::RsLeft | Btn::RsRight) {
            continue;
        }
        let on = lit.contains(btn);
        let sel = chosen == Some(*btn);
        let hov = hovered == Some(*btn) || hl == Some(*btn) || (hl == Some(Btn::Up) && matches!(btn, Btn::Down | Btn::Left | Btn::Right));
        for poly in polys.iter() {
            let pts = screen(poly);
            // A pressed button lights up in the theme's own highlight (NEON: pink), filled, with a
            // glowing edge (Mel, 05/12/2026). The chosen button isn't lit: nothing stays on.
            if on {
                fill_poly(p, &pts, ca(pink, 190));
            } else if hov {
                fill_poly(p, &pts, ca(look.lit, 30));
            }
            if on {
                neon_path(p, &pts, true, pink, look.w(2.0), look.g(1.6));
            } else if hov {
                neon_path(p, &pts, true, look.lit, look.w(1.0), look.g(0.8));
            } else if *kind >= 1 {
                neon_path(p, &pts, true, look.body, look.w(0.7), look.g(0.25));
            }
        }
        // The back is drawn mirrored, so its letters are written here.
        if back {
            let c0 = centroid(&screen(polys[0]));
            let col = if on { th().bg } else { look.body };
            p.text(c0, Align2::CENTER_CENTER, back_label(*btn), FontId::proportional((s * 22.0).clamp(9.0, 18.0)), c(col));
        }
    }
    // ZL and ZR live on the back view only (Mel, 05/12/2026): no pills on the front.
    // The sticks, live.
    if !back {
        for (btn, v) in [(Btn::LS, inp.map(|i| i.left)), (Btn::RS, inp.map(|i| i.right))] {
            if let Some((_, _, polys)) = art.controls.iter().find(|x| x.0 == btn) {
                let pts = screen(polys[0]);
                let ctr = centroid(&pts);
                let rad = pts.iter().map(|q| q.distance(ctr)).fold(0.0f32, f32::max) * 0.55;
                if let Some((x, y)) = v {
                    let dot = pos2(ctr.x + x * rad, ctr.y - y * rad);
                    p.circle_filled(dot, (rad * 0.22).max(2.0), c(look.lit));
                }
            }
        }
    }
    hovered
}

/// The Switch names written on the back view.
fn back_label(b: Btn) -> &'static str {
    match b {
        Btn::GL => "GL",
        Btn::GR => "GR",
        Btn::LB => "L",
        Btn::RB => "R",
        Btn::LT => "ZL",
        Btn::RT => "ZR",
        _ => "",
    }
}

/// A control of the drawing as the Switch button it is.
pub fn switch_bit_of(b: Btn) -> Option<u32> {
    (0..32).map(|k| 1u32 << k).find(|bit| proto::art_btn_for(*bit) == Some(b))
}

/// The battery: an outline with one to three bars (high, medium, low).
pub fn battery(p: &Painter, rect: Rect, v: Option<f32>) {
    let t = th();
    let body = Rect::from_min_max(rect.min, pos2(rect.max.x - 3.0, rect.max.y));
    let tip = Rect::from_min_max(pos2(body.max.x, rect.center().y - rect.height() * 0.2), pos2(rect.max.x, rect.center().y + rect.height() * 0.2));
    let (bars, col) = match v.map(proto::battery_state) {
        Some(proto::Battery::High) => (3, t.ok),
        Some(proto::Battery::Medium) => (2, t.accent),
        Some(proto::Battery::Low) => (1, t.warn),
        None => (0, t.dim),
    };
    p.rect_stroke(body, 2.0, Stroke::new(1.0, c(col)), egui::StrokeKind::Inside);
    p.rect_filled(tip, 1.0, c(col));
    let inner = body.shrink(2.5);
    let bw = (inner.width() - 4.0) / 3.0;
    for k in 0..bars {
        let x = inner.min.x + k as f32 * (bw + 2.0);
        p.rect_filled(Rect::from_min_size(pos2(x, inner.min.y), vec2(bw, inner.height())), 1.0, c(col));
    }
}

/// The four player LEDs, lit like the controller's own (LED_PATTERN).
pub fn player_leds(p: &Painter, left: Pos2, player: usize) {
    let pat = proto::LED_PATTERN[player.min(8)];
    let t = th();
    for k in 0..4 {
        let ctr = pos2(left.x + k as f32 * 11.0, left.y);
        if pat & (1 << k) != 0 {
            p.circle_filled(ctr, 6.0, ca(t.accent, 50));
            p.circle_filled(ctr, 3.5, c(t.accent));
        } else {
            p.circle_stroke(ctr, 3.5, Stroke::new(1.0, c(t.dim)));
        }
    }
}
