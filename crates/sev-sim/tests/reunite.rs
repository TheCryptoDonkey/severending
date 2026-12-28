//! Left alone, loose pieces of one kind of zombie put themselves together again, whoever they came from.

mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::tune::*;
use sev_sim::*;

const TORSO: Parts = Parts(Parts::ALL.0 & !Parts::LEGS.0);
const AT: Vec2 = Vec2::new(-6.0, 2.0);

/// Loose pieces lying still, each given as (which zombie, kind, parts, where). What is left over of each zombie lies far away, in a heap
/// that nothing can use. The samurai is 15 m off.
fn scene(pieces: &[(usize, ZombieKind, Parts, Vec2)]) -> (Sim, Vec<PieceId>) {
    let mut s = sim(1, Scenario::Run, 1);
    s.world_mut().players[0].pos = vec2(9.0, 2.0);
    let mut ids = Vec::new();
    let mut origins: Vec<Option<PieceId>> = vec![None; 8];
    let mut add = |s: &mut Sim, z: usize, kind, parts, at| {
        let id = s.spawn_zombie(kind, at, 0.0);
        let p = s.world_mut().pieces.last_mut().unwrap();
        (p.parts, p.shape) = (parts, cut::shape_of(parts));
        p.origin = *origins[z].get_or_insert(id);
        // Those far off stay put; the others are free to go.
        p.mind = if at.x.abs() < 18.0 { Mind::Roam } else { Mind::Recover { t: 0.0, total: 1e9 } };
        id
    };
    for &(z, kind, parts, at) in pieces {
        ids.push(add(&mut s, z, kind, parts, at));
    }
    (s, ids)
}

/// Runs a while with the samurai standing where they are, and says what was joined.
fn joined(s: &mut Sim, secs: u32) -> Vec<PieceId> {
    let at = s.world().players[0].pos;
    let mut all = Vec::new();
    for _ in 0..secs * TICK_HZ {
        let me = &mut s.world_mut().players[0];
        (me.pos, me.shield, me.balance) = (at, 1.0, 3);
        s.step(&[]);
        all.extend(s.events().iter().filter_map(|e| match e {
            Event::Joined { piece } => Some(*piece),
            _ => None,
        }));
    }
    all
}

fn whole_again(s: &Sim) {
    let mut masks = std::collections::BTreeMap::new();
    for p in &s.world().pieces {
        let m: &mut u16 = masks.entry(p.origin).or_default();
        assert_eq!(*m & p.parts.0, 0, "two of the same in one zombie");
        *m |= p.parts.0;
    }
    assert!(masks.values().all(|&m| m == Parts::ALL.0), "{masks:?}");
}

fn piece(s: &Sim, id: PieceId) -> &Piece {
    s.world().pieces.iter().find(|p| p.id == id).expect("still there")
}

use ZombieKind::{Boxer, Shuffler};

#[test]
fn a_strangers_legs_will_do_if_it_is_the_same_kind() {
    // Zombie 0's torso here and its legs far off; zombie 1's legs here and its torso far off.
    let (mut s, ids) = scene(&[
        (0, Boxer, TORSO, AT),
        (1, Boxer, Parts::LEGS, AT + vec2(3.0, 0.0)),
        (1, Boxer, TORSO, vec2(-20.0, -14.0)),
        (0, Boxer, Parts::LEGS, vec2(-20.0, 14.0)),
    ]);
    let (a, b) = (piece(&s, ids[0]).origin, piece(&s, ids[1]).origin);
    assert!(joined(&mut s, 8).contains(&ids[0]));
    assert_eq!((piece(&s, ids[0]).parts, piece(&s, ids[0]).origin), (Parts::ALL, a));
    assert_eq!(piece(&s, ids[3]).origin, b, "its old legs have changed owners");
    whole_again(&s);
}

#[test]
fn another_kind_never_does() {
    let (mut s, _) = scene(&[
        (0, Boxer, TORSO, AT),
        (1, Shuffler, Parts::LEGS, AT + vec2(2.0, 0.0)),
        (1, Shuffler, TORSO, vec2(-20.0, -14.0)),
        (0, Boxer, Parts::LEGS, vec2(-20.0, 14.0)),
    ]);
    // The far ones are more than a seek apart, so nothing at all can happen.
    assert!(joined(&mut s, 8).is_empty());
}

#[test]
fn its_own_part_wins_at_the_same_distance() {
    let (mut s, ids) = scene(&[
        (1, Boxer, Parts::LEGS, AT + vec2(3.0, 0.0)),
        (0, Boxer, TORSO, AT),
        (0, Boxer, Parts::LEGS, AT - vec2(3.0, 0.0)),
        (1, Boxer, TORSO, vec2(-20.0, -14.0)),
    ]);
    joined(&mut s, 8);
    assert_eq!(piece(&s, ids[1]).parts, Parts::ALL);
    assert_eq!(piece(&s, ids[0]).parts, Parts::LEGS, "the stranger's are still lying there");
    whole_again(&s);
}

/// The stranger's arm goes on, and its owner is owed what the body lacked, in however many pieces that lies about.
#[test]
fn a_whole_arm_against_an_arm_and_a_hand_apart_is_no_matter() {
    let hand = Parts::PALM_L.with(Parts::FINGERS_L);
    let arm = Parts::ARM_L.with(hand);
    let rest = Parts::ALL.without(Parts::LEGS).without(arm);
    let (mut s, ids) = scene(&[
        (0, Boxer, rest, AT),
        (1, Boxer, arm, AT + vec2(2.0, 0.0)),
        (1, Boxer, rest, vec2(-20.0, -14.0)),
        (0, Boxer, Parts::ARM_L, vec2(-20.0, 14.0)),
        (0, Boxer, hand, vec2(20.0, -14.0)),
        (0, Boxer, Parts::LEGS, vec2(20.0, 14.0)),
        (1, Boxer, Parts::LEGS, vec2(20.0, 0.0)),
    ]);
    let stranger = piece(&s, ids[1]).origin;
    assert_eq!(joined(&mut s, 8), [ids[0]]);
    assert_eq!((piece(&s, ids[3]).origin, piece(&s, ids[4]).origin), (stranger, stranger));
    whole_again(&s);
}

#[test]
fn nobody_joins_near_a_samurai_and_a_couple_breaks_up_when_one_comes() {
    let pieces = [(0, Boxer, TORSO, AT), (0, Boxer, Parts::LEGS, AT + vec2(8.0, 0.0))];
    // Within 9 m of either, nothing sets off as long as somebody stands, and within 6 m nothing ever.
    for (off, stands) in [(8.0, true), (5.5, false)] {
        let (mut s, _) = scene(&[pieces[0], pieces[1], (1, Boxer, if stands { Parts::ALL } else { TORSO }, vec2(-20.0, 14.0))]);
        s.world_mut().pieces[2].mind = Mind::Recover { t: 0.0, total: 1e9 };
        s.world_mut().players[0].pos = AT + vec2(0.0, off);
        assert!(joined(&mut s, 8).is_empty(), "{off} m away, somebody stands: {stands}");
    }
    // Once on their way, somebody within 5 m stops them.
    let (mut s, ids) = scene(&pieces);
    s.world_mut().players[0].pos = vec2(20.0, 12.0);
    assert!(joined(&mut s, 1).is_empty());
    let apart = |s: &Sim| piece(s, ids[0]).pos.distance(piece(s, ids[1]).pos);
    assert!(apart(&s) < 7.9, "they have not set off: {}", apart(&s));
    s.world_mut().players[0].pos = piece(&s, ids[1]).pos + vec2(0.0, 4.5);
    for _ in 0..3 * TICK_HZ {
        let at = piece(&s, ids[1]).pos + vec2(0.0, 4.5);
        let me = &mut s.world_mut().players[0];
        (me.pos, me.shield) = (at, 1.0);
        s.step(&[]);
        assert!(!s.events().iter().any(|e| matches!(e, Event::Joined { .. })), "joined with somebody there");
    }
}

/// Two who cannot get together do not stand about for ever, nor set off for each other again at once: the legs find somebody else.
#[test]
fn who_cannot_be_reached_is_given_up() {
    let (mut s, ids) = scene(&[
        (0, Boxer, TORSO, AT),
        (0, Boxer, Parts::LEGS, AT + vec2(2.0, 0.0)),
        (1, Boxer, TORSO, AT + vec2(-8.0, 0.0)),
        (1, Boxer, Parts::LEGS, vec2(-20.0, 14.0)),
    ]);
    // The nearest body never gets over what has happened to it. The other two lie there until the legs have had their rest.
    s.world_mut().pieces[0].mind = Mind::Recover { t: 0.0, total: 1e9 };
    for i in [1, 2] {
        s.world_mut().pieces[i].mind = Mind::Recover { t: 0.0, total: MEND_PATIENCE + MEND_REST + 1.0 };
    }
    assert!(joined(&mut s, MEND_PATIENCE as u32 - 2).is_empty());
    assert_eq!(joined(&mut s, 25), [ids[2]]);
    whole_again(&s);
}

/// A samurai who has fallen, or whose phone is missing, does not keep anybody apart.
#[test]
fn only_somebody_standing_and_here_is_near() {
    for gone in [false, true] {
        let (_, ids) = scene(&[]);
        assert!(ids.is_empty());
        let mut s = sim(3, Scenario::Run, 1);
        for (k, at) in [vec2(18.0, 2.0), vec2(19.0, 3.0), AT + vec2(1.5, 1.0)].into_iter().enumerate() {
            s.world_mut().players[k].pos = at;
        }
        if gone {
            s.set_here(2, false);
        } else {
            (s.world_mut().players[2].balance, s.world_mut().players[2].stance) = (0, Stance::Down { t: 0.0 });
        }
        let body = s.spawn_zombie(Boxer, AT, 0.0);
        let legs = s.spawn_zombie(Boxer, AT + vec2(3.0, 0.0), 0.0);
        let w = s.world_mut();
        for p in &mut w.pieces {
            p.origin = body;
            p.parts = if p.id == legs { Parts::LEGS } else { TORSO };
            p.shape = cut::shape_of(p.parts);
        }
        let mut joined = false;
        for _ in 0..8 * TICK_HZ {
            s.step(&[]);
            joined |= s.events().contains(&Event::Joined { piece: body });
        }
        assert!(joined, "gone {gone}");
    }
}

#[test]
fn never_a_thirteenth_on_its_feet() {
    let (mut s, _) = scene(&[(0, Boxer, TORSO, AT), (0, Boxer, Parts::LEGS, AT + vec2(3.0, 0.0))]);
    for i in 0..12 {
        s.spawn_zombie(Shuffler, vec2(8.0 + (i % 5) as f32 * 1.5, -12.0 + (i / 5) as f32 * 1.5), 0.0);
        s.world_mut().pieces.last_mut().unwrap().mind = Mind::Recover { t: 0.0, total: 1e9 };
    }
    assert!(joined(&mut s, 8).is_empty());
}

/// Twelve zombies in bits about the fair and nobody new coming. After a minute out of their way, or at once, two scripted players take
/// them on from the same places. Says whether they were still up `FIGHT` seconds later, and how many pieces they faced.
fn take_on(seed: u64, left: bool) -> (bool, usize) {
    const FIGHT: u32 = 45;
    let mut s = sim(2, Scenario::Quiet, seed);
    let mut rng = sev_sim::rng::Rng::new(seed + 77);
    let mut spot = {
        let mut rng = sev_sim::rng::Rng::new(seed + 5);
        move || loop {
            let p = vec2(rng.range(-14.0, 14.0), rng.range(-10.0, 10.0));
            if geom::is_free(arena::Arena::fair(), p, 0.5) && p.distance(vec2(0.0, 8.0)) > 6.0 {
                break p;
            }
        }
    };
    let starts: Vec<Vec2> = s.world().players.iter().map(|p| p.pos).collect();
    let arm = Parts(Parts::ARM_L.0 | Parts::PALM_L.0 | Parts::FINGERS_L.0);
    for i in 0..CROWD {
        let kind = [Shuffler, ZombieKind::Sprinter, Boxer][i % 3];
        let mut origin = None;
        for parts in [Parts::ALL.without(Parts::LEGS).without(arm), Parts::LEGS, arm] {
            let id = s.spawn_zombie(kind, spot(), rng.range(-3.0, 3.0));
            let p = s.world_mut().pieces.last_mut().unwrap();
            (p.parts, p.shape, p.origin) = (parts, cut::shape_of(parts), *origin.get_or_insert(id));
        }
    }
    // The scene's own shuffler counts too.
    if left {
        let corners = [vec2(-20.0, -13.0), vec2(20.0, 13.0)];
        for tick in 0..60 * TICK_HZ {
            for p in &mut s.world_mut().players {
                (p.pos, p.balance, p.shield) = (corners[(tick / (6 * TICK_HZ)) as usize % 2], 3, 1.0);
            }
            s.step(&[]);
        }
    }
    let zombies = s.world().pieces.iter().map(|p| p.origin).collect::<std::collections::BTreeSet<_>>().len();
    assert_eq!(zombies, CROWD + 1, "joining never makes or loses a zombie");
    let faced = s.world().pieces.len();
    for i in 0..faced {
        let at = spot();
        let p = &mut s.world_mut().pieces[i];
        (p.pos, p.vel, p.y, p.vy, p.mind) = (at, Vec2::ZERO, 0.0, 0.0, Mind::Roam);
    }
    for (p, at) in s.world_mut().players.iter_mut().zip(starts) {
        (p.pos, p.vel, p.balance, p.shield, p.stance) = (at, Vec2::ZERO, 1, 1.0, Stance::Free);
    }
    s.world_mut().score.ticks = 180 * TICK_HZ;
    let mut bots: Vec<_> = (0..2).map(|k| sev_sim::bot::Bot::new(k, seed * 2 + k as u64, 20)).collect();
    for _ in 0..FIGHT * TICK_HZ {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
        s.step(&inputs);
    }
    (s.world().over.is_none(), faced)
}

const CROWD: usize = 19;

#[test]
fn a_crowd_left_alone_is_as_beatable_as_one_that_was_not() {
    let many = 480u64;
    let all: Vec<(bool, usize, bool, usize)> = std::thread::scope(|scope| {
        let some = |n: u64| (0..many).filter(move |seed| seed % 4 == n);
        let both = |seed| {
            let ((a, b), (c, d)) = (take_on(seed, false), take_on(seed, true));
            (a, b, c, d)
        };
        let hands: Vec<_> = (0..4).map(|n| scope.spawn(move || some(n).map(both).collect::<Vec<_>>())).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let lasted = [all.iter().filter(|n| n.0).count(), all.iter().filter(|n| n.2).count()];
    let pieces = [all.iter().map(|n| n.1).sum::<usize>(), all.iter().map(|n| n.3).sum::<usize>()];
    let share = lasted.map(|l| l as f32 / many as f32);
    println!(
        "never left {:.0}% against {} pieces, left a minute {:.0}% against {}",
        share[0] * 100.0,
        pieces[0] / many as usize,
        share[1] * 100.0,
        pieces[1] / many as usize
    );
    assert!(pieces[1] < pieces[0], "nothing joined while they were away");
    assert!((share[0] - share[1]).abs() <= 0.10, "left alone they are not what they were: {share:?}");
}

/// A night under way, played by one or two, somewhere between its second and its third minute. Three of those on their feet are brought
/// together, and the samurai cut all three. Gives the pieces they are in, and which way there are twelve clear metres to run.
fn three_cut_up(seed: u64) -> (Sim, Vec<PieceId>, Vec2, Vec2) {
    let players = 1 + (seed % 2) as u8;
    let mut s = sim(players, Scenario::Night, seed);
    let mut bots: Vec<_> = (0..players as usize).map(|k| sev_sim::bot::Bot::new(k, seed * 2 + k as u64, 20)).collect();
    let on_their_feet =
        |w: &World| -> Vec<PieceId> { w.pieces.iter().filter(|p| p.shape == Shape::Whole && p.mind == Mind::Roam).map(|p| p.id).collect() };
    while s.world().score.ticks < (100 + 12 * (seed % 6) as u32) * TICK_HZ || on_their_feet(s.world()).len() < 3 {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
        s.world_mut().players.iter_mut().for_each(|p| p.balance = 3);
        s.step(&inputs);
    }
    let arena = arena::Arena::fair();
    let mut rng = sev_sim::rng::Rng::new(seed + 99);
    let grid = nav::Grid::new(arena);
    let (at, away) = loop {
        let at = vec2(rng.range(-16.0, 16.0), rng.range(-12.0, 12.0));
        let away = geom::dir(rng.range(-3.1, 3.1));
        let to = at + away * 12.0;
        if geom::is_free(arena, at, 2.0) && geom::is_free(arena, to, 0.5) && grid.line_clear(at, to) {
            break (at, away);
        }
    };
    let three: Vec<PieceId> = on_their_feet(s.world()).into_iter().take(3).collect();
    let mut group = three.clone();
    for _ in 0..4 {
        for tick in 0..66 {
            let w = s.world_mut();
            for (k, id) in three.iter().enumerate() {
                if let Some(p) = w.pieces.iter_mut().find(|p| p.id == *id && p.shape == Shape::Whole) {
                    (p.pos, p.mind) = (at + geom::dir(k as f32 * 2.1) * 1.4, Mind::Roam);
                }
            }
            for p in &mut w.players {
                (p.pos, p.vel, p.shield, p.balance) = (at, Vec2::ZERO, 1.0, 3);
            }
            let num = w.players[0].last_action_num + 1;
            let spin = (tick == 0).then_some(PlayerInput {
                action: Some(Action::Spin { clockwise: true }),
                action_num: num,
                ..Default::default()
            });
            s.step(&[spin.unwrap_or(PlayerInput { action_num: num - 1, ..Default::default() })]);
            for e in s.events() {
                if let Event::Cut { kept, loose, .. } = e {
                    if group.contains(kept) {
                        group.push(*loose);
                    }
                }
            }
        }
        if s.world().pieces.iter().all(|p| !three.contains(&p.id) || p.shape != Shape::Whole) {
            break;
        }
    }
    (s, group, at, away)
}

/// The point of it all: run away from what you have cut up, and it gets up again.
#[test]
fn three_cut_up_and_left_alone_are_soon_up_again() {
    let many = 40;
    let (mut soon, mut took) = (0, Vec::new());
    for seed in 0..many {
        let (mut s, group, at, away) = three_cut_up(seed);
        let up = (0..8 * TICK_HZ).find(|tick| {
            // They run twelve metres and stop there.
            let gone = (*tick as f32 * DT * RUN_SPEED).min(12.0);
            for p in &mut s.world_mut().players {
                (p.pos, p.vel, p.shield, p.balance) = (at + away * gone, Vec2::ZERO, 1.0, 3);
            }
            s.step(&[]);
            let again = |id: &PieceId| s.world().pieces.iter().any(|p| p.id == *id && p.shape == Shape::Whole && group.contains(id));
            s.events().iter().any(|e| matches!(e, Event::Joined { piece } if again(piece)))
        });
        soon += up.is_some() as u64;
        took.push(up.map_or(99.0, |t| t as f32 * DT));
        let w = s.world();
        println!(
            "{seed}: {:.1} s; {} pieces, {} up",
            took.last().unwrap(),
            w.pieces.len(),
            w.pieces.iter().filter(|p| p.shape == Shape::Whole).count()
        );
    }
    println!("{soon} of {many} groups had somebody up again within 8 s: {took:.1?}");
    assert!(soon * 10 >= many * 8, "{soon} of {many}");
}

/// And stay by it, and it does not, crowded or not.
#[test]
fn nobody_gets_up_under_the_nose_of_somebody_who_stays() {
    let mut joins = 0;
    for seed in 0..40 {
        let (mut s, _, at, _) = three_cut_up(seed);
        for _ in 0..20 * TICK_HZ {
            for p in &mut s.world_mut().players {
                (p.pos, p.vel, p.shield, p.balance) = (at, Vec2::ZERO, 1.0, 3);
            }
            let before: Vec<(PieceId, Vec2)> = s.world().pieces.iter().map(|p| (p.id, p.pos)).collect();
            s.step(&[]);
            for e in s.events() {
                let Event::Joined { piece } = e else { continue };
                let near = before.iter().find(|p| p.0 == *piece).unwrap().1.distance(at);
                assert!(near >= REUNITE_SCARE, "seed {seed}: put together {near} m away");
                joins += 1;
            }
        }
    }
    println!("{joins} joins, none of them close by");
}
