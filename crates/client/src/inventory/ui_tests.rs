use super::*;
use crate::inventory::state::Pending;
use shared::inventory::{
    Destination, InventoryAction, InventoryCommand, InventoryPacket, InventoryState, InventoryView,
    ItemStack, SlotRef,
};

struct Harness {
    ctx: egui::Context,
    config: InventoryConfig,
    client: InventoryClient,
    size: egui::Vec2,
    bindings: GameplayBindings,
    started_on_world: bool,
    world_clicks: usize,
    crew_positions: Vec<(u64, Vec2)>,
    crew: Vec<super::super::hud::crew::Member>,
    clock: shared::world_time::Reading,
}

impl Harness {
    fn new() -> Self {
        let config = InventoryConfig::load().unwrap();
        let mut backpack = config.inventory("player");
        backpack.slots[0].stack = Some(ItemStack {
            contents: Vec::new(),
            charge: 0,
            item: "wood".into(),
            quantity: 12,
        });
        backpack.slots[1].stack = Some(ItemStack {
            contents: Vec::new(),
            charge: 0,
            item: "healing_herb".into(),
            quantity: 3,
        });
        let mut chest = config.inventory("wooden_chest");
        chest.slots[0].stack = Some(ItemStack {
            contents: Vec::new(),
            charge: 0,
            item: "stone".into(),
            quantity: 8,
        });
        Self {
            ctx: egui::Context::default(),
            config,
            client: InventoryClient {
                epoch: 1,
                state: InventoryState {
                    expedition: None,
                    player: Some(1),
                    open_container: Some(2),
                    health: Some(50),
                    views: vec![
                        InventoryView {
                            id: 1,
                            inventory: backpack,
                        },
                        InventoryView {
                            id: 2,
                            inventory: chest,
                        },
                    ],
                },
                ..Default::default()
            },
            size: egui::vec2(1280.0, 900.0),
            bindings: GameplayBindings::default(),
            started_on_world: false,
            world_clicks: 0,
            crew_positions: Vec::new(),
            crew: Vec::new(),
            clock: shared::world_time::TimeOfDay::new(240, 120).reading(140.),
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            },
            |ui| {
                super::super::expedition::draw(
                    ui.ctx(),
                    &self.config,
                    &self.bindings,
                    &mut self.client,
                    Some(self.clock),
                    &self.crew_positions,
                );
                super::super::hud::navigation::draw(
                    ui.ctx(),
                    &self.config,
                    &self.client,
                    self.client.position,
                    &self.crew_positions,
                    None,
                );
                super::super::hud::objectives::draw(ui.ctx(), &self.config, &self.client);
                if self.client.station == Some(super::super::state::Station::Crew) {
                    super::super::hud::crew::draw(ui.ctx(), &self.config, &self.client, &self.crew);
                }
                super::super::hud::notices::draw(
                    ui.ctx(),
                    &self.config,
                    &self.bindings,
                    &mut self.client,
                );
                super::super::bar::draw(
                    ui.ctx(),
                    &self.config,
                    &self.bindings,
                    &mut self.client,
                    &[3],
                );
                if super::super::input::world_secondary_click(ui.ctx(), &mut self.started_on_world)
                {
                    self.world_clicks += 1;
                }
            },
        )
    }

    fn settle(&mut self) -> egui::FullOutput {
        for _ in 0..3 {
            self.frame(vec![]).drop_without_applying_deltas();
        }
        self.frame(vec![])
    }

    fn click(&mut self, pos: egui::Pos2) {
        self.click_modified(pos, egui::Modifiers::NONE);
    }

    fn click_modified(&mut self, pos: egui::Pos2, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ])
            .drop_without_applying_deltas();
        }
    }

    fn click_text(&mut self, label: &str) {
        let output = self.settle();
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "Missing control: {label}. Visible text: {:?}",
                    output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) =>
                                Some((&text.galley.job.text, text.pos, shape.clip_rect)),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                )
            });
        output.drop_without_applying_deltas();
        self.click(pos);
    }

    fn shows_text(&mut self, label: &str) -> bool {
        let output = self.settle();
        let visible = output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == label)
        });
        output.drop_without_applying_deltas();
        visible
    }

    fn slots(&mut self) -> Vec<egui::Rect> {
        let size = super::super::presentation::slot_size(self.size.x);
        let output = self.settle();
        let slots = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - size).abs() < 0.1
                        && (r.rect.height() - size).abs() < 0.1
                        && r.rect.top() > self.size.y - 140. =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        slots
    }
}

#[test]
fn selecting_amount_then_dragging_splits_into_an_empty_slot() {
    let mut ui = Harness::new();
    let slots = ui.slots();
    ui.click_modified(slots[0].center(), egui::Modifiers::ALT);
    ui.click_text("Half");
    ui.click(egui::pos2(600., 230.));
    let start = slots[0].center();
    let end = slots[2].center();
    ui.frame(vec![
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
    ])
    .drop_without_applying_deltas();
    ui.frame(vec![egui::Event::PointerMoved(
        start + egui::vec2(16.0, 0.0),
    )])
    .drop_without_applying_deltas();
    ui.frame(vec![egui::Event::PointerMoved(end)])
        .drop_without_applying_deltas();
    ui.frame(vec![egui::Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }])
    .drop_without_applying_deltas();
    assert!(matches!(
        ui.client.actions.front(),
        Some(InventoryAction::TransferContainerItem {
            source: SlotRef {
                inventory: 1,
                slot: 0,
                ..
            },
            destination: Destination::Slot(SlotRef {
                inventory: 1,
                slot: 2,
                ..
            }),
            quantity: 6,
        })
    ));
}

#[test]
fn server_revision_changes_clear_selection_and_old_packets_cannot_restore_it() {
    let mut ui = Harness::new();
    ui.client.selected = Some(SlotRef {
        inventory: 1,
        slot: 0,
        expected_revision: 0,
    });
    let previous = ui.client.state.clone();
    let mut changed = previous.clone();
    changed.views[0].inventory.slots[0].revision = 1;
    ui.client.receive(InventoryPacket {
        epoch: 1,
        serial: 2,
        state: changed,
        receipt: None,
    });
    assert!(ui.client.selected.is_none());
    assert!(ui.client.selected_quantity().is_none());
    ui.client.receive(InventoryPacket {
        epoch: 1,
        serial: 1,
        state: previous,
        receipt: None,
    });
    assert_eq!(ui.client.state.views[0].inventory.slots[0].revision, 1);
}

#[test]
fn expansion_exposes_all_twenty_slots_and_equipment_on_a_narrow_screen() {
    let mut h = Harness::new();
    h.size = egui::vec2(640., 480.);
    assert_eq!(h.slots().len(), 13);
    h.click_text("+");
    let slots = h.slots();
    assert_eq!(slots.len(), 23);
    assert!(
        slots
            .iter()
            .all(|r| r.left() >= 0. && r.right() <= 640. && r.bottom() <= 480.)
    );
    h.click(slots[9].center());
    assert!(h.client.actions.is_empty());
}

#[test]
fn pending_request_blocks_another_pickup() {
    let mut ui = Harness::new();
    let slot = ui.slots()[0];
    ui.client.pending = Some(Pending {
        command: InventoryCommand {
            epoch: 1,
            counter: 1,
            action: InventoryAction::Refresh,
        },
        last_sent: 0.,
    });
    ui.click(slot.center());
    assert!(ui.client.actions.is_empty());
}

#[test]
fn dedicated_radar_keeps_the_dock_and_checks_ship_range() {
    let mut h = Harness::new();
    expedition_fixture(&mut h);
    use shared::inventory::survival::*;
    h.client.station = Some(super::super::state::Station::Radar);
    h.client.radar.selected = Some(super::super::radar::ContactId::Site(0));
    h.click_text("Set waypoint");
    assert_eq!(
        h.client.radar.waypoint,
        Some(super::super::radar::ContactId::Site(0))
    );
    h.click_text("Scan region · 10 power");
    assert!(matches!(
        h.client.actions.pop_front(),
        Some(InventoryAction::Expedition(ExpeditionAction::Scan))
    ));
    h.client.position = Vec2::new(1400., 700.);
    h.click_text("Scan region · 10 power");
    assert!(h.client.actions.is_empty());
}

#[test]
fn ctrl_click_requests_a_split_without_changing_confirmed_cargo() {
    let mut ui = Harness::new();
    let pos = ui.slots()[0].center();
    ui.click_modified(pos, egui::Modifiers::CTRL);
    assert!(matches!(
        ui.client.actions.front(),
        Some(InventoryAction::ClickSlot {
            target: SlotRef { slot: 0, .. },
            cursor_revision: 0,
            split: true
        })
    ));
    assert_eq!(
        ui.client.state.views[0].inventory.slots[0]
            .stack
            .as_ref()
            .unwrap()
            .quantity,
        12
    );
}

#[test]
fn bottom_strip_places_held_cargo_and_a_world_click_drops_it() {
    let mut ui = Harness::new();

    ui.client.state.open_container = None;
    ui.client.state.views[0].inventory.cursor.stack = Some(ItemStack {
        item: "wood".into(),
        quantity: 4,
        charge: 0,
        contents: vec![],
    });
    let output = ui.settle();
    let slot = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.job.text == "3"
                    && text.galley.job.sections[0].format.font_id.size == 9.0
                    && text.pos.y > 800.0 =>
            {
                Some(text.pos + egui::vec2(14.0, 12.0))
            }
            _ => None,
        })
        .expect("bottom slot rendered without opening inventory");
    output.drop_without_applying_deltas();
    ui.click(slot);
    assert!(matches!(
        ui.client.actions.pop_front(),
        Some(InventoryAction::ClickSlot { .. })
    ));
    ui.click(egui::pos2(600., 230.));
    assert!(matches!(
        ui.client.actions.pop_front(),
        Some(InventoryAction::DropItem {
            source: SlotRef {
                slot: shared::inventory::CURSOR_SLOT,
                ..
            },
            quantity: 4,
            ..
        })
    ));
}

#[test]
fn dock_stays_on_screen_before_and_after_inventory_sync() {
    for width in [640.0, 746.0, 1280.0] {
        let mut ui = Harness::new();
        ui.size = egui::vec2(width, 720.0);

        ui.client.state.open_container = None;
        let confirmed = std::mem::take(&mut ui.client.state);
        for synced in [false, true] {
            if synced {
                ui.client.state = confirmed.clone();
            }
            let output = ui.settle();
            for label in ["1", "O₂", "Suit", "Pack"] {
                let rect = output
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        let egui::Shape::Text(text) = &shape.shape else {
                            return None;
                        };
                        let bounds = egui::Rect::from_min_size(text.pos, text.galley.size());
                        (text.galley.job.text == label && shape.clip_rect.contains_rect(bounds))
                            .then_some(bounds)
                    })
                    .unwrap_or_else(|| panic!("{label} missing at width {width}, synced={synced}"));
                assert!(rect.top() > ui.size.y - 140.0 && rect.bottom() < ui.size.y);
                assert!(rect.left() >= 0.0 && rect.right() <= width);
            }
            assert!(ui.client.actions.is_empty());
            output.drop_without_applying_deltas();
        }
    }
}

#[test]
fn giving_a_held_tank_from_the_dock_uses_the_confirmed_cursor() {
    let mut ui = Harness::new();

    let cursor = &mut ui.client.state.views[0].inventory.cursor;
    cursor.revision = 7;
    cursor.stack = Some(ItemStack {
        item: "tank_t2".into(),
        quantity: 1,
        charge: 173,
        contents: vec![],
    });
    ui.click_text("Give T2 oxygen tank to player 3");
    assert!(matches!(
        ui.client.actions.pop_front(),
        Some(InventoryAction::TransferContainerItem {
            source: SlotRef {
                inventory: 1,
                slot: shared::inventory::CURSOR_SLOT,
                expected_revision: 7
            },
            destination: Destination::Auto(3),
            quantity: 1,
        })
    ));
    assert_eq!(
        ui.client.cursor().unwrap().1.stack.as_ref().unwrap().charge,
        173
    );
}

fn expedition_fixture(h: &mut Harness) {
    use shared::inventory::survival::*;

    h.client.state.expedition = Some(Box::new(ExpeditionView {
        catalog: h.config.expedition.signature,
        gear: LifeSupport::new(&h.config.expedition, 18.0),
        solar: 100,
        fuel: 0,
        battery: 100,
        powered: true,
        scan: 0,
        fragments: 1,
        scan_limit: 1,
        sos: false,
        t2_built: false,
        insulated_suit_built: false,
        t3_built: false,
        beacon_recovered: false,
        final_suit_built: false,
        polar_scan: false,
        resource_contacts: Default::default(),
        contacts: vec![SiteContact {
            id: 0,
            position: [1400, 700],
            remaining: 1,
        }],
    }));
}
#[test]
fn crafting_sidebar_requires_resources_power_and_workbench_range() {
    let mut h = Harness::new();
    expedition_fixture(&mut h);
    h.client.state.open_container = None;
    h.client.station = Some(super::super::state::Station::Oxygen);
    let recipe = h
        .config
        .expedition
        .recipes
        .iter()
        .position(|r| r.product == "tank_t2")
        .unwrap();
    let label = format!(
        "Fabricate · {} power",
        h.config.expedition.recipes[recipe].power
    );
    h.click_text(&label);
    assert!(h.client.actions.is_empty());
    for (i, (id, qty)) in h.config.expedition.recipes[recipe]
        .ingredients
        .iter()
        .enumerate()
    {
        h.client.state.views[0].inventory.slots[i].stack = Some(ItemStack {
            item: id.clone(),
            quantity: *qty,
            charge: 0,
            contents: vec![],
        });
    }
    h.client.position = Vec2::splat(1000.);
    assert!(!h.shows_text(&label));
    assert!(h.client.actions.is_empty());
    h.client.position = Vec2::ZERO;
    h.client.state.expedition.as_mut().unwrap().battery = 0;
    h.click_text(&label);
    assert!(h.client.actions.is_empty());
    h.client.state.expedition.as_mut().unwrap().battery = 100;
    h.click_text(&label);
    assert!(
        matches!(h.client.actions.pop_front(),Some(InventoryAction::Expedition(shared::inventory::survival::ExpeditionAction::Fabricate(i))) if i==recipe as u16)
    );
}

#[test]
fn generator_panel_only_feeds_carried_coal_at_hull() {
    let mut h = Harness::new();
    expedition_fixture(&mut h);
    h.client.state.open_container = None;
    h.client.station = Some(super::super::state::Station::Generator);
    h.click_text("Feed 1 coal");
    assert!(h.client.actions.is_empty());
    h.client.state.views[0].inventory.slots[0]
        .stack
        .as_mut()
        .unwrap()
        .item = "coal".into();
    h.client.position = Vec2::splat(1000.);
    assert!(!h.shows_text("Feed 1 coal"));
    h.client.position = Vec2::ZERO;
    h.click_text("Feed 1 coal");
    assert!(matches!(
        h.client.actions.pop_front(),
        Some(InventoryAction::Expedition(
            shared::inventory::survival::ExpeditionAction::Fuel
        ))
    ));
}

#[test]
fn atlas_sprites_are_used_for_slots_crafting_and_held_cargo() {
    use super::super::atlas::{self, Sprite};
    let mut h = Harness::new();
    expedition_fixture(&mut h);
    h.client.station = Some(super::super::state::Station::Oxygen);
    h.client.state.views[0].inventory.slots[0]
        .stack
        .as_mut()
        .unwrap()
        .item = "coal".into();
    h.client.state.views[0].inventory.slots[1]
        .stack
        .as_mut()
        .unwrap()
        .item = "sulfur".into();
    h.client.state.views[1].inventory.slots[0]
        .stack
        .as_mut()
        .unwrap()
        .item = "sulfur".into();
    h.client.recipe = h
        .config
        .expedition
        .recipes
        .iter()
        .position(|recipe| recipe.product == "tank_t3");
    const TEXTURE: egui::TextureId = egui::TextureId::User(1);
    atlas::set_texture(&h.ctx, Some(TEXTURE));

    fn region(output: &egui::FullOutput, sprite: Sprite) -> impl Iterator<Item = egui::Rect> + '_ {
        output.shapes.iter().filter_map(move |clipped| {
            let egui::Shape::Mesh(mesh) = &clipped.shape else {
                return None;
            };
            (mesh.texture_id == TEXTURE && mesh.vertices.iter().any(|v| v.uv == sprite.uv().min))
                .then(|| mesh.calc_bounds())
        })
    }
    let output = h.settle();
    let sulfur = atlas::item("sulfur").unwrap();
    let first_slot = region(&output, sulfur)
        .find(|rect| rect.center().y > h.size.y - 50.)
        .expect("yellow sulfur sprite in bottom dock");
    assert_eq!(
        region(&output, sulfur).count(),
        3,
        "sulfur should be visible in cargo, storage, and T3 ingredients"
    );
    assert!(region(&output, atlas::CARGO).any(|rect| rect.contains(first_slot.center())));
    assert!(region(&output, atlas::SUIT_SOCKET).count() > 0);
    assert!(region(&output, atlas::item("tank_t2").unwrap()).count() > 0);
    assert!(region(&output, atlas::item("day_cycle").unwrap()).count() > 0);
    output.drop_without_applying_deltas();

    h.click(first_slot.center());
    assert!(matches!(
        h.client.actions.front(),
        Some(InventoryAction::ClickSlot { .. })
    ));
    let pointer = egui::pos2(650., 450.);
    let output = h.frame(vec![egui::Event::PointerMoved(pointer)]);
    assert!(region(&output, sulfur).any(|rect| rect.center().distance(pointer) < 55.));
    output.drop_without_applying_deltas();
}

#[test]
fn secondary_click_over_inventory_does_not_dispatch_to_world() {
    let mut ui = Harness::new();
    ui.client.state.open_container = None;
    let herb = ui.slots()[1].center();
    let world = egui::pos2(620., 450.);
    let send = |ui: &mut Harness, pos, pressed| {
        ui.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ])
        .drop_without_applying_deltas();
    };

    send(&mut ui, herb, true);
    send(&mut ui, herb, false);
    assert_eq!(ui.world_clicks, 0);
    assert!(matches!(
        ui.client.actions.pop_front(),
        Some(InventoryAction::ConsumeItem {
            source: SlotRef { slot: 1, .. }
        })
    ));

    send(&mut ui, herb, true);
    send(&mut ui, world, false);
    assert_eq!(ui.world_clicks, 0);

    send(&mut ui, world, true);
    send(&mut ui, world, false);
    assert_eq!(ui.world_clicks, 1);
}

#[test]
fn interaction_prompt_displays_the_configured_key() {
    let mut ui = Harness::new();
    ui.client.prompt = Some(super::super::state::Prompt::OpenStorage);
    ui.bindings = GameplayBindings::load(&shared::inventory::definitions::Bindings {
        interact_or_collect: "F8".into(),
        ..Default::default()
    });
    let output = ui.settle();
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.job.text == "[F8]  Open storage"
    )));
    output.drop_without_applying_deltas();
}

#[test]
fn radar_layout_keeps_controls_on_screen_and_reuses_the_confirmed_waypoint() {
    use super::super::{radar::ContactId, state::Station};
    for size in [
        egui::vec2(640., 400.),
        egui::vec2(746., 456.),
        egui::vec2(1280., 720.),
    ] {
        let mut h = Harness::new();
        h.size = size;
        expedition_fixture(&mut h);
        h.client.station = Some(Station::Radar);
        h.client.state.open_container = None;
        h.client.radar.selected = Some(ContactId::Site(0));
        let output = h.settle();
        for label in [
            "CREW RADAR",
            "Scan region · 10 power",
            "Set waypoint",
            "Marker legend",
            "Pack",
        ] {
            let (clip, rect) = output
                .shapes
                .iter()
                .find_map(|shape| {
                    let egui::Shape::Text(text) = &shape.shape else {
                        return None;
                    };
                    (text.galley.job.text == label).then_some((
                        shape.clip_rect,
                        egui::Rect::from_min_size(text.pos, text.galley.size()),
                    ))
                })
                .unwrap_or_else(|| panic!("{label} missing at {size:?}"));
            assert!(
                clip.contains_rect(rect),
                "{label} is clipped at {size:?}: {rect:?} inside {clip:?}"
            );
        }
        output.drop_without_applying_deltas();
        h.click_text("Set waypoint");
        h.client.station = None;
        let output = h.settle();
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Engineering wreck")
        }));
        output.drop_without_applying_deltas();
    }
}

#[test]
fn clicking_a_plotted_contact_selects_it_and_scan_confirmation_gates_the_beacon() {
    use super::super::{radar::ContactId, state::Station};
    let mut h = Harness::new();
    h.size = egui::vec2(746., 456.);
    expedition_fixture(&mut h);
    h.client.station = Some(Station::Radar);
    h.client.state.open_container = None;
    // A replicated ground position alone is insufficient to make a mission marker.
    h.client.beacon_signal = Some(Vec2::new(-1150., 400.));
    h.client.radar.waypoint = Some(ContactId::Beacon);
    let output = h.settle();
    assert!(super::super::radar::hud(&h.config, &h.client, &[]).is_none());
    let scope = output
        .shapes
        .iter()
        .find_map(|shape| {
            let egui::Shape::Rect(r) = &shape.shape else {
                return None;
            };
            ((r.rect.width() - r.rect.height()).abs() < 0.1 && r.rect.width() > 150.)
                .then_some(r.rect)
        })
        .expect("radar instrument frame");
    output.drop_without_applying_deltas();

    let scale = (scope.width() / 2. - 18.) / (128. * shared::world::TILE_SIZE);
    let marker = scope.center() + egui::vec2(1400., -700.) * scale;
    h.click(marker);
    assert_eq!(h.client.radar.selected, Some(ContactId::Site(0)));
    assert!(h.client.actions.is_empty());
    h.click_text("Set waypoint");
    assert_eq!(h.client.radar.waypoint, Some(ContactId::Site(0)));

    let pin = scope.center() + egui::vec2(-30., 43.);
    for pressed in [true, false] {
        h.frame(vec![
            egui::Event::PointerMoved(pin),
            egui::Event::PointerButton {
                pos: pin,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ])
        .drop_without_applying_deltas();
    }
    assert_eq!(h.client.radar.waypoint, Some(ContactId::Pin));
    assert_eq!(h.world_clicks, 0);
    let point = super::super::radar::hud(&h.config, &h.client, &[])
        .unwrap()
        .1;
    assert!((point - Vec2::new(-30., -43.) / scale).length() < 1.);

    h.client.state.expedition.as_mut().unwrap().polar_scan = true;
    h.client.radar.waypoint = Some(ContactId::Beacon);
    assert_eq!(
        super::super::radar::hud(&h.config, &h.client, &[]).map(|(_, p, _)| p),
        h.client.beacon_signal
    );
}

#[test]
fn day_clock_displays_authoritative_phase_and_warns_at_dusk() {
    let mut ui = Harness::new();
    expedition_fixture(&mut ui);
    ui.clock = shared::world_time::TimeOfDay::new(240, 120).reading(575.);
    let screen = ui.settle();
    for label in ["DAY 02 · Dusk", "Nightfall in 0:25"] {
        assert!(screen.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text) if text.galley.job.text == label
        )));
    }
    screen.drop_without_applying_deltas();
}

#[test]
fn tracker_follows_confirmed_milestones_even_when_gear_is_already_built() {
    let mut h = Harness::new();
    expedition_fixture(&mut h);
    let view = h.client.state.expedition.as_mut().unwrap();
    view.scan = 2;
    view.t2_built = true;
    view.insulated_suit_built = true;
    let output = h.settle();
    let contains = |frame: &egui::FullOutput, value: &str| {
        frame.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == value)
    })
    };
    assert!(contains(&output, "Scan for shipwrecks"));
    assert!(!contains(&output, "Fabricate an insulated suit"));
    output.drop_without_applying_deltas();

    let view = h.client.state.expedition.as_mut().unwrap();
    view.scan = 3;
    view.fragments = 2;
    view.fuel = 0;
    view.solar = 0;
    let output = h.settle();
    assert!(contains(&output, "Collect coal for the generator"));
    assert!(contains(&output, "Reserve generator needs coal"));
    output.drop_without_applying_deltas();

    h.client.state.expedition.as_mut().unwrap().fuel = 40;
    let output = h.settle();
    assert!(contains(&output, "Search wrecks for blueprints"));
    assert!(contains(&output, "2/3"));
    output.drop_without_applying_deltas();

    let view = h.client.state.expedition.as_mut().unwrap();
    view.polar_scan = true;
    view.beacon_recovered = true;
    let output = h.settle();
    assert!(contains(&output, "Return and repair the beacon"));
    output.drop_without_applying_deltas();
}

#[test]
fn crew_panel_uses_reported_oxygen_and_suit_and_stays_within_the_compact_viewport() {
    use super::super::{hud::crew::Member, state::Station};
    use shared::components::{CrewTelemetry, SuitTelemetry};
    let mut h = Harness::new();
    h.size = egui::vec2(640., 400.);
    expedition_fixture(&mut h);
    h.client.station = Some(Station::Crew);
    h.client.state.open_container = None;
    h.crew = vec![
        Member {
            id: 1,
            position: Vec2::ZERO,
            health: Some(100),
            telemetry: None,
        },
        Member {
            id: 3,
            position: Vec2::new(210., 230.),
            health: Some(86),
            telemetry: Some(CrewTelemetry {
                oxygen_seconds: 24,
                oxygen_percent: 32,
                suit: SuitTelemetry::Powered(65),
                exposed_to_cold: true,
            }),
        },
    ];
    let output = h.settle();
    for label in [
        "CREW STATUS",
        "2 online",
        "Crew member 3",
        "0:24",
        "65%",
        "Low oxygen · dangerous cold",
    ] {
        let (rect, clip) = output
            .shapes
            .iter()
            .find_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                (text.galley.job.text == label).then_some((
                    egui::Rect::from_min_size(text.pos, text.galley.size()),
                    shape.clip_rect,
                ))
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        assert!(clip.contains_rect(rect), "clipped {label}");
    }
    output.drop_without_applying_deltas();
}
