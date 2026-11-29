//! Display-only estimate of the server clock. Absolute elapsed seconds cross dawn without wrapping.
use bevy::prelude::*;
use shared::world_time::{Reading, TimeOfDay};

use crate::schedule::ClientSet;

const MAX_SAMPLE_AGE: f64 = 2.5;

#[derive(Clone, Copy)]
struct Sample {
    time: TimeOfDay,
    server_tick: u64,
    received_at: f64,
    transport_age: f64,
}

impl Sample {
    fn estimate(self, now: f64) -> f64 {
        let age = (self.transport_age + now - self.received_at).clamp(0., MAX_SAMPLE_AGE);
        self.time.elapsed as f64
            + if self.time.running {
                age * f64::from(self.time.rate)
            } else {
                0.
            }
    }
}

#[derive(Resource, Default)]
pub struct WorldClock {
    sample: Option<Sample>,
    elapsed: f64,
    last_update: Option<f64>,
}

impl WorldClock {
    pub(crate) fn receive(&mut self, time: TimeOfDay, tick: u64, now: f64, age: f64) {
        if time.daylight == 0
            || time.night == 0
            || time.rate == 0
            || self.sample.is_some_and(|prev| tick < prev.server_tick)
        {
            return;
        }
        let sample = Sample {
            time,
            server_tick: tick,
            received_at: now,
            transport_age: age,
        };
        if self
            .sample
            .is_none_or(|prev| prev.time.revision != time.revision)
        {
            self.elapsed = sample.estimate(now);
            self.last_update = Some(now);
        }
        self.sample = Some(sample);
    }

    fn advance(&mut self, now: f64) {
        let Some(sample) = self.sample else { return };
        let previous = self.last_update.replace(now).unwrap_or(now);
        let delta = (now - previous).max(0.0);
        let target = sample.estimate(now);
        if !sample.time.running {
            // Stop on the last server sample (SOS or an idle expedition).
            self.elapsed += (target - self.elapsed) * (1. - (-6. * delta).exp());
            return;
        }
        let forward = (target - sample.estimate(previous)).max(0.0);
        let predicted = self.elapsed + forward;
        let correction = (target - predicted) * (1. - (-2.5 * delta).exp());
        self.elapsed = (predicted + correction).max(self.elapsed);
    }

    pub(crate) fn reading(&self) -> Option<Reading> {
        Some(self.sample?.time.reading(self.elapsed))
    }

    #[cfg(debug_assertions)]
    pub(crate) fn authoritative(&self) -> Option<(u64, TimeOfDay)> {
        let sample = self.sample?;
        Some((sample.server_tick, sample.time))
    }
}

pub struct ClockPlugin;

impl Plugin for ClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldClock>()
            .add_systems(Update, advance_clock.in_set(ClientSet::Simulate));
    }
}

fn advance_clock(time: Res<Time<Real>>, mut clock: ResMut<WorldClock>) {
    clock.advance(time.elapsed_secs_f64());
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world_time::Phase;

    #[test]
    fn late_join_and_midnight_keep_one_unwrapped_timeline() {
        let mut clock = WorldClock::default();
        let mut server = TimeOfDay::new(240, 120);
        server.running = true;
        server.elapsed = 359;
        clock.receive(server, 10, 100., 0.1);
        assert_eq!(clock.reading().unwrap().phase, Phase::Night);
        clock.advance(101.02);
        assert_eq!(clock.reading().unwrap().day, 2);
        assert_eq!(clock.reading().unwrap().phase, Phase::Dawn);
        let before = clock.elapsed;
        server.elapsed = 360;
        clock.receive(server, 11, 101.02, 0.);
        clock.advance(101.08);
        assert!(clock.elapsed >= before && clock.elapsed < before + 0.2);
    }

    #[test]
    fn old_samples_are_ignored_and_long_packet_gaps_stop_prediction() {
        let mut clock = WorldClock::default();
        let mut server = TimeOfDay::new(240, 120);
        server.running = true;
        server.elapsed = 35;
        clock.receive(server, 10, 7., 0.);
        clock.advance(12.);
        assert_eq!(clock.elapsed, 37.5);
        server.elapsed = 4;
        clock.receive(server, 9, 13., 0.);
        clock.advance(13.);
        assert_eq!(clock.elapsed, 37.5);
        server.elapsed = 300;
        server.revision = 1;
        clock.receive(server, 11, 13., 0.);
        assert_eq!(clock.reading().unwrap().phase, Phase::Night);
    }
}
