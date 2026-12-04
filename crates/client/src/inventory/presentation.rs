//! Shared HUD theme, sprite painting and fallback pictograms.
use bevy_egui::egui::{self, Color32, Rect, Stroke};
use shared::inventory::definitions::Rgba;

use super::atlas;

pub(super) const INK: Color32 = Color32::from_rgb(19, 24, 24);
pub(super) const PANEL: Color32 = Color32::from_rgb(36, 42, 41);
pub(super) const BORDER: Color32 = Color32::from_rgb(115, 124, 116);
pub(super) const CREAM: Color32 = Color32::from_rgb(237, 231, 208);
pub(super) const MUTED: Color32 = Color32::from_rgb(175, 186, 175);
pub(super) const ACCENT: Color32 = Color32::from_rgb(125, 206, 224);
pub(super) const QUEST: Color32 = Color32::from_rgb(235, 184, 104);
pub(super) const GREEN: Color32 = Color32::from_rgb(146, 206, 153);
pub(super) const DANGER: Color32 = Color32::from_rgb(248, 135, 111);
pub(super) const GAP: f32 = 3.0;

pub(super) fn slot_size(width: f32) -> f32 {
    ((width - 80.0) / 14.0 - GAP).clamp(25.0, 49.0).floor()
}
pub(super) fn color((r, g, b, a): Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub(super) fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(2)
        .inner_margin(7)
}

/// Paint a hint without registering a panel that would capture the pointer.
pub(super) fn pointer_hint(ctx: &egui::Context, message: String, edge: Color32) {
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return;
    };
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("world_pointer_hint"),
    ));
    let screen = ctx.viewport_rect().shrink(4.);
    let text = painter.layout(
        message,
        egui::FontId::monospace(12.),
        CREAM,
        (screen.width() - 12.).max(1.),
    );
    let size = text.size() + egui::vec2(12., 8.);
    let origin = pointer + egui::vec2(13., -size.y - 8.);
    let origin = origin.clamp(screen.min, (screen.max - size).max(screen.min));
    let rect = Rect::from_min_size(origin, size);
    painter.rect(
        rect,
        1,
        INK,
        Stroke::new(1., edge),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + egui::vec2(6., 4.), text, CREAM);
}

pub(super) fn slot_frame(p: &egui::Painter, r: Rect, edge: Color32, sprite: atlas::Sprite) -> bool {
    if sprite == atlas::CARGO {
        p.rect_filled(r.shrink(1.), 1, INK);
    }
    if sprite.paint(p, r, Color32::WHITE) {
        if edge != BORDER {
            p.rect_stroke(
                r.shrink(1.),
                2,
                Stroke::new(1.5, edge),
                egui::StrokeKind::Inside,
            );
        }
        true
    } else {
        metal(p, r, edge);
        false
    }
}

fn metal(p: &egui::Painter, r: Rect, edge: Color32) {
    p.rect_filled(r, 2, INK);
    p.rect_filled(r.shrink(1.0), 2, edge);
    let face = r.shrink(3.0);
    p.rect_filled(face, 1, PANEL);
    p.line_segment(
        [face.left_bottom(), face.right_bottom()],
        Stroke::new(1.0, Color32::BLACK),
    );
    p.line_segment(
        [
            r.left_top() + egui::vec2(2., 1.),
            r.right_top() + egui::vec2(-2., 1.),
        ],
        Stroke::new(1., edge.lerp_to_gamma(CREAM, 0.3)),
    );
    let mut y = face.top() + 4.0;
    while y < face.bottom() {
        p.line_segment(
            [
                egui::pos2(face.left() + 1., y),
                egui::pos2(face.right() - 1., y),
            ],
            Stroke::new(0.5, Color32::from_white_alpha(7)),
        );
        y += 4.;
    }
}
pub(super) fn button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).monospace().color(CREAM))
            .corner_radius(1)
            .fill(INK)
            .stroke(Stroke::new(1., BORDER)),
    )
    .clicked()
}

// Digits select shadow, body, highlight or indicator lamp. Snap the cells to whole UI pixels.
pub(super) fn item_glyph(p: &egui::Painter, rect: Rect, item: &str, tint: Color32) {
    if atlas::item(item).is_some_and(|sprite| sprite.paint_icon(p, rect)) {
        return;
    }
    fallback_glyph(p, rect, item, tint);
}

pub(super) fn fallback_glyph(p: &egui::Painter, rect: Rect, item: &str, tint: Color32) {
    let step = (rect.width().min(rect.height()) / 10.).floor().max(1.);
    let origin = (rect.center() - egui::Vec2::splat(step * 5.)).round();
    for (y, row) in glyph_pixels(item).iter().enumerate() {
        for (x, pixel) in row.bytes().enumerate() {
            if let Some(fill) = glyph_color(pixel, tint) {
                p.rect_filled(
                    Rect::from_min_size(
                        origin + egui::vec2(x as f32, y as f32) * step,
                        egui::Vec2::splat(step),
                    ),
                    0,
                    fill,
                );
            }
        }
    }
}

pub(super) fn glyph_color(pixel: u8, tint: Color32) -> Option<Color32> {
    Some(match pixel {
        b'1' => tint.gamma_multiply(0.54),
        b'2' => tint,
        b'3' => tint.lerp_to_gamma(CREAM, 0.5),
        b'4' => QUEST,
        _ => return None,
    })
}

pub(super) fn glyph_pixels(item: &str) -> [&'static str; 10] {
    match item {
        "tank_t1" | "tank_t2" | "tank_t3" => [
            "...111....",
            "...233....",
            "..12221...",
            "..23221...",
            "..23221...",
            "..22221...",
            "..13331...",
            "..22221...",
            "..12221...",
            "...111....",
        ],
        "suit_t1" | "suit_t2" => [
            "..22..22..",
            ".23222231.",
            "2323332231",
            "2212422121",
            "11.2222.11",
            "...1331...",
            "..222222..",
            "..231132..",
            "..22..22..",
            "..11..11..",
        ],
        "field_pack" => [
            "...1111...",
            "..12..21..",
            ".12222221.",
            ".23222221.",
            "1223333221",
            "1211441121",
            "1212222121",
            ".21222212.",
            ".12222221.",
            "..111111..",
        ],
        "cryo_crystal" | "quartz" => [
            "......3...",
            "..3..332..",
            "..32.332..",
            ".23223321.",
            ".23223221.",
            "123223221.",
            "122222221.",
            "122222211.",
            "..222211..",
            "...1111...",
        ],
        "iron_ore" | "stone" | "basalt" | "coal" | "sulfur" => [
            "..........",
            "....333...",
            "..332223..",
            ".33222221.",
            ".322212221",
            "2222112221",
            "2222122211",
            ".12222211.",
            "..111111..",
            "..........",
        ],
        "wood" => [
            ".......31.",
            "......3321",
            ".....32221",
            "....32221.",
            "...32221..",
            "..32221...",
            ".33221....",
            "13221.....",
            ".121......",
            "..........",
        ],
        "healing_herb" => [
            "......22..",
            ".....232..",
            "...2.22...",
            "..2322....",
            "..2221.22.",
            "....12232.",
            ".2321222..",
            "..2221....",
            "....21....",
            "...21.....",
        ],
        "distress_beacon" => [
            ".3......3.",
            "..3.44.3..",
            "....44....",
            "....21....",
            "...1331...",
            "..222221..",
            "..234421..",
            "..222221..",
            "..133331..",
            ".11111111.",
        ],
        "generator" => [
            ".....333..",
            "....332...",
            "...332....",
            "..332.....",
            ".33333331.",
            "...12321..",
            "....321...",
            "...321....",
            "..321.....",
            ".31.......",
        ],
        "radar" => [
            "..........",
            ".333.....3",
            "..233...3.",
            "...233.3..",
            "....233...",
            "...22231..",
            "....121...",
            "....21....",
            "...2222...",
            "..111111..",
        ],
        "lock" => [
            "...3333...",
            "..32..23..",
            "..32..23..",
            "..22..22..",
            ".22222222.",
            ".23333322.",
            ".22211222.",
            ".22221222.",
            ".22222221.",
            "..111111..",
        ],
        _ => [
            "...3333...",
            "..322223..",
            ".32222221.",
            ".22133121.",
            ".22122121.",
            ".22133121.",
            ".22222221.",
            "..122221..",
            "...1111...",
            "..........",
        ],
    }
}
pub(super) fn icon_button(
    ui: &mut egui::Ui,
    id: &str,
    size: f32,
    tint: Color32,
    selected: bool,
    hint: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    slot_frame(
        ui.painter(),
        rect,
        if selected || response.hovered() {
            tint
        } else {
            BORDER
        },
        atlas::CARGO,
    );
    item_glyph(ui.painter(), rect.shrink(5.), id, tint);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
}
