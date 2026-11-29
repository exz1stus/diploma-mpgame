use super::{
    presentation as paint,
    state::{DragStack, InventoryClient},
};
use bevy_egui::egui::{self, Align2, Color32, FontId};
use shared::inventory::{
    BACKPACK, Destination, InventoryAction as Action, InventoryConfig, InventoryView, ItemStack,
    SlotRef,
    survival::{BEACON, ExpeditionAction, OXYGEN_SECOND, SHIP_RADIUS, SUITS, TANKS, oxygen_drain},
};

fn charge(stack: &ItemStack, config: &InventoryConfig) -> Option<(u16, u16, &'static str)> {
    if TANKS.contains(&stack.item.as_str()) {
        Some((
            stack.charge / OXYGEN_SECOND,
            config.expedition.capacity(&stack.item) / OXYGEN_SECOND,
            "Oxygen (s)",
        ))
    } else if stack.item == SUITS[1] {
        Some((
            stack.charge,
            config.expedition.crystal_seconds,
            "Suit charge (s)",
        ))
    } else {
        None
    }
}

fn description(stack: &ItemStack, config: &InventoryConfig) -> String {
    if stack.item == BACKPACK {
        return "Extends carried storage by six slots. Cargo travels with the pack.".into();
    }
    if TANKS.contains(&stack.item.as_str()) {
        return "Supplies breathing oxygen outside the ship.".into();
    }
    if SUITS.contains(&stack.item.as_str()) {
        return "Protects the wearer from exposure.".into();
    }
    if let Some(effect) = config
        .items
        .get(&stack.item)
        .and_then(|d| d.consume.as_ref())
    {
        let shared::inventory::definitions::ConsumeEffect::Heal { amount } = effect;
        return format!("Restores {amount} health.");
    }
    config
        .items
        .get(&stack.item)
        .map(|item| item.description.as_str())
        .filter(|desc| !desc.is_empty())
        .unwrap_or("Expedition cargo.")
        .to_owned()
}

pub(super) fn tile(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    client: &InventoryClient,
    stack: Option<&ItemStack>,
    label: &str,
    selected: bool,
    size: f32,
    hint: &str,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click_and_drag());
    let tint = if selected || response.hovered() {
        paint::ACCENT
    } else {
        paint::BORDER
    };
    use super::atlas;
    let sprite = match (label, stack.is_none()) {
        ("O₂", true) => atlas::TANK_SOCKET,
        ("Suit", true) => atlas::SUIT_SOCKET,
        ("O₂" | "Suit" | "Pack", _) => atlas::EQUIPMENT,
        _ => atlas::CARGO,
    };
    let has_atlas = paint::slot_frame(ui.painter(), rect, tint, sprite);
    if stack.is_none() {
        let silhouette = match label {
            "O₂" if !has_atlas => Some(TANKS[0]),
            "Suit" if !has_atlas => Some(SUITS[0]),
            "Pack" => Some(BACKPACK),
            _ => None,
        };
        if let Some(id) = silhouette {
            paint::fallback_glyph(
                ui.painter(),
                rect.shrink(5.),
                id,
                paint::BORDER.gamma_multiply(0.75),
            );
        }
    }
    if let Some(item) = stack {
        let stripe = if item.item == BEACON
            || config
                .items
                .get(&item.item)
                .is_some_and(|d| d.mission_kind.is_some())
        {
            Some(paint::QUEST)
        } else if item.item == BACKPACK
            || TANKS.contains(&item.item.as_str())
            || SUITS.contains(&item.item.as_str())
        {
            Some(paint::ACCENT)
        } else {
            None
        };
        if let Some(tint) = stripe {
            ui.painter().line_segment(
                [
                    rect.left_center() + egui::vec2(2.0, -4.0),
                    rect.left_bottom() + egui::vec2(2.0, -5.0),
                ],
                egui::Stroke::new(2.0, tint),
            );
        }
        let definition = config.items.get(&item.item);
        paint::item_glyph(
            ui.painter(),
            rect.shrink(4.0),
            &item.item,
            definition.map_or(paint::CREAM, |d| paint::color(d.fallback_rgba)),
        );
        ui.painter().text(
            rect.right_bottom() - egui::vec2(3.0, 3.0),
            Align2::RIGHT_BOTTOM,
            item.quantity,
            FontId::monospace(11.0),
            Color32::WHITE,
        );
        if let Some((value, max, _)) = charge(item, config) {
            let track = egui::Rect::from_min_size(
                rect.left_bottom() + egui::vec2(2.0, -3.0),
                egui::vec2(rect.width() - 4.0, 2.0),
            );
            ui.painter().rect_filled(track, 0, paint::BORDER);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    track.min,
                    egui::vec2(
                        track.width() * f32::from(value) / f32::from(max.max(1)),
                        2.0,
                    ),
                ),
                0,
                paint::GREEN,
            );
        }
    }
    ui.painter().text(
        rect.left_top() + egui::vec2(3.0, 2.0),
        Align2::LEFT_TOP,
        label,
        FontId::monospace(9.0),
        paint::MUTED,
    );
    response
        .on_hover_cursor(if stack.is_some() {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::PointingHand
        })
        .on_hover_ui(|ui| {
            if let Some(item) = stack {
                item_details(ui, config, client, item);
            }
            ui.small(hint);
        })
}

fn item_details(
    ui: &mut egui::Ui,
    config: &InventoryConfig,
    client: &InventoryClient,
    item: &ItemStack,
) {
    let definition = config.items.get(&item.item);
    ui.strong(definition.map_or(&item.item, |d| &d.display_name));
    let category = super::expedition::category(&item.item, config);
    let max = definition.map_or(item.quantity, |d| d.max_stack);
    ui.small(format!("{category} · Stack {}/{max}", item.quantity));
    ui.label(description(item, config));
    if let Some((value, max, name)) = charge(item, config) {
        ui.label(format!("{name}  {value}/{max}"));
    }
    if let Some(tier) = TANKS.iter().position(|id| *id == item.item) {
        let cold_drain = oxygen_drain(&item.item, 0.0);
        let penalty = 100 - (100 * OXYGEN_SECOND / cold_drain);
        ui.label(format!(
            "Tier {} · Cold endurance penalty {penalty}%",
            tier + 1
        ));
        if let Some(view) = client.state.expedition.as_ref() {
            if view.powered && client.position.length() <= SHIP_RADIUS {
                ui.label("The powered hull refills the equipped tank.");
                ui.label(format!(
                    "Current charge lasts {} s in warmth or {} s in cold.",
                    item.charge / OXYGEN_SECOND,
                    item.charge / cold_drain
                ));
            } else {
                let temp = view.gear.temperature_celsius;
                let endurance = item.charge / oxygen_drain(&item.item, temp);
                ui.label(format!(
                    "Estimated endurance at {temp:.1} °C · {}m {:02}s",
                    endurance / 60,
                    endurance % 60
                ));
            }
        }
    } else if let Some(tier) = SUITS.iter().position(|id| *id == item.item) {
        ui.label(if tier == 0 {
            "Tier 1 · Insulates against cold. Extreme cold penetrates this suit."
        } else {
            "Tier 2 · Extreme-cold protection while powered. Load one cryo crystal when depleted."
        });
    } else if item.item == BEACON
        && let Some(player) = client
            .state
            .views
            .iter()
            .find(|v| Some(v.id) == client.state.player)
    {
        ui.colored_label(
            paint::QUEST,
            format!(
                "Requires {} of {} main inventory slots",
                player.inventory.beacon_footprint(),
                player.inventory.main_len()
            ),
        );
        ui.label("Bring to the powered ship workbench with repair materials to transmit SOS.");
    }
}

pub(super) fn equip(item: &str, source: SlotRef) -> Action {
    if item == BACKPACK {
        Action::EquipPack { source }
    } else {
        Action::Expedition(ExpeditionAction::Equip(source))
    }
}

pub(super) fn cargo_slot(
    ui: &mut egui::Ui,
    client: &InventoryClient,
    config: &InventoryConfig,
    bindings: &crate::controls::GameplayBindings,
    view: &InventoryView,
    index: usize,
    size: f32,
    action: &mut Option<Action>,
    nearby: &[u64],
) -> egui::Response {
    let slot = &view.inventory.slots[index];
    let owned = Some(view.id) == client.state.player;
    let source = SlotRef {
        inventory: view.id,
        slot: index as u16,
        expected_revision: slot.revision,
    };
    let cursor = client.cursor().unwrap();
    let stack = slot.stack.as_ref();
    let contextual = stack.filter(|_| owned).and_then(|s| {
        if s.item == BACKPACK
            || (client.state.expedition.is_some()
                && (TANKS.contains(&s.item.as_str()) || SUITS.contains(&s.item.as_str())))
        {
            Some(("Right-click to equip", equip(&s.item, source)))
        } else if s.item == "coal"
            && client.state.expedition.is_some()
            && client.position.length() <= SHIP_RADIUS
        {
            Some((
                "Right-click to feed one coal to the generator",
                Action::Expedition(ExpeditionAction::FuelFrom(source)),
            ))
        } else if s.item == "cryo_crystal"
            && client
                .state
                .expedition
                .as_ref()
                .and_then(|v| v.gear.suit.as_ref())
                .is_some_and(|s| s.item == SUITS[1] && s.charge == 0)
        {
            Some((
                "Right-click to charge equipped armor",
                Action::Expedition(ExpeditionAction::ChargeSuitFrom(source)),
            ))
        } else if config
            .items
            .get(&s.item)
            .is_some_and(|d| d.consume.is_some())
            && client
                .state
                .health
                .is_some_and(|hp| hp < config.rules.max_health)
        {
            Some(("Right-click to use", Action::ConsumeItem { source }))
        } else {
            None
        }
    });
    let reserved = view.inventory.cargo_reserved(index);
    let label = if reserved {
        "SOS".into()
    } else if index >= view.inventory.main_len() {
        format!("P{}", index - view.inventory.main_len() + 1)
    } else if owned && index < 10 {
        bindings
            .label(crate::controls::Action::Slot(index as u8))
            .unwrap_or_else(|| (index + 1).to_string())
    } else {
        (index + 1).to_string()
    };
    let hint = if reserved {
        "Reserved for distress beacon cargo"
    } else if let Some((hint, _)) = &contextual {
        *hint
    } else if cursor.1.stack.is_some() {
        "Click to place, merge or swap"
    } else {
        "Click to carry · Ctrl-click to split · Shift-click to transfer · Alt-click for amount"
    };
    let drop_hint = (owned && client.selected == Some(source) && stack.is_some())
        .then(|| bindings.label(crate::controls::Action::Drop))
        .flatten()
        .map(|key| format!("{hint}\n[{key}] Drop selected item"));
    let response = tile(
        ui,
        config,
        client,
        stack,
        &label,
        client.selected == Some(source),
        size,
        drop_hint.as_deref().unwrap_or(hint),
    );
    if let Some(held) = cursor.1.stack.as_ref()
        && response.hovered()
    {
        let valid = (!reserved || (owned && held.beacon_count() > 0))
            && !(held.item == BACKPACK && index >= view.inventory.main_len())
            && !stack.is_some_and(|s| {
                s.compatible(held)
                    && config
                        .items
                        .get(&s.item)
                        .is_some_and(|d| s.quantity >= d.max_stack)
            });
        ui.painter().rect_stroke(
            response.rect.shrink(1.),
            1,
            egui::Stroke::new(2., if valid { paint::GREEN } else { paint::DANGER }),
            egui::StrokeKind::Inside,
        );
    }
    if reserved {
        let rect = response.rect.shrink(6.0);
        ui.painter().line_segment(
            [rect.left_bottom(), rect.right_top()],
            egui::Stroke::new(1.5, paint::QUEST),
        );
        // Placing the held beacon in its own reservation converts one cell into its anchor.
        if owned
            && response.clicked()
            && cursor
                .1
                .stack
                .as_ref()
                .is_some_and(|s| s.beacon_count() > 0)
        {
            *action = Some(Action::ClickSlot {
                target: source,
                cursor_revision: cursor.1.revision,
                split: false,
            });
        }
        return response;
    }
    if response.secondary_clicked() {
        *action = contextual.map(|(_, a)| a);
    }
    if response.clicked() && !ui.input(|i| i.modifiers.alt) {
        let modifiers = ui.input(|i| i.modifiers);
        if modifiers.shift {
            if let Some(stack) = stack {
                let quantity = stack.quantity.min(config.rules.max_quantity_per_command);
                let dest = if owned {
                    client.state.open_container
                } else {
                    client.state.player
                };
                *action = if let Some(dest) = dest {
                    Some(Action::TransferContainerItem {
                        source,
                        destination: Destination::Auto(dest),
                        quantity,
                    })
                } else if owned && view.inventory.backpack.is_some() {
                    Some(Action::TransferPackSection { source, quantity })
                } else {
                    None
                };
            }
        } else if cursor.1.stack.is_some() || stack.is_some() {
            *action = Some(Action::ClickSlot {
                target: source,
                cursor_revision: cursor.1.revision,
                split: modifiers.ctrl,
            });
        }
    }
    if let Some(stack) = stack {
        let quantity = if client.selected == Some(source) {
            client.quantity.max(1)
        } else {
            stack.quantity
        };
        // A precise transfer amount is local UI state, valid only for this revision.
        let id = ui
            .id()
            .with(("cargo_amount", client.epoch, view.id, index, slot.revision));
        let max = stack.quantity.min(config.rules.max_quantity_per_command);
        let mut quantity = ui
            .data(|d| d.get_temp::<u32>(id))
            .unwrap_or(quantity)
            .clamp(1, max);
        let open = cursor.1.stack.is_none() && response.clicked() && ui.input(|i| i.modifiers.alt);
        egui::Popup::from_response(&response)
            .id(id.with("popup"))
            .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.monospace("TRANSFER AMOUNT");
                ui.add(egui::Slider::new(&mut quantity, 1..=max).integer());
                if ui.small_button("Half").clicked() {
                    quantity = max.div_ceil(2);
                }
                ui.small("Drag this amount to another slot.");
                if owned && paint::button(ui, "Drop amount", true) {
                    *action = Some(Action::DropItem {
                        source,
                        quantity,
                        direction: bevy::math::Vec2::Y,
                    });
                    ui.close();
                }
                if let Some(id) = if owned {
                    client.state.open_container
                } else {
                    client.state.player
                } && paint::button(ui, "Transfer amount", true)
                {
                    *action = Some(Action::TransferContainerItem {
                        source,
                        quantity,
                        destination: Destination::Auto(id),
                    });
                    ui.close();
                }
                if owned {
                    for &recipient in nearby {
                        if paint::button(ui, &format!("Give to player {recipient}"), true) {
                            *action = Some(Action::TransferContainerItem {
                                source,
                                destination: Destination::Auto(recipient),
                                quantity,
                            });
                            ui.close();
                        }
                    }
                }
                ui.data_mut(|d| d.insert_temp(id, quantity));
            });
        response.dnd_set_drag_payload(DragStack {
            source,
            quantity: quantity
                .min(stack.quantity)
                .min(config.rules.max_quantity_per_command),
        });
    }
    if let Some(drag) = response.dnd_release_payload::<DragStack>()
        && drag.source != source
    {
        *action = Some(Action::TransferContainerItem {
            source: drag.source,
            destination: Destination::Slot(source),
            quantity: drag.quantity,
        });
    }
    response
}
