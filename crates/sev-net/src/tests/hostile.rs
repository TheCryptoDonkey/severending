//! What another phone may send, whoever made it: two million messages, half of them noise and half real ones with something wrong in them, given to
//! everything that reads.

use super::made::Crowd;
use super::net::Dice;
use crate::record::Record;
use crate::replica::Replica;
use crate::snapshot::{
    decode, encode, encode_since, own_bytes, read, tests::busy_world, InputReport, Part, Shelf,
    PART,
};
use crate::wire::{
    control, event_is_sane, event_messages, read_challenge, read_message, read_refusal,
    snapshot_message, Header, Inputs, Message, NumberedAction, ToGuest, ToHost,
};
use glam::Vec2;
use sev_sim::cut::shape_of;
use sev_sim::{
    Action, AttackKind, Circle, Event, Mind, Piece, RunConfig, Samurai, Stance, Way, World,
};

/// Whoever draws or plays it counts on all of this.
pub fn piece_is_sane(p: &Piece) -> bool {
    let near = |v: f32| v.is_finite() && v.abs() <= 100.0;
    let numbers = [p.pos.x, p.pos.y, p.y, p.vel.x, p.vel.y, p.vy];
    let turns = [p.yaw, p.aim, p.phase];
    let time = match p.mind {
        Mind::Roam | Mind::Held { .. } => true,
        Mind::Arrive { t } | Mind::Drum { t } => t.is_finite() && t >= 0.0,
        Mind::Tumble { t, total }
        | Mind::Tripped { t, total }
        | Mind::WindUp { t, total, .. }
        | Mind::Strike { t, total, .. }
        | Mind::Recover { t, total }
        | Mind::Away { t, total } => total > 0.0 && total <= 60.0 && (0.0..=total).contains(&t),
    };
    numbers.into_iter().all(near)
        && turns.into_iter().all(|v| v.abs() < 3.2)
        && time
        && p.parts.0 != 0
        && p.shape == shape_of(p.parts)
        && p.target < 4
        && (!p.homeward || p.mind == Mind::Roam)
}

pub fn way_is_sane(w: &Way) -> bool {
    (2..=5).contains(&w.count)
        && w.points.iter().all(|p| p.abs().max_element() <= 64.0)
        && w.half > 0.0
        && w.half <= 4.0
        && (1..=512).contains(&w.ticks)
}

pub fn circle_is_sane(c: &Circle) -> bool {
    c.at.abs().max_element() <= 64.0 && c.radius > 0.0 && c.radius <= 8.0
}

/// What is told of a piece stays in the range of its bits, however often a little is added to it.
fn is_in_range(p: &Piece) -> bool {
    p.pos.abs().max_element() <= 64.0
        && p.vel.abs().max_element() <= 12.8
        && (0.0..8.0).contains(&p.y)
        && p.vy.abs() <= 12.8
}

fn part_is_sane(part: &Part) -> bool {
    let ids: Vec<u32> = part.records.iter().map(|r| r.id).collect();
    ids.len() <= 512
        && ids.windows(2).all(|w| w[0] < w[1])
        && ids.iter().all(|id| (part.lo..=part.hi).contains(id))
        && part.pieces().all(|p| piece_is_sane(&p) && is_in_range(&p))
        && part.ways().all(|w| way_is_sane(&w))
        && part.circles().all(|c| circle_is_sane(&c))
        && part
            .records
            .iter()
            .filter_map(Record::place)
            .all(|p| p.abs().max_element() <= 64.0)
}

/// Everything announced that can be: ways of every length and circles.
pub fn announce(world: &mut World) {
    let tick = world.tick;
    for (i, p) in world.pieces.iter().enumerate().filter(|p| p.0 % 6 == 0) {
        let bend = |k: usize| p.pos + Vec2::new(k as f32 * 2.0, (k % 2) as f32);
        world.ways.push(Way {
            piece: p.id,
            points: std::array::from_fn(bend),
            count: 2 + (i / 6 % 4) as u8,
            half: 0.6,
            from: tick + 40,
            ticks: 72,
        });
        world.circles.push(Circle {
            piece: p.id,
            at: p.pos,
            radius: 2.5,
            lands: tick + 60,
        });
    }
    // Whoever else winds up has been pushed off their place, a little or as far as can be told.
    for (i, p) in world.pieces.iter().enumerate() {
        let off = [0.3, 1.5, 100.0][i % 3];
        world.places.push((p.id, p.pos - Vec2::new(off, 0.0)));
    }
}

/// Real ones of every sort, and the snapshots that some of them are told as changes to.
struct Real {
    shelf: Shelf,
    parts: Vec<Vec<u8>>,
    others: Vec<Vec<u8>>,
}

fn real() -> Real {
    let mut world = busy_world(0);
    let mut shelf = Shelf::default();
    let mut parts = Vec::new();
    let report = InputReport {
        epoch: 3,
        last_input: Some(900),
        last_action: 4,
        margin: -2,
    };
    for (n, tick) in (100..180).step_by(8).enumerate() {
        world.tick = tick;
        world.pieces.clone_from(&Crowd::Worst.at(tick).0);
        if n % 2 == 0 {
            // As many as make a last part of a few pieces: hardly any noise is taken for a longer one.
            world.pieces.extend(busy_world(63).pieces);
        }
        (world.ways, world.circles, world.places) = Default::default();
        announce(&mut world);
        shelf.put(&world, 1);
        for back in [None, Some(8), Some(24)] {
            let base = back.and_then(|b| tick.checked_sub(b));
            parts.extend(encode_since(&shelf, &world, base, report, PART));
        }
    }
    let mut others = Vec::new();
    let events: Vec<Event> = (0..1400)
        .flat_map(|t| Crowd::Real.at(t).1.clone())
        .collect();
    for some in events.chunks(12).take(200) {
        others.extend(event_messages(150, some));
    }
    others.extend(parts.iter().take(40).map(|p| snapshot_message(true, p)));
    let room = ToGuest::Room {
        seats: Vec::new(),
        you: 1,
        config: RunConfig::default(),
    };
    others.extend([control(&room), control(&ToHost::Pause)]);
    let action = |num| NumberedAction {
        num,
        seq: 500 + num,
        action: Action::Roll,
    };
    for have in [None, Some(170)] {
        let inputs = Inputs {
            epoch: 3,
            newest: 510,
            mvs: vec![[3, -90]; 10],
            actions: (0..5).map(action).collect(),
            have,
        };
        others.push(inputs.write());
    }
    Real {
        shelf,
        parts,
        others,
    }
}

/// Gives it to everything that reads. Says whether it was let in as a part of a snapshot.
fn swallow(bytes: &[u8], shelf: &Shelf) -> Option<Part> {
    let _ = (read_refusal(bytes), read_challenge(bytes));
    let _ = Header::read(bytes);
    if let Some(inputs) = Inputs::read(bytes) {
        assert!(inputs.mvs.len() <= 10 && inputs.actions.len() <= 6);
    }
    let _ = read_message::<ToHost>(bytes);
    match read_message::<ToGuest>(bytes) {
        Some(Message::Events(_, events)) => assert!(events.iter().all(event_is_sane)),
        Some(Message::Control(told)) => {
            told.checked();
        }
        _ => {}
    }
    let part = read(bytes, shelf)?;
    let odd = part
        .pieces()
        .find(|p| !(piece_is_sane(p) && is_in_range(p)));
    assert!(part_is_sane(&part), "{odd:?}");
    Some(part)
}

#[test]
fn two_million_bad_messages() {
    let Real {
        shelf,
        parts,
        others,
    } = real();
    assert!(parts.len() > 60 && others.len() > 100);
    for part in &parts {
        assert!(swallow(part, &shelf).is_some());
        for cut in 0..part.len() {
            assert!(swallow(&part[..cut], &shelf).is_none(), "cut off at {cut}");
        }
    }
    let mut dice = Dice(6);
    let pick = |dice: &mut Dice| match dice.below(4) {
        0 => others[dice.below(others.len())].clone(),
        _ => parts[dice.below(parts.len())].clone(),
    };
    let (mut replica, mut view) = (Replica::new(), busy_world(0));
    let (mut noise, mut altered, mut shown) = (0, 0, 0);
    for n in 0..2_000_000u32 {
        let mut bytes = pick(&mut dice);
        if n % 2 == 0 {
            // Noise, mostly behind a head that is taken seriously.
            bytes.truncate([0, 1, 14, 16, 160][dice.below(5)]);
            let length = if dice.below(4) == 0 { 1100 } else { 60 };
            bytes.extend((0..dice.below(length)).map(|_| dice.next() as u8));
        } else {
            for _ in 0..1 + dice.below(3) {
                let i = dice.below(bytes.len());
                match dice.below(6) {
                    0 => bytes[i] = [0, 0xff, 0x7f, 0x80][dice.below(4)],
                    1 => bytes[i] = dice.next() as u8,
                    2 => _ = bytes.remove(i),
                    3 => bytes.insert(i, dice.next() as u8),
                    _ => bytes[i] ^= 1 << dice.below(8),
                }
                if bytes.is_empty() {
                    break;
                }
            }
        }
        let Some(part) = swallow(&bytes, &shelf) else {
            continue;
        };
        *if n % 2 == 0 { &mut noise } else { &mut altered } += 1;
        // Now and then a phone gets to see it: all sorts of ticks and ranges, in any order.
        if dice.below(8) == 0 {
            let reset = dice.below(5_000) == 0;
            replica.insert(n as f64 / 6000.0, part, reset, true);
            if dice.below(20) == 0 {
                replica.advance(0.016, n as f64 / 6000.0, 2, true);
                replica.own = (n % 3 != 0).then_some(replica.newest as f64 + 5.0);
                replica.show(&mut view);
                let odd = view.pieces.iter().find(|p| !piece_is_sane(p));
                assert!(odd.is_none(), "{odd:?}");
                assert!(view.ways.iter().all(way_is_sane));
                assert!(view.circles.iter().all(circle_is_sane));
                let (snapshots, pieces) = replica.weight();
                assert!(
                    snapshots <= 64 && pieces <= 64 * 512,
                    "{snapshots} {pieces}"
                );
                shown += 1;
            }
        }
    }
    println!("let in as sound: {noise} of noise, {altered} of altered ones; {shown} looked at");
    assert!(noise > 100 && altered > 100_000 && shown > 500);
}

/// Every number that stands for nothing refuses the message it is in.
#[test]
fn unknown_numbers_are_refused() {
    let mut world = busy_world(1);
    world.pieces[0].mind = Mind::WindUp {
        attack: AttackKind::Swat,
        t: 0.0,
        total: 0.5,
    };
    let mut shelf = Shelf::default();
    shelf.put(&world, 0);
    let part = encode_since(&shelf, &world, None, InputReport::default(), PART).remove(0);
    let globals = u16::from_le_bytes([part[14], part[15]]) as usize;
    // Behind the count: the id in 5 bits, one for the origin, seven parts, one for split hands, the kind, one for the legs, the target, the phase,
    // the place, the yaw, one each for speed and height.
    let piece = 16 + globals + 2;
    let (parts_at, state_at) = (5 + 1, 5 + 1 + 7 + 1 + 3 + 1 + 2 + 6 + 30 + 9 + 1);
    let state_at = state_at
        + if world.pieces[0].legs != world.pieces[0].kind {
            3
        } else {
            0
        };
    let moving = world.pieces[0].vel.length() > 0.05;
    let raised = world.pieces[0].y > 0.0;
    let state_at = state_at + if moving { 16 } else { 0 } + 1 + if raised { 17 } else { 0 };
    let with = |at: usize, bits: usize, number: usize| {
        let mut bytes = part.clone();
        for i in 0..bits {
            let (byte, bit) = (piece + (at + i) / 8, (at + i) % 8);
            bytes[byte] = bytes[byte] & !(1 << bit) | ((number >> i & 1) as u8) << bit;
        }
        read(&bytes, &shelf)
    };
    let as_it_is = with(state_at, 5, 4).expect("a wind-up is number four");
    assert_eq!(as_it_is.records, read(&part, &shelf).unwrap().records);
    for attack in 0..32 {
        let read = with(state_at + 5, 5, attack);
        assert_eq!(read.is_some(), attack < 17, "attack {attack}");
    }
    assert!((11..32).all(|state| with(state_at, 5, state).is_none()));
    assert!(with(parts_at, 7, 0).is_none(), "a piece of nothing");
}

/// A samurai's numbers are sent only if they are not nought. Each is told to the last bit or, if it makes no sense, not believed; whatever the byte in
/// front claims and wherever it is cut short.
#[test]
fn a_samurai_that_makes_no_sense_is_not_believed() {
    let world = busy_world(3);
    let first = |world: &sev_sim::World| encode(world, 1, InputReport::default(), PART).remove(0);
    let put = |s: &mut Samurai, which: usize, v: f32| {
        let all = [
            &mut s.vel.x,
            &mut s.vel.y,
            &mut s.y,
            &mut s.vy,
            &mut s.shield,
            &mut s.rescue,
            &mut s.pos.x,
            &mut s.pos.y,
            &mut s.yaw,
        ];
        *all.into_iter().nth(which).unwrap() = v;
    };
    for seat in 0..2 {
        for which in 0..9 {
            for bad in [
                f32::NAN,
                -f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                1e30,
                -1000.0,
                f32::MAX,
            ] {
                let mut world = world.clone();
                put(&mut world.players[seat], which, bad);
                assert!(decode(&first(&world)).is_none(), "{which}: {bad}");
            }
            for good in [-0.0, f32::MIN_POSITIVE / 4.0, 0.1, -7.25] {
                let mut world = world.clone();
                put(&mut world.players[seat], which, good);
                let told = decode(&first(&world)).unwrap().globals.unwrap();
                assert_eq!(
                    format!("{:?}", told.players),
                    format!("{:?}", world.players),
                    "{which}: {good}"
                );
            }
        }
    }
    let sane = |bytes: &[u8]| {
        let Some(globals) = decode(bytes).and_then(|p| p.globals) else {
            return false;
        };
        assert!((2..=4).contains(&globals.players.len()));
        for s in &globals.players {
            let all = [
                s.vel.x, s.vel.y, s.y, s.vy, s.shield, s.rescue, s.pos.x, s.pos.y, s.yaw,
            ];
            assert!(
                all.iter().all(|v| v.is_finite() && v.abs() < 1000.0),
                "{s:?}"
            );
            if let Stance::Slash { t, centre, .. } = s.stance {
                assert!(t.is_finite() && centre.is_finite());
            }
        }
        true
    };
    let good = first(&world);
    assert!(sane(&good));
    // The head, the length, the report and how many there are come before the first samurai.
    let at = 14 + 2 + own_bytes(&InputReport::default()).len() + 1;
    let mut read = 0;
    for what in 0..=255 {
        let mut bytes = good.clone();
        bytes[at] = what;
        read += sane(&bytes) as u32;
    }
    let len = u16::from_le_bytes([good[14], good[15]]) as usize;
    for cut in 0..len {
        let mut bytes = good.clone();
        bytes.drain(16 + cut..16 + len);
        bytes[14..16].copy_from_slice(&(cut as u16).to_le_bytes());
        assert!(!sane(&bytes), "cut to {cut} of {len}");
        assert!(!sane(&good[..16 + cut]));
    }
    let (mut dice, mut through) = (Dice(77), 0u32);
    let many = std::env::var("SEV_NET_MANY").map_or(400_000, |n| n.parse().unwrap());
    for _ in 0..many {
        let mut bytes = good.clone();
        for _ in 0..1 + dice.below(4) {
            bytes[16 + dice.below(len)] = dice.next() as u8;
        }
        through += sane(&bytes) as u32;
    }
    println!("{read} of 256 first bytes could be read, and {through} of {many} at random");
    assert!(through > 1000);
}
