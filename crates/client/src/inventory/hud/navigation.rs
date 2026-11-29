//! Compass and off-screen navigation for the north-up gameplay camera.
use super::super::{
    presentation as paint,
    radar::{self, Kind},
    state::InventoryClient,
};
use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, FontId, Pos2, Rect, Shape, Stroke, Vec2 as EVec2};
use shared::inventory::{InventoryConfig, survival::SUITS};

pub(in crate::inventory) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    client: &InventoryClient,
    player: Vec2,
    crew: &[(u64, Vec2)],
    camera: Option<(&Camera, &GlobalTransform)>,
) {
    let Some(view) = client.expedition_view() else {
        return;
    };
    let selected = radar::hud(config, client, crew);
    let (name, destination, kind) = selected.as_ref().map_or(
        ("Main hull", Vec2::ZERO, Kind::Hull),
        |(name, destination, kind)| (name.as_ref(), *destination, *kind),
    );
    let delta = destination - player;
    let target = (delta.length_squared() >= 1.).then(|| radar::azimuth(delta));
    let screen = ctx.viewport_rect();
    let camera_heading = camera.map_or(0., |(_, transform)| {
        radar::azimuth(transform.up().truncate())
    });
    let gauges = if view
        .gear
        .suit
        .as_ref()
        .is_some_and(|suit| suit.item == SUITS[1])
    {
        4.
    } else {
        3.
    };
    let survival = (screen.width() * 0.066).clamp(39., 59.) * gauges + 26.;
    let centered = screen.width() >= 386. + 2. * survival;
    let width = if centered {
        376.
    } else {
        (screen.width() - survival - 12.).clamp(140., 376.)
    };
    egui::Area::new("expedition_compass".into())
        .movable(false)
        .interactable(false)
        .anchor(
            if centered {
                Align2::CENTER_TOP
            } else {
                Align2::LEFT_TOP
            },
            [if centered { 0. } else { 8. }, 7.],
        )
        .show(ctx, |ui| {
            paint::card().inner_margin(5).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 3.;
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(width, 34.), egui::Sense::hover());
                tape(ui.painter(), rect, camera_heading, target);
                ui.vertical_centered(|ui| {
                    ui.horizontal(|ui| {
                        let (icon, _) =
                            ui.allocate_exact_size(EVec2::splat(14.), egui::Sense::hover());
                        radar::draw_marker(ui.painter(), icon.center(), kind, 0.78);
                        ui.label(egui::RichText::new(name).strong().color(paint::QUEST));
                        ui.label(
                            egui::RichText::new(radar::bearing(delta))
                                .monospace()
                                .size(11.)
                                .color(paint::CREAM),
                        );
                    });
                });
            });
        });
    if let Some((camera, transform)) = camera
        && client.station.is_none()
        && client.state.open_container.is_none()
        && let Some((point, direction)) = screen_edge(screen, camera, transform, destination)
    {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            "navigation_edge".into(),
        ));
        let side = egui::vec2(-direction.y, direction.x);
        painter.circle_filled(point, 13., paint::INK);
        painter.circle_stroke(point, 12., Stroke::new(1., paint::QUEST));
        radar::draw_marker(&painter, point, kind, 0.9);
        painter.add(Shape::convex_polygon(
            vec![
                point + direction * 22.,
                point + direction * 14. + side * 4.,
                point + direction * 14. - side * 4.,
            ],
            paint::QUEST,
            Stroke::NONE,
        ));
    }
}

fn tape(p: &egui::Painter, rect: Rect, heading: f32, target: Option<f32>) {
    p.rect_filled(rect, 2, paint::INK);
    let center = rect.center().x;
    let width = rect.width() - 20.;
    let x = |offset: f32| center + width * offset / 360.;
    let bearing = |angle: f32| (angle - heading + 180.).rem_euclid(360.) - 180.;
    for i in 0..24 {
        let offset = bearing(i as f32 * 15.);
        let at = x(offset);
        let major = i % 6 == 0;
        let diagonal = i % 3 == 0;
        let color = if major { paint::CREAM } else { paint::BORDER };
        p.line_segment(
            [
                egui::pos2(at, rect.bottom() - 3.),
                egui::pos2(at, rect.bottom() - if major { 14. } else { 8. }),
            ],
            Stroke::new(1., color),
        );
        if diagonal && (width >= 240. || major) {
            p.text(
                egui::pos2(at, rect.top() + 5.),
                Align2::CENTER_TOP,
                ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][i / 3],
                FontId::monospace(if major { 13. } else { 10. }),
                color,
            );
        } else if width >= 310. && i % 3 == 2 {
            p.text(
                egui::pos2(at, rect.top() + 17.),
                Align2::CENTER_TOP,
                i * 15,
                FontId::monospace(8.),
                paint::MUTED.gamma_multiply(0.72),
            );
        }
    }
    p.line_segment(
        [
            egui::pos2(center, rect.top()),
            egui::pos2(center, rect.top() + 3.),
        ],
        Stroke::new(2., paint::ACCENT),
    );
    if let Some(angle) = target {
        let at = egui::pos2(x(bearing(angle)), rect.bottom() - 1.);
        p.add(Shape::convex_polygon(
            vec![
                at - egui::vec2(0., 5.),
                at + egui::vec2(5., 0.),
                at + egui::vec2(0., 5.),
                at - egui::vec2(5., 0.),
            ],
            paint::QUEST,
            Stroke::NONE,
        ));
    }
}

fn screen_edge(
    screen: Rect,
    camera: &Camera,
    transform: &GlobalTransform,
    target: Vec2,
) -> Option<(Pos2, EVec2)> {
    let ndc: Vec3 = camera.world_to_ndc(transform, target.extend(0.))?;
    if !ndc.is_finite() || (ndc.x.abs() <= 1. && ndc.y.abs() <= 1.) {
        return None;
    }
    let viewport = camera.logical_viewport_rect()?;
    let target_size = camera.logical_target_size()?;
    if target_size.min_element() <= 0. {
        return None;
    }
    let to_screen = |point: Vec2| {
        screen.min
            + egui::vec2(
                point.x / target_size.x * screen.width(),
                point.y / target_size.y * screen.height(),
            )
    };
    let viewport = Rect::from_min_max(to_screen(viewport.min), to_screen(viewport.max));
    let projected = viewport.center()
        + egui::vec2(
            ndc.x * viewport.width() * 0.5,
            -ndc.y * viewport.height() * 0.5,
        );
    let bounds = viewport.intersect(Rect::from_min_max(
        screen.left_top() + egui::vec2(26., 125.),
        screen.right_bottom() - egui::vec2(26., 113.),
    ));
    edge_intersection(bounds, projected - viewport.center())
}

fn edge_intersection(bounds: Rect, direction: EVec2) -> Option<(Pos2, EVec2)> {
    if !bounds.is_positive() || direction.length_sq() <= 0. || !direction.is_finite() {
        return None;
    }
    let direction = direction.normalized();
    let scale =
        (bounds.width() * 0.5 / direction.x.abs()).min(bounds.height() * 0.5 / direction.y.abs());
    Some((bounds.center() + direction * scale, direction))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offscreen_arrow_intersects_correct_edge_for_all_quadrants() {
        let bounds = Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(100., 60.));
        for (direction, expected) in [
            (egui::vec2(1., 0.), egui::pos2(100., 30.)),
            (egui::vec2(-1., 0.), egui::pos2(0., 30.)),
            (egui::vec2(1., -1.), egui::pos2(80., 0.)),
            (egui::vec2(-1., 1.), egui::pos2(20., 60.)),
        ] {
            assert!(
                edge_intersection(bounds, direction)
                    .unwrap()
                    .0
                    .distance(expected)
                    < 0.001
            );
        }
    }
}
