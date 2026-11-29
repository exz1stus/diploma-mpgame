//! In-world cargo strip and shared-container slots. Widgets return requests against confirmed views.
use super::slots::{cargo_slot, equip, tile};
use super::{
    presentation as paint,
    state::{DragStack, InventoryClient},
};
use crate::controls::{Action as KeyAction, GameplayBindings};
use bevy_egui::egui::{self, Align2, Color32, FontId};
use shared::inventory::survival::ExpeditionAction;
use shared::inventory::{
    BACKPACK, InventoryAction as Action, InventoryConfig,
    survival::{SUITS, TANKS},
};

pub(super) fn cargo_columns(width: f32, count: usize) -> usize {
    let size = paint::slot_size(width);
    let columns = (((width - 58.) / (size + paint::GAP)).floor() as usize)
        .saturating_sub(3)
        .max(1);
    if count <= columns {
        count
    } else {
        count.div_ceil(count.div_ceil(columns))
    }
    .max(1)
}

pub(super) fn draw(
    ctx: &egui::Context,
    config: &InventoryConfig,
    bindings: &GameplayBindings,
    client: &mut InventoryClient,
    nearby: &[u64],
) {
    let player = client
        .state
        .views
        .iter()
        .find(|view| Some(view.id) == client.state.player);
    let ready = player.is_some() && client.pending.is_none() && client.actions.is_empty();
    let mut action = None;
    let viewport = ctx.viewport_rect();
    let size = paint::slot_size(viewport.width());
    let count = player.map_or(usize::from(config.profiles["player"].slots), |p| {
        p.inventory.main_len()
    });
    let columns = cargo_columns(viewport.width(), count);
    let mut expanded = client.expanded;
    egui::Area::new("cargo_strip".into())
        .movable(false)
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0., -7.])
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(paint::GAP);
            if player.is_none() {
                ui.label("Synchronizing cargo…");
            }
            if let Some((source, slot)) = client.cursor()
                && let Some(stack) = slot.stack.as_ref()
                && !nearby.is_empty()
            {
                ui.horizontal_wrapped(|ui| {
                    for &other in nearby {
                        if ui
                            .add_enabled(
                                ready,
                                egui::Button::new(format!(
                                    "Give {} to player {other}",
                                    config
                                        .items
                                        .get(&stack.item)
                                        .map_or(&stack.item, |d| &d.display_name)
                                )),
                            )
                            .clicked()
                        {
                            action = Some(Action::TransferContainerItem {
                                source,
                                destination: shared::inventory::Destination::Auto(other),
                                quantity: stack.quantity.min(config.rules.max_quantity_per_command),
                            });
                        }
                    }
                });
            }

            let rows = if expanded { count.div_ceil(columns) } else { 1 };
            for row in (0..rows).rev() {
                ui.horizontal_top(|ui| {
                    for index in row * columns..((row + 1) * columns).min(count) {
                        if let Some(view) = player {
                            ui.add_enabled_ui(ready, |ui| {
                                cargo_slot(
                                    ui,
                                    client,
                                    config,
                                    bindings,
                                    view,
                                    index,
                                    size,
                                    &mut action,
                                    nearby,
                                )
                            });
                        } else {
                            tile(
                                ui,
                                config,
                                client,
                                None,
                                &(index + 1).to_string(),
                                false,
                                size,
                                "Waiting for inventory",
                            );
                        }
                    }
                    if row == 0 {
                        if count > columns
                            && paint::button(ui, if expanded { "−" } else { "+" }, true)
                        {
                            expanded = !expanded;
                        }
                        ui.add_space(3.);
                        if let Some(view) = player {
                            ui.add_enabled_ui(ready, |ui| {
                                equipment_slots(
                                    ui,
                                    config,
                                    bindings,
                                    client,
                                    view,
                                    size,
                                    &mut action,
                                )
                            });
                        } else {
                            for label in ["O₂", "Suit", "Pack"] {
                                tile(ui, config, client, None, label, false, size, "Equipment");
                            }
                        }
                    }
                });
            }
        });
    client.expanded = expanded;
    let Some(player) = player else {
        return;
    };
    let (cursor_ref, cursor) = client.cursor().expect("player view contains cursor");
    if player.inventory.backpack.is_some() && !client.backpack_collapsed {
        egui::Area::new("equipped_pack".into())
            .movable(false)
            .anchor(Align2::RIGHT_CENTER, [-12.0, 0.0])
            .show(ctx, |ui| {
                paint::card().show(ui, |ui| {
                    heading(ui, "BACKPACK");
                    ui.add_enabled_ui(ready, |ui| {
                        egui::Grid::new("pack_slots")
                            .spacing([4.0, 4.0])
                            .show(ui, |ui| {
                                for (n, index) in (player.inventory.main_len()
                                    ..player.inventory.slots.len())
                                    .enumerate()
                                {
                                    cargo_slot(
                                        ui,
                                        client,
                                        config,
                                        bindings,
                                        player,
                                        index,
                                        size,
                                        &mut action,
                                        nearby,
                                    );
                                    if n % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                });
            });
    }
    if let Some(chest) = client
        .state
        .views
        .iter()
        .find(|v| Some(v.id) == client.state.open_container)
    {
        egui::Window::new(
            config
                .profiles
                .get(&chest.inventory.profile)
                .map_or("Container", |p| p.display_name.as_str()),
        )
        .id(egui::Id::new("open_chest"))
        .default_pos(egui::pos2(
            viewport.width() * 0.54,
            viewport.height() * 0.32,
        ))
        .frame(paint::card())
        .max_height(viewport.height() * 0.42)
        .vscroll(true)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.add_enabled_ui(ready, |ui| {
                egui::Grid::new("chest_slots").show(ui, |ui| {
                    for i in 0..chest.inventory.slots.len() {
                        cargo_slot(
                            ui,
                            client,
                            config,
                            bindings,
                            chest,
                            i,
                            44.0,
                            &mut action,
                            nearby,
                        );
                        let cols = if chest.inventory.slots.len() <= 9 {
                            3
                        } else {
                            6
                        };
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
                if ui.button("Close").clicked() {
                    action = Some(Action::CloseContainer);
                }
            });
        });
    }
    // Render an in-flight pickup without changing the confirmed slot or accepting another move.
    let requested = action
        .as_ref()
        .or(client.actions.front())
        .or_else(|| client.pending.as_ref().map(|p| &p.command.action));
    let preview = cursor.stack.as_ref().map(|s| (s, s.quantity)).or_else(|| {
        let Action::ClickSlot {
            target,
            cursor_revision,
            split,
        } = requested?
        else {
            return None;
        };
        if cursor.revision != *cursor_revision {
            return None;
        }
        let stack = client.stack_at(*target)?;
        Some((
            stack,
            if *split {
                stack.quantity.div_ceil(2)
            } else {
                stack.quantity
            },
        ))
    });
    let preview = preview.or_else(|| {
        let drag = egui::DragAndDrop::payload::<DragStack>(ctx)?;
        Some((client.stack_at(drag.source)?, drag.quantity))
    });
    if let Some((stack, quantity)) = preview
        && let Some(pos) = ctx.pointer_hover_pos()
    {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            "cursor_cargo".into(),
        ));
        let size = egui::Vec2::splat(32.);
        let origin = pos + egui::vec2(17., 14.);
        let origin = origin.clamp(viewport.min, (viewport.max - size).max(viewport.min));
        let rect = egui::Rect::from_min_size(origin, size);
        let tint = config
            .items
            .get(&stack.item)
            .map_or(paint::ACCENT, |item| paint::color(item.fallback_rgba));
        paint::item_glyph(&painter, rect, &stack.item, tint);
        painter.text(
            rect.right_bottom(),
            Align2::RIGHT_BOTTOM,
            quantity,
            FontId::monospace(12.0),
            Color32::WHITE,
        );
        if ready
            && action.is_none()
            && cursor.stack.is_some()
            && !ctx.is_pointer_over_egui()
            && ctx.input(|i| i.pointer.primary_clicked())
        {
            action = Some(Action::DropItem {
                source: cursor_ref,
                quantity: stack.quantity,
                direction: bevy::math::Vec2::Y,
            });
        }
    }
    if let Some(action) = action {
        if let Action::ClickSlot { target, .. } = action {
            client.selected = Some(target);
        }
        client.enqueue(action);
    }
}

fn equipment_slots(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    bindings: &GameplayBindings,
    client: &InventoryClient,
    player: &shared::inventory::InventoryView,
    size: f32,
    action: &mut Option<Action>,
) {
    let Some((cursor_ref, cursor)) = client.cursor() else {
        return;
    };
    let gear = client.state.expedition.as_ref().map(|v| &v.gear);
    for (label, item, accepted) in [
        ("O₂", gear.map(|g| &g.tank), TANKS.as_slice()),
        ("Suit", gear.and_then(|g| g.suit.as_ref()), SUITS.as_slice()),
        ("Pack", player.inventory.backpack.as_ref(), &[BACKPACK][..]),
    ] {
        if gear.is_none() && label != "Pack" {
            tile(
                ui,
                config,
                client,
                None,
                label,
                false,
                size,
                "Available in survival expeditions",
            );
            continue;
        }
        let hint = if label != "O₂" && item.is_some() {
            "Click with an empty cursor to unequip"
        } else {
            "Click with matching equipment to equip"
        };
        let shortcut = match label {
            "O₂" => Some((KeyAction::SwapOxygen, "Swap with the fullest spare tank")),
            "Suit" => Some((KeyAction::RechargeSuit, "Recharge a depleted powered suit")),
            "Pack" if item.is_some() => Some((KeyAction::Backpack, "Toggle backpack slots")),
            _ => None,
        };
        let shortcut_hint = shortcut.and_then(|(action, description)| {
            bindings
                .label(action)
                .map(|key| format!("{hint}\n[{key}] {description}"))
        });
        let response = tile(
            ui,
            config,
            client,
            item,
            label,
            false,
            size,
            shortcut_hint.as_deref().unwrap_or(hint),
        );
        if response.hovered()
            && let Some(held) = cursor.stack.as_ref()
        {
            let compatible = accepted.contains(&held.item.as_str());
            ui.painter().rect_stroke(
                response.rect.shrink(1.),
                1,
                egui::Stroke::new(
                    2.,
                    if compatible {
                        paint::GREEN
                    } else {
                        paint::DANGER
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() {
            if let Some(held) = cursor
                .stack
                .as_ref()
                .filter(|s| accepted.contains(&s.item.as_str()))
            {
                *action = Some(equip(&held.item, cursor_ref));
            } else if label == "Suit" && cursor.stack.is_none() && item.is_some() {
                *action = Some(Action::Expedition(ExpeditionAction::RemoveSuit {
                    expected_revision: player.inventory.revision,
                }));
            } else if label == "Pack" && cursor.stack.is_none() && item.is_some() {
                *action = Some(Action::RemovePack {
                    expected_revision: player.inventory.revision,
                });
            }
        }
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .monospace()
            .size(13.0)
            .color(paint::MUTED),
    );
}
