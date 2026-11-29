//! Send compact time samples between initial snapshots. Time mutations happen on the host.
use bevy::prelude::*;
use bevy_renet::renet::DefaultChannel;
use shared::{
    server_messages::{ServerMessage, ServerMessages},
    world_time::TimeOfDay,
};

use crate::{
    config::AppConfig,
    net::{
        client::ReplicationClients,
        messages::{BufferedServerMessage, MessageBuffer, MessageTarget},
        server::{TickCounter, TickSet},
    },
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(FixedPostUpdate, publish_time.in_set(TickSet::QueueChanges));
    #[cfg(debug_assertions)]
    debug::install(app);
}

fn publish_time(
    sample: Res<TimeOfDay>,
    config: Res<AppConfig>,
    ticks: Res<TickCounter>,
    clients: Res<ReplicationClients>,
    mut messages: ResMut<MessageBuffer>,
    mut last: Local<Option<(u64, TimeOfDay)>>,
) {
    if let Some((sent_tick, sent)) = *last {
        if sent == *sample {
            return;
        }
        let mode_changed = sample.revision != sent.revision
            || sample.running != sent.running
            || sample.rate != sent.rate;
        if !mode_changed && ticks.0 - sent_tick < u64::from(config.tickrate) {
            return;
        }
    }
    // Include clients waiting to acknowledge initiation. Their initial snapshot and
    // subsequent time samples are ordered on this same channel.
    let recipients = clients.clients.keys().copied().collect::<Vec<_>>();
    if recipients.is_empty() {
        return;
    }
    messages.outgoing.push_back(BufferedServerMessage {
        target: MessageTarget::Clients(recipients),
        channel: DefaultChannel::ReliableOrdered.into(),
        message: ServerMessage {
            sequence: None,
            tick: ticks.0,
            payload: ServerMessages::WorldTime(*sample),
        },
    });
    *last = Some((ticks.0, *sample));
}

#[cfg(debug_assertions)]
mod debug {
    use super::*;
    use std::{
        io::{self, BufRead},
        sync::{Mutex, mpsc},
    };

    #[derive(Resource)]
    struct HostConsole(Mutex<mpsc::Receiver<String>>);

    pub(super) fn install(app: &mut App) {
        if std::env::var("WORLD_TIME_DEBUG").as_deref() != Ok("1") {
            return;
        }
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        println!("Host time controls: time dawn | noon | dusk | midnight | speed 1–16 | status");
        app.insert_resource(HostConsole(Mutex::new(receive)));
        app.add_systems(
            FixedPreUpdate,
            read_time_commands.before(TickSet::DispatchMessages),
        );
    }

    fn read_time_commands(console: Res<HostConsole>, mut time: ResMut<TimeOfDay>) {
        for line in console.0.lock().expect("host clock console").try_iter() {
            if apply_command(&line, &mut time) {
                let sample = time.reading(time.elapsed as f64);
                println!(
                    "Server clock: day {} · {} · {:.1}% · {}s elapsed · {}×{}",
                    sample.day,
                    sample.phase.label(),
                    sample.progress * 100.,
                    time.elapsed,
                    time.rate,
                    if time.running { "" } else { " (paused)" },
                );
            } else {
                println!("Use time dawn | noon | dusk | midnight | speed 1–16 | status");
            }
        }
    }

    fn apply_command(line: &str, time: &mut TimeOfDay) -> bool {
        let words: Vec<_> = line.split_whitespace().collect();
        let day = u64::from(time.daylight);
        let twilight_mid = (time.twilight_duration() / 2.) as u64;
        let offset = match words.as_slice() {
            ["time", "dawn"] => twilight_mid,
            ["time", "noon" | "midday"] => day / 2,
            ["time", "dusk"] => day - twilight_mid.max(1),
            ["time", "midnight"] => day + u64::from(time.night) / 2,
            ["time", "status"] => return true,
            ["time", "speed", rate] => {
                let Ok(rate @ 1..=16) = rate.parse::<u8>() else {
                    return false;
                };
                time.rate = rate;
                return true;
            }
            _ => return false,
        };
        let cycle = time.cycle();
        time.elapsed = time.elapsed / cycle * cycle + offset;
        time.revision = time.revision.wrapping_add(1);
        true
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use shared::world_time::Phase;

        #[test]
        fn host_seeks_stay_in_the_current_day_and_speed_is_bounded() {
            let mut time = TimeOfDay::new(240, 120);
            time.elapsed = 410;
            for (command, phase) in [
                ("time dawn", Phase::Dawn),
                ("time midday", Phase::Day),
                ("time dusk", Phase::Dusk),
                ("time midnight", Phase::Night),
            ] {
                assert!(apply_command(command, &mut time));
                let reading = time.reading(time.elapsed as f64);
                assert_eq!((reading.day, reading.phase), (2, phase));
            }
            assert!(!apply_command("time speed 300", &mut time));
            assert_eq!(time.rate, 1);
            assert!(apply_command("time speed 8", &mut time));
            assert_eq!(time.rate, 8);
            assert_eq!(time.revision, 4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::client::ClientState;

    #[test]
    fn time_packets_reach_the_whole_crew_at_most_once_per_real_second_between_seeks() {
        let mut app = App::new();
        let mut clients = ReplicationClients::default();
        clients.clients.insert(1, ClientState::ready());
        clients.clients.insert(2, ClientState::ready());
        let time = TimeOfDay {
            elapsed: 259,
            running: true,
            ..TimeOfDay::new(240, 120)
        };
        app.insert_resource(time)
            .insert_resource(clients)
            .insert_resource(TickCounter(60))
            .insert_resource(AppConfig {
                protocol_id: 2,
                server_addr: "127.0.0.1:5000".parse().unwrap(),
                tickrate: 60,
                worldgen_config: Default::default(),
                world_seed: None,
            })
            .init_resource::<MessageBuffer>()
            .add_systems(Update, publish_time);
        app.update();
        let first = app
            .world_mut()
            .resource_mut::<MessageBuffer>()
            .outgoing
            .pop_front()
            .unwrap();
        let MessageTarget::Clients(mut ids) = first.target else {
            panic!("expected crew recipients")
        };
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
        assert!(matches!(first.message.payload, ServerMessages::WorldTime(value) if value == time));

        let world = app.world_mut();
        world.resource_mut::<TickCounter>().0 = 119;
        world.resource_mut::<TimeOfDay>().elapsed += 1;
        app.update();
        assert!(app.world().resource::<MessageBuffer>().outgoing.is_empty());

        let world = app.world_mut();
        world.resource_mut::<TickCounter>().0 = 120;
        app.update();
        assert_eq!(app.world().resource::<MessageBuffer>().outgoing.len(), 1);

        let world = app.world_mut();
        world.resource_mut::<TickCounter>().0 = 121;
        world.resource_mut::<TimeOfDay>().revision += 1;
        app.update();
        assert_eq!(app.world().resource::<MessageBuffer>().outgoing.len(), 2);
    }
}
