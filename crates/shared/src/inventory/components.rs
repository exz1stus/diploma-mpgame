use super::ItemId;
use bevy::prelude::Component;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    Owner,
    Public,
    ServerOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    #[serde(default)]
    pub contents: Vec<InventorySlot>,
    pub item: ItemId,
    pub quantity: u32,
    pub charge: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventorySlot {
    pub revision: u64,
    pub stack: Option<ItemStack>,
}

#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    #[serde(default)]
    pub cursor: InventorySlot,
    /// While equipped, the pack's slots form the tail of slots so crafting can spend them.
    #[serde(default)]
    pub backpack: Option<ItemStack>,
    pub profile: String,
    pub revision: u64,
    pub access: Access,
    pub accepts_gifts: bool,
    pub slots: Vec<InventorySlot>,
}

#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Chest;

#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroundItem {
    pub revision: u64,
    pub stack: ItemStack,
}

pub const CURSOR_SLOT: u16 = u16::MAX;
pub const BACKPACK: &str = "field_pack";
pub const PACK_SLOTS: usize = 6;

impl ItemStack {
    pub fn beacon_count(&self) -> usize {
        usize::from(self.item == super::survival::BEACON)
            + self
                .contents
                .iter()
                .filter_map(|slot| slot.stack.as_ref())
                .map(Self::beacon_count)
                .sum::<usize>()
    }

    pub fn compatible(&self, other: &Self) -> bool {
        self.item == other.item
            && self.charge == other.charge
            && self.item != BACKPACK
            && self.contents.is_empty()
            && other.contents.is_empty()
    }
}

impl Inventory {
    pub fn main_len(&self) -> usize {
        self.slots.len()
            - if self.backpack.is_some() {
                PACK_SLOTS
            } else {
                0
            }
    }

    pub fn slot(&self, index: u16) -> Option<&InventorySlot> {
        if index == CURSOR_SLOT {
            Some(&self.cursor)
        } else {
            self.slots.get(usize::from(index))
        }
    }

    pub fn slot_mut(&mut self, index: u16) -> Option<&mut InventorySlot> {
        if index == CURSOR_SLOT {
            Some(&mut self.cursor)
        } else {
            self.slots.get_mut(usize::from(index))
        }
    }

    pub fn remove_pack(&mut self) -> Option<ItemStack> {
        let start = self.main_len();
        let mut pack = self.backpack.take()?;
        pack.contents = self.slots.split_off(start);
        Some(pack)
    }

    pub fn beacon_footprint(&self) -> usize {
        (2 * self.main_len()).div_ceil(3)
    }

    /// The main compartment pays the full footprint even while the beacon is in a pack
    /// or on the cursor. Only a beacon physically in a main slot supplies its own anchor.
    pub fn reserved_slots(&self) -> usize {
        let beacons: usize = self
            .slots
            .iter()
            .filter_map(|s| s.stack.as_ref())
            .chain(self.cursor.stack.as_ref())
            .map(ItemStack::beacon_count)
            .sum();
        let anchors = self.slots[..self.main_len()]
            .iter()
            .filter_map(|s| s.stack.as_ref())
            .filter(|s| s.item == super::survival::BEACON)
            .count();
        beacons * self.beacon_footprint() - anchors
    }

    pub fn cargo_fits(&self) -> bool {
        self.reserved_slots()
            <= self.slots[..self.main_len()]
                .iter()
                .filter(|s| s.stack.is_none())
                .count()
    }

    pub fn used_slots(&self) -> usize {
        self.slots.iter().filter(|s| s.stack.is_some()).count() + self.reserved_slots()
    }

    pub fn cargo_reserved(&self, index: usize) -> bool {
        index < self.main_len()
            && self.slots[index].stack.is_none()
            && self.slots[index..self.main_len()]
                .iter()
                .filter(|s| s.stack.is_none())
                .count()
                <= self.reserved_slots()
    }
}
