//! Findings of an independent review of the network code. Each test failed until its finding was dealt with: "Before" is what it showed then.
//! The last module held already.

use super::net::*;
use crate::lan::{dialler, UdpListener};
use crate::link::Link;
use crate::rules::REAL;
use crate::session::Session;
use crate::wire::{number, Header, Hello, ToHost, MAGIC, PROTOCOL};
use crate::{Carrier, Phase, Room};
use sev_sim::{PlayerInput, Scenario, Stance};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn peaceful() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
}

fn hello(join: u64, attempt: u32, back: Option<u64>) -> Hello {
    Hello {
        guest: guest("Crow", 7),
        back,
        join,
        attempt,
        gave_up: false,
        echo: None,
        proof: None,
    }
}

// --------------------------------------------------------------------------------------------------------------------------------- the lobby

/// Before: one packet with a made-up sender takes a seat, is answered with some 500 times as many bytes, and keeps the others from starting.
#[test]
fn an_address_that_never_answers_gets_no_seat() {
    let mut party = Party::new(2, 1, CALM, config(Scenario::Run));
    let packet = first_packet(7, hello(99, 1, None));
    let mut link = party.wire.dial_as(9).unwrap();
    link.send(&packet);
    party.pass(0.2);
    let seats = party.names(0).len();
    party.all_ready();
    party.pass(12.0);
    let answered: usize = std::iter::from_fn(|| link.recv()).map(|p| p.len()).sum();
    let playing = party.phones[0].world().tick > 300;
    println!(
        "{} bytes in, {answered} out, {seats} seats, playing: {playing}",
        packet.len()
    );
    assert_eq!(
        (seats, playing, answered <= 3 * packet.len()),
        (2, true, true)
    );
}

/// Before: in a full room anybody gets the seat of a phone that has been silent for a second and a half, and that phone is shut out.
#[test]
fn a_seat_in_a_full_room_is_kept_for_a_phone_that_is_away_for_two_seconds() {
    let mut party = Party::new(4, 2, CALM, config(Scenario::Run));
    party.wire.cut(2, true);
    let mut links = Vec::new();
    for i in 0..4 {
        let mut link = party.wire.dial_as(9).unwrap();
        link.send(&first_packet(50 + i, hello(500 + i as u64, 1, None)));
        links.push(link);
        party.pass(0.5);
    }
    party.wire.cut(2, false);
    party.pass(4.0);
    assert_eq!(party.phones[2].phase(), Phase::Lobby);
    assert_eq!(party.names(0), ["Heron", "Otter", "Crane", "Badger"]);
}

/// Before: while the others press "again" there is no moment at which the room takes anybody in, so a friend who left,
/// or whose app was restarted, never gets back in. The specification does not say whether they should.
#[test]
fn whoever_left_can_join_for_one_of_the_next_runs() {
    peaceful();
    script(|s| s.end_at = Some(200));
    let mut party = Party::new(4, 12, CALM, config(Scenario::Run));
    party.play();
    party.phones[3].session.leave();
    party.pass(0.5);
    let back = |party: &Party| {
        let view = party.phones[0].session.view();
        view.seats.iter().any(|s| s.guest.crest == 3 && !s.gone)
    };
    let (mut tries, mut runs) = (0, 0);
    while runs < 5 && !back(&party) {
        party.pass(0.2);
        if matches!(party.phones[3].phase(), Phase::Closed(_)) {
            party.phones[3] = party.phone(3, "Badger");
            tries += 1;
        }
        let friends = &mut party.phones[..3];
        if friends.iter().all(|p| p.phase() == Phase::Results) {
            runs += 1;
            party.pass(1.0);
            let friends = &mut party.phones[..3];
            friends.iter_mut().for_each(|p| p.session.play_again());
        }
    }
    assert!(back(&party), "refused {tries} times over {runs} runs");
}

// ------------------------------------------------------------------------------------------------------------------------------- the socket

/// A room on a real socket, at the frame rate of a phone.
struct Table {
    host: Session,
    at: SocketAddr,
    last: Instant,
}

impl Table {
    fn new() -> Table {
        let (listener, addr) = UdpListener::open().unwrap();
        let door = Some(Box::new(listener) as _);
        let config = config(Scenario::Quiet);
        Table {
            host: Session::host_with(guest("Heron", 0), config, door, Carrier::Wifi, REAL),
            at: SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port())),
            last: Instant::now(),
        }
    }

    fn joiner(&self) -> Session {
        let room = Room::at(self.at);
        let host = room.host.clone();
        Session::join_with(guest("Otter", 1), host, dialler(&room), Carrier::Wifi, REAL)
    }

    /// The guest speaks first, so whatever was sent before this call is ahead of it in the host's socket. Seconds the host took.
    fn frame(&mut self, guest: &mut Session) -> f64 {
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        guest.update(dt, PlayerInput::default());
        let start = worked();
        self.host.update(dt, PlayerInput::default());
        let cost = worked() - start;
        std::thread::sleep(Duration::from_millis(16));
        cost
    }
}

/// A link that can go deaf and dumb.
struct Fickle {
    link: Box<dyn Link>,
    deaf: Arc<AtomicBool>,
}

impl Link for Fickle {
    fn send(&mut self, packet: &[u8]) {
        if !self.deaf.load(Ordering::Relaxed) {
            self.link.send(packet);
        }
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        let packet = self.link.recv();
        packet.filter(|_| !self.deaf.load(Ordering::Relaxed))
    }
    fn is_open(&self) -> bool {
        self.link.is_open()
    }
}

/// Somebody else on the network: not the address the honest phones have.
fn elsewhere() -> UdpSocket {
    UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), 0)).unwrap()
}

/// Rewritten: all senders share one socket, and what does not fit in it is gone before the host sees it. So up to nearly a full one a frame
/// (221 of these here) a guest stays in, although its packets come behind all of them. Beyond that it may drop out, as with any bad radio; the
/// host's frame stays short, and once it is over the guest is back in its seat. On a very busy computer the flood ends after five seconds: a guest
/// that is out for ten has lost its run, and that is not what is asked here.
#[test]
fn a_stranger_that_floods_pushes_a_guest_out_for_no_longer_than_it_lasts() {
    let mut table = Table::new();
    let mut guest = table.joiner();
    let start = Instant::now();
    while guest.view().phase != Phase::Playing {
        // Once: it is not heard more than ten times a second, and dropped if too much is waiting.
        let me = guest.view().me as usize;
        if guest.view().phase == Phase::Lobby && !guest.view().seats[me].ready {
            guest.set_ready(true);
        }
        table.host.set_ready(true);
        table.frame(&mut guest);
        assert!(start.elapsed().as_secs() < 30);
    }
    let (stranger, mut packet) = (elsewhere(), [0x5a; 60]);
    packet[0] = MAGIC;
    let mut costs = Vec::new();
    for (packets, frames) in [(200, 180), (1000, 240)] {
        let (mut out, flood) = (0, Instant::now());
        for frame in 0..frames {
            if flood.elapsed().as_secs() >= 5 {
                println!("the flood ends after {frame} frames");
                break;
            }
            for _ in 0..packets {
                stranger.send_to(&packet, table.at).unwrap();
            }
            costs.push(table.frame(&mut guest));
            let phase = table.host.view().phase;
            out += (phase != Phase::Playing) as u32;
            assert!(packets > 200 || out == 0, "after {frame} frames: {phase:?}");
        }
        println!("{packets} a frame: {out} frames of {frames} without the guest");
    }
    let (usual, high) = usual_and_high(costs);
    println!(
        "a frame takes {:.0} us, 99 of 100 under {:.0}",
        usual * 1e6,
        high * 1e6
    );
    assert!(high < LONGEST_FRAME, "{high} s");
    let over = Instant::now();
    while [&table.host, &guest].map(|s| s.view().phase) != [Phase::Playing; 2] {
        table.frame(&mut guest);
        assert!(over.elapsed().as_secs() < 12);
    }
}

/// Before: the host remembers 24 addresses. One phone with 64 sockets and ten small packets a millisecond uses them all, and nobody new gets
/// in, nor does a guest that comes back over a new socket.
#[test]
fn a_stranger_with_many_addresses_does_not_keep_others_out() {
    let mut table = Table::new();
    let (at, stop) = (table.at, Arc::new(AtomicBool::new(false)));
    let told = stop.clone();
    let flood = std::thread::spawn(move || {
        let sockets: Vec<UdpSocket> = (0..64).map(|_| elsewhere()).collect();
        let (mut sent, start) = (0, Instant::now());
        while !told.load(Ordering::Relaxed) {
            while sent < start.elapsed().as_millis() as usize * 10 {
                let _ = sockets[sent % 64].send_to(&[MAGIC, PROTOCOL, 1, 1, 1, 1], at);
                sent += 1;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    });
    // One that has a seat comes back over a new socket, from an address the host has never seen.
    let deaf = Arc::new(AtomicBool::new(false));
    let (told, room) = (deaf.clone(), Room::at(at));
    let (host, mut dial) = (room.host.clone(), dialler(&room));
    let connect = Box::new(move || {
        let (link, deaf) = (dial()?, told.clone());
        // Only the first is ever cut off.
        told.store(false, Ordering::Relaxed);
        Some(Box::new(Fickle { link, deaf }) as Box<dyn Link>)
    });
    let mut back = Session::join_with(guest("Crane", 2), host, connect, Carrier::Wifi, REAL);
    let start = Instant::now();
    let until = |table: &mut Table, back: &mut Session, phase: Phase| {
        while back.view().phase != phase {
            table.frame(back);
            assert!(start.elapsed().as_secs() < 20, "{:?}", back.view().phase);
        }
    };
    until(&mut table, &mut back, Phase::Lobby);
    deaf.store(true, Ordering::Relaxed);
    until(&mut table, &mut back, Phase::Connecting);
    until(&mut table, &mut back, Phase::Lobby);
    assert_eq!(back.view().me, 1);
    back.leave();
    for _ in 0..10 {
        table.frame(&mut back);
    }
    // Now and then one is lucky.
    let mut ends = Vec::new();
    while ends.len() < 4 && ends.iter().all(|p| *p == Phase::Lobby) {
        let mut guest = table.joiner();
        while guest.view().phase == Phase::Connecting {
            table.frame(&mut guest);
        }
        ends.push(guest.view().phase);
        guest.leave();
        for _ in 0..10 {
            table.frame(&mut guest);
        }
    }
    stop.store(true, Ordering::Relaxed);
    flood.join().unwrap();
    assert_eq!(ends, [Phase::Lobby; 4]);
}

// --------------------------------------------------------------------------------------------------------------- those who can hear the air

/// Before: a hello with the guest's own address on it, without any proof, makes its samurai kneel; one a second keeps it down four fifths of
/// the time.
#[test]
fn a_hello_without_proof_does_not_make_a_samurai_kneel() {
    peaceful();
    let mut party = Party::new(4, 3, CALM, config(Scenario::Run));
    party.play();
    party.pass(2.0);
    let host = party.phones[0].session.host_for_tests();
    let (room, join) = (host.room(), host.join_ids()[0]);
    let secret = *party.phones[0].session.secret_for_tests();
    let mut kneeling = 0;
    for i in 0..10 {
        let mut forged = hello(join, 1_000_000 + i, Some(room));
        // The number travels in clear, so it is no proof.
        forged.echo = Some(number(&secret, "phone 1", join));
        let forged = first_packet(900 + i, forged);
        party.wire.pour(1, [forged]);
        for _ in 0..50 {
            party.pass(0.02);
            let samurai = &party.phones[0].world().players[1];
            kneeling += matches!(samurai.stance, Stance::Away { .. }) as u32;
        }
    }
    assert_eq!(kneeling, 0, "of 500");
}

// ------------------------------------------------------------------------------------------------------------------------ a guest's manners

/// Before: a guest that has said goodbye and has bowed out can still stop the run of the others.
#[test]
fn whoever_has_left_cannot_pause_the_run() {
    peaceful();
    let mut party = Party::new(3, 5, CALM, config(Scenario::Run));
    let mut bad = Crow::joins(&mut party, 80);
    party.all_ready();
    bad.lives(&mut party, 5.0);
    bad.says(ToHost::Bye);
    bad.lives(&mut party, 12.0);
    assert!(party.phones[0].session.view().seats[3].gone);
    assert!(party.all(|p| *p == Phase::Playing));
    bad.says(ToHost::Pause);
    bad.lives(&mut party, 0.5);
    assert!(
        party.all(|p| *p == Phase::Playing),
        "{:?}",
        party.phones[1].phase()
    );
}

/// Before: the agreed result is the lowest that any guest has confirmed. One that confirms nothing throws away everybody's when the host leaves.
#[test]
fn a_guest_that_confirms_nothing_does_not_spoil_the_result() {
    peaceful();
    let mut party = Party::new(3, 9, CALM, config(Scenario::Run));
    let mut bad = Crow::joins(&mut party, 80);
    party.all_ready();
    bad.lives(&mut party, 3.6);
    for i in 0..600 {
        party.pass(1.0 / 60.0);
        let mut packet = Vec::new();
        let header = Header {
            session: bad.channel.session,
            seq: 5000 + i,
            ack: None,
            ack_delay: 0,
            from_host: false,
            messages: 0,
            lossy: false,
        };
        header.write(&mut packet);
        bad.link.send(&packet);
    }
    let played = party.phones[0].world().score.ticks;
    party.phones[0].session.leave();
    party.pass(1.0);
    let kept = party.phones[1].world().score.ticks;
    assert!(played > 600 && kept + 120 > played, "{kept} of {played}");
}

// ------------------------------------------------------------------------------------------------------------------- phones that contradict

/// Before: whoever ran out of time and asks for another run while the others still play is told that the room is full, and has lost the seat.
#[test]
fn asking_for_another_run_too_early_does_not_cost_the_seat() {
    peaceful();
    let mut party = Party::new(4, 6, CALM, config(Scenario::Run));
    party.play();
    party.wire.cut(2, true);
    party.pass(13.0);
    party.wire.cut(2, false);
    party.pass(3.0);
    assert_eq!(party.phones[2].phase(), Phase::Interrupted);
    party.phones[2].session.play_again();
    party.pass(3.0);
    let phase = party.phones[2].phase();
    assert!(!matches!(phase, Phase::Closed(_)), "{phase:?}");
}

/// Before: a phone that comes back during a pause is on its feet on the host and still kneeling everywhere else, until somebody resumes.
#[test]
fn a_phone_that_comes_back_during_a_pause_looks_the_same_to_everybody() {
    peaceful();
    let mut party = Party::new(4, 10, CALM, config(Scenario::Run));
    party.play();
    party.wire.cut(1, true);
    party.pass(3.0);
    party.phones[3].session.pause();
    party.pass(0.5);
    party.wire.cut(1, false);
    party.pass(4.0);
    let kneels = |p: &Phone| matches!(p.world().players[1].stance, Stance::Away { .. });
    let seen: Vec<bool> = party.phones.iter().map(kneels).collect();
    assert!(seen.iter().all(|k| *k == seen[0]), "{seen:?}");
}

// --------------------------------------------------------------------------------------------------------------------- parts changing hands

/// This one holds: a piece may get another `origin` while it lives, whatever is lost on the way.
mod hands {
    use super::*;
    use crate::replica::Replica;
    use crate::snapshot::{decode, encode, InputReport};
    use sev_sim::cut::shape_of;
    use sev_sim::{Event, Mind, Parts, Piece, RunConfig, Shape, Sim, World, ZombieKind, DT};
    use std::collections::BTreeMap;

    const SEAMS: [(Parts, Parts); 7] = [
        (Parts::HEAD_TORSO, Parts::LEGS),
        (Parts::HEAD_TORSO, Parts::ARM_L),
        (Parts::HEAD_TORSO, Parts::ARM_R),
        (Parts::ARM_L, Parts::PALM_L),
        (Parts::ARM_R, Parts::PALM_R),
        (Parts::PALM_L, Parts::FINGERS_L),
        (Parts::PALM_R, Parts::FINGERS_R),
    ];

    /// One byte is all of a zombie; the sum says whether anything is there twice.
    fn all_whole(world: &World) -> bool {
        let mut sums: BTreeMap<u32, (u16, u16)> = BTreeMap::new();
        for p in &world.pieces {
            let sum = sums.entry(p.origin).or_default();
            *sum = (sum.0 | p.parts.0, sum.1 + p.parts.0);
        }
        sums.values().all(|s| *s == (0xff, 0xff))
    }

    /// A guest that loses a quarter of everything, a part of a snapshot at a time, and gets the rest late and out of order.
    struct Far {
        dice: Dice,
        replica: Replica,
        shown: World,
        flying: Vec<(f64, Vec<u8>)>,
        wrong: u32,
    }

    impl Far {
        fn new(seed: u64, world: &World) -> Far {
            let mut replica = Replica::new();
            let parts = encode(world, 1, InputReport::default(), 400);
            for (i, part) in parts.iter().enumerate() {
                replica.insert(0.0, decode(part).unwrap(), i == 0, true);
            }
            Far {
                dice: Dice(seed),
                replica,
                shown: world.clone(),
                flying: Vec::new(),
                wrong: 0,
            }
        }

        fn frame(&mut self, step: u32, world: &World) {
            let now = step as f64 * DT as f64;
            if step.is_multiple_of(2) {
                for part in encode(world, 1, InputReport::default(), 400) {
                    let due = now + 0.04 + self.dice.unit() * 0.08;
                    if self.dice.unit() >= 0.25 {
                        self.flying.push((due, part));
                    }
                }
            }
            self.flying.sort_by(|a, b| a.0.total_cmp(&b.0));
            while self.flying.first().is_some_and(|f| f.0 <= now) {
                let part = decode(&self.flying.remove(0).1).unwrap();
                self.replica.insert(now, part, false, true);
            }
            self.replica.advance(DT as f64, now, 2, true);
            self.replica.show(&mut self.shown);
            self.wrong += !all_whole(&self.shown) as u32;
        }
    }

    /// The real rules, with everybody's legs next to somebody else's body.
    #[test]
    fn strangers_that_join_are_shown_whole_at_one_part_lost_in_four() {
        let (mut joins, mut swaps) = (0, 0);
        for seed in 0..10 {
            let mut sim = Sim::new(RunConfig {
                seed,
                players: 2,
                ..config(Scenario::Run)
            });
            let away = glam::vec2(12.0, 9.0);
            sim.world_mut()
                .players
                .iter_mut()
                .for_each(|p| p.pos = away);
            let torso = Parts::ALL.without(Parts::LEGS);
            for z in 0..10u32 {
                let mut origin = None;
                for (parts, spot, y) in [(torso, z, -3.0), (Parts::LEGS, (z + 3) % 10, -1.5)] {
                    let at = glam::vec2(-12.0 + spot as f32 * 1.2, y);
                    let id = sim.spawn_zombie(ZombieKind::Boxer, at, 0.0);
                    let p = sim.world_mut().pieces.last_mut().unwrap();
                    (p.parts, p.shape, p.mind) = (parts, shape_of(parts), Mind::Roam);
                    p.origin = *origin.get_or_insert(id);
                }
            }
            let mut far = Far::new(seed, sim.world());
            let mut owners: BTreeMap<u32, u32> = BTreeMap::new();
            for step in 1..1500 {
                for p in &mut sim.world_mut().players {
                    (p.pos, p.balance, p.shield) = (away, 3, 1.0);
                }
                sim.step(&[]);
                let joined = |e: &&Event| matches!(e, Event::Joined { .. });
                joins += sim.events().iter().filter(joined).count();
                for p in &sim.world().pieces {
                    let before = owners.insert(p.id, p.origin);
                    swaps += before.is_some_and(|o| o != p.origin) as u32;
                }
                far.frame(step, sim.world());
            }
            assert_eq!(far.wrong, 0, "seed {seed}");
        }
        println!("{joins} joins, {swaps} parts changed hands");
        assert!(swaps > 30, "{swaps}");
    }

    fn cut(world: &mut World, dice: &mut Dice, next: &mut u32) {
        let i = dice.below(world.pieces.len());
        let whole = world.pieces[i].parts;
        let there = |s: &&(Parts, Parts)| whole.has(s.0) && whole.has(s.1);
        let seams: Vec<Parts> = SEAMS.iter().filter(there).map(|s| s.1).collect();
        if seams.is_empty() || world.pieces.len() >= 96 {
            return;
        }
        // Whatever hangs on what is cut off goes with it.
        let mut off = seams[dice.below(seams.len())];
        for (up, down) in SEAMS {
            if off.has(up) && whole.has(down) {
                off = off.with(down);
            }
        }
        let tumble = |p: &mut Piece, parts: Parts| {
            (p.parts, p.shape) = (parts, shape_of(parts));
            p.mind = Mind::Tumble {
                t: 0.0,
                total: 0.75,
            };
        };
        let mut part = world.pieces[i].clone();
        part.id = *next;
        *next += 1;
        tumble(&mut part, off);
        tumble(&mut world.pieces[i], whole.without(off));
        world.pieces.push(part);
    }

    /// The same steps as `join` in the rules, for the first strangers that fit.
    fn join(world: &mut World, dice: &mut Dice) -> bool {
        let n = world.pieces.len();
        let first = dice.below(n * n);
        for k in 0..n * n {
            let (b, p) = ((first + k) % (n * n) / n, (first + k) % n);
            let (body, part) = (&world.pieces[b], &world.pieces[p]);
            let calm = body.mind == Mind::Roam && part.mind == Mind::Roam;
            let fits = |s: &(Parts, Parts)| body.parts.has(s.0) && part.parts.has(s.1);
            let free = calm && b != p && body.parts.0 & part.parts.0 == 0;
            if !free || body.origin == part.origin || !SEAMS.iter().any(fits) {
                continue;
            }
            let (ours, theirs, parts) = (body.origin, part.origin, part.parts);
            let swapped = |q: &Piece| q.origin == ours && q.parts == parts;
            let Some(x) = world.pieces.iter().position(swapped) else {
                continue;
            };
            world.pieces[x].origin = theirs;
            let body = &mut world.pieces[b];
            body.parts = body.parts.with(parts);
            body.shape = shape_of(body.parts);
            body.mind = match body.shape {
                Shape::Whole => Mind::Tripped { t: 0.3, total: 1.2 },
                _ => Mind::Tumble { t: 0.0, total: 0.4 },
            };
            world.pieces.swap_remove(p);
            return true;
        }
        false
    }

    /// Six cuts and as many swaps a second among forty zombies, so that three and more of them are in it at once.
    #[test]
    fn chains_of_swaps_and_cuts_are_shown_whole_at_one_part_lost_in_four() {
        let mut swaps = 0;
        for seed in 0..10 {
            let mut dice = Dice(seed);
            let mut world = crate::snapshot::tests::busy_world(40);
            world.tick = 100;
            for p in &mut world.pieces {
                (p.origin, p.parts, p.shape) = (p.id, Parts::ALL, Shape::Whole);
                (p.kind, p.mind, p.vel) = (ZombieKind::Boxer, Mind::Roam, glam::Vec2::ZERO);
                p.legs = p.kind;
            }
            let mut next = 40;
            (0..60).for_each(|_| cut(&mut world, &mut dice, &mut next));
            let mut far = Far::new(seed + 100, &world);
            for step in 1..1800 {
                world.tick = 100 + step;
                for p in &mut world.pieces {
                    if let Mind::Tumble { t, total } | Mind::Tripped { t, total } = &mut p.mind {
                        *t += DT;
                        if *t >= *total {
                            p.mind = Mind::Roam;
                        }
                    }
                }
                if step < 1500 && dice.unit() < 0.1 {
                    cut(&mut world, &mut dice, &mut next);
                }
                if step < 1500 && dice.unit() < 0.1 {
                    swaps += join(&mut world, &mut dice) as u32;
                }
                assert!(all_whole(&world));
                far.frame(step, &world);
            }
            assert_eq!(far.wrong, 0, "seed {seed}");
            let owners = |w: &World| {
                let all = w.pieces.iter().map(|p| (p.id, (p.origin, p.parts.0)));
                all.collect::<BTreeMap<_, _>>()
            };
            assert_eq!(owners(&world), owners(&far.shown), "the same in the end");
        }
        println!("{swaps} parts changed hands");
        assert!(swaps > 500, "{swaps}");
    }
}

// ------------------------------------------------------------------------------------------------------------------------- the second look

/// What was found when the changes above were reviewed in turn. Each of these failed until its finding was dealt with.
mod second {
    use super::*;
    use crate::channel::Channel;
    use crate::wire::{read_challenge, Nonce};
    use crate::Closed;

    /// The number for this phone and join id. Asking for it takes no seat.
    fn asks(party: &mut Party, phone: usize, join: u64) -> Nonce {
        let mut link = party.wire.dial_as(phone).unwrap();
        link.send(&first_packet(3, hello(join, 1, None)));
        party.pass(0.1);
        let mut heard = std::iter::from_fn(|| link.recv());
        heard.find_map(|p| read_challenge(&p)).unwrap().1
    }

    /// Says hello with the number, and the rest in the same packet.
    fn all_at_once(party: &Party, session: u32, number: Nonce, rest: ToHost) -> Crow {
        let mut crow = Crow::new(&party.wire, 9, 5);
        (crow.hello.echo, crow.hello.attempt) = (Some(number), 2);
        let now = party.wire.net().now;
        crow.channel = Channel::new(session, false, now);
        crow.says(ToHost::Hello(crow.hello.clone()));
        crow.says(rest);
        let packets = crow.channel.packets(now, Vec::new(), true);
        assert_eq!(packets.len(), 1);
        crow.link.send(&packets[0]);
        crow
    }

    /// Before: hello and goodbye in one packet stop a countdown. One such packet every two and a half seconds keeps a room from ever starting, and
    /// the host never sees anybody it could remove.
    #[test]
    fn whoever_comes_and_goes_at_once_does_not_keep_a_room_from_starting() {
        peaceful();
        let mut party = Party::new(3, 220, CALM, config(Scenario::Run));
        let number = asks(&mut party, 9, 5);
        party.all_ready();
        let (mut packets, mut seen) = (0, 0);
        while packets < 24 && party.phones[0].phase() != Phase::Playing {
            all_at_once(&party, 1000 + packets, number, ToHost::Bye);
            packets += 1;
            for _ in 0..150 {
                party.pass(1.0 / 60.0);
                seen += (party.names(0).len() > 3) as u32;
            }
        }
        assert!(
            party.phones[0].phase() == Phase::Playing,
            "{packets} packets in a minute, somebody to be seen in {seen} frames: {:?}",
            party.phases()
        );
    }

    /// Before: hello and "ready" in one packet do not stop the countdown. The run starts with more seats than samurai, still counts as a run of two,
    /// and ends for both friends when the one who slipped in says goodbye.
    #[test]
    fn nobody_slips_into_a_run_that_is_about_to_start() {
        peaceful();
        let mut party = Party::new(2, 200, CALM, config(Scenario::Run));
        let number = asks(&mut party, 9, 5);
        party.all_ready();
        party.pass(0.5);
        assert!(party.all(|p| matches!(p, Phase::Countdown(_))));
        let mut crow = all_at_once(&party, 77, number, ToHost::Ready(true));
        crow.lives(&mut party, 6.0);
        let view = party.phones[0].session.view();
        let (seats, samurai) = (view.seats.len(), view.world.players.len());
        crow.says(ToHost::Bye);
        crow.lives(&mut party, 0.5);
        let after = party.phases();
        assert!(
            seats == samurai && after == [Phase::Playing; 2],
            "{seats} seats, {samurai} samurai, then {after:?}"
        );
    }

    /// Before: a guest may come back over its own link as often as it likes, and gets the whole world each time. 120 small packets a frame make the
    /// host's frame more than ten times as long. Before the changes it was rationed like everything else a guest asks for.
    #[test]
    fn a_guest_that_comes_back_all_the_time_does_not_slow_the_host() {
        peaceful();
        script(|s| s.fill_to = 96);
        let mut party = Party::new(3, 210, CALM, config(Scenario::Run));
        let mut crow = Crow::joins(&mut party, 80);
        party.all_ready();
        crow.lives(&mut party, 6.0);
        assert!(party.all(|p| *p == Phase::Playing));
        party.phones[0].cost = Some(Vec::new());
        for round in 0..200u32 {
            for i in 0..120 {
                let session = 100_000 + round * 1000 + i;
                crow.hello.attempt += 1;
                crow.hello.proof = Some(crow.hello.signed(&crow.token.unwrap(), session));
                crow.link.send(&first_packet(session, crow.hello.clone()));
            }
            party.pass(1.0 / 60.0);
        }
        let (usual, high) = usual_and_high(party.phones[0].cost.take().unwrap());
        assert!(high < LONGEST_FRAME, "{usual} s, 99 of 100 under {high}");
    }

    /// Before: over Bluetooth only the join id was known, and leaving the room screen and joining again makes a new one. The phone that was removed
    /// was back in its seat three seconds later. Now the link says which phone it comes from. One that cannot say (`nameless`, as this test had it
    /// at first) leaves nothing to know that phone by.
    #[test]
    fn a_phone_that_was_removed_over_bluetooth_stays_out() {
        let mut duo = Duo::new(230, CALM, Carrier::Bluetooth, config(Scenario::Run));
        assert!(duo.pass_until(4.0, |d| d.guest.phase() == Phase::Lobby));
        duo.host.session.remove(1);
        duo.pass(2.0);
        assert_eq!(duo.guest.phase(), Phase::Closed(Closed::Removed));
        let dial = duo.wire.dialler();
        let (me, host) = (guest("Otter", 1), guest("Heron", 0));
        let again = Session::join_with(me, host, dial, Carrier::Bluetooth, WATCHED);
        duo.guest = Phone::new(again, 9, 1.0 / 61.7);
        duo.pass(3.0);
        assert_eq!(duo.guest.phase(), Phase::Closed(Closed::Removed));
    }
}
