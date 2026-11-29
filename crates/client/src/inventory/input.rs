//! Route semantic actions to confirmed inventory slots or eligible world targets.
use super::state::{DragStack, InventoryClient, Prompt, Station};
use crate::{
    controls::{Action, GameplayBindings, shortcut_modifier_active},
    net::{network::reset_disconnected_client, state::ClientState},
    player::camera::PlayerCamera,
    schedule::ClientSet,
    ui::menu::{MenuState, toggle_menu},
    world::{WorldInfo, WorldObject},
};
use bevy::{ecs::system::SystemParam, prelude::*, sprite::Anchor, window::PrimaryWindow};
use bevy_egui::{
    EguiContext, EguiContexts, EguiInput, EguiPrimaryContextPass, PrimaryEguiContext, egui,
};
use shared::{
    components::{NetworkPhysicsState, Player},
    inventory::{
        CURSOR_SLOT, Chest, Destination, GroundItem, InventoryAction, InventoryConfig, SlotRef,
        survival::{ExpeditionAction, SHIP_RADIUS, SITE_RADIUS, SUITS, TANKS},
    },
    snapshots::NetworkIdentity,
    world::{TILE_SIZE, TilePos, object_center},
};

pub(super) const CHEST_HALF_WIDTH: f32 = 14.;
pub(super) const PICKUP_RADIUS: f32 = 7.;
pub(super) const PICKUP_HIT_RADIUS: f32 = PICKUP_RADIUS + 3.;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        keyboard
            .in_set(ClientSet::Session)
            .after(reset_disconnected_client)
            .before(toggle_menu),
    )
    .add_systems(
        EguiPrimaryContextPass,
        mouse
            .after(super::ui::inventory_ui)
            .after(crate::ui::debug::netgraph::network_diagnostics_ui),
    );
}

fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<GameplayBindings>,
    mut ui: Query<(&mut EguiContext, &mut EguiInput), With<PrimaryEguiContext>>,
    menu: Res<MenuState>,
    connection: Res<ClientState>,
    targets: WorldInteractions,
    mut client: ResMut<InventoryClient>,
) {
    client.escape_consumed = false;
    client.keyboard_captured = false;
    if !menu.in_game() || !connection.initiated {
        return;
    }
    let nearest = targets.find(&client, None);
    client.prompt = nearest.as_ref().map(Target::prompt);
    stow_cursor(&mut client, &targets.config);

    let mut ui = ui.single_mut().ok();
    let ctx = ui.as_mut().map(|(ctx, _)| ctx.get_mut().clone());
    let popup = ctx.as_ref().is_some_and(egui::Popup::is_any_open);
    client.keyboard_captured = popup || ctx.as_ref().is_some_and(|ctx| ctx.text_edit_focused());
    if shortcut_modifier_active(&keys) {
        return;
    }
    let pressed = |action| bindings.just_pressed(&keys, action);
    let escape = pressed(Action::Pause);
    if client.keyboard_captured {
        if popup
            && (escape || pressed(Action::Cancel))
            && let Some(ctx) = ctx
        {
            egui::Popup::close_all(&ctx);
        }
        client.escape_consumed = escape;
        return;
    }
    if let Some((_, mut input)) = ui {
        bindings.remove_gameplay_keys(&mut input.0);
    }

    if escape || pressed(Action::Cancel) {
        let dragging = ctx.is_some_and(|ctx| {
            if egui::DragAndDrop::has_payload_of_type::<DragStack>(&ctx) {
                egui::DragAndDrop::clear_payload(&ctx);
                true
            } else {
                false
            }
        });
        client.escape_consumed = dragging || cancel(&mut client, escape);
        return;
    }

    if pressed(Action::ExpandCargo) {
        client.expanded = !client.expanded;
    }
    if pressed(Action::Backpack)
        && client
            .player_view()
            .is_some_and(|view| view.inventory.backpack.is_some())
    {
        client.backpack_collapsed = !client.backpack_collapsed;
    }
    if pressed(Action::Crafting) && client.state.expedition.is_some() {
        client.station = if client.station.is_some_and(Station::is_crafting) {
            None
        } else {
            Some(Station::Oxygen)
        };
        client.recipe = None;
    }
    for (action, station) in [
        (Action::Navigation, Station::Radar),
        (Action::Crew, Station::Crew),
    ] {
        if pressed(action) {
            client.station = (client.station != Some(station)).then_some(station);
        }
    }
    for index in 0..10 {
        if pressed(Action::Slot(index)) {
            select_slot(&mut client, index);
            if let (Some(view), Some(ctx)) = (client.player_view(), ctx)
                && usize::from(index)
                    >= super::bar::cargo_columns(
                        ctx.viewport_rect().width(),
                        view.inventory.main_len(),
                    )
                && usize::from(index) < view.inventory.main_len()
            {
                client.expanded = true;
            }
            break;
        }
    }

    if pressed(Action::Drop) {
        drop_item(&mut client, targets.config.rules.max_quantity_per_command);
    } else if pressed(Action::SwapOxygen) {
        swap_oxygen(&mut client);
    } else if pressed(Action::RechargeSuit) {
        recharge_suit(&mut client);
    } else if pressed(Action::Interact)
        && let Some(target) = nearest
    {
        target.activate(&mut client, targets.config.rules.max_quantity_per_command);
    }
}

fn cancel(client: &mut InventoryClient, escape: bool) -> bool {
    let mut handled = client.station.take().is_some();
    if handled && escape {
        return true;
    }
    let is_open = client.state.open_container.is_some()
        || client
            .pending
            .as_ref()
            .is_some_and(|p| matches!(p.command.action, InventoryAction::OpenContainer { .. }))
        || client
            .actions
            .iter()
            .any(|action| matches!(action, InventoryAction::OpenContainer { .. }));
    if is_open {
        let closing = client
            .actions
            .iter()
            .any(|action| matches!(action, InventoryAction::CloseContainer))
            || client
                .pending
                .as_ref()
                .is_some_and(|p| matches!(p.command.action, InventoryAction::CloseContainer));
        if !closing {
            client.actions.push_back(InventoryAction::CloseContainer);
        }
        if escape {
            return true;
        }
        handled = true;
    }
    if escape && client.expanded {
        client.expanded = false;
        return true;
    }
    if escape
        && !client.backpack_collapsed
        && client
            .player_view()
            .is_some_and(|view| view.inventory.backpack.is_some())
    {
        client.backpack_collapsed = true;
        return true;
    }
    if !escape {
        if client
            .cursor()
            .is_some_and(|(_, slot)| slot.stack.is_some())
            || client.pending.is_some()
            || !client.actions.is_empty()
        {
            client.stow_cursor = true;
            return true;
        }
        client.selected = None;
    }
    handled
}

fn stow_cursor(client: &mut InventoryClient, config: &InventoryConfig) {
    if !client.stow_cursor || client.pending.is_some() || !client.actions.is_empty() {
        return;
    }
    client.stow_cursor = false;
    if let Some((source, stack)) = client
        .cursor()
        .and_then(|(source, slot)| Some((source, slot.stack.as_ref()?)))
    {
        client.enqueue(InventoryAction::TransferContainerItem {
            source,
            destination: Destination::Auto(source.inventory),
            quantity: stack.quantity.min(config.rules.max_quantity_per_command),
        });
    }
}

fn select_slot(client: &mut InventoryClient, index: u8) {
    let Some(view) = client.player_view() else {
        return;
    };
    if usize::from(index) >= view.inventory.main_len() {
        return;
    }
    let slot = &view.inventory.slots[usize::from(index)];
    let quantity = slot.stack.as_ref().map_or(1, |stack| stack.quantity);
    client.selected = Some(SlotRef {
        inventory: view.id,
        slot: u16::from(index),
        expected_revision: slot.revision,
    });
    client.quantity = quantity;
}

fn drop_item(client: &mut InventoryClient, limit: u32) {
    let held = client
        .cursor()
        .and_then(|(source, slot)| Some((source, slot.stack.as_ref()?.quantity)));
    if let Some((source, quantity)) = held.or_else(|| client.selected_quantity())
        && Some(source.inventory) == client.state.player
    {
        client.enqueue(InventoryAction::DropItem {
            source,
            quantity: quantity.min(limit),
            direction: Vec2::Y,
        });
    }
}

fn swap_oxygen(client: &mut InventoryClient) {
    if client.state.expedition.is_none() {
        return;
    }
    let Some(view) = client.player_view() else {
        return;
    };
    let best = view
        .inventory
        .slots
        .iter()
        .enumerate()
        .map(|(index, slot)| (index as u16, slot))
        .chain(std::iter::once((CURSOR_SLOT, &view.inventory.cursor)))
        .filter_map(|(index, slot)| {
            let stack = slot
                .stack
                .as_ref()
                .filter(|stack| TANKS.contains(&stack.item.as_str()))?;
            Some((
                stack.charge,
                SlotRef {
                    inventory: view.id,
                    slot: index,
                    expected_revision: slot.revision,
                },
            ))
        })
        .max_by_key(|(charge, source)| (*charge, std::cmp::Reverse(source.slot)));
    if let Some((_, source)) = best {
        client.enqueue(InventoryAction::Expedition(ExpeditionAction::Equip(source)));
    } else if client.pending.is_none() && client.actions.is_empty() {
        client.error = Some("No spare oxygen tank in carried cargo.".into());
    }
}

fn recharge_suit(client: &mut InventoryClient) {
    let Some(view) = &client.state.expedition else {
        return;
    };
    // Use the server's existing rule that one crystal recharges a depleted powered suit.
    if view
        .gear
        .suit
        .as_ref()
        .is_some_and(|suit| suit.item == SUITS[1] && suit.charge == 0)
        && let Some((source, slot)) = client.cursor()
        && slot
            .stack
            .as_ref()
            .is_some_and(|stack| stack.item == "cryo_crystal")
    {
        client.enqueue(InventoryAction::Expedition(
            ExpeditionAction::ChargeSuitFrom(source),
        ));
    } else {
        client.enqueue(InventoryAction::Expedition(ExpeditionAction::ChargeSuit));
    }
}

fn mouse(
    mut contexts: EguiContexts,
    menu: Res<MenuState>,
    connection: Res<ClientState>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    targets: WorldInteractions,
    mut client: ResMut<InventoryClient>,
    mut started_on_world: Local<bool>,
) {
    if !menu.in_game() || !connection.initiated {
        *started_on_world = false;
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if !world_secondary_click(ctx, &mut started_on_world) {
        return;
    }
    let (camera, transform) = *camera;
    if let Some(point) = window.cursor_position()
        && let Ok(point) = camera.viewport_to_world_2d(transform, point)
        && let Some(target) = targets.find(&client, Some(point))
    {
        target.activate(&mut client, targets.config.rules.max_quantity_per_command);
    }
}

pub(super) fn world_secondary_click(ctx: &egui::Context, started_on_world: &mut bool) -> bool {
    let clear = !ctx.is_pointer_over_egui()
        && !ctx.egui_wants_pointer_input()
        && !egui::Popup::is_any_open(ctx)
        && !egui::DragAndDrop::has_payload_of_type::<DragStack>(ctx);
    let (pressed, released, clicked) = ctx.input(|i| {
        let button = egui::PointerButton::Secondary;
        (
            i.pointer.button_pressed(button),
            i.pointer.button_released(button),
            i.pointer.secondary_clicked(),
        )
    });
    if pressed {
        *started_on_world = clear;
    }
    released && std::mem::take(started_on_world) && clear && clicked
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Chest(u64),
    Cargo {
        id: u64,
        revision: u64,
        quantity: u32,
    },
    Deposit(TilePos),
    Wreck(u16),
    Workbench,
}

impl Target {
    fn prompt(&self) -> Prompt {
        match self {
            Self::Chest(_) => Prompt::OpenStorage,
            Self::Cargo { .. } => Prompt::Collect,
            Self::Deposit(_) => Prompt::Mine,
            Self::Wreck(_) => Prompt::SearchWreck,
            Self::Workbench => Prompt::Workbench,
        }
    }

    fn activate(self, client: &mut InventoryClient, limit: u32) {
        let action = match self {
            Self::Chest(container) => {
                if client.state.open_container == Some(container) {
                    return;
                }
                client.station = None;
                InventoryAction::OpenContainer { container }
            }
            Self::Cargo {
                id,
                revision,
                quantity,
            } => InventoryAction::CollectItem {
                ground: id,
                expected_revision: revision,
                quantity: quantity.min(limit),
            },
            Self::Deposit(anchor) => InventoryAction::MineObject { anchor },
            Self::Wreck(id) => InventoryAction::Expedition(ExpeditionAction::WorkSite(id)),
            Self::Workbench => {
                client.station = Some(Station::Oxygen);
                client.recipe = None;
                return;
            }
        };
        client.enqueue(action);
    }
}

#[derive(SystemParam)]
struct WorldInteractions<'w, 's> {
    config: Res<'w, InventoryConfig>,
    players: Query<'w, 's, (&'static NetworkIdentity, &'static NetworkPhysicsState), With<Player>>,
    chests: Query<'w, 's, (&'static NetworkIdentity, &'static NetworkPhysicsState), With<Chest>>,
    ground: Query<
        'w,
        's,
        (
            &'static NetworkIdentity,
            &'static NetworkPhysicsState,
            &'static GroundItem,
        ),
    >,
    info: Option<Res<'w, WorldInfo>>,
    objects: Query<
        'w,
        's,
        (
            &'static WorldObject,
            Option<(&'static Sprite, &'static Anchor, &'static Transform)>,
        ),
    >,
}

enum HitArea {
    Box(Vec2),
    Circle(f32),
    Visual(Rect),
}
impl HitArea {
    fn pointer_distance(&self, pointer: Vec2, position: Vec2) -> Option<f32> {
        let delta = pointer - position;
        match self {
            Self::Box(half) => delta
                .abs()
                .cmple(*half)
                .all()
                .then(|| delta.length_squared()),
            Self::Circle(radius) => {
                let distance = delta.length_squared();
                (distance <= radius * radius).then_some(distance)
            }
            Self::Visual(rect) => rect
                .contains(pointer)
                .then(|| pointer.distance_squared(rect.center())),
        }
    }
}

fn target_distance(
    origin: Vec2,
    pointer: Option<Vec2>,
    position: Vec2,
    area: HitArea,
    range: f32,
) -> Option<f32> {
    let distance = origin.distance_squared(position);
    if !distance.is_finite() || distance > range * range {
        return None;
    }
    match pointer {
        None => Some(distance),
        Some(point) => area.pointer_distance(point, position),
    }
}

impl WorldInteractions<'_, '_> {
    fn find(&self, client: &InventoryClient, pointer: Option<Vec2>) -> Option<Target> {
        let player = client.state.player?;
        let origin = self
            .players
            .iter()
            .find(|(identity, _)| identity.id == player)?
            .1
            .position;
        let mut nearest = None;
        let mut offer = |target, position, area, range| {
            if let Some(distance) = target_distance(origin, pointer, position, area, range)
                && nearest.is_none_or(|(best, _)| distance < best)
            {
                nearest = Some((distance, target));
            }
        };

        for (id, state) in &self.chests {
            offer(
                Target::Chest(id.id),
                state.position,
                HitArea::Box(Vec2::splat(CHEST_HALF_WIDTH)),
                self.config.rules.container_range,
            );
        }
        for (id, state, item) in &self.ground {
            offer(
                Target::Cargo {
                    id: id.id,
                    revision: item.revision,
                    quantity: item.stack.quantity,
                },
                state.position,
                HitArea::Circle(PICKUP_HIT_RADIUS),
                self.config.rules.pickup_range,
            );
        }
        if let Some(view) = &client.state.expedition
            && !view.sos
        {
            for site in view.contacts.iter().filter(|site| site.remaining > 0) {
                let [x, y] = site.position;
                offer(
                    Target::Wreck(site.id),
                    Vec2::new(x as f32, y as f32),
                    HitArea::Box(Vec2::new(76., 44.)),
                    SITE_RADIUS,
                );
            }
            if let Some(info) = &self.info {
                for (object, visual) in &self.objects {
                    let Some(kind) = info.object(object.kind) else {
                        continue;
                    };
                    if self
                        .config
                        .expedition
                        .mining
                        .iter()
                        .any(|recipe| recipe.object == kind.name)
                    {
                        let half = Vec2::new(
                            object.footprint.width as f32,
                            object.footprint.height as f32,
                        ) * (TILE_SIZE / 2.);
                        let area = visual
                            .and_then(|(sprite, anchor, transform)| {
                                let size = sprite.custom_size?;
                                let center = transform
                                    .transform_point((-anchor.as_vec() * size).extend(0.))
                                    .truncate();
                                let size = size * transform.scale.truncate().abs();
                                Some(HitArea::Visual(Rect::from_center_size(center, size)))
                            })
                            .unwrap_or(HitArea::Box(half));
                        offer(
                            Target::Deposit(object.anchor),
                            object_center(object.anchor, object.footprint),
                            area,
                            self.config.rules.pickup_range,
                        );
                    }
                }
            }
        }
        nearest.map(|(_, target)| target).or_else(|| {
            // The hull is an area, so smaller targets within it take precedence.
            client.state.expedition.as_ref()?;
            target_distance(
                origin,
                pointer,
                Vec2::ZERO,
                HitArea::Visual(Rect::from_corners(
                    Vec2::new(-128., -55.),
                    Vec2::new(130., 103.),
                )),
                SHIP_RADIUS,
            )?;
            Some(Target::Workbench)
        })
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
