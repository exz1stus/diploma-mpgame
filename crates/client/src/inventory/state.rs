//! Confirmed client views, pending command identity, selection, and drag references.

use bevy::prelude::Resource;
use shared::inventory::{
    Destination, InventoryAction, InventoryCommand, InventoryError, InventoryPacket,
    InventoryState, ItemStack, SlotRef,
};
use std::collections::VecDeque;

pub(super) struct Pending {
    pub(super) command: InventoryCommand,
    pub(super) last_sent: f64,
}

#[derive(Resource, Default)]
pub(crate) struct InventoryClient {
    pub(super) epoch: u64,
    pub(super) serial: u64,
    pub(super) counter: u64,

    pub(super) expanded: bool,
    pub(super) backpack_collapsed: bool,
    pub(super) stow_cursor: bool,
    pub(super) station: Option<Station>,
    pub(super) recipe: Option<usize>,
    pub(super) prompt: Option<Prompt>,
    pub(super) position: bevy::math::Vec2,
    pub(super) radar: super::radar::RadarState,
    pub(super) notices: super::hud::notices::NoticeState,
    pub(super) beacon_signal: Option<bevy::math::Vec2>,
    pub escape_consumed: bool,
    pub(crate) keyboard_captured: bool,

    pub(super) state: InventoryState,
    pub(super) pending: Option<Pending>,
    pub(super) actions: VecDeque<InventoryAction>,
    pub(super) selected: Option<SlotRef>,
    pub(super) quantity: u32,
    pub(super) error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Station {
    Oxygen,
    Thermal,
    Mission,
    Generator,
    Radar,
    Crew,
}

impl Station {
    pub(super) fn is_crafting(self) -> bool {
        matches!(self, Self::Oxygen | Self::Thermal | Self::Mission)
    }

    pub(super) fn requires_ship(self) -> bool {
        self.is_crafting() || self == Self::Generator
    }
}

#[derive(Clone, Copy)]
pub(super) enum Prompt {
    Mine,
    Collect,
    OpenStorage,
    SearchWreck,
    Workbench,
    Generator,
}

impl Prompt {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Mine => "Collect resources",
            Self::Collect => "Pick up cargo",
            Self::OpenStorage => "Open storage",
            Self::SearchWreck => "Search wreck",
            Self::Workbench => "Use workbench",
            Self::Generator => "Use reserve generator",
        }
    }
}

impl InventoryClient {
    pub(crate) fn receive_catalog(&mut self, mut packet: InventoryPacket, signature: u64) {
        let mismatched = packet
            .state
            .expedition
            .as_ref()
            .is_some_and(|v| v.catalog != signature);
        if mismatched {
            packet.state.expedition = None;
        }
        self.receive(packet);
        if mismatched {
            self.error=Some("Your expedition catalog differs from the server. Use the same expedition.ron and reconnect.".into());
        }
    }

    pub fn receive(&mut self, packet: InventoryPacket) {
        if self.epoch == 0 {
            self.epoch = packet.epoch;
        }

        // Reset this resource on reconnect, rather than accepting a late epoch.
        if packet.epoch != self.epoch {
            return;
        }

        if packet.serial > self.serial {
            self.serial = packet.serial;
            self.state = packet.state;
            if self
                .selected
                .and_then(|source| self.slot_at(source))
                .is_none()
            {
                self.selected = None;
            }
        }

        if let Some(receipt) = packet.receipt {
            let matches_pending = self
                .pending
                .as_ref()
                .is_some_and(|pending| pending.command.counter == receipt.counter);

            if matches_pending {
                self.pending = None;
                if let Some((source, stack)) = self
                    .cursor()
                    .and_then(|(r, s)| Some((r, s.stack.as_ref()?.quantity)))
                {
                    self.selected = Some(source);
                    self.quantity = stack;
                } else if self
                    .selected
                    .and_then(|source| self.slot_at(source))
                    .is_none()
                {
                    self.selected = None;
                }

                self.error = receipt
                    .result
                    .err()
                    .map(|error| error_message(error).into());
            }
        }
    }

    pub(super) fn enqueue(&mut self, action: InventoryAction) {
        if self.epoch != 0 && self.pending.is_none() && self.actions.is_empty() {
            self.actions.push_back(action);
            self.error = None;
        }
    }

    pub(crate) fn expedition_view(&self) -> Option<&shared::inventory::survival::ExpeditionView> {
        self.state.expedition.as_deref()
    }

    pub(super) fn player_view(&self) -> Option<&shared::inventory::InventoryView> {
        self.state
            .views
            .iter()
            .find(|view| Some(view.id) == self.state.player)
    }

    pub(super) fn cursor(&self) -> Option<(SlotRef, &shared::inventory::InventorySlot)> {
        let owner = self.player_view()?;
        let slot = &owner.inventory.cursor;
        Some((
            SlotRef {
                inventory: owner.id,
                slot: shared::inventory::CURSOR_SLOT,
                expected_revision: slot.revision,
            },
            slot,
        ))
    }

    pub(super) fn gift_action(&self, recipient: u64, limit: u32) -> Option<InventoryAction> {
        let (source, slot) = self.cursor()?;
        Some(InventoryAction::TransferContainerItem {
            source,
            destination: Destination::Auto(recipient),
            quantity: slot.stack.as_ref()?.quantity.min(limit),
        })
    }

    pub(super) fn selected_stack(&self) -> Option<(SlotRef, &ItemStack)> {
        let selected = self.selected?;
        Some((selected, self.stack_at(selected)?))
    }

    pub(super) fn stack_at(&self, source: SlotRef) -> Option<&ItemStack> {
        self.slot_at(source)?.stack.as_ref()
    }

    fn slot_at(&self, selected: SlotRef) -> Option<&shared::inventory::InventorySlot> {
        let view = self
            .state
            .views
            .iter()
            .find(|view| view.id == selected.inventory)?;

        let slot = view.inventory.slot(selected.slot)?;

        if slot.revision != selected.expected_revision {
            return None;
        }

        Some(slot)
    }

    pub(super) fn selected_quantity(&self) -> Option<(SlotRef, u32)> {
        let (selected, stack) = self.selected_stack()?;

        Some((selected, self.quantity.max(1).min(stack.quantity)))
    }
}

fn error_message(error: InventoryError) -> &'static str {
    match error {
        InventoryError::NoPower => "The ship needs power. Check the generator and battery.",
        InventoryError::MissingMaterials => "Your backpack lacks the required materials.",
        InventoryError::RequiresDiscovery => "Complete the preceding expedition objective first.",
        InventoryError::Depleted => "This site has already been exhausted.",
        InventoryError::NotFound => "This item or container is no longer available.",
        InventoryError::AccessDenied => "You cannot move items to or from that inventory.",
        InventoryError::OutOfRange => "Move closer and try again.",
        InventoryError::InvalidQuantity => "Choose an amount within the stack and transfer limit.",
        InventoryError::InvalidDirection => "Unable to drop in that direction. Try again.",
        InventoryError::StaleSlot => "That stack changed. Select it again to continue.",
        InventoryError::InventoryFull => "There is not enough room for that amount.",
        InventoryError::IncompatibleStack => "Choose an empty slot or a stack of the same item.",
        InventoryError::SlotBusy => "That slot is busy. Try again shortly.",
        InventoryError::CannotConsume => {
            "This item cannot be used, or your health is already full."
        }
        InventoryError::WrongSession => "Your inventory session changed. Reconnect to continue.",
        InventoryError::InvalidCounter
        | InventoryError::OperationTooOld
        | InventoryError::OperationIdReused => {
            "Inventory request is out of sync. Reconnect to continue."
        }
        InventoryError::RateLimited => "Too many actions. Wait a moment and try again.",
        InventoryError::Overflow => "The inventory limit was reached.",
        InventoryError::InvalidItem => "This item definition is unavailable.",
    }
}

#[derive(Clone)]
pub(super) struct DragStack {
    pub(super) source: SlotRef,
    pub(super) quantity: u32,
}
