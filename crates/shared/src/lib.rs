use bevy::app::App;

use crate::components::{
    CrewTelemetry, EntityKind, Health, NetworkPhysicsState, Ownership, Player,
};
use crate::inventory::{Chest, GroundItem};
use crate::replication::ReplicatedComponentAppExt;
use crate::role::NetworkRole;

pub mod client_messages;
pub mod commands;
pub mod components;
pub mod inventory;
pub mod movement;
pub mod replication;
pub mod role;
pub mod server_messages;
pub mod snapshots;
pub mod world;
pub mod world_time;

pub fn register_components(app: &mut App) {
    app.add_replicated::<NetworkPhysicsState>()
        .unreliable()
        .interpolated();

    app.add_replicated::<Health>().reliable();
    app.add_replicated::<Ownership>().reliable();
    app.add_replicated::<Player>().reliable();
    app.add_replicated::<EntityKind>().reliable();
    app.add_replicated::<Chest>().reliable();
    app.add_replicated::<GroundItem>().reliable();
    app.add_replicated::<CrewTelemetry>().reliable();
}

pub fn app_init(role: NetworkRole) -> App {
    dotenvy::dotenv().ok();
    let mut app = App::new();
    app.insert_resource(role);

    app.insert_resource(role);
    register_components(&mut app);

    app
}
