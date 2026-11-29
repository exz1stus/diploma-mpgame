use avian2d::{
    dynamics::rigid_body::{AngularVelocity, LinearVelocity, LockedAxes, RigidBody},
    physics_transform::Position,
};
use bevy::{app::App, math::Vec2, transform::components::Transform};
use bevy_ecs::{
    bundle::Bundle,
    observer::On,
    query::With,
    system::{Commands, Query, Res},
};
use shared::{
    components::{
        CrewTelemetry, DisconnectPolicy, EntityKind, Health, NetworkPhysicsState, Player,
    },
    inventory::survival::LifeSupport,
};

use crate::{
    game::{inventory::InventoryService, world::WorldObserver},
    net::{client::ClientIntiated, entity::NetworkCommandsExt, input::CurrentMovementInput},
};

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_player_on_intiated);
}

#[cfg(test)]
pub fn new_player_bundle() -> impl Bundle {
    new_player_bundle_at(Vec2::ZERO, 100)
}

fn new_player_bundle_at(spawn: Vec2, health: u16) -> impl Bundle {
    (
        Player,
        EntityKind::new("player"),
        Health(health),
        NetworkPhysicsState {
            tick: 0,
            position: spawn,
            velocity: Vec2::ZERO,
        },
        CurrentMovementInput::default(),
        WorldObserver::default(),
        RigidBody::Dynamic,
        // Collider::circle(16.0),
        // CollisionEventsEnabled,
        Position(spawn),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
        LockedAxes::ROTATION_LOCKED,
        Transform::from_xyz(spawn.x, spawn.y, 0.0),
    )
}

fn spawn_player_on_intiated(
    event: On<ClientIntiated>,
    mut commands: Commands,
    players: Query<(), (With<Player>, With<CurrentMovementInput>)>,
    service: Res<InventoryService>,
    mission: Option<Res<super::inventory::expedition::Expedition>>,
    time: Res<shared::world_time::TimeOfDay>,
    generator: Res<super::world::WorldGenerator>,
    demo: Option<Res<super::test_scenes::inventory::InventoryDemo>>,
) {
    let player_index = players.iter().count() as f32;
    let spawn = if mission.is_some() {
        Vec2::from_angle(player_index * 2.4) * 45.0
    } else {
        Vec2::new(player_index * 80.0, 0.0)
    };
    let max_health = service.config.rules.max_health;
    let health = if demo.is_some() {
        (max_health / 2).max(1)
    } else {
        max_health
    };
    let mut inventory = service.config.inventory("player");
    if service
        .config
        .items
        .contains_key(shared::inventory::BACKPACK)
    {
        inventory.slots[0].stack = Some(shared::inventory::ItemStack {
            item: shared::inventory::BACKPACK.into(),
            quantity: 1,
            charge: 0,
            contents: Vec::new(),
        });
    }
    let mut entity = commands.network_spawn_with_ownership_and_policy(
        event.client_id,
        DisconnectPolicy::Despawn,
        (new_player_bundle_at(spawn, health), inventory),
    );
    if let Some(mission) = mission {
        let environment = mission.environment_at(*time, &generator, spawn);
        let gear = LifeSupport::new(&service.config.expedition, environment.celsius);
        let telemetry = CrewTelemetry::from_gear(&gear, &service.config.expedition);
        entity.insert((gear, telemetry));
    }
}

pub(super) fn sync_crew_telemetry(
    service: Res<InventoryService>,
    mut crew: Query<(&LifeSupport, &mut CrewTelemetry), bevy::prelude::Changed<LifeSupport>>,
) {
    use bevy::prelude::DetectChangesMut;
    for (gear, mut telemetry) in &mut crew {
        telemetry.set_if_neq(CrewTelemetry::from_gear(gear, &service.config.expedition));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_bundle_spawns_with_movement_input() {
        let mut app = App::new();
        let entity = app.world_mut().spawn(new_player_bundle()).id();

        assert!(app.world().get::<CurrentMovementInput>(entity).is_some());
    }

    #[test]
    fn player_bundle_uses_spawn_for_network_and_physics_state() {
        let mut app = App::new();
        let spawn = Vec2::new(80.0, -20.0);
        let entity = app.world_mut().spawn(new_player_bundle_at(spawn, 100)).id();

        assert_eq!(
            app.world()
                .get::<NetworkPhysicsState>(entity)
                .unwrap()
                .position,
            spawn
        );
        assert_eq!(app.world().get::<Position>(entity).unwrap().0, spawn);
    }
    #[test]
    fn crew_transponder_updates_from_confirmed_gear_without_inventory_contents() {
        use shared::{
            components::SuitTelemetry,
            inventory::{InventoryConfig, ItemStack, survival::SUITS},
        };
        let config = InventoryConfig::load().unwrap();
        let mut gear = LifeSupport::new(&config.expedition, 18.);
        let baseline = CrewTelemetry::from_gear(&gear, &config.expedition);
        let mut app = App::new();
        app.insert_resource(InventoryService::new(config))
            .add_systems(bevy::app::Update, sync_crew_telemetry);
        let player = app.world_mut().spawn((gear.clone(), baseline)).id();
        app.update();

        gear.temperature_celsius = -44.;
        gear.tank.charge = 240;
        gear.suit = Some(ItemStack {
            item: SUITS[1].into(),
            quantity: 1,
            charge: 45,
            contents: vec![],
        });
        app.world_mut().entity_mut(player).insert(gear);
        app.update();
        let telemetry = *app.world().get::<CrewTelemetry>(player).unwrap();
        assert_eq!(telemetry.oxygen_seconds, 10);
        assert_eq!(telemetry.suit, SuitTelemetry::Powered(25));
        assert!(!telemetry.exposed_to_cold);

        let payload = postcard::to_allocvec(&telemetry).unwrap();
        assert!(payload.len() <= 8);
        assert_eq!(
            postcard::from_bytes::<CrewTelemetry>(&payload).unwrap(),
            telemetry
        );
    }
}
