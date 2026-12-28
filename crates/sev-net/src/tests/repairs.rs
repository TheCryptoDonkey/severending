//! What was put right after the reading in `review6.rs`, as far as its tests do not say it already.

use super::net::*;
use super::review6::*;
use crate::guest::MOST_PARTS;
use crate::replica::Replica;
use crate::snapshot::tests::{busy_world, without_globals};
use crate::snapshot::{decode, encode_since, InputReport, Shelf, PART};
use crate::wire::snapshot_message;
use crate::{Carrier, Phase};
use glam::Vec2;
use sev_sim::{AttackKind, Event, Mind, Parts, Scenario, World, DT};

/// As many wind-ups of nobody as may wait, all of a tick that may yet come, and then the word that this phone's own samurai was hurt.
#[test]
fn nothing_takes_the_place_of_the_own_hurts() {
    let mut world = busy_world(3);
    world.tick = 100;
    let mut replica = phone_with(&world);
    let nobody = Event::WindUp {
        piece: 4_000_000_000,
        attack: AttackKind::Swat,
    };
    for _ in 0..64 {
        replica.push_events(200, vec![nobody; 16], 1);
    }
    let hurt = Event::Tripped {
        player: 1,
        piece: 2,
    };
    replica.push_events(101, vec![hurt], 1);
    let mut out = Vec::new();
    replica.take_events(&mut out);
    assert!(out.contains(&hurt), "{} others", out.len());
}

/// The furthest ahead that is still believed: one packet from there shuts out what is real until the run has got there, and no longer.
#[test]
fn one_from_four_seconds_ahead_shuts_nobody_out_for_longer() {
    let mut duo = among_standing_ones();
    let mut voice = Voice::hear(&mut duo);
    let mut world = duo.host.world().clone();
    world.tick = voice.tick + 239;
    let packets = voice.tells(&world);
    duo.wire.replay(&packets);
    let checks = |duo: &Duo| duo.guest.session.drift().unwrap().checks;
    let (before, start) = (checks(&duo), duo.wire.net().now);
    let mut last = (before, start);
    let mut longest = 0.0f64;
    for _ in 0..60 * 12 {
        duo.pass(1.0 / 60.0);
        let now = duo.wire.net().now;
        if checks(&duo) > last.0 {
            longest = longest.max(now - last.1);
            last = (checks(&duo), now);
        }
    }
    let told = checks(&duo) - before;
    println!("from 239 ticks ahead: the own samurai was put right {told} times in 12 s, once not for {longest:.2} s");
    assert!(duo.both(|p| *p == Phase::Playing));
    assert!(longest < 4.3 && told > 200);
}

// ------------------------------------------------------------------------------------------------------------------------------- time for a frame

/// Two phones, and a guest that has all of a place with 512 pieces, which its host knows nothing of. With it the smallest part there is that is told
/// as changes to that place: "all as foreseen", which can be put to any of the next ninety ticks, and never makes a whole snapshot.
pub fn a_full_place_and_a_small_part(host_goes_on: bool) -> (Duo, Voice, Vec<u8>, u32) {
    let mut duo = among_standing_ones();
    let mut voice = Voice::hear(&mut duo);
    if !host_goes_on {
        duo.host.stall(1000.0);
        duo.pass(0.1);
    }
    let mut world: World = busy_world(512);
    world.players.clone_from(&duo.host.world().players);
    world.pieces.iter_mut().for_each(|p| {
        (p.vel, p.vy, p.y, p.mind) = (Vec2::ZERO, 0.0, 0.0, Mind::Roam);
    });
    let base = voice.tick + 2;
    world.tick = base;
    let mut shelf = Shelf::default();
    shelf.put(&world, voice.run);
    let full = encode_since(&shelf, &world, None, InputReport::default(), PART);
    let packets: Vec<Vec<u8>> = full.iter().map(|p| voice.says(p)).collect();
    duo.wire.replay(&packets);
    duo.pass(0.05);
    world.tick += 2;
    shelf.put(&world, voice.run);
    let told = encode_since(&shelf, &world, Some(base), InputReport::default(), PART);
    (duo, voice, without_globals(&told[0]), base)
}

/// The part for this tick, up to this piece. There are none above 511: with a higher one it says the same, but of more, and that is news.
pub fn put_to(small: &[u8], base: u32, tick: u32, hi: u32) -> Vec<u8> {
    let mut part = small.to_vec();
    part[1] = ((tick - base) as u8) << 1;
    part[2..6].copy_from_slice(&tick.to_le_bytes());
    part[10..14].copy_from_slice(&hi.to_le_bytes());
    part
}

/// Small parts that all say something new, as far as anybody can know, and as many of them as a frame takes in: only so many are read.
#[test]
fn however_many_parts_come_a_frame_stays_short() {
    let (mut duo, mut voice, small, base) = a_full_place_and_a_small_part(false);
    let (mut costs, mut hi) = (Vec::new(), 511);
    for many in [1, MOST_PARTS as u32, 256] {
        duo.guest.cost = Some(Vec::new());
        for _ in 0..30 {
            let mut say = |n: u32| {
                hi += 1;
                voice.says(&put_to(&small, base, base + 1 + n % 60, hi))
            };
            let packets: Vec<Vec<u8>> = (0..many).map(&mut say).collect();
            duo.wire.replay(&packets);
            duo.pass(1.0 / 60.0);
        }
        assert_eq!(duo.guest.phase(), Phase::Playing);
        assert!(duo.guest.world().pieces.len() > 500);
        let read = duo.guest.session.guest_for_tests().parts_read;
        assert_eq!(read, MOST_PARTS.min(many as usize));
        let (usual, high) = usual_and_high(duo.guest.cost.take().unwrap());
        println!(
            "{many} parts a frame, all of them news: {:.2} ms, 99 of 100 under {:.2}",
            usual * 1000.0,
            high * 1000.0
        );
        costs.push(usual);
    }
    // More than so many make no difference any more.
    assert!(costs[2] < costs[1] * 1.5, "{costs:?}");
}

/// The same in messages that cannot get lost. What is too much for one frame waits for the next, and all that comes behind it is heard in the end.
#[test]
fn parts_that_cannot_get_lost_wait_for_the_next_frame() {
    let (mut duo, _, small, base) = a_full_place_and_a_small_part(true);
    for n in 0..2000u32 {
        let part = put_to(&small, base, base + 1 + n % 9, 511 + n);
        let host = duo.host.session.host_mut_for_tests();
        host.says_for_tests(&snapshot_message(false, &part));
    }
    duo.guest.cost = Some(Vec::new());
    let mut most = 0;
    for i in 0..2000 {
        // Once it is past the ticks that they are about.
        if i == 250 {
            duo.host.session.pause();
        }
        duo.pass(0.002);
        most = most.max(duo.guest.session.guest_for_tests().parts_read);
    }
    assert_eq!(most, MOST_PARTS, "of so many, some had to wait");
    let paused = duo.both(|p| matches!(p, Phase::Paused { .. }));
    assert!(paused, "{:?}", duo.guest.phase());
    let (host, guest) = (duo.host.world(), duo.guest.world());
    assert_eq!(host.tick, guest.tick, "the last word has come, too");
    let (usual, high) = usual_and_high(duo.guest.cost.take().unwrap());
    // How long that takes is held in the test before this one.
    println!(
        "2,000 that cannot get lost: {:.2} ms a frame, 99 of 100 under {:.2}",
        usual * 1000.0,
        high * 1000.0
    );
}

/// One zombie that never adds up, and five hundred that have each swapped a part with the next: they can only go back together.
#[test]
fn a_chain_of_swaps_does_not_hold_up_a_frame() {
    let mut world = busy_world(512);
    world.tick = 500;
    for p in &mut world.pieces {
        (p.origin, p.parts, p.shape) = (p.id, Parts::ALL, sev_sim::Shape::Whole);
        (p.mind, p.vel, p.vy, p.y) = (Mind::Roam, Vec2::ZERO, 0.0, 0.0);
    }
    let mut replica = phone_with(&world);
    let mut view = world.clone();
    replica.show(&mut view);
    let mut costs = Vec::new();
    for round in 1..12u32 {
        world.tick += 8;
        // Everybody becomes a part of the next one, and the last two of the same.
        for p in &mut world.pieces {
            p.origin = (p.id + round).min(511 + round / 2);
        }
        for part in told(&world).1 {
            let part = replica.read(&part).unwrap();
            replica.insert(0.0, part, false, true);
        }
        for _ in 0..8 {
            let start = worked();
            replica.advance(DT as f64, 0.0, 2, false);
            replica.show(&mut view);
            costs.push(worked() - start);
        }
    }
    let (usual, high) = usual_and_high(costs);
    println!(
        "a chain of 512: {:.2} ms a frame, 99 of 100 under {:.2}",
        usual * 1000.0,
        high * 1000.0
    );
    assert!(high < GUEST_FRAME, "{high}");
}

/// Zombies of which there is nothing left are not waited for any longer than the others.
#[test]
fn nobody_waits_for_zombies_that_are_gone() {
    let mut world = busy_world(200);
    world.tick = 500;
    let mut replica = phone_with(&world);
    let mut view = world.clone();
    let mut most = 0;
    for round in 1..60u32 {
        world.tick += 20;
        for p in &mut world.pieces {
            p.id += 1000;
            p.origin = p.id;
            // Twice what it has: that is never so.
            (p.parts, p.shape) = (Parts::ALL, sev_sim::Shape::Whole);
        }
        for i in 0..100 {
            world.pieces[i + 100].origin = world.pieces[i].origin;
        }
        for part in told(&world).1 {
            let part = replica.read(&part).unwrap();
            replica.insert(round as f64 / 3.0, part, false, true);
        }
        for _ in 0..20 {
            replica.advance(DT as f64, 0.0, 2, false);
            replica.show(&mut view);
        }
        most = most.max(replica.waits_for());
    }
    println!("at most {most} zombies waited for");
    assert!(most <= 400, "{most}");
}

// ------------------------------------------------------------------------------------------------------------------------- what the two have in common

/// One false snapshot on the guest's shelf, for whatever reason, in a run among zombies, over this link and so many ticks after the last one that was
/// sent. Gives the seconds from
/// the moment in which the guest notices to the one in which it has all of a snapshot again, and all the seconds in which the false place is shown.
/// `None` if the guest had the real one first, or never needed the false one.
fn put_right(seed: u64, (carrier, weather): (Carrier, Weather), after: i32) -> (Option<f64>, f64) {
    script(|s| {
        *s = Script {
            harmless: true,
            fill_to: 40,
            ..Default::default()
        }
    });
    let mut duo = Duo::new(seed, weather, carrier, config(Scenario::Quiet));
    (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
    duo.play();
    duo.pass(3.0);
    let voice = Voice::hear(&mut duo);
    let mut world = duo.host.world().clone();
    world.tick = voice.tick.checked_add_signed(after).unwrap();
    let moved = &mut world.pieces[5];
    moved.pos.x += if moved.pos.x > 0.0 { -5.0 } else { 5.0 };
    let parts = told_as(&world, voice.run);
    let guest = duo.guest.session.guest_mut_for_tests();
    for part in &parts {
        let part = guest.replica.read(part).unwrap();
        guest.replica.insert(0.0, part, false, false);
    }
    let start = duo.wire.net().now;
    let (mut noticed, mut stands, mut off) = (None, None, 0.0);
    let id = world.pieces[5].id;
    let astray = |duo: &Duo| {
        let place = |p: &Phone| {
            let mut pieces = p.world().pieces.iter();
            pieces.find(|p| p.id == id).map(|p| p.pos)
        };
        let places = (place(&duo.host), place(&duo.guest));
        places.0.zip(places.1).map_or(0.0, |(a, b)| a.distance(b))
    };
    while duo.wire.net().now < start + 5.0 {
        duo.pass(0.002);
        let now = duo.wire.net().now;
        let guest = &duo.guest.session.guest_for_tests().replica;
        if guest.distrusted().is_some() {
            noticed = noticed.or(Some(now));
            if guest.have().is_some() {
                stands = stands.or(Some(now));
            }
        }
        if astray(&duo) > 2.5 {
            off = now - start;
        }
    }
    assert!(duo.both(|p| *p == Phase::Playing));
    assert!(astray(&duo) < 0.5, "{}", astray(&duo));
    let needed = noticed.map(|n| stands.expect("it has one again") - n);
    (needed, off)
}

fn told_as(world: &World, run: u8) -> Vec<Vec<u8>> {
    let mut shelf = Shelf::default();
    shelf.put(world, run);
    encode_since(&shelf, world, None, InputReport::default(), PART)
}

/// A guest that has noticed says so, and all is told in full at once and not only after ninety ticks: within half a second it has a snapshot again
/// that the next ones can be told as changes to.
#[test]
fn whoever_notices_a_false_base_has_a_true_one_within_half_a_second() {
    for (name, carrier, weather) in [
        ("good Wi-Fi", Carrier::Wifi, CALM),
        ("bad Wi-Fi", Carrier::Wifi, ROUGH),
        ("Bluetooth", Carrier::Bluetooth, RADIO),
        ("poor Bluetooth", Carrier::Bluetooth, POOR),
    ] {
        let (mut needed, mut shown) = (Vec::new(), Vec::new());
        for seed in seeds(700) {
            for after in -6..=8 {
                let (secs, off) = put_right(seed, (carrier, weather), after);
                needed.extend(secs);
                shown.push(off);
            }
        }
        needed.sort_by(f64::total_cmp);
        shown.sort_by(f64::total_cmp);
        let worst = needed.last().copied().expect("some are noticed");
        println!(
            "{name}: {} of {} noticed, a whole snapshot again after {:.3} s, {worst:.3} at worst; a false place in the picture for {:.3} s at worst",
            needed.len(),
            shown.len(),
            needed[needed.len() / 2],
            shown[shown.len() - 1],
        );
        assert!(worst <= 0.5, "{name}: {needed:.3?}");
    }
}

/// Whatever number of a piece is another, on either side, in the checksum of its snapshot it shows.
#[test]
fn a_checksum_sees_every_number() {
    let world = busy_world(60);
    let changes: [fn(&mut World); 14] = [
        |w| w.pieces[3].pos.x += 0.01,
        |w| w.pieces[3].pos.y += 0.01,
        |w| w.pieces[3].vel.x += 0.1,
        |w| w.pieces[3].vel.y += 0.1,
        |w| w.pieces[5].y += 0.1,
        |w| w.pieces[5].vy += 0.1,
        |w| w.pieces[3].yaw += 0.02,
        |w| w.pieces[3].aim += 0.02,
        |w| w.pieces[3].phase += 0.1,
        |w| w.pieces[3].target ^= 1,
        |w| w.pieces[3].origin += 1,
        |w| w.pieces[3].id += 1000,
        |w| {
            w.pieces.pop();
        },
        |w| super::hostile::announce(w),
    ];
    let sum = |world: &World| {
        let mut shelf = Shelf::default();
        shelf.put(world, 1);
        let mut next = world.clone();
        next.tick += 2;
        shelf.put(&next, 1);
        let told = encode_since(
            &shelf,
            &next,
            Some(world.tick),
            InputReport::default(),
            100_000,
        );
        u16::from_le_bytes([told[0][14], told[0][15]])
    };
    let is = sum(&world);
    for (i, change) in changes.into_iter().enumerate() {
        let mut other = world.clone();
        change(&mut other);
        assert_ne!(sum(&other), is, "change {i}");
    }
}

// ------------------------------------------------------------------------------------------------------------------------------- once, and not again

/// The game stands still in the middle of an attack. The host's own word of the blow comes first, and when the game goes on the own clock comes to the
/// same attack: all of it is given once.
#[test]
fn a_blow_that_the_host_told_of_first_is_not_given_again() {
    for attack in [AttackKind::Swat, AttackKind::Slam] {
        let mut world = busy_world(1);
        let piece = world.pieces[0].id;
        let hear = |world: &World, replica: &mut Replica| {
            for part in told(world).1 {
                let part = replica.read(&part).unwrap();
                replica.insert(0.0, part, false, true);
            }
        };
        let winds = |t: u32| Mind::WindUp {
            attack,
            t: t as f32 * DT,
            total: 40.0 * DT,
        };
        (world.tick, world.pieces[0].mind) = (502, winds(2));
        let mut replica = phone_with(&world);
        for tick in (504..540).step_by(2) {
            (world.tick, world.pieces[0].mind) = (tick, winds(tick - 500));
            hear(&world, &mut replica);
        }
        // It stands still in the very tick in which it strikes, and everybody is shown as they are then.
        world.tick = 540;
        world.pieces[0].mind = Mind::Strike {
            attack,
            t: 0.0,
            total: 9.0 * DT,
        };
        hear(&world, &mut replica);
        let mut blow = vec![Event::Strike { piece, attack }];
        if attack == AttackKind::Slam {
            let pos = world.pieces[0].pos;
            blow.push(Event::Slammed { piece, pos });
        }
        replica.push_events(540, blow.clone(), 1);
        let (mut view, mut heard) = (world.clone(), Vec::new());
        let mut wait = |replica: &mut Replica, frames: u32| {
            for _ in 0..frames {
                replica.advance(DT as f64, 0.0, 6, false);
                replica.show(&mut view);
                replica.take_events(&mut heard);
            }
            heard.clone()
        };
        assert_eq!(wait(&mut replica, 80), blow);
        // It goes on, and the own clock is where the blow is.
        for own in 536..546 {
            replica.own = Some(own as f64);
            assert_eq!(wait(&mut replica, 1), blow, "{attack:?} at {own}");
        }
    }
}

/// The parts of one snapshot, cut in two ways and in any order, some of them twice: in the end it is whole and is what was told.
#[test]
fn a_tick_told_in_two_ways_comes_together_in_any_order() {
    let mut dice = Dice(77);
    let world = busy_world(150);
    let mut shelf = Shelf::default();
    shelf.put(&world, 1);
    let real = decode(&told_within(&shelf, &world, 100_000)[0]).unwrap();
    for round in 0..300 {
        let mut parts = Vec::new();
        for _ in 0..2 {
            parts.extend(told_within(&shelf, &world, 400 + dice.below(900)));
        }
        let mut guest = Shelf::new(1);
        // Each of the first way comes, and some of the second, or the other way about.
        while !parts.is_empty() {
            let i = dice.below(parts.len());
            let part = decode(&parts.swap_remove(i)).unwrap();
            guest.add(&part);
            assert!(guest.has(part.tick, part.lo, part.hi));
        }
        assert_eq!(guest.newest_whole(), Some(world.tick), "round {round}");
        assert!(guest.has(world.tick, 0, u32::MAX));
        assert_eq!(guest.records(world.tick), Some(&real.records[..]));
    }
}

fn told_within(shelf: &Shelf, world: &World, most: usize) -> Vec<Vec<u8>> {
    encode_since(shelf, world, None, InputReport::default(), most)
}
