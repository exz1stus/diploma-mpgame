//! Crew transponders and shared mission status, opened with the Crew binding.
use super::{
    super::{presentation as paint, radar, state::InventoryClient},
    objectives::{self, Goal},
};
use bevy::math::Vec2;
use bevy_egui::egui::{self, Align2, Color32, RichText};
use shared::{
    components::{CrewTelemetry, SuitTelemetry},
    inventory::InventoryConfig,
    inventory::survival::{SHIP_RADIUS, SiteKind},
};

pub(in crate::inventory) struct Member {
    pub id: u64,
    pub position: Vec2,
    pub health: Option<u16>,
    pub telemetry: Option<CrewTelemetry>,
}

pub(in crate::inventory) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    client: &InventoryClient,
    members: &[Member],
) {
    let screen = ctx.viewport_rect();
    let width = (screen.width() * 0.48).clamp(230., 346.);
    let rail = (screen.height() * 0.081).clamp(28., 40.);
    let top = (screen.height() * 0.18).clamp(76., 96.);
    egui::Area::new("crew_transponders".into())
        .anchor(Align2::LEFT_TOP, [rail + 15., top])
        .movable(false)
        .show(ctx, |ui| {
            paint::card().show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CREW STATUS")
                            .strong()
                            .monospace()
                            .color(paint::ACCENT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(format!("{} online", members.len()));
                    });
                });
                ui.separator();
                let available = (screen.height() - top - 98.).max(100.);
                egui::ScrollArea::vertical()
                    .id_salt("crew_list")
                    .max_height(available)
                    .show(ui, |ui| {
                        for member in members {
                            member_card(ui, config, client, member);
                            ui.add_space(3.);
                        }
                        if let Some(view) = client.expedition_view() {
                            ui.separator();
                            ui.label(RichText::new(objectives::MISSION).color(paint::QUEST));
                            ui.small(Goal::from_view(view, client.beacon_signal.is_some()).title());
                            objectives::progress(
                                ui,
                                "Blueprint fragments",
                                usize::from(view.fragments),
                                3,
                            );
                            ui.small(format!(
                                "{} sites located · {} deposits surveyed",
                                view.contacts.len(),
                                view.resource_contacts.len()
                            ));
                            if !view.contacts.is_empty() {
                                ui.collapsing("Known sites", |ui| {
                                    for site in &view.contacts {
                                        if let Some(definition) =
                                            config.expedition.sites.get(usize::from(site.id))
                                        {
                                            ui.small(format!(
                                                "{} · {}",
                                                if definition.kind == SiteKind::Pole
                                                    && site.remaining > 0
                                                {
                                                    "Emergency signal"
                                                } else {
                                                    definition.name.as_str()
                                                },
                                                if site.remaining == 0 {
                                                    "searched"
                                                } else {
                                                    "located"
                                                }
                                            ));
                                        }
                                    }
                                });
                            }
                        }
                    });
            })
        });
}

fn member_card(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    client: &InventoryClient,
    member: &Member,
) {
    let me = client.state.player == Some(member.id);
    let name = if me {
        "You".into()
    } else {
        format!("Crew member {}", member.id)
    };
    let location = if member.position.length_squared() <= SHIP_RADIUS.powi(2)
        && client.expedition_view().is_some()
    {
        "Main hull".into()
    } else {
        radar::bearing(member.position - client.position)
    };
    let telemetry = if me {
        client
            .expedition_view()
            .map(|v| CrewTelemetry::from_gear(&v.gear, &config.expedition))
            .or(member.telemetry)
    } else {
        member.telemetry
    };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.), egui::Sense::hover());
        radar::draw_marker(ui.painter(), rect.center(), radar::Kind::Crew, 1.1);
        ui.strong(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(location);
        });
    });
    if let Some(hp) = member.health {
        let fraction = f32::from(hp) / f32::from(config.rules.max_health.max(1));
        meter(
            ui,
            "HP",
            &format!("{hp}"),
            fraction,
            if fraction <= 0.25 {
                paint::DANGER
            } else {
                paint::GREEN
            },
        );
    }
    if let Some(telemetry) = telemetry {
        let low = telemetry.oxygen_seconds <= 30;
        meter(
            ui,
            "O₂",
            &format!(
                "{}:{:02}",
                telemetry.oxygen_seconds / 60,
                telemetry.oxygen_seconds % 60
            ),
            f32::from(telemetry.oxygen_percent) / 100.,
            if low { paint::DANGER } else { paint::ACCENT },
        );
        match telemetry.suit {
            SuitTelemetry::None => {
                ui.small("Suit · unequipped");
            }
            SuitTelemetry::Insulated => {
                ui.small("Suit · insulated");
            }
            SuitTelemetry::Powered(percent) => {
                meter(
                    ui,
                    "Suit",
                    &format!("{percent}%"),
                    f32::from(percent) / 100.,
                    if percent == 0 {
                        paint::DANGER
                    } else {
                        paint::QUEST
                    },
                );
            }
        }
        let warning = match (low, telemetry.exposed_to_cold, telemetry.suit) {
            (true, true, _) => Some("Low oxygen · dangerous cold"),
            (true, _, _) => Some("Low oxygen"),
            (_, true, _) => Some("Dangerous cold"),
            (_, _, SuitTelemetry::Powered(0)) => Some("Suit cell depleted"),
            _ => None,
        };
        if let Some(warning) = warning {
            ui.colored_label(paint::DANGER, warning);
        }
    }
}

fn meter(ui: &mut egui::Ui, label: &str, value: &str, fraction: f32, tint: Color32) {
    ui.horizontal(|ui| {
        ui.add_sized([26., 13.], egui::Label::new(RichText::new(label).size(11.)));
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2((ui.available_width() - 43.).max(25.), 4.),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 2, paint::INK);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                rect.min,
                egui::vec2(rect.width() * fraction.clamp(0., 1.), rect.height()),
            ),
            2,
            tint,
        );
        ui.small(value);
    });
}
