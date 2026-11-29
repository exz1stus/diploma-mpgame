//! Validate an inventory action and stage its complete transaction before committing.

use super::{
    InventoryService, Result,
    access::{actor, lookup, position, public_inventory, within},
    locks::{LockKey, Reservations},
    sessions::Session,
    transactions::{GroundChange, Plan},
};
use crate::net::entity::reserve_network_ids;
use bevy::prelude::*;
use bevy_renet::renet::ClientId;
use shared::{
    components::Health,
    inventory::{
        BACKPACK, CURSOR_SLOT, Destination, GroundItem, InventoryAction, InventoryError as Error,
        InventoryOutcome as Outcome, ItemStack, PACK_SLOTS, definitions::ConsumeEffect,
    },
};

impl InventoryService {
    pub(super) fn apply(
        &mut self,
        world: &mut World,
        client: ClientId,
        session: &mut Session,
        action: &InventoryAction,
    ) -> Result<Outcome> {
        match action {
            InventoryAction::Refresh => return Ok(Outcome::default()),

            InventoryAction::CloseContainer => {
                session.open = None;
                return Ok(Outcome::default());
            }

            InventoryAction::OpenContainer { container } => {
                let (_, _, origin) = actor(world, client, session)?;
                public_inventory(world, *container, origin, self.config.rules.container_range)?;

                session.open = Some(*container);
                return Ok(Outcome::default());
            }

            _ => {}
        }

        let (actor_id, actor_entity, origin) = actor(world, client, session)?;
        let mut plan = Plan::default();

        match action {
            InventoryAction::CollectItem {
                ground,
                expected_revision,
                quantity,
            } => {
                self.check_quantity(*quantity)?;

                let entity = lookup(world, *ground)?;
                within(
                    origin,
                    position(world, entity)?,
                    self.config.rules.pickup_range,
                )?;

                let mut item = world
                    .get::<GroundItem>(entity)
                    .cloned()
                    .ok_or(Error::NotFound)?;

                if item.revision != *expected_revision {
                    return Err(Error::StaleSlot);
                }

                if *quantity > item.stack.quantity {
                    return Err(Error::InvalidQuantity);
                }

                let moved = ItemStack {
                    quantity: *quantity,
                    ..item.stack.clone()
                };

                plan.put(world, &self.config, Destination::Auto(actor_id), moved)?;

                item.stack.quantity -= *quantity;

                if item.stack.quantity == 0 {
                    plan.ground = Some(GroundChange::Remove(entity));
                } else {
                    item.revision = item.revision.checked_add(1).ok_or(Error::Overflow)?;

                    plan.ground = Some(GroundChange::Replace(entity, item));
                }

                plan.keys.insert(LockKey::Ground(*ground));
                plan.outcome.moved_quantity = *quantity;
            }

            InventoryAction::DropItem {
                source,
                quantity,
                direction,
            } => {
                self.check_quantity(*quantity)?;

                if source.inventory != actor_id {
                    return Err(Error::AccessDenied);
                }

                if !direction.is_finite() {
                    return Err(Error::InvalidDirection);
                }

                let direction = direction.try_normalize().ok_or(Error::InvalidDirection)?;

                let stack = plan.take(world, *source, *quantity)?;
                let location = origin + direction * self.config.rules.drop_distance;

                if !location.is_finite() {
                    return Err(Error::InvalidDirection);
                }

                // Reserve the ID before changing live inventory.
                let id = reserve_network_ids(world, 1)?[0];

                plan.spawn
                    .push((id, location, GroundItem { revision: 0, stack }));

                plan.outcome.moved_quantity = *quantity;
            }

            InventoryAction::TransferContainerItem {
                source,
                destination,
                quantity,
            } => {
                self.check_quantity(*quantity)?;
                self.check_source(world, session, actor_id, origin, *source)?;
                self.check_destination(world, session, actor_id, origin, *source, *destination)?;

                if let Destination::Slot(target) = destination {
                    if source.inventory == target.inventory && source.slot == target.slot {
                        return Err(Error::AccessDenied);
                    }
                } else if destination.inventory() == source.inventory
                    && !(source.inventory == actor_id && source.slot == CURSOR_SLOT)
                {
                    return Err(Error::AccessDenied);
                }

                let stack = plan.take(world, *source, *quantity)?;
                plan.put(world, &self.config, *destination, stack)?;
                plan.outcome.moved_quantity = *quantity;
            }

            InventoryAction::ClickSlot {
                target,
                cursor_revision,
                split,
            } => {
                self.check_source(world, session, actor_id, origin, *target)?;
                if target.slot == CURSOR_SLOT {
                    return Err(Error::AccessDenied);
                }
                let inventory = plan.inventory(world, target.inventory)?;
                let slot = inventory.slot(target.slot).ok_or(Error::NotFound)?;
                if slot.revision != target.expected_revision {
                    return Err(Error::StaleSlot);
                }
                let clicked = slot.stack.clone();
                let cursor = &mut plan.inventory(world, actor_id)?.cursor;
                if cursor.revision != *cursor_revision {
                    return Err(Error::StaleSlot);
                }
                let held = cursor.stack.take();
                let next = match held {
                    None => {
                        let stack = clicked.ok_or(Error::NotFound)?;
                        let quantity = if *split {
                            stack.quantity.div_ceil(2)
                        } else {
                            stack.quantity
                        };
                        self.check_quantity(quantity)?;
                        plan.outcome.moved_quantity = quantity;
                        Some(plan.take(world, *target, quantity)?)
                    }
                    Some(mut held) => {
                        self.check_quantity(held.quantity)?;
                        let mut displaced = None;
                        let quantity = match clicked {
                            Some(other) if held.compatible(&other) => {
                                let max = self
                                    .config
                                    .items
                                    .get(&held.item)
                                    .ok_or(Error::InvalidItem)?
                                    .max_stack;
                                held.quantity.min(max.saturating_sub(other.quantity))
                            }
                            Some(other) => {
                                self.check_quantity(other.quantity)?;
                                displaced = Some(plan.take(world, *target, other.quantity)?);
                                held.quantity
                            }
                            None => held.quantity,
                        };
                        if quantity == 0 {
                            return Err(Error::InventoryFull);
                        }
                        plan.put(
                            world,
                            &self.config,
                            Destination::Slot(*target),
                            ItemStack {
                                quantity,
                                ..held.clone()
                            },
                        )?;
                        held.quantity -= quantity;
                        plan.outcome.moved_quantity = quantity;
                        if held.quantity > 0 {
                            Some(held)
                        } else {
                            displaced
                        }
                    }
                };
                plan.inventory(world, actor_id)?.cursor.stack = next;
                plan.keys.insert(LockKey::Slot(actor_id, CURSOR_SLOT));
            }
            InventoryAction::EquipPack { source } => {
                if source.inventory != actor_id {
                    return Err(Error::AccessDenied);
                }
                let mut pack = plan.take(world, *source, 1)?;
                let inventory = plan.inventory(world, actor_id)?;
                if pack.item != BACKPACK {
                    return Err(Error::InvalidItem);
                }
                let revision = inventory.revision.checked_add(1).ok_or(Error::Overflow)?;
                if pack.contents.is_empty() {
                    pack.contents.resize_with(PACK_SLOTS, Default::default);
                }
                if pack.contents.len() != PACK_SLOTS {
                    return Err(Error::InvalidItem);
                }
                for slot in &mut pack.contents {
                    slot.revision = revision;
                }
                let previous = inventory.remove_pack();
                inventory.slots.append(&mut pack.contents);
                inventory.backpack = Some(pack);
                if let Some(previous) = previous {
                    if source.slot == CURSOR_SLOT {
                        inventory.cursor.stack = Some(previous);
                    } else {
                        plan.put(world, &self.config, Destination::Slot(*source), previous)?;
                    }
                }
            }
            InventoryAction::RemovePack { expected_revision } => {
                let inventory = plan.inventory(world, actor_id)?;
                if inventory.revision != *expected_revision {
                    return Err(Error::StaleSlot);
                }
                if inventory.cursor.stack.is_some() {
                    return Err(Error::InventoryFull);
                }
                inventory.cursor.stack = Some(inventory.remove_pack().ok_or(Error::NotFound)?);
                plan.keys.insert(LockKey::Slot(actor_id, CURSOR_SLOT));
            }
            InventoryAction::TransferPackSection { source, quantity } => {
                if source.inventory != actor_id || source.slot == CURSOR_SLOT {
                    return Err(Error::AccessDenied);
                }
                self.check_quantity(*quantity)?;
                let inventory = plan.inventory(world, actor_id)?;
                if inventory.backpack.is_none() {
                    return Err(Error::NotFound);
                }
                let main = inventory.main_len();
                let range = if usize::from(source.slot) < main {
                    main..inventory.slots.len()
                } else {
                    0..main
                };
                let stack = plan.take(world, *source, *quantity)?;
                plan.put_in_range(
                    world,
                    &self.config,
                    Destination::Auto(actor_id),
                    stack,
                    range,
                )?;
                plan.outcome.moved_quantity = *quantity;
            }
            InventoryAction::ConsumeItem { source } => {
                if source.inventory != actor_id {
                    return Err(Error::AccessDenied);
                }

                let stack = plan.take(world, *source, 1)?;

                let definition = self
                    .config
                    .items
                    .get(&stack.item)
                    .ok_or(Error::InvalidItem)?;

                let health = world
                    .get::<Health>(actor_entity)
                    .ok_or(Error::CannotConsume)?
                    .0;

                let new_health = match definition.consume.as_ref() {
                    Some(ConsumeEffect::Heal { amount }) => {
                        if health >= self.config.rules.max_health {
                            return Err(Error::CannotConsume);
                        }

                        u32::from(health)
                            .checked_add(u32::from(*amount))
                            .ok_or(Error::Overflow)?
                            .min(u32::from(self.config.rules.max_health))
                            as u16
                    }

                    None => return Err(Error::CannotConsume),
                };

                plan.health = Some((actor_entity, new_health));
                plan.keys.insert(LockKey::Health(actor_id));
                plan.outcome.healed = new_health - health;
                plan.outcome.moved_quantity = 1;
            }

            InventoryAction::MineObject { anchor } => {
                super::mining::mine(world, &self.config, &mut plan, actor_id, origin, *anchor)?;
            }
            InventoryAction::Expedition(action) => {
                self.expedition_action(world, &mut plan, actor_id, actor_entity, origin, *action)?
            }
            _ => unreachable!("nonmutating actions returned above"),
        }

        plan.finish()?;

        // This entire method runs in an exclusive World system.
        // No other inventory transaction can interleave between plan and commit.
        let _reservation = Reservations::acquire(&mut self.locks, &plan.keys)?;
        let outcome = plan.outcome;
        plan.commit(world);

        Ok(outcome)
    }
}
