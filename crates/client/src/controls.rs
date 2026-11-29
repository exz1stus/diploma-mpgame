//! Configurable physical keys for actions shared by the HUD and gameplay systems.
use bevy::prelude::*;
use bevy_egui::{egui, helpers::bevy_to_egui_physical_key};
use shared::inventory::definitions::Bindings;
use std::collections::HashMap;

pub(crate) const ASSET_RELOAD_KEY: KeyCode = KeyCode::F5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    MoveUp,
    MoveLeft,
    MoveDown,
    MoveRight,
    Interact,
    SwapOxygen,
    RechargeSuit,
    Crafting,
    Navigation,
    Backpack,
    Drop,
    Cancel,
    Crew,
    Pause,
    ExpandCargo,
    Slot(u8),
}

#[derive(Resource)]
pub(crate) struct GameplayBindings(HashMap<Action, KeyCode>);

impl Default for GameplayBindings {
    fn default() -> Self {
        Self::parse(&Bindings::default()).expect("default bindings must be valid")
    }
}

impl GameplayBindings {
    pub(crate) fn load(config: &Bindings) -> Self {
        Self::parse(config).unwrap_or_else(|error| {
            warn!("Invalid gameplay bindings in ui.ron: {error}; using defaults");
            Self::default()
        })
    }

    fn parse(config: &Bindings) -> Result<Self, String> {
        use Action::*;
        let required = [
            (MoveUp, &config.move_up),
            (MoveLeft, &config.move_left),
            (MoveDown, &config.move_down),
            (MoveRight, &config.move_right),
            (Interact, &config.interact_or_collect),
            (SwapOxygen, &config.swap_oxygen),
            (RechargeSuit, &config.recharge_suit),
            (Crafting, &config.crafting),
            (Navigation, &config.navigation),
            (Backpack, &config.backpack),
            (Drop, &config.drop_selected),
            (Cancel, &config.cancel),
            (Crew, &config.crew),
            (Pause, &config.pause),
        ];
        let slots = config
            .slots
            .iter()
            .enumerate()
            .map(|(i, key)| (Slot(i as u8), key));
        let extra = (!config.toggle_inventory.is_empty())
            .then_some((ExpandCargo, &config.toggle_inventory));
        let mut bindings = HashMap::new();
        for (action, name) in required.into_iter().chain(slots).chain(extra) {
            let key = parse_key(name)
                .ok_or_else(|| format!("{action:?} has unsupported key {name:?}"))?;
            if key == ASSET_RELOAD_KEY {
                return Err("F5 is reserved for asset reload".into());
            }
            if let Some((used, _)) = bindings.iter().find(|(_, other)| **other == key) {
                return Err(format!("{name:?} is already assigned to {used:?}"));
            }
            bindings.insert(action, key);
        }
        Ok(Self(bindings))
    }

    pub(crate) fn pressed(&self, keys: &ButtonInput<KeyCode>, action: Action) -> bool {
        self.0.get(&action).is_some_and(|key| keys.pressed(*key))
    }

    pub(crate) fn just_pressed(&self, keys: &ButtonInput<KeyCode>, action: Action) -> bool {
        self.0
            .get(&action)
            .is_some_and(|key| keys.just_pressed(*key))
    }

    pub(crate) fn remove_gameplay_keys(&self, input: &mut egui::RawInput) {
        // A bound Tab opens the crew readout instead of advancing egui's focus.
        input.events.retain(|event| {
            let egui::Event::Key {
                physical_key: Some(key),
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            modifiers.alt
                || modifiers.ctrl
                || modifiers.command
                || !self
                    .0
                    .values()
                    .any(|code| bevy_to_egui_physical_key(code) == Some(*key))
        });
    }

    pub(crate) fn label(&self, action: Action) -> Option<String> {
        let key = format!("{:?}", self.0.get(&action)?);
        Some(
            key.strip_prefix("Key")
                .or_else(|| key.strip_prefix("Digit"))
                .unwrap_or(&key)
                .to_owned(),
        )
    }
}

pub(crate) fn shortcut_modifier_active(keys: &ButtonInput<KeyCode>) -> bool {
    use KeyCode::*;
    keys.any_pressed([
        AltLeft,
        AltRight,
        ControlLeft,
        ControlRight,
        SuperLeft,
        SuperRight,
    ])
}

fn parse_key(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    match name {
        "Escape" => Some(Escape),
        "Tab" => Some(Tab),
        "Space" => Some(Space),
        "Enter" => Some(Enter),
        "Backspace" => Some(Backspace),
        "Insert" => Some(Insert),
        "Delete" => Some(Delete),
        "ArrowUp" => Some(ArrowUp),
        "ArrowDown" => Some(ArrowDown),
        "ArrowLeft" => Some(ArrowLeft),
        "ArrowRight" => Some(ArrowRight),
        _ => {
            if let Some(&[letter]) = name.strip_prefix("Key").map(str::as_bytes)
                && letter.is_ascii_uppercase()
            {
                return Some(LETTERS[usize::from(letter - b'A')]);
            }
            if let Some(&[digit]) = name.strip_prefix("Digit").map(str::as_bytes)
                && digit.is_ascii_digit()
            {
                return Some(DIGITS[usize::from(digit - b'0')]);
            }
            let function = name.strip_prefix('F')?.parse::<usize>().ok()?;
            [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12]
                .get(function.checked_sub(1)?)
                .copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_keys_replace_defaults_and_supply_prompt_labels() {
        let bindings = GameplayBindings::parse(&Bindings {
            interact_or_collect: "KeyE".into(),
            pause: "F12".into(),
            ..Default::default()
        })
        .unwrap();
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyF);
        assert!(!bindings.just_pressed(&keys, Action::Interact));
        keys.press(KeyCode::KeyE);
        assert!(bindings.just_pressed(&keys, Action::Interact));
        assert_eq!(bindings.label(Action::Interact).as_deref(), Some("E"));
        assert_eq!(bindings.label(Action::Slot(9)).as_deref(), Some("0"));
    }

    #[test]
    fn duplicate_keys_and_asset_reload_are_rejected() {
        for key in ["KeyW", "F5", "NoSuchKey"] {
            let config = Bindings {
                interact_or_collect: key.into(),
                ..Default::default()
            };
            assert!(GameplayBindings::parse(&config).is_err());
        }
    }

    #[test]
    fn shipped_controls_parse() {
        let config = shared::inventory::InventoryConfig::load().unwrap();
        GameplayBindings::parse(&config.ui.bindings).unwrap();
    }
}
