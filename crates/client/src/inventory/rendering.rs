//! World visuals for storage, dropped cargo, and expedition sites.

use super::{
    atlas::{self, UiAtlas},
    presentation,
};
use crate::{
    assets::load_pixel_art, render_layers, schedule::ClientSet, world::presentation::ShadowCaster,
};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_egui::egui::Color32;
use shared::{
    components::NetworkPhysicsState,
    inventory::{Chest, GroundItem, InventoryConfig},
};
use std::collections::HashMap;

pub(super) const WORKBENCH_POSITION: Vec2 = Vec2::new(0., 64.);
pub(super) const GENERATOR_POSITION: Vec2 = Vec2::new(76., 50.);
pub(super) const CHEST_SIZE: Vec2 = Vec2::new(36., 32.);
const WORKBENCH_ART: Rect = Rect {
    min: Vec2::new(126., 0.),
    max: Vec2::new(153., 22.),
};
const GENERATOR_ART: Rect = Rect {
    min: Vec2::new(130., 24.),
    max: Vec2::new(154., 47.),
};
pub(super) const WORKBENCH_SIZE: Vec2 = Vec2::new(54., 44.);
pub(super) const GENERATOR_SIZE: Vec2 = Vec2::new(48., 46.);
const DECK_SIZE: Vec2 = Vec2::new(248., 196.);
const DECK_CENTER: Vec2 = Vec2::new(0., 40.);
pub(super) const DROP_SIZE: f32 = 32.;

pub(super) fn deck_bounds() -> Rect {
    Rect::from_center_size(DECK_CENTER, DECK_SIZE)
}

#[derive(Resource)]
struct InventoryArt {
    ship: Handle<Image>,
    fallback_items: HashMap<String, Handle<Image>>,
    unknown_item: Handle<Image>,
}

#[derive(Component)]
struct ServiceDeck;

#[derive(Component)]
struct ServiceLamp;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_art).add_systems(
        Update,
        (draw_drops, draw_chests, draw_service_deck, draw_wrecks).in_set(ClientSet::Present),
    );
}

fn load_art(
    mut commands: Commands,
    config: Res<InventoryConfig>,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let fallback_items = config
        .items
        .iter()
        .map(|(id, item)| {
            (
                id.clone(),
                images.add(glyph_image(id, presentation::color(item.fallback_rgba))),
            )
        })
        .collect();
    commands.insert_resource(InventoryArt {
        ship: load_pixel_art(&assets, "textures/ship_service.png"),
        fallback_items,
        unknown_item: images.add(glyph_image("", presentation::MUTED)),
    });
}

fn glyph_image(id: &str, tint: Color32) -> Image {
    let data = presentation::glyph_pixels(id)
        .into_iter()
        .flat_map(str::bytes)
        .flat_map(|pixel| {
            presentation::glyph_color(pixel, tint)
                .unwrap_or(Color32::TRANSPARENT)
                .to_srgba_unmultiplied()
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: 10,
            height: 10,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn draw_drops(
    mut commands: Commands,
    art: Res<InventoryArt>,
    atlas: Res<UiAtlas>,
    images: Res<Assets<Image>>,
    mut ground: Query<(
        Entity,
        &NetworkPhysicsState,
        &GroundItem,
        &mut Transform,
        Option<&Sprite>,
    )>,
) {
    let ready = atlas.ready(&images);
    for (entity, state, item, mut transform, sprite) in &mut ground {
        let position = state
            .position
            .extend(render_layers::y_sorted(state.position.y));
        if transform.translation != position {
            transform.translation = position;
        }
        let desired = if ready && let Some(region) = atlas::item(&item.stack.item) {
            atlas.ground_sprite(region, DROP_SIZE)
        } else {
            Sprite {
                image: art
                    .fallback_items
                    .get(&item.stack.item)
                    .unwrap_or(&art.unknown_item)
                    .clone(),
                custom_size: Some(Vec2::splat(DROP_SIZE)),
                ..default()
            }
        };
        if sprite.is_none_or(|sprite| sprite.rect != desired.rect || sprite.image != desired.image)
        {
            commands.entity(entity).try_insert(desired);
        }
    }
}

fn draw_chests(
    mut commands: Commands,
    art: Res<InventoryArt>,
    mut chests: Query<
        (
            Entity,
            &NetworkPhysicsState,
            &mut Transform,
            Option<&Sprite>,
        ),
        With<Chest>,
    >,
) {
    for (entity, state, mut transform, sprite) in &mut chests {
        let position = state.position.extend(render_layers::y_sorted(
            state.position.y - CHEST_SIZE.y / 2.,
        ));
        if transform.translation != position {
            transform.translation = position;
        }
        if sprite.is_none() {
            commands.entity(entity).try_insert(ship_sprite(
                &art.ship,
                Rect::from_corners(Vec2::new(132., 49.), Vec2::new(150., 65.)),
                CHEST_SIZE,
            ));
        }
    }
}

fn ship_sprite(image: &Handle<Image>, rect: Rect, size: Vec2) -> Sprite {
    Sprite {
        image: image.clone(),
        rect: Some(rect),
        custom_size: Some(size),
        ..default()
    }
}

fn draw_service_deck(
    mut commands: Commands,
    client: Res<super::InventoryClient>,
    art: Res<InventoryArt>,
    deck: Query<Entity, With<ServiceDeck>>,
    mut lamps: Query<&mut Sprite, With<ServiceLamp>>,
) {
    let Some(view) = client.expedition_view() else {
        for entity in &deck {
            commands.entity(entity).despawn();
        }
        return;
    };
    let lamp_color = if view.powered {
        Color::srgb(0.66, 0.90, 0.91)
    } else {
        Color::srgb(0.65, 0.41, 0.23)
    };
    if deck.is_empty() {
        // The hull is a streamed world object. This walkable equipment deck remains at
        // the authoritative base position directly below it.
        commands
            .spawn((ServiceDeck, Transform::default(), Visibility::default()))
            .with_children(|deck| {
                deck.spawn((
                    ship_sprite(
                        &art.ship,
                        Rect::from_corners(Vec2::ZERO, Vec2::new(124., 98.)),
                        DECK_SIZE,
                    ),
                    Transform::from_translation(DECK_CENTER.extend(render_layers::DECALS)),
                ));
                for (position, rect, size) in [
                    (WORKBENCH_POSITION, WORKBENCH_ART, WORKBENCH_SIZE),
                    (GENERATOR_POSITION, GENERATOR_ART, GENERATOR_SIZE),
                ] {
                    let z = render_layers::y_sorted(position.y - size.y / 2.);
                    deck.spawn((
                        ship_sprite(&art.ship, rect, size),
                        Transform::from_translation(position.extend(z)),
                        ShadowCaster,
                    ));
                    deck.spawn((
                        ServiceLamp,
                        Sprite::from_color(lamp_color, Vec2::new(7., 2.)),
                        Transform::from_translation(
                            (position + Vec2::new(8., -3.)).extend(z + 0.0001),
                        ),
                    ));
                }
            });
    }
    for mut lamp in &mut lamps {
        if lamp.color != lamp_color {
            lamp.color = lamp_color;
        }
    }
}

fn draw_wrecks(client: Res<super::InventoryClient>, mut gizmos: Gizmos) {
    let Some(view) = client.expedition_view() else {
        return;
    };
    let outline = |x, y| Vec2::new(x, y);
    for contact in &view.contacts {
        let p = Vec2::new(contact.position[0] as f32, contact.position[1] as f32);
        let c = if contact.remaining == 0 {
            Color::srgb(0.4, 0.4, 0.4)
        } else {
            Color::srgb(1.0, 0.69, 0.34)
        };
        gizmos.linestrip_2d(
            [
                p + outline(-70., -24.),
                p + outline(40., -35.),
                p + outline(75., 10.),
                p + outline(18., 25.),
                p + outline(-12., 14.),
                p + outline(-43., 36.),
            ],
            c,
        );
        gizmos.rect_2d(
            Isometry2d::from_translation(p + outline(-60., 50.)),
            Vec2::new(35., 14.),
            c,
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::image::{CompressedImageFormats, ImageType};

    use super::*;

    #[test]
    fn ship_service_sprite_regions_contain_pixel_art() {
        let image = Image::from_buffer(
            include_bytes!("../../assets/textures/ship_service.png"),
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::nearest(),
            RenderAssetUsages::default(),
        )
        .unwrap();
        let data = image.data.as_ref().unwrap();
        let width = image.width();
        for region in [
            WORKBENCH_ART,
            GENERATOR_ART,
            Rect::from_corners(Vec2::new(132., 49.), Vec2::new(150., 65.)),
            Rect::from_corners(Vec2::ZERO, Vec2::new(124., 98.)),
        ] {
            let min = region.min.as_uvec2();
            let max = region.max.as_uvec2();
            assert!(max.x <= width && max.y <= image.height());
            assert!((min.y..max.y).any(|y| {
                (min.x..max.x).any(|x| data[((y * width + x) * 4 + 3) as usize] == 255)
            }));
        }
    }

    #[test]
    fn drops_without_atlas_icons_still_have_transparent_pixel_sprites() {
        let config = InventoryConfig::load().unwrap();
        for (id, item) in config
            .items
            .iter()
            .filter(|(id, _)| atlas::item(id).is_none())
        {
            let image = glyph_image(id, presentation::color(item.fallback_rgba));
            let data = image.data.unwrap();
            assert_eq!(data.len(), 10 * 10 * 4);
            let (pixels, _) = data.as_chunks::<4>();
            assert!(pixels.iter().any(|pixel| pixel[3] == 0), "{id}");
            assert!(pixels.iter().any(|pixel| pixel[3] == 255), "{id}");
        }
    }
}
