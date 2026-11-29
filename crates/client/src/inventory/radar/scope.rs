//! Scope geometry, drawing, and direct interaction with plotted contacts.
use super::{Contact, Kind, RadarState, bearing, tiles};
use bevy::math::Vec2;
use bevy_egui::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::f32::consts::{FRAC_PI_2, TAU};

const PHOSPHOR: Color32 = Color32::from_rgb(125, 214, 138);

pub(super) struct View {
    pub diameter: f32,
    pub range: f32,
    pub time: f64,
    pub active: bool,
    pub pulse: Option<f32>,
}

#[derive(Clone, Copy)]
struct Projection {
    screen: Pos2,
    center: Vec2,
    pixels_per_unit: f32,
}

impl Projection {
    fn project(self, world: Vec2) -> Pos2 {
        let delta = (world - self.center) * self.pixels_per_unit;
        self.screen + vec2(delta.x, -delta.y)
    }

    fn unproject(self, screen: Pos2) -> Vec2 {
        let delta = (screen - self.screen) / self.pixels_per_unit;
        self.center + Vec2::new(delta.x, -delta.y)
    }
}

pub(super) fn show(ui: &mut egui::Ui, state: &mut RadarState, contacts: &[Contact], view: View) {
    let (rect, response) = ui.allocate_exact_size(
        egui::Vec2::splat(view.diameter),
        egui::Sense::click_and_drag(),
    );
    let center = rect.center();
    let radius = view.diameter * 0.5 - 18.;
    let mut range = view.range;
    let mut projection = Projection {
        screen: center,
        center: state.center,
        pixels_per_unit: radius / range,
    };
    let pointer = response
        .hover_pos()
        .filter(|point| point.distance(center) <= radius);
    if let Some(pointer) = pointer {
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            state.zoom(
                range,
                (-scroll * 0.007).exp(),
                projection.unproject(pointer),
            );
            range = state.range.unwrap_or(range);
        }
    }
    if response.dragged() {
        let delta = response.drag_delta() / (radius / range);
        state.center -= Vec2::new(delta.x, -delta.y);
        state.center = state.center.clamp(
            Vec2::splat(-super::MAX_RANGE),
            Vec2::splat(super::MAX_RANGE),
        );
        state.range = Some(range);
    }
    projection.center = state.center;
    projection.pixels_per_unit = radius / range;
    if response.secondary_clicked()
        && let Some(at) = response
            .interact_pointer_pos()
            .filter(|point| point.distance(center) <= radius)
    {
        state.pin = Some(projection.unproject(at));
        state.selected = Some(super::ContactId::Pin);
        state.waypoint = Some(super::ContactId::Pin);
    }
    let painter = ui.painter_at(rect);
    draw_face(&painter, rect, radius, range, &view);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
    let mut hovered = None;
    let mut closest = f32::INFINITY;
    for contact in contacts {
        let point = projection.project(contact.position);
        if point.distance(center) > radius - 3. {
            continue;
        }
        if let Some(pointer) = pointer {
            let distance = point.distance(pointer);
            if distance < closest && distance <= 11. {
                closest = distance;
                hovered = Some(contact);
            }
        }
        let waypoint = state.waypoint == Some(contact.id);
        let selected = state.selected == Some(contact.id);
        marker(
            &painter,
            point,
            contact.kind,
            if radius < 75. { 0.77 } else { 1. },
        );
        if selected || waypoint {
            destination(&painter, point, waypoint);
        }
    }
    if let Some(contact) = hovered {
        destination(&painter, projection.project(contact.position), false);
        if response.clicked() {
            state.selected = Some(contact.id);
        }
        let player = contacts
            .iter()
            .find(|c| c.id == super::ContactId::Pilot)
            .map_or(Vec2::ZERO, |c| c.position);
        response.on_hover_ui_at_pointer(|ui| {
            ui.strong(contact.name.as_ref());
            ui.small(format!(
                "{} · {}",
                contact.kind.label(),
                bearing(contact.position - player)
            ));
            ui.small(contact.status);
        });
    }
}

fn draw_face(p: &Painter, rect: Rect, radius: f32, range: f32, view: &View) {
    let center = rect.center();
    let rim = Color32::from_rgb(51, 76, 64);
    p.rect_filled(rect, 4, Color32::from_rgb(11, 19, 17));
    p.rect_stroke(
        rect.shrink(0.5),
        4,
        Stroke::new(1., rim),
        egui::StrokeKind::Inside,
    );
    p.circle_filled(center, radius + 6., Color32::from_rgb(23, 42, 33));
    p.circle_filled(center, radius + 2., Color32::from_rgb(4, 10, 9));
    p.circle_filled(center, radius, Color32::from_rgb(6, 20, 14));
    p.circle_stroke(
        center,
        radius + 0.5,
        Stroke::new(2., PHOSPHOR.gamma_multiply(0.22)),
    );
    for offset in [-0.75, -0.5, -0.25, 0., 0.25, 0.5, 0.75] {
        let offset = radius * offset;
        let half = (radius * radius - offset * offset).sqrt();
        let grid = Stroke::new(1., Color32::from_rgb(17, 42, 29));
        p.line_segment(
            [center + vec2(offset, -half), center + vec2(offset, half)],
            grid,
        );
        p.line_segment(
            [center + vec2(-half, offset), center + vec2(half, offset)],
            grid,
        );
    }
    let mut line = -radius + 2.;
    while line < radius {
        let half = (radius * radius - line * line).sqrt();
        p.line_segment(
            [center + vec2(-half, line), center + vec2(half, line)],
            Stroke::new(0.5, Color32::from_white_alpha(9)),
        );
        line += 5.;
    }

    let sweep = (view.time * 1.25).rem_euclid(f64::from(TAU)) as f32 - FRAC_PI_2;
    let end = |angle| center + egui::Vec2::angled(angle) * radius;
    let trail = if view.active { 1.45 } else { 0.95 };
    for i in 0..28 {
        let t = i as f32 / 28.;
        let alpha = ((1. - t).powi(2) * if view.active { 90. } else { 58. }) as u8;
        p.add(Shape::convex_polygon(
            vec![
                center,
                end(sweep - t * trail),
                end(sweep - (t + 1. / 28.) * trail),
            ],
            Color32::from_rgba_unmultiplied(76, 221, 110, alpha),
            Stroke::NONE,
        ));
    }
    p.line_segment(
        [center, end(sweep)],
        Stroke::new(3., PHOSPHOR.gamma_multiply(0.23)),
    );
    p.line_segment(
        [center, end(sweep)],
        Stroke::new(1., PHOSPHOR.gamma_multiply(0.76)),
    );
    if let Some(age) = view.pulse {
        let fraction = (age / 1.45).clamp(0., 1.);
        p.circle_stroke(
            center,
            radius * fraction,
            Stroke::new(2., PHOSPHOR.gamma_multiply((1. - fraction) * 0.85)),
        );
    }

    for i in 1..=4 {
        let r = radius * i as f32 / 4.;
        p.circle_stroke(
            center,
            r,
            Stroke::new(
                1.,
                PHOSPHOR.gamma_multiply(if i == 4 { 0.48 } else { 0.29 }),
            ),
        );
        if radius >= 78. || i % 2 == 0 {
            let label = format!("{}t", tiles(range * i as f32 / 4.));
            let text =
                p.layout_no_wrap(label, FontId::monospace(9.), PHOSPHOR.gamma_multiply(0.84));
            let pos = center + egui::Vec2::angled(-0.63) * r - text.size() * 0.5;
            p.rect_filled(
                Rect::from_min_size(pos, text.size()).expand(1.),
                1,
                Color32::from_rgb(7, 24, 15),
            );
            p.galley(pos, text, PHOSPHOR);
        }
    }
    for i in 0..48 {
        let direction = egui::Vec2::angled(i as f32 / 48. * TAU - FRAC_PI_2);
        let outer = center + direction * (radius + if i % 4 == 0 { 5. } else { 2.5 });
        p.line_segment([center + direction * radius, outer], Stroke::new(1., rim));
    }
    for (index, label) in ["N", "E", "S", "W"].into_iter().enumerate() {
        let point =
            center + egui::Vec2::angled(index as f32 * FRAC_PI_2 - FRAC_PI_2) * (radius + 11.);
        p.text(
            point,
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(10.),
            PHOSPHOR,
        );
    }
    for corner in [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ] {
        let delta = center - corner;
        let inward = vec2(delta.x.signum(), delta.y.signum());
        let bolt = corner + inward * 6.;
        p.circle_filled(bolt, 2., rim);
        p.line_segment(
            [bolt - vec2(1., 0.), bolt + vec2(1., 0.)],
            Stroke::new(1., Color32::BLACK),
        );
    }
}

pub(super) fn marker(p: &Painter, center: Pos2, kind: Kind, scale: f32) {
    let at = |x, y| center + vec2(x, y) * scale;
    let tint = kind.tint();
    let stroke = Stroke::new(1.25, tint);
    let black = Color32::from_rgb(7, 20, 13);
    let rect = |w, h| Rect::from_center_size(center, vec2(w, h) * scale);
    p.circle_filled(center, 9. * scale, tint.gamma_multiply(0.11));
    match kind {
        Kind::Hull => {
            p.add(Shape::convex_polygon(
                vec![
                    at(-7., 3.),
                    at(0., -6.),
                    at(7., 3.),
                    at(4., 5.),
                    at(-4., 5.),
                ],
                black,
                stroke,
            ));
            p.rect_filled(rect(3., 3.), 0, tint);
        }
        Kind::Pilot => {
            p.circle_filled(center, 4.8 * scale, black);
            p.circle_stroke(center, 4.8 * scale, stroke);
            p.circle_filled(center, 1.8 * scale, tint);
        }
        Kind::Crew => {
            p.rect_filled(rect(8., 8.), 1, black);
            p.rect_stroke(rect(8., 8.), 1, stroke, egui::StrokeKind::Inside);
            p.circle_filled(center, 1.2 * scale, tint);
        }
        Kind::Resource | Kind::Depleted => {
            p.add(Shape::convex_polygon(
                vec![at(0., -5.), at(5., 0.), at(0., 5.), at(-5., 0.)],
                black,
                stroke,
            ));
            if kind == Kind::Depleted {
                p.line_segment([at(-3., 3.), at(3., -3.)], stroke);
            } else {
                p.circle_filled(center, 1.7 * scale, tint);
            }
        }
        Kind::Wreck => {
            p.line_segment([at(-6., -5.), at(-6., 4.)], stroke);
            p.line_segment([at(-6., 4.), at(4., 4.)], stroke);
            p.line_segment([at(-3., -4.), at(5., -4.)], stroke);
            p.line_segment([at(5., -4.), at(5., 1.)], stroke);
        }
        Kind::Unknown => {
            p.circle_filled(center, 5. * scale, black);
            p.circle_stroke(center, 5. * scale, stroke);
            p.text(
                center,
                Align2::CENTER_CENTER,
                "?",
                FontId::monospace(9. * scale),
                tint,
            );
        }
        Kind::Pin => {
            p.add(Shape::convex_polygon(
                vec![at(0., -6.), at(5., 0.), at(0., 6.), at(-5., 0.)],
                black,
                stroke,
            ));
            p.circle_filled(center, 1.9 * scale, tint);
        }
        Kind::Rescue => {
            p.circle_stroke(center, 5.6 * scale, stroke);
            p.line_segment([at(-3., -3.), at(3., 3.)], stroke);
            p.line_segment([at(-3., 3.), at(3., -3.)], stroke);
        }
        Kind::Beacon => {
            p.circle_stroke(center, 5.6 * scale, stroke);
            p.line_segment([at(-3., 0.), at(3., 0.)], stroke);
            p.line_segment([at(0., -3.), at(0., 3.)], stroke);
        }
    }
}

fn destination(p: &Painter, center: Pos2, waypoint: bool) {
    let tint = if waypoint {
        super::paint::QUEST
    } else {
        PHOSPHOR
    };
    let stroke = Stroke::new(1.25, tint);
    for (x, y) in [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)] {
        let corner = center + vec2(x, y) * 10.;
        p.line_segment([corner, corner - vec2(x * 4., 0.)], stroke);
        p.line_segment([corner, corner - vec2(0., y * 4.)], stroke);
    }
    if waypoint {
        p.text(
            center + vec2(0., -12.),
            Align2::CENTER_BOTTOM,
            "NAV",
            FontId::monospace(8.),
            tint,
        );
    }
}
