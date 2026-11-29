//! Persistent survival alerts and deduplicated, timed expedition notifications.
use super::super::{bar, presentation as paint, state::InventoryClient};
use crate::controls::{Action, GameplayBindings};
use bevy_egui::egui::{self, Align2, Color32, RichText};
use shared::inventory::{InventoryConfig, survival::*};
use std::collections::VecDeque;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Milestones {
    gear: [bool; 4],
    scan: u8,
    fragments: u8,
    polar: bool,
    beacon: bool,
    sos: bool,
}

impl From<&ExpeditionView> for Milestones {
    fn from(view: &ExpeditionView) -> Self {
        Self {
            gear: [
                view.t2_built,
                view.insulated_suit_built,
                view.t3_built,
                view.final_suit_built,
            ],
            scan: view.scan,
            fragments: view.fragments,
            polar: view.polar_scan,
            beacon: view.beacon_recovered,
            sos: view.sos,
        }
    }
}

#[derive(Default)]
pub(in crate::inventory) struct NoticeState {
    previous: Option<Milestones>,
    recent: VecDeque<(f64, &'static str, &'static str)>,
}

impl NoticeState {
    fn update(&mut self, now: f64, view: Option<&ExpeditionView>) {
        while self
            .recent
            .front()
            .is_some_and(|(until, _, _)| *until <= now)
        {
            self.recent.pop_front();
        }
        let Some(current) = view.map(Milestones::from) else {
            return;
        };
        let Some(previous) = self.previous.replace(current) else {
            return;
        };
        for (triggered, id, text) in [
            (
                current.scan > previous.scan,
                "radar",
                "Radar survey updated",
            ),
            (
                current.fragments > previous.fragments,
                "blueprint",
                "Blueprint fragment recovered",
            ),
            (
                current.gear[0] && !previous.gear[0],
                TANKS[1],
                "T2 oxygen equipment fabricated",
            ),
            (
                current.gear[1] && !previous.gear[1],
                SUITS[0],
                "Thermal protection fabricated",
            ),
            (
                current.gear[2] && !previous.gear[2],
                TANKS[2],
                "T3 oxygen equipment fabricated",
            ),
            (
                current.gear[3] && !previous.gear[3],
                SUITS[1],
                "Powered thermal armor fabricated",
            ),
            (
                current.polar && !previous.polar,
                "radar",
                "Polar signal located",
            ),
            (
                current.beacon && !previous.beacon,
                BEACON,
                "Distress beacon recovered",
            ),
            (current.sos && !previous.sos, BEACON, "SOS transmitted"),
        ] {
            if triggered {
                self.recent.push_back((now + 6., id, text));
                if self.recent.len() > 3 {
                    self.recent.pop_front();
                }
            }
        }
    }
}

pub(in crate::inventory) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    bindings: &GameplayBindings,
    client: &mut InventoryClient,
) {
    let now = ctx.input(|i| i.time);
    let view = client.state.expedition.as_deref();
    client.notices.update(now, view);
    let mut alerts = Vec::new();
    if let Some(view) = view
        && !view.sos
    {
        let gear = &view.gear;
        if gear.tank.charge / oxygen_drain(&gear.tank.item, gear.temperature_celsius) <= 30 {
            alerts.push((
                TANKS[0],
                "Low oxygen · swap tanks or return to hull",
                paint::DANGER,
            ));
        }
        if gear.thermal_risk() != ThermalRisk::Safe {
            alerts.push((SUITS[0], "Dangerous cold · seek shelter", paint::DANGER));
        }
        if gear
            .suit
            .as_ref()
            .is_some_and(|suit| suit.item == SUITS[1] && suit.charge == 0)
        {
            alerts.push((
                "cryo_crystal",
                "Suit cell depleted · load a cryo crystal",
                paint::QUEST,
            ));
        }
        if view.solar <= 20 {
            if view.fuel == 0 {
                alerts.push((
                    "generator",
                    "Reserve generator needs coal",
                    if view.solar == 0 {
                        paint::DANGER
                    } else {
                        paint::QUEST
                    },
                ));
            } else if view.solar > 0 {
                alerts.push((
                    "generator",
                    "Solar power low · reserve generator active",
                    paint::QUEST,
                ));
            }
        }
    }
    let prompt = client
        .prompt
        .filter(|_| client.station.is_none())
        .and_then(|prompt| {
            bindings
                .label(Action::Interact)
                .map(|key| format!("[{key}]  {}", prompt.label()))
        });
    let screen = ctx.viewport_rect();
    let count = client
        .player_view()
        .map_or(usize::from(config.profiles["player"].slots), |view| {
            view.inventory.main_len()
        });
    let rows = if client.expanded {
        count.div_ceil(bar::cargo_columns(screen.width(), count))
    } else {
        1
    };
    let offset = rows.max(1) as f32 * (paint::slot_size(screen.width()) + paint::GAP)
        + 18.
        + if client
            .cursor()
            .is_some_and(|(_, slot)| slot.stack.is_some())
        {
            27.
        } else {
            0.
        };
    if alerts.is_empty()
        && client.notices.recent.is_empty()
        && client.error.is_none()
        && prompt.is_none()
    {
        return;
    }
    egui::Area::new("survival_notices".into())
        .interactable(false)
        .movable(false)
        .anchor(
            if client.station.is_some() {
                Align2::RIGHT_BOTTOM
            } else {
                Align2::LEFT_BOTTOM
            },
            [if client.station.is_some() { -9. } else { 9. }, -offset],
        )
        .show(ctx, |ui| {
            ui.set_max_width((screen.width() - 24.).min(296.));
            for (icon, text, accent) in alerts {
                strip(ui, Some(icon), text, accent);
            }
            if let Some(error) = client.error.as_deref() {
                strip(ui, Some("lock"), error, paint::QUEST);
            }
            if let Some((_, icon, text)) = client.notices.recent.back() {
                strip(ui, Some(icon), text, paint::GREEN);
            }
            if let Some(prompt) = prompt.as_deref() {
                strip(ui, None, prompt, paint::CREAM);
            }
        });
}

fn strip(ui: &mut egui::Ui, icon: Option<&str>, message: &str, accent: Color32) {
    paint::card()
        .inner_margin(4)
        .stroke(egui::Stroke::new(1., accent.gamma_multiply(0.50)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(icon) = icon {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(13.), egui::Sense::hover());
                    paint::item_glyph(ui.painter(), rect, icon, accent);
                }
                ui.add(egui::Label::new(RichText::new(message).size(11.).color(accent)).wrap());
            })
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn information_expires_and_repeated_snapshots_do_not_enqueue_it_again() {
        let mut state = NoticeState {
            previous: Some(Milestones {
                fragments: 2,
                ..Default::default()
            }),
            ..Default::default()
        };
        let config = InventoryConfig::load().unwrap();
        let view = ExpeditionView {
            catalog: config.expedition.signature,
            gear: LifeSupport::new(&config.expedition, 18.),
            solar: 60,
            fuel: 1,
            battery: 100,
            powered: true,
            scan: 3,
            fragments: 3,
            scan_limit: 3,
            sos: false,
            t2_built: true,
            insulated_suit_built: true,
            t3_built: false,
            beacon_recovered: false,
            polar_scan: false,
            final_suit_built: false,
            contacts: vec![],
            resource_contacts: Default::default(),
        };
        state.update(4., Some(&view));
        let previous = state.recent.clone();
        assert!(
            previous
                .iter()
                .any(|(_, _, text)| *text == "Blueprint fragment recovered")
        );
        state.update(7., Some(&view));
        assert_eq!(state.recent, previous);
        state.update(11., Some(&view));
        assert!(state.recent.is_empty());
    }
}
