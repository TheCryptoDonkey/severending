//! What a phone that means harm can fill or hold up: every queue has an end, and a frame reads only so much of anything.

use super::net::*;
use super::review6::{among_standing_ones, phone_with, told, GUEST_FRAME};
use crate::inputs::InputQueue;
use crate::snapshot::tests::busy_world;
use crate::wire::{event_messages, Inputs, NumberedAction};
use crate::Phase;
use glam::Vec2;
use sev_sim::cut::shape_of;
use sev_sim::{AttackKind, Event, Mind, Parts, Scenario, DT};

/// Events by the thousand, more in one packet than a frame reads: each frame takes its share, the rest comes in the frames after it, in its order and
/// to the last one, and what is said behind it is heard too.
#[test]
fn a_frame_reads_only_so_many_events_and_none_is_lost() {
    const MANY: usize = 40_000;
    let mut duo = among_standing_ones();
    duo.pass(0.5);
    // Nobody dodges here by themselves, so the numbers tell which of them are heard, and when.
    let dodge = |n: usize| Event::Dodge {
        player: 0,
        piece: n as u32,
    };
    let tick = duo.host.world().tick - 30;
    let mut n = 0;
    while n < MANY {
        // Up to five bytes each: a message is hardly longer than that.
        let some: Vec<Event> = (n..MANY.min(n + 200)).map(dodge).collect();
        let mut message = event_messages(tick, &some[..1]).remove(0);
        for e in &some[1..] {
            message.extend_from_slice(&event_messages(tick, &[*e])[0][5..]);
        }
        let host = duo.host.session.host_mut_for_tests();
        host.says_for_tests(&message);
        n += some.len();
    }
    duo.guest.cost = Some(Vec::new());
    let first = duo.guest.events.len();
    let (mut most, mut frames, mut before) = (0, 0, first);
    for _ in 0..20_000 {
        duo.pass(0.001);
        let read = duo.guest.session.guest_for_tests().events_read;
        assert!(read <= 256, "{read}");
        let given = duo.guest.events.len() - before;
        most = most.max(given);
        frames += (given > 0) as usize;
        let new = &duo.guest.events[before..];
        before += given;
        if new.contains(&dodge(MANY - 1)) {
            break;
        }
    }
    let heard = duo.guest.events[first..].iter().filter_map(|e| match e {
        Event::Dodge { piece, .. } => Some(*piece as usize),
        _ => None,
    });
    let heard: Vec<usize> = heard.collect();
    let gap = heard.iter().zip(0..).find(|(a, b)| *a != b);
    assert!(
        gap.is_none() && heard.len() == MANY,
        "{} heard, {gap:?}",
        heard.len()
    );
    let (usual, high) = usual_and_high(duo.guest.cost.take().unwrap());
    println!(
        "{MANY} events in {frames} frames, {most} in one at the most: {:.2} ms a frame, 99 of 100 under {:.2}",
        usual * 1000.0,
        high * 1000.0
    );
    assert!(most <= 256 + 8 && high < GUEST_FRAME, "{most}, {high}");
    duo.host.session.pause();
    duo.pass(0.5);
    assert!(duo.both(|p| matches!(p, Phase::Paused { .. })));
}

/// Just as many zombies that do not add up as are still held back, among as many others as there is room for.
#[test]
fn as_many_held_back_as_are_allowed_do_not_hold_up_a_frame() {
    let mut world = busy_world(512);
    world.tick = 500;
    let mut replica = phone_with(&world);
    let mut view = world.clone();
    let mut costs = Vec::new();
    for round in 1..6u32 {
        for half in 0..2 {
            let mut some = busy_world(512);
            some.tick = 500 + round * 24;
            for (i, p) in some.pieces.iter_mut().enumerate() {
                p.id = half * 512 + i as u32;
                let odd = i < 15;
                p.origin = if odd { round * 10_000 + p.id } else { p.id };
                p.parts = if odd { Parts::LEG_L } else { Parts::ALL };
                p.shape = shape_of(p.parts);
                (p.mind, p.vel) = (Mind::Roam, Vec2::ZERO);
            }
            for (i, mut bytes) in told(&some).1.into_iter().enumerate() {
                if i == 0 && half == 1 {
                    bytes[6..10].copy_from_slice(&512u32.to_le_bytes());
                }
                if bytes[10..14] == [0xff; 4] {
                    bytes[10..14].copy_from_slice(&(half * 512 + 511).to_le_bytes());
                }
                if let Some(part) = replica.read(&bytes) {
                    replica.insert(0.0, part, false, true);
                }
            }
        }
        for _ in 0..24 {
            let start = worked();
            replica.advance(DT as f64, 0.0, 2, false);
            replica.show(&mut view);
            costs.push(worked() - start);
        }
    }
    let (usual, high) = usual_and_high(costs);
    println!(
        "{} pieces, {} wait: {:.2} ms a frame, 99 of 100 under {:.2}",
        view.pieces.len(),
        replica.waits_for(),
        usual * 1000.0,
        high * 1000.0
    );
    assert!(high < GUEST_FRAME * 2.0, "{high}");
}
/// A guest that goes on talking but confirms nothing: what waits for it has an end, it is dropped then, and nobody else notices.
#[test]
fn whoever_confirms_nothing_is_dropped_in_the_end() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let mut party = Party::new(3, 940, CALM, config(Scenario::Run));
    let mut crow = Crow::joins(&mut party, 5);
    crow.lives(&mut party, 0.3);
    party.all_ready();
    crow.lives(&mut party, 4.0);
    assert!(party.all(|p| *p == Phase::Playing));
    party.phones[0].cost = Some(Vec::new());
    let mut frames = 0;
    let word = event_messages(1, &vec![Event::Horn; 400]).remove(0);
    while party.phones[0].session.view().seats[3].connected && frames < 600 {
        frames += 1;
        crow.speak();
        for _ in 0..20 {
            party.phones[0]
                .session
                .host_mut_for_tests()
                .says_for_tests(&word);
        }
        party.pass(1.0 / 60.0);
    }
    let (usual, high) = usual_and_high(party.phones[0].cost.take().unwrap());
    println!(
        "dropped after {frames} frames; the host's frame {:.2} ms, 99 of 100 under {:.2}",
        usual * 1e3,
        high * 1e3
    );
    assert!((190..=210).contains(&frames), "{frames}");
    party.pass(1.0);
    assert!(party.phones[..3]
        .iter()
        .all(|p| p.phase() == Phase::Playing));
}

/// Those that wait for the same moment of the picture are not all given in one frame either, and all come in the end.
#[test]
fn a_frame_gives_only_so_many_events() {
    let mut world = busy_world(8);
    world.tick = 500;
    let mut replica = phone_with(&world);
    for _ in 0..5 {
        replica.push_events(500, vec![Event::Horn; 200], 1);
    }
    let mut given = Vec::new();
    for _ in 0..6 {
        let mut out = Vec::new();
        replica.take_events(&mut out);
        given.push(out.len());
    }
    assert_eq!(given, [256, 256, 256, 232, 0, 0]);
}

/// Every queue of a guest's picture and of a guest's inputs on the host is filled with more than it holds.
#[test]
fn every_queue_has_an_end() {
    let mut world = busy_world(8);
    world.tick = 500;
    let mut replica = phone_with(&world);
    let piece = |n: u32| 1_000 + n;
    for n in 0..20_000 {
        let attack = AttackKind::Swat;
        let events = vec![
            Event::Horn,
            Event::WindUp {
                piece: piece(n),
                attack,
            },
            Event::Strike {
                piece: piece(n),
                attack,
            },
            Event::Tripped {
                player: 1,
                piece: piece(n),
            },
        ];
        // The picture is never shown, so nothing is taken away.
        replica.push_events(600, events, 1);
    }
    for n in 0..60u32 {
        let mut some = busy_world(60);
        some.tick = 501 + n;
        some.pieces.iter_mut().for_each(|p| p.id += 60 * n);
        for bytes in told(&some).1 {
            if let Some(part) = replica.read(&bytes) {
                replica.insert(0.0, part, false, true);
            }
        }
    }
    let lens = replica.queues();
    println!("{lens:?}");
    for (name, len, most) in lens {
        assert!(len <= most, "{name}: {len} of {most}");
    }
    let mut queue = InputQueue::new();
    for n in 0..5000u32 {
        let actions = (0..6)
            .map(|k| NumberedAction {
                num: n * 6 + k + 1,
                seq: 30 + n,
                action: sev_sim::Action::Ping,
            })
            .collect();
        queue.push(&Inputs {
            epoch: 0,
            newest: 30 + n,
            mvs: vec![[0; 2]; 10],
            actions,
            have: None,
        });
    }
    let (mvs, actions) = queue.queues();
    println!("inputs {mvs}, actions {actions}");
    assert!(mvs <= 64 && actions <= 32);
    // The ends of the numbers.
    for newest in [0, 1, u32::MAX / 2, u32::MAX / 2 + 1, u32::MAX] {
        let mut queue = InputQueue::new();
        for back in [0, 1, 5] {
            let newest = newest.saturating_sub(back);
            let action = NumberedAction {
                num: u32::MAX,
                seq: newest,
                action: sev_sim::Action::Roll,
            };
            queue.push(&Inputs {
                epoch: 0,
                newest,
                mvs: vec![[-128, 127]; 10],
                actions: vec![action],
                have: Some(u16::MAX),
            });
            (0..80).for_each(|_| assert!(queue.take().mv.is_finite()));
            queue.report();
        }
    }
}
