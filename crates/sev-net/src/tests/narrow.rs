//! Radios that carry less than a full place asks for: everybody has their turn, and what matters most is heard in time.

use super::net::*;
use crate::channel::Channel;
use crate::remote::Remote;
use crate::snapshot::tests::busy_world;
use crate::snapshot::{
    decode, encode, encode_from, own_bytes, pack_globals, InputReport, Shelf, PART,
};
use crate::wire::{event_messages, Hello};
use crate::{Carrier, Phase};
use sev_sim::bot::Bot;
use sev_sim::{Event, Scenario, TICK_HZ};
use std::collections::{BTreeMap, BTreeSet};

/// Places that change in every snapshot, told a part at a time: every turn is somebody's, and nobody waits for longer than about as many turns as
/// there are parts.
#[test]
fn turns_come_round_however_the_place_changes() {
    let mut dice = Dice(5);
    let hello = Hello {
        guest: guest("Otter", 5),
        back: None,
        join: 1,
        attempt: 1,
        gave_up: false,
        echo: None,
        proof: None,
    };
    let (mut channel, mut other) = (Channel::new(1, true, 0.0), Channel::new(1, false, 0.0));
    for i in 0..20 {
        let t = i as f64;
        for p in channel.packets(t, Vec::new(), true) {
            other.receive(t + 0.4, &p);
        }
        for p in other.packets(t + 0.4, Vec::new(), true) {
            channel.receive(t + 0.8, &p);
        }
    }
    assert!(channel.rtt().unwrap() > 0.7);
    let wire = Wire::new(1, CALM);
    let mut remote = Remote::new(
        &hello,
        [0; 16],
        wire.dial_as(1).unwrap(),
        channel,
        Carrier::Bluetooth,
    );
    let mut last: BTreeMap<u32, u32> = BTreeMap::new();
    let (mut ids, mut next): (Vec<u32>, u32) = ((0..180).collect(), 180);
    let mut worst = 0;
    for turn in 0..3000 {
        for _ in 0..dice.below(6) {
            if ids.len() > 60 {
                ids.remove(dice.below(ids.len()));
            }
        }
        for _ in 0..dice.below(6) {
            if ids.len() < 220 {
                ids.push(next);
                next += 1 + dice.below(3) as u32;
            }
        }
        let mut world = busy_world(ids.len() as u32);
        for (p, id) in world.pieces.iter_mut().zip(&ids) {
            p.id = *id;
        }
        world.tick = 1000 + turn;
        let mut shelf = Shelf::default();
        shelf.put(&world, 1);
        let (globals, own) = (pack_globals(&world), own_bytes(&InputReport::default()));
        let part = remote.next_turn(world.tick, |from, samurai| {
            let globals = samurai.then_some(&globals[..]);
            encode_from(from, &shelf, world.tick, globals, own.len(), PART)
        });
        let part = part.expect("there is always a turn");
        let part = decode(&part.for_guest(&own)).expect("it can be read");
        let parts = encode(&world, 1, InputReport::default(), PART);
        last.retain(|id, _| ids.binary_search(id).is_ok());
        for id in &ids {
            let from = last.entry(*id).or_insert(turn);
            if (part.lo..=part.hi).contains(id) {
                *from = turn + 1;
            } else {
                let wait = (turn + 1 - *from) as usize * 10 / parts.len();
                if wait > worst.max(20) {
                    println!(
                        "turn {turn}: {id} waits since {from}, {} parts, now {}..={}",
                        parts.len(),
                        part.lo,
                        part.hi
                    );
                }
                worst = worst.max(wait);
            }
        }
    }
    println!(
        "the longest wait was {:.1} times round",
        worst as f64 / 10.0
    );
    // Once round, and a little for what comes in between. With every part told twice running it is 2.0.
    assert!(worst <= 12, "{worst}");
}

/// What the host says of the partner's own samurai, of the score and of the inputs it has used is in one part alone. In a fight over a narrow radio that
/// part has its turn like the others.
#[test]
fn the_part_with_the_own_samurai_has_its_turn() {
    let mut bad = Vec::new();
    for rate in [2_000.0, 3_000.0] {
        for seed in 0..4 {
            script(|s| {
                *s = Script {
                    no_knockdowns: true,
                    fill_to: 150,
                    ..Default::default()
                }
            });
            let weather = Weather {
                latency: 0.03,
                rate,
                ..CALM
            };
            let mut duo = Duo::new(
                90 + seed,
                weather,
                Carrier::Bluetooth,
                config(Scenario::Stress),
            );
            let mut bots = [Bot::new(0, seed, 20), Bot::new(1, seed + 50, 20)];
            duo.play();
            let (mut worst, mut off) = (0, 0.0f32);
            for i in 0..60 * TICK_HZ {
                for (phone, bot) in [&mut duo.host, &mut duo.guest].into_iter().zip(&mut bots) {
                    let input = bot.input(phone.world());
                    phone.thumb.hold = Some(input.mv);
                    phone.thumb.tap = phone.thumb.tap.or(input.action);
                }
                duo.pass(1.0 / 60.0);
                if i > 5 * TICK_HZ {
                    let guest = duo.guest.session.guest_for_tests();
                    let known = guest.replica.newest_score().map_or(0, |s| s.ticks);
                    worst = worst.max(duo.host.world().score.ticks.saturating_sub(known));
                    off = off.max(duo.guest.session.drift().unwrap().last);
                }
            }
            println!("{rate} B/s, seed {seed}: at most {worst} ticks old, put right by {off:.2} m");
            if worst > 300 {
                bad.push((rate, seed, worst));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Seconds within which a word is heard over 2,000 bytes a second. They are not enough for all there is to tell of a fight: what messages take is not
/// there for the pieces. It was decided that these come first: a cut is heard within a few seconds, and a pause usually within two and a half. In twelve
/// games of a minute the slowest cut took 4.5 s, and one pause 3.0: all of the place goes before it, so that both phones stop at the same picture.
/// Bluetooth between two phones is reckoned to carry fifteen times as much.
const A_FEW: f64 = 6.0;

/// A place that is kept at so many pieces, and two bots in it, over a radio that carries `rate` bytes a second.
fn narrow(rate: f64, seed: u64, pieces: usize) -> (Duo, [Bot; 2]) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            fill_to: pieces,
            ..Default::default()
        }
    });
    let weather = Weather {
        latency: 0.03,
        rate,
        ..CALM
    };
    let config = config(Scenario::Stress);
    let mut duo = Duo::new(seed, weather, Carrier::Bluetooth, config);
    duo.play();
    let n = seed % 10;
    (duo, [Bot::new(0, n, 20), Bot::new(1, n + 50, 20)])
}

/// What a fight over such a radio came to: ticks and seconds at the most.
#[derive(Clone, Copy, Debug, Default)]
struct Fight {
    /// From a cut on the host until the partner hears of it.
    cut: f64,
    cuts: usize,
    /// Times the partner's own samurai was hurt: the word of that goes twice.
    hurts: usize,
    /// From the host's pause until the partner stops.
    pause: f64,
    /// How old the word is on the partner's own samurai, the score and the inputs used, and that on the piece that has waited longest.
    own: u32,
    oldest: u32,
    unknown: u32,
    rtt_ms: u32,
    behind: i64,
    /// Without a packet from the other phone, on either.
    silent: f64,
    /// Links made, and phases gone through, beyond what a run takes that nothing disturbs.
    links: usize,
    phases: usize,
    sent: f64,
}

impl Fight {
    fn or_worse(self, b: Fight) -> Fight {
        Fight {
            cut: self.cut.max(b.cut),
            cuts: self.cuts + b.cuts,
            hurts: self.hurts + b.hurts,
            pause: self.pause.max(b.pause),
            own: self.own.max(b.own),
            oldest: self.oldest.max(b.oldest),
            unknown: self.unknown.max(b.unknown),
            rtt_ms: self.rtt_ms.max(b.rtt_ms),
            behind: self.behind.max(b.behind),
            silent: self.silent.max(b.silent),
            links: self.links + b.links,
            phases: self.phases + b.phases,
            sent: self.sent.max(b.sent),
        }
    }
}

fn fight(rate: f64, seed: u64, pieces: usize, seconds: u32) -> Fight {
    let (mut duo, mut bots) = narrow(rate, seed, pieces);
    let mut all = Fight::default();
    let (links, phases) = (duo.wire.links_made(), duo.guest.phases.len());
    let (mut seen, mut heard) = (duo.host.events.len(), duo.guest.events.len());
    let mut open: Vec<(f64, Event)> = Vec::new();
    let mut since: BTreeMap<u32, u32> = BTreeMap::new();
    let mut last = [(0, duo.wire.net().now); 2];
    let before = duo.host.session.stats().bytes_out;
    for i in 0..seconds * TICK_HZ {
        for (phone, bot) in [&mut duo.host, &mut duo.guest].into_iter().zip(&mut bots) {
            let input = bot.input(phone.world());
            phone.thumb.hold = Some(input.mv);
            phone.thumb.tap = phone.thumb.tap.or(input.action);
        }
        duo.pass(1.0 / 60.0);
        let now = duo.wire.net().now;
        for event in &duo.host.events[seen..] {
            if matches!(event, Event::Cut { .. }) {
                open.push((now, *event));
            }
            all.hurts += matches!(
                event,
                Event::Hurt { player: 1, .. } | Event::Tripped { player: 1, .. }
            ) as usize;
        }
        seen = duo.host.events.len();
        for event in &duo.guest.events[heard..] {
            if let Some(i) = open.iter().position(|o| o.1 == *event) {
                open.remove(i);
                all.cuts += 1;
            }
        }
        heard = duo.guest.events.len();
        // Those not yet heard count as well.
        let waits = open.iter().map(|o| now - o.0);
        all.cut = waits.fold(all.cut, f64::max);
        for (phone, last) in [&duo.host, &duo.guest].into_iter().zip(&mut last) {
            let packets = phone.session.stats().packets_in;
            if packets != last.0 {
                *last = (packets, now);
            }
            all.silent = all.silent.max(now - last.1);
        }
        let host = duo.host.world();
        let here: BTreeSet<u32> = host.pieces.iter().map(|p| p.id).collect();
        since.retain(|id, _| here.contains(id));
        let guest = duo.guest.session.guest_for_tests();
        for id in here {
            let from = *since.entry(id).or_insert(host.tick);
            // Until it has settled after the start nothing is asked of it.
            if i > 9 * TICK_HZ {
                let word = guest.replica.tracks.get(&id).and_then(|t| t.last.as_ref());
                match word {
                    Some((tick, _)) => all.oldest = all.oldest.max(host.tick - tick),
                    None => all.unknown = all.unknown.max(host.tick - from),
                }
            }
        }
        if i > 9 * TICK_HZ {
            let known = guest.replica.newest_score().map_or(0, |s| s.ticks);
            all.own = all.own.max(host.score.ticks.saturating_sub(known));
            for phone in [&duo.host, &duo.guest] {
                all.rtt_ms = all.rtt_ms.max(phone.session.view().rtt_ms.unwrap_or(0));
            }
            let behind = host.tick as i64 - duo.guest.world().tick as i64;
            all.behind = all.behind.max(behind);
        }
    }
    all.sent = (duo.host.session.stats().bytes_out - before) as f64 / seconds as f64;
    all.links = duo.wire.links_made() - links;
    all.phases = duo.guest.phases.len() - phases;
    duo.host.session.pause();
    let start = duo.wire.net().now;
    duo.pass_until(30.0, |d| matches!(d.guest.phase(), Phase::Paused { .. }));
    all.pause = duo.wire.net().now - start;
    all
}

/// Kept at 120 pieces, with two bots that cut all they can: how long the partner waits for what matters, at the worst of a few games.
/// `SEV_NET_SEEDS` for more.
#[test]
fn what_matters_most_is_heard_in_time_on_a_narrow_radio() {
    let mut bad = Vec::new();
    for (rate, cut, pause) in [
        (2_000.0, A_FEW, 2.5),
        (3_000.0, 3.0, 2.0),
        (5_000.0, 3.0, 2.0),
        (10_000.0, 1.0, 1.0),
        (30_000.0, 1.0, 1.0),
    ] {
        let games: Vec<Fight> = seeds(70).map(|seed| fight(rate, seed, 120, 60)).collect();
        let mut pauses: Vec<f64> = games.iter().map(|g| g.pause).collect();
        pauses.sort_by(f64::total_cmp);
        let usual = pauses[pauses.len() / 2];
        let games = games.into_iter().reduce(Fight::or_worse);
        let all = games.expect("there were games");
        println!("{rate} B/s: a pause usually takes {usual:.2} s, and at the worst {all:.2?}");
        println!("{rate} B/s: all the pauses, s: {pauses:.2?}");
        assert!(all.cuts > 500);
        let heard = all.cut < cut && usual < pause && all.pause < pause + 1.0;
        if !heard || all.rtt_ms > 1500 || all.behind > 180 {
            bad.push((rate, all));
        }
    }
    assert!(bad.is_empty(), "{bad:.2?}");
}

/// Ten minutes of that over the narrowest: the link never goes, nobody is silent for a second, and nothing grows.
#[test]
fn a_narrow_radio_stays_up_for_ten_minutes() {
    let all = fight(2_000.0, 75, 120, 600);
    println!("{all:.2?}");
    assert_eq!((all.links, all.phases), (0, 0), "{all:?}");
    assert!(all.silent < 1.0 && all.rtt_ms <= 1500 && all.behind <= 180);
    assert!(all.cut < A_FEW && all.pause < 3.5, "{all:?}");
}

/// Only what the partner has heard counts as agreed: a part that goes without the score confirms none, however soon it is heard.
#[test]
fn no_score_is_agreed_that_the_partner_has_not_heard() {
    for rate in [2_000.0, 5_000.0] {
        let (mut duo, mut bots) = narrow(rate, 81, 120);
        let mut agreed = 0;
        for i in 0..40 * TICK_HZ {
            for (phone, bot) in [&mut duo.host, &mut duo.guest].into_iter().zip(&mut bots) {
                let input = bot.input(phone.world());
                phone.thumb.hold = Some(input.mv);
                phone.thumb.tap = phone.thumb.tap.or(input.action);
            }
            duo.pass(1.0 / 60.0);
            let host = duo.host.session.host_for_tests();
            agreed = host.remote_for_tests(0).agreed.ticks;
            let guest = duo.guest.session.guest_for_tests();
            let known = guest.replica.newest_score().map_or(0, |s| s.ticks);
            assert!(
                agreed <= known,
                "{rate} B/s, frame {i}: {agreed} agreed, {known} known"
            );
        }
        assert!(agreed > 30 * TICK_HZ, "{agreed}");
    }
}

/// Longer words than fit next to a part of a snapshot wait for room below. On a narrow radio that is always being told of pieces there has to be room
/// some time: everything that cannot get lost comes in its order, so all later ones wait behind the first.
#[test]
fn a_long_message_gets_through_a_narrow_radio() {
    let mut worst = Vec::new();
    for rate in [2_000.0, 5_000.0, 10_000.0, 18_000.0, 30_000.0] {
        for long in [30, 200, 490] {
            script(|s| (s.no_knockdowns, s.fill_to) = (true, 96));
            let weather = Weather {
                latency: 0.03,
                rate,
                ..CALM
            };
            let mut duo = Duo::new(61, weather, Carrier::Bluetooth, config(Scenario::Stress));
            duo.play();
            duo.pass(8.0);
            let mut waits = Vec::new();
            for _ in 0..6 {
                duo.pass(0.37);
                let mark = Event::OfferEnter { player: 3 };
                let tick = duo.host.world().tick;
                let message = event_messages(tick, &vec![mark; long / 2]).remove(0);
                let before = duo.guest.events.len();
                duo.host
                    .session
                    .host_mut_for_tests()
                    .says_for_tests(&message);
                let start = duo.wire.net().now;
                duo.pass_until(15.0, |d| d.guest.events[before..].contains(&mark));
                waits.push(duo.wire.net().now - start);
            }
            let most = waits.iter().copied().fold(0.0, f64::max);
            println!("{rate} B/s, {} bytes: {waits:.2?}", 5 + long / 2 * 2);
            worst.push((rate, long, most));
        }
    }
    let most = |rate: f64| if rate < 3_000.0 { A_FEW } else { 3.0 };
    let bad: Vec<_> = worst.into_iter().filter(|w| w.2 > most(w.0)).collect();
    assert!(bad.is_empty(), "rate, bytes, seconds: {bad:?}");
}
