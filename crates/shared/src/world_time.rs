//! Authoritative expedition time and the visual phases derived from it.
use bevy_ecs::resource::Resource;
use serde::{Deserialize, Serialize};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub elapsed: u64,
    pub daylight: u16,
    pub night: u16,
    pub rate: u8,
    pub running: bool,
    /// Changes only when the host deliberately seeks to a different time.
    pub revision: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Dawn,
    Day,
    Dusk,
    Night,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dawn => "Dawn",
            Self::Day => "Day",
            Self::Dusk => "Dusk",
            Self::Night => "Night",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub day: u64,
    pub progress: f64,
    pub phase: Phase,
    pub remaining: f64,
    pub daylight: f32,
    pub twilight: f32,
    /// Astronomical hour for the existing sun and shadow model.
    pub solar_hour: f64,
}

impl TimeOfDay {
    pub fn new(daylight: u16, night: u16) -> Self {
        Self {
            daylight: daylight.max(1),
            night: night.max(1),
            elapsed: 0,
            rate: 1,
            running: false,
            revision: 0,
        }
    }

    pub fn cycle(self) -> u64 {
        u64::from(self.daylight) + u64::from(self.night)
    }

    pub fn is_night(self) -> bool {
        self.elapsed % self.cycle() >= u64::from(self.daylight)
    }

    /// Existing expedition production curve. Only the server applies its output.
    pub fn solar(self) -> u8 {
        let daylight = u64::from(self.daylight);
        let remaining = daylight.saturating_sub(self.elapsed % self.cycle());
        (100 * remaining).div_ceil(daylight) as u8
    }

    pub fn twilight_duration(self) -> f64 {
        (f64::from(self.daylight) * 0.18).min(36.0)
    }

    pub fn reading(self, elapsed: f64) -> Reading {
        let cycle = self.cycle() as f64;
        let t = elapsed.rem_euclid(cycle);
        let day = f64::from(self.daylight);
        let transition = self.twilight_duration();
        let (phase, end, brightness) = if t < transition {
            (Phase::Dawn, transition, t / transition)
        } else if t < day - transition {
            (Phase::Day, day - transition, 1.0)
        } else if t < day {
            (Phase::Dusk, day, (day - t) / transition)
        } else {
            (Phase::Night, cycle, 0.0)
        };
        let daylight = (brightness * brightness * (3.0 - 2.0 * brightness)) as f32;
        let twilight = 4.0 * daylight * (1.0 - daylight);
        let solar_hour = if t < day {
            0.25 + 0.5 * t / day
        } else {
            0.75 + 0.5 * (t - day) / f64::from(self.night)
        };
        Reading {
            day: 1 + (elapsed / cycle).floor() as u64,
            progress: t / cycle,
            phase,
            remaining: end - t,
            daylight,
            twilight,
            solar_hour: solar_hour.fract(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solar_boundary_and_visual_phases_use_the_same_clock() {
        let mut time = TimeOfDay::new(240, 120);
        for (seconds, phase, solar) in [
            (0, Phase::Dawn, 100),
            (120, Phase::Day, 50),
            (220, Phase::Dusk, 9),
            (240, Phase::Night, 0),
            (359, Phase::Night, 0),
            (360, Phase::Dawn, 100),
        ] {
            time.elapsed = seconds;
            assert_eq!(time.solar(), solar);
            let view = time.reading(seconds as f64);
            assert_eq!(view.phase, phase);
            assert_eq!(view.day, 1 + seconds / 360);
            assert!((0.0..1.0).contains(&view.progress));
        }
        for boundary in [36., 204., 240., 360.] {
            let a = time.reading(boundary - 0.01);
            let b = time.reading(boundary + 0.01);
            assert!((a.daylight - b.daylight).abs() < 0.001);
            assert!((a.twilight - b.twilight).abs() < 0.001);
        }
    }
}
