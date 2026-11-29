mod atlas;
mod bar;
mod expedition;
mod hud;
mod input;
mod network;
mod presentation;
mod radar;
mod rendering;
mod slots;
mod state;
mod ui;

use bevy::prelude::*;
use shared::inventory::InventoryConfig;

pub(crate) use state::InventoryClient;

pub(crate) struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryClient>();
        let config = InventoryConfig::load().expect("invalid inventory configuration");
        app.insert_resource(crate::controls::GameplayBindings::load(&config.ui.bindings))
            .insert_resource(config);
        app.add_plugins((
            atlas::plugin,
            input::plugin,
            network::plugin,
            ui::plugin,
            rendering::plugin,
        ));
    }
}
