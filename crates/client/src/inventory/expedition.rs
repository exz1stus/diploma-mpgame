use super::state::Station;
use super::{presentation as paint, state::InventoryClient};
use crate::controls::{Action, GameplayBindings};
use bevy::math::Vec2;
use bevy_egui::egui;
use shared::{
    inventory::{InventoryAction, InventoryConfig, survival::*},
    world_time::{Phase, Reading},
};

fn label<'a>(config: &'a InventoryConfig, id: &'a str) -> &'a str {
    config.items.get(id).map_or(id, |d| d.display_name.as_str())
}
fn duration(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
fn ready(client: &InventoryClient) -> bool {
    client.epoch != 0 && client.pending.is_none() && client.actions.is_empty()
}
fn button(
    ui: &mut egui::Ui,
    client: &mut InventoryClient,
    enabled: bool,
    title: &str,
    action: ExpeditionAction,
) {
    if paint::button(ui, title, enabled && ready(client)) {
        client.enqueue(InventoryAction::Expedition(action));
    }
}

pub(super) fn category(item: &str, config: &InventoryConfig) -> &'static str {
    use shared::inventory::definitions::MissionItemKind;
    let definition = config.items.get(item);
    if let Some(kind) = definition.and_then(|d| d.mission_kind) {
        return match kind {
            MissionItemKind::Blueprint => "Blueprint",
            MissionItemKind::ShipComponent => "Ship component",
            MissionItemKind::Quest => "Mission cargo",
        };
    }
    if item == shared::inventory::BACKPACK || TANKS.contains(&item) || SUITS.contains(&item) {
        "Equipment"
    } else if item == BEACON {
        "Mission cargo"
    } else if definition.is_some_and(|d| d.consume.is_some()) {
        "Consumable"
    } else {
        "Material"
    }
}
fn gauge(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    fraction: f32,
    tint: egui::Color32,
    size: f32,
    hint: &str,
) {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let radius = size * 0.45;
    p.circle_filled(c, radius + 2., paint::INK);
    p.circle_stroke(c, radius + 1., egui::Stroke::new(2., paint::BORDER));
    for i in 0..26 {
        let angle = |n: f32| (135.0 + n * 270. / 26.).to_radians();
        let pt = |n: f32| c + egui::Vec2::angled(angle(n)) * (radius - 3.);
        p.line_segment(
            [pt(i as f32), pt(i as f32 + 0.87)],
            egui::Stroke::new(
                3.,
                if (i as f32) < fraction.clamp(0., 1.) * 26. {
                    tint
                } else {
                    paint::PANEL
                },
            ),
        );
    }
    p.text(
        c - egui::vec2(0., 7.),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(10.),
        tint,
    );
    p.text(
        c + egui::vec2(0., 7.),
        egui::Align2::CENTER_CENTER,
        value,
        egui::FontId::monospace((size * 0.23).min(17.)),
        paint::CREAM,
    );
    response.on_hover_text(hint);
}

fn health_gauge(ui: &mut egui::Ui, config: &InventoryConfig, health: u16, size: f32) {
    gauge(
        ui,
        "HP",
        &health.to_string(),
        f32::from(health) / f32::from(config.rules.max_health),
        if health <= config.rules.max_health / 4 {
            paint::DANGER
        } else {
            paint::GREEN
        },
        size,
        "Crew health",
    );
}

pub(super) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    bindings: &GameplayBindings,
    client: &mut InventoryClient,
    clock: Option<Reading>,
    crew_positions: &[(u64, Vec2)],
) {
    let gauge_size = (ctx.viewport_rect().width() * 0.066).clamp(39., 59.);
    let Some(view) = client.state.expedition.as_deref() else {
        egui::Area::new("life_support".into())
            .movable(false)
            .anchor(egui::Align2::RIGHT_TOP, [-7., 7.])
            .show(ctx, |ui| {
                if let Some(health) = client.state.health {
                    health_gauge(ui, config, health, gauge_size);
                }
                if let Some(clock) = clock {
                    day_clock(ui, clock);
                }
            });
        if client.station == Some(Station::Radar) {
            egui::Area::new("navigation".into())
                .anchor(egui::Align2::LEFT_TOP, [12., 90.])
                .movable(false)
                .show(ctx, |ui| {
                    paint::card().show(ui, |ui| {
                        ui.heading("Navigation");
                        ui.label(format!(
                            "Position · {:.0}, {:.0}",
                            client.position.x / shared::world::TILE_SIZE,
                            client.position.y / shared::world::TILE_SIZE
                        ));
                    })
                });
        }
        return;
    };
    let pos = client.position;
    let docked = pos.length() <= SHIP_RADIUS;
    let tank = &view.gear.tank;
    let temp = view.gear.temperature_celsius;
    let oxygen = tank.charge / oxygen_drain(&tank.item, temp);
    let suit = view.gear.suit.as_ref();
    let cold = view.gear.thermal_risk() != ThermalRisk::Safe;
    let cell = suit.filter(|s| s.item == SUITS[1]);
    let health = client.state.health.unwrap_or_default();
    egui::Area::new("life_support".into())
        .movable(false)
        .anchor(egui::Align2::RIGHT_TOP, [-7., 7.])
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2., 2.);
            ui.horizontal(|ui| {
                gauge(
                    ui,
                    "O₂",
                    &duration(oxygen.into()),
                    f32::from(tank.charge)
                        / f32::from(config.expedition.capacity(&tank.item).max(1)),
                    if oxygen <= 30 {
                        paint::DANGER
                    } else {
                        paint::ACCENT
                    },
                    gauge_size + 8.,
                    "Remaining oxygen at current temperature",
                );
                gauge(
                    ui,
                    "TEMP",
                    &format!("{temp:.0}°"),
                    if temp <= -40. {
                        0.2
                    } else if temp <= -12. {
                        0.45
                    } else if temp <= 0. {
                        0.7
                    } else {
                        1.
                    },
                    if cold { paint::DANGER } else { paint::QUEST },
                    gauge_size,
                    "Local temperature in °C",
                );
                health_gauge(ui, config, health, gauge_size);
                if let Some(cell) = cell {
                    gauge(
                        ui,
                        "CELL",
                        &duration(cell.charge.into()),
                        f32::from(cell.charge) / f32::from(config.expedition.crystal_seconds),
                        if cell.charge == 0 {
                            paint::DANGER
                        } else {
                            paint::ACCENT
                        },
                        gauge_size,
                        "Thermal suit energy",
                    );
                }
            });
            if let Some(clock) = clock {
                day_clock(ui, clock);
            }
        });
    stations(ctx, config, bindings, client, docked);
    if client.station == Some(Station::Radar) {
        super::radar::draw(ctx, config, client, crew_positions);
    }
}

fn day_clock(ui: &mut egui::Ui, clock: Reading) {
    paint::card().inner_margin(4).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::Vec2::splat(31.), egui::Sense::hover());
            let p = ui.painter();
            let center = rect.center();
            p.circle_filled(center, 14.5, paint::INK);
            let accent = match clock.phase {
                Phase::Dawn | Phase::Dusk => paint::QUEST,
                Phase::Day => paint::CREAM,
                Phase::Night => paint::ACCENT,
            };
            for i in 0..24 {
                let angle = |part: f64| (std::f64::consts::TAU * (part - 0.25)) as f32;
                let start = f64::from(i) / 24.;
                let at = |part| center + egui::Vec2::angled(angle(part)) * 12.5;
                p.line_segment(
                    [at(start), at(start + 0.029)],
                    egui::Stroke::new(
                        2.,
                        if start <= clock.progress {
                            accent
                        } else {
                            paint::BORDER
                        },
                    ),
                );
            }
            if let Some(icon) = super::atlas::item("day_cycle") {
                icon.paint_icon(p, rect.shrink(6.));
            }
            let nightfall = clock.phase == Phase::Dusk && clock.remaining <= 30.;
            ui.vertical(|ui| {
                ui.monospace(format!("DAY {:02} · {}", clock.day, clock.phase.label()));
                let remaining = duration(clock.remaining.ceil() as u32);
                if nightfall {
                    ui.colored_label(paint::QUEST, format!("Nightfall in {remaining}"));
                } else {
                    ui.small(format!("Next phase in {remaining}"));
                }
            });
            response.on_hover_text("Server-synchronized expedition clock");
        });
    });
}

fn stations(
    ctx: &egui::Context,
    config: &InventoryConfig,
    bindings: &GameplayBindings,
    client: &mut InventoryClient,
    docked: bool,
) {
    let width = ctx.viewport_rect().width();
    let height = ctx.viewport_rect().height();
    egui::Area::new("station_rail".into())
        .movable(false)
        .fixed_pos(egui::pos2(8., (height * 0.18).clamp(49., 96.)))
        .show(ctx, |ui| {
            ui.visuals_mut().override_text_color = Some(paint::CREAM);
            ui.spacing_mut().item_spacing = egui::Vec2::splat(paint::GAP);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    for (station, id, hint) in [
                        (Station::Oxygen, TANKS[1], "Workbench · Oxygen equipment"),
                        (Station::Thermal, SUITS[0], "Workbench · Thermal protection"),
                        (Station::Mission, BEACON, "Workbench · Mission cargo"),
                        (Station::Generator, "generator", "Reserve generator"),
                        (Station::Radar, "radar", "Crew radar"),
                    ] {
                        let selected = client.station == Some(station);
                        let action = if station == Station::Radar {
                            Some(Action::Navigation)
                        } else if station.is_crafting() {
                            Some(Action::Crafting)
                        } else {
                            None
                        };
                        let shortcut = action
                            .and_then(|action| bindings.label(action))
                            .map(|key| format!("{hint} [{key}]"));
                        let resp = paint::icon_button(
                            ui,
                            id,
                            (height * 0.081).clamp(28., 40.),
                            if selected { paint::QUEST } else { paint::MUTED },
                            selected,
                            shortcut.as_deref().unwrap_or(hint),
                        );
                        if resp.clicked() {
                            client.station = if selected { None } else { Some(station) };
                            client.recipe = None;
                        }
                    }
                });
                if let Some(station) = client
                    .station
                    .filter(|station| !matches!(station, Station::Crew | Station::Radar))
                {
                    paint::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((width * 0.28).clamp(160., 245.));
                            egui::ScrollArea::vertical()
                                .id_salt("station_contents")
                                .max_height((height * 0.50).max(120.))
                                .show(ui, |ui| match station {
                                    Station::Generator => generator(ui, config, client, docked),
                                    category => crafting(ui, config, client, category, docked),
                                });
                        })
                    });
                }
            });
        });
}

fn generator(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    client: &mut InventoryClient,
    docked: bool,
) {
    let Some(v) = client.state.expedition.as_ref() else {
        return;
    };
    ui.monospace("RESERVE GENERATOR");
    ui.colored_label(
        if v.powered {
            paint::GREEN
        } else {
            paint::DANGER
        },
        if v.solar > 0 {
            "Solar online"
        } else if v.fuel > 0 {
            "Generator online"
        } else {
            "Ship power offline"
        },
    );
    ui.label(format!(
        "Fuel {}   ·   Solar {}%",
        duration(v.fuel),
        v.solar
    ));
    ui.label(format!("Battery {}/100", v.battery));
    let coal = available(client, "coal");
    ui.small(format!(
        "{coal} coal carried · {} s per coal",
        config.expedition.coal_seconds
    ));
    if !docked {
        ui.small("Return to the hull to refuel.");
    }
    button(
        ui,
        client,
        docked && coal > 0 && !v.sos,
        "Feed 1 coal",
        ExpeditionAction::Fuel,
    );
}

pub(super) fn available(client: &InventoryClient, item: &str) -> u64 {
    client
        .state
        .views
        .iter()
        .find(|v| Some(v.id) == client.state.player)
        .into_iter()
        .flat_map(|v| &v.inventory.slots)
        .filter_map(|s| s.stack.as_ref())
        .filter(|s| s.item == item)
        .map(|s| u64::from(s.quantity))
        .sum()
}

fn recipe_lock(product: &str, v: &ExpeditionView) -> Option<&'static str> {
    match product {
        "tank_t3" if v.fragments < 3 => Some("Recover blueprint fragments from both shipwrecks."),
        "suit_t2" if !v.t3_built => Some("Fabricate the T3 oxygen tank first."),
        BEACON if !v.polar_scan => Some("Locate the polar emergency module."),
        _ => None,
    }
}

fn crafting(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    client: &mut InventoryClient,
    category: Station,
    docked: bool,
) {
    let Some(v) = client.state.expedition.as_ref() else {
        return;
    };
    ui.monospace(match category {
        Station::Oxygen => "OXYGEN SYSTEMS",
        Station::Thermal => "THERMAL ARMOR",
        _ => "MISSION CARGO",
    });
    let mut selected = client.recipe;
    let mut active = None;
    ui.horizontal(|ui| {
        for (i, recipe) in config.expedition.recipes.iter().enumerate() {
            let id = recipe.product.as_str();
            let group = if TANKS.contains(&id) {
                Station::Oxygen
            } else if SUITS.contains(&id) {
                Station::Thermal
            } else {
                Station::Mission
            };
            if group != category {
                continue;
            }
            let chosen = selected == Some(i);
            if chosen || active.is_none() {
                active = Some(i);
            }
            let locked = recipe_lock(id, v);
            let tint = if locked.is_some() {
                paint::MUTED
            } else if !v.powered || v.battery < recipe.power {
                paint::DANGER
            } else if recipe
                .ingredients
                .iter()
                .any(|(k, n)| available(client, k) < u64::from(*n))
            {
                paint::QUEST
            } else {
                paint::GREEN
            };
            let resp = paint::icon_button(ui, id, 42., tint, chosen, label(config, id));
            ui.painter().line_segment(
                [
                    resp.rect.left_bottom() + egui::vec2(5., -4.),
                    resp.rect.left_bottom() + egui::vec2(15., -4.),
                ],
                egui::Stroke::new(2., tint),
            );
            if locked.is_some() {
                paint::item_glyph(
                    ui.painter(),
                    egui::Rect::from_min_size(
                        resp.rect.right_bottom() - egui::Vec2::splat(16.),
                        egui::Vec2::splat(14.),
                    ),
                    "lock",
                    paint::QUEST,
                );
            }
            if resp.clicked() {
                selected = Some(i);
                active = Some(i);
            }
        }
    });
    client.recipe = selected;
    let Some(i) = active else {
        return;
    };
    let recipe = &config.expedition.recipes[i];
    ui.strong(label(config, &recipe.product));
    ui.small(match category {
        Station::Oxygen => "Extended breathing supply.",
        Station::Thermal => "Protection against cold exposure.",
        _ => "Repair the beacon to transmit SOS.",
    });
    let mut stocked = true;
    ui.horizontal_wrapped(|ui| {
        for (id, count) in &recipe.ingredients {
            let have = available(client, id);
            let enough = have >= u64::from(*count);
            stocked &= enough;
            ui.vertical(|ui| {
                let (rect, response) =
                    ui.allocate_exact_size(egui::Vec2::splat(28.), egui::Sense::hover());
                paint::item_glyph(
                    ui.painter(),
                    rect,
                    id,
                    config
                        .items
                        .get(id)
                        .map_or(paint::MUTED, |d| paint::color(d.fallback_rgba)),
                );
                response.on_hover_text(label(config, id));
                ui.colored_label(
                    if enough { paint::GREEN } else { paint::QUEST },
                    format!("{have}/{count}"),
                );
            });
        }
    });
    let lock = recipe_lock(&recipe.product, v);
    if let Some(reason) = lock {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(18.), egui::Sense::hover());
            paint::item_glyph(ui.painter(), rect, "blueprint", paint::ACCENT);
            ui.add(egui::Label::new(egui::RichText::new(reason).color(paint::QUEST)).wrap());
        });
    } else if !docked {
        ui.small("Requires ship workbench");
    } else if !v.powered || v.battery < recipe.power {
        ui.colored_label(paint::DANGER, "Insufficient ship power");
    }
    button(
        ui,
        client,
        lock.is_none() && stocked && docked && v.powered && v.battery >= recipe.power && !v.sos,
        &format!(
            "{} · {} power",
            if recipe.product == BEACON {
                "Repair"
            } else {
                "Fabricate"
            },
            recipe.power
        ),
        ExpeditionAction::Fabricate(i as u16),
    );
}
