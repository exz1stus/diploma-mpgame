use crate::inventory::{
    Chest, GroundItem,
    survival::{ExpeditionRules, LifeSupport, SUITS, ThermalRisk, oxygen_drain},
};
use crate::{movement::TickNumber, replication::ReplicatedComponent};
use bevy::math::Vec2;
use bevy_ecs::component::Component;
use bevy_renet::renet::ClientId;
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize, Debug)]
pub struct Player;

/// What an entity is (`"player"`, `"slime"`, ...). Clients choose its visuals by this name.
#[derive(Component, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct EntityKind(pub String);

impl EntityKind {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
}

#[derive(Component, Clone, Copy, Serialize, Deserialize, Debug, Default)]
pub struct NetworkPhysicsState {
    // Local metadata. The enclosing server message supplies the wire tick.
    #[serde(skip)]
    pub tick: TickNumber,
    pub position: Vec2,
    pub velocity: Vec2,
}

#[derive(Component, Serialize, Deserialize, Default)]
pub enum DisconnectPolicy {
    Despawn,
    #[default]
    Disown,
    Preserve,
}

#[derive(Component, Serialize, Deserialize)]
pub struct Ownership {
    pub client_id: ClientId,
    pub disconnect_policy: DisconnectPolicy,
}

#[derive(Component, Serialize, Deserialize)]
pub struct Health(pub u16);

/// Compact transponder broadcast. Cargo contents and individual items stay private.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewTelemetry {
    pub oxygen_seconds: u16,
    pub oxygen_percent: u8,
    pub suit: SuitTelemetry,
    pub exposed_to_cold: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SuitTelemetry {
    None,
    Insulated,
    Powered(u8),
}

impl CrewTelemetry {
    pub fn from_gear(gear: &LifeSupport, rules: &ExpeditionRules) -> Self {
        let percent = |charge, capacity| {
            (100 * u32::from(charge))
                .div_ceil(u32::from(capacity).max(1))
                .min(100) as u8
        };
        Self {
            oxygen_seconds: gear.tank.charge
                / oxygen_drain(&gear.tank.item, gear.temperature_celsius),
            oxygen_percent: percent(gear.tank.charge, rules.capacity(&gear.tank.item)),
            suit: match &gear.suit {
                Some(suit) if suit.item == SUITS[1] => {
                    SuitTelemetry::Powered(percent(suit.charge, rules.crystal_seconds))
                }
                Some(_) => SuitTelemetry::Insulated,
                None => SuitTelemetry::None,
            },
            exposed_to_cold: gear.thermal_risk() != ThermalRisk::Safe,
        }
    }
}

macro_rules! assign_network_ids {
    ($first:ident $(, $rest:ident)* $(,)?) => {
        #[repr(u16)]
        enum ComponentId {
            $first = 1,
            $($rest,)*
        }

        impl ReplicatedComponent for $first {
            const NETWORK_ID: u16 = ComponentId::$first as u16;
        }

        $(
            impl ReplicatedComponent for $rest {
                const NETWORK_ID: u16 = ComponentId::$rest as u16;
            }
        )*
    };
}

assign_network_ids!(
    Ownership,
    Player,
    NetworkPhysicsState,
    Health,
    EntityKind,
    Chest,
    GroundItem,
    CrewTelemetry
);
