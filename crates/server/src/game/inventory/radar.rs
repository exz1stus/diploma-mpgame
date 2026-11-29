//! The crew's survey log. Only chunks sent through the existing world stream are surveyed.
use bevy::prelude::*;
use shared::{
    inventory::survival::{RadarResource, ResourceContact},
    world::{ChunkObject, TilePos, object_center},
};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    sync::{Arc, OnceLock},
};

#[derive(Resource, Default)]
pub(crate) struct RadarSurvey {
    deposits: BTreeMap<TilePos, ResourceContact>,
    snapshot: OnceLock<Arc<[ResourceContact]>>,
}

impl RadarSurvey {
    pub(crate) fn contact(name: &str, object: &ChunkObject) -> Option<ResourceContact> {
        let resource = match name {
            "iron_ore" => RadarResource::Iron,
            "crystal" => RadarResource::Cryo,
            _ => return None,
        };
        let p = object_center(object.anchor, object.footprint);
        Some(ResourceContact {
            anchor: object.anchor,
            position: [p.x as i32, p.y as i32],
            resource,
            depleted: false,
        })
    }

    pub(crate) fn observe(&mut self, scan: u8, contacts: &[ResourceContact]) {
        for contact in contacts {
            if scan >= contact.resource.minimum_scan()
                && let Entry::Vacant(entry) = self.deposits.entry(contact.anchor)
            {
                entry.insert(*contact);
                self.snapshot.take();
            }
        }
    }

    pub(super) fn depleted(&mut self, anchor: TilePos) {
        if let Some(contact) = self.deposits.get_mut(&anchor)
            && !contact.depleted
        {
            contact.depleted = true;
            self.snapshot.take();
        }
    }

    pub(super) fn contacts(&self) -> Arc<[ResourceContact]> {
        self.snapshot
            .get_or_init(|| self.deposits.values().copied().collect())
            .clone()
    }
}
