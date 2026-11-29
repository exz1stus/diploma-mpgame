//! Actionable mission goals derived from confirmed expedition milestones.
use super::super::{
    expedition::available,
    presentation as paint,
    state::{InventoryClient, Station},
};
use bevy_egui::egui::{self, Align2, RichText};
use shared::inventory::{InventoryConfig, survival::*};

pub(super) const MISSION: &str = "Recover the distress beacon";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Goal {
    ScanOre,
    BuildTank,
    ScanMinerals,
    BuildInsulation,
    ScanWrecks,
    RecoverBlueprints,
    BuildT3,
    BuildCrystalSuit,
    ScanPolar,
    RecoverBeacon,
    RetrieveDroppedBeacon,
    ReturnBeacon,
    Complete,
}

impl Goal {
    pub(super) fn from_view(view: &ExpeditionView, dropped: bool) -> Self {
        if view.sos {
            Self::Complete
        } else if view.beacon_recovered {
            if dropped {
                Self::RetrieveDroppedBeacon
            } else {
                Self::ReturnBeacon
            }
        } else if view.polar_scan {
            Self::RecoverBeacon
        } else if view.scan == 0 {
            Self::ScanOre
        } else if !view.t2_built {
            Self::BuildTank
        } else if view.scan < 2 {
            Self::ScanMinerals
        } else if !view.insulated_suit_built {
            Self::BuildInsulation
        } else if view.scan < 3 {
            Self::ScanWrecks
        } else if view.fragments < 3 {
            Self::RecoverBlueprints
        } else if !view.t3_built {
            Self::BuildT3
        } else if !view.final_suit_built {
            Self::BuildCrystalSuit
        } else {
            Self::ScanPolar
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::ScanOre => "Scan for iron from the hull",
            Self::BuildTank => "Fabricate a T2 oxygen tank",
            Self::ScanMinerals => "Scan for quartz and sulfur",
            Self::BuildInsulation => "Fabricate an insulated suit",
            Self::ScanWrecks => "Scan for shipwrecks",
            Self::RecoverBlueprints => "Search wrecks for blueprints",
            Self::BuildT3 => "Fabricate a T3 oxygen tank",
            Self::BuildCrystalSuit => "Fabricate a powered crystal suit",
            Self::ScanPolar => "Scan for the polar module",
            Self::RecoverBeacon => "Recover the beacon at the module",
            Self::RetrieveDroppedBeacon => "Retrieve the dropped beacon",
            Self::ReturnBeacon => "Return and repair the beacon",
            Self::Complete => "SOS transmitted",
        }
    }

    fn product(self) -> Option<&'static str> {
        match self {
            Self::BuildTank => Some(TANKS[1]),
            Self::BuildInsulation => Some(SUITS[0]),
            Self::BuildT3 => Some(TANKS[2]),
            Self::BuildCrystalSuit => Some(SUITS[1]),
            Self::ReturnBeacon => Some(BEACON),
            _ => None,
        }
    }
}

pub(in crate::inventory) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    client: &InventoryClient,
) {
    let Some(view) = client.expedition_view() else {
        return;
    };
    if matches!(client.station, Some(Station::Radar | Station::Crew)) {
        return;
    }
    let screen = ctx.viewport_rect();
    let short = screen.height() < 515.;
    let needs_left_room = short
        && !client.backpack_collapsed
        && client
            .player_view()
            .is_some_and(|player| player.inventory.backpack.is_some());
    if needs_left_room && client.station.is_some() {
        return;
    }
    let goal = Goal::from_view(view, client.beacon_signal.is_some());
    let reserve = !view.sos
        && view.solar <= 20
        && view.fuel == 0
        && client.position.length_squared() <= SHIP_RADIUS.powi(2);
    egui::Area::new("mission_tracker".into())
        .movable(false)
        .interactable(false)
        .anchor(
            if needs_left_room {
                Align2::LEFT_TOP
            } else {
                Align2::RIGHT_TOP
            },
            if needs_left_room {
                [(screen.height() * 0.081).clamp(28., 40.) + 15., 76.]
            } else {
                [-8., 111.]
            },
        )
        .show(ctx, |ui| {
            paint::card().inner_margin(6).show(ui, |ui| {
                ui.set_width(if ctx.viewport_rect().width() < 700. {
                    183.
                } else {
                    210.
                });
                ui.spacing_mut().item_spacing.y = 3.;
                ui.horizontal(|ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(13.), egui::Sense::hover());
                    paint::item_glyph(ui.painter(), r, BEACON, paint::QUEST);
                    ui.label(
                        RichText::new(MISSION)
                            .monospace()
                            .size(10.)
                            .color(paint::QUEST),
                    );
                });
                if reserve {
                    ui.label(
                        RichText::new(if available(client, "coal") > 0 {
                            "Refuel the reserve generator"
                        } else {
                            "Collect coal for the generator"
                        })
                        .strong()
                        .color(paint::QUEST),
                    );
                } else {
                    ui.label(RichText::new(goal.title()).strong().color(
                        if goal == Goal::Complete {
                            paint::GREEN
                        } else {
                            paint::CREAM
                        },
                    ));
                    if goal == Goal::RecoverBlueprints {
                        progress(ui, "Blueprint fragments", usize::from(view.fragments), 3);
                    } else if let Some(recipe) = goal.product().and_then(|id| {
                        config
                            .expedition
                            .recipes
                            .iter()
                            .find(|recipe| recipe.product == id)
                    }) {
                        let mut materials = recipe
                            .ingredients
                            .iter()
                            .map(|(item, qty)| (item, *qty, available(client, item)));
                        let ready = materials
                            .clone()
                            .filter(|(_, qty, have)| *have >= u64::from(*qty))
                            .count();
                        let next = materials.find(|(_, qty, have)| *have < u64::from(*qty));
                        let label = next.map_or_else(
                            || "Materials ready".to_owned(),
                            |(id, qty, have)| {
                                let name = config.items.get(id).map_or(id.as_str(), |definition| {
                                    definition.display_name.as_str()
                                });
                                format!("{name} {have}/{qty}")
                            },
                        );
                        progress(ui, &label, ready, recipe.ingredients.len());
                    }
                }
            })
        });
}

pub(super) fn progress(ui: &mut egui::Ui, label: &str, complete: usize, total: usize) {
    ui.horizontal(|ui| {
        ui.small(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(format!("{complete}/{total}"));
        });
    });
    if total == 0 {
        return;
    }
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.), egui::Sense::hover());
    let width = rect.width() / total as f32;
    for i in 0..total {
        let start = rect.left_top() + egui::vec2(width * i as f32, 0.);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(start, egui::vec2((width - 2.).max(1.), 3.)),
            1,
            if i < complete {
                paint::QUEST
            } else {
                paint::BORDER.gamma_multiply(0.55)
            },
        );
    }
}
