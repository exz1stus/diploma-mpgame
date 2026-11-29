use super::*;
use crate::ui::menu::Screen;
use shared::inventory::{
    InventoryState, InventoryView, ItemStack, PACK_SLOTS, survival::LifeSupport,
};

fn stack(id: &str, charge: u16) -> ItemStack {
    ItemStack {
        item: id.into(),
        quantity: 1,
        charge,
        contents: Vec::new(),
    }
}

fn fixture() -> App {
    let config = InventoryConfig::load().unwrap();
    let mut cargo = config.inventory("player");
    cargo.slots[0].stack = Some(stack(TANKS[0], 45));
    cargo.slots[1].stack = Some(stack(TANKS[1], 141));
    cargo.slots[1].revision = 2;
    let mut app = App::new();
    app.init_resource::<MenuState>()
        .insert_resource(ClientState {
            initiated: true,
            ..Default::default()
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(GameplayBindings::default())
        .insert_resource(InventoryClient {
            epoch: 1,
            state: InventoryState {
                player: Some(1),
                views: vec![InventoryView {
                    id: 1,
                    inventory: cargo,
                }],
                ..Default::default()
            },
            ..Default::default()
        });
    app.world_mut().resource_mut::<MenuState>().screen = Screen::InGame;
    let expedition_seed = config.expedition.signature;
    let gear = LifeSupport::new(&config.expedition, 18.);
    app.world_mut()
        .resource_mut::<InventoryClient>()
        .state
        .expedition = Some(Box::new(shared::inventory::survival::ExpeditionView {
        catalog: expedition_seed,
        gear,
        solar: 100,
        fuel: 0,
        battery: 100,
        powered: true,
        scan: 0,
        fragments: 0,
        scan_limit: 1,
        sos: false,
        t2_built: false,
        insulated_suit_built: false,
        t3_built: false,
        beacon_recovered: false,
        polar_scan: false,
        final_suit_built: false,
        contacts: Vec::new(),
        resource_contacts: Default::default(),
    }));
    app.insert_resource(config)
        .add_systems(Update, (keyboard, toggle_menu).chain());
    app.world_mut()
        .spawn((Player, NetworkIdentity { id: 1 }, physics(Vec2::ZERO)));
    app
}

fn physics(position: Vec2) -> NetworkPhysicsState {
    NetworkPhysicsState {
        tick: 0,
        position,
        velocity: Vec2::ZERO,
    }
}

fn press(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(key);
    app.update();
}

fn inventory(app: &mut App) -> Mut<'_, InventoryClient> {
    app.world_mut().resource_mut::<InventoryClient>()
}

#[test]
fn keyboard_shortcuts_select_and_close_the_expected_panels() {
    let mut app = fixture();
    press(&mut app, KeyCode::KeyI);
    assert!(!inventory(&mut app).expanded);
    press(&mut app, KeyCode::KeyC);
    assert!(
        inventory(&mut app)
            .station
            .is_some_and(Station::is_crafting)
    );
    press(&mut app, KeyCode::KeyC);
    assert!(inventory(&mut app).station.is_none());
    press(&mut app, KeyCode::KeyM);
    assert!(inventory(&mut app).station == Some(Station::Radar));
    press(&mut app, KeyCode::Tab);
    assert!(inventory(&mut app).station == Some(Station::Crew));
    press(&mut app, KeyCode::Escape);
    assert!(inventory(&mut app).station.is_none());
    assert!(app.world().resource::<MenuState>().in_game());
    press(&mut app, KeyCode::Escape);
    assert_eq!(app.world().resource::<MenuState>().screen, Screen::Pause);
}

#[test]
fn hotbar_selects_tenth_slot_and_drop_prefers_held_items() {
    let mut app = fixture();
    inventory(&mut app).state.views[0].inventory.slots[9].stack = Some(stack("wood", 0));
    press(&mut app, KeyCode::Digit0);
    assert_eq!(inventory(&mut app).selected.unwrap().slot, 9);
    assert!(inventory(&mut app).actions.is_empty());
    press(&mut app, KeyCode::KeyG);
    assert!(matches!(
        inventory(&mut app).actions.pop_front(),
        Some(InventoryAction::DropItem {
            source: SlotRef { slot: 9, .. },
            ..
        })
    ));
    inventory(&mut app).state.views[0].inventory.cursor.stack = Some(stack("stone", 0));
    press(&mut app, KeyCode::KeyG);
    assert!(matches!(
        inventory(&mut app).actions.pop_front(),
        Some(InventoryAction::DropItem {
            source: SlotRef {
                slot: CURSOR_SLOT,
                ..
            },
            ..
        })
    ));
}

#[test]
fn escape_closes_backpack_and_b_only_toggles_when_equipped() {
    let mut app = fixture();
    press(&mut app, KeyCode::KeyB);
    assert!(!inventory(&mut app).backpack_collapsed);
    let cargo = &mut inventory(&mut app).state.views[0].inventory;
    cargo.backpack = Some(stack("field_pack", 0));
    cargo
        .slots
        .resize_with(cargo.slots.len() + PACK_SLOTS, Default::default);
    press(&mut app, KeyCode::KeyB);
    assert!(inventory(&mut app).backpack_collapsed);
    press(&mut app, KeyCode::KeyB);
    assert!(!inventory(&mut app).backpack_collapsed);
    press(&mut app, KeyCode::Escape);
    assert!(inventory(&mut app).backpack_collapsed);
}

#[test]
fn q_uses_the_fullest_owned_tank_including_backpack_and_r_requests_server_recharge() {
    let mut app = fixture();
    let mut client = inventory(&mut app);
    let suit = client.state.expedition.as_mut().unwrap();
    suit.gear.suit = Some(stack(SUITS[1], 0));
    let cargo = &mut client.state.views[0].inventory;
    cargo.backpack = Some(stack("field_pack", 0));
    let pack_slot = cargo.slots.len();
    cargo
        .slots
        .resize_with(pack_slot + PACK_SLOTS, Default::default);
    cargo.slots[pack_slot].stack = Some(stack(TANKS[2], 290));
    cargo.slots[pack_slot].revision = 18;
    cargo.cursor.stack = Some(stack(TANKS[0], 36));

    press(&mut app, KeyCode::KeyQ);
    let mut client = inventory(&mut app);
    assert!(
        matches!(client.actions.pop_front(), Some(InventoryAction::Expedition(ExpeditionAction::Equip(SlotRef {
        inventory: 1, slot, expected_revision: 18
    }))) if usize::from(slot) == pack_slot)
    );
    assert_eq!(
        client.state.views[0].inventory.slots[pack_slot]
            .stack
            .as_ref()
            .unwrap()
            .charge,
        290
    );

    press(&mut app, KeyCode::KeyR);
    let mut client = inventory(&mut app);
    assert!(matches!(
        client.actions.pop_front(),
        Some(InventoryAction::Expedition(ExpeditionAction::ChargeSuit))
    ));
    assert_eq!(
        client
            .state
            .expedition
            .as_ref()
            .unwrap()
            .gear
            .suit
            .as_ref()
            .unwrap()
            .charge,
        0
    );
}

#[test]
fn f_selects_the_nearest_object_and_pointer_targets_require_a_hit_and_player_range() {
    let mut app = fixture();
    app.world_mut().spawn((
        Chest,
        NetworkIdentity { id: 2 },
        physics(Vec2::new(20., 0.)),
    ));
    app.world_mut().spawn((
        GroundItem {
            revision: 7,
            stack: stack("wood", 0),
        },
        NetworkIdentity { id: 3 },
        physics(Vec2::new(10., 0.)),
    ));
    press(&mut app, KeyCode::KeyF);
    assert!(matches!(
        inventory(&mut app).actions.pop_front(),
        Some(InventoryAction::CollectItem {
            ground: 3,
            expected_revision: 7,
            ..
        })
    ));

    let world = app.world_mut();
    let mut system =
        bevy::ecs::system::SystemState::<(WorldInteractions, Res<InventoryClient>)>::new(world);
    let (targets, client) = system.get(world).unwrap();
    assert_eq!(
        targets.find(&client, Some(Vec2::new(20., 2.))),
        Some(Target::Chest(2))
    );
    assert_eq!(targets.find(&client, Some(Vec2::new(305., 0.))), None);
    assert_eq!(
        target_distance(
            Vec2::ZERO,
            Some(Vec2::X * 50.),
            Vec2::X * 50.,
            HitArea::Circle(10.),
            30.
        ),
        None
    );
}

#[test]
fn cancelling_an_in_flight_pickup_waits_for_the_confirmed_cursor() {
    let mut app = fixture();
    let mut client = inventory(&mut app);
    client.actions.push_back(InventoryAction::ClickSlot {
        target: SlotRef {
            inventory: 1,
            slot: 0,
            expected_revision: 0,
        },
        cursor_revision: 0,
        split: false,
    });
    press(&mut app, KeyCode::KeyX);
    let mut client = inventory(&mut app);
    assert!(client.stow_cursor);
    assert_eq!(client.actions.len(), 1);
    client.actions.clear();
    client.state.views[0].inventory.cursor.stack = Some(stack(TANKS[0], 45));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.update();
    let mut client = inventory(&mut app);
    assert!(matches!(
        client.actions.pop_front(),
        Some(InventoryAction::TransferContainerItem {
            source: SlotRef {
                inventory: 1,
                slot: CURSOR_SLOT,
                ..
            },
            destination: Destination::Auto(1),
            quantity: 1,
        })
    ));
}

#[test]
fn popup_owns_keyboard_until_cancelled_and_gameplay_tab_does_not_reach_egui() {
    let mut app = fixture();
    let mut egui = EguiContext::default();
    let ctx = egui.get_mut().clone();
    let entity = app.world_mut().spawn((egui, PrimaryEguiContext)).id();
    egui::Popup::open_id(&ctx, egui::Id::new("quantity"));
    press(&mut app, KeyCode::KeyQ);
    assert!(inventory(&mut app).keyboard_captured);
    assert!(inventory(&mut app).actions.is_empty());

    press(&mut app, KeyCode::Escape);
    assert!(!egui::Popup::is_any_open(&ctx));
    assert!(app.world().resource::<MenuState>().in_game());

    let events = &mut app
        .world_mut()
        .get_mut::<EguiInput>(entity)
        .unwrap()
        .0
        .events;
    events.push(egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: Some(egui::Key::Tab),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    press(&mut app, KeyCode::Tab);
    assert!(inventory(&mut app).station == Some(Station::Crew));
    assert!(
        app.world()
            .get::<EguiInput>(entity)
            .unwrap()
            .0
            .events
            .is_empty()
    );
}
