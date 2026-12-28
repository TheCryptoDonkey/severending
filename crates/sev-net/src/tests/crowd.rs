//! What three guests cost, and what a bad one can do to the others.

use super::made::{Crowd, FULL};
use super::net::*;
use super::trouble::{event_and_view_are_sane, rubbish, Trough};
use crate::link::{Link, Listener};
use crate::session::Session;
use crate::wire::{Hello, Message, ToGuest, ToHost};
use crate::{Carrier, Phase};
use sev_sim::{PlayerInput, Scenario, World};
use std::collections::{BTreeMap, VecDeque};

const SECONDS: f64 = 20.0;

/// The fullest arena, with everybody flailing.
fn full_house(phones: usize, seed: u64, weather: Weather) -> Party {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            fill_to: 96,
            ..Default::default()
        }
    });
    let mut party = Party::new(phones, seed, weather, config(Scenario::Stress));
    party.play();
    party.pass(2.0);
    party
}

/// What each of one, two and three guests is sent, in kB a second, by weather: calm and rough.
fn sent_to_each(full: fn(usize, Weather) -> Party, look: fn(&World)) -> [[f64; 3]; 2] {
    let mut each = [[0.0; 3]; 2];
    for guests in 1..=3 {
        for (n, (name, weather)) in [("calm", CALM), ("rough", ROUGH)].into_iter().enumerate() {
            let mut party = full(1 + guests, weather);
            let before = party.phones[0].session.stats();
            let packed = party.phones[0].session.host_for_tests().packed;
            party.phones[0].cost = Some(Vec::new());
            let mut pieces = 0;
            for _ in 0..SECONDS as usize {
                party.pass(1.0);
                pieces += party.phones[0].world().pieces.len();
            }
            let after = party.phones[0].session.stats();
            let packed = party.phones[0].session.host_for_tests().packed - packed;
            let cost = party.phones[0].cost.take().unwrap();
            let sent = (after.bytes_out - before.bytes_out) as f64 / SECONDS / 1000.0;
            println!(
                "{guests} guests, {name}, {:.0} pieces: host sends {sent:.1} kB/s, {:.1} each, in {:.0} packets/s; packs {:.1} times a second; {:.0} us a tick",
                pieces as f64 / SECONDS,
                sent / guests as f64,
                (after.packets_out - before.packets_out) as f64 / SECONDS,
                packed as f64 / SECONDS,
                usual_and_high(cost).0 * 1e6
            );
            each[n][guests - 1] = sent / guests as f64;
            assert!(packed as f64 <= SECONDS * 60.0 + 1.0, "{packed} times");
            for phone in &party.phones[1..] {
                let (host, guest) = (party.phones[0].world(), phone.world());
                look(guest);
                assert!(host.tick - guest.tick < 25);
            }
        }
    }
    each
}

/// In bad weather each is told more, as what it has already is older. How many others there are makes no more difference than their samurai.
fn hardly_more_for_more(each: [[f64; 3]; 2]) {
    for all in each {
        let most = all.into_iter().fold(0.0, f64::max);
        let least = all.into_iter().fold(f64::MAX, f64::min);
        println!("{all:.1?}: {:.1} kB/s apart", most - least);
        assert!(most < 45.0 && most - least < 6.0, "{each:?}");
    }
}

/// The body of a snapshot is packed once a tick however many are listening, and each guest gets what a single one would. The more there are who cut, the
/// more pieces lie about in these games.
#[test]
fn what_each_guest_costs() {
    let full = |phones: usize, weather: Weather| full_house(phones, 60, weather);
    hardly_more_for_more(sent_to_each(full, |guest| {
        as_many_as_the_host(guest);
    }));
}

/// The same with the same pieces for all of them, doing the same: here nothing but the number of guests makes a difference.
#[test]
fn what_each_guest_costs_among_the_same_pieces() {
    let full = |phones: usize, weather: Weather| {
        script(|s| {
            *s = Script {
                harmless: true,
                crowd: Some(Crowd::Real),
                ..Default::default()
            }
        });
        let mut party = Party::new(phones, 60, weather, config(Scenario::Quiet));
        party.play();
        party.pass(2.0);
        party
    };
    let look = |guest: &World| {
        assert!(guest.pieces.len() >= FULL - 60);
        as_many_as_the_host(guest);
    };
    hardly_more_for_more(sent_to_each(full, look));
}

/// How far a phone is behind the host, and how much it is sent.
fn state_of(party: &mut Party, phones: &[usize]) -> Vec<(u32, f64)> {
    let start: Vec<u64> = phones
        .iter()
        .map(|&i| party.phones[i].session.stats().bytes_in)
        .collect();
    let mut worst = vec![0; phones.len()];
    for _ in 0..100 {
        party.pass(0.1);
        for (k, &i) in phones.iter().enumerate() {
            let lag = party.phones[0].world().tick - party.phones[i].world().tick;
            worst[k] = worst[k].max(lag);
            assert_eq!(party.phones[i].phase(), Phase::Playing);
        }
    }
    let rate = |k: usize, i: usize| {
        (party.phones[i].session.stats().bytes_in - start[k]) as f64 / 10_000.0
    };
    phones
        .iter()
        .enumerate()
        .map(|(k, &i)| (worst[k], rate(k, i)))
        .collect()
}

/// One guest on a dreadful link: slow and lossy, and then deaf without saying so. The other two get what they always did.
#[test]
fn a_slow_guest_does_not_hold_up_the_others() {
    let mut party = full_house(4, 71, CALM);
    let before = state_of(&mut party, &[1, 2]);
    let ticks = party.phones[0].world().tick;
    let dreadful = Weather {
        latency: 0.3,
        jitter: 0.1,
        loss: 0.3,
        twice: 0.0,
        rate: 12_000.0,
    };
    party.wire.net().special.push((3, dreadful));
    let slow = state_of(&mut party, &[1, 2]);
    party.wire.cut(3, true);
    let gone = state_of(&mut party, &[1, 2]);
    println!("ticks behind and kB/s of two guests: {before:?}, with a slow third {slow:?}, with a silent third {gone:?}");
    for k in 0..2 {
        assert!(slow[k].0 <= before[k].0 + 2 && gone[k].0 <= before[k].0 + 2);
        assert!((slow[k].1 - before[k].1).abs() < 4.0);
    }
    let ran = party.phones[0].world().tick - ticks;
    assert!((1195..=1205).contains(&ran), "{ran} ticks in 20 s");
}

/// How a rogue fills its link.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flood {
    None,
    /// Packets with its own session on them and rubbish inside.
    Rubbish,
    /// Good packets, each asking for something everybody has to be told about.
    Demands,
    /// Hellos from sixty strangers a frame, each somewhere else, so that the host works out a number for every one of them.
    Hellos,
    /// Coming back all the time, properly signed: over its own link and over new ones. Each time it is owed the whole world.
    Returns,
}

/// Everything the host does in ten seconds with a rogue in the third seat. Ticks, the median and the 99th percentile of a frame in seconds, and
/// how the two honest guests fare.
fn with_a_rogue(flood: Flood) -> (u32, f64, f64, Vec<(u32, f64)>) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            fill_to: 96,
            ..Default::default()
        }
    });
    let mut party = Party::new(3, 72, CALM, config(Scenario::Stress));
    party.wire.net().tape = Some(Vec::new());
    party.pass(1.0);
    let tape = party.wire.net().tape.take().unwrap();
    let mut rogue = Crow::joins(&mut party, 99);
    assert_eq!(party.names(0).len(), 4);
    party.all_ready();
    for _ in 0..50 {
        party.pass(0.1);
        rogue.hears();
    }
    assert!(party.all(|p| *p == Phase::Playing), "{:?}", party.phases());

    let mut dice = Dice(8);
    let start = party.phones[0].world().tick;
    let bytes = |p: &Party, i: usize| p.phones[i].session.stats().bytes_in;
    let before = [bytes(&party, 1), bytes(&party, 2)];
    party.phones[0].cost = Some(Vec::new());
    let mut worst = [0; 2];
    let mut strangers = Vec::new();
    for round in 0..600 {
        party.pass(1.0 / 60.0);
        let now = party.wire.net().now;
        rogue.hears();
        match flood {
            Flood::None => {}
            Flood::Rubbish => {
                let packets: Vec<Vec<u8>> = (0..400)
                    .map(|_| {
                        let mut packet = rubbish(&mut dice, &tape, round);
                        packet.truncate(1100);
                        if packet.len() >= 6 {
                            packet[2..6].copy_from_slice(&rogue.channel.session.to_le_bytes());
                        }
                        packet
                    })
                    .collect();
                party.wire.pour(8, packets);
            }
            Flood::Demands => {
                for i in 0..400 {
                    // Ready and not ready, which the others would have to hear of; never a pause, which is everybody's right.
                    rogue.says(ToHost::Ready(i % 2 == 0));
                }
                let packets: Vec<Vec<u8>> = (0..40)
                    .flat_map(|_| {
                        rogue.channel.hurry();
                        rogue.channel.packets(now, Vec::new(), true)
                    })
                    .collect();
                party.wire.pour(8, packets);
            }
            Flood::Returns => {
                strangers.clear();
                for i in 0..180 {
                    let session = 100_000 + round as u32 * 1000 + i;
                    rogue.hello.attempt += 1;
                    let mut hello = rogue.hello.clone();
                    hello.proof = Some(hello.signed(&rogue.token.unwrap(), session));
                    let packet = first_packet(session, hello);
                    if i < 120 {
                        rogue.link.send(&packet);
                    } else {
                        let mut link = party.wire.dial_as(8).unwrap();
                        link.send(&packet);
                        strangers.push(link);
                    }
                }
            }
            Flood::Hellos => {
                strangers.clear();
                for i in 0..60 {
                    let link = party.wire.dial_as(20 + i).unwrap();
                    let hello = Hello {
                        join: dice.next(),
                        attempt: 1,
                        ..rogue.hello.clone()
                    };
                    let packets = (0..6).map(|_| first_packet(round as u32, hello.clone()));
                    party.wire.pour(20 + i, packets);
                    strangers.push(link);
                }
            }
        }
        for (k, worst) in worst.iter_mut().enumerate() {
            let lag = party.phones[0].world().tick - party.phones[k + 1].world().tick;
            *worst = lag.max(*worst);
            assert_eq!(party.phones[k + 1].phase(), Phase::Playing, "{flood:?}");
        }
    }
    let ticks = party.phones[0].world().tick - start;
    let (usual, high) = usual_and_high(party.phones[0].cost.take().unwrap());
    let rate = |i: usize| (bytes(&party, i) - before[i - 1]) as f64 / 10_000.0;
    let honest = vec![(worst[0], rate(1)), (worst[1], rate(2))];
    (ticks, usual, high, honest)
}

#[test]
fn whoever_floods_does_not_slow_the_host() {
    let (ticks, usual, _, honest) = with_a_rogue(Flood::None);
    for flood in [
        Flood::Rubbish,
        Flood::Demands,
        Flood::Hellos,
        Flood::Returns,
    ] {
        let (flooded_ticks, frame, high, fare) = with_a_rogue(flood);
        println!(
            "{flood:?}: a frame takes {:.0} us instead of {:.0}, 99 of 100 under {:.0}; {flooded_ticks} ticks instead of {ticks}; the others {fare:?} instead of {honest:?}",
            frame * 1e6,
            usual * 1e6,
            high * 1e6
        );
        assert!(flooded_ticks.abs_diff(ticks) <= 2, "{flood:?}");
        assert!(high < LONGEST_FRAME, "{flood:?}: {high}");
        for (now, then) in fare.iter().zip(&honest) {
            assert!(now.0 <= then.0 + 2 && now.1 < then.1 + 4.0, "{flood:?}");
        }
    }
}

/// In the lobby everybody hears of every change of mind. One that changes it five times a frame is heard ten times a second, and after
/// that the honest ones can still start.
#[test]
fn a_guest_that_keeps_changing_its_mind_is_rationed() {
    let mut party = Party::new(3, 73, CALM, config(Scenario::Run));
    let mut rogue = Crow::joins(&mut party, 99);
    let before = party.phones[1].session.stats().bytes_in;
    for round in 0..600 {
        party.pass(1.0 / 60.0);
        let now = party.wire.net().now;
        rogue.hears();
        // An odd number, so that it ends every frame on another answer than the last.
        for i in 0..5 {
            let ready = (round + i) % 2 == 0;
            rogue.says(ToHost::Ready(ready));
        }
        let packets = rogue.channel.packets(now, Vec::new(), true);
        party.wire.pour(8, packets);
    }
    let rate = (party.phones[1].session.stats().bytes_in - before) as f64 / 10_000.0;
    println!("an honest guest hears {rate:.2} kB/s of it");
    assert!(rate < 2.5, "{rate} kB/s");
    assert!(party.all(|p| *p == Phase::Lobby));
    // It leaves, or is thrown out for not listening: either way the others can play.
    drop(rogue);
    party.pass(14.0);
    assert_eq!(party.names(0), ["Heron", "Otter", "Crane"]);
    party.play();
}

/// Hands out one link after another.
struct Doors(VecDeque<Trough>);

impl Listener for Doors {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        self.0.pop_front().map(|l| Box::new(l) as Box<dyn Link>)
    }
}

/// Rubbish on three links into one room at once, and rubbish about rooms of any size into a guest.
#[test]
fn a_hundred_thousand_bad_packets_in_a_room_of_four() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let mut party = Party::new(1, 80, CALM, config(Scenario::Run));
    party.wire.net().tape = Some(Vec::new());
    for _ in 0..3 {
        party.knock();
        party.pass(0.5);
    }
    // The recording has joining, a lobby that somebody leaves, a run, a dropout, a return and a pause in it.
    let extra = party.phones.pop().unwrap();
    drop(extra);
    party.pass(0.5);
    let back = party.phone(3, "Badger");
    party.phones.push(back);
    party.pass(1.0);
    party.play();
    party.pass(1.0);
    party.wire.cut(2, true);
    party.pass(3.0);
    party.wire.cut(2, false);
    party.pass(3.0);
    party.phones[1].session.pause();
    party.pass(0.5);
    let tape = party.wire.net().tape.take().unwrap();
    let secret = *party.phones[0].session.secret_for_tests();
    let (from_host, from_guests): (Vec<_>, Vec<_>) = tape
        .into_iter()
        .filter(|p| p.len() > 15)
        .partition(|p| from_host(p));
    let rooms = from_host.iter().filter(|p| holds_a_room(p)).count();
    assert!(rooms > 10 && from_guests.len() > 500);
    // What each phone said, by its session: of those that came in as somebody new, the three that said most.
    let mut sides: BTreeMap<[u8; 4], Vec<Vec<u8>>> = BTreeMap::new();
    for packet in &from_guests {
        let session = [packet[2], packet[3], packet[4], packet[5]];
        sides.entry(session).or_default().push(packet.clone());
    }
    let mut sides: Vec<Vec<Vec<u8>>> = sides.into_values().filter(|s| is_new(&s[0])).collect();
    sides.sort_by_key(|side| std::cmp::Reverse(side.len()));
    let said: Vec<usize> = sides.iter().map(Vec::len).collect();
    assert!(said[2] > 100, "{said:?}");

    let mut dice = Dice(5);
    let mut fed = 0;
    let (mut seated, mut playing) = (0, 0);
    while fed < 100_000 {
        let doors = [0, 1, 2].map(|k| Trough::of(who(&sides[k])));
        let to_guest = Trough::default();
        let mut host = Session::host_with(
            guest("Heron", 3),
            config(Scenario::Run),
            Some(Box::new(Doors(doors.clone().into()))),
            Carrier::Wifi,
            WATCHED,
        );
        let mut line = Some(to_guest.clone());
        let connect = Box::new(move || line.take().map(|l| Box::new(l) as Box<dyn Link>));
        let mut joined = Session::join_with(
            guest("Otter", 5),
            guest("Heron", 3),
            connect,
            Carrier::Wifi,
            WATCHED,
        );
        *host.secret_for_tests() = secret;
        joined.update(0.01, PlayerInput::default());
        host.set_ready(true);
        let honest = 20 + dice.below(300);
        for round in 0..400 {
            let session = joined.session_id_for_tests().to_le_bytes();
            for (door, side) in doors.iter().zip(&sides) {
                for i in 0..3 {
                    let at = round * 3 + i;
                    let packet = if round * 3 < honest {
                        side[at % side.len()].clone()
                    } else {
                        rubbish(&mut dice, side, at)
                    };
                    door.pour(packet);
                    fed += 1;
                }
            }
            for _ in 0..4 {
                let mut packet = if round < honest / 4 {
                    from_host[round % from_host.len()].clone()
                } else {
                    rubbish(&mut dice, &from_host, round * 4)
                };
                if packet.len() >= 6 && dice.below(20) != 0 {
                    packet[2..6].copy_from_slice(&session);
                }
                to_guest.pour(packet);
                fed += 1;
            }
            if round % 50 == 0 {
                host.play_again();
                host.resume();
                joined.play_again();
                joined.set_ready(true);
            }
            for s in [&mut host, &mut joined] {
                s.update(1.0 / 60.0, PlayerInput::default());
                event_and_view_are_sane(s);
            }
            seated = seated.max(host.view().seats.len());
            playing += (host.view().phase == Phase::Playing) as u32;
        }
    }
    println!("{fed} bad packets: up to {seated} seats taken, {playing} frames played");
    assert!(seated == 4 && playing > 200, "{seated} seated, {playing}");
}

fn hello_in(packet: &[u8]) -> Option<Hello> {
    let mut messages = super::links::messages(packet).into_iter();
    messages.find_map(|m| match crate::wire::read_message::<ToHost>(m) {
        Some(Message::Control(ToHost::Hello(hello))) => Some(hello),
        _ => None,
    })
}

/// Begins with the hello of somebody new who has the host's number.
fn is_new(packet: &[u8]) -> bool {
    hello_in(packet).is_some_and(|h| h.back.is_none() && h.echo.is_some())
}

/// The number of the phone that said this.
fn who(side: &[Vec<u8>]) -> usize {
    side.iter()
        .find_map(|p| hello_in(p))
        .map_or(0, |h| h.guest.crest as usize)
}

fn holds_a_room(packet: &[u8]) -> bool {
    super::links::messages(packet).iter().any(|m| {
        matches!(
            crate::wire::read_message::<ToGuest>(m),
            Some(Message::Control(ToGuest::Room { .. }))
        )
    })
}
