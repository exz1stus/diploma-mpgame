//! Crew navigation over confirmed expedition and world data.
mod scope;

use super::{presentation as paint, state::InventoryClient};
use bevy::math::Vec2;
use bevy_egui::egui::{self, Color32, RichText};
use shared::{
    inventory::{InventoryAction, InventoryConfig, survival::*},
    world::{TILE_SIZE, TilePos},
};
use std::borrow::Cow;

const MIN_RANGE: f32 = 16. * TILE_SIZE;
const HULL_RANGE: f32 = 128. * TILE_SIZE;
const MAX_RANGE: f32 = 32_768. * TILE_SIZE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContactId {
    Hull,
    Pilot,
    Crew(u64),
    Site(u16),
    Resource(TilePos),
    Beacon,
    Rescue,
    Pin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Hull,
    Pilot,
    Crew,
    Resource,
    Depleted,
    Wreck,
    Unknown,
    Beacon,
    Rescue,
    Pin,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Hull => "Main ship",
            Self::Pilot => "You",
            Self::Crew => "Crew",
            Self::Resource => "Crater deposit",
            Self::Depleted => "Exhausted deposit",
            Self::Wreck => "Wreck",
            Self::Unknown => "Unidentified signal",
            Self::Beacon => "Beacon",
            Self::Rescue => "Rescue site",
            Self::Pin => "Personal waypoint",
        }
    }

    fn tint(self) -> Color32 {
        match self {
            Self::Hull => Color32::from_rgb(182, 231, 173),
            Self::Pilot => Color32::from_rgb(197, 255, 205),
            Self::Crew => Color32::from_rgb(128, 210, 207),
            Self::Resource => Color32::from_rgb(124, 205, 116),
            Self::Depleted => Color32::from_rgb(115, 137, 115),
            Self::Wreck => Color32::from_rgb(214, 183, 118),
            Self::Unknown => Color32::from_rgb(221, 154, 109),
            Self::Beacon => Color32::from_rgb(255, 164, 120),
            Self::Rescue => Color32::from_rgb(231, 160, 164),
            Self::Pin => paint::QUEST,
        }
    }
}

struct Contact<'a> {
    id: ContactId,
    kind: Kind,
    name: Cow<'a, str>,
    position: Vec2,
    status: &'static str,
}

struct Chart<'a> {
    config: &'a InventoryConfig,
    view: &'a ExpeditionView,
    player: Vec2,
    crew: &'a [(u64, Vec2)],
    beacon: Option<Vec2>,
    pin: Option<Vec2>,
}

impl<'a> Chart<'a> {
    fn resolve(&self, id: ContactId) -> Option<Contact<'a>> {
        let (kind, name, position, status) = match id {
            ContactId::Hull => (
                Kind::Hull,
                "Main spaceship".into(),
                Vec2::ZERO,
                "Home transponder",
            ),
            ContactId::Pilot => (
                Kind::Pilot,
                "Your position".into(),
                self.player,
                "Suit transponder",
            ),
            ContactId::Crew(id) => {
                let (_, p) = self.crew.iter().find(|(member, _)| *member == id)?;
                (
                    Kind::Crew,
                    format!("Crew member {id}").into(),
                    *p,
                    "Live crew transponder",
                )
            }
            ContactId::Site(id) => {
                let contact = self.view.contacts.iter().find(|contact| contact.id == id)?;
                let site = self.config.expedition.sites.get(usize::from(id))?;
                let (kind, name, status) = match (site.kind, contact.remaining) {
                    (SiteKind::Pole, 1..) => (
                        Kind::Unknown,
                        "Emergency signal",
                        "Scan verified · investigate on site",
                    ),
                    (_, 0) => (
                        Kind::Wreck,
                        site.name.as_str(),
                        "Survey complete · already searched",
                    ),
                    _ => (
                        Kind::Wreck,
                        site.name.as_str(),
                        "Discovered by ship radar · unsearched",
                    ),
                };
                (kind, name.into(), position(contact.position), status)
            }
            ContactId::Resource(anchor) => {
                let index = self
                    .view
                    .resource_contacts
                    .binary_search_by_key(&anchor, |contact| contact.anchor)
                    .ok()?;
                let resource = &self.view.resource_contacts[index];
                return self.deposit(resource);
            }
            ContactId::Rescue => (
                Kind::Rescue,
                "Last rescue".into(),
                position(self.view.gear.last_rescue?),
                "Recorded by your suit transponder",
            ),
            ContactId::Pin => (
                Kind::Pin,
                "Personal waypoint".into(),
                self.pin?,
                "Local navigation mark",
            ),
            ContactId::Beacon => {
                if !self.view.polar_scan || self.view.sos {
                    return None;
                }
                (
                    Kind::Beacon,
                    "Distress beacon".into(),
                    self.beacon?,
                    "Recovered signal · dropped cargo",
                )
            }
        };
        Some(Contact {
            id,
            kind,
            name,
            position,
            status,
        })
    }

    fn deposit(&self, contact: &ResourceContact) -> Option<Contact<'a>> {
        if self.view.scan < contact.resource.minimum_scan() {
            return None;
        }
        let name = match contact.resource {
            RadarResource::Iron => "Iron crater deposit",
            RadarResource::Cryo => "Cryo crater deposit",
        };
        let (kind, status) = if contact.depleted {
            (Kind::Depleted, "Surveyed deposit · exhausted")
        } else {
            (Kind::Resource, "Crew survey · resources detected")
        };
        Some(Contact {
            id: ContactId::Resource(contact.anchor),
            kind,
            name: name.into(),
            position: position(contact.position),
            status,
        })
    }

    fn contacts(&self) -> Vec<Contact<'a>> {
        let transponders = [ContactId::Hull, ContactId::Pilot]
            .into_iter()
            .chain(self.crew.iter().map(|(id, _)| ContactId::Crew(*id)));
        transponders
            .chain(self.view.contacts.iter().map(|c| ContactId::Site(c.id)))
            .chain([ContactId::Beacon, ContactId::Rescue, ContactId::Pin])
            .filter_map(|id| self.resolve(id))
            .chain(
                self.view
                    .resource_contacts
                    .iter()
                    .filter_map(|contact| self.deposit(contact)),
            )
            .collect()
    }
}

fn position([x, y]: [i32; 2]) -> Vec2 {
    Vec2::new(x as f32, y as f32)
}

#[derive(Default)]
pub(super) struct RadarState {
    pub(super) selected: Option<ContactId>,
    pub(super) waypoint: Option<ContactId>,
    pin: Option<Vec2>,
    center: Vec2,
    range: Option<f32>,
    expanded: bool,
    last_scan: Option<(u8, bool)>,
    confirmed_at: Option<f64>,
}

impl RadarState {
    fn fit(&mut self) {
        self.center = Vec2::ZERO;
        self.range = None;
    }

    fn zoom(&mut self, range: f32, factor: f32, anchor: Vec2) {
        let new = (range * factor).clamp(MIN_RANGE, MAX_RANGE);
        self.center = anchor + (self.center - anchor) * (new / range);
        self.center = self
            .center
            .clamp(Vec2::splat(-MAX_RANGE), Vec2::splat(MAX_RANGE));
        self.range = Some(new);
    }
}

fn tiles(distance: f32) -> u32 {
    (distance / TILE_SIZE).round() as u32
}

pub(super) fn azimuth(delta: Vec2) -> f32 {
    delta.x.atan2(delta.y).to_degrees().rem_euclid(360.)
}

pub(super) fn draw_marker(p: &egui::Painter, at: egui::Pos2, kind: Kind, scale: f32) {
    scope::marker(p, at, kind, scale);
}

pub(super) fn bearing(delta: Vec2) -> String {
    if delta.length_squared() < 1. {
        return "HERE · 0 tiles".into();
    }
    let angle = azimuth(delta);
    let sector = ((angle / 45.).round() as usize) % 8;
    let direction = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][sector];
    let distance = tiles(delta.length());
    let unit = if distance == 1 { "tile" } else { "tiles" };
    format!(
        "{direction} {:03}° · {distance} {unit}",
        (angle.round() as u16) % 360
    )
}

pub(super) fn hud<'a>(
    config: &'a InventoryConfig,
    client: &'a InventoryClient,
    crew: &'a [(u64, Vec2)],
) -> Option<(Cow<'a, str>, Vec2, Kind)> {
    let id = client.radar.waypoint?;
    let chart = Chart {
        config,
        view: client.state.expedition.as_deref()?,
        player: client.position,
        crew,
        beacon: client.beacon_signal,
        pin: client.radar.pin,
    };
    let contact = chart.resolve(id)?;
    Some((contact.name, contact.position, contact.kind))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScanStatus {
    Ready,
    Waiting,
    Away,
    Unpowered,
    LowBattery,
    Locked,
    Complete,
}

impl ScanStatus {
    fn get(view: &ExpeditionView, at_ship: bool, waiting: bool) -> Self {
        if waiting {
            Self::Waiting
        } else if view.sos || view.polar_scan {
            Self::Complete
        } else if !at_ship {
            Self::Away
        } else if !view.powered {
            Self::Unpowered
        } else if view.battery < RADAR_SCAN_COST {
            Self::LowBattery
        } else if view.scan >= view.scan_limit && !(view.final_suit_built && view.fragments == 3) {
            Self::Locked
        } else {
            Self::Ready
        }
    }

    fn label(self, view: &ExpeditionView) -> &'static str {
        match self {
            Self::Ready => "Ready at ship",
            Self::Waiting => "Awaiting scan confirmation…",
            Self::Away => "Return to ship to scan",
            Self::Unpowered => "Ship power offline",
            Self::LowBattery => "Insufficient battery",
            Self::Locked if view.scan == 1 => "Build the T2 oxygen tank to unlock the next scan",
            Self::Locked if view.scan == 2 => "Build the insulated suit to unlock the next scan",
            Self::Locked => "Build powered armor to unlock the polar scan",
            Self::Complete => "All scan stages complete",
        }
    }
}

pub(super) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    client: &mut InventoryClient,
    crew: &[(u64, Vec2)],
) {
    let Some(view) = client.state.expedition.as_deref() else {
        return;
    };
    let chart = Chart {
        config,
        view,
        player: client.position,
        crew,
        beacon: client.beacon_signal,
        pin: client.radar.pin,
    };
    let scan = InventoryAction::Expedition(ExpeditionAction::Scan);
    let is_scan = |action| matches!(action, &InventoryAction::Expedition(ExpeditionAction::Scan));
    let waiting = client.actions.iter().any(is_scan)
        || client
            .pending
            .as_ref()
            .is_some_and(|p| is_scan(&p.command.action));
    let status = ScanStatus::get(
        view,
        client.position.length_squared() <= SHIP_RADIUS.powi(2),
        waiting,
    );
    let available = client.epoch != 0 && client.pending.is_none() && client.actions.is_empty();
    let state = &mut client.radar;
    let now = ctx.input(|input| input.time);
    let revision = (view.scan, view.polar_scan);
    if state
        .last_scan
        .replace(revision)
        .is_some_and(|previous| previous != revision)
    {
        state.confirmed_at = Some(now);
    }
    let pulse = state
        .confirmed_at
        .map(|start| (now - start) as f32)
        .filter(|age| *age < 1.45);
    let contacts = chart.contacts();
    if state
        .selected
        .is_some_and(|id| !contacts.iter().any(|contact| contact.id == id))
    {
        state.selected = None;
    }
    let screen = ctx.viewport_rect();
    let rail = (screen.height() * 0.081).clamp(28., 40.);
    let rail_top = (screen.height() * 0.18).clamp(49., 96.);
    let left = rail + 15.;
    let available_width = screen.width() - left - 10.;
    let split = available_width >= 390. && (screen.height() < 620. || state.expanded);
    let max_width = if split {
        available_width.min(if state.expanded { 744. } else { 458. })
    } else {
        available_width.min(344.)
    };
    // Leave room for the day and life-support readouts if the radar extends beneath them.
    let top = if left + max_width > screen.width() - 232. {
        rail_top.max(106.)
    } else {
        rail_top
    };
    let available_height = screen.height() - top - if client.expanded { 112. } else { 62. };
    let instrument = if split {
        (max_width - 205.)
            .min(available_height - 76.)
            .clamp(94., 470.)
    } else {
        (max_width - 16.)
            .min(available_height - 200.)
            .clamp(90., 350.)
    };
    let panel_width = if split {
        max_width.min(instrument + 218.)
    } else {
        max_width
    };
    let touched_scan = egui::Area::new("crew_radar".into())
        .fixed_pos(egui::pos2(left, top))
        .movable(false)
        .show(ctx, |ui| {
            paint::card()
                .show(ui, |ui| {
                    ui.set_width(panel_width - 14.);
                    ui.spacing_mut().item_spacing = egui::vec2(5., 4.);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("CREW RADAR")
                                .monospace()
                                .strong()
                                .color(Kind::Pilot.tint()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if available_width >= 390.
                                && paint::button(
                                    ui,
                                    if state.expanded { "Compact" } else { "Expand" },
                                    true,
                                )
                            {
                                state.expanded = !state.expanded;
                            }
                        });
                    });
                    ui.separator();
                    let radar_face = |ui: &mut egui::Ui, state: &mut RadarState| {
                        let fitted = contacts.iter().fold(HULL_RANGE, |max, contact| {
                            max.max(contact.position.length() * 1.12)
                        });
                        let range = state.range.unwrap_or(fitted);
                        scope::show(
                            ui,
                            state,
                            &contacts,
                            scope::View {
                                diameter: instrument,
                                range,
                                time: now,
                                active: waiting,
                                pulse,
                            },
                        );
                        ui.horizontal(|ui| {
                            if paint::button(ui, "−", true) {
                                state.zoom(range, 1.5, state.center);
                            }
                            if paint::button(ui, "+", true) {
                                state.zoom(range, 1. / 1.5, state.center);
                            }
                            if paint::button(ui, "Hull", true) {
                                state.center = Vec2::ZERO;
                                state.range = Some(HULL_RANGE);
                                state.selected = Some(ContactId::Hull);
                            }
                            if paint::button(ui, "Me", true) {
                                state.center = chart.player;
                                state.range = Some(HULL_RANGE);
                                state.selected = Some(ContactId::Pilot);
                            }
                            if paint::button(ui, "Fit", true) {
                                state.fit();
                            }
                            ui.small("Right-click to pin");
                        });
                    };
                    if split {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| radar_face(ui, state));
                            ui.vertical(|ui| {
                                let width = (panel_width - instrument - 20.).max(160.);
                                ui.set_width(width);
                                ui.set_max_width(width);
                                controls(
                                    ui,
                                    state,
                                    &contacts,
                                    chart.player,
                                    view,
                                    status,
                                    available,
                                )
                            })
                            .inner
                        })
                        .inner
                    } else {
                        ui.vertical_centered(|ui| radar_face(ui, state));
                        controls(ui, state, &contacts, chart.player, view, status, available)
                    }
                })
                .inner
        })
        .inner;
    if touched_scan {
        client.enqueue(scan);
    }
}

fn controls(
    ui: &mut egui::Ui,
    state: &mut RadarState,
    contacts: &[Contact],
    player: Vec2,
    view: &ExpeditionView,
    status: ScanStatus,
    available: bool,
) -> bool {
    ui.set_min_width(160.);
    ui.horizontal_wrapped(|ui| {
        ui.small(format!("BATTERY  {}/100", view.battery));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(35., 7.), egui::Sense::hover());
        for cell in 0..5 {
            let pos = rect.left_top() + egui::vec2(7. * cell as f32, 0.);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(pos, egui::vec2(5., 7.)),
                1,
                if view.powered && view.battery > cell * 20 {
                    Kind::Resource.tint()
                } else {
                    paint::BORDER
                },
            );
        }
        ui.small(format!(
            "SCANS  {}/4",
            view.scan + u8::from(view.polar_scan)
        ));
    });
    let ready = status == ScanStatus::Ready;
    let tint = if ready || status == ScanStatus::Complete {
        paint::GREEN
    } else {
        paint::QUEST
    };
    ui.colored_label(tint, status.label(view));
    let scan = paint::button(
        ui,
        &format!("Scan region · {RADAR_SCAN_COST} power"),
        ready && available,
    );
    ui.separator();
    let selected = state
        .selected
        .and_then(|id| contacts.iter().find(|c| c.id == id));
    let before = state.selected;
    egui::ComboBox::from_id_salt("radar_contacts")
        .width(155.)
        .selected_text(selected.map_or("Select contact", |c| c.name.as_ref()))
        .show_ui(ui, |ui| {
            for contact in contacts {
                let label = if matches!(contact.kind, Kind::Resource | Kind::Depleted) {
                    format!(
                        "{} · {} tiles",
                        contact.name,
                        tiles(contact.position.distance(player))
                    )
                    .into()
                } else {
                    Cow::Borrowed(contact.name.as_ref())
                };
                ui.selectable_value(&mut state.selected, Some(contact.id), label.as_ref());
            }
        });
    if before != state.selected
        && let Some(contact) = contacts.iter().find(|c| Some(c.id) == state.selected)
    {
        state.center = contact.position;
        state.range = Some(HULL_RANGE);
    }
    if let Some(contact) = selected {
        ui.small(format!(
            "{} · {}",
            contact.kind.label(),
            bearing(contact.position - player)
        ));
        ui.small(contact.status);
    } else {
        ui.small("Click a marker or choose a contact.");
    }
    ui.horizontal_wrapped(|ui| {
        let active =
            selected.is_some_and(|c| c.id != ContactId::Pilot && Some(c.id) != state.waypoint);
        if paint::button(ui, "Set waypoint", active) {
            state.waypoint = state.selected;
        }
        if paint::button(ui, "Clear", state.waypoint.is_some()) {
            state.waypoint = None;
        }
    });
    let legend = ui
        .small_button("Marker legend")
        .on_hover_text("Drag to pan · Scroll to zoom · Right-click to place a waypoint");
    egui::Popup::menu(&legend).show(|ui| {
        for kind in [
            Kind::Hull,
            Kind::Pilot,
            Kind::Crew,
            Kind::Resource,
            Kind::Depleted,
            Kind::Wreck,
            Kind::Unknown,
            Kind::Beacon,
            Kind::Rescue,
            Kind::Pin,
        ] {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(13.), egui::Sense::hover());
                scope::marker(ui.painter(), rect.center(), kind, 0.8);
                ui.small(kind.label());
            });
        }
        ui.colored_label(paint::QUEST, "NAV · active waypoint");
    });
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_use_world_north_and_tiles() {
        assert_eq!(bearing(Vec2::Y * TILE_SIZE), "N 000° · 1 tile");
        assert_eq!(
            bearing(Vec2::new(TILE_SIZE, -TILE_SIZE)),
            "SE 135° · 1 tile"
        );
        assert_eq!(bearing(-Vec2::X * TILE_SIZE * 2.), "W 270° · 2 tiles");
    }

    #[test]
    fn zoom_keeps_world_coordinate_under_pointer_fixed() {
        let mut state = RadarState {
            center: Vec2::new(2000., 5000.),
            ..Default::default()
        };
        let anchor = state.center + Vec2::new(150., -200.);
        let before = (anchor - state.center) / HULL_RANGE;
        state.zoom(HULL_RANGE, 0.5, anchor);
        assert!(((anchor - state.center) / state.range.unwrap()).abs_diff_eq(before, 1e-5));
    }
}
