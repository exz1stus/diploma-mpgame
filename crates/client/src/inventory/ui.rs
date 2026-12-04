//! Assemble the in-world HUD from the latest confirmed inventory and replicated scene.

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;

use super::{
    atlas::UiAtlas,
    hud,
    state::{InventoryClient, Station},
};
use crate::{
    controls::GameplayBindings, entities::motion::LocalVisualPosition,
    player::camera::PlayerCamera, ui::menu::MenuState,
};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use shared::{
    components::{CrewTelemetry, Health, NetworkPhysicsState, Player},
    inventory::InventoryConfig,
    snapshots::NetworkIdentity,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(EguiPrimaryContextPass, inventory_ui);
}

pub(super) fn inventory_ui(
    mut contexts: EguiContexts,
    menu: Res<MenuState>,
    atlas: Res<UiAtlas>,
    images: Res<Assets<Image>>,
    config: Res<InventoryConfig>,
    bindings: Res<GameplayBindings>,
    clock: Res<crate::world::clock::WorldClock>,
    players: Query<
        (
            &NetworkIdentity,
            &NetworkPhysicsState,
            Option<&Health>,
            Option<&CrewTelemetry>,
            Option<&LocalVisualPosition>,
        ),
        With<Player>,
    >,
    camera: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    ground: Query<(&shared::inventory::GroundItem, &NetworkPhysicsState)>,
    mut inventory: ResMut<InventoryClient>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !menu.in_game() {
        egui::DragAndDrop::clear_payload(ctx);
        return Ok(());
    }

    atlas.bind(ctx, atlas.ready(&images));
    let local = players
        .iter()
        .find(|(id, _, _, _, _)| Some(id.id) == inventory.state.player);
    let origin = local.map(|(_, state, _, _, _)| state.position);
    let visual_origin = local
        .and_then(|(_, _, _, _, visual)| visual?.position)
        .or(origin);
    inventory.beacon_signal = ground
        .iter()
        .find(|(item, _)| item.stack.beacon_count() > 0)
        .map(|(_, state)| state.position);
    inventory.position = origin.unwrap_or_default();

    let mut nearby = Vec::new();
    let mut positions = Vec::new();
    let mut members = Vec::new();
    let show_crew = inventory.station == Some(Station::Crew);
    for (identity, state, health, telemetry, visual) in &players {
        let position = visual
            .and_then(|visual| visual.position)
            .unwrap_or(state.position);
        if Some(identity.id) != inventory.state.player {
            positions.push((identity.id, position));
            if health.is_some_and(|hp| hp.0 > 0)
                && origin.is_some_and(|origin| {
                    origin.distance_squared(state.position) <= config.rules.give_range.powi(2)
                })
            {
                nearby.push(identity.id);
            }
        }
        if show_crew {
            members.push(hud::crew::Member {
                id: identity.id,
                position,
                health: health.map(|hp| hp.0),
                telemetry: telemetry.copied(),
            });
        }
    }
    nearby.sort_unstable();
    if let Some(visual_origin) = visual_origin {
        super::expedition::draw(
            ctx,
            &config,
            &bindings,
            &mut inventory,
            clock.reading(),
            &positions,
        );
        hud::navigation::draw(
            ctx,
            &config,
            &inventory,
            visual_origin,
            &positions,
            camera.single().ok(),
        );
        hud::objectives::draw(ctx, &config, &inventory);
    }
    if show_crew {
        members
            .sort_unstable_by_key(|member| (Some(member.id) != inventory.state.player, member.id));
        hud::crew::draw(ctx, &config, &inventory, &members);
    }
    hud::notices::draw(ctx, &config, &bindings, &mut inventory);
    super::bar::draw(ctx, &config, &bindings, &mut inventory, &nearby);
    Ok(())
}
