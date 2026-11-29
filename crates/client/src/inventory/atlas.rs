//! Pixel regions in the project's textures/ui.png sprite sheet.
use bevy::{
    prelude::*,
    window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow},
};
use bevy_egui::{
    EguiContext, EguiGlobalSettings, EguiOutput, EguiPostUpdateSet, EguiTextureHandle,
    EguiUserTextures, PrimaryEguiContext,
    egui::{self, Color32, Painter, Rect},
    helpers::egui_to_winit_cursor_icon,
};

use super::state::{DragStack, InventoryClient, Prompt};
use crate::{assets::load_pixel_art, ui::menu::MenuState};

const PATH: &str = "textures/ui.png";
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sprite(u32, u32, u32, u32);

pub(super) const CARGO: Sprite = Sprite(72, 643, 126, 701);
pub(super) const TANK_SOCKET: Sprite = Sprite(1, 417, 47, 463);
pub(super) const SUIT_SOCKET: Sprite = Sprite(1, 465, 47, 511);
pub(super) const EQUIPMENT: Sprite = Sprite(1, 513, 47, 559);

impl Sprite {
    fn pixels(self) -> URect {
        URect::new(self.0, self.1, self.2, self.3)
    }

    pub(super) fn uv(self) -> Rect {
        let uv = |x, y| egui::pos2(x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
        Rect::from_min_max(uv(self.0, self.1), uv(self.2, self.3))
    }

    /// Draws the region if the atlas has loaded. The caller can paint a fallback.
    pub(super) fn paint(self, painter: &Painter, rect: Rect, tint: Color32) -> bool {
        let Some(texture) = painter
            .ctx()
            .data(|data| data.get_temp::<egui::TextureId>(texture_key()))
        else {
            return false;
        };
        painter.image(texture, rect, self.uv(), tint);
        true
    }

    pub(super) fn paint_icon(self, painter: &Painter, rect: Rect) -> bool {
        let size = self.pixels().size().as_vec2();
        let size = egui::vec2(size.x, size.y);
        let scale = (rect.width() / size.x).min(rect.height() / size.y);
        self.paint(
            painter,
            Rect::from_center_size(rect.center(), size * scale),
            Color32::WHITE,
        )
    }
}

pub(super) fn item(id: &str) -> Option<Sprite> {
    Some(match id {
        "coal" => Sprite(86, 548, 108, 572),
        "iron_ore" => Sprite(116, 549, 138, 572),
        "sulfur" => Sprite(149, 551, 170, 568),
        "basalt" => Sprite(180, 546, 206, 572),
        "cryo_crystal" => Sprite(212, 547, 237, 572),
        "suit_t1" => Sprite(88, 582, 104, 604),
        "suit_t2" => Sprite(120, 582, 136, 604),
        "tank_t1" => Sprite(86, 612, 105, 636),
        "tank_t2" => Sprite(118, 612, 137, 636),
        "tank_t3" => Sprite(150, 612, 169, 636),
        "blueprint" => Sprite(181, 614, 203, 634),
        "distress_beacon" => Sprite(211, 613, 235, 637),
        "day_cycle" => Sprite(18, 17, 78, 78),
        _ => return None,
    })
}

fn texture_key() -> egui::Id {
    egui::Id::new("inventory_sprite_sheet")
}

#[derive(Resource)]
pub(super) struct UiAtlas {
    image: Handle<Image>,
    texture: egui::TextureId,
}

impl UiAtlas {
    pub(super) fn bind(&self, ctx: &egui::Context, ready: bool) {
        set_texture(ctx, ready.then_some(self.texture));
    }

    pub(super) fn ground_sprite(&self, region: Sprite, diameter: f32) -> bevy::prelude::Sprite {
        let rect = region.pixels().as_rect();
        let size = rect.size();
        bevy::prelude::Sprite {
            image: self.image.clone(),
            rect: Some(rect),
            custom_size: Some(size * (diameter / size.max_element())),
            ..default()
        }
    }

    pub(super) fn ready(&self, images: &Assets<Image>) -> bool {
        images
            .get(&self.image)
            .is_some_and(|image| image.width() == WIDTH && image.height() == HEIGHT)
    }
}

pub(super) fn set_texture(ctx: &egui::Context, texture: Option<egui::TextureId>) {
    ctx.data_mut(|data| {
        if let Some(texture) = texture {
            data.insert_temp(texture_key(), texture);
        } else {
            data.remove::<egui::TextureId>(texture_key());
        }
    });
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load).add_systems(
        PostUpdate,
        update_cursor.after(EguiPostUpdateSet::ProcessOutput),
    );
}

fn load(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut textures: ResMut<EguiUserTextures>,
    mut settings: ResMut<EguiGlobalSettings>,
) {
    let image = load_pixel_art(&assets, PATH);
    let texture = textures.add_image(EguiTextureHandle::Strong(image.clone()));
    commands.insert_resource(UiAtlas { image, texture });
    // Apply the game's native cursors and preserve egui's specialized system cursors.
    settings.enable_cursor_icon_updates = false;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pointer {
    Arrow,
    Inspect,
    Mine,
    Collect,
    Carry,
}

impl Pointer {
    fn sprite(self) -> (Sprite, (u16, u16)) {
        match self {
            Self::Arrow => (Sprite(16, 96, 48, 128), (4, 4)),
            Self::Inspect => (Sprite(48, 96, 80, 128), (4, 5)),
            Self::Mine => (Sprite(80, 96, 112, 128), (4, 4)),
            Self::Collect => (Sprite(112, 96, 144, 128), (4, 4)),
            Self::Carry => (Sprite(176, 96, 208, 128), (10, 7)),
        }
    }
}

fn pointer(icon: egui::CursorIcon, carrying: bool, prompt: Option<Prompt>) -> Option<Pointer> {
    use egui::CursorIcon::{Default, Grab, Grabbing, PointingHand};
    match icon {
        Grab | Grabbing => Some(Pointer::Carry),
        Default | PointingHand if carrying => Some(Pointer::Carry),
        PointingHand => Some(Pointer::Inspect),
        Default => Some(match prompt {
            Some(Prompt::Mine) => Pointer::Mine,
            Some(Prompt::Collect) => Pointer::Collect,
            Some(_) => Pointer::Inspect,
            None => Pointer::Arrow,
        }),
        _ => None,
    }
}

fn update_cursor(
    mut commands: Commands,
    window: Single<(Entity, Option<&CursorIcon>), With<PrimaryWindow>>,
    egui: Single<(&mut EguiContext, &EguiOutput), With<PrimaryEguiContext>>,
    menu: Res<MenuState>,
    client: Res<InventoryClient>,
    atlas: Res<UiAtlas>,
    images: Res<Assets<Image>>,
) {
    let (mut ctx, output) = egui.into_inner();
    let ctx = ctx.get_mut();
    let icon = output.platform_output.cursor_icon;
    let next = if menu.in_game() && atlas.ready(&images) {
        let carrying = client
            .cursor()
            .is_some_and(|(_, slot)| slot.stack.is_some())
            || egui::DragAndDrop::has_payload_of_type::<DragStack>(ctx);
        let prompt = if ctx.is_pointer_over_egui() {
            None
        } else {
            client.prompt
        };
        pointer(icon, carrying, prompt).map(|pointer| {
            let (sprite, hotspot) = pointer.sprite();
            CustomCursor::Image(CustomCursorImage {
                handle: atlas.image.clone(),
                rect: Some(sprite.pixels()),
                hotspot,
                ..default()
            })
            .into()
        })
    } else {
        None
    }
    .unwrap_or_else(|| CursorIcon::System(egui_to_winit_cursor_icon(icon).unwrap_or_default()));
    let (entity, current) = *window;
    if current != Some(&next) {
        commands.entity(entity).try_insert(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        image::{CompressedImageFormats, ImageSampler, ImageType},
    };

    #[test]
    fn atlas_regions_are_inside_the_sheet_and_contain_art() {
        let image = Image::from_buffer(
            include_bytes!("../../assets/textures/ui.png"),
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::nearest(),
            RenderAssetUsages::default(),
        )
        .unwrap();
        assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
        let rgba = image.data.as_ref().unwrap();
        let check = |sprite: Sprite| {
            let rect = sprite.pixels();
            assert!(rect.max.x <= WIDTH && rect.max.y <= HEIGHT);
            assert!(
                (rect.min.y..rect.max.y).any(|y| {
                    (rect.min.x..rect.max.x).any(|x| rgba[((y * WIDTH + x) * 4 + 3) as usize] > 0)
                }),
                "{sprite:?} is transparent"
            );
        };
        for sprite in [CARGO, TANK_SOCKET, SUIT_SOCKET, EQUIPMENT] {
            check(sprite);
        }
        for id in [
            "coal",
            "iron_ore",
            "sulfur",
            "basalt",
            "cryo_crystal",
            "suit_t1",
            "suit_t2",
            "tank_t1",
            "tank_t2",
            "tank_t3",
            "blueprint",
            "distress_beacon",
            "day_cycle",
        ] {
            check(item(id).unwrap());
        }
        let sulfur = item("sulfur").unwrap().pixels();
        let center = sulfur.center();
        let offset = ((center.y * WIDTH + center.x) * 4) as usize;
        let [r, g, b, a] = rgba[offset..offset + 4] else {
            unreachable!()
        };
        assert!(
            r > 160 && g > 150 && g.saturating_sub(b) > 30 && a == 255,
            "sulfur center must be yellow"
        );
        for pointer in [
            Pointer::Arrow,
            Pointer::Inspect,
            Pointer::Mine,
            Pointer::Collect,
            Pointer::Carry,
        ] {
            let (sprite, (x, y)) = pointer.sprite();
            check(sprite);
            let rect = sprite.pixels();
            assert!(u32::from(x) < rect.width() && u32::from(y) < rect.height());
        }
    }

    #[test]
    fn inventory_and_world_actions_choose_the_matching_cursor() {
        use egui::CursorIcon::{Default, Grab, Text};
        assert_eq!(pointer(Default, false, None), Some(Pointer::Arrow));
        assert_eq!(
            pointer(Default, false, Some(Prompt::Mine)),
            Some(Pointer::Mine)
        );
        assert_eq!(
            pointer(Default, false, Some(Prompt::Collect)),
            Some(Pointer::Collect)
        );
        assert_eq!(
            pointer(Default, false, Some(Prompt::OpenStorage)),
            Some(Pointer::Inspect)
        );
        assert_eq!(
            pointer(Default, true, Some(Prompt::Mine)),
            Some(Pointer::Carry)
        );
        assert_eq!(pointer(Grab, false, None), Some(Pointer::Carry));
        assert_eq!(pointer(Text, true, None), None);
    }
}
